mod active_help;
mod navigation;
mod search;
mod yank;

use super::*;
use myr::{
    event::{Event, KeyCode},
    keys::Action,
    layout,
    render::{Size, Surface},
};
use std::{
    fs as stdfs,
    time::{Duration, Instant},
};

const EXAMPLE_LAYOUT: &str = include_str!("../examples/files.myr");

fn ready(result: Result<App, Box<dyn Error>>) -> App {
    let mut app = result.unwrap();
    app.initialize().unwrap();
    app
}

fn press(app: &mut App, code: KeyCode) {
    terminal::dispatch(app, Event::Key(code.into()));
}
fn settle(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.screens.current().state.listing.loading()
        || app.screens.current().state.preview.loading()
    {
        app.tick(Instant::now());
        assert!(Instant::now() < deadline, "Filesystem work did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn draw(app: &mut App, width: u16) -> String {
    draw_at(app, width, 32)
}
fn draw_at(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Surface::new(width, height);
    terminal.draw(|f| terminal::draw(app, f));
    terminal.text()
}
fn preview_text(path: &std::path::Path) -> String {
    match preview::Reader::new(None)
        .read(path, false, || Ok(()))
        .unwrap()
    {
        Preview::Text { lines } => lines
            .iter()
            .map(|line| line.plain_text())
            .collect::<Vec<_>>()
            .join("\n"),
        #[cfg(feature = "kitty")]
        Preview::Image(_) => panic!("expected a text preview"),
    }
}
#[test]
fn ribbon_shows_the_current_file_and_keeps_the_absolute_path_for_yank() {
    let demo = tempfile::tempdir().unwrap();
    let path = demo.path().join("README.md");
    stdfs::write(&path, "# Hello").unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    for ch in ":style ribbon".chars() {
        press(&mut app, KeyCode::Char(ch));
    }
    press(&mut app, KeyCode::Enter);
    let output = draw(&mut app, 120);
    for text in [
        "1 entry",
        "1/1",
        "Markdown",
        "./README.md",
        "j next",
        "k prev",
    ] {
        assert!(output.contains(text), "{text}\n{output}");
    }
    app.hint = Some("Read-only example".to_owned());
    let feedback = draw(&mut app, 120);
    let heading = feedback.lines().next().unwrap();
    assert!(
        heading.contains("MYR FILES  \u{e0b0}") && heading.contains("Read-only example"),
        "{heading}"
    );
    app.hint = None;
    let absolute = fs::path_label(&path);
    assert!(!output.contains(&absolute));
    assert!(app.screens.current().state.details().contains(&absolute));
    for width in [80, 96, 120, 161] {
        let output = draw_at(&mut app, width, 24);
        assert!(
            output.contains("README.md") && !output.contains("Widen pane"),
            "{output}"
        );
    }
}

#[test]
fn bounded_preview_handles_binary_unicode_controls_links_and_special_files() {
    let demo = tempfile::tempdir().unwrap();
    let path = demo.path().join("sample");
    stdfs::write(&path, [0, 1, 2, 3]).unwrap();
    assert!(preview_text(&path).starts_with("Binary file"));
    stdfs::write(&path, "Hello\tworld\n\x1b[31mred\nLiteral \\t stays").unwrap();
    assert_eq!(
        preview_text(&path),
        "Hello    world\n\\u{1b}[31mred\nLiteral \\t stays"
    );
    let long = "é".repeat(preview::PREVIEW_BYTES);
    stdfs::write(&path, long).unwrap();
    let preview = preview_text(&path);
    assert!(preview.ends_with("Open in $EDITOR to read more."));
    assert!(preview.len() < preview::PREVIEW_BYTES + 100);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink("text", demo.path().join("link")).unwrap();
        assert!(preview_text(&demo.path().join("link")).contains("Links are not followed"));
        let fifo = demo.path().join("pipe");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(preview_text(&fifo).contains("Special file"));
    }
}
#[test]
fn listings_sort_by_values_and_preserve_non_utf8_identities() {
    let demo = tempfile::tempdir().unwrap();
    stdfs::create_dir(demo.path().join("notes")).unwrap();
    stdfs::write(demo.path().join("large"), vec![b'x'; 1000]).unwrap();
    stdfs::write(demo.path().join("small"), [b'x'; 2]).unwrap();
    stdfs::write(demo.path().join("empty"), []).unwrap();
    let mut entries = fs::list(demo.path()).unwrap();
    // Directory metadata can be larger than the listed files on Linux.
    for entry in &mut entries {
        if entry.kind == fs::Kind::Directory {
            entry.bytes = 4096;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let template = entries.iter().find(|e| e.name == "small").unwrap().clone();
        for name in [vec![0xff], vec![0xfe]] {
            let path = demo.path().join(std::ffi::OsString::from_vec(name));
            let mut entry = template.clone();
            entry.name = fs::display(path.file_name().unwrap().to_string_lossy());
            entry.path = path.into();
            entries.push(entry);
        }
    }
    let mut table = views::table_widget(&views::file_table(&entries, std::time::SystemTime::now()));
    table
        .session
        .set_sort(myr::table::Sort {
            column: 2,
            direction: myr::table::Direction::Descending,
        })
        .unwrap();
    assert_eq!(table.rows().ids()[0].file_name().unwrap(), "large");
    let sorted = table.rows().ids();
    let position = |name: &str| {
        sorted
            .iter()
            .position(|path| path.file_name().unwrap() == name)
            .unwrap()
    };
    assert!(position("small") < position("empty"));
    assert!(position("empty") < position("notes"));
    #[cfg(unix)]
    for entry in &entries[entries.len() - 2..] {
        assert!(table.rows_mut().select(&entry.path));
        let activation = myr::Widget::event(
            &mut table,
            WidgetEvent::Action(Action::Accept, 1),
            Instant::now(),
        );
        assert_eq!(activation.message().as_ref(), Some(&entry.path));
    }
}
#[test]
fn directory_history_retains_filters_and_stale_previews_are_ignored() {
    let demo = fs::demo().unwrap();
    let root = demo.path().to_owned();
    let mut app = ready(App::new(root.clone(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    app.input(WidgetEvent::Key(KeyCode::Char('/').into()));
    app.input(WidgetEvent::Paste("notes".into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    let stale = app.screens.current_state_mut().preview.begin();
    app.screens.current_state_mut().preview.begin();
    assert!(
        !app.screens
            .current_state_mut()
            .preview
            .complete(stale, Ok(Preview::Text { lines: vec![] }))
    );
    app.focus_pane(DETAILS);
    app.open(root.join("notes"));
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, root.join("notes"));
    app.action(Action::Back, 1);
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, root);
    assert_eq!(app.active(), DETAILS);
    assert_eq!(
        app.screens
            .current()
            .state
            .files
            .session
            .picker
            .query
            .value(),
        "notes"
    );
    assert_eq!(
        app.screens.current().state.selected().unwrap().name,
        "notes"
    );
    app.action(Action::Forward, 1);
    assert_eq!(app.active(), FILES);
}
#[test]
fn invalid_bookmark_settings_leave_all_directory_visits_untouched() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), None, None));
    app.navigate(Directory(demo.path().join("notes")));
    app.change_visit(ScreenNavigation::Back);
    assert!(app.screens.router().can_go_forward());
    let current = app.screens.current_id();
    let focus = app.screens.focus.context();
    let theme = app.ui.runtime.session().theme();
    let bookmarks = app.bookmark_table.options();
    for ((_, visit), query) in app.screens.states_mut().zip(["first", "second"]) {
        visit.files.session.picker.query.set(query);
    }

    let mut definition = config::definition().unwrap();
    let mut panes: Vec<_> = definition.panes.iter().cloned().collect();
    let pane = panes.iter_mut().find(|p| p.id == BOOKMARKS).unwrap();
    pane.widget = layout::WidgetSettings::open(layout::Options::default());
    definition.panes = layout::PaneCatalog::new(panes).unwrap();
    let changes = layout::parse(
        "candidate.myr",
        "app {theme:'paper'} pane files {filtering:false, sorting:false}
         screen browser {title:'Changed'} [preview]",
    )
    .unwrap();
    let candidate = definition.resolve(&changes.overrides).unwrap();
    let error = app.apply_config(candidate).unwrap_err();
    assert!(error.contains("different Rust type"), "{error}");
    assert_eq!(app.screens.current_id(), current);
    assert!(app.screens.router().can_go_forward());
    assert_eq!(app.screens.focus.context(), focus);
    assert_ne!(app.screens.screen().title().value, "Changed");
    assert_eq!(app.ui.runtime.session().theme(), theme);
    assert_eq!(app.ui.runtime.configuration().theme(theme.color), theme);
    assert_eq!(app.bookmark_table.options(), bookmarks);
    for (visit, query) in app.screens.history().zip(["first", "second"]) {
        let files = &visit.screen.state.files;
        assert!(files.options().filtering && files.options().sorting);
        assert_eq!(files.session.picker.query.value(), query);
    }
}

#[test]
fn hidden_files_bookmarks_and_configured_panes_work_without_app_specific_controls() {
    let demo = fs::demo().unwrap();
    let saved = tempfile::tempdir().unwrap();
    let path = saved.path().join("bookmarks.json");
    let mut app = ready(App::new(demo.path().to_owned(), None, Some(path.clone())));
    settle(&mut app);
    assert_eq!(
        app.screens.current().state.selected().unwrap().name,
        "notes"
    );
    let before = app
        .screens
        .current()
        .state
        .files
        .session
        .picker
        .items()
        .len();
    app.action(Action::Custom("hidden"), 1);
    assert_eq!(
        app.screens
            .current()
            .state
            .files
            .session
            .picker
            .items()
            .len(),
        before + 1
    );
    app.action(Action::Custom("bookmark"), 1);
    assert_eq!(fs::Bookmarks::read(&path).unwrap().paths, vec![demo.path()]);
    app.action(Action::Custom("bookmark"), 1);
    assert!(fs::Bookmarks::read(&path).unwrap().paths.is_empty());
    for width in [40, 80, 120] {
        assert!(draw(&mut app, width).contains("files"));
    }
    draw(&mut app, 40);
    app.focus_pane(PREVIEW);
    draw(&mut app, 40);
    assert_eq!(app.active(), PREVIEW);
    assert!(
        app.current_actions()
            .entries
            .iter()
            .any(|a| a.action == Action::Down)
    );
    let changed = layout::parse(
        "custom.myr",
        "pane files {sorting:false,filtering:false} pane preview {wrap:false} app {theme:'paper'}",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&changed.overrides)
            .unwrap(),
    )
    .unwrap();
    assert!(!app.screens.current().state.files.options().sorting);
    assert!(!app.screens.current().state.files.options().filtering);
    assert!(draw(&mut app, 120).contains("preview"));
}
#[test]
fn missing_directory_errors_stay_in_the_pane_and_leave_navigation_available() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::new(demo.path().join("missing"), None, None));
    settle(&mut app);
    assert!(app.screens.current().state.listing.error().is_some());
    assert!(draw(&mut app, 120).contains("Failed"));
    press(&mut app, KeyCode::Char('h'));
    settle(&mut app);
    assert!(app.screens.current().state.listing.error().is_none());
    assert_eq!(app.screens.current().route().0, demo.path());
}

#[test]
fn malformed_bookmarks_are_not_overwritten() {
    let demo = fs::demo().unwrap();
    let state = tempfile::tempdir().unwrap();
    let path = state.path().join("bookmarks.json");
    stdfs::write(&path, "broken document").unwrap();
    let config = state.path().join("ui.myr");
    stdfs::write(&config, "app { startScreen: 'missing' }").unwrap();
    let mut app = ready(App::new(
        demo.path().to_owned(),
        Some(config),
        Some(path.clone()),
    ));
    assert!(draw(&mut app, 120).contains("Cannot read bookmarks"));
    app.set_error(None);
    app.toggle_bookmark();
    assert_eq!(stdfs::read_to_string(path).unwrap(), "broken document");
    assert!(app.ui.error().unwrap().contains("Cannot read bookmarks"));
}

#[test]
fn relative_navigation_has_clean_directory_identities() {
    let current = Directory(PathBuf::from("/workspace/notes"));
    let parent = Catalog.resolve("..", &current).unwrap();
    assert_eq!(parent.0, PathBuf::from("/workspace"));
    assert_eq!(Catalog.parent(&parent).unwrap().0, PathBuf::from("/"));
    assert_eq!(
        Catalog
            .resolve("./drafts/../work in progress", &current)
            .unwrap()
            .0,
        PathBuf::from("/workspace/notes/work in progress")
    );
    assert_eq!(
        Catalog.resolve("/../../", &current).unwrap().0,
        PathBuf::from("/")
    );
    assert_eq!(
        Catalog.resolve("directory notes ", &current).unwrap().0,
        current.0.join("directory notes ")
    );
}

#[test]
fn literal_directory_command_row_bookmark_and_history_agree() {
    use myr::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    use myr::render::Position;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let target = root.join("directory notes");
    for name in ["notes", "directory notes"] {
        let path = root.join(name);
        stdfs::create_dir(&path).unwrap();
        stdfs::write(path.join("marker"), name).unwrap();
    }
    let mut app = ready(App::new(root.to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    app.input(WidgetEvent::Key(KeyCode::Char(':').into()));
    assert_eq!(app.active(), COMMANDS);
    app.input(WidgetEvent::Paste("cd directory notes".into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, target);
    match app.screens.current().state.preview.value().unwrap() {
        Preview::Text { lines } => assert_eq!(lines[0].plain_text(), "directory notes"),
        #[cfg(feature = "kitty")]
        Preview::Image(_) => panic!("expected the selected document"),
    }
    app.toggle_bookmark();
    let visit = app.screens.current_id();
    app.action(Action::Back, 1);
    settle(&mut app);
    app.action(Action::Forward, 1);
    settle(&mut app);
    assert_eq!(app.screens.current_id(), visit);
    assert_eq!(app.screens.current().route().0, target);
    app.action(Action::Back, 1);
    settle(&mut app);
    draw(&mut app, 120);
    let rows = app.screens.current_state_mut().files.rows_mut();
    assert!(rows.select(&root.join("notes").into()));
    let point = (0..32)
        .flat_map(|y| (0..120).map(move |x| Position::new(x, y)))
        .find(|p| rows.row_at(*p).map(AsRef::as_ref) == Some(target.as_path()))
        .unwrap();
    app.input(WidgetEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: point.x,
        row: point.y,
        modifiers: KeyModifiers::NONE,
    }));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, target);
    app.action(Action::Back, 1);
    settle(&mut app);
    app.focus_pane(BOOKMARKS);
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, target);
}

#[cfg(unix)]
#[test]
fn native_bookmarks_round_trip_alongside_existing_string_paths() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("bookmarks.json");
    stdfs::write(&saved, r#"{"paths":["/docs/directory notes"]}"#).unwrap();
    let a = dir.path().join(OsStr::from_bytes(b"a\xfe"));
    let b = dir.path().join(OsStr::from_bytes(b"a\xff"));
    let bookmarks = fs::Bookmarks::read(&saved).unwrap().toggled(&a).toggled(&b);
    bookmarks.save(&saved).unwrap();
    let restored = fs::Bookmarks::read(&saved).unwrap();
    assert_eq!(restored.paths, bookmarks.paths);
    assert_eq!(restored.paths.len(), 3);
    let document: serde_json::Value =
        serde_json::from_slice(&stdfs::read(&saved).unwrap()).unwrap();
    assert!(
        document["paths"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("/docs/directory notes"))
    );
    let mut table = views::bookmarks(&restored.paths);
    for path in [a, b] {
        assert!(table.rows_mut().select(&path));
        let selected = myr::Widget::event(
            &mut table,
            WidgetEvent::Action(Action::Accept, 1),
            Instant::now(),
        );
        assert_eq!(selected.message(), Some(path));
    }
}

#[cfg(unix)]
#[test]
fn desktop_and_editor_refuse_stale_targets_at_dispatch() {
    use std::os::unix::fs::symlink;

    for change in ["delete", "rename", "file", "directory", "link"] {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("project notes");
        let other = dir.path().join("other");
        stdfs::write(&target, "original").unwrap();
        let mut app = ready(App::new(dir.path().to_owned(), None, None));
        app.opener = desktop::Opener::new("/missing/test-opener");
        settle(&mut app);
        if change != "rename" {
            app.edit_file();
        }
        match change {
            "delete" => stdfs::remove_file(&target).unwrap(),
            "rename" => {
                stdfs::rename(&target, &other).unwrap();
                app.edit_file();
            }
            "file" => {
                stdfs::write(&other, "replaced").unwrap();
                stdfs::rename(&other, &target).unwrap();
            }
            "directory" => {
                stdfs::remove_file(&target).unwrap();
                stdfs::create_dir(&target).unwrap();
            }
            "link" => {
                stdfs::rename(&target, &other).unwrap();
                symlink(&other, &target).unwrap();
            }
            _ => unreachable!(),
        }
        app.open(target);
        assert!(app.ui.error().unwrap().contains("Refresh"), "{change}");
        app.set_error(None);
        assert!(app.pending_file.is_some());
        app.editor = || panic!("File identity must be checked before starting the editor");
        assert!(app.take_editor_request().is_none(), "{change}");
        assert!(app.ui.error().unwrap().contains("Refresh"));
        assert!(app.pending_file.is_none());
    }
}

#[test]
fn editor_configuration_failure_allows_an_immediate_retry() {
    let dir = tempfile::tempdir().unwrap();
    stdfs::write(dir.path().join("notes"), "original").unwrap();
    let mut app = ready(App::new(dir.path().to_owned(), None, None));
    settle(&mut app);
    app.editor = || Err(std::io::Error::other("No editor configured"));
    app.edit_file();
    assert!(app.take_editor_request().is_none());
    assert_eq!(app.ui.error().as_deref(), Some("No editor configured"));
    app.editor = || Ok("configured".into());
    app.edit_file();
    assert_eq!(
        app.take_editor_request().unwrap().command.get_program(),
        "configured"
    );
}

#[cfg(unix)]
#[test]
fn queued_file_never_consumes_a_configuration_completion() {
    use std::{io, os::unix::process::ExitStatusExt, process::ExitStatus};

    for status in [Some(0), Some(1), None] {
        let result = || match status {
            Some(code) => Ok(ExitStatus::from_raw(code << 8)),
            None => Err(io::Error::other("launch failed")),
        };
        let dir = tempfile::tempdir().unwrap();
        let settings = tempfile::tempdir().unwrap();
        let config = settings.path().join("ui.myr");
        let target = dir.path().join("project notes");
        stdfs::write(&target, "original").unwrap();
        stdfs::write(dir.path().join("second"), "another").unwrap();
        let mut app = ready(App::new(dir.path().to_owned(), Some(config.clone()), None));
        settle(&mut app);
        app.ui
            .runtime
            .open_editor(
                layout::EditScope::Pane("files".into()),
                Some("browser"),
                "record-config",
            )
            .unwrap();
        let config_request = app.take_editor_request().unwrap();
        assert_eq!(config_request.command.get_program(), "record-config");
        let draft = config_request.command.get_args().last().unwrap();
        stdfs::write(draft, "pane files { title: 'Changed' }").unwrap();
        app.edit_file();
        app.input(WidgetEvent::Action(Action::Down, 1));
        app.edit_file();
        app.editor = || panic!("A configuration edit is still active");
        assert!(app.take_editor_request().is_none());
        assert!(app.pending_file.is_some());
        app.editor_finished(result());
        assert!(!app.ui.runtime.editor_active());
        if status.is_some() {
            assert!(stdfs::read_to_string(&config).unwrap().contains("Changed"));
        } else {
            assert!(!config.exists());
            assert_eq!(
                stdfs::read_to_string(draft).unwrap(),
                "pane files { title: 'Changed' }"
            );
            assert!(app.ui.error().unwrap().contains("Draft retained"));
        }
        assert_eq!(app.ui.error().is_none(), status == Some(0));
        assert!(!app.screens.current().state.listing.loading());
        app.editor = || Ok("record-file".into());
        let request = app.take_editor_request().unwrap();
        assert_eq!(request.command.get_program(), "record-file");
        assert_eq!(
            request.command.get_args().collect::<Vec<_>>(),
            [target.as_os_str()]
        );
        app.edit_file();
        assert!(app.ui.error().unwrap().contains("already pending"));
        assert!(app.take_editor_request().is_none());
        app.editor_finished(result());
        assert_eq!(app.ui.error().is_none(), status == Some(0));
        assert!(app.screens.current().state.listing.loading());
        assert!(app.pending_file.is_none());
        assert!(app.take_editor_request().is_none());
        settle(&mut app);
        app.editor_finished(Err(io::Error::other("late result")));
        assert!(!app.screens.current().state.listing.loading());
        assert!(
            app.ui
                .error()
                .is_none_or(|error| !error.contains("late result"))
        );
    }
}

#[test]
fn custom_layout_can_start_without_the_file_list() {
    let demo = fs::demo().unwrap();
    let config = demo.path().join("ui.myr");
    stdfs::write(&config, "screen browser [ preview ]").unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), Some(config), None));
    settle(&mut app);
    assert!(draw(&mut app, 100).contains("preview"));
    assert_eq!(app.active(), PREVIEW);
}

#[test]
fn utility_commands_keep_arguments_and_help_does_not_add_directory_history() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    let visit = app.screens.current_id();
    app.focus_pane(PREVIEW);
    app.input(WidgetEvent::Key(KeyCode::Char('?').into()));
    assert_eq!(app.active(), HELP);
    app.input(WidgetEvent::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), PREVIEW);
    assert_eq!(app.screens.current_id(), visit);
    app.input(WidgetEvent::Key(KeyCode::Char(':').into()));
    app.input(WidgetEvent::Paste("cd notes".into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, demo.path().join("notes"));
    app.action(Action::Back, 1);
    settle(&mut app);
    assert_eq!(app.screens.current_id(), visit);
}

#[test]
fn utility_only_startup_still_offers_application_commands() {
    let demo = fs::demo().unwrap();
    let config = tempfile::tempdir().unwrap();
    let path = config.path().join("ui.myr");
    stdfs::write(&path, "screen browser {floating: []} [help commands]").unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), Some(path), None));
    settle(&mut app);
    assert!(draw(&mut app, 120).contains("Quit"));
    app.focus_pane(COMMANDS);
    app.input(WidgetEvent::Paste("q!".into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert!(app.finished());
}

#[test]
fn yank_descriptions_and_commands_follow_the_focused_pane() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    for (pane, label) in [
        (FILES, "Copy absolute paths"),
        (PREVIEW, "Copy original file contents"),
        (DETAILS, "Copy full details"),
        (BOOKMARKS, "Copy absolute paths"),
    ] {
        app.focus_pane(pane);
        assert_eq!(app.active(), pane);
        let actions = app.current_actions();
        let yank = actions
            .entries
            .iter()
            .find(|entry| entry.action == Action::Yank)
            .unwrap();
        assert_eq!(yank.label, label);
        assert!(actions.hint_key(Action::Yank).is_some());
        assert_eq!(
            actions
                .entries
                .iter()
                .any(|entry| entry.action == Action::Custom("yankContents")),
            pane != BOOKMARKS
        );
    }
}

#[test]
fn framework_picker_discovery_commands_and_quit_do_not_reach_file_widgets() {
    use myr::event::{KeyCode, KeyEvent, KeyModifiers};
    let demo = fs::demo().unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), None, None));
    settle(&mut app);
    app.resized(Size::new(120, 32));
    let selected = app.screens.current().state.files.rows().current().cloned();
    app.action(Action::Custom("theme"), 1);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char('j').into()));
    let catalog = app.current_actions();
    assert!(
        catalog
            .entries
            .iter()
            .any(|a| a.action == Action::Custom("themePaletteDown"))
    );
    assert!(!catalog.entries.iter().any(|a| a.action == Action::Sort));
    assert!(
        !catalog
            .entries
            .iter()
            .any(|a| a.action == Action::Custom("yankPath"))
    );
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char('?').into()));
    assert_eq!(app.active(), HELP);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), myr::theme::THEMES);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char(':').into()));
    assert_eq!(app.active(), COMMANDS);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), myr::theme::THEMES);
    app.input(WidgetEvent::Action(Action::Filter, 1));
    terminal::dispatch(&mut app, Event::Paste("slate".into()));
    assert_eq!(app.controls().context().mode, myr::focus::Mode::Filter);
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    );
    assert!(app.finished());
    assert_eq!(
        app.screens.current().state.files.rows().current().cloned(),
        selected
    );
}

#[test]
fn configured_pane_chooser_changes_focus_without_creating_a_directory_visit() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), None, None));
    settle(&mut app);
    let doc = layout::parse(
        "test.myr",
        "pane panes {title:'switch pane'} screen browser [files panes]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    app.resized(Size::new(100, 32));
    let visit = app.screens.current_id();
    let selected = app.screens.current().state.files.rows().current().cloned();
    app.action(Action::Custom("panes"), 1);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char('/').into()));
    terminal::dispatch(&mut app, Event::Paste("bookmarks".into()));
    assert_eq!(app.active(), myr::pane::PANE_CHOOSER);
    assert!(app.ui.host.floating().is_none());
    terminal::dispatch(&mut app, Event::Key(KeyCode::Enter.into()));
    terminal::dispatch(&mut app, Event::Key(KeyCode::Enter.into()));
    assert_eq!(app.active(), BOOKMARKS);
    assert_eq!(app.ui.host.floating(), Some(BOOKMARKS));
    assert_eq!(app.screens.current_id(), visit);
    assert_eq!(
        app.screens.current().state.files.rows().current().cloned(),
        selected
    );
    app.action(Action::Custom("panes"), 1);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), BOOKMARKS);
}

#[test]
fn documented_browser_layout_preserves_preview_and_bookmark_widgets() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::new(demo.path().to_owned(), None, None));
    settle(&mut app);
    let doc = layout::parse("files.myr", EXAMPLE_LAYOUT).unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    app.resized(Size::new(120, 32));
    let output = draw(&mut app, 120);
    assert!(output.contains("bookmarks"));
    assert!(output.contains("preview"));
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.ui.host.floating(), Some(HISTORY));
    press(&mut app, KeyCode::Esc);
    app.focus_pane(PREVIEW);
    app.input(WidgetEvent::Action(Action::Last, 1));
    draw(&mut app, 45);
    app.focus_pane(PREVIEW);
    assert_eq!(app.ui.host.floating(), Some(PREVIEW));
    assert!(draw(&mut app, 45).contains("preview"));
}

#[test]
fn files_layout_fits_each_boundary_and_recovers_after_resize() {
    let root = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let custom = config.path().join("ui.myr");
    stdfs::write(root.path().join("report.txt"), "unique preview").unwrap();
    stdfs::write(&custom, EXAMPLE_LAYOUT).unwrap();
    for path in [None, Some(custom)] {
        let mut app = ready(App::new(root.path().to_owned(), path.clone(), None));
        settle(&mut app);
        let compact_at = if path.is_some() { 80 } else { 65 };
        for width in [
            22, 64, 65, 66, 75, 76, 79, 80, 81, 99, 100, 101, 109, 110, 111,
        ] {
            for height in [8, 9, 19, 20, 21, 22] {
                let text = draw_at(&mut app, width, height);
                assert!(
                    text.contains("report.txt"),
                    "{width}x{height} {path:?}: {text}"
                );
                assert_eq!(
                    text.contains("preview"),
                    width >= compact_at && height >= 20,
                    "{width}x{height} {path:?}: {text}"
                );
                assert!(
                    !text.contains("┌ history "),
                    "{width}x{height} {path:?}: {text}"
                );
                assert_eq!(
                    text.contains("bookmarks"),
                    path.is_some() && width >= 80 && height >= 20,
                    "{width}x{height} {path:?}: {text}"
                );
            }
        }
        for (width, height) in [(21, 8), (22, 7)] {
            assert!(draw_at(&mut app, width, height).contains("Resize"));
            assert!(draw_at(&mut app, 22, 8).contains("report.txt"));
        }
    }
}

#[test]
fn files_mode_stays_visible_after_an_unavailable_editor_action() {
    let root = tempfile::tempdir().unwrap();
    stdfs::create_dir(root.path().join("docs")).unwrap();
    stdfs::write(root.path().join("report.txt"), "example").unwrap();
    let mut app = ready(App::new(root.path().to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    let key = |c| WidgetEvent::Key(KeyCode::Char(c).into());
    app.input(key('e'));
    assert!(draw(&mut app, 120).contains("Select a regular file"));
    app.input(key('j'));
    assert!(!draw(&mut app, 120).contains("Select a regular file"));
    app.input(key('/'));
    app.set_error(Some("Configuration draft retained".into()));
    let display = draw(&mut app, 120);
    assert!(display.contains("FILTER"), "{display}");
    assert!(display.contains("Configuration draft retained"));
}

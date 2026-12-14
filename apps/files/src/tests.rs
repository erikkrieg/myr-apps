use super::*;
use myr::crossterm::event::KeyCode;
use myr::keys::Action;
use myr::ratatui::{Terminal, backend::TestBackend};
use std::{
    fs as stdfs,
    time::{Duration, Instant},
};

fn settle(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.router.current().state.listing.loading()
        || app.router.current().state.preview.loading()
    {
        app.tick(Instant::now());
        assert!(Instant::now() < deadline, "Filesystem work did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn draw(app: &mut App, width: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 32)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}
#[test]
fn bounded_preview_handles_binary_unicode_controls_links_and_special_files() {
    let demo = fs::demo().unwrap();
    assert!(
        fs::preview(&demo.path().join("image.bin"))
            .unwrap()
            .starts_with("Binary file")
    );
    let path = demo.path().join("text");
    stdfs::write(&path, "Hello\tworld\n\x1b[31mred\nLiteral \\t stays").unwrap();
    assert_eq!(
        fs::preview(&path).unwrap(),
        "Hello    world\n\\u{1b}[31mred\nLiteral \\t stays"
    );
    let long = "é".repeat(fs::PREVIEW_BYTES);
    stdfs::write(&path, long).unwrap();
    let preview = fs::preview(&path).unwrap();
    assert!(preview.ends_with("Open in $EDITOR to read more."));
    assert!(preview.len() < fs::PREVIEW_BYTES + 100);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink("text", demo.path().join("link")).unwrap();
        assert!(
            fs::preview(&demo.path().join("link"))
                .unwrap()
                .contains("Links are not followed")
        );
        let fifo = demo.path().join("pipe");
        let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(fs::preview(&fifo).unwrap().contains("Special file"));
    }
}
#[test]
fn listings_sort_by_values_and_preserve_non_utf8_identities() {
    let demo = fs::demo().unwrap();
    stdfs::write(demo.path().join("large"), vec![b'x'; 1000]).unwrap();
    stdfs::write(demo.path().join("small"), [b'x'; 2]).unwrap();
    let mut entries = fs::list(demo.path()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let template = entries.iter().find(|e| e.name == "small").unwrap().clone();
        for name in [vec![0xff], vec![0xfe]] {
            let path = demo.path().join(std::ffi::OsString::from_vec(name));
            entries.push(fs::Entry {
                name: fs::display(path.file_name().unwrap().to_string_lossy()),
                path,
                ..template.clone()
            });
        }
    }
    let mut table = views::table_widget(views::file_table(&entries), views::items(&entries));
    table
        .session
        .set_sort(myr::table::Sort {
            column: 2,
            direction: myr::table::Direction::Descending,
        })
        .unwrap();
    assert_eq!(
        table.session.picker.rows.ids()[0].file_name().unwrap(),
        "large"
    );
}
#[test]
fn directory_history_retains_filters_and_stale_previews_are_ignored() {
    let demo = fs::demo().unwrap();
    let root = demo.path().to_owned();
    let mut app = App::new(root.clone(), None, None).unwrap();
    settle(&mut app);
    draw(&mut app, 120);
    app.widget_event(WidgetEvent::Key(KeyCode::Char('/').into()));
    app.widget_event(WidgetEvent::Paste("notes".into()));
    app.widget_event(WidgetEvent::Key(KeyCode::Enter.into()));
    let stale = app.router.current_mut().state.preview.begin();
    app.router.current_mut().state.preview.begin();
    assert!(
        !app.router
            .current_mut()
            .state
            .preview
            .complete(stale, Ok("obsolete".into()))
    );
    app.focus_pane(DETAILS);
    app.open(root.join("notes"));
    settle(&mut app);
    assert_eq!(app.router.current().route().0, root.join("notes"));
    app.action(Action::Back);
    settle(&mut app);
    assert_eq!(app.router.current().route().0, root);
    assert_eq!(app.active(), DETAILS);
    assert_eq!(
        app.router
            .current()
            .state
            .files
            .session
            .picker
            .query
            .value(),
        "notes"
    );
    assert_eq!(app.router.current().state.selected().unwrap().name, "notes");
    app.action(Action::Forward);
    assert_eq!(app.active(), FILES);
}
#[test]
fn invalid_bookmark_settings_leave_all_directory_visits_untouched() {
    let demo = fs::demo().unwrap();
    let mut app = App::new(demo.path().to_owned(), None, None).unwrap();
    app.router
        .goto(Directory(demo.path().join("notes")), &Catalog)
        .unwrap();
    assert!(app.router.back());
    let current = app.router.current_id();
    let focus = app.screens.focus.context();
    let theme = app.configuration.session().theme();
    let bookmarks = app.bookmark_table.options();
    for (visit, query) in app.router.screens_mut().zip(["first", "second"]) {
        visit.state.files.session.picker.query.set(query);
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
    assert_eq!(app.router.current_id(), current);
    assert!(app.router.can_go_forward());
    assert_eq!(app.screens.focus.context(), focus);
    assert_ne!(app.screens.screen.title().value, "Changed");
    assert_eq!(app.configuration.session().theme(), theme);
    assert_eq!(app.configuration.configuration().theme(theme.color), theme);
    assert_eq!(app.bookmark_table.options(), bookmarks);
    for (visit, query) in app.router.history().zip(["first", "second"]) {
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
    let mut app = App::new(demo.path().to_owned(), None, Some(path.clone())).unwrap();
    settle(&mut app);
    assert_eq!(app.router.current().state.selected().unwrap().name, "notes");
    let before = app
        .router
        .current()
        .state
        .files
        .session
        .picker
        .items()
        .len();
    app.action(Action::Custom("hidden"));
    assert_eq!(
        app.router
            .current()
            .state
            .files
            .session
            .picker
            .items()
            .len(),
        before + 1
    );
    app.action(Action::Custom("bookmark"));
    assert_eq!(fs::Bookmarks::read(&path).unwrap().paths, vec![demo.path()]);
    app.action(Action::Custom("bookmark"));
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
    assert!(!app.router.current().state.files.options().sorting);
    assert!(!app.router.current().state.files.options().filtering);
    assert!(draw(&mut app, 120).contains("preview"));
}
#[test]
fn missing_directory_errors_stay_in_the_pane_and_leave_navigation_available() {
    let demo = fs::demo().unwrap();
    let mut app = App::new(demo.path().join("missing"), None, None).unwrap();
    settle(&mut app);
    assert!(app.router.current().state.listing.error().is_some());
    assert!(draw(&mut app, 120).contains("Failed"));
    app.action(Action::Parent);
    settle(&mut app);
    assert!(app.router.current().state.listing.error().is_none());
    assert_eq!(app.router.current().route().0, demo.path());
}

#[test]
fn malformed_bookmarks_are_not_overwritten() {
    let demo = fs::demo().unwrap();
    let state = tempfile::tempdir().unwrap();
    let path = state.path().join("bookmarks.json");
    stdfs::write(&path, "broken document").unwrap();
    let mut app = App::new(demo.path().to_owned(), None, Some(path.clone())).unwrap();
    app.toggle_bookmark();
    assert_eq!(stdfs::read_to_string(path).unwrap(), "broken document");
    assert!(
        app.error
            .as_deref()
            .unwrap()
            .contains("Cannot read bookmarks")
    );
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
}

#[test]
fn custom_layout_can_start_without_the_file_list() {
    let demo = fs::demo().unwrap();
    let config = demo.path().join("ui.myr");
    stdfs::write(&config, "screen browser [ preview ]").unwrap();
    let mut app = App::new(demo.path().to_owned(), Some(config), None).unwrap();
    settle(&mut app);
    assert!(draw(&mut app, 100).contains("preview"));
    assert_eq!(app.active(), PREVIEW);
}

#[test]
fn utility_commands_keep_arguments_and_help_does_not_add_directory_history() {
    let demo = fs::demo().unwrap();
    let mut app = App::new(demo.path().to_owned(), None, None).unwrap();
    settle(&mut app);
    draw(&mut app, 120);
    let visit = app.router.current_id();
    app.focus_pane(PREVIEW);
    app.focus_pane(HELP);
    app.widget_event(WidgetEvent::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), PREVIEW);
    assert_eq!(app.router.current_id(), visit);
    app.focus_pane(COMMANDS);
    app.widget_event(WidgetEvent::Paste("cd notes".into()));
    app.widget_event(WidgetEvent::Key(KeyCode::Enter.into()));
    settle(&mut app);
    assert_eq!(app.router.current().route().0, demo.path().join("notes"));
    app.action(Action::Back);
    settle(&mut app);
    assert_eq!(app.router.current_id(), visit);
}

#[test]
fn utility_only_startup_still_offers_application_commands() {
    let demo = fs::demo().unwrap();
    let config = tempfile::tempdir().unwrap();
    let path = config.path().join("ui.myr");
    stdfs::write(&path, "screen browser {floating: []} [help commands]").unwrap();
    let mut app = App::new(demo.path().to_owned(), Some(path), None).unwrap();
    settle(&mut app);
    assert!(draw(&mut app, 120).contains("Quit"));
    app.focus_pane(COMMANDS);
    app.widget_event(WidgetEvent::Paste("q!".into()));
    app.widget_event(WidgetEvent::Key(KeyCode::Enter.into()));
    assert!(app.quit);
}

#[test]
fn framework_picker_discovery_commands_and_quit_do_not_reach_file_widgets() {
    use myr::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let demo = fs::demo().unwrap();
    let mut app = App::new(demo.path().to_owned(), None, None).unwrap();
    settle(&mut app);
    app.terminal_size = Size::new(120, 32);
    let selected = app
        .router
        .current()
        .state
        .files
        .session
        .picker
        .rows
        .current()
        .cloned();
    app.action(Action::Custom("theme"));
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char('j').into()));
    let catalog = app.current_actions();
    assert!(
        catalog
            .entries
            .iter()
            .any(|a| a.action == Action::Custom("themePaletteDown"))
    );
    assert!(!catalog.entries.iter().any(|a| a.action == Action::Sort));
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char('?').into()));
    assert_eq!(app.active(), HELP);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), myr::theme::THEMES);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char(':').into()));
    assert_eq!(app.active(), COMMANDS);
    terminal::dispatch(&mut app, Event::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), myr::theme::THEMES);
    app.widget_event(WidgetEvent::Action(Action::Filter, 1));
    terminal::dispatch(&mut app, Event::Paste("slate".into()));
    assert_eq!(app.context().mode, myr::focus::Mode::Filter);
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    );
    assert!(app.quit);
    assert_eq!(
        app.router
            .current()
            .state
            .files
            .session
            .picker
            .rows
            .current()
            .cloned(),
        selected
    );
}

#[test]
fn configured_pane_chooser_changes_focus_without_creating_a_directory_visit() {
    let demo = fs::demo().unwrap();
    let mut app = App::new(demo.path().to_owned(), None, None).unwrap();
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
    app.terminal_size = Size::new(100, 32);
    let visit = app.router.current_id();
    let selected = app
        .router
        .current()
        .state
        .files
        .session
        .picker
        .rows
        .current()
        .cloned();
    app.action(Action::Custom("panes"));
    terminal::dispatch(&mut app, Event::Key(KeyCode::Char('/').into()));
    terminal::dispatch(&mut app, Event::Paste("bookmarks".into()));
    assert_eq!(app.active(), myr::pane::PANE_CHOOSER);
    assert!(app.host.floating().is_none());
    terminal::dispatch(&mut app, Event::Key(KeyCode::Enter.into()));
    terminal::dispatch(&mut app, Event::Key(KeyCode::Enter.into()));
    assert_eq!(app.active(), BOOKMARKS);
    assert_eq!(app.host.floating(), Some(BOOKMARKS));
    assert_eq!(app.router.current_id(), visit);
    assert_eq!(
        app.router
            .current()
            .state
            .files
            .session
            .picker
            .rows
            .current()
            .cloned(),
        selected
    );
    app.action(Action::Custom("panes"));
    terminal::dispatch(&mut app, Event::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), BOOKMARKS);
}

#[test]
fn documented_browser_layout_preserves_preview_and_bookmark_widgets() {
    let demo = fs::demo().unwrap();
    let mut app = App::new(demo.path().to_owned(), None, None).unwrap();
    settle(&mut app);
    let doc = layout::parse("files.myr", include_str!("../../../examples/files.myr")).unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    let output = draw(&mut app, 120);
    assert!(output.contains("bookmarks"));
    assert!(output.contains("preview"));
    app.focus_pane(PREVIEW);
    app.widget_event(WidgetEvent::Action(Action::Last, 1));
    draw(&mut app, 45);
    app.focus_pane(PREVIEW);
    assert_eq!(app.host.floating(), Some(PREVIEW));
    assert!(draw(&mut app, 45).contains("preview"));
}

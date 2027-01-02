use super::*;

fn selected(app: &App) -> &str {
    &app.screens.current().state.selected().unwrap().name
}

fn path_row(screen: &str) -> &str {
    screen
        .lines()
        .nth(2)
        .unwrap()
        .split('│')
        .nth(1)
        .unwrap()
        .trim()
}

#[test]
fn history_jumps_to_the_exact_visit_and_keeps_forward_history() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::demo(demo.path().to_owned(), None));
    settle(&mut app);
    let first = app.screens.current_id();
    assert_eq!(path_row(&draw(&mut app, 120)), ".");
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("notes".into()));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('l'));
    settle(&mut app);
    let notes = app.screens.current_id();
    press(&mut app, KeyCode::Char('h'));
    settle(&mut app);
    let second = app.screens.current_id();
    assert_ne!(second, first);
    let browser = draw_at(&mut app, 80, 24);
    assert_eq!(path_row(&browser), ".");
    assert!(!browser.contains("┌ history "));
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.ui.host.floating(), Some(HISTORY));
    assert_eq!(app.history.selected(), Some(&notes));
    assert!(draw(&mut app, 120).contains("Enter jump to ./notes"));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_eq!(app.screens.current_id(), first);
    assert_eq!(app.active(), FILES);
    assert_eq!(app.screens.history().count(), 3);
    assert_eq!(selected(&app), "notes");
    let screen = draw(&mut app, 120);
    assert!(screen.contains("Filter: notes"));
    assert_eq!(path_row(&screen), ".");
    app.action(Action::Forward, 1);
    settle(&mut app);
    assert_eq!(app.screens.current_id(), notes);
    app.action(Action::Forward, 1);
    assert_eq!(app.screens.current_id(), second);
    assert_eq!(app.active(), FILES);
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.active(), HISTORY);
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("notes".into()));
    let filtering = draw(&mut app, 120);
    assert!(filtering.contains("└ / notes"), "{filtering}");
    assert!(!filtering.contains("/ Filter: notes"), "{filtering}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.history.selected(), Some(&notes));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), FILES);
    assert_eq!(app.history.query(), "");
    assert_eq!(app.history.selected(), Some(&notes));
}

#[test]
fn visits_share_unchanged_files_and_restore_independent_views_even_after_a_failed_read() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("files");
    let moved = temp.path().join("moved");
    let child = root.join("child");
    stdfs::create_dir_all(&child).unwrap();
    stdfs::write(root.join("first"), "one").unwrap();
    stdfs::write(root.join("second"), "two").unwrap();
    let mut app = ready(App::new(root.clone(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    let first = app.screens.current_id();
    let snapshot = app.screens.current().state.listing.value().unwrap().clone();
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("first".into()));
    press(&mut app, KeyCode::Enter);
    app.navigate(Directory(child));
    settle(&mut app);
    assert!(
        app.screens
            .state_mut(first)
            .unwrap()
            .files
            .rows()
            .ids()
            .is_empty()
    );
    app.navigate(Directory(root.clone()));
    settle(&mut app);
    let second = app.screens.current_id();
    assert!(Arc::ptr_eq(
        &snapshot,
        app.screens.current().state.listing.value().unwrap()
    ));
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("second".into()));
    press(&mut app, KeyCode::Enter);
    assert_eq!(selected(&app), "second");

    stdfs::rename(&root, &moved).unwrap();
    app.change_visit(ScreenNavigation::Jump(first));
    settle(&mut app);
    assert!(app.screens.current().state.listing.error().is_some());
    assert_eq!(selected(&app), "first");
    assert!(draw(&mut app, 120).contains("Filter: first"));

    stdfs::rename(&moved, &root).unwrap();
    stdfs::remove_file(root.join("first")).unwrap();
    app.refresh();
    settle(&mut app);
    assert!(app.screens.current().state.selected().is_none());
    app.change_visit(ScreenNavigation::Jump(second));
    settle(&mut app);
    assert_eq!(selected(&app), "second");
    assert!(draw(&mut app, 120).contains("Filter: second"));
    assert_eq!(
        app.screens
            .current()
            .state
            .listing
            .value()
            .unwrap()
            .entries
            .len(),
        2
    );
}

#[test]
fn path_is_independent_of_back_and_forward_visits() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::demo(demo.path().to_owned(), None));
    for name in ["notes", "src", "notes", "src", "notes", "src"] {
        app.navigate(Directory(demo.path().join(name)));
    }
    for _ in 0..4 {
        app.action(Action::Back, 1);
    }
    settle(&mut app);
    for width in [76, 22] {
        assert_eq!(path_row(&draw_at(&mut app, width, 20)), "./src");
    }
}

fn click(app: &mut App, column: u16, row: u16) {
    use myr::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    terminal::dispatch(
        app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }),
    );
}

#[test]
fn path_clicks_open_ancestors_and_respect_modal_input() {
    let demo = fs::demo().unwrap();
    let nested = demo.path().join("notes/山/project/src");
    stdfs::create_dir_all(&nested).unwrap();
    let mut app = ready(App::demo(demo.path().to_owned(), None));
    app.navigate(Directory(nested));
    settle(&mut app);
    let visit = app.screens.current_id();
    assert_eq!(path_row(&draw(&mut app, 120)), "./notes/山/project/src");
    press(&mut app, KeyCode::Char('/'));
    click(&mut app, 2, 2);
    assert_eq!(app.screens.current_id(), visit);
    press(&mut app, KeyCode::Esc);
    assert_eq!(path_row(&draw(&mut app, 22)), "./…/山/project/src");
    click(&mut app, 4, 2);
    click(&mut app, 18, 2);
    assert_eq!(app.screens.current_id(), visit);
    click(&mut app, 7, 2);
    settle(&mut app);
    assert_eq!(
        app.screens.current().route().0,
        demo.path().join("notes/山")
    );
    assert_eq!(selected(&app), "project");
    draw(&mut app, 120);
    click(&mut app, 2, 2);
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, demo.path());
    assert_eq!(selected(&app), "notes");
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    assert_eq!(
        app.screens.current().route().0,
        demo.path().join("notes/山")
    );
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    assert_eq!(app.screens.current_id(), visit);
}

#[test]
fn compact_history_closes_without_navigating_and_escape_tracks_real_visits() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::demo(demo.path().to_owned(), None));
    settle(&mut app);
    draw(&mut app, 44);
    app.open(demo.path().join("notes"));
    settle(&mut app);
    let notes = app.screens.current_id();
    app.navigate(Directory(demo.path().join("src")));
    settle(&mut app);
    let src = app.screens.current_id();
    let screen = draw(&mut app, 44);
    assert_eq!(path_row(&screen), "./src");
    press(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("history".into()));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.ui.host.floating(), Some(HISTORY));
    draw(&mut app, 44);
    assert_eq!(app.history.selected(), Some(&notes));
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(app.history.selected(), Some(&src));
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("notes".into()));
    assert_eq!(app.history.selected(), Some(&notes));
    assert_eq!(path_row(&draw(&mut app, 44)), "./src");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.history.selected(), Some(&src));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), FILES);
    assert_eq!(app.screens.current_id(), src);
    press(&mut app, KeyCode::Char('/'));
    assert_eq!(path_row(&draw(&mut app, 44)), "./src");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current_id(), src);
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    assert_eq!(app.screens.current_id(), notes);
    assert_eq!(path_row(&draw(&mut app, 44)), "./notes");
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, demo.path());
    assert_eq!(path_row(&draw(&mut app, 44)), ".");
}

#[test]
fn path_is_relative_to_launch_even_after_visiting_parents_and_siblings() {
    let root = tempfile::tempdir().unwrap();
    let start = root.path().join("project-a/src");
    let sibling = root.path().join("project-b/src");
    stdfs::create_dir_all(start.join("child")).unwrap();
    stdfs::create_dir_all(&sibling).unwrap();
    let mut app = ready(App::new(start, None, None));
    settle(&mut app);
    let launch = app.screens.current_id();
    let wide = draw(&mut app, 120);
    assert_eq!(wide.lines().next().unwrap().trim_end(), "myr files");
    assert_eq!(path_row(&wide), ".");
    for (key, expected) in [('l', "./child"), ('h', "."), ('h', ".."), ('h', "../..")] {
        press(&mut app, KeyCode::Char(key));
        settle(&mut app);
        assert_eq!(path_row(&draw(&mut app, 42)), expected);
    }
    app.on_command(Action::Custom("cd"), "project-b/src".into());
    settle(&mut app);
    assert_eq!(app.screens.current().route().0, sibling);
    for key in ['s', 'v'] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(path_row(&draw(&mut app, 42)), "../../project-b/src");
        press(&mut app, KeyCode::Esc);
    }
    draw(&mut app, 42);
    click(&mut app, 2, 2);
    settle(&mut app);
    assert_eq!(
        app.screens.current().route().0,
        root.path().join("project-a")
    );
    for expected in ["../../project-b/src", "../..", "..", ".", "./child", "."] {
        press(&mut app, KeyCode::Esc);
        settle(&mut app);
        assert_eq!(path_row(&draw(&mut app, 42)), expected);
    }
    assert_eq!(app.screens.current_id(), launch);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current_id(), launch);
}

#[test]
fn file_controls_share_the_bottom_border_with_the_filter_editor() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::demo(demo.path().to_owned(), None));
    settle(&mut app);
    let small = draw_at(&mut app, 22, 8);
    assert_eq!(path_row(&small), ".");
    assert!(small.contains(selected(&app)), "{small}");
    assert!(small.contains("└ / Filter · s Sort ─┘"));
    let screen = draw_at(&mut app, 64, 20);
    let lines: Vec<_> = screen.lines().collect();
    assert!(lines[1].starts_with("┌ files "));
    assert_eq!(path_row(&screen), ".");
    assert!(lines[3].contains("Name"));
    let edge = lines.len() - 3;
    assert!(lines[edge].starts_with("└ / Filter: — · s Sort: Name ↑ ─"));
    assert!(lines[edge].ends_with('┘'));
    assert!(lines[edge + 1].is_empty());
    click(&mut app, 2, (edge + 1) as u16);
    assert_eq!(app.controls().context().mode, Mode::Normal);
    click(&mut app, 2, edge as u16);
    assert_eq!(app.controls().context().mode, Mode::Filter);
    terminal::dispatch(&mut app, Event::Paste("notes".into()));
    let editing = draw_at(&mut app, 64, 20);
    assert!(editing.lines().nth(edge).unwrap().starts_with("└ / notes"));
    assert!(!editing.contains("s Sort"));
    press(&mut app, KeyCode::Enter);
    let filtered = draw_at(&mut app, 64, 20);
    let border = filtered.lines().nth(edge).unwrap();
    assert!(border.contains("/ Filter: notes · s Sort: Name ↑"));
    click(
        &mut app,
        border.chars().position(|c| c == 'S').unwrap() as u16,
        edge as u16,
    );
    assert!(app.screens.current().state.files.sort_is_open());
    press(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app), "notes");
}

#[test]
fn up_selects_the_child_and_escape_traverses_visits() {
    let root = tempfile::tempdir().unwrap();
    stdfs::create_dir(root.path().join("aaa")).unwrap();
    let child = root.path().join("second");
    stdfs::create_dir(&child).unwrap();
    let mut app = ready(App::new(child.clone(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    let first = app.screens.current_id();
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current_id(), first);

    press(&mut app, KeyCode::Char('h'));
    settle(&mut app);
    draw(&mut app, 120);
    let parent = app.screens.current_id();
    assert_eq!(app.screens.current().route().0, root.path());
    assert_eq!(selected(&app), "second");
    for (key, pane) in [('H', FILES), ('L', PREVIEW), ('H', FILES)] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(app.active(), pane);
        assert_eq!(app.screens.current_id(), parent);
        assert_eq!(selected(&app), "second");
    }

    press(&mut app, KeyCode::Char('l'));
    settle(&mut app);
    draw(&mut app, 120);
    assert_eq!(app.screens.current().route().0, child);
    assert_ne!(app.screens.current_id(), first);

    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    draw(&mut app, 120);
    assert_eq!(app.screens.current_id(), parent);
    assert_eq!(selected(&app), "second");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current_id(), first);
}

#[test]
fn enter_opens_files_but_lowercase_l_only_enters_directories() {
    let demo = fs::demo().unwrap();
    for width in [120, 40] {
        let mut app = ready(App::demo(demo.path().to_owned(), None));
        app.opener = desktop::Opener::new("/missing/test-opener");
        draw(&mut app, width);
        settle(&mut app);
        let screen = draw(&mut app, width);
        if width == 120 {
            assert!(screen.contains("Enter open"), "{screen}");
        }
        let visit = app.screens.current_id();
        let file = selected(&app).to_owned();
        press(&mut app, KeyCode::Char('/'));
        press(&mut app, KeyCode::Enter);
        assert!(app.ui.error().is_none());
        for key in [KeyCode::Char('l'), KeyCode::Enter] {
            press(&mut app, key);
            if key == KeyCode::Enter {
                assert!(app.ui.error().unwrap().contains("/missing/test-opener"));
            } else {
                assert!(app.ui.error().is_none());
            }
            assert_eq!(app.active(), FILES, "{key:?} on {file} at {width} columns");
            assert!(app.ui.host.floating().is_none());
            assert_eq!(app.screens.current_id(), visit);
            assert_eq!(selected(&app), file);
        }
        press(&mut app, KeyCode::Char('v'));
        assert_eq!(app.active(), PREVIEW);
    }
}

#[test]
fn switching_to_hl_keeps_lowercase_directory_controls() {
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join("folder");
    stdfs::create_dir(&child).unwrap();
    let mut app = ready(App::new(child.clone(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("navigationKeys hl".into()));
    press(&mut app, KeyCode::Enter);
    app.tick(Instant::now());
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('h'));
    settle(&mut app);
    draw(&mut app, 120);
    assert_eq!(selected(&app), "folder");
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.screens.current().route().0, child);
}

#[test]
fn parent_command_reveals_a_hidden_child_and_escape_leaves_preview_first() {
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join(".hidden");
    stdfs::create_dir(&child).unwrap();
    let mut app = ready(App::new(child.clone(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("parent".into()));
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    draw(&mut app, 120);
    assert_eq!(selected(&app), ".hidden");
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(app.active(), PREVIEW);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), FILES);
    assert_eq!(app.screens.current().route().0, root.path());
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current().route().0, child);
}

#[test]
fn changing_directories_retires_both_reads_and_back_gets_fresh_content() {
    let root = tempfile::tempdir().unwrap();
    let empty = root.path().join("empty");
    stdfs::create_dir(&empty).unwrap();
    let file = root.path().join("note.txt");
    stdfs::write(&file, "old contents").unwrap();
    let mut app = ready(App::new(root.path().to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(selected(&app), "note.txt");
    let origin = app.screens.current_id();
    app.refresh();
    app.tick(Instant::now());
    app.navigate(Directory(empty));
    let old = &app.screens.state_mut(origin).unwrap();
    assert!(!old.listing.loading());
    assert!(!old.preview.loading());
    assert!(app.preview_worker.pending().is_none());
    settle(&mut app);
    assert!(app.screens.current().state.preview.value().is_none());

    stdfs::write(file, "revised contents").unwrap();
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    assert_eq!(app.screens.current_id(), origin);
    assert_eq!(selected(&app), "note.txt");
    assert!(draw(&mut app, 120).contains("revised contents"));
}

#[test]
fn demo_starts_with_a_preview_and_refresh_respects_the_new_selection() {
    let demo = fs::demo().unwrap();
    let mut app = ready(App::demo(demo.path().to_owned(), None));
    draw(&mut app, 120);
    settle(&mut app);
    if cfg!(feature = "kitty") && app.ui.runtime.session().graphics().is_enabled() {
        assert_eq!(selected(&app), "sunset.png");
        assert!(
            app.screens
                .current()
                .state
                .preview
                .value()
                .unwrap()
                .is_picture()
        );
    } else {
        assert_eq!(selected(&app), "README.md");
    }
    press(&mut app, KeyCode::Char('k'));
    let next = selected(&app).to_string();
    press(&mut app, KeyCode::Char('r'));
    settle(&mut app);
    assert_eq!(selected(&app), next);
}

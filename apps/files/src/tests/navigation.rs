use super::*;

fn selected(app: &App) -> &str {
    &app.router.current().state.selected().unwrap().name
}

#[test]
fn history_jumps_to_the_exact_visit_and_keeps_forward_history() {
    let demo = fs::demo().unwrap();
    let mut app = App::demo(demo.path().to_owned(), None).unwrap();
    settle(&mut app);
    let first = app.router.current_id();
    assert!(!draw(&mut app, 120).contains("Esc back to"));
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("notes".into()));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('l'));
    settle(&mut app);
    let notes = app.router.current_id();
    press(&mut app, KeyCode::Char('h'));
    settle(&mut app);
    let second = app.router.current_id();
    assert_ne!(second, first);
    let browser = draw_at(&mut app, 80, 24);
    assert!(browser.contains("Esc back to demo / notes"), "{browser}");
    assert!(
        browser
            .lines()
            .any(|row| row.contains("notes/") && row.contains("Back"))
    );
    assert!(
        browser
            .lines()
            .any(|row| row.contains("demo /") && row.contains("Current"))
    );
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.active(), HISTORY);
    assert_eq!(app.history.selected(), Some(&notes));
    assert!(draw(&mut app, 120).contains("Enter jump to demo / notes"));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_eq!(app.router.current_id(), first);
    assert_eq!(app.active(), FILES);
    assert_eq!(app.router.history().count(), 3);
    assert_eq!(selected(&app), "notes");
    let screen = draw(&mut app, 120);
    assert!(screen.contains("Filter: notes") && screen.contains("Forward"));
    assert!(!screen.contains("Esc back to"));
    app.action(Action::Forward, 1);
    settle(&mut app);
    assert_eq!(app.router.current_id(), notes);
    app.action(Action::Forward, 1);
    assert_eq!(app.router.current_id(), second);
    assert_eq!(app.active(), FILES);
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(app.active(), HISTORY);
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("notes".into()));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.history.selected(), Some(&notes));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), FILES);
    assert_eq!(app.history.query(), "");
    assert_eq!(app.history.selected(), Some(&notes));
}

#[test]
fn back_stays_visible_when_forward_visits_fill_the_pane() {
    let demo = fs::demo().unwrap();
    let mut app = App::demo(demo.path().to_owned(), None).unwrap();
    for name in ["notes", "src", "notes", "src", "notes", "src"] {
        app.navigate(Directory(demo.path().join(name)));
    }
    for _ in 0..4 {
        app.action(Action::Back, 1);
    }
    settle(&mut app);
    let screen = draw_at(&mut app, 76, 20);
    for (folder, marker) in [
        ("notes/", "Forward"),
        ("src/", "Current"),
        ("notes/", "Back"),
    ] {
        assert!(
            screen
                .lines()
                .any(|line| line.contains(folder) && line.contains(marker)),
            "{screen}"
        );
    }
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("src".into()));
    press(&mut app, KeyCode::Enter);
    assert!(!draw_at(&mut app, 76, 20).contains("Back"));
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(app.active(), FILES);
    assert!(draw_at(&mut app, 76, 20).contains("Back"));
}

#[test]
fn compact_history_closes_without_navigating_and_escape_tracks_real_visits() {
    let demo = fs::demo().unwrap();
    let mut app = App::demo(demo.path().to_owned(), None).unwrap();
    settle(&mut app);
    draw(&mut app, 44);
    app.open(demo.path().join("notes"));
    settle(&mut app);
    let notes = app.router.current_id();
    app.navigate(Directory(demo.path().join("src")));
    settle(&mut app);
    let src = app.router.current_id();
    let screen = draw(&mut app, 44);
    assert!(
        screen.contains("Esc back to demo / notes · o history"),
        "{screen}"
    );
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
    assert!(!draw(&mut app, 44).contains("Esc back to"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.history.selected(), Some(&src));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), FILES);
    assert_eq!(app.router.current_id(), src);
    press(&mut app, KeyCode::Char('/'));
    assert!(!draw(&mut app, 44).contains("Esc back to"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current_id(), src);
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    assert_eq!(app.router.current_id(), notes);
    assert!(draw(&mut app, 44).contains("Esc back to demo / · o history"));
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    assert_eq!(app.router.current().route().0, demo.path());
    assert!(!draw(&mut app, 44).contains("Esc back to"));
}

#[test]
fn back_hint_keeps_directory_context_and_disappears_during_other_actions() {
    let root = tempfile::tempdir().unwrap();
    let projects = root
        .path()
        .join("a-long-parent-directory-name-for-a-narrow-terminal");
    let previous = projects.join("project-a/src");
    let next = projects.join("project-b/src");
    stdfs::create_dir_all(&previous).unwrap();
    stdfs::create_dir_all(&next).unwrap();
    let mut app = App::new(previous, None, None).unwrap();
    settle(&mut app);
    draw(&mut app, 42);
    app.navigate(Directory(next));
    settle(&mut app);
    let screen = draw(&mut app, 42);
    assert!(screen.contains("…/project-b/src"));
    assert!(screen.contains("Esc back to …/project-a/src"));
    press(&mut app, KeyCode::Char('s'));
    assert!(!draw(&mut app, 42).contains("Esc back to"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('v'));
    assert!(!draw(&mut app, 42).contains("Esc back to"));
    press(&mut app, KeyCode::Esc);
    assert!(draw(&mut app, 42).contains("Esc back to …/project-a/src"));
}

#[test]
fn up_selects_the_child_and_escape_traverses_visits() {
    let root = tempfile::tempdir().unwrap();
    stdfs::create_dir(root.path().join("aaa")).unwrap();
    let child = root.path().join("second");
    stdfs::create_dir(&child).unwrap();
    let mut app = App::new(child.clone(), None, None).unwrap();
    settle(&mut app);
    draw(&mut app, 120);
    let first = app.router.current_id();
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current_id(), first);

    press(&mut app, KeyCode::Char('h'));
    settle(&mut app);
    draw(&mut app, 120);
    let parent = app.router.current_id();
    assert_eq!(app.router.current().route().0, root.path());
    assert_eq!(selected(&app), "second");
    for (key, pane) in [('H', FILES), ('L', PREVIEW), ('H', FILES)] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(app.active(), pane);
        assert_eq!(app.router.current_id(), parent);
        assert_eq!(selected(&app), "second");
    }

    press(&mut app, KeyCode::Char('l'));
    settle(&mut app);
    draw(&mut app, 120);
    assert_eq!(app.router.current().route().0, child);
    assert_ne!(app.router.current_id(), first);

    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    draw(&mut app, 120);
    assert_eq!(app.router.current_id(), parent);
    assert_eq!(selected(&app), "second");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current_id(), first);
}

#[test]
fn file_activation_keeps_focus_and_selection_in_files() {
    let demo = fs::demo().unwrap();
    for width in [120, 40] {
        let mut app = App::demo(demo.path().to_owned(), None).unwrap();
        draw(&mut app, width);
        settle(&mut app);
        draw(&mut app, width);
        let visit = app.router.current_id();
        let file = selected(&app).to_owned();
        for key in [KeyCode::Char('l'), KeyCode::Enter] {
            press(&mut app, key);
            assert_eq!(app.active(), FILES, "{key:?} on {file} at {width} columns");
            assert!(app.ui.host.floating().is_none());
            assert_eq!(app.router.current_id(), visit);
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
    let mut app = App::new(child.clone(), None, None).unwrap();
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
    assert_eq!(app.router.current().route().0, child);
}

#[test]
fn parent_command_reveals_a_hidden_child_and_escape_leaves_preview_first() {
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join(".hidden");
    stdfs::create_dir(&child).unwrap();
    let mut app = App::new(child.clone(), None, None).unwrap();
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
    assert_eq!(app.router.current().route().0, root.path());
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current().route().0, child);
}

#[test]
fn demo_starts_with_a_preview_and_refresh_respects_the_new_selection() {
    let demo = fs::demo().unwrap();
    let mut app = App::demo(demo.path().to_owned(), None).unwrap();
    draw(&mut app, 120);
    settle(&mut app);
    if cfg!(feature = "kitty") && app.ui.runtime.session().graphics().is_enabled() {
        assert_eq!(selected(&app), "sunset.png");
        assert!(
            app.router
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

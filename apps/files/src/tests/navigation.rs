use super::*;

fn selected(app: &App) -> &str {
    &app.router.current().state.selected().unwrap().name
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

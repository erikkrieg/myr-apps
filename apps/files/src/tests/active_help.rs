use super::*;

#[test]
fn filter_takes_text_keys_without_advertising_help_or_hiding_editor_errors() {
    let root = tempfile::tempdir().unwrap();
    stdfs::write(root.path().join("report.txt"), "example").unwrap();
    stdfs::write(root.path().join(".hidden"), "example").unwrap();
    let mut app = ready(App::new(root.path().to_owned(), None, None));
    settle(&mut app);
    let initial = draw(&mut app, 120);
    assert!(
        initial.contains("1 entry · dotfiles hidden · ? help"),
        "{initial}"
    );
    press(&mut app, KeyCode::Char('e'));
    assert!(
        app.next_editor_request(|| Err(std::io::Error::other("Editor unavailable")))
            .is_none()
    );
    press(&mut app, KeyCode::Char('/'));
    for c in ['?', 's', 'h', 'l', 'H', 'L', '.'] {
        press(&mut app, KeyCode::Char(c));
    }
    assert_eq!(app.active(), FILES);
    let state = &app.screens.current().state;
    assert_eq!(state.files.session.picker.query.value(), "?shlHL.");
    assert!(!state.show_hidden);
    let small = draw_at(&mut app, 22, 9);
    assert!(
        small.contains("Editor unavailable") && small.contains("FILTER"),
        "{small}"
    );
    let filtered = draw(&mut app, 120);
    assert!(
        filtered.contains("0 entries · dotfiles hidden"),
        "{filtered}"
    );
    assert!(
        filtered.contains("Enter apply filter · Esc cancel"),
        "{filtered}"
    );
    assert!(!filtered.contains("? help"), "{filtered}");
    assert!(!filtered.contains("Use .") && !filtered.contains(". show dotfiles"));

    press(&mut app, KeyCode::Esc);
    let normal = draw(&mut app, 120);
    assert!(
        normal.contains("report.txt") && normal.contains("? help"),
        "{normal}"
    );
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.active(), HELP);
    assert!(draw(&mut app, 120).contains("Sort by column"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), FILES);
}

#[test]
fn help_and_sort_follow_the_entered_pane_after_a_profile_switch() {
    let root = tempfile::tempdir().unwrap();
    stdfs::write(root.path().join("report.txt"), "example").unwrap();
    let config = root.path().join(".ui.myr");
    let mut app = ready(App::new(root.path().to_owned(), Some(config.clone()), None));
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("navigationKeys escapeEnter".into()));
    press(&mut app, KeyCode::Enter);
    assert!(terminal::tick_configured(&mut app, Instant::now()));
    assert!(
        stdfs::read_to_string(config)
            .unwrap()
            .contains("escapeEnter")
    );
    let screen = draw(&mut app, 120);
    assert!(screen.contains("SCREEN · NORMAL · 1 entry ·"), "{screen}");
    let offers_sort = |app: &mut App| {
        app.current_actions()
            .entries
            .iter()
            .any(|entry| entry.action == Action::Sort)
    };
    assert!(!offers_sort(&mut app));
    press(&mut app, KeyCode::Enter);
    let entered = draw(&mut app, 120);
    assert!(entered.contains("PANE · NORMAL") && entered.contains("? help"));
    assert!(offers_sort(&mut app));
    press(&mut app, KeyCode::Char('?'));
    assert!(draw(&mut app, 120).contains("Sort by column"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("sort".into()));
    let prompt = draw(&mut app, 120);
    assert!(prompt.contains("Enter run · Esc cancel"), "{prompt}");
    assert!(!prompt.contains("? help"));
    press(&mut app, KeyCode::Enter);
    assert!(draw(&mut app, 120).contains("ascending"));
    press(&mut app, KeyCode::Esc);
    assert!(draw(&mut app, 120).contains("PANE · NORMAL"));
}

#[test]
fn empty_bookmarks_do_not_offer_a_bookmark_key_while_filtering() {
    let root = tempfile::tempdir().unwrap();
    let mut app = ready(App::new(root.path().to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.active(), BOOKMARKS);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Char('B'));
    assert_eq!(app.bookmark_table.session.picker.query.value(), "B");
    assert!(app.bookmarks.paths.is_empty());
    let filtered = draw(&mut app, 120);
    assert!(!filtered.contains("Press B") && !filtered.contains("B bookmark directory"));
    assert!(!filtered.contains("? help"));
    press(&mut app, KeyCode::Esc);
    assert!(draw(&mut app, 120).contains("B bookmark directory"));
    press(&mut app, KeyCode::Char('B'));
    assert_eq!(app.bookmarks.paths, vec![root.path()]);
}

#[test]
fn loading_and_failed_listings_do_not_claim_an_empty_directory() {
    let root = tempfile::tempdir().unwrap();
    let mut app = ready(App::new(root.path().join("missing"), None, None));
    assert!(!draw(&mut app, 120).contains("0 entries"));
    settle(&mut app);
    let failed = draw(&mut app, 120);
    assert!(failed.contains("Failed") && !failed.contains("0 entries"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current().route().0, root.path().join("missing"));
    press(&mut app, KeyCode::Char('h'));
    settle(&mut app);
    assert!(draw(&mut app, 120).contains("0 entries"));
    stdfs::write(root.path().join(".hidden"), "example").unwrap();
    press(&mut app, KeyCode::Char('r'));
    settle(&mut app);
    assert!(draw(&mut app, 120).contains(". show dotfiles"));
    press(&mut app, KeyCode::Char('L'));
    assert_eq!(app.active(), PREVIEW);
    press(&mut app, KeyCode::Char('H'));
    assert_eq!(app.active(), FILES);
    assert!(!app.screens.current().state.show_hidden);
    press(&mut app, KeyCode::Char('.'));
    let revealed = draw(&mut app, 120);
    assert!(revealed.contains(".hidden"));
    assert!(revealed.contains("1 entry · dotfiles shown"));
}

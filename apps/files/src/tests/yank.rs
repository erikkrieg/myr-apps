use super::*;
use myr::{clipboard::Content, theme::Role};

#[test]
fn contents_preserve_complete_text_and_refuse_replacements_and_binary_data() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("note.json");
    let text = format!(
        "{{\r\n\t\"name\": \"茶{}\"\r\n}}\r\n",
        "x".repeat(preview::PREVIEW_BYTES)
    );
    stdfs::write(&file, &text).unwrap();
    let entry = || fs::list(dir.path()).unwrap().pop().unwrap();
    let original = entry();
    assert!(
        matches!(preview::contents(&file, original.clone()), Ok(Content::Text(s)) if s == text)
    );
    stdfs::remove_file(&file).unwrap();
    stdfs::write(&file, b"replacement").unwrap();
    assert!(preview::contents(&file, original).is_err());
    for bytes in [b"a\0b".as_slice(), b"\xff"] {
        stdfs::write(&file, bytes).unwrap();
        assert!(preview::contents(&file, entry()).is_err());
    }
    stdfs::File::create(&file)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    assert!(preview::contents(&file, entry()).is_err());
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "run with MYR_NATIVE_CLIPBOARD=0 to isolate the pasteboard"
)]
fn focused_yanks_and_commands_deliver_original_text_and_selected_paths() {
    if cfg!(target_os = "macos") {
        assert_eq!(std::env::var("MYR_NATIVE_CLIPBOARD").as_deref(), Ok("0"));
    }
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("a file.txt");
    let hidden = root.path().join("b.txt");
    let text = "  text\tfrom file\r\n";
    stdfs::write(&path, text).unwrap();
    stdfs::write(&hidden, "other").unwrap();
    let mut app = ready(App::new(root.path().to_owned(), None, None));
    settle(&mut app);
    let command = |app: &mut App, name: &str| {
        press(app, KeyCode::Char(':'));
        terminal::dispatch(app, Event::Paste(name.into()));
        press(app, KeyCode::Enter);
    };
    let copied = |app: &mut App| {
        let start = Instant::now();
        while matches!(app.yanks.feedback(), Some((_, Role::Muted))) {
            assert!(start.elapsed() < Duration::from_secs(3));
            terminal::tick_configured(app, Instant::now());
            std::thread::sleep(Duration::from_millis(2));
        }
        let frame = draw(app, 120);
        app.screens
            .input
            .clipboard()
            .take_copy()
            .unwrap_or_else(|| panic!("{frame}"))
    };
    let screen = draw(&mut app, 120);
    assert!(screen.contains("y copy path"), "{screen}");
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(copied(&mut app), path.to_str().unwrap());
    command(&mut app, "yankName");
    assert_eq!(copied(&mut app), "a file.txt");
    command(&mut app, "yankRelative");
    assert_eq!(copied(&mut app), "./a file.txt");
    let rows = app.router.current_mut().state.files.rows_mut();
    rows.mark(hidden.clone().into());
    rows.mark(path.clone().into());
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Enter);
    command(&mut app, "yank");
    assert_eq!(
        copied(&mut app),
        format!("{}\n{}", path.display(), hidden.display())
    );
    command(&mut app, "yankContents");
    assert_eq!(copied(&mut app), text);
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(app.active(), PREVIEW);
    press(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("from file".into()));
    press(&mut app, KeyCode::Enter);
    assert!(draw(&mut app, 120).contains("[1/1]"));
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(copied(&mut app), text);
    command(&mut app, "yankPath");
    assert_eq!(copied(&mut app), path.to_str().unwrap());
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.active(), DETAILS);
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(copied(&mut app), app.router.current().state.details());
    app.toggle_bookmark();
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.active(), BOOKMARKS);
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(copied(&mut app), root.path().to_str().unwrap());
}

#[test]
fn a_rejected_file_never_yanks_the_rendered_placeholder() {
    let root = tempfile::tempdir().unwrap();
    stdfs::write(root.path().join("binary"), [0, 1, 2]).unwrap();
    let mut app = ready(App::new(root.path().to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(app.active(), PREVIEW);
    press(&mut app, KeyCode::Char('y'));
    let start = Instant::now();
    while !app.poll_yanks() {
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(draw(&mut app, 160).contains("Cannot copy binary"));
    assert!(app.screens.input.clipboard().take_copy().is_none());
}

use super::*;
use myr::{
    event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    render::{Buffer, Surface},
};
use std::fs;

fn chapter(text: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("index.md");
    fs::write(&path, text).unwrap();
    let mut app = App::new(Library::file(path.clone()), Some(Source::File(path)), None).unwrap();
    terminal::dispatch(&mut app, Event::Resize(110, 36));
    (dir, app)
}

fn draw(app: &mut App, width: u16, height: u16) -> Buffer {
    Surface::new(width, height)
        .draw(|frame| terminal::draw(app, frame))
        .clone()
}

fn text(buffer: &Buffer) -> String {
    buffer.content.iter().map(|cell| cell.symbol()).collect()
}

fn key(app: &mut App, code: KeyCode) {
    let modifiers = match code {
        KeyCode::BackTab | KeyCode::Char('N') => KeyModifiers::SHIFT,
        _ => KeyModifiers::NONE,
    };
    terminal::dispatch(app, Event::Key(KeyEvent::new(code, modifiers)));
}

fn history(app: &mut App, key: char) {
    let event = KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL);
    terminal::dispatch(app, Event::Key(event));
}

fn page(app: &App) -> &reader::Reader {
    app.router.current().state.page().unwrap()
}

#[test]
fn resize_and_back_follow_the_chosen_occurrence_by_keyboard_and_mouse() {
    let label = "A long chapter name that wraps at the smaller reading measure 界 e\u{301}";
    let (dir, mut app) = chapter(&format!(
        "# Index\n\n[{label}](Upper.md)\n\n{}[{label}](Lower.md)",
        "Paragraph.\n\n".repeat(9)
    ));
    fs::write(dir.path().join("Upper.md"), "# Upper").unwrap();
    fs::write(dir.path().join("Lower.md"), "# Lower").unwrap();
    draw(&mut app, 110, 36);
    assert_eq!(app.controls().context().mode, Mode::Normal);
    key(&mut app, KeyCode::Char('n'));
    assert!(text(&draw(&mut app, 110, 36)).contains("[2/2] Lower.md"));
    assert!(text(&draw(&mut app, 66, 15)).contains("Lower.md"));
    assert!(page(&app).page > 0);
    key(&mut app, KeyCode::Enter);
    assert_eq!(page(&app).document.title, "Lower");
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 110, 36);
    assert_eq!(page(&app).target(), Some("Lower.md"));
    key(&mut app, KeyCode::Char('N'));
    assert_eq!(page(&app).target(), Some("Upper.md"));
    key(&mut app, KeyCode::Tab);
    assert_eq!(page(&app).target(), Some("Lower.md"));
    key(&mut app, KeyCode::BackTab);
    key(&mut app, KeyCode::Enter);
    assert_eq!(page(&app).document.title, "Upper");
    history(&mut app, 'o');
    let wide = draw(&mut app, 110, 36);
    let cell = wide
        .content
        .iter()
        .rposition(|c| c.symbol() == "界")
        .unwrap();
    terminal::dispatch(
        &mut app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: (cell % 110) as u16 + 1,
            row: (cell / 110) as u16,
            modifiers: KeyModifiers::NONE,
        }),
    );
    assert_eq!(page(&app).document.title, "Lower");
    history(&mut app, 'o');
    let narrow = text(&draw(&mut app, 66, 15));
    assert!(narrow.contains("[1/1] Lower.md") && narrow.contains("e\u{301}"));
    key(&mut app, KeyCode::PageUp);
    let no_links = text(&draw(&mut app, 66, 15));
    assert!(no_links.contains("No links") && no_links.contains("h/l pages"));
    assert!(!no_links.contains("n/N links"));
    let visit = app.router.current_id();
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.router.current_id(), visit);
    assert_eq!(page(&app).target(), None);
}

#[test]
fn escape_closes_contents_then_retraces_links_to_the_filtered_library() {
    let mut app = App::new(Library::demo(), None, None).unwrap();
    let library = app.router.current_id();
    draw(&mut app, 80, 24);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("welcome".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    let welcome = app.router.current_id();
    let screen = text(&draw(&mut app, 80, 24));
    assert!(
        screen.contains("h/l pages · n/N links") && screen.contains("Esc back"),
        "{screen}"
    );
    key(&mut app, KeyCode::Char('N'));
    assert_eq!(page(&app).target(), Some("#reading-notes"));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(page(&app).target(), Some("field-guide.md"));
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 80, 24);
    let linked = app.router.current_id();
    assert_eq!(page(&app).document.title, "The observatory");

    key(&mut app, KeyCode::Char('c'));
    draw(&mut app, 80, 24);
    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), CONTENTS);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), PAGE);
    assert_eq!(app.router.current_id(), linked);
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 80, 24);
    assert_eq!(app.router.current_id(), welcome);
    assert_eq!(page(&app).target(), Some("observatory.md"));
    key(&mut app, KeyCode::Esc);
    let screen = text(&draw(&mut app, 80, 24));
    assert_eq!(app.router.current_id(), library);
    assert!(screen.contains("welcome.md") && !screen.contains("observatory.md"));
    assert!(!screen.contains("Esc back"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current_id(), library);
    history(&mut app, 'f');
    assert_eq!(app.router.current_id(), welcome);
}

#[test]
fn repeated_anchor_visits_restore_both_pages_and_links_in_order() {
    let (_dir, mut app) = chapter(
        "# Start\n\n[Here](#start)\n\n# Two\n\n[Bad](#missing) [Go](#start)\n\n\
         # Three\n\n[Bad](missing.md) [Go](#start)",
    );
    let reflow = |app: &mut App| {
        app.router
            .current_mut()
            .state
            .page_mut()
            .unwrap()
            .reflow(20, 4);
    };
    for turns in [2, 1] {
        reflow(&mut app);
        for _ in 0..turns {
            key(&mut app, KeyCode::PageDown);
        }
        assert_eq!(app.controls().context().mode, Mode::Normal);
        key(&mut app, KeyCode::Enter);
        assert!(app.error.is_some());
        key(&mut app, KeyCode::Tab);
        assert!(app.error.is_none());
        assert_eq!(page(&app).target(), Some("#start"));
        key(&mut app, KeyCode::Enter);
        assert_eq!(page(&app).page, 0);
    }
    reflow(&mut app);
    app.follow("#start".into());
    assert_eq!(app.router.history().count(), 3);
    for (key_code, index, link) in [('o', 1, 2), ('o', 2, 4), ('f', 1, 2), ('f', 0, 0)] {
        history(&mut app, key_code);
        reflow(&mut app);
        assert_eq!((page(&app).page, page(&app).selected), (index, Some(link)));
        if key_code == 'o' {
            let visit = app.router.current_id();
            app.follow("#absent".into());
            assert!(app.error.is_some());
            assert_eq!(app.router.current_id(), visit);
            assert_eq!(page(&app).target(), Some("#start"));
        }
    }
}

#[test]
fn linked_source_opens_at_the_requested_line_and_back_restores_the_link() {
    let (dir, mut app) = chapter("# Guide\n\n[Intro](#guide) [Code](the%20file.rs#L42-L44)");
    let source = format!(
        "{}let note = \"[literal](no.md)\";\r\n\t// hello\r\n",
        "// line\r\n".repeat(41)
    );
    fs::write(dir.path().join("the file.rs"), source).unwrap();
    draw(&mut app, 88, 21);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Enter);
    let screen = text(&draw(&mut app, 88, 21));
    assert_eq!(page(&app).document.title, "the file.rs");
    assert!(page(&app).page > 0);
    assert!(screen.contains("[literal](no.md)") && screen.contains("copy page"));
    assert!(page(&app).document.links.is_empty());
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 88, 21);
    assert_eq!(page(&app).target(), Some("the%20file.rs#L42-L44"));
    let visit = app.router.current_id();
    app.follow("the%20file.rs#L99".into());
    assert!(app.error.is_some());
    assert_eq!(app.router.current_id(), visit);
    history(&mut app, 'f');
    assert!(text(&draw(&mut app, 88, 21)).contains("[literal](no.md)"));
}

#[test]
fn unavailable_text_has_file_details_and_a_copyable_path() {
    use myr::Widget;
    for (contents, reason) in [
        (vec![0, b'x'], "binary data"),
        (vec![0xff], "UTF-8"),
        (vec![], "empty"),
        (vec![b'x'; 1_048_577], "1 MiB"),
    ] {
        let (dir, mut app) = chapter("[File](sample.bin)");
        let path = dir.path().canonicalize().unwrap().join("sample.bin");
        fs::write(&path, contents).unwrap();
        draw(&mut app, 100, 18);
        key(&mut app, KeyCode::Enter);
        let screen = text(&draw(&mut app, 100, 18));
        assert!(
            screen.contains(reason) && screen.contains("copy path"),
            "{screen}"
        );
        assert_eq!(page(&app).copy_text().as_deref(), path.to_str());
        key(&mut app, KeyCode::Esc);
        assert_eq!(page(&app).target(), Some("sample.bin"));
    }
}

#[test]
fn library_and_page_fit_at_their_boundaries_and_keep_focus() {
    let (_dir, mut app) = chapter("# Book\n\n[Go](#book)");
    for (w, h) in [(19, 9), (20, 8), (20, 9), (21, 10)] {
        let screen = text(&draw(&mut app, w, h));
        assert_eq!(screen.contains("Need 20×9"), w < 20 || h < 9);
        if w >= 20 && h >= 9 {
            assert!(screen.contains("page 1 /"));
        }
    }
    key(&mut app, KeyCode::Char('b'));
    for (w, h) in [(19, 11), (20, 10), (20, 11), (21, 12)] {
        let screen = text(&draw(&mut app, w, h));
        assert_eq!(screen.contains("Need 20×11"), w < 20 || h < 11);
        if w >= 20 && h >= 11 {
            assert!(screen.contains("index.md"));
        }
    }
    for w in [89, 90, 91, 89] {
        let screen = text(&draw(&mut app, w, 11));
        assert_eq!(screen.contains("reading guide"), w >= 90);
        assert!(screen.contains("index.md"));
        assert_eq!(app.controls().active(), DOCUMENTS);
    }
    draw(&mut app, 89, 24);
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("panes".into()));
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 89, 24);
    assert_eq!(app.controls().active(), myr::pane::PANE_CHOOSER);
    draw(&mut app, 90, 24);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), DOCUMENTS);
}

#[test]
fn controls_follow_the_active_profile_and_contents_filter() {
    let (_dir, mut app) = chapter("# Book\n\n[Bad](missing.md) [Go](#book)");
    let screen = text(&draw(&mut app, 100, 30));
    assert!(screen.contains("h/l pages · n/N links"), "{screen}");
    assert!(!screen.contains("PgUp/PgDn pages"));
    assert!(screen.contains("Enter follow") && screen.contains("PANE · NORMAL"));
    key(&mut app, KeyCode::Char('?'));
    let help = text(&draw(&mut app, 100, 30));
    assert!(
        help.contains("Next page") && help.contains("Previous link"),
        "{help}"
    );
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("navigationKeys hl".into()));
    key(&mut app, KeyCode::Enter);
    app.tick(Instant::now());
    let links = text(&draw(&mut app, 100, 30));
    assert!(links.contains("Enter follow") && !links.contains("Esc library"));
    let actions = app.current_actions();
    let commands = actions.commands().unwrap();
    assert!(
        commands
            .entries()
            .iter()
            .any(|c| c.name == "contents" && c.action == Action::FocusPane(CONTENTS))
    );
    key(&mut app, KeyCode::Enter);
    assert!(text(&draw(&mut app, 100, 30)).contains("Cannot open link"));
    key(&mut app, KeyCode::Tab);
    assert!(text(&draw(&mut app, 100, 30)).contains("[2/2] #book"));
    key(&mut app, KeyCode::Char('c'));
    assert_eq!(app.controls().active(), CONTENTS);
    key(&mut app, KeyCode::Char('/'));
    let filter = text(&draw(&mut app, 66, 15));
    assert!(filter.contains("FILTER") && !filter.contains("Cannot open link"));
    assert!(!filter.contains("h/l pages") && !filter.contains("n/N links"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), PAGE);
    assert_eq!(page(&app).target(), Some("#book"));
}

#[test]
#[ignore = "manual release timing of parsing and retained visits"]
fn anchor_cost_probe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("book.md");
    let route = Location::Document(Source::File(path.clone()), String::new());
    for n in [250, 500, 1000, 2000] {
        for repeated in [false, true] {
            let (source, last) = if repeated {
                ("# Examples\n\n".repeat(n), format!("examples-{}", n - 1))
            } else {
                let source = (0..n).map(|i| format!("# Name{i:04}\n\n")).collect();
                (source, format!("name{:04}", n - 1))
            };
            fs::write(&path, &source).unwrap();
            let mut times = [[0u128; 5]; 4];
            for run in 0..=5 {
                let start = Instant::now();
                let doc = document::Document::parse(&source, "Book");
                let parse = start.elapsed();
                assert_eq!(doc.headings.len(), n);
                assert_eq!(doc.headings[n - 1].slug, last);
                let mut app = App::new(Library::file(path.clone()), None, None).unwrap();
                let start = Instant::now();
                app.navigate(route.clone());
                let open = start.elapsed();
                assert_eq!(page(&app).document.headings[n - 1].slug, last);
                let start = Instant::now();
                app.action(Action::Back, 1);
                let back = start.elapsed();
                assert_eq!(app.router.current().route(), &Location::Library);
                let start = Instant::now();
                app.navigate(route.clone());
                let reopen = start.elapsed();
                assert_eq!(page(&app).document.headings[n - 1].slug, last);
                if run > 0 {
                    for (samples, t) in times.iter_mut().zip([parse, open, back, reopen]) {
                        samples[run - 1] = t.as_nanos();
                    }
                }
            }
            let medians = times.map(|mut samples| {
                samples.sort_unstable();
                samples[2]
            });
            println!("n={n} repeated={repeated} median_ns [parse, open, back, reopen]={medians:?}");
        }
    }
}

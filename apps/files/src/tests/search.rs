use super::*;
use myr::render::Modifier;

fn preview(root: &std::path::Path) -> App {
    let mut app = ready(App::new(root.to_owned(), None, None));
    settle(&mut app);
    draw(&mut app, 120);
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(app.active(), PREVIEW);
    app
}

fn keys(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

#[test]
fn live_search_centers_repeats_wraps_and_restores_a_cancelled_draft() {
    let root = tempfile::tempdir().unwrap();
    let source = (0..120)
        .map(|n| match n {
            20 => "First MATCH\n".to_string(),
            55 => "Middle Match\n".to_string(),
            90 => "Last match\n".to_string(),
            _ => format!("row {n}\n"),
        })
        .collect::<String>();
    stdfs::write(root.path().join("sample.txt"), source).unwrap();
    let mut app = preview(root.path());
    let footer = draw_at(&mut app, 80, 24);
    assert!(footer.contains("n next · N previous · F1 help"), "{footer}");
    keys(&mut app, "/match");
    let live = draw(&mut app, 120);
    assert!(
        live.contains("SEARCH") && live.contains("└ /match [1/3]") && live.contains("First MATCH"),
        "{live}"
    );
    press(&mut app, KeyCode::Enter);
    keys(&mut app, "n");
    let middle = draw(&mut app, 120);
    assert!(middle.contains("/match [2/3]"), "{middle}");
    let position =
        |screen: &str, text: &str| screen.lines().position(|line| line.contains(text)).unwrap();
    assert_eq!(
        position(&middle, "Middle Match"),
        position(&live, "First MATCH")
    );
    keys(&mut app, "/Last");
    assert!(draw(&mut app, 120).contains("[1/1]"));
    keys(&mut app, "x");
    assert!(draw(&mut app, 120).contains("No matches"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(draw(&mut app, 120), middle);
    keys(&mut app, "2n");
    assert!(draw(&mut app, 120).contains("First MATCH"));
    keys(&mut app, "N");
    assert!(draw(&mut app, 120).contains("Last match"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), PREVIEW);
    assert!(!draw(&mut app, 120).contains("[3/3]"));
    keys(&mut app, "gg?match");
    press(&mut app, KeyCode::Enter);
    let last = draw(&mut app, 120);
    assert!(
        last.contains("?match [3/3]") && last.contains("Last match"),
        "{last}"
    );
    keys(&mut app, "n");
    assert!(draw(&mut app, 120).contains("Middle Match"));
    keys(&mut app, "N");
    assert!(draw(&mut app, 120).contains("Last match"));
    assert!(
        app.screens
            .current()
            .state
            .files
            .session
            .picker
            .query
            .value()
            .is_empty()
    );
}

#[test]
fn finds_literal_unicode_across_syntax_spans_and_keeps_file_actions_separate() {
    let root = tempfile::tempdir().unwrap();
    stdfs::write(
        root.path().join("a.myr"),
        "pane files { title: 'Été.*' }\npane files { title: 'été.*' }",
    )
    .unwrap();
    stdfs::write(root.path().join("b.bin"), [0, 255]).unwrap();
    let mut app = preview(root.path());
    press(&mut app, KeyCode::F(1));
    assert_eq!(app.active(), HELP);
    assert!(draw(&mut app, 120).contains("Search backward"));
    press(&mut app, KeyCode::Esc);
    keys(&mut app, "/");
    terminal::dispatch(&mut app, Event::Paste("title: 'été.*'".into()));
    press(&mut app, KeyCode::Enter);
    let mut surface = Surface::new(120, 32);
    surface.draw(|frame| terminal::draw(&mut app, frame));
    let text = surface.text();
    assert!(text.contains("[1/2]"), "{text}");
    for (line, marker) in [
        ("title: 'Été.*'", Modifier::REVERSED),
        ("title: 'été.*'", Modifier::UNDERLINED),
    ] {
        let (y, row) = text
            .lines()
            .enumerate()
            .find(|(_, r)| r.contains("pane files") && r.contains(line))
            .unwrap();
        let start = row.split_once(line).unwrap().0.chars().count();
        for x in start..start + line.chars().count() {
            assert!(
                surface.buffer()[(x as u16, y as u16)]
                    .modifier
                    .contains(marker),
                "{x} {y}"
            );
        }
    }
    keys(&mut app, "/Été");
    press(&mut app, KeyCode::Enter);
    assert!(draw(&mut app, 120).contains("[1/1]"));
    keys(&mut app, "fj");
    settle(&mut app);
    keys(&mut app, "v");
    let binary = draw(&mut app, 120);
    assert!(
        binary.contains("Binary file") && !binary.contains("[1/1]"),
        "{binary}"
    );
    keys(&mut app, "?");
    assert_eq!(app.active(), HELP);
}

#[test]
fn search_starts_in_the_visible_part_of_a_wrapped_line() {
    let root = tempfile::tempdir().unwrap();
    let source = format!(
        "first entry {}last entry {}",
        "例 ".repeat(300),
        "tail ".repeat(160)
    );
    stdfs::write(root.path().join("long.txt"), source).unwrap();
    let mut app = preview(root.path());
    keys(&mut app, "10j");
    assert!(!draw(&mut app, 120).contains("first entry"));
    keys(&mut app, "/entry");
    let live = draw(&mut app, 120);
    assert!(
        live.contains("[2/2]") && live.contains("last entry"),
        "{live}"
    );
}

#[test]
fn long_lines_reveal_the_hit_with_wrapping_on_or_off() {
    let root = tempfile::tempdir().unwrap();
    let source = format!(
        "{}target line {}\n",
        "word ".repeat(120),
        "word ".repeat(120)
    );
    stdfs::write(root.path().join("long.txt"), source).unwrap();
    let mut app = preview(root.path());
    keys(&mut app, "/target");
    press(&mut app, KeyCode::Enter);
    let wrapped = draw(&mut app, 78);
    let line = wrapped
        .lines()
        .position(|line| line.contains("target line"))
        .unwrap_or_else(|| panic!("{wrapped}"));
    assert!((9..=12).contains(&line), "{wrapped}");
    let config = root.path().join(".config.myr");
    stdfs::write(&config, "pane preview { wrap: false }").unwrap();
    let mut app = ready(App::new(root.path().to_owned(), Some(config), None));
    settle(&mut app);
    draw(&mut app, 78);
    keys(&mut app, "v/target");
    press(&mut app, KeyCode::Enter);
    let clipped = draw(&mut app, 78);
    assert!(clipped.contains("target line"), "{clipped}");
    press(&mut app, KeyCode::Esc);
    assert!(!draw(&mut app, 78).contains("target line"));
}

#[test]
fn search_excludes_the_truncation_notice_and_unread_text() {
    let root = tempfile::tempdir().unwrap();
    stdfs::write(
        root.path().join("long.txt"),
        format!(
            "{}limited",
            "content\n".repeat(crate::preview::PREVIEW_BYTES / 8)
        ),
    )
    .unwrap();
    let mut app = preview(root.path());
    keys(&mut app, "G");
    assert!(draw(&mut app, 120).contains("Preview limited to 64 KiB"));
    keys(&mut app, "/limited");
    let screen = draw(&mut app, 120);
    assert!(screen.contains("No matches"), "{screen}");
}

#[test]
fn floating_preview_owns_the_search_until_it_is_cleared() {
    let root = tempfile::tempdir().unwrap();
    stdfs::write(root.path().join("small.txt"), "hello hello hello").unwrap();
    let mut app = ready(App::new(root.path().to_owned(), None, None));
    settle(&mut app);
    draw_at(&mut app, 50, 16);
    keys(&mut app, "v/hello");
    let live = draw_at(&mut app, 50, 16);
    assert!(live.contains("/hello") && live.contains("[1/3]"), "{live}");
    press(&mut app, KeyCode::Enter);
    keys(&mut app, "n");
    let kept = draw_at(&mut app, 50, 16);
    assert!(kept.contains("[2/3]"), "{kept}");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), PREVIEW);
    assert!(!draw_at(&mut app, 50, 16).contains("[2/3]"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), FILES);
}

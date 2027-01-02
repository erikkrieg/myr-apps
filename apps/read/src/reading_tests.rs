use super::*;
use myr::{
    Widget,
    event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    render::{Buffer, Surface},
};
use std::fs;

fn chapter(text: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("index.md");
    fs::write(&path, text).unwrap();
    let mut app = App::ready(Library::file(path.clone()), Some(Source::File(path)), None);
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
    app.screens.current().state.page().unwrap()
}

fn wait_for_save(app: &mut App) {
    let deadline = Instant::now() + std::time::Duration::from_secs(4);
    while !app.poll_document() {
        assert!(Instant::now() < deadline, "No Markdown update");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn desktop_keeps_the_document_title_and_path_separate_from_the_app_badge() {
    let (_dir, mut app) = chapter("# First light\n\nOne page.");
    draw(&mut app, 120, 36);
    for ch in ":style desktop".chars() {
        key(&mut app, KeyCode::Char(ch));
    }
    key(&mut app, KeyCode::Enter);
    let screen = text(&draw(&mut app, 120, 36));
    assert!(screen.contains(" M  Myread  /  First light"));
    assert!(screen.contains("index.md"));
}

#[test]
fn replacement_saves_refresh_headings_notes_and_history_in_place() {
    let (dir, mut app) = chapter(
        "# Dawn\n\n---\n\n## Noon\n\n[First](#dawn)\n\n\
         <details><summary>Why?</summary>Old note</details>",
    );
    let start = app.screens.current_id();
    draw(&mut app, 100, 32);
    key(&mut app, KeyCode::Char('l'));
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char(' '));
    assert!(text(&draw(&mut app, 100, 32)).contains("Old note"));
    let draft = dir.path().join("draft.tmp");
    fs::write(
        &draft,
        "# Morning\n\nExtra paragraph.\n\n---\n\n## Afternoon\n\n[First](#morning)\n\n\
         <details><summary>Why?</summary>New note</details>",
    )
    .unwrap();
    fs::rename(draft, dir.path().join("index.md")).unwrap();
    wait_for_save(&mut app);
    let screen = text(&draw(&mut app, 100, 32));
    assert!(
        screen.contains("New note") && screen.contains("page 2 / 2"),
        "{screen}"
    );
    assert_eq!(page(&app).toggle_hint(), Some("collapse"));
    assert_eq!(app.screens.current_id(), start);
    assert_eq!(app.screens.history().count(), 1);
    key(&mut app, KeyCode::Char('c'));
    assert!(text(&draw(&mut app, 100, 32)).contains("Afternoon"));
    key(&mut app, KeyCode::Enter);
    assert!(text(&draw(&mut app, 100, 32)).contains("Extra paragraph."));
    fs::write(
        dir.path().join("index.md"),
        "# Sunrise\n\n---\n\nLast page.",
    )
    .unwrap();
    wait_for_save(&mut app);
    assert!(text(&draw(&mut app, 100, 32)).contains("Sunrise"));
    key(&mut app, KeyCode::Esc);
    assert!(text(&draw(&mut app, 100, 32)).contains("Last page."));
    assert_eq!(app.screens.current_id(), start);
    assert_eq!(page(&app).page, 1);
}

#[test]
fn bad_save_keeps_the_readable_page_until_a_shorter_version_arrives() {
    let (dir, mut app) = chapter("One\n\n---\n\nTwo\n\n---\n\nThree");
    draw(&mut app, 92, 32);
    key(&mut app, KeyCode::Char('l'));
    key(&mut app, KeyCode::Char('l'));
    let path = dir.path().join("index.md");
    fs::write(&path, [0xff]).unwrap();
    wait_for_save(&mut app);
    let stale = text(&draw(&mut app, 92, 32));
    assert!(
        stale.contains("Three") && stale.contains("last good copy"),
        "{stale}"
    );
    fs::write(&path, "First\n\n---\n\nSecond").unwrap();
    wait_for_save(&mut app);
    let saved = text(&draw(&mut app, 92, 32));
    assert!(
        saved.contains("Second") && saved.contains("page 2 / 2"),
        "{saved}"
    );
    assert!(!saved.contains("last good copy"));
    key(&mut app, KeyCode::Char('h'));
    assert!(text(&draw(&mut app, 92, 32)).contains("First"));
}

#[test]
fn authored_page_turns_stay_in_one_visit_and_follow_reflow() {
    let (_dir, mut app) = chapter(
        "---\n\n# Dawn\n\nFirst light\n\n---\n\n---\n\n## Noon\n\n[Go back](#dawn)\n\n---\n\nLast light\n\n---\n",
    );
    let opening = app.screens.current_id();
    for (key_press, expected, visible) in [
        (None, 0, "First light"),
        (Some('l'), 1, "Go back"),
        (Some('l'), 2, "Last light"),
        (Some('l'), 2, "Last light"),
        (Some('h'), 1, "Go back"),
    ] {
        if let Some(ch) = key_press {
            key(&mut app, KeyCode::Char(ch));
        }
        for (width, height) in [(110, 36), (52, 18)] {
            let screen = text(&draw(&mut app, width, height));
            assert!(screen.contains(visible), "{screen}");
            assert_eq!(page(&app).page_count(), 3);
            assert_eq!(page(&app).page, expected);
            assert_eq!(app.screens.current_id(), opening);
        }
    }
    key(&mut app, KeyCode::Enter);
    assert!(text(&draw(&mut app, 110, 36)).contains("First light"));
    key(&mut app, KeyCode::Esc);
    assert!(text(&draw(&mut app, 110, 36)).contains("Go back"));
    assert_eq!(app.screens.current_id(), opening);
}

#[test]
fn focus_reporting_depends_on_graphics_support_even_in_text_mode() {
    let mut app = App::ready(Library::demo(), None, None);
    let available = app.ui.runtime.session().graphics().is_available();
    assert_eq!(app.mouse_tracking(), terminal::MouseTracking::Buttons);
    assert_eq!(app.focus_reporting(), available);
    app.ui
        .runtime
        .session_mut()
        .set_graphics(myr::layout::GraphicsPreference::Text);
    assert_eq!(app.focus_reporting(), available);
}

#[cfg(feature = "kitty")]
#[test]
fn arcane_launch_survives_only_the_initial_settings_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("reader.myr");
    let source = "app { theme: 'paper' }\npane page { maxWidth: 73 }";
    fs::write(&file, source).unwrap();
    let (library, first) = Library::arcane();
    let mut app = App::ready(library, first, Some(file.clone()));
    let saved = app.ui.runtime.configuration().clone();
    let opening = if app.ui.runtime.session().graphics().is_available() {
        "arcane"
    } else {
        "paper"
    };
    app.launch_arcane();
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        opening
    );
    for expected in [opening, "paper"] {
        app.apply_config(saved.clone()).unwrap();
        assert_eq!(
            app.ui.runtime.configuration().app().theme_name.value,
            expected
        );
    }
    assert_eq!(fs::read_to_string(file).unwrap(), source);
}

#[cfg(feature = "kitty")]
#[test]
fn theme_picker_leaves_and_reopens_arcane_at_the_same_link() {
    let (library, source) = Library::arcane();
    let mut app = App::ready(library, source, None);
    terminal::dispatch(&mut app, Event::Resize(121, 38));
    let graphics = app.ui.runtime.session().graphics().is_enabled();
    app.toggle_arcane().unwrap();
    draw(&mut app, 121, 38);
    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 121, 38);
    assert_eq!(page(&app).target(), Some("letter.md"));
    assert_eq!(page(&app).book.is_some(), graphics);
    for (name, accept, expected) in [
        ("paper", false, "arcane"),
        ("paper", true, "paper"),
        ("arcane", true, "arcane"),
    ] {
        for c in ":theme".chars() {
            key(&mut app, KeyCode::Char(c));
        }
        key(&mut app, KeyCode::Enter);
        draw(&mut app, 121, 38);
        assert!(app.ui.runtime.session().active());
        key(&mut app, KeyCode::Char('/'));
        terminal::dispatch(&mut app, Event::Paste(name.into()));
        key(&mut app, KeyCode::Enter);
        draw(&mut app, 121, 38);
        assert!(app.ui.runtime.session().active());
        assert_eq!(page(&app).book.is_some(), graphics && name == "arcane");
        assert_eq!(page(&app).target(), Some("letter.md"));
        key(&mut app, if accept { KeyCode::Enter } else { KeyCode::Esc });
        draw(&mut app, 121, 38);
        assert_eq!(
            app.ui.runtime.configuration().app().theme_name.value,
            expected
        );
        assert_eq!(page(&app).book.is_some(), graphics && expected == "arcane");
        assert_eq!(page(&app).target(), Some("letter.md"));
    }
}

#[cfg(feature = "kitty")]
#[test]
fn arcane_keeps_the_link_and_releases_the_old_print_across_visits() {
    let (library, source) = Library::arcane();
    let mut app = App::ready(library, source, None);
    let change = myr::layout::parse("arcane.myr", "app { theme: 'arcane' }").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&change.overrides)
            .unwrap(),
    )
    .unwrap();
    terminal::dispatch(&mut app, Event::Resize(120, 34));
    let spread = text(&draw(&mut app, 120, 34));
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        "arcane"
    );
    let enabled = app.ui.runtime.session().graphics().is_enabled();
    assert_eq!(page(&app).book.is_some(), enabled);
    assert_eq!(spread.contains("pages 1–2"), enabled);
    assert_eq!(page(&app).target(), Some("#the-drowned-tower"));
    assert_eq!(app.next_frame().is_some(), enabled);
    terminal::dispatch(&mut app, Event::FocusLost);
    assert!(app.next_frame().is_none());
    terminal::dispatch(&mut app, Event::FocusGained);
    assert_eq!(app.next_frame().is_some(), enabled);
    let first = app.screens.current_id();
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 120, 34);
    assert!(page(&app).page > 1);
    assert_eq!(app.next_frame().is_some(), enabled);
    assert!(
        app.screens
            .state_mut(first)
            .unwrap()
            .page()
            .unwrap()
            .book
            .is_none()
    );
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 120, 34);
    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 120, 34);
    assert_eq!(page(&app).target(), Some("letter.md"));
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 120, 34);
    assert_eq!(page(&app).document.title, "The Keeper’s Letter");
    assert_eq!(app.next_frame().is_some(), enabled);
    if enabled {
        let due = app.next_frame().unwrap();
        assert!(!app.on_tick(due - std::time::Duration::from_millis(1)));
        assert!(app.on_tick(due));
        for c in ":arcane".chars() {
            key(&mut app, KeyCode::Char(c));
        }
        key(&mut app, KeyCode::Enter);
        draw(&mut app, 120, 34);
        assert!(page(&app).book.is_none());
        assert!(app.next_frame().is_none());
    }
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 120, 34);
    assert_eq!(app.screens.current_id(), first);
    assert_eq!(page(&app).target(), Some("letter.md"));
    key(&mut app, KeyCode::Char('l'));
    assert_eq!(page(&app).page, 1);
}

#[test]
fn contents_toggles_in_place_and_back_restores_the_open_list() {
    let (_dir, mut app) = chapter(&format!(
        "# Book\n\n<details>\n<summary>Table of contents</summary>\n\n\
         - [First chapter](#first)\n- [Second chapter](#second)\n\n</details>\n\n\
         [Cover](#book)\n\n## First\n\n{}\n## Second\n",
        "Paragraph.\n\n".repeat(24)
    ));
    let start = app.screens.current_id();
    let screen = text(&draw(&mut app, 90, 24));
    assert!(screen.contains("▸ Table of contents") && screen.contains("[1/2]"));
    assert!(!screen.contains("First chapter") && !screen.contains("<details>"));
    assert!(screen.contains("Enter/Space expand"), "{screen}");
    assert!(!page(&app).copy_text().unwrap().contains("First chapter"));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(page(&app).target(), Some("#book"));
    key(&mut app, KeyCode::Char('N'));
    key(&mut app, KeyCode::Enter);
    let expanded = text(&draw(&mut app, 90, 24));
    assert!(expanded.contains("▾ Table of contents") && expanded.contains("[1/4]"));
    assert!(expanded.contains("First chapter"));
    assert!(expanded.contains("Enter/Space collapse"), "{expanded}");
    assert!(
        page(&app)
            .copy_text()
            .unwrap()
            .contains("▾ Table of contents\n  • First chapter\n  • Second chapter")
    );
    assert_eq!(app.screens.current_id(), start);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(page(&app).target(), Some("#second"));
    key(&mut app, KeyCode::Enter);
    assert!(text(&draw(&mut app, 90, 24)).contains("Second"));
    assert!(page(&app).page > 0);
    key(&mut app, KeyCode::Esc);
    let back = draw(&mut app, 62, 18);
    assert_eq!(app.screens.current_id(), start);
    assert_eq!(page(&app).target(), Some("#second"));
    let arrow = back.content.iter().position(|c| c.symbol() == "▾").unwrap();
    terminal::dispatch(
        &mut app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: (arrow % 62) as u16,
            row: (arrow / 62) as u16,
            modifiers: KeyModifiers::NONE,
        }),
    );
    let collapsed = text(&draw(&mut app, 62, 18));
    assert!(collapsed.contains("▸ Table of contents") && !collapsed.contains("First chapter"));
    key(&mut app, KeyCode::Char(' '));
    assert!(text(&draw(&mut app, 62, 18)).contains("▾ Table of contents"));
    assert_eq!(app.screens.current_id(), start);
}

#[test]
fn nested_details_keep_their_state_and_jumps_reveal_the_target_heading() {
    let (_dir, mut app) = chapter(
        "# Book\n\n[Jump](#hidden)\n\n<details title='not open' data-open='yes'>\n\
         <summary>Outer</summary>\n\n<DETAILS title=\"a > b\" OPEN=\"\">\n\
         <summary><strong>Inner</strong> &amp; more</summary>\n\n## Hidden\n\n\
         [Read][ref]\n\n</details>\n</details>\n\n[ref]: #book",
    );
    let closed = text(&draw(&mut app, 92, 32));
    assert!(closed.contains("▸ Outer") && !closed.contains("Inner") && !closed.contains("Hidden"));
    key(&mut app, KeyCode::Enter);
    let revealed = text(&draw(&mut app, 92, 32));
    assert!(revealed.contains("▾ Outer") && revealed.contains("▾ Inner & more"));
    assert!(revealed.contains("Hidden") && revealed.contains("Read"));
    key(&mut app, KeyCode::Esc);
    assert!(!text(&draw(&mut app, 92, 32)).contains("Hidden"));
    key(&mut app, KeyCode::Char('c'));
    draw(&mut app, 92, 32);
    key(&mut app, KeyCode::Char('j'));
    key(&mut app, KeyCode::Enter);
    assert!(text(&draw(&mut app, 92, 32)).contains("▾ Outer"));
    key(&mut app, KeyCode::Esc);
    assert!(!text(&draw(&mut app, 92, 32)).contains("Hidden"));
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char(' '));
    assert!(text(&draw(&mut app, 92, 32)).contains("▾ Inner & more"));
    key(&mut app, KeyCode::Char('j'));
    key(&mut app, KeyCode::Enter);
    let inner = text(&draw(&mut app, 92, 32));
    assert!(inner.contains("▸ Inner") && !inner.contains("Hidden"));
    key(&mut app, KeyCode::Char('k'));
    key(&mut app, KeyCode::Enter);
    assert!(!text(&draw(&mut app, 92, 32)).contains("Inner"));
    key(&mut app, KeyCode::Enter);
    assert!(text(&draw(&mut app, 92, 32)).contains("▸ Inner"));
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(page(&app).target(), Some("#book"));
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
    let visit = app.screens.current_id();
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.screens.current_id(), visit);
    assert_eq!(page(&app).target(), None);
}

#[test]
fn escape_closes_contents_then_retraces_links_to_the_filtered_library() {
    let mut app = App::ready(Library::demo(), None, None);
    let library = app.screens.current_id();
    draw(&mut app, 80, 24);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("welcome".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    let welcome = app.screens.current_id();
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
    let linked = app.screens.current_id();
    assert_eq!(page(&app).document.title, "The observatory");

    key(&mut app, KeyCode::Char('c'));
    draw(&mut app, 80, 24);
    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), CONTENTS);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), PAGE);
    assert_eq!(app.screens.current_id(), linked);
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 80, 24);
    assert_eq!(app.screens.current_id(), welcome);
    assert_eq!(page(&app).target(), Some("observatory.md"));
    key(&mut app, KeyCode::Esc);
    let screen = text(&draw(&mut app, 80, 24));
    assert_eq!(app.screens.current_id(), library);
    assert!(screen.contains("welcome.md") && !screen.contains("observatory.md"));
    assert!(!screen.contains("Esc back"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current_id(), library);
    history(&mut app, 'f');
    assert_eq!(app.screens.current_id(), welcome);
}

#[test]
fn repeated_anchor_visits_restore_both_pages_and_links_in_order() {
    let (_dir, mut app) = chapter(
        "# Start\n\n[Here](#start)\n\n# Two\n\n[Bad](#missing) [Go](#start)\n\n\
         # Three\n\n[Bad](missing.md) [Go](#start)",
    );
    let reflow = |app: &mut App| {
        app.screens
            .current_state_mut()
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
        assert!(app.ui.error().is_some());
        key(&mut app, KeyCode::Tab);
        assert!(app.ui.error().is_none());
        assert_eq!(page(&app).target(), Some("#start"));
        key(&mut app, KeyCode::Enter);
        assert_eq!(page(&app).page, 0);
    }
    reflow(&mut app);
    app.follow("#start".into());
    assert_eq!(app.screens.history().count(), 3);
    for (key_code, index, link) in [('o', 1, 2), ('o', 2, 4), ('f', 1, 2), ('f', 0, 0)] {
        history(&mut app, key_code);
        reflow(&mut app);
        assert_eq!((page(&app).page, page(&app).selected), (index, Some(link)));
        if key_code == 'o' {
            let visit = app.screens.current_id();
            app.follow("#absent".into());
            assert!(app.ui.error().is_some());
            assert_eq!(app.screens.current_id(), visit);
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
    let visit = app.screens.current_id();
    app.follow("the%20file.rs#L99".into());
    assert!(app.ui.error().is_some());
    assert_eq!(app.screens.current_id(), visit);
    history(&mut app, 'f');
    assert!(text(&draw(&mut app, 88, 21)).contains("[literal](no.md)"));
}

#[test]
fn enter_opens_the_selected_picture_and_back_restores_its_occurrence() {
    let (dir, mut app) =
        chapter("# Album\n\n![First](blue%20sky.png) and ![Second](blue%20sky.png) [More](#album)");
    let file = dir.path().canonicalize().unwrap().join("blue sky.png");
    fs::write(&file, b"\x89PNG\r\n\x1a\n").unwrap();
    let start = app.screens.current_id();
    draw(&mut app, 110, 30);
    key(&mut app, KeyCode::Char('n'));
    let screen = text(&draw(&mut app, 110, 30));
    let action = if page(&app).pictures.enabled() {
        "Enter view image"
    } else {
        "Enter file details"
    };
    assert!(
        screen.contains("[2/3] blue%20sky.png") && screen.contains(action),
        "{screen}"
    );
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 110, 30);
    assert_eq!(page(&app).document.title, "blue sky.png");
    assert_eq!(page(&app).copy_text().as_deref(), file.to_str());
    key(&mut app, KeyCode::Esc);
    let screen = text(&draw(&mut app, 90, 20));
    assert_eq!(app.screens.current_id(), start);
    assert!(screen.contains("[2/3] blue%20sky.png"), "{screen}");
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(page(&app).target(), Some("#album"));
}

#[test]
fn pictures_respect_enclosing_links_and_the_library_boundary() {
    let (dir, mut app) = chapter(
        "[![Map](map.png)](guide.md) ![](../outside.png) ![Web](https://example.org/map.png)",
    );
    fs::write(dir.path().join("guide.md"), "# Guide").unwrap();
    let start = app.screens.current_id();
    let screen = text(&draw(&mut app, 110, 30));
    assert!(screen.contains("[1/3] guide.md") && screen.contains("Enter follow"));
    key(&mut app, KeyCode::Enter);
    assert_eq!(page(&app).document.title, "Guide");
    key(&mut app, KeyCode::Esc);
    for url in ["../outside.png", "https://example.org/map.png"] {
        draw(&mut app, 110, 30);
        key(&mut app, KeyCode::Char('n'));
        assert_eq!(page(&app).target(), Some(url));
        key(&mut app, KeyCode::Enter);
        assert!(app.ui.error().is_some());
        assert_eq!(app.screens.current_id(), start);
    }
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
    assert!(text(&draw(&mut app, 100, 30)).contains("NORMAL · Cannot open link"));
    assert!(text(&draw(&mut app, 48, 20)).contains("! Cannot open link"));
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
                let mut app = App::ready(Library::file(path.clone()), None, None);
                let start = Instant::now();
                app.navigate(route.clone());
                let open = start.elapsed();
                assert_eq!(page(&app).document.headings[n - 1].slug, last);
                let start = Instant::now();
                app.action(Action::Back, 1);
                let back = start.elapsed();
                assert_eq!(app.screens.current().route(), &Location::Library);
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

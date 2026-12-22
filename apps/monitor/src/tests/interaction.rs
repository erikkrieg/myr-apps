use super::*;
use myr::{Widget, event::MouseEvent, render::Position};

const EN1: &str = "en1\t78.1 KiB/s\t11.7 KiB/s";
const TUNNEL: &str = "utun0\t0 B/s\t0 B/s";

fn press(app: &mut App, c: char) {
    key(app, KeyCode::Char(c));
}

fn control(app: &mut App, c: char) {
    terminal::dispatch(
        app,
        Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)),
    );
}

fn command(app: &mut App, name: &str) {
    press(app, ':');
    assert_eq!(app.controls().active(), COMMANDS);
    terminal::dispatch(app, Event::Paste(name.into()));
    key(app, KeyCode::Enter);
}

fn filter(app: &mut App, query: &str) {
    press(app, '/');
    control(app, 'u');
    terminal::dispatch(app, Event::Paste(query.into()));
}

#[test]
fn graphics_switches_only_the_graphs_and_keeps_the_paused_interface() {
    use myr::{graphics::Mode as Graphics, layout::GraphicsPreference};

    let mut app = App::new(true, None, false).unwrap();
    let mode = |app: &App| app.ui.runtime.session().graphics();
    assert_eq!(
        app.ui.runtime.configuration().app().graphics.value,
        GraphicsPreference::Kitty
    );
    let initial = render(&mut app, 150, 48);
    assert!(initial.contains("100%") && initial.contains("−60s → now"));
    assert!(
        initial
            .chars()
            .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
    );
    assert_eq!(initial.contains(":graphics"), mode(&app).is_available());
    if !mode(&app).is_available() {
        assert!(
            !app.ui
                .runtime
                .session_mut()
                .set_graphics(GraphicsPreference::Kitty)
        );
        return;
    }

    assert_eq!(mode(&app), Graphics::Graphics);
    press(&mut app, ' ');
    press(&mut app, 'n');
    filter(&mut app, "en1");
    key(&mut app, KeyCode::Enter);
    let paused = render(&mut app, 150, 48);
    let history = app.model.network_history.clone();
    for (input, expected) in [
        ("graphics", Graphics::Text),
        ("graphics", Graphics::Graphics),
        ("graphics text", Graphics::Text),
        ("graphics kitty", Graphics::Graphics),
    ] {
        command(&mut app, input);
        assert_eq!(mode(&app), expected);
        assert!(app.paused);
        assert_eq!(app.controls().active(), NETWORK);
        assert_eq!(app.views.network.session.picker.query.value(), "en1");
        assert_eq!(app.model.network_history, history);
        assert_eq!(render(&mut app, 150, 48), paused);
    }
}

fn expect_copy(app: &mut App, expected: Option<&str>) {
    for by_command in [false, true] {
        render(app, 140, 42);
        if by_command {
            command(app, "yank");
        } else {
            press(app, 'y');
        }
        render(app, 140, 42);
        assert_eq!(
            app.screens.input.clipboard().take_copy().as_deref(),
            expected,
            "command={by_command}"
        );
        render(app, 140, 42);
        assert!(app.screens.input.clipboard().take_copy().is_none());
    }
}

#[test]
fn device_yanks_follow_display_order_and_never_fall_back_to_the_chart() {
    let mut app = App::new(true, None, false).unwrap();
    render(&mut app, 140, 42);
    press(&mut app, 'n');
    press(&mut app, 'j');
    expect_copy(&mut app, Some(EN1));
    press(&mut app, ' ');
    press(&mut app, 'j');
    expect_copy(&mut app, Some(EN1));
    press(&mut app, ' ');
    expect_copy(
        &mut app,
        Some("en1\t78.1 KiB/s\t11.7 KiB/s\nutun0\t0 B/s\t0 B/s"),
    );
    filter(&mut app, "utun");
    key(&mut app, KeyCode::Enter);
    expect_copy(
        &mut app,
        Some("utun0\t0 B/s\t0 B/s\nen1\t78.1 KiB/s\t11.7 KiB/s"),
    );
    press(&mut app, ' ');
    assert!(render(&mut app, 140, 42).contains("1 marked (1 hidden)"));
    expect_copy(&mut app, Some(EN1));
    assert_eq!(app.views.network.copy_regions(), Some(vec![]));
    key(&mut app, KeyCode::Esc);
    expect_copy(&mut app, Some(TUNNEL));
    filter(&mut app, "missing");
    key(&mut app, KeyCode::Enter);
    assert!(render(&mut app, 140, 42).contains("No matching rows"));
    expect_copy(&mut app, None);

    press(&mut app, 'd');
    press(&mut app, 'j');
    expect_copy(
        &mut app,
        Some("/Volumes/archive\t27%\t1.5 TiB\t0 B/s\t0 B/s"),
    );
    app.receive(Ok(metrics::Sample::default()));
    assert!(render(&mut app, 140, 42).contains("No mounted volumes reported"));
    expect_copy(&mut app, None);
}

#[test]
fn yank_flash_stays_inside_the_marked_device_cells() {
    for by_command in [false, true] {
        let mut app = App::new(true, None, false).unwrap();
        let mut terminal = Surface::new(140, 42);
        terminal.draw(|f| terminal::draw(&mut app, f));
        for c in "nj j".chars() {
            press(&mut app, c);
        }
        terminal.draw(|f| terminal::draw(&mut app, f));
        let baseline = terminal.buffer().clone();
        let cells = app.views.network.copy_regions().unwrap();
        assert_eq!(cells.len(), 3);
        for cell in &cells {
            assert_eq!(
                app.views
                    .network
                    .session
                    .picker
                    .rows
                    .row_at(Position::new(cell.x, cell.y))
                    .map(String::as_str),
                Some("en1")
            );
        }
        if by_command {
            command(&mut app, "yank");
        } else {
            press(&mut app, 'y');
        }
        terminal.draw(|f| terminal::draw(&mut app, f));
        let copied = terminal.buffer();
        assert_ne!(copied, &baseline);
        for pos in baseline.area.positions() {
            if copied[pos] != baseline[pos] {
                assert!(cells.iter().any(|area| area.contains(pos)), "{pos:?}");
            }
        }
    }
}

fn rates(step: usize, down: [f64; 3]) -> metrics::Sample {
    let mut sample = metrics::synthetic(step, step as f64);
    for (interface, value) in sample.network.iter_mut().zip(down) {
        interface.down = Some(value);
        interface.up = Some(0.0);
    }
    sample
}

#[test]
fn visual_endpoints_follow_ids_through_live_reordering_pause_and_sort() {
    let mut app = App::new(true, None, false).unwrap();
    render(&mut app, 140, 42);
    for c in "nVj".chars() {
        press(&mut app, c);
    }
    let index = app.views.network.session.picker.items().as_ptr();
    app.receive(Ok(rates(60, [300.0, 100.0, 200.0])));
    assert_eq!(app.context().mode, Mode::Visual);
    assert_eq!(
        app.views.network.session.picker.rows.ids(),
        &["en0", "utun0", "en1"]
    );
    command(&mut app, "pause");
    assert!(!app.receive(Ok(rates(61, [100.0, 300.0, 250.0]))));
    assert_eq!(app.model.sample.elapsed, 60.0);
    command(&mut app, "pause");
    app.receive(Ok(rates(62, [100.0, 300.0, 250.0])));
    assert_eq!(app.views.network.session.picker.items().as_ptr(), index);
    assert_eq!(app.context().mode, Mode::Visual);
    assert_eq!(
        app.views
            .network
            .session
            .picker
            .rows
            .current()
            .map(String::as_str),
        Some("en1")
    );
    press(&mut app, 'j');
    expect_copy(&mut app, Some("utun0\t250 B/s\t0 B/s\nen0\t100 B/s\t0 B/s"));
    press(&mut app, ' ');
    press(&mut app, 's');
    assert!(render(&mut app, 140, 42).contains(" · Sort"));
    press(&mut app, 'k');
    key(&mut app, KeyCode::Enter);
    expect_copy(&mut app, Some("en0\t100 B/s\t0 B/s\nutun0\t250 B/s\t0 B/s"));
}

#[test]
fn removing_either_visual_endpoint_cancels_the_range_but_keeps_other_marks() {
    for missing in [0, 1] {
        let mut app = App::new(true, None, false).unwrap();
        render(&mut app, 140, 42);
        for c in "nG ggVj".chars() {
            press(&mut app, c);
        }
        assert_eq!(app.context().mode, Mode::Visual);
        let mut sample = rates(60, [100.0, 200.0, 0.0]);
        sample.network.remove(missing);
        app.receive(Ok(sample));
        assert_eq!(app.context().mode, Mode::Normal);
        expect_copy(&mut app, Some(TUNNEL));
    }
}

fn click(app: &mut App, column: u16, row: u16) {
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

fn choose(app: &mut App, name: &str) {
    assert_eq!(app.controls().active(), myr::pane::PANE_CHOOSER);
    filter(app, name);
    key(app, KeyCode::Enter);
    key(app, KeyCode::Enter);
}

#[test]
fn changing_panes_keeps_the_draft_until_explicit_accept_or_cancel() {
    for via in ["click", "tab", "chooser"] {
        for accept in [false, true] {
            let mut app = App::new(true, None, false).unwrap();
            render(&mut app, 140, 42);
            press(&mut app, 'n');
            filter(&mut app, "en");
            key(&mut app, KeyCode::Enter);
            press(&mut app, ' ');
            press(&mut app, 'j');
            filter(&mut app, "ut");
            render(&mut app, 140, 42);
            match via {
                "click" => click(&mut app, 5, 5),
                "tab" => key(&mut app, KeyCode::Tab),
                _ => {
                    control(&mut app, 'p');
                    choose(&mut app, "cpu");
                }
            }
            assert_eq!(app.controls().active(), CPU, "{via}");
            app.receive(Ok(rates(61, [100.0, 200.0, 0.0])));
            render(&mut app, 140, 42);
            match via {
                "click" => click(&mut app, 75, 23),
                "tab" => {
                    terminal::dispatch(
                        &mut app,
                        Event::Key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)),
                    );
                }
                _ => {
                    command(&mut app, "panes");
                    choose(&mut app, "network");
                }
            }
            assert_eq!(app.controls().active(), NETWORK, "{via}");
            assert_eq!(app.context().mode, Mode::Filter);
            assert_eq!(app.views.network.session.picker.query.value(), "ut");
            key(&mut app, if accept { KeyCode::Enter } else { KeyCode::Esc });
            let picker = &app.views.network.session.picker;
            assert_eq!(picker.query.value(), if accept { "ut" } else { "en" });
            assert_eq!(
                picker.rows.current().unwrap(),
                if accept { "utun0" } else { "en1" }
            );
            if !accept {
                assert_eq!(picker.rows.ids(), &["en1", "en0"]);
            }
            assert_eq!(picker.rows.marked().len(), 1);
            assert!(picker.rows.marked().contains("en0"));
            expect_copy(&mut app, Some("en0\t100 B/s\t0 B/s"));
        }
    }
}

#[test]
fn footer_and_discovery_follow_filter_sort_help_and_navigation_profile() {
    let mut app = App::new(true, None, false).unwrap();
    assert!(render(&mut app, 140, 42).contains("j Scroll cores down"));
    press(&mut app, 'n');
    assert!(render(&mut app, 140, 42).contains("Space Toggle mark"));
    command(&mut app, "navigationKeys invalid");
    assert!(app.diagnostics.latest().unwrap().contains("navigationKeys"));
    press(&mut app, 'j');
    assert!(app.diagnostics.latest().is_none());
    filter(&mut app, "absent");
    let filtered = render(&mut app, 140, 42);
    assert!(filtered.contains("FILTER") && filtered.contains("Enter Accept filter"));
    assert!(filtered.contains("No matching rows"));
    assert!(
        !app.current_actions()
            .entries
            .iter()
            .any(|e| e.action == Action::Yank)
    );
    key(&mut app, KeyCode::Esc);
    press(&mut app, '?');
    let help = render(&mut app, 140, 42);
    assert!(help.contains("Sort by column") && help.contains("Filter rows"));
    key(&mut app, KeyCode::Esc);
    command(&mut app, "sort");
    assert!(render(&mut app, 140, 42).contains(" · Sort"));
    key(&mut app, KeyCode::Esc);
    command(&mut app, "navigationKeys escapeEnter");
    assert!(app.tick(Instant::now()));
    let screen = render(&mut app, 140, 42);
    assert!(screen.contains("SCREEN · NORMAL") && screen.contains("Enter focused pane"));
    assert!(
        !app.current_actions()
            .entries
            .iter()
            .any(|e| e.action == Action::Sort)
    );
    key(&mut app, KeyCode::Enter);
    assert!(render(&mut app, 140, 42).contains("PANE · NORMAL"));
    press(&mut app, ' ');
    assert_eq!(app.views.network.session.picker.rows.marked().len(), 1);
    assert!(!app.paused);
}

#[test]
fn first_sample_empty_and_failed_are_distinct_and_empty_yank_is_silent() {
    let mut app = App::new(false, None, false).unwrap();
    render(&mut app, 140, 42);
    press(&mut app, 'n');
    let waiting = render(&mut app, 140, 42);
    assert!(waiting.contains("SAMPLING") && waiting.contains("Waiting for first sample"));
    expect_copy(&mut app, None);
    app.receive(Ok(metrics::Sample::default()));
    assert!(render(&mut app, 140, 42).contains("No non-loopback interfaces reported"));
    app.receive(Err("synthetic failure".into()));
    let failed = render(&mut app, 140, 42);
    assert!(failed.contains("FAILED") && failed.contains("synthetic failure"));
    app.receive(Ok(metrics::synthetic(1, 1.0)));
    let live = render(&mut app, 140, 42);
    assert!(live.contains("LIVE") && !live.contains("synthetic failure"));
}

#[test]
fn plain_rows_keep_cursor_marks_and_untruncated_unicode_copy_distinct() {
    let mut app = App::new(true, None, false).unwrap();
    app.ui.runtime = ConfigRuntime::load(config::definition().unwrap(), None, None, false).unwrap();
    let mut sample = rates(60, [300.0, 200.0, 100.0]);
    sample.network[0].name = "東京 e\u{301} synthetic adapter".into();
    sample.network.truncate(1);
    app.receive(Ok(sample));
    render(&mut app, 85, 32);
    press(&mut app, 'n');
    press(&mut app, ' ');
    let frame = render(&mut app, 85, 32);
    assert!(frame.contains("▐*") && frame.contains("1 marked"));
    press(&mut app, 'y');
    assert_eq!(
        app.screens.input.clipboard().take_copy().as_deref(),
        Some("東京 e\u{301} synthetic adapter\t300 B/s\t0 B/s")
    );
}

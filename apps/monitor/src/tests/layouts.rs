use super::*;
use myr::Widget;

fn resolve(source: &str) -> Configuration {
    let doc = layout::parse("monitor.myr", source).unwrap();
    config::definition()
        .unwrap()
        .resolve(&doc.overrides)
        .unwrap()
}

#[test]
fn long_config_path_keeps_reload_reason_visible_and_location_in_logs() {
    let mut app = App::new(true, None, false).unwrap();
    app.config_result(Ok(resolve("app { intervalMs: 1500 }")));
    let path = format!("{}/monitor.myr", "/synthetic/long-directory".repeat(10));
    let doc = layout::parse(&path, "app { intervalMs: 0 }").unwrap();
    let Err(error) = config::definition().unwrap().resolve(&doc.overrides) else {
        panic!("invalid interval accepted");
    };
    let located = error.to_string();
    assert!(located.starts_with(&format!("{path}:1:")));
    app.config_result(Err(error));
    assert_eq!(app.settings.interval_ms, 1500);
    let reason = "intervalMs must be between 500 and 10000";
    for width in [80, 140] {
        let frame = render(&mut app, width, 34);
        assert!(
            frame.contains(&format!("LIVE · {reason}")),
            "{width} columns"
        );
        assert!(!frame.contains("/synthetic"));
    }
    app.config_result(Ok(resolve("app { intervalMs: 1000 }")));
    assert!(!render(&mut app, 80, 34).contains(reason));
    assert!(
        app.diagnostics
            .pane
            .lines(app.theme())
            .iter()
            .any(|line| line.to_string() == located)
    );
}

#[test]
fn network_only_starts_restarts_and_reloads_with_the_same_commands() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/tests/network.myr");
    for _ in 0..2 {
        let mut app = App::new(true, Some(path.clone()), false).unwrap();
        assert_eq!(app.controls().active(), NETWORK);
        assert_eq!(app.ui.utilities.origin(), NETWORK);
        assert!(render(&mut app, 80, 20).contains("en0"));
        assert!(
            !app.current_actions()
                .entries
                .iter()
                .any(|entry| matches!(entry.action, Action::FocusPane(CPU | MEMORY | DISKS)))
        );
        key(&mut app, KeyCode::Char('j'));
        app.apply_config(resolve("screen monitor [ cpu ]")).unwrap();
        render(&mut app, 80, 20);
        assert_eq!(app.controls().active(), CPU);
        app.apply_config(resolve(include_str!("network.myr")))
            .unwrap();
        render(&mut app, 80, 20);
        assert_eq!(app.controls().active(), NETWORK);
        assert_eq!(app.ui.utilities.origin(), NETWORK);
        assert_eq!(
            app.views.network.session.picker.rows.current().unwrap(),
            "en1"
        );
    }
}

#[test]
fn sample_and_default_grids_fit_their_breakpoints_and_keep_actionable_rows() {
    for example in [true, false] {
        let mut app = App::new(true, None, false).unwrap();
        if example {
            app.apply_config(resolve(EXAMPLE_LAYOUT)).unwrap();
        }
        for (cols, rows) in [(29, 12), (30, 11)] {
            let output = render(&mut app, cols, rows);
            assert!(output.contains("Need 30×12"), "{cols}×{rows}: {output}");
        }
        for (cols, rows) in [
            (30, 12),
            (59, 23),
            (60, 22),
            (60, 23),
            (80, 20),
            (80, 21),
            (84, 30),
            (85, 30),
            (85, 31),
            (85, 32),
            (85, 34),
            (89, 34),
            (90, 29),
            (90, 30),
            (90, 34),
            (91, 31),
            (114, 32),
            (115, 32),
        ] {
            let output = render(&mut app, cols, rows);
            let visible = |pane| app.screens.focus.areas().any(|(id, _)| id == pane);
            let full = if example {
                cols >= 90 && rows >= 30
            } else {
                cols >= 85 && rows >= 32
            };
            let stacked = if example {
                rows >= 21
            } else {
                cols >= 60 && rows >= 23
            };
            assert!(visible(CPU), "{cols}×{rows}");
            assert_eq!(visible(MEMORY), stacked, "{cols}×{rows}");
            assert_eq!(visible(NETWORK), full, "{cols}×{rows}");
            assert_eq!(visible(DISKS), full, "{cols}×{rows}");
            assert_eq!(visible(LOGS), example && full);
            assert!(!output.contains("Widen pane"), "{cols}×{rows}");
            if full {
                for widget in [&app.views.disks, &app.views.network] {
                    assert!(!widget.copy_regions().unwrap().is_empty(), "{cols}×{rows}");
                }
            }
        }
    }
}

#[test]
fn resize_and_chooser_keep_the_device_and_return_from_help() {
    let mut app = App::new(true, None, false).unwrap();
    app.apply_config(resolve(EXAMPLE_LAYOUT)).unwrap();
    render(&mut app, 90, 30);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('j'));
    render(&mut app, 91, 31);
    assert_eq!(app.controls().active(), NETWORK);
    render(&mut app, 89, 30);
    assert_eq!(app.controls().active(), CPU);
    app.action(Action::Custom("panes"), 1);
    render(&mut app, 80, 20);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("network".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.ui.host.floating(), Some(NETWORK));
    assert!(render(&mut app, 80, 20).contains("en1"));
    key(&mut app, KeyCode::Char('?'));
    assert_eq!(app.controls().active(), HELP);
    render(&mut app, 80, 20);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), NETWORK);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), CPU);
    render(&mut app, 90, 34);
    assert_eq!(
        app.views.network.session.picker.rows.current().unwrap(),
        "en1"
    );
}

#[test]
fn custom_grid_error_reports_the_actual_pane_budget() {
    let mut app = App::new(true, None, false).unwrap();
    app.apply_config(resolve("screen monitor [ disks network ]"))
        .unwrap();
    let small = render(&mut app, 59, 20);
    assert!(small.contains("disks needs 30×8"));
    assert!(small.contains("29×17"));
    assert!(render(&mut app, 60, 20).contains("en0"));
}

mod interaction;
mod layouts;
mod processes;

use super::*;
use myr::{
    event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind},
    focus::Mode,
    keys::CommandScope,
    layout,
    render::Surface,
};

const EXAMPLE_LAYOUT: &str = include_str!("../examples/monitor.myr");

pub(super) fn ready(demo: bool, path: Option<PathBuf>) -> App {
    let mut app = App::new(demo, path, false).unwrap();
    app.initialize().unwrap();
    app
}

fn demo_app() -> App {
    ready(true, None)
}

fn render(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Surface::new(width, height);
    terminal.draw(|frame| terminal::draw(app, frame));
    terminal.text()
}
fn key(app: &mut App, code: KeyCode) {
    terminal::dispatch(app, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}
#[test]
fn responsive_layout_and_hidden_pane_keep_the_same_view() {
    let mut app = demo_app();
    let wide = render(&mut app, 160, 48);
    for label in [
        "cpu",
        "memory",
        "disks",
        "network",
        "32.0 GiB",
        "12 logical cores",
    ] {
        assert!(wide.contains(label), "{label}");
    }
    render(&mut app, 50, 20);
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.ui.host.floating(), Some(NETWORK));
    let selected = app.views.network.rows().current().cloned();
    assert!(render(&mut app, 50, 20).contains("network"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.ui.host.floating(), None);
    render(&mut app, 160, 48);
    assert_eq!(selected, app.views.network.rows().current().cloned());
}
#[test]
fn filter_survives_new_samples_and_cancel_restores_selection() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('/'));
    for c in "en1".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    assert_eq!(app.context().mode, Mode::Filter);
    app.receive(Ok(metrics::synthetic(61, 61.0)));
    assert_eq!(app.views.network.session.picker.query.value(), "en1");
    assert_eq!(app.views.network.rows().ids(), &["en1".to_string()]);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.views.network.session.picker.query.value(), "");
    assert_eq!(
        app.views.network.rows().current().map(String::as_str),
        Some("en0")
    );
}
#[test]
fn command_quit_and_help_are_reachable() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('?'));
    assert_eq!(app.ui.host.floating(), Some(HELP));
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("pause".into()));
    assert!(render(&mut app, 120, 40).contains("Pause"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char(':'));
    for c in "q!".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Enter);
    assert!(app.finished());
}
#[test]
fn cpu_history_does_not_depend_on_widget_visibility() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    let before = app.model.cpu_history.clone();
    app.action(Action::Custom("pause"), 1);
    assert!(app.paused);
    for size in [(40, 12), (80, 30), (120, 40)] {
        render(&mut app, size.0, size.1);
    }
    assert_eq!(before, app.model.cpu_history);
}

#[test]
fn config_changes_validate_and_preserve_selection_and_history() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    app.views.network.rows_mut().select(&"en1".to_owned());
    let doc = layout::parse("test.myr", "app { intervalMs: 1500, historySeconds: 30 } pane cpu { title: 'processor', showHistory: false }").unwrap();
    let configuration = config::definition()
        .unwrap()
        .resolve(&doc.overrides)
        .unwrap();
    app.apply_config(configuration).unwrap();
    let output = render(&mut app, 120, 40);
    assert!(output.contains("processor"));
    assert_eq!(app.settings.interval_ms, 1500);
    assert_eq!(app.model.cpu_history.len(), 60);
    assert_eq!(
        app.views.network.rows().current().map(String::as_str),
        Some("en1")
    );
    let invalid = layout::parse("bad.myr", "app { intervalMs: 1 }").unwrap();
    assert!(
        config::definition()
            .unwrap()
            .resolve(&invalid.overrides)
            .is_err()
    );
    assert_eq!(app.settings.interval_ms, 1500);
}
#[test]
fn throughput_sort_is_numeric_and_cursor_tracks_identity() {
    let mut app = demo_app();
    let mut sample = metrics::synthetic(0, 0.0);
    sample.network[0].down = Some(90.0);
    sample.network[1].down = Some(10000.0);
    sample.network[2].down = Some(1000.0);
    app.receive(Ok(sample));
    assert_eq!(app.views.network.rows().ids(), &["en1", "utun0", "en0"]);
    assert_eq!(
        app.views.network.rows().current().map(String::as_str),
        Some("en0")
    );
}

#[test]
fn sort_picker_binding_changes_the_actual_order() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('s'));
    assert!(app.views.network.sort_is_open());
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('k'));
    key(&mut app, KeyCode::Enter);
    assert!(!app.views.network.sort_is_open());
    let selected = app.views.network.rows().current().cloned();
    app.current_actions();
    render(&mut app, 120, 40);
    assert_eq!(app.views.network.rows().current(), selected.as_ref());
    assert_eq!(app.views.network.rows().ids(), &["utun0", "en1", "en0"]);
}

#[test]
fn mouse_focus_and_core_scroll_work_in_the_display_widget() {
    use myr::event::MouseEvent;
    let mut app = demo_app();
    app.model.sample.cpu = vec![25.0; 96];
    render(&mut app, 120, 40);
    let event = |kind, column, row| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    terminal::dispatch(
        &mut app,
        event(MouseEventKind::Down(MouseButton::Left), 100, 5),
    );
    assert_eq!(app.controls().active(), MEMORY);
    terminal::dispatch(
        &mut app,
        event(MouseEventKind::Down(MouseButton::Left), 8, 5),
    );
    assert_eq!(app.controls().active(), CPU);
    terminal::dispatch(&mut app, event(MouseEventKind::ScrollDown, 8, 5));
    render(&mut app, 120, 40);
    assert_eq!(app.views.core_offset, 3);
    key(&mut app, KeyCode::Char('L'));
    assert_eq!(app.controls().active(), MEMORY);
    assert_eq!(app.context().mode, Mode::Normal);
    key(&mut app, KeyCode::Char('H'));
    assert_eq!(app.controls().active(), CPU);
    key(&mut app, KeyCode::Char('p'));
    assert_eq!(app.context().mode, Mode::Pane);
    key(&mut app, KeyCode::Char('l'));
    assert_eq!(app.controls().active(), MEMORY);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.context().mode, Mode::Normal);
}

#[test]
fn an_empty_configured_title_can_render_without_panicking() {
    let mut app = demo_app();
    let document = layout::parse("test.myr", "pane cpu { title: '' }").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&document.overrides)
            .unwrap(),
    )
    .unwrap();
    assert!(render(&mut app, 120, 40).contains("logical cores"));
}

#[test]
fn command_adapter_handles_paste_navigation_and_escape() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL)),
    );
    assert_eq!(app.controls().active(), COMMANDS);
    assert_eq!(app.ui.utilities.commands.selected(), Some(1));
    terminal::dispatch(&mut app, Event::Paste("pause".into()));
    key(&mut app, KeyCode::Enter);
    assert!(app.paused);
    assert_eq!(app.controls().active(), CPU);
    key(&mut app, KeyCode::Char(':'));
    key(&mut app, KeyCode::Esc);
    assert!(!app.finished());
    assert_eq!(app.controls().active(), CPU);
}

#[test]
fn floating_table_handles_cancel_before_close_and_keeps_sort_state() {
    let mut app = demo_app();
    render(&mut app, 50, 20);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("en1".into()));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.ui.host.floating(), Some(NETWORK));
    assert_eq!(app.views.network.session.picker.query.value(), "");
    key(&mut app, KeyCode::Char('s'));
    app.receive(Ok(metrics::synthetic(61, 61.0)));
    assert!(app.views.network.sort_is_open());
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.ui.host.floating(), Some(NETWORK));
    key(&mut app, KeyCode::Char('p'));
    assert_eq!(app.context().mode, Mode::Pane);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.context().mode, Mode::Normal);
    assert_eq!(app.ui.host.floating(), Some(NETWORK));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.ui.host.floating(), None);
}

#[test]
fn disabled_table_settings_remove_controls_and_contextual_actions() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('?'));
    let help = render(&mut app, 120, 40);
    assert!(help.contains("Sort by column"));
    assert!(help.contains("Filter rows"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("en1".into()));
    let doc = layout::parse(
        "test.myr",
        "pane network { filtering: false, sorting: false }",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(app.views.network.session.picker.query.value(), "");
    assert_eq!(app.context().mode, Mode::Normal);
    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Char('s'));
    assert!(!app.views.network.is_editing());
    key(&mut app, KeyCode::Char('?'));
    let help = render(&mut app, 120, 40);
    assert!(!help.contains("Sort by column"));
    assert!(!help.contains("Filter rows"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('s'));
    assert!(app.views.disks.sort_is_open());
    let cpu = layout::parse("test.myr", "pane cpu { sorting: false }").unwrap();
    assert!(
        config::definition()
            .unwrap()
            .resolve(&cpu.overrides)
            .is_err()
    );
}

#[test]
fn pane_chooser_uses_widget_filter_and_selection() {
    let mut app = demo_app();
    render(&mut app, 100, 35);
    app.action(Action::Custom("panes"), 1);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("network".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.controls().active(), NETWORK);
    app.action(Action::Custom("panes"), 1);
    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), myr::pane::PANE_CHOOSER);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), NETWORK);
}

#[test]
fn shortcuts_commands_and_help_share_available_actions() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    for action in [
        Action::Custom("quit"),
        Action::Custom("pause"),
        Action::Help,
    ] {
        let catalog = app.current_actions();
        let entries: Vec<_> = catalog
            .entries
            .iter()
            .filter(|entry| entry.action == action)
            .collect();
        assert_eq!(entries.len(), 1);
        let entry = entries[0];
        assert!(entry.command.is_some());
        assert!(!entry.shortcuts.is_empty());
        assert_eq!(entry.as_command().unwrap().description, entry.label);
    }
    assert!(
        !app.current_actions()
            .commands()
            .unwrap()
            .entries()
            .iter()
            .any(|c| c.name.starts_with("edit"))
    );
    key(&mut app, KeyCode::Char('n'));
    assert!(
        app.current_actions()
            .commands()
            .unwrap()
            .entries()
            .iter()
            .any(|c| c.action == Action::Sort)
    );
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("sort".into()));
    key(&mut app, KeyCode::Enter);
    assert!(app.views.network.sort_is_open());
    key(&mut app, KeyCode::Esc);
    let doc = layout::parse(
        "test.myr",
        "pane network { filtering: false, sorting: false }",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    assert!(
        !app.current_actions()
            .commands()
            .unwrap()
            .entries()
            .iter()
            .any(|c| matches!(c.action, Action::Sort | Action::Filter))
    );
    let configured = actions::catalog(true, app.screens.screen());
    for (name, scope) in [
        ("editPaneConfig", CommandScope::Pane),
        ("editScreenConfig", CommandScope::Screen),
        ("editAppConfig", CommandScope::Application),
    ] {
        assert_eq!(
            configured
                .entries
                .iter()
                .find(|e| e.command.as_ref().is_some_and(|c| c.name == name))
                .unwrap()
                .scope,
            scope
        );
    }
}

#[test]
fn configured_command_pane_preserves_open_draft_clears_on_close_and_dispatches_to_origin() {
    let mut app = demo_app();
    let config = layout::parse("test.myr", "pane commands { title: 'actions', border: false } screen monitor { floating: ['help'] } [network commands]").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&config.overrides)
            .unwrap(),
    )
    .unwrap();
    render(&mut app, 120, 40);
    app.focus_pane(NETWORK);
    key(&mut app, KeyCode::Char(':'));
    assert_eq!(app.controls().active(), COMMANDS);
    assert_eq!(app.ui.host.floating(), None);
    terminal::dispatch(&mut app, Event::Paste("sort".into()));
    let open = render(&mut app, 120, 40);
    assert!(open.contains("actions"));
    assert!(open.contains(": sort"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), NETWORK);
    key(&mut app, KeyCode::Char(':'));
    assert!(!render(&mut app, 120, 40).contains(": sort"));
    terminal::dispatch(&mut app, Event::Paste("sort".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.controls().active(), NETWORK);
    assert!(app.views.network.sort_is_open());
}

#[test]
fn pane_shortcuts_keep_working_with_renamed_or_empty_titles() {
    let mut app = demo_app();
    let config = layout::parse(
        "test.myr",
        "pane cpu { title: 'processor' } pane memory { title: '' }",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&config.overrides)
            .unwrap(),
    )
    .unwrap();
    assert!(render(&mut app, 120, 40).contains("processor"));
    key(&mut app, KeyCode::Char('m'));
    assert_eq!(app.controls().active(), MEMORY);
    key(&mut app, KeyCode::Char('c'));
    assert_eq!(app.controls().active(), CPU);
    let catalog = app.current_actions();
    assert!(
        catalog
            .bindings()
            .iter()
            .any(|b| b.action == Action::FocusPane(CPU) && b.label == "Focus processor")
    );
}

#[test]
fn shared_dispatch_does_not_run_a_command_when_clicking_another_pane() {
    use myr::event::MouseEvent;
    let mut app = demo_app();
    let config = layout::parse(
        "test.myr",
        "screen monitor { floating: ['help'] } [network commands]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&config.overrides)
            .unwrap(),
    )
    .unwrap();
    render(&mut app, 120, 40);
    app.focus_pane(NETWORK);
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("quit".into()));
    render(&mut app, 120, 40);
    terminal::dispatch(
        &mut app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 10,
            row: 6,
            modifiers: KeyModifiers::NONE,
        }),
    );
    assert_eq!(app.controls().active(), NETWORK);
    assert!(!app.finished());
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("en".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.context().mode, Mode::Normal);
    assert_eq!(app.views.network.session.picker.query.value(), "en");
    assert!(app.diagnostics.latest().is_none());
}

#[test]
fn widget_configuration_preserves_filters_sort_and_hidden_view_state() {
    let mut app = demo_app();
    render(&mut app, 140, 42);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("en1".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('s'));
    key(&mut app, KeyCode::Char('j'));
    key(&mut app, KeyCode::Enter);
    let sort = app.views.network.session.sort;
    app.views.core_offset = 3;
    render(&mut app, 50, 20);
    let doc = layout::parse(
        "test.myr",
        "pane cpu { showHistory: false } pane network { showHistory: false }",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    assert!(!app.views.show_history(CPU));
    assert!(!app.views.show_history(NETWORK));
    assert!(app.views.show_history(MEMORY));
    assert_eq!(app.views.network.session.picker.query.value(), "en1");
    assert_eq!(app.views.network.session.sort, sort);
    assert_eq!(
        app.views.network.rows().current().map(String::as_str),
        Some("en1")
    );
    assert_eq!(app.views.core_offset, 3);
    assert_eq!(app.model.cpu_history.len(), 60);
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&layout::Overrides::default())
            .unwrap(),
    )
    .unwrap();
    assert!(app.views.show_history(CPU));
    assert!(app.views.show_history(NETWORK));
    assert_eq!(app.views.network.session.picker.query.value(), "en1");
}

#[test]
fn successful_commands_clear_the_query_for_the_next_invocation() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    for paused in [true, false] {
        key(&mut app, KeyCode::Char(':'));
        terminal::dispatch(&mut app, Event::Paste("pause".into()));
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.paused, paused);
        assert_eq!(app.controls().active(), CPU);
    }
}

#[test]
fn host_defaults_navigate_panes_without_advertising_unsupported_actions() {
    let mut app = demo_app();
    render(&mut app, 140, 42);
    assert_eq!(app.controls().active(), CPU);
    key(&mut app, KeyCode::Char('p'));
    assert_eq!(app.context().mode, Mode::Pane);
    key(&mut app, KeyCode::Char('l'));
    assert_eq!(app.controls().active(), MEMORY);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.context().mode, Mode::Normal);
    assert!(
        app.current_actions()
            .entries
            .iter()
            .any(|entry| entry.action == Action::Accept && entry.label == "Processes by memory")
    );
    for action in [
        Action::Down,
        Action::Left,
        Action::Right,
        Action::Filter,
        Action::Sort,
        Action::Insert,
        Action::Parent,
        Action::Back,
        Action::Forward,
        Action::Toggle,
        Action::Visual,
    ] {
        assert!(
            !app.current_actions()
                .entries
                .iter()
                .any(|entry| entry.action == action),
            "unexpected action: {action:?}"
        );
    }
    key(&mut app, KeyCode::Tab);
    assert_ne!(app.controls().active(), MEMORY);
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)),
    );
    assert_eq!(app.controls().active(), MEMORY);
    key(&mut app, KeyCode::Char(' '));
    assert!(app.paused);
    key(&mut app, KeyCode::Char(' '));
    assert!(!app.paused);
    key(&mut app, KeyCode::Char('n'));
    for action in [Action::Down, Action::Filter, Action::Sort] {
        assert!(
            app.current_actions()
                .entries
                .iter()
                .any(|entry| entry.action == action)
        );
    }
    key(&mut app, KeyCode::Char(' '));
    assert!(
        !app.paused,
        "Table selection must take priority over the pause shortcut"
    );
    assert_eq!(app.views.network.rows().marked().len(), 1);
}

#[test]
fn theme_picker_previews_and_restores_without_losing_monitor_state() {
    use myr::theme::BuiltinTheme;
    let mut app = demo_app();
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Lavender.palette()
    );
    render(&mut app, 120, 40);
    app.action(Action::Custom("pause"), 1);
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("en1".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('s'));
    key(&mut app, KeyCode::Char('j'));
    key(&mut app, KeyCode::Enter);
    let sort = app.views.network.session.sort;
    let history = app.model.cpu_history.clone();
    render(&mut app, 50, 20);
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.ui.host.floating(), Some(NETWORK));
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("theme".into()));
    key(&mut app, KeyCode::Enter);
    assert!(app.ui.runtime.session().active());
    assert_eq!(app.ui.host.floating(), Some(myr::theme::THEMES));
    key(&mut app, KeyCode::Char('/'));
    assert_eq!(app.context().mode, Mode::Filter);
    assert!(render(&mut app, 50, 20).contains("FILTER"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('j'));
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Slate.palette()
    );
    key(&mut app, KeyCode::Char('j'));
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Paper.palette()
    );
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        "lavender"
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Lavender.palette()
    );
    assert_eq!(app.controls().active(), NETWORK);
    app.action(Action::Custom("theme"), 1);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("paper".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Paper.palette()
    );
    assert_eq!(app.controls().active(), NETWORK);
    app.action(Action::Custom("theme"), 1);
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Paper.palette()
    );
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        "paper"
    );
    key(&mut app, KeyCode::Char('k'));
    assert_ne!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Paper.palette()
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        "paper"
    );
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        BuiltinTheme::Paper.palette()
    );
    assert!(app.ui.runtime.path().is_none());
    assert_eq!(app.views.network.session.picker.query.value(), "en1");
    assert_eq!(
        app.views.network.rows().current().map(String::as_str),
        Some("en1")
    );
    assert_eq!(app.views.network.session.sort, sort);
    assert_eq!(app.model.cpu_history, history);
    assert!(app.paused);
    assert_eq!(app.controls().active(), NETWORK);
    assert_eq!(app.ui.host.floating(), Some(NETWORK));
    app.current_actions();
    app.focus_pane(HELP);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("theme".into()));
    assert!(render(&mut app, 120, 40).contains(":theme"));
}

#[test]
fn interface_styles_reach_both_screen_bars_across_live_config_changes() {
    let mut app = demo_app();
    app.ui.runtime = ConfigRuntime::load(config::definition().unwrap(), None, None, true).unwrap();
    app.paused = true;
    for (style, title, mode) in [
        ("ribbon", "MYR MONITOR  \u{e0b0}", "NORMAL  \u{e0b0}"),
        ("folio", "M Y R   /   M O N I T O R", "normal"),
        ("commander", "MYR MONITOR", "NORMAL"),
        ("desktop", "M  Monitor  /  demo", "NORMAL"),
        ("tiles", "myr monitor  demo", "NORMAL"),
        ("classic", "myr monitor · demo", "PANE · NORMAL"),
    ] {
        let source = format!("app {{style: '{style}'}}");
        let doc = layout::parse("style.myr", &source).unwrap();
        app.apply_config(
            config::definition()
                .unwrap()
                .resolve(&doc.overrides)
                .unwrap(),
        )
        .unwrap();
        app.focus_pane(DISKS);
        let screen = render(&mut app, 161, 60);
        let header = screen.lines().next().unwrap();
        let footer = screen.lines().next_back().unwrap();
        assert!(
            header.contains(title) && header.contains("up "),
            "{style}: {header}"
        );
        assert!(footer.trim_start().starts_with(mode), "{style}: {footer}");
        let sampling = if style == "classic" { footer } else { header };
        assert!(
            sampling.contains("PAUSED") && sampling.contains("history"),
            "{style}: {sampling}"
        );
        assert!(footer.contains("details"), "{style}: {footer}");
        if style != "classic" {
            assert!(
                footer.contains("disks") && footer.contains("network"),
                "{style}: {footer}"
            );
        }
        let narrow = render(&mut app, 47, 22);
        assert!(
            narrow.lines().next_back().unwrap().contains("PAUSED"),
            "{style}"
        );
        assert_eq!(footer.contains("[Enter]"), style == "desktop");
    }
}

#[test]
fn configured_theme_recolors_charts_gauges_and_cached_tables() {
    use myr::render::Color;
    let mut app = demo_app();
    app.ui.runtime = ConfigRuntime::load(config::definition().unwrap(), None, None, true).unwrap();
    let document = layout::parse("colors.myr", "app {theme:'custom',themes:{custom:{base:'paper',colors:{accent:'#123456',accent2:'#234567',positive:'#345678'}}}}").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&document.overrides)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        "custom"
    );
    let mut terminal = Surface::new(140, 42);
    terminal.draw(|frame| terminal::draw(&mut app, frame));
    let buffer = terminal.buffer();
    assert_eq!(buffer[(0, 0)].bg, Color::Rgb(245, 241, 233));
    for (name, rgb, bounds) in [
        ("cpu", Color::Rgb(18, 52, 86), (0, 105, 2, 21)),
        ("memory", Color::Rgb(35, 69, 103), (105, 140, 2, 21)),
        ("disks", Color::Rgb(52, 86, 120), (0, 70, 21, 41)),
        ("network", Color::Rgb(18, 52, 86), (70, 140, 21, 41)),
    ] {
        let (left, right, top, bottom) = bounds;
        assert!(
            (top..bottom).any(|y| (left..right).any(|x| buffer[(x, y)].fg == rgb)),
            "{name} did not use the theme"
        );
    }
    assert!(
        !buffer
            .content
            .iter()
            .any(|cell| cell.bg == Color::Rgb(18, 20, 30)),
        "Hardcoded gauge or background color survived"
    );
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&layout::Overrides::default())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        "lavender"
    );
}

#[test]
fn framework_theme_pane_can_be_placed_in_monitor_layout() {
    let mut app = demo_app();
    let document = layout::parse(
        "user.myr",
        "pane themes {title:'appearance',border:false} screen monitor [cpu themes themes]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&document.overrides)
            .unwrap(),
    )
    .unwrap();
    let before = app.model.cpu_history.clone();
    assert!(render(&mut app, 120, 40).contains("appearance"));
    app.action(Action::Custom("theme"), 1);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("paper".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.ui.host.floating(), None);
    assert_eq!(app.controls().active(), myr::theme::THEMES);
    assert_eq!(
        app.ui.runtime.session().theme().palette(),
        myr::theme::BuiltinTheme::Paper.palette()
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), CPU);
    assert!(!app.ui.runtime.session().active());
    assert_eq!(app.model.cpu_history, before);
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("theme".into()));
    assert!(render(&mut app, 120, 40).contains("Preview and choose a theme"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), CPU);
}

#[test]
fn utility_help_keeps_its_origin_through_commands_and_returns_from_fixed_placement() {
    let mut app = demo_app();
    let doc = layout::parse(
        "test.myr",
        "screen monitor {floating: []} [network help commands]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    render(&mut app, 120, 40);
    app.focus_pane(NETWORK);
    app.focus_pane(HELP);
    assert!(render(&mut app, 120, 40).contains("Sort by column"));
    app.focus_pane(COMMANDS);
    terminal::dispatch(&mut app, Event::Paste("sort".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.controls().active(), NETWORK);
    assert!(app.views.network.sort_is_open());
    key(&mut app, KeyCode::Esc);
    app.focus_pane(HELP);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), NETWORK);
    assert!(app.ui.host.floating().is_none());
}

#[test]
fn logs_use_normal_pane_input_without_changing_background_picker_state() {
    let mut app = demo_app();
    render(&mut app, 120, 40);
    app.action(Action::Custom("panes"), 1);
    key(&mut app, KeyCode::Char('/'));
    app.focus_pane(LOGS);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), CPU);
    app.focus_pane(myr::pane::PANE_CHOOSER);
    assert_eq!(app.context().mode, Mode::Filter);
    app.focus_pane(LOGS);
    key(&mut app, KeyCode::Char('/'));
    assert_eq!(app.context().mode, Mode::Filter);
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    );
    assert!(app.finished());
}

#[test]
fn logs_retain_filter_and_scroll_across_updates_help_and_configuration() {
    let mut app = demo_app();
    for n in 0..30 {
        app.diagnostics
            .record("config", format!("invalid option {n}"));
    }
    app.focus_pane(LOGS);
    render(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('/'));
    terminal::dispatch(&mut app, Event::Paste("config".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('j'));
    let offset = app.diagnostics.pane.offset();
    assert!(offset > 0);
    app.diagnostics.record("sampling", "temporary failure");
    assert_eq!(app.diagnostics.pane.query(), "config");
    assert_eq!(app.diagnostics.pane.offset(), offset);
    key(&mut app, KeyCode::Char('?'));
    assert!(render(&mut app, 120, 40).contains("Filter"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), LOGS);
    let doc = layout::parse(
        "fixed.myr",
        "screen monitor {floating:['help','commands']} [cpu logs]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    app.focus_pane(CPU);
    app.focus_pane(LOGS);
    assert!(app.ui.host.floating().is_none());
    assert!(render(&mut app, 120, 40).contains("invalid option"));
    assert_eq!(app.diagnostics.pane.query(), "config");
    assert_eq!(app.diagnostics.pane.offset(), offset);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), LOGS);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.controls().active(), CPU);
}

#[test]
fn documented_monitor_layout_is_a_valid_configuration() {
    let doc = layout::parse("monitor.myr", EXAMPLE_LAYOUT).unwrap();
    let configuration = config::definition()
        .unwrap()
        .resolve(&doc.overrides)
        .unwrap();
    let mut app = demo_app();
    app.apply_config(configuration).unwrap();
    assert!(render(&mut app, 120, 40).contains("logs"));
}

#[test]
fn mismatched_widget_binding_preserves_the_active_monitor_configuration() {
    let mut app = demo_app();
    app.views.core_offset = 3;
    let interval = app.settings.interval_ms;
    let original_theme = app
        .ui
        .runtime
        .configuration()
        .app()
        .theme_name
        .value
        .clone();
    let mut definition = config::definition().unwrap();
    let mut panes = definition.panes.iter().cloned().collect::<Vec<_>>();
    panes.iter_mut().find(|p| p.id == NETWORK).unwrap().widget =
        layout::WidgetSettings::new(layout::Options::default(), |_| Ok(()));
    definition.panes = layout::PaneCatalog::new(panes).unwrap();
    let document = layout::parse("test.myr", "app {theme:'paper',intervalMs:1500} pane cpu {showHistory:false} screen monitor {title:'Rejected'}").unwrap();
    let error = app
        .apply_config(definition.resolve(&document.overrides).unwrap())
        .unwrap_err();
    assert!(error.contains("different Rust type"));
    assert!(app.views.show_history(CPU));
    assert_eq!(app.views.core_offset, 3);
    assert_eq!(app.model.cpu_history.len(), 60);
    assert_eq!(app.settings.interval_ms, interval);
    assert_ne!(app.screens.screen().title().value, "Rejected");
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        original_theme
    );
}

use super::*;
use crate::board::Face;
use myr::{
    event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    focus::Mode,
    layout,
    render::Surface,
};
use std::time::Duration;
fn draw(app: &mut App, width: u16, height: u16) -> String {
    // Pointer checks use fixed row offsets, including the spaces at each row's end.
    Surface::new(width, height)
        .draw(|frame| terminal::draw(app, frame))
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}
fn key(app: &mut App, code: KeyCode) {
    terminal::dispatch(app, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}
fn ready(difficulty: Difficulty) -> App {
    let mut app = App::new(difficulty, 42, None).unwrap();
    app.initialize().unwrap();
    app
}
fn app() -> App {
    ready(Difficulty::Beginner)
}
fn dock_status(app: &mut App, enabled: bool) {
    let profile = format!(
        "pane status {{ focusable: {enabled} }}
        screen game {{ floating: ['newGame', 'help', 'commands'] }} [board board status]
        cols < 80 || rows < 22 [board]"
    );
    let document = layout::parse("user.myr", &profile).unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&document.overrides)
            .unwrap(),
    )
    .unwrap();
}

#[test]
fn keyboard_mouse_and_commands_act_on_the_same_board() {
    let mut app = app();
    dock_status(&mut app, false);
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('l'));
    key(&mut app, KeyCode::Char('j'));
    assert_eq!(app.widgets.board.cursor, 10);
    key(&mut app, KeyCode::Char('f'));
    assert!(app.game.cells()[10].flagged);
    app.focus_pane(STATUS);
    draw(&mut app, 100, 30);
    assert_eq!(app.controls().active(), BOARD);
    terminal::dispatch(
        &mut app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 80,
            row: 10,
            modifiers: KeyModifiers::NONE,
        }),
    );
    key(&mut app, KeyCode::Tab);
    key(&mut app, KeyCode::BackTab);
    assert_eq!(app.controls().active(), BOARD);
    let area = app.widgets.board.grid.area;
    terminal::dispatch(
        &mut app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Right),
            column: area.x + 4,
            row: area.y + 1,
            modifiers: KeyModifiers::NONE,
        }),
    );
    assert_eq!(app.controls().active(), BOARD);
    assert!(!app.game.cells()[10].flagged);
    key(&mut app, KeyCode::Enter);
    assert!(app.game.cells()[10].revealed);
    assert_eq!(app.game.cells()[10].adjacent, 0);
    let cells = app.game.cells().to_vec();
    key(&mut app, KeyCode::Char('?'));
    let help = draw(&mut app, 100, 30);
    assert!(help.contains("Reveal cell"));
    assert!(help.contains("/ filter · Esc close"));
    key(&mut app, KeyCode::Char('f'));
    assert_eq!(app.game.cells(), cells);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), BOARD);
    key(&mut app, KeyCode::Char(':'));
    assert!(draw(&mut app, 100, 30).contains("Enter run · Esc cancel"));
    terminal::dispatch(&mut app, Event::Paste("right".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.widgets.board.cursor, 11);
}
#[test]
fn pane_mode_and_theme_picker_do_not_move_or_edit_cells() {
    let mut app = app();
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('f'));
    key(&mut app, KeyCode::Char('p'));
    key(&mut app, KeyCode::Char('l'));
    assert_eq!(app.controls().active(), BOARD);
    assert_eq!(app.widgets.board.cursor, 0);
    key(&mut app, KeyCode::Esc);
    app.focus_pane(BOARD);
    app.action(Action::Custom("theme"), 1);
    draw(&mut app, 100, 30);
    let cells = app.game.cells().to_vec();
    let palette = app.theme().palette();
    key(&mut app, KeyCode::Char('j'));
    assert_ne!(app.theme().palette(), palette);
    assert_eq!(app.widgets.board.cursor, 0);
    assert_eq!(app.game.cells(), cells);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.theme().palette(), palette);
    assert_eq!(app.controls().active(), BOARD);
}
#[test]
fn difficulty_selection_resets_only_on_acceptance() {
    let mut app = app();
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('f'));
    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('j'));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.game.flags(), 1);
    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.game.difficulty, Difficulty::Intermediate);
    assert_eq!(app.game.flags(), 0);
    assert_eq!(app.game.phase(), Phase::Ready);
    assert_eq!(app.controls().active(), BOARD);
}

#[test]
fn compact_difficulty_picker_preserves_play_until_enter() {
    let mut app = app();
    draw(&mut app, 24, 16);
    key(&mut app, KeyCode::Char('f'));
    key(&mut app, KeyCode::Char('l'));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.game.phase(), Phase::Playing);
    let cells = app.game.cells().to_vec();

    key(&mut app, KeyCode::Char('n'));
    let choices = draw(&mut app, 24, 16);
    assert_eq!(app.controls().active(), NEW_GAME);
    for label in ["Difficulty", "Beginner", "Intermediate", "Expert"] {
        assert!(choices.contains(label), "{choices}");
    }
    key(&mut app, KeyCode::Char('j'));
    let wide = draw(&mut app, 100, 30);
    assert!(wide.contains("16 × 16"), "{wide}");
    assert!(wide.contains("Mines"), "{wide}");
    assert!(draw(&mut app, 24, 16).contains("Intermediate"));
    assert_eq!(
        app.widgets.choices.rows().current(),
        Some(&Difficulty::Intermediate)
    );
    key(&mut app, KeyCode::Esc);
    let board = draw(&mut app, 24, 16);
    assert_eq!(app.controls().active(), BOARD);
    assert_eq!(app.game.cells(), cells);
    assert_eq!(app.widgets.board.cursor, 1);
    assert!(board.contains("Playing"), "{board}");
    assert!(board.contains("F1/10"), "{board}");

    key(&mut app, KeyCode::Char('n'));
    assert!(draw(&mut app, 24, 16).contains("Intermediate"));
    key(&mut app, KeyCode::Enter);
    let board = draw(&mut app, 24, 16);
    assert_eq!(app.controls().active(), BOARD);
    assert_eq!(app.game.difficulty, Difficulty::Intermediate);
    assert!(board.contains("Ready"), "{board}");
    assert!(board.contains("F0/40"), "{board}");
    assert!(board.contains("[■]"), "{board}");
}

#[test]
fn cursor_scrolls_the_board_and_survives_resize_and_reconfiguration() {
    let mut app = ready(Difficulty::Expert);
    draw(&mut app, 45, 18);
    assert_eq!(
        app.widgets.choices.rows().current(),
        Some(&Difficulty::Expert)
    );
    app.input(WidgetEvent::Action(Action::Custom("right"), usize::MAX));
    app.input(WidgetEvent::Action(Action::Custom("down"), usize::MAX));
    draw(&mut app, 45, 18);
    assert_eq!(app.widgets.board.cursor, 479);
    assert!(app.widgets.board.grid.left > 0 && app.widgets.board.grid.top > 0);
    key(&mut app, KeyCode::Char('f'));
    let doc=layout::parse("test.myr","screen game {floating:['help','commands']} [board newGame status] cols < 120 [newGame status] pane board {title:'minefield'}").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    draw(&mut app, 100, 35);
    app.focus_pane(BOARD);
    let output = draw(&mut app, 100, 35);
    assert!(output.contains("minefield"), "{output}");
    assert_eq!(app.ui.host.floating(), Some(BOARD));
    assert_eq!(app.widgets.board.cursor, 479);
    assert!(app.game.cells()[479].flagged);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), NEW_GAME);
}
#[test]
fn passive_status_and_fixed_difficulty_use_normal_pane_lifecycle() {
    let mut app = app();
    dock_status(&mut app, false);
    draw(&mut app, 50, 20);
    key(&mut app, KeyCode::Char('t'));
    assert!(draw(&mut app, 50, 20).contains("00:00"));
    assert!(app.ui.host.floating().is_none());
    assert_eq!(app.controls().active(), BOARD);
    key(&mut app, KeyCode::Esc);
    let doc = layout::parse(
        "test.myr",
        "screen game {floating:['help','commands']} [board newGame]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('n'));
    assert!(app.ui.host.floating().is_none());
    assert_eq!(app.controls().active(), NEW_GAME);
    key(&mut app, KeyCode::Char('j'));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.game.difficulty, Difficulty::Intermediate);
    assert_eq!(app.controls().active(), BOARD);
    key(&mut app, KeyCode::Char(':'));
    assert_eq!(app.controls().context().mode, Mode::Command);
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    );
    assert!(app.finished());
}

#[test]
fn finished_games_render_the_result_and_ignore_further_play() {
    for win in [false, true] {
        let mut app = app();
        draw(&mut app, 100, 30);
        key(&mut app, KeyCode::Enter);
        let targets: Vec<_> = app
            .game
            .cells()
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.mine != win)
            .map(|(i, _)| i)
            .collect();
        for index in targets {
            app.widgets.board.cursor = index;
            key(&mut app, KeyCode::Enter);
            if app.game.phase() == Phase::Lost {
                break;
            }
        }
        let expected = if win { Phase::Won } else { Phase::Lost };
        assert_eq!(app.game.phase(), expected);
        let output = draw(&mut app, 100, 30);
        assert!(output.contains(expected.label()));
        key(&mut app, KeyCode::Char('t'));
        let details = draw(&mut app, 100, 30);
        assert_eq!(app.controls().active(), STATUS);
        assert!(details.contains(if win {
            "Every safe cell"
        } else {
            "incorrect flag"
        }));
        key(&mut app, KeyCode::Esc);
        let compact = draw(&mut app, 24, 16);
        assert!(compact.contains(expected.label()), "{compact}");
        let cells = app.game.cells().to_vec();
        key(&mut app, KeyCode::Char('f'));
        key(&mut app, KeyCode::Char('c'));
        assert_eq!(app.game.cells(), cells);
    }
}

#[test]
fn both_presentations_show_only_visible_cell_information() {
    use myrsweeper::Cell;
    let hidden = Cell {
        mine: true,
        adjacent: 3,
        ..Cell::default()
    };
    let marked = Cell {
        flagged: true,
        ..hidden
    };
    let incorrect = Cell {
        mine: false,
        ..marked
    };
    for phase in [Phase::Ready, Phase::Playing] {
        assert_eq!(Face::visible(hidden, phase), Face::Covered);
        assert_eq!(Face::visible(Cell::default(), phase), Face::Covered);
        assert_eq!(Face::visible(marked, phase), Face::Flag);
        assert_eq!(Face::visible(incorrect, phase), Face::Flag);
    }
    assert_eq!(Face::visible(incorrect, Phase::Lost), Face::WrongFlag);
    assert_eq!(Face::visible(marked, Phase::Lost), Face::Flag);
    assert_eq!(Face::visible(hidden, Phase::Lost), Face::Mine);
    assert_eq!(Face::visible(hidden, Phase::Won), Face::Mine);
    for adjacent in 0..=8 {
        let open = Cell {
            revealed: true,
            adjacent,
            ..Cell::default()
        };
        assert_eq!(Face::visible(open, Phase::Playing), Face::Open(adjacent));
    }
}

#[test]
fn app_prefers_kitty_and_accepts_a_live_text_override_in_any_build() {
    let mut app = app();
    assert_eq!(
        app.ui.runtime.configuration().app().graphics.value,
        layout::GraphicsPreference::Kitty
    );
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('f'));
    key(&mut app, KeyCode::Char('l'));
    let document = layout::parse("user.myr", "app { graphics: 'text' }").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&document.overrides)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        app.ui.runtime.configuration().app().graphics.value,
        layout::GraphicsPreference::Text
    );
    let screen = draw(&mut app, 100, 30);
    assert!(!screen.contains("Kitty tiles"));
    assert!(app.game.cells()[0].flagged);
    assert_eq!(app.widgets.board.cursor, 1);
}

#[cfg(feature = "kitty")]
#[test]
fn board_toggle_respects_help_screen_and_command_input_and_keeps_the_game() {
    use myr::graphics::Mode as Graphics;
    let mut app = app();
    let mode = |app: &App| app.ui.runtime.session().graphics();
    let screen = draw(&mut app, 100, 30);
    if mode(&app) == Graphics::Unavailable {
        assert!(!screen.contains("v graphics") && !screen.contains("v text"));
        assert!(!screen.contains("Kitty tiles"));
        key(&mut app, KeyCode::Char('v'));
        assert_eq!(mode(&app), Graphics::Unavailable);
        return;
    }

    let next = if cfg!(feature = "voxel") {
        "v voxel"
    } else {
        "v text"
    };
    assert!(screen.contains(next) && screen.contains("Ready") && screen.contains("Kitty tiles"));
    for ch in "fl ".chars() {
        key(&mut app, KeyCode::Char(ch));
    }
    let cursor = app.widgets.board.cursor;
    let cells = app.game.cells().to_vec();
    let grid = app.widgets.board.grid.area;
    key(&mut app, KeyCode::Char('v'));
    #[cfg(feature = "voxel")]
    {
        let island = draw(&mut app, 100, 30);
        assert!(island.contains("Voxel Island") && island.contains("v text"));
        assert_eq!(mode(&app), Graphics::Graphics);
        assert_eq!(app.game.cells(), cells);
        assert_eq!(app.widgets.board.cursor, cursor);
        assert!(!app.widgets.board.island.cells_ready());
        assert!(
            app.next_tick().is_none(),
            "only the renderer can finish this frame"
        );
        key(&mut app, KeyCode::Char('v'));
    }
    let screen = draw(&mut app, 100, 30);
    let next = if cfg!(feature = "voxel") {
        "v tiles"
    } else {
        "v graphics"
    };
    assert!(screen.contains(next) && !screen.contains("Kitty tiles"));
    assert!(app.next_tick().is_none());
    assert_eq!(mode(&app), Graphics::Text);
    assert_eq!(grid, app.widgets.board.grid.area);
    key(&mut app, KeyCode::Char('?'));
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('v'));
    assert_eq!(mode(&app), Graphics::Text);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('p'));
    key(&mut app, KeyCode::Char('v'));
    assert_eq!(mode(&app), Graphics::Text);
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char(':'));
    key(&mut app, KeyCode::Char('v'));
    assert_eq!(app.controls().context().mode, Mode::Command);
    assert_eq!(mode(&app), Graphics::Text);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char(':'));
    terminal::dispatch(&mut app, Event::Paste("graphics".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(mode(&app), Graphics::Graphics);
    let output = draw(&mut app, 100, 30);
    assert!(output.contains("Playing") && output.contains("Kitty tiles"));
    assert_eq!(app.widgets.board.cursor, cursor);
    assert_eq!(app.game.cells(), cells);
    assert_eq!(app.game.phase(), Phase::Playing);
}

#[test]
fn status_focus_is_a_live_user_setting() {
    let mut app = app();
    draw(&mut app, 100, 30);
    key(&mut app, KeyCode::Char('f'));
    for enabled in [true, false, true, false] {
        dock_status(&mut app, enabled);
        draw(&mut app, 100, 30);
        if enabled {
            key(&mut app, KeyCode::Tab);
        }
        assert_eq!(
            app.controls().active(),
            if enabled { STATUS } else { BOARD }
        );
        assert!(app.game.cells()[0].flagged);
        assert_eq!(app.widgets.board.cursor, 0);
    }
}

#[cfg(feature = "voxel")]
fn wait_for_island(app: &mut App) {
    let limit = Instant::now() + Duration::from_secs(5);
    while !app.widgets.board.island.cells_ready() {
        assert!(app.next_tick().is_none(), "a pending render needs no timer");
        assert!(Instant::now() < limit, "island frame did not arrive");
        if app.tick(Instant::now()) {
            draw(app, 120, 38);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.widgets.board.island.completed_time().is_some());
}

#[cfg(feature = "voxel")]
#[test]
fn changing_levels_ignores_stale_pointer_targets_and_accepts_keyboard_input() {
    let mut app = app();
    if app.ui.runtime.session().graphics() != myr::graphics::Mode::Graphics {
        return;
    }
    key(&mut app, KeyCode::Char('v'));
    key(&mut app, KeyCode::Char('m'));
    draw(&mut app, 120, 38);
    wait_for_island(&mut app);
    assert!(app.next_tick().is_none());

    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 120, 38);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    let first = draw(&mut app, 120, 38);
    assert_eq!(app.game.width(), 16);
    assert!(!first.contains('■'));
    let cell = app.widgets.board.grid.rect(0, 0);
    let flag = MouseEventKind::Down(MouseButton::Right);
    pointer(&mut app, flag, cell.x, cell.y);
    assert_eq!(app.game.flags(), 0);
    key(&mut app, KeyCode::Char('f'));
    draw(&mut app, 120, 38);
    wait_for_island(&mut app);
    assert!(app.next_tick().is_none());
    assert!(app.game.cells()[0].flagged);
    pointer(&mut app, flag, cell.x, cell.y);
    assert_eq!(app.game.flags(), 0);
}

#[cfg(feature = "voxel")]
#[test]
fn island_motion_obeys_the_terminal_and_modal_focus_and_survives_a_new_game() {
    let mut app = app();
    if app.ui.runtime.session().graphics() != myr::graphics::Mode::Graphics {
        return;
    }
    key(&mut app, KeyCode::Char('v'));
    assert!(draw(&mut app, 120, 38).contains("Voxel Island"));
    wait_for_island(&mut app);
    assert!(app.next_tick().is_some(), "animate once the frame is ready");
    terminal::dispatch(&mut app, Event::FocusLost);
    draw(&mut app, 120, 38);
    assert_eq!(app.next_tick(), None);
    terminal::dispatch(&mut app, Event::FocusGained);
    draw(&mut app, 120, 38);
    assert!(app.next_tick().is_some());
    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 120, 38);
    assert!(app.next_tick().is_none());
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 120, 38);
    assert!(app.next_tick().is_some());
    for ch in "dmulf".chars() {
        key(&mut app, KeyCode::Char(ch));
    }
    assert!(app.game.cells()[1].flagged);
    draw(&mut app, 120, 38);
    wait_for_island(&mut app);
    assert!(app.next_tick().is_none());
    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 120, 38);
    key(&mut app, KeyCode::Enter);
    let screen = draw(&mut app, 120, 38);
    assert!(
        screen.contains("Voxel Island")
            && screen.contains("motion paused")
            && screen.contains("d digits")
            && screen.contains("Amber")
    );
    assert_eq!(app.game.flags(), 0);
    assert_ne!(app.game.seed(), 42);
    assert_eq!(app.widgets.board.cursor, 0);
}

#[test]
fn right_and_middle_clicks_use_framework_focus_and_respect_floating_panes() {
    for button in [MouseButton::Right, MouseButton::Middle] {
        let mut app = app();
        dock_status(&mut app, true);
        draw(&mut app, 100, 30);
        app.focus_pane(STATUS);
        draw(&mut app, 100, 30);
        assert_eq!(app.controls().active(), STATUS);
        app.widgets.board.cursor = 10;
        let area = app.widgets.board.grid.area;
        let click = MouseEvent {
            kind: MouseEventKind::Down(button),
            column: area.x + 1,
            row: area.y,
            modifiers: KeyModifiers::NONE,
        };
        terminal::dispatch(&mut app, Event::Mouse(click));
        assert_eq!(app.controls().active(), BOARD);
        assert_eq!(app.widgets.board.cursor, 0);
        assert_eq!(app.game.cells()[0].flagged, button == MouseButton::Right);
        app.focus_pane(NEW_GAME);
        draw(&mut app, 100, 30);
        let cells = app.game.cells().to_vec();
        terminal::dispatch(&mut app, Event::Mouse(click));
        assert_eq!(app.controls().active(), NEW_GAME);
        assert_eq!(app.game.cells(), cells);
    }
}

fn pointer(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    terminal::dispatch(
        app,
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }),
    );
}

#[cfg(feature = "kitty")]
#[test]
fn graphical_zoom_keeps_its_fraction_when_switching_to_text_and_back() {
    let mut app = app();
    if !app.ui.runtime.session().graphics().is_available() {
        return;
    }
    draw(&mut app, 120, 40);
    let center = app.widgets.board.grid.rect(4, 4);
    pointer(&mut app, MouseEventKind::ScrollUp, center.x, center.y);
    draw(&mut app, 120, 40);
    let zoom = app.widgets.board.scale;
    assert_eq!(app.widgets.board.grid.area.as_size(), Size::new(29, 10));
    assert!(
        app.ui
            .runtime
            .session_mut()
            .set_graphics(layout::GraphicsPreference::Text)
    );
    draw(&mut app, 120, 40);
    assert_eq!(app.widgets.board.grid.area.as_size(), Size::new(27, 9));
    assert!(
        app.ui
            .runtime
            .session_mut()
            .set_graphics(layout::GraphicsPreference::Kitty)
    );
    draw(&mut app, 120, 40);
    assert_eq!(app.widgets.board.grid.area.as_size(), Size::new(29, 10));
    assert_eq!(app.widgets.board.scale, zoom);
    pointer(&mut app, MouseEventKind::ScrollDown, center.x, center.y);
    draw(&mut app, 120, 40);
    assert_eq!(app.widgets.board.scale, grid::Scale::default());
}

#[test]
fn text_wheel_and_fit_are_scoped_to_the_playable_board() {
    let mut app = app();
    app.ui
        .runtime
        .session_mut()
        .set_graphics(layout::GraphicsPreference::Text);
    draw(&mut app, 120, 40);
    key(&mut app, KeyCode::Char('f'));
    key(&mut app, KeyCode::Char('l'));
    key(&mut app, KeyCode::Enter);
    let cells = app.game.cells().to_vec();
    draw(&mut app, 120, 40);
    let step = |app: &App| app.widgets.board.grid.rect(0, 0).as_size();
    let center = app.widgets.board.grid.rect(4, 4);
    pointer(&mut app, MouseEventKind::ScrollLeft, center.x, center.y);
    pointer(&mut app, MouseEventKind::ScrollDown, 101, 0);
    draw(&mut app, 120, 40);
    assert_eq!(step(&app), Size::new(3, 1));
    pointer(&mut app, MouseEventKind::ScrollUp, center.x, center.y);
    draw(&mut app, 120, 40);
    assert_eq!(step(&app), Size::new(4, 2));
    pointer(&mut app, MouseEventKind::ScrollDown, center.x, center.y);
    draw(&mut app, 120, 40);
    assert_eq!(step(&app), Size::new(3, 1));
    key(&mut app, KeyCode::Char('n'));
    draw(&mut app, 120, 40);
    pointer(&mut app, MouseEventKind::ScrollUp, 10, 10);
    assert_eq!(app.controls().active(), NEW_GAME);
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 120, 40);
    assert_eq!(step(&app), Size::new(3, 1));
    key(&mut app, KeyCode::Char('='));
    draw(&mut app, 120, 40);
    assert_eq!(step(&app), Size::new(7, 3));
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    draw(&mut app, 80, 24);
    assert_eq!(step(&app), Size::new(3, 1));
    for ch in ['-', '+'] {
        key(&mut app, KeyCode::Char(ch));
        draw(&mut app, 80, 24);
        assert_eq!(app.widgets.board.scale, grid::Scale::Fit);
    }
    for (command, expected) in [("zoomOut", 2), ("zoomIn", 3), ("zoomOut", 2)] {
        key(&mut app, KeyCode::Char(':'));
        terminal::dispatch(&mut app, Event::Paste(command.into()));
        key(&mut app, KeyCode::Enter);
        draw(&mut app, 80, 24);
        assert_eq!(step(&app).width, expected);
    }
    terminal::dispatch(&mut app, Event::Resize(120, 40));
    draw(&mut app, 120, 40);
    assert_eq!(step(&app), Size::new(2, 1));
    assert_eq!(app.widgets.board.cursor, 1);
    assert_eq!(app.game.cells(), cells);
}

#[test]
fn zoom_drag_captures_until_release_or_interruption_without_touching_cells() {
    use MouseButton::Left;
    use MouseEventKind::{Down, Drag, Up};
    let mut app = app();
    let screen = draw(&mut app, 120, 40);
    let point = |needle| {
        let i = screen[..screen.find(needle).unwrap()].chars().count() as u16;
        (i % 120, i / 120)
    };
    let (x, y) = point("●");
    let tile = app.widgets.board.grid.rect(0, 0);
    let cells = app.game.cells().to_vec();
    pointer(&mut app, Down(Left), x, y);
    assert_eq!(app.screens.input.captured_pointer(), Some((BOARD, Left)));
    pointer(&mut app, Drag(Left), 119, tile.y);
    draw(&mut app, 120, 40);
    assert_eq!(app.widgets.board.grid.rect(0, 0).as_size(), Size::new(7, 3));
    pointer(&mut app, Drag(Left), tile.x, tile.y);
    pointer(&mut app, Up(Left), tile.x, tile.y);
    assert_eq!(app.screens.input.captured_pointer(), None);
    draw(&mut app, 120, 40);
    assert_eq!(app.widgets.board.grid.rect(0, 0).as_size(), Size::new(1, 1));

    for event in [Event::FocusLost, Event::Resize(120, 40)] {
        pointer(&mut app, Down(Left), x, y);
        terminal::dispatch(&mut app, event);
        assert_eq!(app.screens.input.captured_pointer(), None);
        draw(&mut app, 120, 40);
        pointer(&mut app, Drag(Left), 119, tile.y);
        pointer(&mut app, Up(Left), 119, tile.y);
        draw(&mut app, 120, 40);
        assert_eq!(app.widgets.board.grid.rect(0, 0).as_size(), Size::new(3, 1));
    }
    let (x, y) = point("Fit");
    pointer(&mut app, Down(Left), x, y);
    pointer(&mut app, Up(Left), x, y);
    draw(&mut app, 120, 40);
    assert_eq!(app.widgets.board.scale, grid::Scale::Fit);
    assert_eq!(app.game.cells(), cells);
    assert_eq!(app.widgets.board.cursor, 0);
}

#[test]
fn styled_headings_keep_game_progress_when_the_title_no_longer_fits() {
    let app = ready(Difficulty::Expert);
    for style in myr::theme::InterfaceStyle::ALL {
        let theme = app.theme().with_interface_style(style);
        for width in [32, 80, 161] {
            let line = title::line(&app.game, Duration::ZERO, theme, width);
            let text = line.to_string();
            assert!(line.width() <= usize::from(width));
            assert!(
                text.contains("Ready") && text.contains("00:00") && text.contains("0/99"),
                "{style:?}: {text}"
            );
            if width == 161 {
                assert!(text.contains("Expert") && text.contains("30 × 16"));
                if style == myr::theme::InterfaceStyle::Ribbon {
                    assert!(text.contains("MYRSWEEPER  \u{e0b0}"));
                }
            }
        }
    }
}

#[test]
fn title_line_preserves_expert_space_and_live_progress_at_narrow_widths() {
    let mut expert = ready(Difficulty::Expert);
    let screen = draw(&mut expert, 80, 24);
    let header: String = screen.chars().take(80).collect();
    assert!(header.starts_with("myrsweeper · Expert · 30 × 16"));
    assert!(header.ends_with("Ready  00:00  Flags 0/99  Safe 0/381"));
    assert!(!screen.contains("Board controls"));
    key(&mut expert, KeyCode::Char('='));
    assert_eq!(draw(&mut expert, 80, 24).matches('■').count(), 480);
    key(&mut expert, KeyCode::Char('t'));
    assert!(draw(&mut expert, 80, 24).contains("Board controls"));
    key(&mut expert, KeyCode::Esc);
    assert_eq!(draw(&mut expert, 80, 24).matches('■').count(), 480);
    assert_eq!(expert.controls().active(), BOARD);

    let mut beginner = app();
    beginner.game.toggle_flag(0);
    beginner.game.reveal(1, Duration::from_secs(10));
    let line = |width| {
        title::line(
            &beginner.game,
            Duration::from_secs(94),
            beginner.theme(),
            width,
        )
    };
    assert!(
        line(80)
            .to_string()
            .ends_with("Playing  01:24  Flags 1/10  Safe 48/71")
    );
    assert_eq!(line(24).to_string(), "Playing 01:24 F1/10 S48");
    for width in 18..=120 {
        assert!(line(width).width() <= usize::from(width));
    }
}

#[test]
fn perf_command_floats_inside_the_board_without_displacing_shortcuts() {
    let mut app = app();
    let original = draw(&mut app, 120, 38);
    let grid = app.widgets.board.grid;
    let cells = app.game.cells().to_vec();
    let toggle = |app: &mut App| {
        key(app, KeyCode::Char(':'));
        terminal::dispatch(app, Event::Paste("perf".into()));
        key(app, KeyCode::Enter);
        draw(app, 120, 38)
    };
    let enabled = toggle(&mut app);
    assert!(enabled.contains("0 fps") && enabled.contains(":perf hide"));
    assert_eq!(grid, app.widgets.board.grid);
    assert_eq!(
        enabled.chars().skip(120 * 37).collect::<String>(),
        original.chars().skip(120 * 37).collect::<String>()
    );
    assert_eq!(original, toggle(&mut app));
    assert_eq!(app.game.cells(), cells);
    assert!(app.widgets.perf.is_none());
}

#[test]
fn floating_perf_respects_a_docked_neighbor_small_panes_and_modal_focus() {
    let mut app = app();
    dock_status(&mut app, false);
    for (width, height) in [(120, 38), (80, 24), (42, 16), (25, 13), (18, 11)] {
        let before = draw(&mut app, width, height);
        let grid = app.widgets.board.grid;
        app.widgets.perf = Some(perf::Meter::default());
        let after = draw(&mut app, width, height);
        assert!(after.contains("fps"), "{width} × {height}");
        assert_eq!(grid, app.widgets.board.grid);
        for (offset, (a, b)) in before.chars().zip(after.chars()).enumerate() {
            let x = offset as u16 % width;
            let y = offset as u16 / width;
            if y <= 1
                || y >= height - 3
                || grid.area.contains((x, y).into())
                || (width >= 80 && x >= width * 2 / 3)
            {
                assert_eq!(a, b, "{width} × {height} at {x}, {y}");
            }
        }
        app.widgets.perf = None;
    }
    app.widgets.perf = Some(perf::Meter::default());
    draw(&mut app, 120, 38);
    key(&mut app, KeyCode::Char('n'));
    let picker = draw(&mut app, 120, 38);
    assert!(picker.contains("new game") && !picker.contains("fps"));
    key(&mut app, KeyCode::Esc);
    assert!(draw(&mut app, 120, 38).contains("fps"));
}

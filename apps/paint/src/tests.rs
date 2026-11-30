use super::*;
use myr::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind},
    layout,
    ratatui::{Terminal, backend::TestBackend},
};
fn draw(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| terminal::draw(app, f)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}
fn key(app: &mut App, code: KeyCode) {
    terminal::dispatch(app, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}
fn keys(app: &mut App, text: &str) {
    for c in text.chars() {
        key(app, KeyCode::Char(c));
    }
}
fn mouse(app: &mut App, kind: MouseEventKind, x: u16, y: u16) {
    terminal::dispatch(
        app,
        Event::Mouse(MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        }),
    );
}
fn point(app: &App, x: u16, y: u16) -> (u16, u16) {
    let a = app.widgets.canvas.area;
    (a.x + x * 2, a.y + y)
}
fn app() -> App {
    let mut app = App::new(false, None).unwrap();
    draw(&mut app, 140, 36);
    app
}
fn begin(app: &mut App, x: u16, y: u16) {
    let (x, y) = point(app, x, y);
    mouse(app, MouseEventKind::Down(MouseButton::Left), x, y);
}
#[test]
fn drag_focuses_canvas_interpolates_and_releases_over_palette() {
    let mut app = app();
    app.focus_pane(TOOLS);
    draw(&mut app, 140, 36);
    begin(&mut app, 0, 0);
    assert_eq!(app.active(), CANVAS);
    let (x, y) = point(&app, 5, 0);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, y);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 135, 15);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 135, 15);
    assert_eq!(&app.canvas.pixels()[..6], &[Some([238, 100, 100]); 6]);
    assert_eq!(app.canvas.painted(), 6);
    assert_eq!(app.canvas.undo_count(), 1);
    assert!(!app.canvas.drawing());
    assert_eq!(app.active(), CANVAS);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, y + 1);
    assert_eq!(app.canvas.painted(), 6);
    keys(&mut app, "u");
    assert_eq!(app.canvas.painted(), 0);
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
    );
    assert_eq!(app.canvas.painted(), 6);
}
#[test]
fn cancelled_drag_closes_one_edit_and_floating_help_isolates_canvas() {
    for interruption in [
        Event::FocusLost,
        Event::Resize(100, 30),
        Event::Key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE)),
    ] {
        let mut app = app();
        begin(&mut app, 0, 0);
        terminal::dispatch(&mut app, interruption);
        assert!(!app.canvas.drawing());
        assert_eq!(app.canvas.undo_count(), 1);
        draw(&mut app, 100, 30);
        let before = app.canvas.pixels().to_vec();
        let (x, y) = point(&app, 3, 0);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, y);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), x, y);
        assert_eq!(app.canvas.pixels(), before);
    }
    let mut app = app();
    keys(&mut app, "?");
    draw(&mut app, 140, 36);
    begin(&mut app, 0, 0);
    assert_eq!(app.canvas.painted(), 0);
    assert_eq!(app.host.floating(), Some(HELP));
}
#[test]
fn keyboard_painting_tools_and_palette_use_the_same_document() {
    let mut app = app();
    keys(&mut app, "3L");
    assert_eq!(app.widgets.canvas.cursor, (3, 0));
    assert_eq!(app.canvas.painted(), 3);
    assert_eq!(app.canvas.undo_count(), 1);
    keys(&mut app, "eH");
    assert_eq!(app.canvas.pixels()[2], None);
    keys(&mut app, "u");
    assert_eq!(app.canvas.painted(), 3);
    keys(&mut app, "d");
    keys(&mut app, "aj");
    assert_eq!(app.ink.color, 3);
    keys(&mut app, "cJ");
    assert_eq!(app.canvas.pixels()[48 + 2], Some([244, 196, 73]));
    keys(&mut app, "tj");
    assert_eq!(app.ink.tool, Tool::Eraser);
    keys(&mut app, "c ");
    assert_eq!(app.canvas.pixels()[48 + 2], None);
}
#[test]
fn wheel_pans_without_edits_and_cursor_movement_follows_small_viewport() {
    let mut app = app();
    draw(&mut app, 45, 18);
    let (x, y) = point(&app, 0, 0);
    mouse(&mut app, MouseEventKind::ScrollDown, x, y);
    draw(&mut app, 45, 18);
    assert_eq!(app.widgets.canvas.top, 3);
    assert_eq!(app.canvas.painted(), 0);
    mouse(&mut app, MouseEventKind::ScrollRight, x, y);
    draw(&mut app, 45, 18);
    assert_eq!(app.widgets.canvas.left, 3);
    app.widget_event(WidgetEvent::Action(Action::Custom("right"), 100));
    app.widget_event(WidgetEvent::Action(Action::Custom("down"), 100));
    draw(&mut app, 45, 18);
    assert_eq!(app.widgets.canvas.cursor, (47, 23));
    assert!(app.widgets.canvas.left > 0 && app.widgets.canvas.top > 0);
    keys(&mut app, " ");
    assert_eq!(app.canvas.pixels()[48 * 24 - 1], Some([238, 100, 100]));
    keys(&mut app, "a");
    assert!(draw(&mut app, 45, 18).contains("Coral"));
    assert_eq!(app.host.floating(), Some(PALETTE));
    keys(&mut app, "j");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.ink.color, 3);
}
#[test]
fn theme_preview_and_configuration_preserve_pixels_and_history() {
    let mut app = app();
    keys(&mut app, "4L");
    let pixels = app.canvas.pixels().to_vec();
    let theme = app.theme().palette();
    app.action(Action::Custom("theme"));
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    assert_ne!(app.theme().palette(), theme);
    assert_eq!(app.canvas.pixels(), pixels);
    assert_eq!(app.canvas.undo_count(), 1);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.theme().palette(), theme);
    let doc=layout::parse("test.myr","app {theme:'paper'} pane canvas {title:'drawing'} screen paint {floating:['help','commands']} [canvas tools palette] cols < 150 [tools palette] ").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    draw(&mut app, 140, 36);
    keys(&mut app, "c");
    assert!(draw(&mut app, 140, 36).contains("drawing"));
    assert_eq!(app.host.floating(), Some(CANVAS));
    assert_eq!(app.canvas.pixels(), pixels);
    assert_eq!(app.canvas.undo_count(), 1);
    begin(&mut app, 0, 0);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 139, 35);
    assert!(!app.canvas.drawing());
    assert_eq!(app.canvas.undo_count(), 2);
}
#[test]
fn pane_mode_blocks_painting_and_live_nonfocusable_setting_is_respected() {
    let mut app = app();
    keys(&mut app, "pL");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.canvas.painted(), 0);
    let doc = layout::parse("test.myr", "pane canvas {focusable:false}").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    draw(&mut app, 140, 36);
    begin(&mut app, 0, 0);
    assert_eq!(app.canvas.painted(), 0);
    assert_ne!(app.active(), CANVAS);
}

#[test]
fn layout_reload_ends_stroke_before_hit_testing_geometry_changes() {
    let mut app = app();
    begin(&mut app, 0, 0);
    assert!(app.canvas.drawing());
    let doc = layout::parse(
        "test.myr",
        "screen paint {floating:['help','commands']} [tools canvas palette]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    assert!(!app.canvas.drawing());
    assert_eq!(app.canvas.undo_count(), 1);
    draw(&mut app, 140, 36);
    let (x, y) = point(&app, 4, 0);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, y);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), x, y);
    assert_eq!(app.canvas.painted(), 1);
}

fn edit_text(app: &mut App, text: &str) {
    keys(app, "i");
    terminal::dispatch(
        app,
        Event::Key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
    );
    keys(app, text);
    key(app, KeyCode::Enter);
}
fn command(app: &mut App, text: &str) {
    keys(app, ":");
    draw(app, 140, 36);
    keys(app, text);
    key(app, KeyCode::Enter);
}
#[test]
fn brush_form_validation_shape_and_save_commands_route_to_active_editor() {
    let mut app = app();
    keys(&mut app, "b");
    draw(&mut app, 140, 36);
    assert_eq!(app.active(), BRUSH);
    edit_text(&mut app, "0");
    keys(&mut app, "s");
    assert_eq!(app.active(), BRUSH);
    assert!(app.widgets.brush.error.is_some());
    assert_eq!(app.ink.brush.size(), 1);
    edit_text(&mut app, "3");
    key(&mut app, KeyCode::Tab);
    key(&mut app, KeyCode::Enter);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    command(&mut app, "w");
    assert_eq!(app.active(), BRUSH);
    assert_eq!(
        app.ink.brush,
        Brush::new(3, myr_paint::Shape::Circle).unwrap()
    );
    command(&mut app, "wq");
    assert_eq!(app.active(), CANVAS);
    keys(&mut app, "2l2j ");
    assert_eq!(app.canvas.painted(), 5);
    keys(&mut app, "]");
    assert_eq!(app.ink.brush.size(), 4);
    keys(&mut app, "[");
    assert_eq!(app.ink.brush.size(), 3);
}
#[test]
fn resize_form_keeps_pixels_and_crop_is_undoable_with_cursor_clamping() {
    let mut app = app();
    keys(&mut app, "8L");
    let original = app.canvas.pixels().to_vec();
    keys(&mut app, "r");
    draw(&mut app, 140, 36);
    edit_text(&mut app, "4");
    key(&mut app, KeyCode::Tab);
    edit_text(&mut app, "2");
    keys(&mut app, "s");
    assert_eq!(app.active(), CANVAS);
    assert_eq!((app.canvas.width(), app.canvas.height()), (4, 2));
    assert_eq!(app.widgets.canvas.cursor, (3, 0));
    assert_eq!(app.canvas.painted(), 3);
    keys(&mut app, "u");
    assert_eq!((app.canvas.width(), app.canvas.height()), (48, 24));
    assert_eq!(app.canvas.pixels(), original);
}
#[test]
fn custom_colors_parse_deduplicate_and_survive_palette_and_ui_theme_changes() {
    let mut app = app();
    for value in ["rgb(17, 34, 51)", "#112233"] {
        keys(&mut app, "n");
        draw(&mut app, 140, 36);
        edit_text(&mut app, value);
        keys(&mut app, "s");
        assert_eq!(app.active(), CANVAS);
        assert_eq!(app.ink.rgb(), [17, 34, 51]);
    }
    assert_eq!(app.ink.custom, vec![[17, 34, 51]]);
    keys(&mut app, " ");
    command(&mut app, "palette");
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    assert_eq!(app.ink.preset, 1);
    assert_eq!(app.ink.colors.last().unwrap().1, [17, 34, 51]);
    assert_eq!(app.canvas.pixels()[0], Some([17, 34, 51]));
    key(&mut app, KeyCode::Esc);
    app.action(Action::Custom("theme"));
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    assert_eq!(app.canvas.pixels()[0], Some([17, 34, 51]));
    key(&mut app, KeyCode::Esc);
    keys(&mut app, "n");
    draw(&mut app, 140, 36);
    edit_text(&mut app, "rgb(256, 0, 0)");
    keys(&mut app, "s");
    assert_eq!(app.active(), COLOR_PICKER);
    assert!(app.widgets.color.editor.error.is_some());
}
#[test]
fn picker_mouse_controls_and_buttons_do_not_paint_underneath() {
    let mut app = app();
    let (_, _, area) = app.widgets.palette.buttons[0];
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        area.x,
        area.y,
    );
    draw(&mut app, 140, 36);
    assert_eq!(app.active(), COLOR_PICKER);
    let hue = app.widgets.color.hue_area;
    let field = app.widgets.color.field_area;
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        hue.x,
        hue.y,
    );
    mouse(
        &mut app,
        MouseEventKind::Up(MouseButton::Left),
        hue.x,
        hue.y,
    );
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        field.right() - 1,
        field.y,
    );
    assert_eq!(app.widgets.color.value().unwrap(), [255, 0, 0]);
    mouse(
        &mut app,
        MouseEventKind::Drag(MouseButton::Left),
        field.right() - 1,
        field.bottom() - 1,
    );
    assert_eq!(app.widgets.color.value().unwrap(), [0, 0, 0]);
    terminal::dispatch(&mut app, Event::Resize(48, 24));
    draw(&mut app, 48, 24);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 0, 0);
    assert_eq!(app.widgets.color.value().unwrap(), [0, 0, 0]);
    assert_eq!(app.canvas.painted(), 0);
    keys(&mut app, "s");
    assert_eq!(app.ink.rgb(), [0, 0, 0]);
    assert_eq!(app.active(), CANVAS);
}

#[test]
fn form_drafts_survive_help_and_theme_focus_and_allow_global_quit() {
    let mut app = app();
    keys(&mut app, "n");
    draw(&mut app, 140, 36);
    edit_text(&mut app, "#123abc");
    keys(&mut app, "?");
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), COLOR_PICKER);
    assert_eq!(app.widgets.color.value().unwrap(), [18, 58, 188]);
    command(&mut app, "theme");
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), COLOR_PICKER);
    assert_eq!(app.widgets.color.value().unwrap(), [18, 58, 188]);
    keys(&mut app, "i");
    terminal::dispatch(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    );
    assert!(app.quit);
    assert_eq!(app.canvas.painted(), 0);
}

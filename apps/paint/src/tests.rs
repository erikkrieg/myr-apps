mod interaction;
mod preservation;
mod preview_reads;

use super::*;
use myr::{
    Widget,
    event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    layout,
    render::Surface,
    theme::Theme,
};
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
#[test]
fn ribbon_keeps_the_unsaved_indicator_with_the_document_name() {
    let mut app = app();
    begin(&mut app, 1, 1);
    let (x, y) = point(&app, 1, 1);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), x, y);
    keys(&mut app, ":style ribbon");
    key(&mut app, KeyCode::Enter);
    let screen = draw(&mut app, 140, 36);
    assert!(screen.contains("MYR PAINT  \u{e0b0}  untitled *"));
    assert!(screen.contains("NORMAL  \u{e0b0}"));

    app.files.path = Some("a-long-unfinished-drawing-of-a-mountain.myrpaint".into());
    let narrow = draw(&mut app, 42, 24);
    assert!(narrow.chars().take(42).any(|c| c == '*'));
}

#[test]
fn both_paint_screens_must_be_able_to_finish_a_save() {
    for name in ["paint", "documents"] {
        for pane in ["unsaved", "saveFile", "overwrite"] {
            let input = format!("screen {name} {{ panes: {{ {pane}: {{ focusable: false }} }} }}");
            let doc = layout::parse("custom.myr", &input).unwrap();
            let error = config::definition()
                .unwrap()
                .resolve(&doc.overrides)
                .unwrap_err();
            assert!(error.message.contains(pane) && error.message.contains(name));
        }
    }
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
struct TestApp {
    app: App,
    _folder: tempfile::TempDir,
}
impl std::ops::Deref for TestApp {
    type Target = App;
    fn deref(&self) -> &App {
        &self.app
    }
}
impl std::ops::DerefMut for TestApp {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}
fn ready(documents: PathBuf) -> App {
    let mut app = App::new(false, None, documents).unwrap();
    app.initialize().unwrap();
    app
}
fn app() -> TestApp {
    let folder = tempfile::tempdir().unwrap();
    let mut app = ready(folder.path().join("Pictures/Myr Paint"));
    draw(&mut app, 140, 36);
    TestApp {
        app,
        _folder: folder,
    }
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
        &mut *app,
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
        terminal::dispatch(&mut *app, interruption);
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
    assert_eq!(app.ui.host.floating(), Some(HELP));
}
#[test]
fn keyboard_painting_tools_and_palette_use_the_same_document() {
    let mut app = app();
    draw(&mut app, 140, 36);
    keys(&mut app, "L");
    assert_ne!(app.active(), CANVAS);
    keys(&mut app, "H");
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.canvas.painted(), 0);
    assert_eq!(app.canvas.undo_count(), 0);
    keys(&mut app, "3Pl");
    assert_eq!(app.widgets.canvas.cursor, (3, 0));
    assert_eq!(app.canvas.painted(), 3);
    assert_eq!(app.canvas.undo_count(), 1);
    keys(&mut app, "ePh");
    assert_eq!(app.canvas.pixels()[2], None);
    keys(&mut app, "u");
    assert_eq!(app.canvas.painted(), 3);
    keys(&mut app, "d");
    keys(&mut app, "aj");
    assert_eq!(app.ink.color, 3);
    keys(&mut app, "cPj");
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
    app.input(WidgetEvent::Action(Action::Custom("right"), 100));
    app.input(WidgetEvent::Action(Action::Custom("down"), 100));
    draw(&mut app, 45, 18);
    assert_eq!(app.widgets.canvas.cursor, (47, 23));
    assert!(app.widgets.canvas.left > 0 && app.widgets.canvas.top > 0);
    keys(&mut app, " ");
    assert_eq!(app.canvas.pixels()[48 * 24 - 1], Some([238, 100, 100]));
    keys(&mut app, "a");
    assert!(draw(&mut app, 45, 18).contains("Coral"));
    assert_eq!(app.ui.host.floating(), Some(PALETTE));
    keys(&mut app, "j");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.ink.color, 3);
}
#[test]
fn theme_preview_and_configuration_preserve_pixels_and_history() {
    let mut app = app();
    keys(&mut app, "4Pl");
    let pixels = app.canvas.pixels().to_vec();
    let theme = app.theme().palette();
    app.action(Action::Custom("theme"), 1);
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    assert_ne!(app.theme().palette(), theme);
    assert_eq!(app.canvas.pixels(), pixels);
    assert_eq!(app.canvas.undo_count(), 1);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.theme().palette(), theme);
    let doc=layout::parse("test.myr","app {theme:'paper'} pane canvas {title:'drawing'} screen paint {floating:['help','commands','unsaved','saveFile','overwrite']} [canvas tools palette] cols < 150 [tools palette] ").unwrap();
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
    assert_eq!(app.ui.host.floating(), Some(CANVAS));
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
        "screen paint {floating:['help','commands','unsaved','saveFile','overwrite']} [tools canvas palette]",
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
    if app.controls().context().mode == Mode::Normal {
        keys(app, "i");
    }
    assert_eq!(app.controls().context().mode, Mode::Insert);
    terminal::dispatch(
        app,
        Event::Key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
    );
    keys(app, text);
    key(app, KeyCode::Enter);
}
fn confirm_form(app: &mut App) {
    let pane = app.active();
    assert_eq!(app.controls().context().mode, Mode::Normal);
    keys(app, "s");
    assert_eq!(app.active(), pane);
    assert_eq!(app.controls().context().kind, myr::focus::Kind::Button);
    key(app, KeyCode::Enter);
}
fn command(app: &mut App, text: &str) {
    keys(app, ":");
    draw(app, 140, 36);
    assert!(
        app.ui.error().is_none(),
        "Command catalog: {:?}",
        app.ui.error()
    );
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
    confirm_form(&mut app);
    assert_eq!(app.active(), BRUSH);
    assert!(app.widgets.brush.error.is_some());
    assert_eq!(app.ink.brush.size(), 1);
    edit_text(&mut app, "3");
    assert!(app.widgets.brush.error.is_none());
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
    keys(&mut app, "8Pl");
    let original = app.canvas.pixels().to_vec();
    keys(&mut app, "r");
    draw(&mut app, 140, 36);
    edit_text(&mut app, "4");
    key(&mut app, KeyCode::Tab);
    edit_text(&mut app, "513");
    confirm_form(&mut app);
    assert_eq!(app.active(), RESIZE);
    assert_eq!(
        app.widgets.resize.session.focus.context().pane,
        editors::HEIGHT
    );
    assert_eq!(app.canvas.pixels(), original);
    edit_text(&mut app, "2");
    confirm_form(&mut app);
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
        assert_eq!(app.widgets.color.editor.session.mode(), Mode::Insert);
        keys(&mut app, value);
        key(&mut app, KeyCode::Tab);
        assert_eq!(app.widgets.color.editor.session.mode(), Mode::Insert);
        key(&mut app, KeyCode::Enter);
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
    app.action(Action::Custom("theme"), 1);
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    assert_eq!(app.canvas.pixels()[0], Some([17, 34, 51]));
    key(&mut app, KeyCode::Esc);
    keys(&mut app, "n");
    draw(&mut app, 140, 36);
    edit_text(&mut app, "rgb(256, 0, 0)");
    confirm_form(&mut app);
    assert_eq!(app.active(), COLOR_PICKER);
    assert!(app.widgets.color.editor.error.is_some());
}
#[test]
fn picker_mouse_controls_and_buttons_do_not_paint_underneath() {
    let mut app = app();
    let area = app
        .widgets
        .palette
        .table
        .button_area(Action::FocusPane(COLOR_PICKER))
        .unwrap();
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
    terminal::dispatch(&mut *app, Event::Resize(48, 24));
    draw(&mut app, 48, 24);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 0, 0);
    assert_eq!(app.widgets.color.value().unwrap(), [0, 0, 0]);
    assert_eq!(app.canvas.painted(), 0);
    confirm_form(&mut app);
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
        &mut *app,
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    );
    assert!(app.finished());
    assert_eq!(app.canvas.painted(), 0);
}

fn finish_read(app: &mut App) {
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while app.widgets.open.loader.loading() {
        assert!(Instant::now() < deadline, "Document read did not finish");
        app.tick(Instant::now());
        std::thread::yield_now();
    }
}
fn submit_path(app: &mut App, path: &std::path::Path) {
    draw(app, 140, 36);
    edit_text(app, &path.to_string_lossy());
    confirm_form(app);
    finish_read(app);
}
#[test]
fn quit_offers_save_discard_cancel_and_force_quit_always_exits() {
    let mut app = app();
    keys(&mut app, "Plq");
    assert!(!app.finished());
    assert_eq!(app.active(), UNSAVED);
    assert!(draw(&mut app, 140, 36).contains("Save work"));
    key(&mut app, KeyCode::Esc);
    assert!(!app.finished());
    assert_eq!(app.canvas.painted(), 1);
    keys(&mut app, "q");
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert!(app.finished());
    let mut force = self::app();
    keys(&mut force, "Plq");
    draw(&mut force, 140, 36);
    assert_eq!(force.active(), UNSAVED);
    assert!(!force.finished());
    command(&mut force, "force");
    assert!(!force.finished());
    assert!(force.widgets.unsaved.is_pending());
    key(&mut force, KeyCode::Esc);
    assert_eq!(force.active(), UNSAVED);
    command(&mut force, "q!");
    assert!(force.finished());
}
#[test]
fn save_before_quitting_waits_for_success_and_can_recover_from_io_failure() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    keys(&mut app, "Plq");
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), SAVE_FILE);
    submit_path(&mut app, &dir.path().join("missing/work.myrpaint"));
    assert!(!app.finished());
    assert_eq!(app.active(), SAVE_FILE);
    assert!(
        app.widgets
            .save
            .error
            .as_ref()
            .unwrap()
            .contains("Cannot write")
    );
    let path = dir.path().join("work.myrpaint");
    submit_path(&mut app, &path);
    assert!(app.finished());
    assert!(
        myr_paint::document::Document::load(&path)
            .unwrap()
            .matches(&app.canvas, &[])
    );
    assert!(!app.files.dirty(&app.canvas, &app.ink));
}
#[test]
fn open_guards_unsaved_work_and_invalid_documents_never_replace_the_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("saved.myrpaint");
    myr_paint::document::Document::capture(&Canvas::new(2, 3), &[[1, 2, 3]])
        .save(&target, false)
        .unwrap();
    let mut app = app();
    keys(&mut app, "Pl");
    command(&mut app, "openFile");
    submit_path(&mut app, &target);
    assert_eq!(app.active(), UNSAVED);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.canvas.painted(), 1);
    command(&mut app, "openFile");
    submit_path(&mut app, &target);
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert_eq!((app.canvas.width(), app.canvas.height()), (2, 3));
    assert_eq!(app.ink.custom, [[1, 2, 3]]);
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    assert_eq!(app.canvas.undo_count(), 0);
    let bad = dir.path().join("bad.myrpaint");
    std::fs::write(&bad, b"broken").unwrap();
    command(&mut app, "openFile");
    submit_path(&mut app, &bad);
    assert_eq!(app.active(), OPEN_FILE);
    assert!(app.widgets.open.editor.error.is_some());
    assert_eq!((app.canvas.width(), app.canvas.height()), (2, 3));
    assert_eq!(app.files.path, Some(target));
}
#[test]
fn saving_before_open_reopens_requested_work_after_saving_current_work() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("other.myrpaint");
    myr_paint::document::Document::capture(&Canvas::new(2, 3), &[])
        .save(&target, false)
        .unwrap();
    let mut app = app();
    keys(&mut app, "Pl");
    command(&mut app, "openFile");
    submit_path(&mut app, &target);
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    let current = dir.path().join("current.myrpaint");
    submit_path(&mut app, &current);
    assert_eq!(app.files.path, Some(target));
    assert_eq!((app.canvas.width(), app.canvas.height()), (2, 3));
    let (previous, _) = myr_paint::document::Document::load(&current)
        .unwrap()
        .restore();
    assert_eq!(previous.painted(), 1);
    assert!(!app.finished());
}
#[test]
fn opening_after_save_as_waits_for_the_overwrite_decision() {
    use myr_paint::document::Document;
    let mut app = app();
    let target = app._folder.path().join("next.myrpaint");
    Document::capture(&Canvas::new(2, 3), &[])
        .save(&target, false)
        .unwrap();
    let save = app._folder.path().join("previous.myrpaint");
    std::fs::write(&save, b"existing").unwrap();
    keys(&mut app, "Pl");
    command(&mut app, "openFile");
    submit_path(&mut app, &target);
    assert_eq!(app.active(), UNSAVED);
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), SAVE_FILE);
    assert!(!app.widgets.unsaved.is_pending());
    submit_path(&mut app, &save);
    assert_eq!(app.active(), OVERWRITE);
    assert_eq!(app.canvas.painted(), 1);
    assert_eq!(std::fs::read(&save).unwrap(), b"existing");
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert_eq!(Document::load(&save).unwrap().restore().0.painted(), 1);
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.files.path, Some(target));
    assert_eq!((app.canvas.width(), app.canvas.height()), (2, 3));
}

#[test]
fn save_as_and_export_confirm_overwrites_and_export_does_not_clear_dirty_state() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("work.myrpaint");
    std::fs::write(&target, b"previous").unwrap();
    let mut app = app();
    keys(&mut app, "Pl");
    command(&mut app, "saveAs");
    submit_path(&mut app, &target);
    assert_eq!(app.active(), OVERWRITE);
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    assert_eq!(std::fs::read(&target).unwrap(), b"previous");
    assert_eq!(app.active(), SAVE_FILE);
    confirm_form(&mut app);
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    keys(&mut app, "Pl");
    let output = dir.path().join("image.png");
    command(&mut app, "export");
    submit_path(&mut app, &output);
    assert!(image::open(&output).is_ok());
    assert!(app.files.dirty(&app.canvas, &app.ink));
    assert_eq!(app.files.path, Some(target));
    keys(&mut app, "u");
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    keys(&mut app, "q");
    assert!(app.finished());
}
#[test]
fn cancelling_or_leaving_save_clears_quit_intent() {
    for leave in [KeyCode::Esc, KeyCode::Char('c')] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        keys(&mut app, "Plq");
        draw(&mut app, 140, 36);
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.active(), SAVE_FILE);
        key(&mut app, KeyCode::Esc);
        key(&mut app, leave);
        command(&mut app, "saveAs");
        submit_path(&mut app, &dir.path().join("work.myrpaint"));
        assert!(!app.finished());
        assert_eq!(app.active(), CANVAS);
    }
}

#[test]
fn write_in_save_form_keeps_it_open_and_control_s_resaves_known_document() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("work.myrpaint");
    let mut app = app();
    keys(&mut app, "Pl");
    command(&mut app, "saveAs");
    draw(&mut app, 140, 36);
    edit_text(&mut app, &path.to_string_lossy());
    command(&mut app, "w");
    assert_eq!(app.active(), SAVE_FILE);
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    key(&mut app, KeyCode::Esc);
    keys(&mut app, "Pl");
    terminal::dispatch(
        &mut *app,
        Event::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
    );
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    let (canvas, _) = myr_paint::document::Document::load(&path)
        .unwrap()
        .restore();
    assert_eq!(canvas.painted(), 2);
}

#[test]
fn brush_cursor_outlines_rows_without_obscuring_pixels() {
    use myr_paint::Shape;
    for (size, shape, cursor, expected) in [
        (
            2,
            Shape::Square,
            (2, 2),
            [
                "          ",
                "          ",
                "    [  ]  ",
                "    [  ]  ",
                "          ",
            ],
        ),
        (
            5,
            Shape::Circle,
            (2, 2),
            [
                "    []    ",
                "  [    ]  ",
                "[        ]",
                "  [    ]  ",
                "    []    ",
            ],
        ),
        (
            3,
            Shape::Square,
            (0, 0),
            [
                "[  ]      ",
                "[  ]      ",
                "          ",
                "          ",
                "          ",
            ],
        ),
        (
            1,
            Shape::Square,
            (2, 2),
            [
                "          ",
                "          ",
                "    []    ",
                "          ",
                "          ",
            ],
        ),
    ] {
        for tool in [Tool::Pencil, Tool::Eraser] {
            let mut canvas = Canvas::new(5, 5);
            canvas.begin((2, 2), Some([238, 100, 100]));
            canvas.finish();
            let mut ink = Ink::new();
            ink.brush = Brush::new(size, shape).unwrap();
            ink.tool = tool;
            let mut state = CanvasView {
                cursor,
                ..Default::default()
            };
            let mut terminal = Surface::new(20, 8);
            let mut render = |focused| {
                terminal.draw(|f| {
                    let area = f.area();
                    CanvasWidget {
                        canvas: &canvas,
                        state: &mut state,
                        ink: &ink,
                    }
                    .render(
                        f,
                        myr::widget::View {
                            area,
                            outer: area,
                            focused,
                            bordered: false,
                            theme: Theme::new(true),
                        },
                    );
                });
                (state.area, terminal.buffer().clone())
            };
            let (grid, buffer) = render(true);
            for (row, expected) in expected.iter().enumerate() {
                let actual: String = (0..10)
                    .map(|col| buffer[(grid.x + col, grid.y + row as u16)].symbol())
                    .collect();
                let expected = if tool == Tool::Eraser {
                    expected.replace('[', "{").replace(']', "}")
                } else {
                    expected.to_string()
                };
                assert_eq!(actual, expected, "{tool:?} {size} {shape:?} row {row}");
            }
            assert_eq!(
                buffer[(grid.x + 4, grid.y + 2)].bg,
                myr::render::Color::Rgb(238, 100, 100)
            );
            let (_, buffer) = render(false);
            assert_eq!(buffer[(grid.x + 4, grid.y + 2)].symbol(), " ");
            assert_eq!(canvas.painted(), 1);
        }
    }
}

#[test]
fn document_browser_previews_keyboard_and_hover_selection_without_replacing_work() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("alpha.myrpaint");
    let second = dir.path().join("beta.myrpaint");
    myr_paint::document::Document::capture(&Canvas::new(3, 2), &[[1, 2, 3]])
        .save(&first, false)
        .unwrap();
    let mut blue = Canvas::new(4, 3);
    blue.begin((1, 1), Some([0, 0, 255]));
    blue.finish();
    myr_paint::document::Document::capture(&blue, &[])
        .save(&second, false)
        .unwrap();
    std::fs::write(dir.path().join("ignore.png"), b"not a document").unwrap();
    let mut app = app();
    app.load_document(first.clone()).unwrap();
    keys(&mut app, "Pl");
    let current = myr_paint::document::Document::capture(&app.canvas, &app.ink.custom);
    keys(&mut app, "o");
    assert_eq!(
        app.widgets.open.directory,
        std::fs::canonicalize(dir.path()).unwrap()
    );
    finish_read(&mut app);
    assert_eq!(app.widgets.open.preview.as_ref().unwrap().width(), 3);
    let rendered = draw(&mut app, 140, 36);
    assert!(rendered.contains("alpha.myrpaint"));
    assert!(rendered.contains("beta.myrpaint"));
    assert!(!rendered.contains("ignore.png"));
    keys(&mut app, "j");
    finish_read(&mut app);
    assert_eq!(
        app.widgets.open.preview.as_ref().unwrap().pixels(),
        blue.pixels()
    );
    keys(&mut app, "k");
    finish_read(&mut app);
    let rendered = draw(&mut app, 140, 36);
    let index = rendered[..rendered.find("beta.myrpaint").unwrap()]
        .chars()
        .count();
    mouse(
        &mut app,
        MouseEventKind::Moved,
        (index % 140) as u16,
        (index / 140) as u16,
    );
    finish_read(&mut app);
    assert_eq!(
        app.widgets.open.preview.as_ref().unwrap().pixels(),
        blue.pixels()
    );
    assert!(current.matches(&app.canvas, &app.ink.custom));
    assert_eq!(app.files.path, Some(first));
    assert_eq!(app.canvas.undo_count(), 1);
    assert!(app.files.dirty(&app.canvas, &app.ink));
    command(&mut app, "help");
    assert!(draw(&mut app, 140, 36).contains("Enter a file or folder path"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.active(), UNSAVED);
    key(&mut app, KeyCode::Esc);
    assert!(current.matches(&app.canvas, &app.ink.custom));
    assert_eq!(app.screens.screen().name(), "paint");
}
#[test]
fn document_browser_filters_navigates_and_handles_invalid_previews() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("sketches");
    std::fs::create_dir(&nested).unwrap();
    let target = nested.join("scene.myrpaint");
    myr_paint::document::Document::capture(&Canvas::new(2, 4), &[])
        .save(&target, false)
        .unwrap();
    let mut app = app();
    keys(&mut app, "o");
    submit_path(&mut app, dir.path());
    assert_eq!(
        app.widgets.open.directory,
        std::fs::canonicalize(dir.path()).unwrap()
    );
    keys(&mut app, "/sketches");
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.widgets.open.directory,
        std::fs::canonicalize(&nested).unwrap()
    );
    finish_read(&mut app);
    assert_eq!(app.widgets.open.preview.as_ref().unwrap().height(), 4);
    key(&mut app, KeyCode::Backspace);
    assert_eq!(
        app.widgets.open.directory,
        std::fs::canonicalize(dir.path()).unwrap()
    );
    let bad = dir.path().join("broken.myrpaint");
    std::fs::write(&bad, b"invalid").unwrap();
    terminal::dispatch(
        &mut *app,
        Event::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
    );
    finish_read(&mut app);
    assert!(app.widgets.open.preview_error.is_some());
    assert!(app.widgets.open.preview.is_none());
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert!(app.widgets.open.editor.error.is_some());
    assert_eq!(app.canvas.width(), 48);
    keys(&mut app, "/nothing-matches");
    assert!(app.widgets.open.preview.is_none());
    assert!(app.widgets.open.preview_error.is_none());
    assert!(draw(&mut app, 48, 24).contains("No matching documents"));
}

#[test]
fn document_defaults_and_relative_names_use_the_document_folder() {
    let mut app = app();
    let directory = app.files.directory.clone();
    assert!(!directory.exists());
    keys(&mut app, "Pl");
    command(&mut app, "saveAs");
    assert_eq!(
        app.widgets.save.value(files::PATH),
        directory.join("untitled.myrpaint").to_string_lossy()
    );
    submit_path(&mut app, std::path::Path::new("drawing"));
    assert_eq!(app.files.path, Some(directory.join("drawing.myrpaint")));
    assert!(directory.join("drawing.myrpaint").exists());
    command(&mut app, "export");
    submit_path(&mut app, std::path::Path::new("drawing.png"));
    assert!(directory.join("drawing.png").exists());
    let mut reopened = ready(directory.clone());
    draw(&mut reopened, 140, 36);
    keys(&mut reopened, "o");
    assert_eq!(
        reopened.widgets.open.directory,
        std::fs::canonicalize(&directory).unwrap()
    );
    assert!(draw(&mut reopened, 140, 36).contains("drawing.myrpaint"));
    finish_read(&mut reopened);
    assert_eq!(reopened.widgets.open.preview.as_ref().unwrap().painted(), 1);
    assert_eq!(reopened.canvas.painted(), 0);
    key(&mut reopened, KeyCode::Esc);
    assert_eq!(reopened.screens.screen().name(), "paint");
    assert_eq!(reopened.canvas.painted(), 0);
}
#[test]
fn canvas_preview_preserves_isolated_pixels_when_shrunk() {
    let mut browser = OpenBrowser::new().unwrap();
    let path = PathBuf::from("sparse.myrpaint");
    browser.show_directory(
        PathBuf::from("."),
        vec![(path, "sparse.myrpaint".into())],
        None,
    );
    let mut canvas = Canvas::new(48, 24);
    canvas.begin((1, 3), Some([255, 0, 0]));
    canvas.finish();
    browser.preview = Some(canvas);
    let mut terminal = Surface::new(20, 8);
    terminal.draw(|frame| {
        let area = frame.area();
        open::CanvasPreview(&browser).render(
            frame,
            myr::widget::View {
                area,
                outer: area,
                focused: false,
                bordered: false,
                theme: Theme::new(true),
            },
        );
    });
    assert!(
        terminal
            .buffer()
            .content
            .iter()
            .any(|cell| cell.bg == myr::render::Color::Rgb(255, 0, 0))
    );
}

#[test]
fn document_browsing_respects_screen_overrides_without_required_pane_ids() {
    let mut app = app();
    let doc = layout::parse(
        "test.myr",
        "screen paint [tools] screen documents [openFile]",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    keys(&mut app, "o");
    assert_eq!(app.screens.screen().name(), "documents");
    assert_eq!(app.active(), OPEN_FILE);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.screen().name(), "paint");
    assert_eq!(app.active(), TOOLS);
}

#[test]
fn new_file_resets_a_clean_document_without_touching_the_saved_file() {
    let mut app = app();
    let path = app._folder.path().join("existing.myrpaint");
    let original = myr_paint::document::Document::capture(&Canvas::new(2, 3), &[[1, 2, 3]]);
    original.save(&path, false).unwrap();
    app.load_document(path.clone()).unwrap();
    app.ink.tool = Tool::Eraser;
    command(&mut app, "new");
    assert_eq!(app.active(), CANVAS);
    assert_eq!((app.canvas.width(), app.canvas.height()), (48, 24));
    assert_eq!(app.canvas.painted(), 0);
    assert_eq!(app.canvas.undo_count(), 0);
    assert_eq!(app.canvas.redo_count(), 0);
    assert_eq!(app.widgets.canvas.cursor, (0, 0));
    assert_eq!(app.ink.tool, Tool::Pencil);
    assert!(app.ink.custom.is_empty());
    assert!(app.files.path.is_none());
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    let (saved, colors) = myr_paint::document::Document::load(&path)
        .unwrap()
        .restore();
    assert!(original.matches(&saved, &colors));
    command(&mut app, "saveAs");
    assert_eq!(
        app.widgets.save.value(files::PATH),
        app.files
            .directory
            .join("untitled.myrpaint")
            .to_string_lossy()
    );
    assert!(!app.finished());
}

#[test]
fn new_file_tool_and_help_share_the_guarded_command() {
    let mut app = app();
    keys(&mut app, "3Pl");
    let original = myr_paint::document::Document::capture(&app.canvas, &app.ink.custom);
    keys(&mut app, "?");
    keys(&mut app, "/new");
    key(&mut app, KeyCode::Enter);
    assert!(draw(&mut app, 140, 36).contains("New file"));
    key(&mut app, KeyCode::Esc);
    keys(&mut app, "t");
    draw(&mut app, 140, 36);
    let area = app
        .widgets
        .tools
        .table
        .button_area(Action::Custom("new"))
        .unwrap();
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        area.x + 2,
        area.y,
    );
    mouse(
        &mut app,
        MouseEventKind::Up(MouseButton::Left),
        area.x + 2,
        area.y,
    );
    assert_eq!(app.active(), UNSAVED);
    key(&mut app, KeyCode::Esc);
    assert!(original.matches(&app.canvas, &app.ink.custom));
    assert_eq!(app.canvas.undo_count(), 1);
    command(&mut app, "new");
    draw(&mut app, 140, 36);
    keys(&mut app, "jj");
    key(&mut app, KeyCode::Enter);
    assert!(original.matches(&app.canvas, &app.ink.custom));
    command(&mut app, "new");
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.canvas.painted(), 0);
    assert_eq!(app.canvas.undo_count(), 0);
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    assert!(!app.finished());
}

#[test]
fn new_file_waits_for_save_success_and_keeps_saved_content() {
    let mut app = app();
    keys(&mut app, "3Pl");
    let original = myr_paint::document::Document::capture(&app.canvas, &app.ink.custom);
    command(&mut app, "new");
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    let bad = app._folder.path().join("missing/drawing.myrpaint");
    submit_path(&mut app, &bad);
    assert_eq!(app.active(), SAVE_FILE);
    assert!(app.widgets.save.error.is_some());
    assert!(original.matches(&app.canvas, &app.ink.custom));
    let path = app._folder.path().join("drawing.myrpaint");
    submit_path(&mut app, &path);
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.canvas.painted(), 0);
    assert!(app.files.path.is_none());
    let (saved, custom) = myr_paint::document::Document::load(&path)
        .unwrap()
        .restore();
    assert!(original.matches(&saved, &custom));
    app.load_document(path.clone()).unwrap();
    keys(&mut app, "5Pl");
    command(&mut app, "new");
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.canvas.painted(), 0);
    assert_eq!(
        myr_paint::document::Document::load(&path)
            .unwrap()
            .restore()
            .0
            .painted(),
        5
    );
    assert!(!app.finished());
}

#[test]
fn cancelling_save_for_new_file_does_not_leave_a_pending_reset() {
    let mut app = app();
    keys(&mut app, "Pl");
    command(&mut app, "new");
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), SAVE_FILE);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), SAVE_FILE);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.canvas.painted(), 1);
    command(&mut app, "saveAs");
    let path = app._folder.path().join("kept.myrpaint");
    submit_path(&mut app, &path);
    assert_eq!(app.files.path, Some(path));
    assert_eq!(app.canvas.painted(), 1);
    assert!(!app.files.dirty(&app.canvas, &app.ink));
}

#[test]
fn save_describes_the_active_form_and_cannot_skip_confirmation() {
    let mut app = app();
    app.focus_pane(BRUSH);
    let actions = app.current_actions();
    assert!(
        actions
            .entries
            .iter()
            .any(|entry| entry.action == Action::Save && entry.label == "Apply changes")
    );
    app.focus_pane(CANVAS);
    keys(&mut app, "Plq");
    assert_eq!(app.active(), UNSAVED);
    for action in [Action::Save, Action::SaveClose] {
        assert!(app.current_actions().hint_key(action).is_none());
        app.input(WidgetEvent::Action(action, 1));
        assert_eq!(app.active(), UNSAVED);
        assert!(!app.finished());
    }
}

#[test]
fn canvas_save_commands_remain_available_alongside_control_s() {
    let mut app = app();
    let actions = app.current_actions();
    for (action, name) in [(Action::Save, "w"), (Action::SaveClose, "wq")] {
        assert_eq!(
            actions
                .entries
                .iter()
                .find(|entry| entry.action == action)
                .unwrap()
                .command
                .as_ref()
                .unwrap()
                .name,
            name
        );
    }
    command(&mut app, "w");
    assert_eq!(app.active(), SAVE_FILE);
}

#[test]
fn tools_buttons_can_be_reached_and_activated_by_keyboard() {
    let mut app = app();
    keys(&mut app, "3Plt");
    draw(&mut app, 85, 28);
    key(&mut app, KeyCode::Tab);
    keys(&mut app, "jj");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), UNSAVED);
    assert_eq!(app.canvas.painted(), 3);
}

#[cfg(unix)]
#[test]
fn form_editor_result_returns_to_origin_and_requires_explicit_apply() {
    use std::os::unix::process::ExitStatusExt;
    let mut app = app();
    app.focus_pane(BRUSH);
    assert!(
        app.current_actions()
            .entries
            .iter()
            .any(|a| a.command.as_ref().is_some_and(|c| c.name == "edit"))
    );
    app.widgets.brush.session.edit_with("unused-editor");
    let request = app.take_editor_request().unwrap();
    let path = std::path::PathBuf::from(request.command.get_args().last().unwrap());
    std::fs::write(&path, r#"{"size":"5","shape":"circle"}"#).unwrap();
    app.focus_pane(CANVAS);
    app.focus_pane(BRUSH);
    app.editor_finished(Ok(std::process::ExitStatus::from_raw(0)));
    assert_eq!(app.widgets.brush.value(editors::SIZE), "5");
    assert_eq!(app.ink.brush.size(), 1);
    app.input(WidgetEvent::Action(Action::Save, 1));
    assert_eq!(app.ink.brush.size(), 5);
    assert_eq!(app.ink.brush.shape(), myr_paint::Shape::Circle);
    assert_eq!(app.active(), BRUSH);
    assert_eq!(app.canvas.undo_count(), 0);
}

#[test]
fn user_form_editor_settings_override_defaults_without_discarding_form_values() {
    let mut app = app();
    app.focus_pane(BRUSH);
    app.widgets.brush.set(editors::SIZE, "7");
    let doc = layout::parse(
        "test.myr",
        "pane brush {editor:{enabled:false,open:'editor',mode:'suspend'}}",
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(app.widgets.brush.value(editors::SIZE), "7");
    assert!(app.take_editor_request().is_none());
    assert!(
        !app.current_actions()
            .entries
            .iter()
            .any(|a| a.command.as_ref().is_some_and(|c| c.name == "edit"))
    );
    let settings = app
        .screens
        .screen()
        .pane(BRUSH)
        .unwrap()
        .widget
        .get::<myr::form::FormSettings>()
        .unwrap();
    assert_eq!(settings.open, myr::form::FormOpen::Editor);
    assert_eq!(settings.mode, myr::editor::OpenMode::Suspend);
}

#[test]
fn configuration_reaches_omitted_forms_through_the_input_widget_selector() {
    let mut app = app();
    keys(&mut app, "3Pl");
    app.widgets.brush.set(editors::SIZE, "7");
    app.widgets.resize.set(editors::WIDTH, "32");
    app.widgets.save.set(files::PATH, "unfinished.myrpaint");
    app.widgets.open.event(
        WidgetEvent::Action(Action::Custom("editPath"), 1),
        Instant::now(),
    );
    assert!(app.widgets.open.commands().iter().any(|c| c.name == "edit"));
    let ids = [BRUSH, RESIZE, COLOR_PICKER, OPEN_FILE, EXPORT_FILE];
    let panes = ids
        .iter()
        .map(|id| format!("pane {} {{editor:{{enabled:false}}}}", id.0))
        .collect::<Vec<_>>()
        .join("\n");
    let doc = layout::parse(
        "test.myr",
        &format!("{panes}\nscreen paint {{floating:['unsaved','saveFile','overwrite']}} [canvas]"),
    )
    .unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    for id in ids {
        assert!(
            !app.screens
                .screen()
                .layout()
                .panes()
                .iter()
                .any(|p| p.id == id)
        );
        let TestApp { app, .. } = &mut app;
        let selected = app.widgets.select(id, &app.canvas, &app.ink);
        assert!(
            !selected
                .commands()
                .iter()
                .any(|command| command.name == "edit"),
            "{}",
            id.0
        );
    }
    assert_eq!(app.widgets.brush.value(editors::SIZE), "7");
    assert_eq!(app.widgets.resize.value(editors::WIDTH), "32");
    assert_eq!(app.widgets.save.value(files::PATH), "unfinished.myrpaint");
    assert_eq!(app.canvas.painted(), 3);
    assert_eq!(app.canvas.undo_count(), 1);
}

#[test]
fn mismatched_widget_contract_rejects_reload_before_changing_any_widget() {
    let mut app = app();
    app.focus_pane(BRUSH);
    app.widgets.brush.set(editors::SIZE, "7");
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
    panes.iter_mut().find(|p| p.id == RESIZE).unwrap().widget =
        layout::WidgetSettings::new(layout::Options::default(), |_| Ok(42usize));
    definition.panes = layout::PaneCatalog::new(panes).unwrap();
    let doc = layout::parse(
        "test.myr",
        "app {theme:'paper'} pane brush {editor:{enabled:false}} screen paint {title:'Rejected'}",
    )
    .unwrap();
    let error = app
        .apply_config(definition.resolve(&doc.overrides).unwrap())
        .unwrap_err();
    assert!(error.contains("different Rust type"));
    assert!(
        app.widgets
            .brush
            .commands()
            .iter()
            .any(|c| c.name == "edit")
    );
    assert_eq!(app.widgets.brush.value(editors::SIZE), "7");
    assert_eq!(app.active(), BRUSH);
    assert_ne!(app.screens.screen().title().value, "Rejected");
    assert_eq!(
        app.ui.runtime.configuration().app().theme_name.value,
        original_theme
    );
}

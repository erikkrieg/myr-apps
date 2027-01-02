use super::*;
use myr_paint::document::Document;
use std::fs;

fn choose_pane(app: &mut App, filter: &str) {
    command(app, "panes");
    draw(app, 140, 36);
    keys(app, "/");
    terminal::dispatch(
        app,
        Event::Key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
    );
    keys(app, filter);
    key(app, KeyCode::Enter);
    key(app, KeyCode::Enter);
    draw(app, 140, 36);
}

fn assert_prompt_hidden(app: &mut App, id: PaneId, filter: &str) {
    let origin = app.active();
    choose_pane(app, filter);
    assert_eq!(app.active(), myr::pane::PANE_CHOOSER);
    assert!(!app.screens.focus.is_available(id));
    let text = draw(app, 140, 36).to_lowercase();
    assert!(!text.contains("unsaved work"));
    assert!(!text.contains("replace file"));
    key(app, KeyCode::Esc);
    assert_eq!(app.active(), origin);
}

#[test]
fn chooser_and_direct_focus_require_a_live_decision() {
    let mut app = app();
    keys(&mut app, "Plt");
    for (id, filter) in [(OVERWRITE, "replace"), (UNSAVED, "unsaved")] {
        assert_prompt_hidden(&mut app, id, filter);
        assert_eq!(app.active(), TOOLS);
        app.action(Action::FocusPane(id), 1);
        app.focus_pane(id);
        assert_eq!(app.active(), TOOLS);
        let app = &mut app.app;
        let layout = app.screens.screen().layout().clone();
        assert!(
            !app.ui
                .host
                .open(id, &layout, app.ui.size(), &mut app.screens.focus)
        );
        let text = draw(app, 140, 36);
        assert!(!text.contains("Replace ?"));
        assert!(!text.contains("Save your work before continuing?"));
        assert_eq!(app.active(), TOOLS);
    }
    app.request_new();
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), TOOLS);
    app.decide_unsaved(UnsavedDecision::Discard(Intent::New));
    assert_eq!(app.canvas.painted(), 1);
    app.request_new();
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.canvas.painted(), 0);
    assert_prompt_hidden(&mut app, UNSAVED, "unsaved");
    assert_eq!(app.active(), CANVAS);

    let path = app._folder.path().join("existing.myrpaint");
    fs::write(&path, b"original").unwrap();
    command(&mut app, "saveAs");
    submit_path(&mut app, &path);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), SAVE_FILE);
    app.decide_overwrite(OverwriteDecision::Replace);
    assert_eq!(fs::read(&path).unwrap(), b"original");
    confirm_form(&mut app);
    draw(&mut app, 140, 36);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert_prompt_hidden(&mut app, OVERWRITE, "replace");
    assert_eq!(app.active(), CANVAS);
    assert_eq!(Document::load(&path).unwrap().restore().0.painted(), 0);
}

#[test]
fn chooser_leaving_save_cannot_quit_on_a_later_write() {
    let mut app = app();
    keys(&mut app, "Plq");
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), SAVE_FILE);
    key(&mut app, KeyCode::Esc);
    choose_pane(&mut app, "canvas");
    assert_eq!(app.active(), CANVAS);
    command(&mut app, "saveAs");
    let path = app._folder.path().join("keep.myrpaint");
    submit_path(&mut app, &path);
    assert!(!app.finished());
    assert_eq!(Document::load(&path).unwrap().restore().0.painted(), 1);
}

#[test]
fn chooser_opens_the_browser_and_keeps_a_row_at_compact_sizes() {
    let mut app = app();
    let dir = app.files.directory.clone();
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("study.myrpaint");
    Document::capture(&Canvas::new(3, 2), &[])
        .save(&path, false)
        .unwrap();
    keys(&mut app, "t");
    choose_pane(&mut app, "open");
    assert_eq!(app.screens.screen().name(), "documents");
    assert_eq!(app.widgets.open.directory, dir.canonicalize().unwrap());
    finish_read(&mut app);
    for width in [80, 84, 85, 86] {
        for height in [18, 19, 20, 23, 24, 25] {
            terminal::dispatch(&mut *app, Event::Resize(width, height));
            let text = draw(&mut app, width, height);
            assert_eq!(app.active(), OPEN_FILE);
            assert_eq!(
                app.widgets.open.selected(),
                Some(path.canonicalize().unwrap())
            );
            let occurrences = if height < 19 { 1 } else { 2 };
            assert_eq!(
                text.matches("study.myrpaint").count(),
                occurrences,
                "{width}×{height}"
            );
        }
    }
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.screen().name(), "paint");
    assert_eq!(app.active(), TOOLS);
    keys(&mut app, "o");
    draw(&mut app, 80, 20);
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.active(), CANVAS);
    assert_eq!((app.canvas.width(), app.canvas.height()), (3, 2));
}

#[test]
fn wheel_keeps_pencil_and_eraser_dabs_visible_and_undoable() {
    for key_code in [KeyCode::Char(' '), KeyCode::Enter] {
        for tool in [Tool::Pencil, Tool::Eraser] {
            let mut app = app();
            app.canvas = Canvas::new(64, 48);
            app.ink.tool = tool;
            if tool == Tool::Eraser {
                app.canvas.begin((3, 3), Some([12, 34, 56]));
                app.canvas.finish();
            }
            draw(&mut app, 80, 20);
            let (x, y) = point(&app, 0, 0);
            mouse(&mut app, MouseEventKind::ScrollDown, x, y);
            mouse(&mut app, MouseEventKind::ScrollRight, x, y);
            let text = draw(&mut app, 80, 20);
            assert!(text.contains("col 4 · row 4 · view 4,4"));
            assert!(text.contains(match tool {
                Tool::Pencil => "Space paint",
                Tool::Eraser => "Space erase",
            }));
            let original = app.canvas.pixels().to_vec();
            let edits = app.canvas.undo_count();
            let expected = (tool == Tool::Pencil).then_some([238, 100, 100]);
            key(&mut app, key_code);
            assert_eq!(app.canvas.pixels()[3 * 64 + 3], expected);
            assert_eq!(app.canvas.pixels()[0], None);
            assert_eq!(app.canvas.undo_count(), edits + 1);
            keys(&mut app, "u");
            assert_eq!(app.canvas.pixels(), original);
            begin(&mut app, 0, 0);
            terminal::dispatch(&mut *app, Event::Resize(48, 18));
            draw(&mut app, 48, 18);
            assert!(!app.canvas.drawing());
            keys(&mut app, "u");
            draw(&mut app, 48, 18);
            assert_eq!(app.canvas.pixels(), original);
            key(&mut app, key_code);
            assert_eq!(app.canvas.pixels()[3 * 64 + 3], expected);
            assert_eq!(app.canvas.pixels()[0], None);
            assert_eq!(app.canvas.undo_count(), edits + 1);
            keys(&mut app, "u");
            assert_eq!(app.canvas.pixels(), original);
        }
    }
}

#[test]
fn docked_tools_keep_both_choices_and_every_action_visible() {
    let mut app = app();
    for style in myr::theme::InterfaceStyle::ALL {
        command(&mut app, &format!("style {}", style.name()));
        assert_eq!(app.theme().interface_style(), style);
        for (width, height) in [
            (85, 24),
            (94, 26),
            (119, 24),
            (120, 27),
            (120, 28),
            (120, 29),
            (132, 42),
        ] {
            let text = draw(&mut app, width, height);
            for label in [
                "Pencil []",
                "Eraser {}",
                "Brush",
                "Resize",
                "New file",
                "Open",
                "Save as",
                "Export",
                "New color",
                "Palettes",
            ] {
                assert!(
                    text.contains(label),
                    "{style:?} {width}×{height} missing {label}"
                );
            }
        }
    }
}

#[test]
fn graphics_command_preserves_the_brush_draft_and_focused_button() {
    let mut app = app();
    keys(&mut app, "b");
    edit_text(&mut app, "7");
    keys(&mut app, "s");
    let initial = app.ui.runtime.session().graphics();
    if initial.is_available() {
        command(&mut app, "graphics");
        assert_ne!(
            app.ui.runtime.session().graphics().is_enabled(),
            initial.is_enabled()
        );
    }
    assert_eq!(app.active(), BRUSH);
    assert_eq!(app.controls().context().kind, myr::focus::Kind::Button);
    assert_eq!(app.ink.brush.size(), 1);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.ink.brush.size(), 7);
}

#[test]
fn path_input_is_visible_and_reopens_on_the_retained_value_after_tabbing_to_submit() {
    let mut app = app();
    keys(&mut app, "o");
    draw(&mut app, 132, 42);
    key(&mut app, KeyCode::Tab);
    assert!(app.widgets.open.path_focused());
    assert_eq!(app.widgets.open.editor.session.mode(), Mode::Normal);
    key(&mut app, KeyCode::Esc);
    keys(&mut app, "iSampleFile");
    assert!(draw(&mut app, 132, 42).contains("SampleFile"));
    key(&mut app, KeyCode::Tab);
    assert!(draw(&mut app, 132, 42).contains("Enter submit"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    assert!(!app.widgets.open.path_focused());
    keys(&mut app, "i2");
    let open = &app.widgets.open;
    assert_eq!(open.editor.session.mode(), Mode::Insert);
    assert_eq!(
        open.editor.value(files::PATH),
        open.directory.join("SampleFile2").to_string_lossy()
    );
    assert!(draw(&mut app, 132, 42).contains("SampleFile2"));
    key(&mut app, KeyCode::Tab);
    key(&mut app, KeyCode::Esc);
    assert!(draw(&mut app, 132, 42).contains("i path"));
    keys(&mut app, "i3");
    assert_eq!(app.widgets.open.editor.session.mode(), Mode::Insert);
    assert!(draw(&mut app, 132, 42).contains("SampleFile23"));
}

#[test]
fn short_brush_form_shows_the_value_and_choice_before_confirming() {
    let mut app = app();
    draw(&mut app, 45, 14);
    keys(&mut app, "bi");
    key(&mut app, KeyCode::Backspace);
    keys(&mut app, "22");
    assert!(draw(&mut app, 45, 14).contains("┃ 22"));
    key(&mut app, KeyCode::Tab);
    keys(&mut app, "j");
    let select = draw(&mut app, 45, 14);
    assert!(select.contains("SELECT") && select.contains("Circle"));
    key(&mut app, KeyCode::Tab);
    assert!(draw(&mut app, 45, 14).contains("Enter submit"));
    assert_eq!(app.ink.brush.size(), 1);
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.ink.brush,
        Brush::new(22, myr_paint::Shape::Circle).unwrap()
    );
}

#[test]
fn footer_and_discovery_follow_the_focused_task() {
    let mut app = app();
    keys(&mut app, "Pl");
    command(&mut app, "saveAs");
    submit_path(&mut app, std::path::Path::new("work"));
    assert!(draw(&mut app, 80, 20).contains("Saved "));
    keys(&mut app, "Pl");
    let text = draw(&mut app, 80, 20);
    assert!(!text.contains("Saved "));
    assert!(text.contains("Space paint"));
    keys(&mut app, "b");
    let text = draw(&mut app, 80, 20);
    assert!(text.contains("i/Enter edit"));
    assert!(text.contains("s focus button"));
    assert!(!text.contains("Space paint"));
    let actions = app.current_actions();
    assert!(
        !actions
            .entries
            .iter()
            .any(|a| a.action == Action::Custom("dab"))
    );
    assert!(
        actions.entries.iter().any(|a| {
            a.action == Action::SaveClose && a.label == "Apply changes and close pane"
        })
    );
    keys(&mut app, "i");
    assert!(draw(&mut app, 80, 20).contains("Enter finish"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    keys(&mut app, "q");
    assert!(draw(&mut app, 80, 20).contains("Enter choose"));
    assert!(
        !app.current_actions()
            .entries
            .iter()
            .any(|a| a.action == Action::Save)
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), CANVAS);
    keys(&mut app, "o/absent");
    let text = draw(&mut app, 80, 20);
    assert!(text.contains("cancel filter"));
    assert!(text.contains("No matching documents"));
    assert!(text.contains("└ / absent"), "{text}");
    assert_eq!(text.matches("absent").count(), 1);
}

#[test]
fn navigation_profile_and_form_help_stop_advertising_canvas_input() {
    let mut app = app();
    keys(&mut app, "b?");
    draw(&mut app, 140, 36);
    keys(&mut app, "/apply changes");
    key(&mut app, KeyCode::Enter);
    let text = draw(&mut app, 140, 36);
    assert!(text.contains("Apply changes and close pane"));
    assert!(!text.contains("Paint current cell"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), BRUSH);
    confirm_form(&mut app);
    assert_eq!(app.active(), CANVAS);

    let doc = layout::parse("test.myr", "app { navigationKeys: 'escapeEnter' }").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&doc.overrides)
            .unwrap(),
    )
    .unwrap();
    draw(&mut app, 80, 20);
    if app.controls().context().mode == Mode::Normal {
        key(&mut app, KeyCode::Esc);
    }
    let screen = draw(&mut app, 80, 20);
    assert!(screen.contains("SCREEN · NORMAL"));
    assert!(!screen.contains("Space paint"));
    key(&mut app, KeyCode::Enter);
    assert!(draw(&mut app, 80, 20).contains("PANE · NORMAL"));
    assert_eq!(app.canvas.painted(), 0);
    keys(&mut app, " ");
    assert_eq!(app.canvas.painted(), 1);
}

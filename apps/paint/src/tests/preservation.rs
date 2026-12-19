use super::*;
use myr_paint::document::Document;
use std::{fs, path::Path};

fn control(app: &mut App, key: char) {
    terminal::dispatch(
        app,
        Event::Key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL)),
    );
}

fn drawing(path: &Path) -> TestApp {
    let mut app = app();
    app.load_document(path.into()).unwrap();
    keys(&mut app, "Pl");
    app
}

fn save_via(app: &mut App, route: &str) {
    match route {
        "Ctrl-S" => control(app, 's'),
        "w" | "wq" => command(app, route),
        _ => {
            command(app, route);
            if route == "openFile" {
                submit_path(app, Path::new("other.myrpaint"));
            }
            assert_eq!(app.active(), UNSAVED);
            draw(app, 140, 36);
            key(app, KeyCode::Enter);
        }
    }
    assert_eq!(app.active(), OVERWRITE, "{route}");
    draw(app, 140, 36);
    assert!(!app.finished());
    assert!(app.files.dirty(&app.canvas, &app.ink));
    assert_eq!(app.canvas.pixels()[1], Some([238, 100, 100]));
}

const LOCAL: &[u8] = b"{\"version\":1,\"width\":3,\"height\":2,\"pixels\":[null,[238,100,100],null,null,null,null],\"custom_colors\":[]}\n";

#[test]
fn competing_saves_and_deletion_guard_every_document_route() {
    for route in ["Ctrl-S", "w", "wq", "new", "openFile", "quit"] {
        for deleted in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("work.myrpaint");
            let other = dir.path().join("other.myrpaint");
            Document::capture(&Canvas::new(3, 2), &[])
                .save(&path, false)
                .unwrap();
            Document::capture(&Canvas::new(2, 3), &[])
                .save(&other, false)
                .unwrap();
            let mut local = drawing(&path);
            let external = if deleted {
                fs::remove_file(&path).unwrap();
                None
            } else {
                let mut peer = app();
                peer.load_document(path.clone()).unwrap();
                keys(&mut peer, "Pj");
                control(&mut peer, 's');
                assert!(!peer.files.dirty(&peer.canvas, &peer.ink));
                let bytes = fs::read(&path).unwrap();
                assert_ne!(bytes, LOCAL);
                Some(bytes)
            };
            save_via(&mut local, route);
            key(&mut local, KeyCode::Enter);
            assert_eq!(local.active(), CANVAS);
            assert!(!local.finished());
            assert_eq!(fs::read(&path).ok(), external);
            keys(&mut local, "u");
            assert_eq!(local.canvas.painted(), 0);
            control(&mut local, 'r');
            assert_eq!(local.canvas.pixels()[1], Some([238, 100, 100]));
            save_via(&mut local, route);
            keys(&mut local, if deleted { "jj" } else { "jjj" });
            key(&mut local, KeyCode::Enter);
            assert_eq!(fs::read(&path).unwrap(), LOCAL, "{route}");
            assert_eq!(local.finished(), matches!(route, "wq" | "quit"));
            assert!(!local.files.dirty(&local.canvas, &local.ink));
            match route {
                "new" => assert!(local.files.path.is_none()),
                "openFile" => assert_eq!(local.canvas.width(), 2),
                _ => assert_eq!(local.files.path.as_ref(), Some(&path)),
            }
        }
    }
}

#[test]
fn changed_again_requires_fresh_consent_and_save_as_preserves_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("work.myrpaint");
    let copy = dir.path().join("copy.myrpaint");
    Document::capture(&Canvas::new(3, 2), &[])
        .save(&path, false)
        .unwrap();
    let mut local = drawing(&path);
    let mut same_pixels = fs::read(&path).unwrap();
    same_pixels.push(b' ');
    fs::write(&path, &same_pixels).unwrap();
    save_via(&mut local, "wq");
    fs::write(&path, b"newer").unwrap();
    keys(&mut local, "jjj");
    key(&mut local, KeyCode::Enter);
    assert_eq!(local.active(), OVERWRITE);
    assert!(!local.finished());
    assert_eq!(fs::read(&path).unwrap(), b"newer");
    draw(&mut local, 140, 36);
    keys(&mut local, "j");
    key(&mut local, KeyCode::Enter);
    assert_eq!(local.active(), SAVE_FILE);
    submit_path(&mut local, &copy);
    assert!(local.finished());
    assert_eq!(fs::read(&path).unwrap(), b"newer");
    assert_eq!(fs::read(&copy).unwrap(), LOCAL);
}

#[test]
fn reload_requires_valid_disk_contents_and_cancels_pending_new() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("work.myrpaint");
    Document::capture(&Canvas::new(3, 2), &[])
        .save(&path, false)
        .unwrap();
    let mut local = drawing(&path);
    fs::write(&path, b"broken").unwrap();
    save_via(&mut local, "new");
    keys(&mut local, "jj");
    key(&mut local, KeyCode::Enter);
    assert_eq!(local.canvas.undo_count(), 1);
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    let latest = Document::capture(&Canvas::new(4, 3), &[[12, 34, 56]]);
    latest.save(&path, true).unwrap();
    save_via(&mut local, "new");
    keys(&mut local, "jj");
    key(&mut local, KeyCode::Enter);
    assert_eq!(local.active(), CANVAS);
    assert!(latest.matches(&local.canvas, &local.ink.custom));
    assert_eq!(local.canvas.undo_count(), 0);
    keys(&mut local, "Pl");
    control(&mut local, 's');
    keys(&mut local, "Pl");
    control(&mut local, 's');
    assert_eq!(local.active(), CANVAS);
    assert_eq!(Document::load(&path).unwrap().restore().0.painted(), 2);
}

#[test]
fn full_palette_rejects_a_new_color_and_round_trips_existing_colors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("palette.myrpaint");
    let colors: Vec<_> = (0..4096).map(|i| [0, (i >> 8) as u8, i as u8]).collect();
    let mut canvas = Canvas::new(2, 1);
    canvas.begin((1, 0), Some([0, 15, 255]));
    canvas.finish();
    let original = Document::capture(&canvas, &colors);
    original.save(&path, false).unwrap();
    let mut app = app();
    app.load_document(path.clone()).unwrap();
    let before = app.ink.colors.clone();
    let selected = app.ink.rgb();
    keys(&mut app, "n");
    draw(&mut app, 140, 36);
    edit_text(&mut app, "#abcdef");
    keys(&mut app, "s");
    assert_eq!(app.active(), COLOR_PICKER);
    assert!(draw(&mut app, 140, 36).contains("4096"));
    assert_eq!(app.ink.colors, before);
    assert_eq!(app.ink.rgb(), selected);
    assert!(original.matches(&app.canvas, &app.ink.custom));
    edit_text(&mut app, "#000fff");
    keys(&mut app, "s");
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.ink.rgb(), [0, 15, 255]);
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    control(&mut app, 's');
    assert_eq!(app.active(), CANVAS);
    let (reopened, palette) = Document::load(&path).unwrap().restore();
    assert_eq!(reopened.pixels(), &[None, Some([0, 15, 255])]);
    assert_eq!(palette, colors);
}

#[cfg(unix)]
fn external_edit(app: &mut App, pane: PaneId, text: &str) {
    use std::os::unix::process::ExitStatusExt;
    app.widgets
        .editor(pane)
        .unwrap()
        .session
        .edit_with("unused-editor");
    let request = app.take_editor_request().unwrap();
    let path = PathBuf::from(request.command.get_args().last().unwrap());
    fs::write(path, text).unwrap();
    app.editor_finished(Ok(std::process::ExitStatus::from_raw(0)));
}

#[cfg(unix)]
fn save_button(app: &mut App) -> (u16, u16) {
    let screen = draw(app, 140, 36);
    let label = screen.rfind("save document").unwrap();
    let index = screen[..label].chars().count();
    ((index % 140) as u16, (index / 140) as u16)
}

#[cfg(unix)]
#[test]
fn invalid_external_path_blocks_button_save_commands_and_click_until_corrected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("work.myrpaint");
    let corrected = dir.path().join("corrected.myrpaint");
    Document::capture(&Canvas::new(3, 2), &[])
        .save(&path, false)
        .unwrap();
    let before = fs::read(&path).unwrap();
    let mut app = drawing(&path);
    app.focus_pane(SAVE_FILE);
    external_edit(&mut app, SAVE_FILE, "{");
    assert_eq!(app.widgets.save.value(files::PATH), path.to_string_lossy());
    let unchanged = |app: &App| {
        assert_eq!(app.active(), SAVE_FILE);
        assert!(app.files.dirty(&app.canvas, &app.ink));
        assert!(!app.finished());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!corrected.exists());
    };
    draw(&mut app, 140, 36);
    key(&mut app, KeyCode::Tab);
    assert_eq!(
        app.widgets.save.session.focus.context().pane,
        PaneId("apply")
    );
    let check_route = |app: &mut App, route: &str| {
        unchanged(app);
        let reached_paint = app.widgets.save.error.take().is_some();
        eprintln!("{route} reached the Paint submission guard = {reached_paint}");
    };
    key(&mut app, KeyCode::Enter);
    check_route(&mut app, "Enter");
    keys(&mut app, "s");
    check_route(&mut app, "s");
    control(&mut app, 's');
    check_route(&mut app, "Ctrl-S");
    for name in ["w", "wq"] {
        command(&mut app, name);
        check_route(&mut app, name);
    }
    let (x, y) = save_button(&mut app);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), x, y);
    check_route(&mut app, "click");
    app.request_new();
    unchanged(&app);
    for action in [Action::Save, Action::SaveClose, Action::Custom("submit")] {
        app.action(action, 1);
        unchanged(&app);
        app.submit_file(SAVE_FILE, action);
        unchanged(&app);
        assert!(app.widgets.save.error.is_some());
    }
    external_edit(&mut app, SAVE_FILE, r#"{"path":"corrected.myrpaint"}"#);
    unchanged(&app);
    let (x, y) = save_button(&mut app);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    let on_press = myr_paint::document::Revision::destination(&corrected).unwrap();
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), x, y);
    if on_press.is_some() {
        let on_release = myr_paint::document::Revision::destination(&corrected).unwrap();
        assert_eq!(on_release, on_press);
    }
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.files.path.as_ref(), Some(&corrected));
    assert!(!app.files.dirty(&app.canvas, &app.ink));
    assert_eq!(fs::read(&corrected).unwrap(), LOCAL);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn invalid_external_edits_cannot_apply_other_paint_forms() {
    for pane in [BRUSH, RESIZE, COLOR_PICKER, EXPORT_FILE, OPEN_FILE] {
        let mut app = app();
        let target = app._folder.path().join("other.myrpaint");
        let image = app._folder.path().join("image.png");
        Document::capture(&Canvas::new(3, 2), &[])
            .save(&target, false)
            .unwrap();
        app.focus_pane(pane);
        draw(&mut app, 140, 36);
        match pane {
            BRUSH => app.widgets.brush.set(editors::SIZE, "7"),
            RESIZE => app.widgets.resize.set(editors::WIDTH, "5"),
            COLOR_PICKER => app.widgets.color.editor.set(editors::COLOR, "#123456"),
            EXPORT_FILE => app.widgets.export.set(files::PATH, image.to_string_lossy()),
            OPEN_FILE => edit_text(&mut app, &target.to_string_lossy()),
            _ => unreachable!(),
        }
        external_edit(&mut app, pane, "invalid");
        for action in [Action::Save, Action::SaveClose, Action::Custom("submit")] {
            app.editor_action(pane, action);
            assert_eq!(app.active(), pane);
            assert!(app.widgets.editor(pane).unwrap().error.is_some());
            assert_eq!(app.ink.brush.size(), 1);
            assert_eq!(app.canvas.width(), 48);
            assert_eq!(app.canvas.undo_count(), 0);
            assert!(app.ink.custom.is_empty());
            assert!(app.files.path.is_none());
            assert!(!image.exists());
        }
    }
}

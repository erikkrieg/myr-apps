use super::*;
use crate::space::Vec3;
use std::{fs, path::Path};

fn planets() -> App {
    let mut app = app();
    let mut settings = app.lab.settings.with_scene(Scene::Planets { single: true });
    settings.width = 160;
    settings.fps = 2;
    app.apply(settings, false);
    app
}

fn render(app: &mut App) -> String {
    let text = draw(app, 80, 24);
    finish_frame(app);
    text
}

fn wait_for_playback(app: &mut App) -> String {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let text = render(app);
        if !text.contains("Creating GIF") {
            assert!(text.contains("Playing GIF"), "{text}");
            return text;
        }
        assert!(Instant::now() < deadline, "{text}");
        assert!(app.wake_at().is_none(), "the encoder wakes the UI");
        std::thread::sleep(Duration::from_millis(5));
        app.on_tick(Instant::now());
    }
}

fn save_as(app: &mut App, path: &Path) -> String {
    key(app, KeyCode::Enter);
    assert!(render(app).contains("Save GIF as"));
    terminal::dispatch(
        app,
        Event::Key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
    );
    terminal::dispatch(app, Event::Paste(path.display().to_string()));
    terminal::dispatch(
        app,
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::Enter,
            KeyModifiers::NONE,
            myr::event::KeyEventKind::Repeat,
        )),
    );
    assert!(render(app).contains("Save GIF as"));
    key(app, KeyCode::Tab);
    key(app, KeyCode::Enter);
    render(app)
}

fn try_interactions(app: &mut App) {
    for c in "gG vrp.][_?liyq".chars() {
        press(app, c);
    }
    command(app, "restart");
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Drag(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
        MouseEventKind::ScrollUp,
    ] {
        terminal::dispatch(
            app,
            Event::Mouse(MouseEvent {
                kind,
                column: 33,
                row: 12,
                modifiers: KeyModifiers::NONE,
            }),
        );
    }
    assert!(!app.finished());
    assert!(app.screens.input.clipboard().take_copy().is_none());
    assert!(app.stage.drag.is_none());
    assert!(app.ui.error().is_none());
}

#[test]
fn configuring_a_gif_exports_the_selected_timing_and_resolution_only() {
    let mut app = planets();
    let live = app.lab.settings;
    render(&mut app);
    press(&mut app, 'G');
    let dialog = render(&mut app);
    assert!(
        dialog.contains("GIF settings") && dialog.contains("10 frames"),
        "{dialog}"
    );
    assert!(app.wake_at().is_none());
    press(&mut app, '2');
    key(&mut app, KeyCode::Enter);
    press(&mut app, 'j');
    press(&mut app, 'l');
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Down);
    terminal::dispatch(&mut app, Event::Paste("192×96".into()));
    key(&mut app, KeyCode::Enter);
    let dialog = render(&mut app);
    for expected in ["2 s", "4 fps", "192×96", "8 frames", "some frames repeat"] {
        assert!(dialog.contains(expected), "{expected} missing in {dialog}");
    }
    press(&mut app, 's');
    key(&mut app, KeyCode::Enter);
    let preview = wait_for_playback(&mut app);
    assert!(preview.contains("192×96 · 4 fps · 2 s"), "{preview}");
    for _ in 0..8 {
        let due = app.wake_at().unwrap();
        assert!(app.on_tick(due));
        render(&mut app);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("custom.gif");
    assert!(save_as(&mut app, &path).contains("Saved "));
    let mut reader = gif::Decoder::new(fs::File::open(&path).unwrap()).unwrap();
    assert_eq!((reader.width(), reader.height()), (192, 96));
    for _ in 0..8 {
        assert_eq!(reader.read_next_frame().unwrap().unwrap().delay, 25);
    }
    assert!(reader.read_next_frame().unwrap().is_none());
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), view::CONTROLS);
    assert_eq!(app.lab.settings, live);
    assert_eq!(app.lab.step, 0);
    assert!(render(&mut app).contains("Running"));
    command(&mut app, "gifSettings");
    let dialog = render(&mut app);
    assert!(
        dialog.contains("192×96") && dialog.contains("8 frames"),
        "{dialog}"
    );
    press(&mut app, 'r');
    let reset = render(&mut app);
    assert!(
        reset.contains("Auto") && reset.contains("10 frames"),
        "{reset}"
    );
    key(&mut app, KeyCode::Esc);
    press(&mut app, 'g');
    let preview = render(&mut app);
    assert!(preview.contains("192×96 · 4 fps · 2 s"), "{preview}");
    key(&mut app, KeyCode::Esc);
}

#[test]
fn gif_settings_validate_edits_and_cancel_without_touching_the_live_simulation() {
    let mut app = planets();
    app.show_inspector(false).unwrap();
    render(&mut app);
    press(&mut app, 'G');
    for (field, input, expected) in [
        ("Duration", "61", "1–60 seconds"),
        ("Frame rate", "101", "1–100 fps"),
        ("Resolution", "320x1081", "Height must be"),
        ("Resolution", "0x360", "Width must be"),
        ("Resolution", "640", "WIDTHxHEIGHT"),
    ] {
        let dialog = render(&mut app);
        click_label(&mut app, &dialog, field);
        for c in input.chars() {
            press(&mut app, c);
        }
        key(&mut app, KeyCode::Enter);
        let dialog = render(&mut app);
        assert!(
            dialog.contains(expected) && dialog.contains("start preview"),
            "{dialog}"
        );
        press(&mut app, 'r');
    }
    press(&mut app, 'h');
    let large = render(&mut app);
    assert!(large.contains("1920×1080"), "{large}");
    press(&mut app, 'k');
    press(&mut app, 'i');
    terminal::dispatch(&mut app, Event::Paste("12".into()));
    key(&mut app, KeyCode::Enter);
    let large = render(&mut app);
    assert!(
        large.contains("60 frames") && large.contains("over the 45 MP"),
        "{large}"
    );
    for c in "auto".chars() {
        press(&mut app, c);
    }
    key(&mut app, KeyCode::Enter);
    let auto = render(&mut app);
    assert!(
        auto.contains("auto") && auto.contains("2 fps") && auto.contains("1920×1080"),
        "{auto}"
    );
    press(&mut app, 'j');
    terminal::dispatch(&mut app, Event::Paste("Auto".into()));
    key(&mut app, KeyCode::Enter);
    let auto = render(&mut app);
    assert!(
        auto.contains("Auto") && auto.contains("160×") && auto.contains("10 frames"),
        "{auto}"
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), view::SIM);
    assert_eq!(app.gif_settings, export::GifSettings::default());
    assert!(app.preview.is_none());
    assert!(render(&mut app).contains("Running"));
    assert!(app.wake_at().is_some());
}

#[test]
fn gif_settings_accept_mouse_and_paste_without_launching_a_partial_edit() {
    let mut app = planets();
    render(&mut app);
    press(&mut app, 'G');
    let dialog = render(&mut app);
    click_label(&mut app, &dialog, "‹ 5");
    let dialog = render(&mut app);
    assert!(dialog.contains("‹ 4 ›"), "{dialog}");
    click_label(&mut app, &dialog, "›");
    let dialog = render(&mut app);
    assert!(dialog.contains("‹ 5 ›"), "{dialog}");
    let button_row = |text: &str| {
        text.lines()
            .position(|line| line.contains("start preview"))
            .unwrap()
    };
    let original_row = button_row(&dialog);
    click_label(&mut app, &dialog, "Resolution");
    terminal::dispatch(&mut app, Event::Paste("320x180\n640x480".into()));
    key(&mut app, KeyCode::Tab);
    let dialog = render(&mut app);
    assert!(dialog.contains("Paste one value"), "{dialog}");
    assert_eq!(button_row(&dialog), original_row);
    click_label(&mut app, &dialog, "start preview");
    assert!(app.preview.is_none());
    terminal::dispatch(&mut app, Event::Paste("640x".into()));
    assert_eq!(button_row(&render(&mut app)), original_row);
    terminal::dispatch(&mut app, Event::Paste("480".into()));
    key(&mut app, KeyCode::Enter);
    let dialog = render(&mut app);
    assert!(dialog.contains("640×480"), "{dialog}");
    click_label(&mut app, &dialog, "start preview");
    assert!(render(&mut app).contains("640×480 · 2 fps · 5 s"));
    key(&mut app, KeyCode::Esc);
}

#[test]
fn gif_settings_tab_carries_insert_across_values_and_buttons() {
    let mut app = planets();
    render(&mut app);
    press(&mut app, 'G');
    press(&mut app, 'i');
    press(&mut app, '1');
    key(&mut app, KeyCode::Tab);
    press(&mut app, '4');
    key(&mut app, KeyCode::Tab);
    terminal::dispatch(&mut app, Event::Paste("192x96".into()));
    key(&mut app, KeyCode::Tab);
    key(&mut app, KeyCode::BackTab);
    let dialog = render(&mut app);
    assert!(
        dialog.contains("INSERT") && dialog.contains("1 s · 4 fps · 192×96 · 4 frames"),
        "{dialog}"
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), view::GIF);
    assert!(app.preview.is_none());
    command(&mut app, "w");
    assert!(wait_for_playback(&mut app).contains("192×96 · 4 fps · 1 s"));
    key(&mut app, KeyCode::Esc);
}

#[test]
fn controls_can_cancel_a_gif_and_resume_a_running_simulation() {
    let mut app = planets();
    let before = render(&mut app);
    assert!(before.contains("g GIF · G setup"), "{before}");
    assert_eq!(app.controls().active(), view::CONTROLS);
    press(&mut app, 'g');
    assert!(!app.ready_for_config());
    let text = render(&mut app);
    assert!(
        text.contains("Creating GIF") && text.contains("Esc cancel"),
        "{text}"
    );
    try_interactions(&mut app);
    assert_eq!(render(&mut app), text);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), view::CONTROLS);
    assert!(app.preview.is_none());
    assert!(app.ready_for_config());
    assert!(render(&mut app).contains("Running"));
    assert!(app.on_tick(app.wake_at().unwrap()));
    assert_eq!(app.lab.step, 1);
    render(&mut app);
    press(&mut app, 'y');
    assert!(
        app.screens
            .input
            .clipboard()
            .take_copy()
            .unwrap()
            .contains("Seed")
    );
}

#[test]
fn compact_text_preview_survives_a_resize_and_restores_fullscreen() {
    let mut app = planets();
    app.ui
        .runtime
        .session_mut()
        .set_graphics(GraphicsPreference::Text);
    app.show_inspector(false).unwrap();
    let compact = draw(&mut app, 48, 16);
    assert!(compact.contains("g GIF"), "{compact}");
    press(&mut app, 'G');
    for (field, value) in [
        ("Duration", "5"),
        ("Frame rate", "Auto"),
        ("Resolution", "Auto"),
    ] {
        let short = draw(&mut app, 24, 10);
        assert!(
            short.contains(field) && short.contains(value) && short.contains("preview"),
            "{short}"
        );
        key(&mut app, KeyCode::Tab);
    }
    key(&mut app, KeyCode::BackTab);
    let compact = draw(&mut app, 48, 16);
    assert!(
        compact.contains("Frame rate")
            && compact.contains("Resolution")
            && compact.contains("start preview"),
        "{compact}"
    );
    key(&mut app, KeyCode::Esc);
    press(&mut app, 'g');
    wait_for_playback(&mut app);
    for (w, h) in [(24, 10), (180, 70), (48, 16)] {
        terminal::dispatch(&mut app, Event::Resize(w, h));
        let preview = draw(&mut app, w, h);
        assert!(
            preview.contains("Playing GIF") && preview.contains("Esc"),
            "{preview}"
        );
    }
    key(&mut app, KeyCode::Esc);
    let resumed = draw(&mut app, 48, 16);
    assert!(resumed.contains("Running") && !app.stage.perf, "{resumed}");
    assert_eq!(app.lab.step, 0);
    assert!(app.wake_at().is_some());
}

#[test]
fn gif_from_an_edited_scene_plays_once_saves_and_restores_the_live_snapshot() {
    let mut app = planets();
    render(&mut app);
    press(&mut app, 'H');
    press(&mut app, '.');
    press(&mut app, 'l');
    press(&mut app, 'i');
    app.lab.interact(Gesture::Press(Vec3::xy(1.4, 0.)));
    assert!(matches!(&app.lab.world, World::Planets(sim) if sim.planets.len() == 2));
    let heading = render(&mut app);
    assert!(heading.contains("g GIF"), "{heading}");
    let before = app.last_canvas.as_ref().unwrap().png().unwrap();
    let settings = app.lab.settings;
    let orbit = app.stage.orbit;
    let mut expected = app.lab.clone();
    command(&mut app, "gif");
    let first = wait_for_playback(&mut app);
    assert!(
        first.contains("1/10 · read-only") && !first.contains("performance"),
        "{first}"
    );
    try_interactions(&mut app);
    assert_eq!(render(&mut app), first);
    assert_eq!(app.lab.settings, settings);
    assert_eq!(app.lab.step, 1);
    assert!(app.lab.paused);
    assert_eq!(app.stage.orbit.zoom, orbit.zoom);
    assert_eq!(app.stage.orbit.yaw, orbit.yaw);
    terminal::dispatch(&mut app, Event::FocusLost);
    assert!(render(&mut app).contains("Paused GIF"));
    assert!(app.wake_at().is_none());
    terminal::dispatch(&mut app, Event::FocusGained);
    draw(&mut app, 4, 2);
    assert!(app.wake_at().is_none());
    assert_eq!(render(&mut app), first);
    for frame in 1..=10 {
        let screen = render(&mut app);
        assert!(screen.contains(&format!("{frame}/10")), "{screen}");
        let due = app.wake_at().unwrap();
        assert!(!app.on_tick(due - Duration::from_millis(1)));
        assert!(app.on_tick(due));
    }
    let end = render(&mut app);
    assert!(
        end.contains("GIF ready") && end.contains("Space replay"),
        "{end}"
    );
    assert!(app.wake_at().is_none());
    key(&mut app, KeyCode::Enter);
    press(&mut app, 'y');
    assert!(render(&mut app).contains("planets-42-1.gify"));
    key(&mut app, KeyCode::Esc);
    assert!(render(&mut app).contains("Save GIF as"));
    key(&mut app, KeyCode::Esc);
    assert_eq!(render(&mut app), end);

    let dir = std::env::temp_dir().join(format!("myr-particles-{}", fastrand::u64(..)));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("my planets.gif");
    let saved = save_as(&mut app, &path);
    assert!(saved.contains("Saved "), "{saved}");
    let bytes = fs::read(&path).unwrap();
    let exists = save_as(&mut app, &path);
    assert!(exists.contains("File exists"), "{exists}");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    fs::remove_file(&path).unwrap();
    fs::remove_dir(dir).unwrap();
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);

    let mut decoder = gif::DecodeOptions::new();
    decoder.set_color_output(gif::ColorOutput::RGBA);
    let mut reader = decoder.read_info(bytes.as_slice()).unwrap();
    assert_eq!(reader.width(), 160);
    let size = [reader.width().into(), reader.height().into()];
    for _ in 0..10 {
        let frame = reader.read_next_frame().unwrap().unwrap();
        assert_eq!(frame.delay, 50);
        let canvas = raster::render(&expected.world, orbit, size);
        let difference = frame
            .buffer
            .chunks_exact(4)
            .zip(canvas.pixels())
            .flat_map(|(p, rgb)| (0..3).map(move |i| usize::from(p[i].abs_diff(rgb[i]))))
            .sum::<usize>();
        assert!(difference < canvas.pixels().len() * 9);
        expected.advance();
    }
    assert!(reader.read_next_frame().unwrap().is_none());
    assert_eq!(reader.repeat(), gif::Repeat::Finite(0));

    press(&mut app, ' ');
    assert_eq!(render(&mut app), first);
    key(&mut app, KeyCode::Esc);
    assert!(render(&mut app).contains("Paused"));
    assert_eq!(app.controls().active(), view::SIM);
    assert!(app.wake_at().is_none());
    assert_eq!(app.lab.step, 1);
    assert_eq!(app.last_canvas.as_ref().unwrap().png().unwrap(), before);
}

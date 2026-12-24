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
        std::thread::sleep(Duration::from_millis(5));
        app.on_tick(app.wake_at().unwrap());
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
    key(app, KeyCode::Enter);
    render(app)
}

fn try_interactions(app: &mut App) {
    for c in "g vrp.][_?liyq".chars() {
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
    assert!(app.error.is_none());
}

#[test]
fn controls_can_cancel_a_gif_and_resume_a_running_simulation() {
    let mut app = planets();
    let before = render(&mut app);
    assert!(before.contains("g GIF"), "{before}");
    assert_eq!(app.controls().active(), view::CONTROLS);
    press(&mut app, 'g');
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

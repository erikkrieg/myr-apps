use super::*;
use myr::{
    event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    graphics::Canvas,
    layout::GraphicsPreference,
    render::Surface,
};

fn app() -> App {
    let options = cli::parse(
        ["--no-config", "--particles", "1500"]
            .into_iter()
            .map(Into::into),
    )
    .unwrap()
    .unwrap();
    App::new(options).unwrap()
}

fn draw(app: &mut App, w: u16, h: u16) -> String {
    let mut surface = Surface::new(w, h);
    surface.draw(|f| terminal::draw(app, f));
    surface.text()
}

fn key(app: &mut App, c: KeyCode) {
    terminal::dispatch(app, Event::Key(KeyEvent::new(c, KeyModifiers::NONE)));
}

fn press(app: &mut App, c: char) {
    key(app, KeyCode::Char(c))
}

fn command(app: &mut App, name: &str) {
    press(app, ':');
    terminal::dispatch(app, Event::Paste(name.into()));
    key(app, KeyCode::Enter);
}

#[test]
fn animation_waits_for_a_draw_and_stops_behind_help_or_when_hidden() {
    let mut app = app();
    let text = draw(&mut app, 100, 32);
    assert!(
        text.contains("Physarum 2D") && text.contains("p95 frame"),
        "{text}"
    );
    let due = app.wake_at().unwrap();
    assert!(app.on_tick(due));
    assert_eq!(app.lab.step, 1);
    assert!(app.wake_at().is_none());
    app.on_tick(due + Duration::from_secs(1));
    assert_eq!(app.lab.step, 1);
    draw(&mut app, 100, 32);
    press(&mut app, '?');
    let help = draw(&mut app, 100, 32);
    assert!(help.contains("Toggle performance"), "{help}");
    assert!(app.wake_at().is_none());
    press(&mut app, 'v');
    assert!(matches!(app.lab.world, World::Colony(_)));
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 100, 32);
    assert!(app.wake_at().is_some());
    app.on_terminal_focus(false);
    draw(&mut app, 100, 32);
    assert!(app.wake_at().is_none());
    app.on_terminal_focus(true);
    draw(&mut app, 5, 3);
    assert!(app.wake_at().is_none());
    draw(&mut app, 80, 24);
    assert!(app.wake_at().is_some());
}

#[test]
fn overlay_distinguishes_animated_output_from_the_cap_and_discards_stale_rates() {
    let mut app = app();
    let t = Instant::now();
    let flush = |app: &mut App, after, bytes| {
        let finished = t + Duration::from_millis(after);
        app.on_frame(terminal::FrameStats {
            started: finished - Duration::from_millis(2),
            finished,
            graphics_bytes: bytes,
        });
    };
    let first = draw(&mut app, 110, 35);
    assert!(first.contains("cap 30 Hz") && first.contains("Measuring"));
    flush(&mut app, 2, 512);
    for i in 1..=4 {
        app.advance();
        draw(&mut app, 110, 35);
        flush(&mut app, 2 + i * 250, if i == 1 { 512 } else { 0 });
    }
    let text = draw(&mut app, 110, 35);
    let expected = if app.stage.kitty {
        "1 sent/s"
    } else {
        "4 sent/s"
    };
    assert!(
        text.contains(expected) && text.contains("max gap"),
        "{text}"
    );
    press(&mut app, '?');
    draw(&mut app, 110, 35);
    key(&mut app, KeyCode::Esc);
    assert!(draw(&mut app, 110, 35).contains("Measuring"));
}

#[test]
fn commands_controls_and_text_rendering_share_the_same_world() {
    let mut app = app();
    app.ui
        .runtime
        .session_mut()
        .set_graphics(GraphicsPreference::Text);
    draw(&mut app, 100, 30);
    press(&mut app, ' ');
    let paused = draw(&mut app, 100, 30);
    assert!(paused.contains("PAUSED") && paused.contains("Text"));
    assert!(app.wake_at().is_none());
    press(&mut app, '.');
    assert_eq!(app.lab.step, 1);
    assert!(app.lab.paused);
    command(&mut app, "perf");
    assert!(!app.stage.perf);
    press(&mut app, 'p');
    assert!(app.stage.perf);
    press(&mut app, ']');
    assert_eq!(app.lab.settings.count, 3000);
    assert_eq!(app.lab.step, 0);
    press(&mut app, '[');
    press(&mut app, 'f');
    assert_eq!(app.lab.settings.count, 1500);
    assert_eq!(app.lab.settings.fps, 60);
    press(&mut app, 'm');
    assert!(draw(&mut app, 100, 30).contains("Bloom"));
    press(&mut app, 'v');
    let stars = draw(&mut app, 100, 30);
    assert!(stars.contains("Galaxies 3D") && stars.contains("Flyby"));
    press(&mut app, 'l');
    press(&mut app, 'i');
    assert!(app.stage.orbit.zoom > 1.);
    assert_ne!(draw(&mut app, 100, 30), stars);
    press(&mut app, 'r');
    assert_eq!(draw(&mut app, 100, 30), stars);
    press(&mut app, 'm');
    assert!(draw(&mut app, 100, 30).contains("Head-on"));
    assert!(draw(&mut app, 40, 12).contains("Paused"));
}

#[test]
fn replay_reproduces_the_same_frame_in_each_scene() {
    let mut app = app();
    draw(&mut app, 80, 24);
    press(&mut app, ' ');
    for _ in 0..2 {
        let pixels =
            |app: &App| raster::render(&app.lab.world, app.stage.orbit, [320, 180]).into_image();
        let initial = pixels(&app);
        let advance = |app: &mut App| {
            for _ in 0..5 {
                press(app, '.');
            }
            pixels(app)
        };
        let first = advance(&mut app);
        assert_ne!(first.pixels(), initial.pixels());
        assert!(draw(&mut app, 80, 24).contains("step 5"));
        press(&mut app, 'r');
        assert_eq!(pixels(&app).pixels(), initial.pixels());
        assert_eq!(advance(&mut app).pixels(), first.pixels());
        press(&mut app, 'v');
    }
}

#[test]
fn dragging_paints_trails_or_orbits_the_camera() {
    let mut app = app();
    draw(&mut app, 90, 30);
    let mouse = |app: &mut App, kind, x| {
        terminal::dispatch(
            app,
            Event::Mouse(MouseEvent {
                kind,
                column: x,
                row: 12,
                modifiers: KeyModifiers::NONE,
            }),
        );
    };
    let trail = |app: &App| match &app.lab.world {
        World::Colony(c) => c.trail().to_vec(),
        _ => unreachable!(),
    };
    let initial = trail(&app);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 25);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 25);
    assert_ne!(trail(&app), initial);
    press(&mut app, 'v');
    draw(&mut app, 90, 30);
    let original = app.stage.orbit.yaw;
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 25);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 35);
    assert!(app.stage.orbit.yaw > original);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 35);
    assert!(app.stage.drag.is_none());
}

#[test]
fn kitty_controls_only_change_output() {
    let mut app = app();
    let text = draw(&mut app, 120, 36);
    if !app.stage.kitty {
        assert!(text.contains("Text"));
        return;
    }
    assert!(text.contains("Kitty full"));
    press(&mut app, 't');
    press(&mut app, '=');
    assert!(draw(&mut app, 120, 36).contains("Kitty tiles"));
    assert_eq!(app.lab.settings.width, 1280);
    press(&mut app, '-');
    command(&mut app, "graphics text");
    assert!(draw(&mut app, 120, 36).contains("Text"));
    assert_eq!(app.lab.step, 0);
    command(&mut app, "graphics kitty");
    assert!(draw(&mut app, 120, 36).contains("Kitty tiles"));
}

#[test]
fn full_and_tiled_frames_cover_the_same_cells_and_pixels() {
    for (cols, rows, w, h) in [
        (97, 31, 639, 341),
        (5, 1, 3, 2),
        (321, 171, 160, 90),
        (130, 270, 2, 11),
    ] {
        let area = Rect::new(3, 2, cols, rows);
        let mut canvas = Canvas::new(w, h, [0; 3]).unwrap();
        for (i, p) in canvas.pixels_mut().iter_mut().enumerate() {
            *p = [i as u8, (i >> 8) as u8, (i >> 16) as u8];
        }
        let whole = raster::images(canvas.clone(), area, false);
        assert_eq!(whole.len(), 1);
        assert_eq!(whole[0].0, area);
        assert_eq!(whole[0].1.pixels(), canvas.pixels());
        let mut cells = std::collections::HashSet::new();
        let mut seen = vec![false; (w * h) as usize];
        for (rect, image) in raster::images(canvas, area, true) {
            assert_eq!(rect, area.intersection(rect));
            assert!(rect.positions().all(|p| cells.insert(p)));
            let start =
                |k: u16, n: u16, p: u32| (u32::from(k) * p + u32::from(n) / 2) / u32::from(n);
            let ox = start(rect.x - area.x, cols, w);
            let oy = start(rect.y - area.y, rows, h);
            for (i, pixel) in image.pixels().iter().enumerate() {
                let x = ox + i as u32 % image.size()[0];
                let y = oy + i as u32 / image.size()[0];
                let index = (y * w + x) as usize;
                assert!(!std::mem::replace(&mut seen[index], true));
                assert_eq!(*pixel, whole[0].1.pixels()[index]);
            }
        }
        assert_eq!(cells.len(), area.area() as usize);
        assert!(seen.into_iter().all(|v| v));
    }
}

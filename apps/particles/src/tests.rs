mod black_holes;
mod preview;
mod scenes;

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
    let mut app = App::new(options).unwrap();
    app.initialize().unwrap();
    app
}

fn draw(app: &mut App, w: u16, h: u16) -> String {
    let mut surface = Surface::new(w, h);
    surface.draw(|f| terminal::draw(app, f));
    surface.text()
}

#[test]
fn omitted_gif_options_cannot_prepare_a_dialog_or_interrupt_the_scene() {
    let mut app = app();
    let config = myr::layout::parse(
        "user.myr",
        "screen lab {floating:['help','commands']} [simulation]",
    )
    .unwrap();
    app.apply_config(
        view::definition()
            .unwrap()
            .resolve(&config.overrides)
            .unwrap(),
    )
    .unwrap();
    draw(&mut app, 120, 36);
    let next = Some(Instant::now() + Duration::from_secs(1));
    app.next = next;
    let actions = app.controls().refresh().unwrap();
    assert!(actions.hint_key(Action::Custom("gifSettings")).is_none());
    press(&mut app, 'G');
    assert_eq!(app.next, next);
    assert_eq!(app.controls().active(), view::SIM);
}

fn finish_frame(app: &mut App) {
    let now = Instant::now();
    app.on_frame(terminal::FrameStats {
        started: now,
        finished: now,
        graphics_bytes: 0,
    });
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
    assert!(
        help.contains("Next setting") && help.contains("Edit run settings"),
        "{help}"
    );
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
fn inspector_distinguishes_animated_output_from_the_cap_and_discards_stale_rates() {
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
        text.contains(expected) && text.contains("Max gap"),
        "{text}"
    );
    press(&mut app, '?');
    draw(&mut app, 110, 35);
    key(&mut app, KeyCode::Esc);
    assert!(draw(&mut app, 110, 35).contains("Measuring"));
}

#[test]
fn ribbon_keeps_the_scene_and_run_status_with_and_without_performance() {
    let mut app = app();
    draw(&mut app, 161, 40);
    press(&mut app, ' ');
    command(&mut app, "style ribbon");
    for perf in [true, false] {
        if app.stage.perf != perf {
            command(&mut app, "perf");
        }
        let screen = draw(&mut app, 161, 40);
        let header = screen.lines().next().unwrap();
        assert!(
            header.contains("MYR PARTICLES  \u{e0b0}")
                && header.contains(app.lab.settings.scene.title()),
            "{header}"
        );
        let metrics = screen.lines().nth(usize::from(perf)).unwrap();
        assert!(
            metrics.contains("Paused") && metrics.contains("step 0"),
            "{metrics}"
        );
        assert!(
            screen
                .lines()
                .next_back()
                .unwrap()
                .contains("NORMAL  \u{e0b0}")
        );
    }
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
    assert!(paused.contains("Paused") && paused.contains("Text"));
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
    key(&mut app, KeyCode::Esc);
    let stars = draw(&mut app, 100, 30);
    assert_eq!(app.controls().active(), view::SIM);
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
    for scene in Scene::ALL {
        assert_eq!(app.lab.settings.scene, scene);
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
fn flyby_keeps_evolving_until_restart_but_head_on_replays() {
    let mut app = app();
    draw(&mut app, 80, 24);
    press(&mut app, 'v');
    let settings = app.lab.settings;
    let mut uninterrupted = Encounter::new(settings.count, settings.seed, false);
    let steps = 2 * HEAD_ON_REPLAY_AT + 1;
    for _ in 0..steps {
        app.lab.advance();
        uninterrupted.step();
    }
    let World::Encounter(flyby) = &app.lab.world else {
        panic!("expected Flyby");
    };
    assert_eq!(app.lab.step, steps);
    assert_eq!(flyby.centers(), uninterrupted.centers());
    assert!(flyby.positions().eq(uninterrupted.positions()));

    press(&mut app, 'r');
    assert_eq!(app.lab.step, 0);

    press(&mut app, 'm');
    for _ in 1..HEAD_ON_REPLAY_AT {
        app.lab.advance();
    }
    assert_eq!(app.lab.step, HEAD_ON_REPLAY_AT - 1);
    app.lab.advance();
    assert_eq!(app.lab.step, 0);
}

#[test]
fn dragging_paints_trails_or_orbits_the_camera() {
    let mut app = app();
    let screen = draw(&mut app, 90, 30);
    assert!(!screen.contains("[ Space") && !screen.contains("drag to"));
    assert_eq!(app.stage.area.bottom(), 27);
    let mouse = |app: &mut App, kind, x| {
        let row = app.stage.area.bottom() - 1;
        terminal::dispatch(
            app,
            Event::Mouse(MouseEvent {
                kind,
                column: x,
                row,
                modifiers: KeyModifiers::NONE,
            }),
        );
    };
    let trail = |app: &App| match &app.lab.world {
        World::Colony(c) => c.trail().to_vec(),
        _ => unreachable!(),
    };
    let initial = trail(&app);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 8);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 8);
    assert_ne!(trail(&app), initial);
    assert!(!app.lab.paused);
    press(&mut app, 'v');
    let screen = draw(&mut app, 90, 30);
    assert!(!screen.contains("[ Space") && !screen.contains("drag to"));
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
fn canvas_yank_is_scoped_to_the_canvas_in_both_layouts() {
    let mut app = app();
    draw(&mut app, 112, 32);
    press(&mut app, 'y');
    let controls = app.screens.input.clipboard().take_copy().unwrap();
    assert!(controls.contains("Seed"));
    press(&mut app, 'H');
    for _ in 0..2 {
        let text = draw(&mut app, 112, 32);
        assert!(
            text.lines().last().unwrap().contains("y copy PNG"),
            "{text}"
        );
        // A draw without a completed flush exercises dispatch without touching the OS clipboard.
        assert!(app.last_canvas.is_none());
        press(&mut app, 'y');
        assert_eq!(
            app.ui.error().as_deref(),
            Some("No canvas frame to copy yet.")
        );
        command(&mut app, "yank");
        assert_eq!(
            app.ui.error().as_deref(),
            Some("No canvas frame to copy yet.")
        );
        assert!(app.screens.input.clipboard().take_copy().is_none());
        press(&mut app, 'p');
    }
}

#[test]
#[cfg(not(all(target_os = "macos", feature = "native-clipboard")))]
fn unsupported_image_yank_leaves_the_terminal_clipboard_empty() {
    let mut app = app();
    draw(&mut app, 48, 16);
    finish_frame(&mut app);
    press(&mut app, 'y');
    let text = draw(&mut app, 48, 16);
    assert!(
        text.lines()
            .last()
            .unwrap()
            .contains("PNG copy needs the local macOS clipboard.")
    );
    assert!(app.screens.input.clipboard().take_copy().is_none());
    assert!(!app.lab.paused);
    assert_eq!(app.lab.step, 0);
}

#[test]
fn canvas_png_matches_the_last_completed_frame_even_with_a_new_upload_in_flight() {
    let mut app = app();
    draw(&mut app, 112, 32);
    press(&mut app, 'H');
    for mode in ["full", "tiles", "text"] {
        match mode {
            "full" if app.stage.kitty => command(&mut app, "marker"),
            "tiles" if app.stage.kitty => press(&mut app, 't'),
            "text" => command(&mut app, "graphics text"),
            _ => continue,
        }
        for _ in Scene::ALL {
            press(&mut app, 'v');
            press(&mut app, '.');
            draw(&mut app, 112, 32);
            finish_frame(&mut app);
            let mut expected = raster::render(&app.lab.world, app.stage.orbit, app.stage.pixels);
            if app.stage.kitty {
                raster::mark_frame(&mut expected, app.stage.frame_marker.unwrap());
            }
            app.advance();
            draw(&mut app, 98, 26);
            let bytes = app.last_canvas.as_ref().unwrap().png().unwrap();
            let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
                .read_info()
                .unwrap();
            let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut rgb).unwrap();
            assert_eq!([info.width, info.height], expected.size());
            assert_eq!(info.color_type, png::ColorType::Rgb);
            assert_eq!(info.bit_depth, png::BitDepth::Eight);
            assert!(
                rgb == expected.pixels().as_flattened(),
                "{mode} PNG pixels changed"
            );
            finish_frame(&mut app);
            assert!(bytes != app.last_canvas.as_ref().unwrap().png().unwrap());
        }
    }
    draw(&mut app, 5, 3);
    finish_frame(&mut app);
    assert!(app.last_canvas.is_none());
}

#[test]
fn copy_confirmation_expires_in_the_app_footer_without_advancing_a_paused_scene() {
    let mut app = app();
    draw(&mut app, 112, 32);
    press(&mut app, 'H');
    press(&mut app, ' ');
    let deadline = Instant::now() + Duration::from_secs(2);
    app.copied_until = Some(deadline);
    let text = draw(&mut app, 112, 32);
    assert!(
        text.lines()
            .last()
            .unwrap()
            .contains("Copied canvas as PNG")
    );
    key(&mut app, KeyCode::F(24));
    assert_eq!(app.wake_at(), Some(deadline));
    assert!(app.on_tick(deadline));
    assert!(draw(&mut app, 112, 32).contains("y copy PNG"));
    assert!(app.wake_at().is_none());
    assert_eq!(app.lab.step, 0);
}

#[test]
fn tiles_cover_each_cell_and_source_pixel_once() {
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
        let mut cells = std::collections::HashSet::new();
        let mut seen = vec![false; (w * h) as usize];
        for (rect, image) in raster::tiles(&canvas, area) {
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
                assert_eq!(*pixel, canvas.pixels()[index]);
            }
        }
        assert_eq!(cells.len(), area.area() as usize);
        assert!(seen.into_iter().all(|v| v));
    }
}

#[test]
fn inspector_edits_the_selected_field_without_stealing_canvas_keys() {
    let mut app = app();
    let text = draw(&mut app, 112, 32);
    for label in [
        "canvas",
        "controls",
        "performance",
        "Particles",
        "‹ 1,500 ›",
        "j/k field",
        "h/l adjust",
    ] {
        assert!(text.contains(label), "{label} missing:\n{text}");
    }
    assert_eq!(app.controls().active(), view::CONTROLS);
    press(&mut app, 'v');
    press(&mut app, '.');
    let camera = app.stage.orbit.yaw;
    press(&mut app, 'l');
    assert_eq!(app.lab.settings.count, 2_000);
    assert_eq!(app.lab.step, 0);
    assert_eq!(app.stage.orbit.yaw, camera);
    press(&mut app, 'H');
    assert_eq!(app.controls().active(), view::SIM);
    press(&mut app, 'l');
    assert!(app.stage.orbit.yaw > camera);
    press(&mut app, 'i');
    let view = app.stage.orbit;
    press(&mut app, 'L');
    assert_eq!(app.controls().active(), view::CONTROLS);
    press(&mut app, 'j');
    assert_eq!(app.stage.controls.field, inspector::Field::Seed);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.lab.settings.seed, 43);
    assert_eq!(app.stage.orbit.yaw, view.yaw);
    assert_eq!(app.stage.orbit.zoom, view.zoom);
    press(&mut app, 'h');
    assert_eq!(app.lab.settings.seed, 42);
    assert!(app.lab.paused);
}

#[test]
fn choosing_values_supports_filter_cancel_and_apply() {
    let mut app = app();
    draw(&mut app, 100, 32);
    key(&mut app, KeyCode::Enter);
    let text = draw(&mut app, 100, 32);
    assert!(
        text.contains("choose value") && text.contains("1,500"),
        "{text}"
    );
    assert!(app.wake_at().is_none());
    press(&mut app, 'j');
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.lab.settings.count, 1_500);
    assert_eq!(app.controls().active(), view::CONTROLS);
    draw(&mut app, 100, 32);
    assert!(app.wake_at().is_some());
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 100, 32);
    press(&mut app, '/');
    terminal::dispatch(&mut app, Event::Paste("40000".into()));
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.count, 40_000);
    assert_eq!(app.controls().active(), view::CONTROLS);
}

#[test]
fn edit_run_stages_changes_until_apply_and_cancels_cleanly() {
    let mut app = app();
    draw(&mut app, 80, 24);
    press(&mut app, '.');
    let before = app.lab.settings;
    press(&mut app, 'e');
    let edit = draw(&mut app, 80, 24);
    assert!(
        edit.contains("apply settings") && edit.contains("cancel"),
        "{edit}"
    );
    press(&mut app, 'l');
    assert_eq!(app.stage.editor.draft().unwrap().count, 2000);
    assert_eq!(app.lab.settings, before);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), view::CONTROLS);
    press(&mut app, 'e');
    draw(&mut app, 80, 24);
    assert_eq!(app.stage.editor.draft().unwrap(), before);
    press(&mut app, 'h');
    press(&mut app, 'j');
    press(&mut app, 'l');
    assert_eq!(app.lab.step, 1);
    press(&mut app, 's');
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.count, 1000);
    assert_eq!(app.lab.settings.seed, 43);
    assert_eq!(app.lab.step, 0);
    assert!(app.lab.paused);
    assert_eq!(app.controls().active(), view::CONTROLS);
}

#[test]
fn fullscreen_and_resizing_keep_world_and_renderer_settings() {
    let mut app = app();
    let with_inspector = draw(&mut app, 80, 24);
    assert!(with_inspector.contains("controls") && with_inspector.contains("performance"));
    let initial = app.stage.area;
    press(&mut app, 'v');
    press(&mut app, '.');
    press(&mut app, 'H');
    press(&mut app, 'l');
    let yaw = app.stage.orbit.yaw;
    press(&mut app, 'p');
    let full = draw(&mut app, 80, 24);
    assert!(!full.contains("p95 frame"), "{full}");
    assert_eq!(app.stage.area, Rect::new(0, 1, 80, 21));
    assert_eq!(full.lines().nth(22), Some(""));
    assert_eq!(app.controls().active(), view::SIM);
    press(&mut app, 'p');
    draw(&mut app, 80, 24);
    assert_eq!(app.stage.area, initial);
    let compact = draw(&mut app, 48, 16);
    assert!(!compact.contains("performance"), "{compact}");
    assert!(compact.contains("e edit · Space play · y PNG"), "{compact}");
    assert_eq!(app.controls().active(), view::SIM);
    press(&mut app, 'c');
    let editor = draw(&mut app, 48, 16);
    assert!(
        editor.contains("edit run") && editor.contains("Particles"),
        "{editor}"
    );
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 80, 24);
    assert_eq!(app.lab.step, 1);
    assert_eq!(app.stage.orbit.yaw, yaw);
    assert!(app.lab.paused);
}

fn click_label(app: &mut App, text: &str, label: &str) {
    let (row, line) = text
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(label))
        .unwrap();
    let column = line[..line.find(label).unwrap()].chars().count();
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        terminal::dispatch(
            app,
            Event::Mouse(MouseEvent {
                kind,
                column: column as u16,
                row: row as u16,
                modifiers: KeyModifiers::NONE,
            }),
        );
    }
}

#[test]
fn pointer_opens_settings_and_edits_the_paused_run() {
    let mut app = app();
    draw(&mut app, 112, 32);
    press(&mut app, '.');
    assert_eq!(app.lab.step, 1);
    let screen = draw(&mut app, 112, 32);
    click_label(&mut app, &screen, "Target");
    assert_eq!(app.controls().active(), view::CHOICES);
    draw(&mut app, 112, 32);
    press(&mut app, 'j');
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.fps, 60);
    assert_eq!(app.lab.step, 1);
    let screen = draw(&mut app, 112, 32);
    click_label(&mut app, &screen, "edit run  e");
    let dialog = draw(&mut app, 112, 32);
    assert_eq!(app.controls().active(), view::EDIT);
    press(&mut app, 'l');
    click_label(&mut app, &dialog, "cancel");
    assert_eq!(app.lab.settings.fps, 60);
    assert_eq!(app.controls().active(), view::CONTROLS);
    let screen = draw(&mut app, 112, 32);
    click_label(&mut app, &screen, "Seed");
    terminal::dispatch(&mut app, Event::Paste("77777".into()));
    let screen = draw(&mut app, 112, 32);
    click_label(&mut app, &screen, "set  Enter");
    assert_eq!(app.lab.settings.seed, 77777);
    assert!(app.lab.paused);
}

#[test]
fn renderer_edits_do_not_replay_the_scene_or_reset_the_camera() {
    let mut app = app();
    let screen = draw(&mut app, 112, 32);
    assert_eq!(screen.contains("Upload"), app.stage.kitty);
    press(&mut app, 'v');
    press(&mut app, '.');
    press(&mut app, 'H');
    press(&mut app, 'l');
    let yaw = app.stage.orbit.yaw;
    press(&mut app, 'c');
    press(&mut app, 'j');
    press(&mut app, 'j');
    if app.stage.kitty {
        assert_eq!(app.stage.controls.field, inspector::Field::Width);
        press(&mut app, 'l');
        assert_eq!(app.lab.settings.width, 800);
        press(&mut app, 'j');
    }
    assert_eq!(app.stage.controls.field, inspector::Field::Rate);
    press(&mut app, 'l');
    assert_eq!(app.lab.settings.fps, 60);
    if app.stage.kitty {
        press(&mut app, 'j');
        press(&mut app, 'l');
        assert!(app.lab.settings.tiles);
    }
    assert_eq!(app.lab.step, 1);
    assert_eq!(app.stage.orbit.yaw, yaw);
    assert!(app.lab.paused);
}

#[test]
fn custom_numeric_values_are_selected_and_bounded() {
    use inspector::Field;
    let s = Settings {
        seed: u64::MAX,
        width: 901,
        fps: 47,
        count: 1_500,
        ..Settings::default()
    };
    for field in [
        Field::Scene,
        Field::Preset,
        Field::Count,
        Field::Width,
        Field::Rate,
        Field::Upload,
    ] {
        let index = *field.picker(s).picker.rows.current().unwrap();
        assert_eq!(field.values(s)[index], s);
    }
    assert_eq!(Field::Width.adjust(s, false).width, 800);
    assert_eq!(Field::Rate.adjust(s, true).fps, 60);
    let bounds = Settings {
        count: cli::MIN_COUNT,
        width: cli::MAX_WIDTH,
        ..s
    };
    assert_eq!(Field::Count.adjust(bounds, false), bounds);
    assert_eq!(Field::Width.adjust(bounds, true), bounds);
    assert_eq!(Field::Seed.adjust(s, true), s);
    assert_eq!(Field::Seed.adjust(s, false).seed, u64::MAX - 1);
    let zero = Settings { seed: 0, ..s };
    assert_eq!(Field::Seed.adjust(zero, false), zero);
    for seed in 0..=2027 {
        let current = Settings { seed, ..s };
        let next = Field::Seed.adjust(current, true);
        assert_eq!(next.seed, seed + 1);
        assert_eq!(Field::Seed.adjust(next, false), current);
    }
}

#[test]
fn seed_entry_supports_the_full_range_and_rejects_invalid_input_without_restarting() {
    let mut app = app();
    draw(&mut app, 112, 32);
    press(&mut app, 'v');
    press(&mut app, 'j');
    assert!(draw(&mut app, 112, 32).contains("type seed"));
    app.advance();
    key(&mut app, KeyCode::Enter);
    let text = draw(&mut app, 112, 32);
    assert!(
        text.contains("INSERT") && text.contains("Enter set seed"),
        "{text}"
    );
    assert!(app.wake_at().is_none());
    terminal::dispatch(&mut app, Event::Paste("18446744073709551616".into()));
    key(&mut app, KeyCode::Enter);
    let text = draw(&mut app, 112, 32);
    assert!(text.contains("0 to 18446744073709551615"), "{text}");
    assert_eq!(app.controls().context().mode, Mode::Insert);
    assert_eq!(app.lab.settings.seed, 42);
    assert_eq!(app.lab.step, 1);
    key(&mut app, KeyCode::Backspace);
    press(&mut app, '5');
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.seed, u64::MAX);
    assert_eq!(app.lab.step, 0);
    let text = draw(&mut app, 112, 32);
    assert!(
        text.contains("18446744073709551615") && !text.contains("INSERT"),
        "{text}"
    );
    assert!(app.wake_at().is_some());
    press(&mut app, 'i');
    press(&mut app, '0');
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.lab.settings.seed, u64::MAX);
    assert_eq!(app.controls().active(), view::CONTROLS);
    terminal::dispatch(&mut app, Event::Paste("12\n34".into()));
    assert!(app.ui.error().is_some());
    assert_eq!(app.controls().context().mode, Mode::Normal);
    assert_eq!(app.lab.settings.seed, u64::MAX);
    for ch in "2026".chars() {
        press(&mut app, ch);
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.seed, 2026);
    press(&mut app, 'l');
    assert_eq!(app.lab.settings.seed, 2027);
}

#[test]
fn narrow_controls_show_the_complete_seed_in_the_heading() {
    let mut app = app();
    draw(&mut app, 69, 22);
    press(&mut app, 'j');
    terminal::dispatch(&mut app, Event::Paste(u64::MAX.to_string()));
    let text = draw(&mut app, 69, 22);
    assert!(
        text.lines()
            .nth(1)
            .unwrap()
            .contains("new seed 18446744073709551615"),
        "{text}"
    );
    key(&mut app, KeyCode::Enter);
    let text = draw(&mut app, 69, 22);
    assert!(
        text.lines()
            .nth(1)
            .unwrap()
            .contains("seed 18446744073709551615"),
        "{text}"
    );
    assert!(!text.contains("new seed"));
}

#[test]
fn edit_run_keeps_incomplete_numbers_and_insert_mode_across_fields() {
    let mut app = app();
    draw(&mut app, 80, 24);
    let before = app.lab.settings;
    press(&mut app, 'e');
    let dialog = draw(&mut app, 80, 24);
    assert!(
        dialog.contains("h/l adjust") && dialog.contains("NORMAL"),
        "{dialog}"
    );
    press(&mut app, 'i');
    press(&mut app, '9');
    key(&mut app, KeyCode::Tab);
    terminal::dispatch(&mut app, Event::Paste("987654".into()));
    key(&mut app, KeyCode::BackTab);
    let compact = draw(&mut app, 48, 16);
    assert!(
        compact.contains("Particles") && compact.contains("INSERT"),
        "{compact}"
    );
    key(&mut app, KeyCode::Esc);
    for c in "kkl".chars() {
        press(&mut app, c);
    }
    command(&mut app, "w");
    let invalid = draw(&mut app, 80, 24);
    assert!(
        invalid.contains("Particles must be") && invalid.contains("‹ 9 ›"),
        "{invalid}"
    );
    assert_eq!(app.lab.settings, before);
    terminal::dispatch(&mut app, Event::Paste("4321".into()));
    key(&mut app, KeyCode::Enter);
    command(&mut app, "w");
    assert_eq!(app.lab.settings.count, 4321);
    assert_eq!(app.lab.settings.seed, 987654);
    assert_eq!(app.lab.settings.scene, Scene::Galaxies { head_on: false });
}

#[test]
fn graphics_switch_keeps_the_width_draft_when_the_field_is_hidden() {
    let mut app = app();
    draw(&mut app, 112, 32);
    if !app.stage.kitty {
        return;
    }
    let initial = app.lab.settings;
    for c in "ejj".chars() {
        press(&mut app, c);
    }
    terminal::dispatch(&mut app, Event::Paste("731".into()));
    key(&mut app, KeyCode::Enter);
    command(&mut app, "graphics text");
    assert!(!draw(&mut app, 112, 32).contains("Width (px)"));
    command(&mut app, "graphics kitty");
    let restored = draw(&mut app, 112, 32);
    assert!(
        restored.contains("Width (px)") && restored.contains("731"),
        "{restored}"
    );
    assert_eq!(app.lab.settings, initial);
    command(&mut app, "w");
    assert_eq!(app.lab.settings.width, 731);
}

#[test]
fn compact_seed_entry_changes_only_the_draft_until_apply() {
    let mut app = app();
    draw(&mut app, 48, 16);
    press(&mut app, 'e');
    draw(&mut app, 48, 16);
    press(&mut app, 'j');
    assert!(draw(&mut app, 48, 16).contains("Seed"));
    press(&mut app, 'i');
    terminal::dispatch(&mut app, Event::Paste("9876543210\n".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.stage.editor.draft().unwrap().seed, 9_876_543_210);
    assert_eq!(app.lab.settings.seed, 42);
    assert_eq!(app.controls().active(), view::EDIT);
    press(&mut app, 'i');
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.stage.editor.draft().unwrap().seed, 9_876_543_210);
    press(&mut app, 's');
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.seed, 9_876_543_210);
    assert_eq!(app.controls().active(), view::SIM);
}

#[test]
fn opt_in_frame_ids_advance_with_animation_and_survive_replay() {
    let mut app = app();
    assert_eq!(app.stage.frame_marker, None);
    app.stage.frame_marker = Some(u16::MAX);
    draw(&mut app, 112, 32);
    press(&mut app, 'v');
    press(&mut app, '.');
    assert_eq!(app.stage.frame_marker, Some(0));
    press(&mut app, 'r');
    draw(&mut app, 112, 32);
    assert_eq!(app.stage.frame_marker, Some(0));
    press(&mut app, '.');
    assert_eq!(app.stage.frame_marker, Some(1));
}

#[test]
fn recording_marker_encodes_both_bytes_and_check_in_the_image() {
    for (width, height) in [(160, 90), (640, 475), (1920, 1080)] {
        let mut canvas = Canvas::new(width, height, [12; 3]).unwrap();
        raster::mark_frame(&mut canvas, 0x849e);
        let cell = (width / 128).max(2);
        let sample = |col, row| {
            canvas.pixels()[(((row * cell + cell / 2) * width) + col * cell + cell / 2) as usize]
        };
        let byte = |row| {
            (0..8).fold(0u8, |value, col| {
                value | ((sample(col + 1, row)[1] / 255) << col)
            })
        };
        assert_eq!(byte(1), 0x9e);
        assert_eq!(byte(2), 0x84);
        assert_eq!(byte(3), 0x9e ^ 0x84 ^ 0xa5);
        assert_eq!(sample(0, 0), [255, 20, 220]);
        assert_eq!(sample(10, 5), [12; 3]);
    }
    let mut tiny = Canvas::new(4, 3, [42; 3]).unwrap();
    raster::mark_frame(&mut tiny, 128);
    assert!(tiny.pixels().iter().all(|p| *p == [42; 3]));
}

#[test]
fn marker_command_is_explicit_and_respects_text_fallback() {
    let mut app = app();
    draw(&mut app, 112, 32);
    command(&mut app, "marker");
    if app.stage.kitty {
        assert_eq!(app.stage.frame_marker, Some(0));
        press(&mut app, '.');
        assert_eq!(app.stage.frame_marker, Some(1));
        command(&mut app, "marker");
        assert_eq!(app.stage.frame_marker, None);
        command(&mut app, "graphics text");
        draw(&mut app, 112, 32);
        command(&mut app, "marker");
    }
    assert!(app.stage.frame_marker.is_none());
    assert!(draw(&mut app, 112, 32).contains("Frame markers require Kitty"));
}

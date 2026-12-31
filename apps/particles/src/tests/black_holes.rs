use super::*;
use crate::{inspector::Field, space::Vec3};
use MouseButton::{Left, Right};
use MouseEventKind::{Down, Drag, ScrollUp, Up};

fn paused(name: &str) -> App {
    let mut app = app();
    let scene = Scene::ALL.into_iter().find(|s| s.name() == name).unwrap();
    app.apply(app.lab.settings.with_scene(scene), false);
    app.ui
        .runtime
        .session_mut()
        .set_graphics(GraphicsPreference::Text);
    draw(&mut app, 108, 34);
    press(&mut app, '.');
    draw(&mut app, 108, 34);
    app
}

fn mouse(app: &mut App, kind: MouseEventKind, x: u16, y: u16) {
    let area = app.stage.area;
    assert!(x < area.width && y < area.height);
    terminal::dispatch(
        app,
        Event::Mouse(MouseEvent {
            kind,
            column: area.x + x,
            row: area.y + y,
            modifiers: KeyModifiers::NONE,
        }),
    );
}

fn click(app: &mut App, x: u16, y: u16) {
    mouse(app, Down(Left), x, y);
    mouse(app, Up(Left), x, y);
}

#[test]
fn single_pass_keeps_the_day_and_launch_controls_when_switching_views() {
    let mut app = paused("tidal");
    press(&mut app, 'm');
    let first = draw(&mut app, 160, 60);
    assert!(
        first.contains("Single pass") && first.contains("day -10.0"),
        "{first}"
    );
    assert!(
        first.contains("blue dot = black hole") && first.contains("denser gas"),
        "{first}"
    );
    mouse(&mut app, Down(Left), 60, 16);
    mouse(&mut app, Drag(Left), 42, 15);
    mouse(&mut app, Up(Left), 42, 15);
    click(&mut app, 13, 18);
    let World::Fallback(sim) = &app.lab.world else {
        unreachable!()
    };
    assert_eq!(sim.stars().count(), 3);
    assert_eq!(app.lab.step, 0);
    press(&mut app, 'a');
    assert_eq!(app.lab.settings.tool, Tool::Disturb);
    click(&mut app, 13, 18);
    let World::Fallback(sim) = &app.lab.world else {
        unreachable!()
    };
    assert_eq!(sim.stars().count(), 2);
    assert_eq!(sim.count(), 500);
    press(&mut app, 'r');
    for step in 1..=292 {
        app.lab.advance();
        match step {
            69 => assert!(draw(&mut app, 160, 60).contains("day 0 -16m")),
            79 => assert!(draw(&mut app, 160, 60).contains("day 0 -1m")),
            81 => assert!(draw(&mut app, 160, 60).contains("day 0 +1m")),
            _ => {}
        }
    }
    for _ in 0..2 {
        for (w, h) in [(40, 12), (69, 22), (80, 24), (160, 60)] {
            let text = draw(&mut app, w, h);
            assert!(
                text.contains("day 76.0") && text.contains("Paused"),
                "{text}"
            );
        }
        press(&mut app, 'p');
    }
    let World::Fallback(sim) = &app.lab.world else {
        unreachable!()
    };
    assert_eq!(sim.count(), 1_500);
    press(&mut app, 'm');
    let starfall = draw(&mut app, 108, 34);
    assert!(
        starfall.contains("Starfall") && !starfall.contains("day "),
        "{starfall}"
    );
    assert!(matches!(app.lab.world, World::Tidal(_)));
}

#[test]
fn a_held_click_still_launches_from_the_pointer_as_the_view_widens() {
    let mut app = paused("tidal");
    press(&mut app, 'm');
    for _ in 0..160 {
        app.lab.advance();
    }
    draw(&mut app, 160, 60);
    mouse(&mut app, Down(Left), 60, 16);
    for _ in 0..40 {
        app.lab.advance();
    }
    draw(&mut app, 160, 60);
    let Some((start, end)) = app.stage.drag_points(&app.lab.world) else {
        panic!("launch guide should follow a held click");
    };
    assert!((start - end).length() < 1e-5);
    mouse(&mut app, Up(Left), 60, 16);
    let World::Fallback(sim) = &app.lab.world else {
        unreachable!()
    };
    let star = sim.stars().next().unwrap();
    assert!((star.position - start).length() < 1e-3);
    app.lab.advance();
    let World::Fallback(sim) = &app.lab.world else {
        unreachable!()
    };
    assert!(sim.stars().next().unwrap().position.length() < start.length());
}

#[test]
fn tool_and_scene_choices_follow_the_current_preset_even_in_a_draft() {
    let mut app = paused("disk");
    assert_eq!(app.lab.settings.tool, Tool::Gas);
    press(&mut app, 'k');
    assert_eq!(app.stage.controls.field, Field::Tool);
    key(&mut app, KeyCode::Enter);
    let choices = draw(&mut app, 108, 34);
    assert!(
        choices.contains("Companion") && choices.contains("Orbit camera"),
        "{choices}"
    );
    press(&mut app, 'j');
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.tool, Tool::Disturb);
    assert_eq!(app.lab.step, 1);
    press(&mut app, 'm');
    assert_eq!(app.lab.settings.tool, Tool::Disturb);
    assert_eq!(app.lab.settings.scene, Scene::Disk { companion: true });
    press(&mut app, 'k');
    press(&mut app, 'k');
    press(&mut app, 'e');
    draw(&mut app, 108, 34);
    press(&mut app, 'l');
    assert_eq!(app.stage.editor.draft().unwrap().tool, Tool::Cluster);
    let text = draw(&mut app, 108, 34);
    assert!(
        text.contains("Mass ratio") && text.contains("Separation"),
        "{text}"
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.lab.settings.tool, Tool::Disturb);
    press(&mut app, 'v');
    assert_eq!(app.lab.settings.tool, Tool::Cluster);
    press(&mut app, 'v');
    assert_eq!(app.lab.settings.scene, Scene::Supernova { bipolar: false });
    assert_eq!(app.lab.settings.tool, Tool::Orbit);
    press(&mut app, 'v');
    assert_eq!(app.lab.settings.scene, Scene::Planets { single: false });
    assert_eq!(app.lab.settings.tool, Tool::Nucleus);
    press(&mut app, 'v');
    assert_eq!(app.lab.settings.scene, Scene::ALL[0]);
    assert!(draw(&mut app, 108, 34).contains("Physarum"));
}

#[test]
fn tidal_header_separates_active_gas_from_the_particle_budget() {
    let mut app = paused("tidal");
    let budget = crate::inspector::count_label(app.lab.settings.count);
    let quiet = format!("gas 0/{budget}");
    assert!(draw(&mut app, 108, 34).contains(&quiet));
    for _ in 0..75 {
        app.lab.advance();
    }
    let text = draw(&mut app, 108, 34);
    assert!(
        text.contains(&format!("/{budget}")) && !text.contains(&quiet),
        "{text}"
    );
    press(&mut app, 'r');
    assert!(draw(&mut app, 108, 34).contains(&quiet));
}

#[test]
fn tidal_drag_launches_once_on_release_and_canceled_aim_does_not_spawn() {
    let mut app = paused("tidal");
    let stars = |app: &App| {
        let World::Tidal(sim) = &app.lab.world else {
            unreachable!()
        };
        sim.streams
            .iter()
            .filter_map(|s| s.star)
            .collect::<Vec<_>>()
    };
    let count = stars(&app).len();
    mouse(&mut app, Down(Left), 12, 12);
    mouse(&mut app, Drag(Left), 26, 17);
    assert_eq!(stars(&app).len(), count);
    draw(&mut app, 108, 34);
    mouse(&mut app, Up(Left), 26, 17);
    assert_eq!(app.controls().active(), view::SIM);
    let after = stars(&app);
    assert_eq!(after.len(), count + 1);
    let star = after.last().unwrap();
    assert!(star.p.x < 0. && star.v.x > 0. && star.v.y > 0.);
    assert!(app.stage.drag.is_none());
    mouse(&mut app, Down(Left), 5, 23);
    app.on_terminal_focus(false);
    app.on_terminal_focus(true);
    mouse(&mut app, Up(Left), 10, 25);
    assert_eq!(stars(&app).len(), count + 1);
    click(&mut app, 55, 12);
    assert_eq!(stars(&app).len(), count + 2);
    assert!(app.lab.paused);
    assert_eq!(app.lab.step, 1);
}

#[test]
fn lens_tools_adjust_only_the_hit_lens_and_right_drag_only_orbits() {
    let mut app = paused("lensing");
    let lenses = |app: &App| {
        let World::Lensing(sky) = &app.lab.world else {
            unreachable!()
        };
        sky.lenses.clone()
    };
    click(&mut app, 13, 9);
    let before = lenses(&app);
    assert_eq!(before.len(), 2);
    mouse(&mut app, Down(Left), 13, 9);
    mouse(&mut app, Drag(Left), 19, 15);
    mouse(&mut app, Up(Left), 19, 15);
    mouse(&mut app, ScrollUp, 19, 15);
    let after = lenses(&app);
    assert_eq!(after.len(), 2);
    assert_eq!(before[0].mass, after[0].mass);
    assert!(after[1].mass > before[1].mass && after[1].center.x > before[1].center.x);
    assert_eq!(app.stage.orbit.zoom, 1.);
    let angle = app.stage.orbit.yaw;
    mouse(&mut app, Down(Right), 16, 15);
    mouse(&mut app, Drag(Right), 48, 12);
    mouse(&mut app, Up(Right), 48, 12);
    assert_ne!(app.stage.orbit.yaw, angle);
    assert_eq!(lenses(&app)[1].center, after[1].center);
    press(&mut app, 'a');
    assert_eq!(app.lab.settings.tool, Tool::Source);
    click(&mut app, 19, 15);
    let World::Lensing(sky) = &app.lab.world else {
        unreachable!()
    };
    assert_eq!(sky.source(), after[1].center);
    press(&mut app, 'a');
    click(&mut app, 19, 15);
    assert_eq!(lenses(&app).len(), 1);
    press(&mut app, 'a');
    mouse(&mut app, ScrollUp, 19, 15);
    assert!(app.stage.orbit.zoom > 1.);
    assert_eq!(app.lab.step, 1);
}

#[test]
fn manual_photons_accept_held_aim_and_emitters_and_clear_on_restart() {
    let mut app = paused("photons");
    press(&mut app, 'm');
    press(&mut app, 'm');
    assert_eq!(app.lab.settings.scene.preset(), "Manual");
    press(&mut app, ' ');
    draw(&mut app, 108, 34);
    finish_frame(&mut app);
    mouse(&mut app, Down(Left), 8, 10);
    mouse(&mut app, Drag(Left), 25, 10);
    for _ in 0..9 {
        let due = app.wake_at().unwrap();
        assert!(app.on_tick(due));
        draw(&mut app, 108, 34);
        finish_frame(&mut app);
    }
    let World::Photons(sim) = &app.lab.world else {
        unreachable!()
    };
    assert!(sim.heads().count() >= 9 && !sim.history.is_empty());
    mouse(&mut app, Up(Left), 25, 10);
    press(&mut app, 'a');
    click(&mut app, 55, 13);
    let World::Photons(sim) = &app.lab.world else {
        unreachable!()
    };
    assert_eq!(sim.emitters.len(), 1);
    assert_eq!(app.lab.step, 9);
    press(&mut app, 'r');
    let World::Photons(sim) = &app.lab.world else {
        unreachable!()
    };
    assert!(sim.emitters.is_empty() && sim.history.is_empty());
}

#[test]
fn injecting_and_stirring_gas_changes_the_same_disk() {
    let mut app = paused("disk");
    click(&mut app, 19, 14);
    let World::Flow(sim) = &app.lab.world else {
        unreachable!()
    };
    assert!(sim.particles.iter().any(|p| p.heat > 0.));
    let first = sim.particles[0].body;
    press(&mut app, 'a');
    click(&mut app, 19, 14);
    let World::Flow(sim) = &app.lab.world else {
        unreachable!()
    };
    assert_ne!(sim.particles[0].body.v, first.v);
    press(&mut app, 'a');
    click(&mut app, 50, 14);
    let World::Flow(sim) = &app.lab.world else {
        unreachable!()
    };
    assert!(sim.donor.is_some());
    assert_eq!(first.p, sim.particles[0].body.p);
    assert_eq!(app.lab.step, 1);
}

#[test]
fn binary_controls_move_the_centers_live_and_merge_even_when_triggered_from_controls() {
    let mut app = paused("binary");
    press(&mut app, 'k');
    assert_eq!(app.stage.controls.field, Field::Separation);
    press(&mut app, 'l');
    press(&mut app, 'k');
    press(&mut app, 'l');
    assert_eq!(app.lab.step, 1);
    assert_eq!(app.lab.settings.binary.ratio, 2);
    assert_eq!(app.lab.settings.binary.separation, 28);
    press(&mut app, 'b');
    assert!(draw(&mut app, 108, 34).contains("Inspiral"));
    click(&mut app, 13, 11);
    let World::Flow(sim) = &app.lab.world else {
        unreachable!()
    };
    assert!(sim.merging());
    assert!(sim.particles.iter().any(|p| p.cluster));
    for _ in 0..300 {
        app.lab.advance();
    }
    assert!(draw(&mut app, 108, 34).contains("Merged"));
    press(&mut app, 'r');
    let World::Flow(sim) = &app.lab.world else {
        unreachable!()
    };
    assert_eq!(sim.holes.len(), 2);
    assert!(!sim.merging());
    assert_eq!(app.lab.step, 0);
}

#[test]
fn disk_plane_picking_round_trips_rotated_points_and_stays_finite_edge_on() {
    let app = paused("disk");
    for tilt in [0., 0.85, -1.18, 2.8, std::f32::consts::FRAC_PI_2] {
        let orbit = raster::Orbit {
            yaw: 1.2,
            tilt,
            zoom: 1.8,
        };
        let v = raster::Projection::new(&app.lab.world, [580, 322], orbit);
        let point = Vec3::xy(0.52, -0.74);
        let camera = myr::graphics::Camera::new(
            [290., 161.],
            (580.0_f32 / 9.8).min(322. / 6.3) * orbit.zoom,
            tilt,
        )
        .with_yaw(orbit.yaw);
        let [x, y, _] = camera.project([point.x, point.y, point.z]);
        let actual = v.plane(x, y);
        assert!(actual.norm2().is_finite());
        if tilt.cos().abs() > 0.2 {
            assert!((point - actual).length() < 1e-5);
        }
    }
}

#[test]
fn narrow_inspectors_keep_scene_tool_and_scroll_affordances() {
    let mut app = app();
    for name in ["tidal", "lensing", "photons", "disk", "binary"] {
        let scene = Scene::ALL.into_iter().find(|s| s.name() == name).unwrap();
        app.apply(app.lab.settings.with_scene(scene), false);
        for (w, h) in [(69, 22), (80, 24)] {
            let text = draw(&mut app, w, h);
            assert!(text.contains("Scene") && text.contains("Tool"), "{text}");
            assert!(
                text.contains(scene.compact_title()) || text.contains(scene.title()),
                "{text}"
            );
            if name == "lensing" {
                assert!(text.contains("scroll for mass"), "{text}");
            }
            if name == "binary" && app.stage.kitty {
                assert!(text.contains("↓"), "{text}");
            }
        }
    }
    if app.stage.kitty {
        for _ in 0..4 {
            press(&mut app, 'j');
        }
        let text = draw(&mut app, 80, 24);
        assert!(text.contains("↑") && text.contains("Upload"), "{text}");
    }
}

#[test]
fn centered_light_makes_a_ring_and_lens_count_and_mass_are_bounded() {
    let mut app = paused("lensing");
    let World::Lensing(sky) = &mut app.lab.world else {
        unreachable!()
    };
    sky.set_source(Vec3::ZERO);
    sky.stars.truncate(1);
    let radius = (sky.lenses[0].mass.sqrt() * 40.).round() as usize;
    let frame = raster::render(&app.lab.world, app.stage.orbit, [376, 232]);
    let red = |x: usize, y: usize| frame.pixels()[y * 376 + x][0];
    assert!(red(188, 116) < 20);
    for (x, y) in [
        (188 + radius, 116),
        (188 - radius, 116),
        (188, 116 + radius),
        (188, 116 - radius),
    ] {
        assert!(red(x, y) > 150);
    }
    let World::Lensing(sky) = &mut app.lab.world else {
        unreachable!()
    };
    for i in 0..20 {
        sky.place(Vec3::xy(i as f32, 1.));
    }
    for _ in 0..200 {
        sky.resize(Vec3::ZERO, true);
    }
    assert_eq!(sky.lenses.len(), 6);
    assert!(
        sky.lenses
            .iter()
            .all(|lens| (0.12..=5.5).contains(&lens.mass))
    );
}

#[test]
fn every_preset_can_render_at_minimum_load_and_extreme_aspects() {
    for scene in Scene::ALL {
        for &(preset, _) in scene.presets() {
            let settings = Settings {
                seed: u64::MAX,
                count: cli::MIN_COUNT,
                ..Settings::default().with_scene(preset)
            };
            let mut lab = Lab {
                settings,
                world: World::new(settings),
                paused: false,
                step: 0,
            };
            for _ in 0..8 {
                lab.advance();
            }
            for size in [[1, 5], [9, 1], [160, 90], [32, 240]] {
                let frame = raster::render(&lab.world, raster::Orbit::for_scene(preset), size);
                assert_eq!(frame.size(), size);
                if size == [160, 90] {
                    assert!(
                        frame
                            .pixels()
                            .iter()
                            .any(|pixel| pixel != &frame.pixels()[0]),
                        "{preset:?}"
                    );
                }
            }
        }
    }
}

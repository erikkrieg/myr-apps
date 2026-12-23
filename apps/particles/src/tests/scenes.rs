use super::*;
use crate::inspector::Field;

fn scene_picker(scene: Scene) -> App {
    let mut app = app();
    app.ui
        .runtime
        .session_mut()
        .set_graphics(GraphicsPreference::Text);
    app.apply(app.lab.settings.with_scene(scene), false);
    app.stage.controls.field = Field::Scene;
    draw(&mut app, 84, 24);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.controls().active(), view::CHOICES);
    draw(&mut app, 84, 24);
    app
}

fn selected(app: &App) -> Option<&'static str> {
    app.stage
        .picker
        .picker
        .rows
        .current()
        .map(|&id| Scene::ALL[id].name())
}

#[test]
fn scene_picker_shows_nested_groups_and_skips_headings() {
    let mut app = scene_picker(Scene::Galaxies { head_on: true });
    let screen = draw(&mut app, 84, 24);
    let at = |label: &str| {
        screen
            .lines()
            .enumerate()
            .find_map(|(y, line)| {
                let x = line.find(label)?;
                Some((y, line[..x].chars().count()))
            })
            .unwrap_or_else(|| panic!("Missing {label}\n{screen}"))
    };
    let (row, col) = at("Space");
    assert_eq!(at("Galaxy"), (row + 1, col + 2), "{screen}");
    assert_eq!(at("Collide"), (row + 2, col + 4), "{screen}");
    assert_eq!(at("Black Hole"), (row + 3, col + 2), "{screen}");
    assert_eq!(at("Tidal disruption"), (row + 4, col + 4), "{screen}");
    assert_eq!(at("Biology"), (row + 9, col), "{screen}");
    assert_eq!(at("Physarum"), (row + 10, col + 2), "{screen}");
    assert_eq!(selected(&app), Some("galaxies"));
    key(&mut app, KeyCode::Down);
    for name in ["tidal", "lensing", "photons", "disk", "binary", "physarum"] {
        assert_eq!(selected(&app), Some(name));
        press(&mut app, 'j');
    }
    for _ in 0..6 {
        key(&mut app, KeyCode::Up);
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.scene, Scene::Galaxies { head_on: true });
}

#[test]
fn scene_filter_matches_group_paths_and_restores_selection_on_escape() {
    let mut app = scene_picker(Scene::Photons(space::photons::Pattern::Manual));
    press(&mut app, '/');
    terminal::dispatch(&mut app, Event::Paste("black hole".into()));
    let screen = draw(&mut app, 84, 24);
    assert_eq!(app.stage.picker.picker.rows.ids().len(), 5, "{screen}");
    assert!(
        screen.contains("Space") && screen.contains("Black Hole"),
        "{screen}"
    );
    assert!(
        !screen.contains("Biology") && !screen.contains("Galaxy"),
        "{screen}"
    );
    terminal::dispatch(&mut app, Event::Paste(" xyz".into()));
    let empty = draw(&mut app, 84, 24);
    assert!(
        empty.contains("No matching rows") && !empty.contains("Black Hole"),
        "{empty}"
    );
    key(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app), Some("photons"));
    let screen = draw(&mut app, 84, 24);
    click_label(&mut app, &screen, "Filter");
    terminal::dispatch(&mut app, Event::Paste("space galaxy collide".into()));
    let one = draw(&mut app, 84, 24);
    assert!(
        one.contains("Collide") && !one.contains("Black Hole"),
        "{one}"
    );
    assert_eq!(selected(&app), Some("galaxies"));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.controls().active(), view::CHOICES);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.scene, Scene::Galaxies { head_on: false });
}

#[test]
fn scene_mouse_targets_follow_groups_and_filtering() {
    let mut app = scene_picker(Scene::ALL[0]);
    let screen = draw(&mut app, 84, 24);
    click_label(&mut app, &screen, "Black Hole");
    assert_eq!(selected(&app), Some("physarum"));
    click_label(&mut app, &screen, "Tidal disruption");
    assert_eq!(selected(&app), Some("tidal"));
    press(&mut app, '/');
    terminal::dispatch(&mut app, Event::Paste("black hole".into()));
    key(&mut app, KeyCode::Enter);
    let filtered = draw(&mut app, 84, 24);
    click_label(&mut app, &filtered, "Accretion disk");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.lab.settings.scene, Scene::Disk { companion: false });
    assert_eq!(app.lab.settings.tool, Tool::Gas);
}

#[test]
fn scene_picker_keeps_the_active_scene_visible_in_short_panes() {
    let mut app = scene_picker(Scene::ALL[0]);
    let small = draw(&mut app, 66, 14);
    assert!(small.contains("Biology"), "{small}");
    for _ in 0..6 {
        press(&mut app, 'k');
        draw(&mut app, 66, 14);
    }
    assert_eq!(selected(&app), Some("galaxies"));
    let small = draw(&mut app, 66, 14);
    assert!(
        small.contains("Space") && small.contains("Galaxy") && small.contains("Collide"),
        "{small}"
    );
    let large = draw(&mut app, 84, 24);
    assert!(
        large.contains("Space") && large.contains("Biology"),
        "{large}"
    );
    press(&mut app, '/');
    terminal::dispatch(&mut app, Event::Paste("galaxies".into()));
    assert_eq!(selected(&app), Some("galaxies"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.lab.settings.scene, Scene::ALL[0]);
}

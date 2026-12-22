use crate::{
    Lab, World,
    cli::Scene,
    perf::Meter,
    raster::{self, Orbit},
};
use myr::{
    Widget,
    actions::ActionCatalog,
    commands::Command,
    event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Kind, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec, PaneWidgets},
    render::{Frame, Line, Rect, Size},
    theme::{Role, Theme},
    widget::{Event, Outcome, View, WidgetRef},
};
use std::time::{Duration, Instant};

pub const SIM: PaneId = PaneId("simulation");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
const PANES: myr::pane_hotkeys::PaneSet<3> =
    myr::pane_set![(SIM, "simulation"), (HELP, "help"), (COMMANDS, "commands")];

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [PaneSpec::new(SIM, Kind::Display, Size::new(16, 5))],
    )?;
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

pub fn setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let mut actions = ActionCatalog::default();
    actions.define(Command::quit().aliases(&["q", "q!"]).into());
    actions.add_panes(screen, &PANES);
    actions.add_standard_commands(has_config);
    Ok(layout::ScreenSetup::standard(actions)?.focus(SIM))
}

pub enum Message {
    Control(&'static str),
    Paint(f32, f32),
}

#[derive(Default)]
pub struct Stage {
    pub area: Rect,
    pub pixels: [u32; 2],
    pub kitty: bool,
    pub perf: bool,
    pub meter: Meter,
    pub orbit: Orbit,
    pub raster: Duration,
    pub ratio: Option<f32>,
    pub drag: Option<(u16, u16)>,
}

fn cell_ratio() -> f32 {
    myr::terminal::window_size()
        .ok()
        .filter(|s| s.width > 0 && s.height > 0 && s.columns > 0 && s.rows > 0)
        .map(|s| (s.height as f32 * s.columns as f32) / (s.width as f32 * s.rows as f32))
        .filter(|r| (0.5..=4.).contains(r))
        .unwrap_or(2.)
}

pub struct Panels<'a> {
    pub lab: &'a Lab,
    pub stage: &'a mut Stage,
}

impl PaneWidgets for Panels<'_> {
    type Message = Message;
    fn select(&mut self, _: PaneId) -> WidgetRef<'_, Message> {
        WidgetRef::new(self, |m| m)
    }
}

impl Widget for Panels<'_> {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut keys = Vec::new();
        let mut bind = |key, action, label| {
            keys.push(
                Binding::new(vec![key], Action::Custom(action), label)
                    .command(action)
                    .pane(pane)
                    .kind(Kind::Display)
                    .command_scope(CommandScope::Pane)
                    .group(BindingGroup::Custom("Simulation")),
            );
        };
        for (key, action, label) in [
            ('v', "scene", "Switch Physarum / colliding galaxies"),
            ('m', "preset", "Change pattern or encounter"),
            (' ', "pause", "Pause / resume"),
            ('.', "step", "Pause and advance one step"),
            ('r', "restart", "Replay the same seed and reset the camera"),
            ('p', "perf", "Toggle performance overlay"),
            ('[', "fewer", "Halve particle count and restart"),
            (']', "more", "Double particle count and restart"),
            ('f', "fps", "Cycle the frame cap (15 / 30 / 60 / 120)"),
        ] {
            bind(Key::char(key), action, label);
        }
        if self.stage.kitty {
            bind(Key::char('t'), "tiles", "Switch full frame / tiled uploads");
            bind(Key::char('-'), "smaller", "Reduce render resolution");
            bind(Key::char('='), "larger", "Increase render resolution");
        }
        if matches!(self.lab.world, World::Encounter(_)) {
            for (key, arrow, action, label) in [
                ('h', KeyCode::Left, "left", "Orbit left"),
                ('l', KeyCode::Right, "right", "Orbit right"),
                ('k', KeyCode::Up, "up", "Tilt up"),
                ('j', KeyCode::Down, "down", "Tilt down"),
            ] {
                bind(Key::char(key), action, label);
                bind(Key::code(arrow), action, label);
            }
            bind(Key::char('i'), "zoomIn", "Zoom in");
            bind(Key::char('o'), "zoomOut", "Zoom out");
        }
        keys
    }

    fn captures_pointer(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    fn event(&mut self, event: Event, _: Instant) -> Outcome<Message> {
        let stage = &mut self.stage;
        let camera = &mut stage.orbit;
        match event {
            Event::Action(Action::Custom(action), _) => match action {
                "left" => camera.yaw -= 0.12,
                "right" => camera.yaw += 0.12,
                "up" => camera.tilt += 0.12,
                "down" => camera.tilt -= 0.12,
                "zoomIn" => camera.zoom = (camera.zoom * 1.2).min(6.),
                "zoomOut" => camera.zoom = (camera.zoom / 1.2).max(0.2),
                "pause" | "step" | "perf" | "scene" | "preset" | "restart" | "more" | "fewer"
                | "fps" | "smaller" | "larger" | "tiles" => {
                    return Outcome::Message(Message::Control(action));
                }
                _ => return Outcome::Ignored,
            },
            Event::PointerCancelled(MouseButton::Left) => stage.drag = None,
            Event::Mouse(mouse) => {
                let (x, y) = (mouse.column, mouse.row);
                let area = stage.area;
                match mouse.kind {
                    MouseEventKind::Up(MouseButton::Left) => stage.drag = None,
                    MouseEventKind::Down(MouseButton::Left)
                    | MouseEventKind::Drag(MouseButton::Left)
                        if !area.is_empty() =>
                    {
                        if matches!(self.lab.world, World::Colony(_)) {
                            let fx = (x as f32 + 0.5 - area.x as f32) / area.width as f32;
                            let fy = (y as f32 + 0.5 - area.y as f32) / area.height as f32;
                            if (0.0..1.).contains(&fx) && (0.0..1.).contains(&fy) {
                                return Outcome::Message(Message::Paint(fx, fy));
                            }
                        } else if let Some((old_x, old_y)) = stage.drag.replace((x, y)) {
                            camera.yaw += (x as f32 - old_x as f32) * 0.045;
                            camera.tilt += (y as f32 - old_y as f32) * 0.08;
                        }
                    }
                    MouseEventKind::ScrollUp if matches!(self.lab.world, World::Encounter(_)) => {
                        camera.zoom = (camera.zoom * 1.2).min(6.)
                    }
                    MouseEventKind::ScrollDown if matches!(self.lab.world, World::Encounter(_)) => {
                        camera.zoom = (camera.zoom / 1.2).max(0.2)
                    }
                    _ => return Outcome::Ignored,
                }
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }

    fn render(&mut self, frame: &mut Frame, view: View) {
        let area = view.area;
        if area.is_empty() {
            return;
        }
        let stage = &mut self.stage;
        stage.area = area;
        let settings = self.lab.settings;
        let ratio = *stage.ratio.get_or_insert_with(cell_ratio);
        stage.pixels = raster::size(area, settings.width, ratio, stage.kitty);
        let start = Instant::now();
        let canvas = raster::render(&self.lab.world, stage.orbit, stage.pixels);
        if stage.kitty {
            for (rect, image) in raster::images(canvas, area, settings.tiles) {
                frame.render_widget(&image, rect);
            }
        } else {
            raster::text(frame, area, &canvas, view.theme.color);
        }
        stage.raster = start.elapsed();
        if stage.perf && view.focused {
            stage.meter.draw(
                frame,
                area,
                view.theme,
                stage.kitty,
                self.lab.paused,
                settings.fps,
            );
        }
    }
}

pub fn header(lab: &Lab, stage: &Stage, theme: Theme, width: u16) -> Line<'static> {
    let s = lab.settings;
    let (scene, particles, preset) = match s.scene {
        Scene::Physarum(pattern) => ("Physarum 2D", "agents", format!("{pattern:?}")),
        Scene::Galaxies { head_on } => (
            "Galaxies 3D",
            "stars",
            if head_on { "Head-on" } else { "Flyby" }.to_owned(),
        ),
    };
    let output = if !stage.kitty {
        "Text"
    } else if s.tiles {
        "Kitty tiles"
    } else {
        "Kitty full"
    };
    let [w, h] = stage.pixels;
    let mut line = theme.line(scene, Role::Accent);
    if lab.paused {
        line.spans.push(theme.span("  PAUSED", Role::Warning));
    }
    let mut progress = [
        (format!("cap {} Hz", s.fps), Role::Text),
        (preset, Role::Positive),
        (format!("step {}", lab.step), Role::Muted),
    ];
    if lab.paused {
        progress.swap(0, 2);
    }
    for (text, role) in [
        (format!("{} {particles}", s.count), Role::Strong),
        (output.to_owned(), Role::Accent2),
        (format!("{w}×{h}"), Role::Text),
    ]
    .into_iter()
    .chain(progress)
    .chain([(format!("seed {}", s.seed), Role::Muted)])
    {
        if line.width() + 3 + text.chars().count() <= width as usize {
            line.spans.push(theme.span(" · ", Role::Muted));
            line.spans.push(theme.span(text, role));
        }
    }
    line
}

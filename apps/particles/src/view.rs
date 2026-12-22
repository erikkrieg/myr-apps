use crate::{
    Lab, World,
    cli::{Scene, Settings},
    inspector::{Cursor, Field, Fields},
    perf::Meter,
    raster::{self, Orbit},
};
use myr::{
    Widget,
    actions::{ActionCatalog, Hint, hints},
    choice::{ChoiceDialog, ChoiceResult, ChoiceSettings},
    commands::Command,
    event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec, PaneWidgets},
    render::{Frame, Line, Rect, Size},
    theme::{Role, Theme},
    widget::{Draw, Event, Outcome, View, WidgetRef},
};
use std::time::{Duration, Instant};

pub const SIM: PaneId = PaneId("simulation");
pub const CONTROLS: PaneId = PaneId("controls");
pub const PERFORMANCE: PaneId = PaneId("performance");
pub const EDIT: PaneId = PaneId("settings");
pub const CHOICES: PaneId = PaneId("choices");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
const PANES: myr::pane_hotkeys::PaneSet<7> = myr::pane_set![
    (SIM, "canvas"),
    (CONTROLS, "controls"),
    (PERFORMANCE, "performance"),
    (EDIT, "edit run"),
    (CHOICES, "choose value"),
    (HELP, "help"),
    (COMMANDS, "commands")
];

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            PaneSpec::new(SIM, Kind::Display, Size::new(16, 5)),
            PaneSpec::new(CONTROLS, Kind::Rows, Size::new(20, 9)),
            PaneSpec::new(PERFORMANCE, Kind::Display, Size::new(20, 7)),
            PaneSpec::new(EDIT, Kind::Rows, Size::new(22, 10)),
            PaneSpec::new(CHOICES, Kind::List, Size::new(18, 6))
                .with_settings(ChoiceSettings::registration()),
        ],
    )?;
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

pub fn setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let mut actions = ActionCatalog::default();
    actions.define(Command::quit().aliases(&["q", "q!"]).into());
    actions.define(
        Command::new(
            "marker",
            "Toggle the frame ID for recording analysis",
            Action::Custom("marker"),
        )
        .into(),
    );
    actions.add_panes(screen, &PANES);
    actions.add_standard_commands(has_config);
    let initial = if screen.name() == "lab" {
        CONTROLS
    } else {
        SIM
    };
    Ok(layout::ScreenSetup::standard(actions)?.focus(initial))
}

pub enum Message {
    Control(&'static str),
    Paint(f32, f32),
    Choose,
    Choice(ChoiceResult<usize>),
    Draft(Settings),
    Apply(Settings),
    InvalidSeed,
    Cancel,
}

pub struct Stage {
    pub area: Rect,
    pub pixels: [u32; 2],
    pub kitty: bool,
    pub perf: bool,
    pub compact: bool,
    pub meter: Meter,
    pub frame_marker: Option<u16>,
    pub orbit: Orbit,
    pub raster: Duration,
    pub ratio: Option<f32>,
    pub drag: Option<(u16, u16)>,
    pub controls: Cursor,
    pub editor: Cursor,
    pub draft: Settings,
    pub picker: ChoiceDialog<usize>,
    buttons: Vec<(Rect, &'static str)>,
}

impl Stage {
    pub fn new(s: Settings, kitty: bool, frames: Option<usize>) -> Self {
        Self {
            area: Rect::default(),
            pixels: [0; 2],
            kitty,
            perf: true,
            compact: false,
            meter: Meter::new(frames),
            frame_marker: None,
            orbit: Orbit::default(),
            raster: Duration::ZERO,
            ratio: None,
            drag: None,
            controls: Cursor::default(),
            editor: Cursor::default(),
            draft: s,
            picker: Field::Count.picker(s),
            buttons: Vec::new(),
        }
    }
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
    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            CONTROLS | EDIT => {
                let editing = id == EDIT;
                WidgetRef::new(
                    Fields {
                        cursor: if editing {
                            &mut self.stage.editor
                        } else {
                            &mut self.stage.controls
                        },
                        settings: if editing {
                            self.stage.draft
                        } else {
                            self.lab.settings
                        },
                        editing,
                        kitty: self.stage.kitty,
                    },
                    |m| m,
                )
            }
            CHOICES => WidgetRef::new(&mut self.stage.picker, Message::Choice),
            PERFORMANCE => WidgetRef::new(
                Draw(|frame: &mut Frame, view: View| {
                    self.stage.meter.draw(
                        frame,
                        view,
                        self.stage.kitty,
                        self.lab.paused,
                        self.lab.settings.fps,
                    )
                }),
                |never| match never {},
            ),
            _ => WidgetRef::new(self, |m| m),
        }
    }
}

const SHORTCUTS: &[(char, &str, &str)] = &[
    ('v', "scene", "Switch Physarum / colliding galaxies"),
    ('m', "preset", "Change pattern or encounter"),
    (' ', "pause", "Pause / resume"),
    ('.', "step", "Pause and advance one step"),
    ('r', "restart", "Replay the same seed and reset the camera"),
    ('p', "perf", "Toggle performance inspector / fullscreen"),
    ('e', "editRun", "Edit run settings together"),
    ('[', "fewer", "Halve particle count and restart"),
    (']', "more", "Double particle count and restart"),
    ('f', "fps", "Cycle the frame cap (15 / 30 / 60 / 120)"),
];
const KITTY: &[(char, &str, &str)] = &[
    ('t', "tiles", "Switch full frame / tiled uploads"),
    ('-', "smaller", "Reduce render resolution"),
    ('=', "larger", "Increase render resolution"),
];

fn binding(pane: PaneId, key: Key, action: &'static str, label: &'static str) -> Binding {
    Binding::new(vec![key], Action::Custom(action), label)
        .command(action)
        .pane(pane)
        .command_scope(CommandScope::Pane)
        .group(BindingGroup::Custom("Simulation"))
}

pub fn shortcuts(pane: PaneId, kitty: bool) -> Vec<Binding> {
    SHORTCUTS
        .iter()
        .chain(KITTY.iter().filter(|_| kitty))
        .map(|&(key, action, label)| binding(pane, Key::char(key), action, label))
        .collect()
}

pub fn shortcut(action: &'static str) -> Outcome<Message> {
    if SHORTCUTS
        .iter()
        .chain(KITTY)
        .any(|&(_, name, _)| name == action)
    {
        Outcome::Message(Message::Control(action))
    } else {
        Outcome::Ignored
    }
}

impl Widget for Panels<'_> {
    type Message = Message;
    type Settings = ();
    fn configure(&mut self, _: &()) {}
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut keys = shortcuts(pane, self.stage.kitty);
        let mut bind = |key, action, label| keys.push(binding(pane, key, action, label));
        bind(Key::char('c'), "controls", "Focus controls");
        bind(Key::code(KeyCode::Enter), "controls", "Focus controls");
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
                "controls" => return Outcome::Message(Message::Control(action)),
                _ => return shortcut(action),
            },
            Event::PointerCancelled(MouseButton::Left) => stage.drag = None,
            Event::Mouse(mouse) => {
                let (x, y) = (mouse.column, mouse.row);
                let area = stage.area;
                if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                    && let Some(&(_, action)) = stage
                        .buttons
                        .iter()
                        .find(|(r, _)| r.contains((x, y).into()))
                {
                    return Outcome::Message(Message::Control(action));
                }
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
        let mut area = view.area;
        if area.is_empty() {
            return;
        }
        let stage = &mut self.stage;
        stage.buttons.clear();
        if stage.perf && area.height >= 7 {
            area.height -= 1;
            let buttons = inset(row(view.area, area.height));
            let mut x = buttons.x;
            for (key, label, action) in [
                (
                    "Space",
                    if self.lab.paused { "play" } else { "pause" },
                    "pause",
                ),
                (".", "step", "step"),
                ("r", "restart", "restart"),
            ] {
                let text = format!("[ {key} {label} ]");
                let width = text.len() as u16;
                if buttons.right().saturating_sub(x) < width {
                    break;
                }
                let rect = Rect::new(x, buttons.y, width, 1);
                frame.render_widget(view.theme.line(text, Role::Strong), rect);
                stage.buttons.push((rect, action));
                x = rect.right().saturating_add(1);
            }
            let hint = match self.lab.world {
                World::Colony(_) => "drag to seed trails",
                World::Encounter(_) => "drag to orbit · wheel to zoom",
            };
            let width = hint.chars().count() as u16;
            if buttons.right().saturating_sub(x) > width {
                frame.render_widget(
                    view.theme.line(hint, Role::Muted),
                    Rect::new(buttons.right() - width, buttons.y, width, 1),
                );
            }
        }
        stage.area = area;
        let settings = self.lab.settings;
        let ratio = *stage.ratio.get_or_insert_with(cell_ratio);
        stage.pixels = raster::size(area, settings.width, ratio, stage.kitty);
        let start = Instant::now();
        let mut canvas = raster::render(&self.lab.world, stage.orbit, stage.pixels);
        if stage.kitty {
            if let Some(id) = stage.frame_marker {
                raster::mark_frame(&mut canvas, id);
            }
            for (rect, image) in raster::images(canvas, area, settings.tiles) {
                frame.render_widget(&image, rect);
            }
        } else {
            raster::text(frame, area, &canvas, view.theme.color);
        }
        stage.raster = start.elapsed();
    }
}

pub fn row(area: Rect, offset: u16) -> Rect {
    if offset >= area.height {
        Rect::default()
    } else {
        Rect::new(area.x, area.y + offset, area.width, 1)
    }
}

pub fn inset(mut area: Rect) -> Rect {
    if area.width >= 20 {
        area.x += 1;
        area.width -= 2;
    }
    area
}

fn split(mut left: Line<'static>, right: Line<'static>, width: u16) -> Line<'static> {
    if let Some(n) = usize::from(width).checked_sub(left.width() + right.width())
        && n > 0
    {
        left.spans.push(" ".repeat(n).into());
        left.spans.extend(right.spans);
    }
    left
}

pub fn entry(
    frame: &mut Frame,
    t: Theme,
    area: Rect,
    label: &str,
    value: &str,
    role: Role,
    selected: bool,
) {
    if area.is_empty() {
        return;
    }
    let value = t.line(value, role);
    let label = t.line(label, if selected { Role::Strong } else { Role::Text });
    let room = usize::from(area.width).saturating_sub(value.width() + 1);
    let mut line = if room == 0 {
        value
    } else {
        split(myr::table::clip(&label, room), value, area.width)
    };
    if selected {
        t.on_cursor(&mut line);
        frame.buffer_mut().set_style(area, t.cursor());
    }
    frame.render_widget(line, area);
}

fn renderer(lab: &Lab, stage: &Stage) -> String {
    let [w, h] = stage.pixels;
    let mode = if !stage.kitty {
        "Text"
    } else if lab.settings.tiles {
        "Kitty tiles"
    } else {
        "Kitty full"
    };
    format!("{mode} · {w}×{h} · cap {} Hz", lab.settings.fps)
}

pub fn run_label(lab: &Lab, stage: &Stage) -> String {
    let s = lab.settings;
    format!(
        "{} · {} {} · {} · {} · step {} · seed {}",
        s.scene.title(),
        s.count,
        if matches!(s.scene, Scene::Physarum(_)) {
            "agents"
        } else {
            "stars"
        },
        renderer(lab, stage),
        s.scene.preset(),
        lab.step,
        s.seed
    )
}

pub fn heading(frame: &mut Frame, area: Rect, lab: &Lab, stage: &Stage, t: Theme, status: &str) {
    let s = lab.settings;
    let label = format!("{} · {}", s.scene.title(), s.scene.preset());
    let title = if area.width >= 54 && stage.perf {
        format!("myr particles · {label}")
    } else {
        label
    };
    let running = status == "Running";
    let mut progress = t.line(
        status,
        if running {
            Role::Positive
        } else {
            Role::Warning
        },
    );
    progress
        .spans
        .push(t.span(format!(" · step {}", lab.step), Role::Muted));
    if stage.perf {
        let right = if stage.compact {
            stage.meter.compact(
                t,
                area.width.saturating_sub(title.chars().count() as u16 + 1),
                stage.kitty,
                running,
            )
        } else if status == "Editing" {
            Line::default()
        } else {
            t.hint_line(&[("e", "edit run"), ("p", "fullscreen")])
        };
        frame.render_widget(
            split(t.line(title, Role::Strong), right, area.width),
            row(area, 0),
        );
    } else {
        let mut left = t.line(title, Role::Strong);
        left.spans.push(t.span(" · ", Role::Muted));
        left.spans.extend(progress.spans);
        progress = left;
    }
    let noun = if matches!(s.scene, Scene::Physarum(_)) {
        "agents"
    } else {
        "stars"
    };
    let count = format!("{} {noun}", s.count_label());
    let seed = match stage.controls.seed_input() {
        Some(value) => format!("new seed {value}"),
        _ => format!("seed {}", s.seed),
    };
    let mut output = t.line(renderer(lab, stage), Role::Muted);
    let seed_first = stage.perf && !stage.compact && stage.controls.field == Field::Seed;
    let reserved = if seed_first { seed.len() + 3 } else { 0 };
    if output.width() + progress.width() + reserved >= usize::from(area.width) {
        output = t.line(format!("cap {} Hz", s.fps), Role::Muted);
    }
    let labels = if seed_first {
        [seed, count]
    } else {
        [count, seed]
    };
    for label in labels {
        if progress.width() + 3 + label.len() + output.width() < usize::from(area.width) {
            progress
                .spans
                .push(t.span(format!(" · {label}"), Role::Muted));
        }
    }
    frame.render_widget(
        split(progress, output, area.width),
        row(area, u16::from(stage.perf)),
    );
}

pub fn hints_for(
    actions: &mut ActionCatalog,
    context: Context,
    paused: bool,
) -> Vec<Hint<'static>> {
    let pane = context.pane;
    if context.mode == Mode::Insert {
        return vec![(Action::Accept, "set seed"), hints::CANCEL];
    }
    for entry in &mut actions.entries {
        if matches!(
            entry.action,
            Action::Up | Action::Down | Action::Left | Action::Right
        ) {
            entry
                .shortcuts
                .sort_by_key(|s| !matches!(s.keys.first().map(|k| k.code), Some(KeyCode::Char(_))));
        }
    }
    match pane {
        CONTROLS | EDIT => vec![
            (Action::Insert, "type seed"),
            (Action::Down, "field"),
            (Action::Up, "field"),
            (Action::Left, "adjust"),
            (Action::Right, "adjust"),
            (
                Action::Accept,
                if pane == EDIT {
                    "apply"
                } else if actions.hint_key(Action::Insert).is_some() {
                    "edit"
                } else {
                    "choose"
                },
            ),
            (
                if pane == CONTROLS && actions.hint_key(Action::FocusLeft).is_some() {
                    Action::FocusLeft
                } else {
                    Action::Escape
                },
                if pane == EDIT { "discard" } else { "canvas" },
            ),
            hints::HELP,
            hints::COMMANDS,
        ],
        CHOICES => vec![(Action::Accept, "select"), hints::FILTER, hints::CANCEL],
        _ => vec![
            (Action::Custom("controls"), "controls"),
            (
                Action::Custom("pause"),
                if paused { "play" } else { "pause" },
            ),
            (Action::Custom("step"), "step"),
            (Action::Custom("scene"), "scene"),
            (Action::Custom("perf"), "inspector"),
            hints::HELP,
            hints::COMMANDS,
            (Action::Custom("preset"), "preset"),
            (Action::Custom("tiles"), "uploads"),
            (Action::Custom("fps"), "cap"),
            (Action::Custom("restart"), "replay"),
        ],
    }
}

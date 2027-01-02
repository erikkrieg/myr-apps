use crate::{
    Lab, World,
    cli::Settings,
    export::GifSettings,
    inspector::{Cursor, Field, Fields, RunEditor, SceneChoices, count_label},
    perf::Meter,
    preview::settings::GifDialog,
    raster::{self, Orbit, Snapshot},
    scene::{Scene, Tool},
    space::Vec3,
};
use myr::{
    Widget,
    actions::{ActionCatalog, Availability, Hint, hints},
    choice::{ChoiceDialog, ChoiceResult, ChoiceSettings},
    commands::Command,
    event::{KeyCode, MouseButton, MouseEvent, MouseEventKind},
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec, PaneWidgets},
    render::{Frame, Line, Rect, Size},
    selection::Rows,
    theme::{InterfaceStyle, Role, Theme},
    widget::{Draw, Event, Outcome, View, WidgetRef, no_message},
};
use std::{
    convert::identity,
    time::{Duration, Instant},
};

pub const SIM: PaneId = PaneId("simulation");
pub const CONTROLS: PaneId = PaneId("controls");
pub const PERFORMANCE: PaneId = PaneId("performance");
pub const EDIT: PaneId = PaneId("settings");
pub const GIF: PaneId = PaneId("gifOptions");
pub const CHOICES: PaneId = PaneId("choices");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            PaneSpec::new(SIM, Kind::Display, Size::new(16, 5)),
            PaneSpec::new(CONTROLS, Kind::Rows, Size::new(20, 9)),
            PaneSpec::new(PERFORMANCE, Kind::Display, Size::new(20, 7)),
            PaneSpec::new(EDIT, Kind::Input, Size::new(22, 10)),
            PaneSpec::new(GIF, Kind::Input, Size::new(24, 7)),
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
    Interact(Gesture),
    Choose,
    Choice(ChoiceResult<usize>),
    Apply(Settings),
    PreviewGif(GifSettings),
    InvalidSeed,
    Cancel,
}

#[derive(Clone, Copy)]
pub enum Gesture {
    Press(Vec3),
    Move(Vec3, Vec3),
    Hold(Vec3, Vec3),
    Release(Vec3, Vec3),
    Scroll(Vec3, bool),
}

pub struct Drag {
    button: MouseButton,
    // Reproject both ends together, even if the camera moved mid-drag.
    start: [f32; 2],
    last: [f32; 2],
    cell: (u16, u16),
    orbit: bool,
}

pub struct Stage {
    pub area: Rect,
    pub pixels: [u32; 2],
    pub drawn: Option<Snapshot>,
    pub kitty: bool,
    pub perf: bool,
    pub compact: bool,
    pub meter: Meter,
    pub frame_marker: Option<u16>,
    pub orbit: Orbit,
    pub raster: Duration,
    pub ratio: Option<f32>,
    pub drag: Option<Drag>,
    pub controls: Cursor,
    pub editor: RunEditor,
    pub gif_dialog: GifDialog,
    pub picker: ChoiceDialog<usize>,
    scene_outline: Rows<usize>,
}

impl Stage {
    pub fn controls_pane(&self) -> PaneId {
        if self.compact || !self.perf {
            EDIT
        } else {
            CONTROLS
        }
    }

    pub fn new(s: Settings, kitty: bool, frames: Option<usize>) -> Self {
        Self {
            area: Rect::default(),
            pixels: [0; 2],
            drawn: None,
            kitty,
            perf: true,
            compact: false,
            meter: Meter::new(frames),
            frame_marker: None,
            orbit: Orbit::for_scene(s.scene),
            raster: Duration::ZERO,
            ratio: None,
            drag: None,
            controls: Cursor::default(),
            editor: RunEditor::new(s, kitty, Field::Count),
            gif_dialog: GifDialog::new(GifSettings::default(), s.fps),
            picker: Field::Count.picker(s),
            scene_outline: Rows::default(),
        }
    }
}

impl Stage {
    pub fn gif_canvas(&self, width: u32) -> [u32; 2] {
        if self.kitty || self.area.is_empty() {
            self.pixels
        } else {
            raster::size(self.area, width, 2., true)
        }
    }

    fn pick<'a>(&self, world: &'a World) -> impl Fn([f32; 2]) -> Vec3 + use<'a> {
        let [w, h] = self.pixels;
        let view = raster::Projection::new(world, self.pixels, self.orbit);
        move |[x, y]| view.pick(world, x * w as f32, y * h as f32)
    }

    pub fn drag_points(&self, world: &World) -> Option<(Vec3, Vec3)> {
        let drag = self.drag.as_ref().filter(|drag| !drag.orbit)?;
        let pick = self.pick(world);
        Some((pick(drag.start), pick(drag.last)))
    }

    fn pointer(&mut self, lab: &Lab, mouse: MouseEvent) -> Outcome<Message> {
        use MouseEventKind::*;
        let area = self.area;
        if area.is_empty() {
            self.drag = None;
            return Outcome::Ignored;
        }
        let s = lab.settings;
        let (x, y) = (mouse.column, mouse.row);
        let fx = (x as f32 + 0.5 - area.x as f32) / area.width as f32;
        let fy = (y as f32 + 0.5 - area.y as f32) / area.height as f32;
        let inside = (0.0..1.).contains(&fx) && (0.0..1.).contains(&fy);
        if matches!(
            mouse.kind,
            Down(MouseButton::Left) | Drag(MouseButton::Left)
        ) && s.tool == Tool::Paint
        {
            return if inside {
                Outcome::Message(Message::Paint(fx, fy))
            } else {
                Outcome::Handled
            };
        }
        let pos = [fx.clamp(0., 1.), fy.clamp(0., 1.)];
        let pick = self.pick(&lab.world);
        let interact = |gesture| Outcome::Message(Message::Interact(gesture));
        match mouse.kind {
            Down(button)
                if inside
                    && (button == MouseButton::Left
                        || button == MouseButton::Right && s.scene.has_camera()) =>
            {
                let orbit = button == MouseButton::Right || s.tool == Tool::Orbit;
                self.drag = Some(self::Drag {
                    button,
                    start: pos,
                    last: pos,
                    cell: (x, y),
                    orbit,
                });
                if !orbit {
                    return interact(Gesture::Press(pick(pos)));
                }
            }
            Drag(button) => {
                let Some(drag) = &mut self.drag else {
                    return Outcome::Ignored;
                };
                if button != drag.button {
                    return Outcome::Ignored;
                }
                let previous = std::mem::replace(&mut drag.last, pos);
                if drag.orbit {
                    let (old_x, old_y) = std::mem::replace(&mut drag.cell, (x, y));
                    self.orbit.yaw += (x as f32 - old_x as f32) * 0.045;
                    self.orbit.tilt += (y as f32 - old_y as f32) * 0.08;
                } else {
                    return interact(Gesture::Move(pick(previous), pick(pos)));
                }
            }
            Up(button) if self.drag.as_ref().is_some_and(|drag| drag.button == button) => {
                let drag = self.drag.take().unwrap();
                if !drag.orbit {
                    return interact(Gesture::Release(pick(drag.start), pick(pos)));
                }
            }
            ScrollUp | ScrollDown if s.scene.has_camera() => {
                let grow = mouse.kind == ScrollUp;
                if matches!(s.scene, Scene::Lensing { .. }) && s.tool != Tool::Orbit {
                    return interact(Gesture::Scroll(pick(pos), grow));
                }
                self.orbit.zoom =
                    (self.orbit.zoom * if grow { 1.2 } else { 1. / 1.2 }).clamp(0.2, 6.);
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }
}

pub fn cell_ratio() -> f32 {
    myr::terminal::cell_size()
        .map(|cell| cell.height_over_width() as f32)
        .filter(|r| (0.5..=4.).contains(r))
        .unwrap_or(2.)
}

pub struct Panels<'a> {
    pub lab: &'a Lab,
    pub stage: &'a mut Stage,
}

impl PaneWidgets for Panels<'_> {
    type Message = Message;

    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        let controls = self.stage.controls_pane();
        move |_, action| match action {
            Action::Custom("gifSettings") => Availability::RequiresPane(GIF),
            Action::Custom("controls") => Availability::RequiresPane(controls),
            Action::Custom("editRun") => Availability::RequiresPane(EDIT),
            _ => Availability::Available,
        }
    }

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            GIF => {
                self.stage.gif_dialog.canvas = self.stage.gif_canvas(self.lab.settings.width);
                WidgetRef::retained(&mut self.stage.gif_dialog, identity)
            }
            EDIT => WidgetRef::retained(&mut self.stage.editor, identity),
            CONTROLS => WidgetRef::view(
                Fields {
                    cursor: &mut self.stage.controls,
                    settings: self.lab.settings,
                    kitty: self.stage.kitty,
                    can_merge: self.lab.can_merge(),
                },
                identity,
            ),
            CHOICES if self.stage.controls.field == Field::Scene => WidgetRef::view(
                SceneChoices {
                    dialog: &mut self.stage.picker,
                    outline: &mut self.stage.scene_outline,
                },
                Message::Choice,
            ),
            CHOICES => WidgetRef::retained(&mut self.stage.picker, Message::Choice),
            PERFORMANCE => WidgetRef::view(
                Draw(|frame: &mut Frame, view: View| {
                    self.stage.meter.draw(
                        frame,
                        view,
                        self.stage.kitty,
                        self.lab.paused,
                        self.lab.settings.fps,
                    )
                }),
                no_message,
            ),
            _ => WidgetRef::view(self, identity),
        }
    }
}

const SHORTCUTS: &[(char, &str, &str)] = &[
    ('v', "scene", "Next simulation scene"),
    ('m', "preset", "Change the simulation preset"),
    ('a', "tool", "Cycle canvas tools"),
    ('b', "merge", "Start the binary inspiral and merger"),
    (' ', "pause", "Pause / resume"),
    ('.', "step", "Pause and advance one step"),
    ('g', "gif", "Preview and save a GIF from the current step"),
    (
        'G',
        "gifSettings",
        "Set GIF duration, frame rate and resolution",
    ),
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

pub fn shortcuts(pane: PaneId, kitty: bool, scene: Scene, can_merge: bool) -> Vec<Binding> {
    SHORTCUTS
        .iter()
        .filter(|(_, action, _)| match *action {
            "tool" => scene.tools().len() > 1,
            "merge" => can_merge,
            _ => true,
        })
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

pub fn field_keys(
    pane: PaneId,
    keys: &mut Vec<Binding>,
    insert: Option<&'static str>,
    accept: &'static str,
    cancel: &'static str,
) {
    let mut bind = |key, action, label| {
        keys.push(
            Binding::new(vec![key], action, label)
                .pane(pane)
                .command_scope(CommandScope::Pane),
        )
    };
    for (key, arrow, action, label) in [
        ('j', KeyCode::Down, Action::Down, "Next setting"),
        ('k', KeyCode::Up, Action::Up, "Previous setting"),
        ('h', KeyCode::Left, Action::Left, "Previous value"),
        ('l', KeyCode::Right, Action::Right, "Next value"),
    ] {
        bind(Key::char(key), action, label);
        bind(Key::code(arrow), action, label);
    }
    if let Some(label) = insert {
        bind(Key::char('i'), Action::Insert, label);
    }
    bind(Key::code(KeyCode::Enter), Action::Accept, accept);
    bind(Key::code(KeyCode::Esc), Action::Escape, cancel);
}

impl Widget for Panels<'_> {
    type Message = Message;
    type Settings = ();
    fn configure(&mut self, _: &()) {}
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut keys = shortcuts(
            pane,
            self.stage.kitty,
            self.lab.settings.scene,
            self.lab.can_merge(),
        );
        let mut bind = |key, action, label| keys.push(binding(pane, key, action, label));
        bind(Key::char('c'), "controls", "Focus controls");
        bind(Key::code(KeyCode::Enter), "controls", "Focus controls");
        if self.lab.settings.scene.has_camera() {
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
        keys.push(
            Binding::new(vec![Key::char('y')], Action::Yank, "Copy the canvas as PNG")
                .pane(pane)
                .command_scope(CommandScope::Pane),
        );
        keys
    }

    fn captures_pointer(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
            || (button == MouseButton::Right && self.lab.settings.scene.has_camera())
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
            Event::PointerCancelled(_) => stage.drag = None,
            Event::Mouse(mouse) => return stage.pointer(self.lab, mouse),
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
        let mut canvas = raster::render(&self.lab.world, stage.orbit, stage.pixels);
        if matches!(settings.tool, Tool::Launch | Tool::Beam | Tool::Emitter)
            && let Some((from, to)) = stage.drag_points(&self.lab.world)
        {
            raster::guide(
                &mut canvas,
                raster::Projection::new(&self.lab.world, stage.pixels, stage.orbit),
                from,
                to,
            );
        }
        if stage.kitty
            && let Some(id) = stage.frame_marker
        {
            raster::mark_frame(&mut canvas, id);
        }
        let snapshot = if !stage.kitty {
            raster::text(frame, area, &canvas, view.theme.color);
            Snapshot::Canvas(canvas)
        } else if settings.tiles {
            for (rect, image) in raster::tiles(&canvas, area) {
                frame.render_widget(&image, rect);
            }
            Snapshot::Canvas(canvas)
        } else {
            let image = canvas.into_image();
            frame.render_widget(&image, area);
            Snapshot::Image(image)
        };
        stage.drawn = Some(snapshot);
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

pub fn split(mut left: Line<'static>, right: Line<'static>, width: u16) -> Line<'static> {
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
        s.scene.noun(),
        renderer(lab, stage),
        s.scene.preset(),
        lab.step,
        s.seed
    )
}

pub fn heading(frame: &mut Frame, area: Rect, lab: &Lab, stage: &Stage, t: Theme, status: &str) {
    let s = lab.settings;
    let preset = match &lab.world {
        World::Flow(flow) if flow.since_merger.is_some() => "Merged",
        World::Flow(flow) if flow.merging() => "Inspiral",
        _ => s.scene.preset(),
    };
    let tools = s.scene.tools().len() > 1;
    let mut label = format!("{} · {preset}", s.scene.title());
    if tools && (stage.compact || !stage.perf) {
        let title = if area.width < 64 {
            s.scene.compact_title()
        } else {
            s.scene.title()
        };
        label = format!("{title} · {preset} · {}", s.tool.label());
        if label.chars().count() + 12 > usize::from(area.width) {
            label = format!("{title} · {}", s.tool.label());
        }
    }
    let instruction = match s.tool {
        Tool::Cluster if lab.can_merge() => "Click for stars · b to merge",
        Tool::Merge if !lab.can_merge() => "r to replay the binary",
        _ => s.tool.hint(),
    };
    let room_for_name = !tools
        || label.chars().count() + instruction.chars().count() + 17 <= usize::from(area.width);
    let styled = t.interface_style() != InterfaceStyle::Classic;
    let running = status == "Running";
    let mut progress = t.line(
        status,
        if running {
            Role::Positive
        } else {
            Role::Warning
        },
    );
    let single_pass = matches!(lab.world, World::Fallback(_));
    if let World::Fallback(sim) = &lab.world {
        let clock = match sim.minutes() {
            0 => "day 0".to_owned(),
            m @ -90..=90 => format!("day 0 {m:+}m"),
            _ => format!("day {:.2}", sim.day()),
        };
        progress
            .spans
            .push(t.span(format!(" · {clock}"), Role::Accent2));
    }
    let mut compact_title = None;
    if stage.perf {
        let title = if area.width >= 54 && room_for_name {
            format!("myr particles · {label}")
        } else {
            label.clone()
        };
        let right = if stage.compact {
            stage.meter.compact(
                t,
                area.width.saturating_sub(title.chars().count() as u16 + 1),
                stage.kitty,
                running,
            )
        } else if status == "Editing" {
            Line::default()
        } else if tools {
            t.line(instruction, Role::Accent2)
        } else {
            t.hint_line(&[("e", "edit run"), ("p", "fullscreen")])
        };
        let heading = if styled {
            t.try_app_heading(area.width, "myr particles", &label, &right)
        } else {
            None
        }
        .unwrap_or_else(|| split(t.line(title, Role::Strong), right, area.width));
        t.draw_header(frame, row(area, 0), &heading);
    } else {
        let room = usize::from(area.width).saturating_sub(progress.width() + 3);
        let title = if single_pass && label.chars().count() > room {
            let short = format!("{preset} · {}", s.tool.label());
            if short.chars().count() <= room {
                short
            } else {
                preset.to_owned()
            }
        } else {
            label
        };
        compact_title = Some(title);
    }
    let prefix_width = compact_title
        .as_ref()
        .map_or(0, |title| title.chars().count() + 3);
    let step = format!(" · step {}", lab.step);
    if !single_pass
        || prefix_width + progress.width() + step.chars().count() <= usize::from(area.width)
    {
        progress.spans.push(t.span(step, Role::Muted));
    }
    let count = match &lab.world {
        World::Fallback(sim) => {
            format!("gas {}/{}", count_label(sim.count()), count_label(s.count))
        }
        World::Tidal(sim) => {
            let gas = sim.streams.iter().map(|s| s.debris.len()).sum();
            format!("gas {}/{}", count_label(gas), count_label(sim.budget))
        }
        World::Planets(sim) => format!(
            "{} grains · planets {}",
            count_label(sim.dust.len()),
            sim.planets.len()
        ),
        _ => format!("{} {}", count_label(s.count), s.scene.noun()),
    };
    let seed = match stage.controls.seed_input() {
        Some(value) => format!("new seed {value}"),
        _ => format!("seed {}", s.seed),
    };
    let mut output = t.line(renderer(lab, stage), Role::Muted);
    let seed_first = stage.perf && !stage.compact && stage.controls.field == Field::Seed;
    let reserved = if seed_first { seed.len() + 3 } else { 0 };
    if prefix_width + output.width() + progress.width() + reserved >= usize::from(area.width) {
        output = t.line(format!("cap {} Hz", s.fps), Role::Muted);
    }
    let labels = if seed_first {
        [seed, count]
    } else {
        [count, seed]
    };
    let legend = ["blue dot = black hole", "red → white = denser gas"];
    let extra = legend.into_iter().filter(|_| single_pass);
    for label in labels.iter().map(String::as_str).chain(extra) {
        if prefix_width + progress.width() + 3 + label.chars().count() + output.width()
            < usize::from(area.width)
        {
            progress
                .spans
                .push(t.span(format!(" · {label}"), Role::Muted));
        }
    }
    if let Some(title) = compact_title {
        if styled {
            let mut summary = progress.clone();
            summary.spans.push(t.span(" · ", Role::Muted));
            summary.spans.extend(output.spans.iter().cloned());
            if let Some(heading) = t.try_app_heading(area.width, "myr particles", &title, &summary)
            {
                t.draw_header(frame, area, &heading);
                return;
            }
        }
        let mut left = t.line(title, Role::Strong);
        left.spans.push(t.span(" · ", Role::Muted));
        left.spans.extend(progress.spans);
        t.draw_header(frame, area, &split(left, output, area.width));
    } else {
        frame.render_widget(split(progress, output, area.width), row(area, 1));
    }
}

pub fn hints_for(
    stage: &Stage,
    actions: &mut ActionCatalog,
    context: Context,
    paused: bool,
    width: u16,
) -> Vec<Hint<'static>> {
    let pane = context.pane;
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
    if pane == EDIT {
        return stage.editor.fields.session.hints().to_vec();
    }
    if pane == GIF {
        let mut hints = stage.gif_dialog.fields.session.hints().to_vec();
        if context.mode == Mode::Normal {
            hints.push((Action::Custom("gifReset"), "defaults"));
        }
        return hints;
    }
    if context.mode == Mode::Insert {
        return vec![(Action::Accept, "set seed"), hints::CANCEL];
    }
    let narrow = width < 57;
    match pane {
        CONTROLS => vec![
            (Action::Insert, "type seed"),
            (Action::Down, "field"),
            (Action::Up, "field"),
            (Action::Left, "adjust"),
            (Action::Right, "adjust"),
            (
                Action::Accept,
                if actions.hint_key(Action::Insert).is_some() {
                    "edit"
                } else if width < 90 {
                    "pick"
                } else {
                    "choose"
                },
            ),
            (
                if actions.hint_key(Action::FocusLeft).is_some() {
                    Action::FocusLeft
                } else {
                    Action::Escape
                },
                "canvas",
            ),
            (Action::Custom("gif"), "GIF"),
            (Action::Custom("gifSettings"), "setup"),
            hints::HELP,
            hints::COMMANDS,
        ],
        CHOICES => vec![(Action::Accept, "select"), hints::FILTER, hints::CANCEL],
        _ => vec![
            if narrow {
                (Action::Custom("editRun"), "edit")
            } else {
                (Action::Custom("controls"), "controls")
            },
            (
                Action::Custom("pause"),
                if paused { "play" } else { "pause" },
            ),
            (Action::Yank, if narrow { "PNG" } else { "copy PNG" }),
            (Action::Custom("gif"), "GIF"),
            (Action::Custom("gifSettings"), "setup"),
            (Action::Custom("tool"), "tool"),
            (Action::Custom("merge"), "merge"),
            (Action::Custom("step"), "step"),
            (Action::Custom("restart"), "restart"),
            (Action::Custom("scene"), "scene"),
            (Action::Custom("perf"), "inspector"),
            hints::HELP,
            hints::COMMANDS,
            (Action::Custom("preset"), "preset"),
            (Action::Custom("tiles"), "uploads"),
            (Action::Custom("fps"), "cap"),
        ],
    }
}

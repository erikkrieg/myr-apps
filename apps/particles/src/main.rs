mod cli;
mod export;
mod galaxies;
mod inspector;
mod perf;
mod physarum;
mod preview;
mod raster;
mod scene;
mod space;
#[cfg(test)]
mod tests;
mod view;

use cli::{Options, Settings};
use export::GifSettings;
use galaxies::Encounter;
use myr::{
    choice::ChoiceResult,
    clipboard::Content,
    event::WidgetEvent,
    focus::{Mode, PaneId},
    keys::Action,
    layout::{Configuration, PaneControls, PaneWidgets, ScreenSession},
    render::{Frame, Rect, Size},
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    theme::Role,
};
use physarum::Colony;
use preview::{Preview, Response};
use scene::{Scene, Tool};
use space::{
    fallback::Fallback, flow::Flow, lensing::Sky, photons::PhotonLab, planets::Nursery,
    supernova::Supernova, tidal::Disruption,
};
use std::{
    error::Error,
    io,
    time::{Duration, Instant},
};
use view::{Gesture, Message, Panels, Stage};

#[derive(Clone)]
enum World {
    Colony(Colony),
    Encounter(Encounter),
    Tidal(Disruption),
    Fallback(Fallback),
    Lensing(Sky),
    Photons(PhotonLab),
    Flow(Flow),
    Supernova(Supernova),
    Planets(Nursery),
}

impl World {
    fn new(s: Settings) -> Self {
        match s.scene {
            Scene::Physarum(pattern) => Self::Colony(Colony::new(s.count, s.seed, pattern)),
            Scene::Galaxies { head_on } => {
                Self::Encounter(Encounter::new(s.count, s.seed, head_on))
            }
            Scene::Tidal { shower: true } => Self::Tidal(Disruption::new(s.count, s.seed)),
            Scene::Tidal { shower: false } => Self::Fallback(Fallback::new(s.count, s.seed)),
            Scene::Lensing { pair } => Self::Lensing(Sky::new(s.count, s.seed, pair)),
            Scene::Photons(pattern) => Self::Photons(PhotonLab::new(s.count, s.seed, pattern)),
            Scene::Supernova { bipolar } => {
                Self::Supernova(Supernova::new(s.count, s.seed, bipolar))
            }
            Scene::Planets { single } => Self::Planets(Nursery::new(s.count, s.seed, single)),
            Scene::Disk { companion } => {
                let mut flow = Flow::new(s.count, s.seed, None);
                if companion {
                    flow.companion(space::Vec3::xy(-3.6, 1.45));
                }
                Self::Flow(flow)
            }
            Scene::Binary { inspiral } => {
                let mut flow = Flow::new(s.count, s.seed, Some(s.binary));
                if inspiral {
                    flow.merge();
                }
                Self::Flow(flow)
            }
        }
    }
}

const HEAD_ON_REPLAY_AT: u64 = 560;

#[derive(Clone)]
struct Lab {
    settings: Settings,
    world: World,
    paused: bool,
    step: u64,
}

impl Lab {
    fn new(settings: Settings) -> Self {
        Self {
            settings,
            world: World::new(settings),
            paused: false,
            step: 0,
        }
    }

    fn restart(&mut self) {
        self.world = World::new(self.settings);
        self.step = 0;
    }

    fn advance(&mut self) {
        self.step += 1;
        let head_on = matches!(self.settings.scene, Scene::Galaxies { head_on: true });
        match &mut self.world {
            World::Colony(colony) => colony.step(),
            World::Encounter(_) if head_on && self.step >= HEAD_ON_REPLAY_AT => self.restart(),
            World::Encounter(sim) => sim.step(),
            World::Tidal(sim) => sim.step(self.step),
            World::Fallback(sim) => sim.step(),
            World::Lensing(sky) => sky.time += 1,
            World::Photons(sim) => sim.step(),
            World::Flow(sim) => sim.step(),
            World::Supernova(sim) => sim.step(),
            World::Planets(sim) => sim.step(),
        }
    }
    fn can_merge(&self) -> bool {
        matches!(self.settings.scene, Scene::Binary { .. })
            && matches!(&self.world, World::Flow(flow) if !flow.merging() && flow.since_merger.is_none())
    }

    fn interact(&mut self, event: Gesture) {
        use Gesture::*;
        use Tool::*;
        use space::Vec3;
        match (&mut self.world, self.settings.tool, event) {
            (World::Tidal(sim), Launch, Release(from, to)) => sim.launch(from, to - from),
            (World::Tidal(sim), Disturb, Press(at)) => sim.disturb(at, Vec3::ZERO),
            (World::Tidal(sim), Disturb, Move(prev, at)) => sim.disturb(at, at - prev),
            (World::Fallback(sim), Launch, Release(from, to)) => sim.launch(from, to - from),
            (World::Fallback(sim), Disturb, Press(at)) => sim.disturb(at, Vec3::ZERO),
            (World::Fallback(sim), Disturb, Move(prev, at)) => sim.disturb(at, at - prev),
            (World::Lensing(sky), Lens, Press(at)) => sky.place(at),
            (World::Lensing(sky), Lens, Move(_, at)) => sky.drag(at),
            (World::Lensing(sky), Source, Press(at) | Move(_, at)) => sky.set_source(at),
            (World::Lensing(sky), Remove, Press(at)) => sky.remove(at),
            (World::Lensing(sky), _, Scroll(at, grow)) => sky.resize(at, grow),
            (World::Photons(sim), Beam | Emitter, Press(_)) => sim.next_color(),
            (World::Photons(sim), Beam, Hold(from, to) | Release(from, to)) => {
                sim.fire(from, to - from, false)
            }
            (World::Photons(sim), Emitter, Release(from, to)) => sim.fire(from, to - from, true),
            (World::Flow(sim), Gas | Cluster, Press(at)) => {
                sim.inject(at, self.settings.tool == Cluster)
            }
            (World::Flow(sim), Disturb, Press(at)) => sim.disturb(at, Vec3::ZERO),
            (World::Flow(sim), Gas | Disturb, Move(prev, at)) => sim.disturb(at, at - prev),
            (World::Flow(sim), Companion, Press(at)) => sim.companion(at),
            (World::Flow(sim), Merge, Press(_)) => sim.merge(),
            (World::Planets(sim), Nucleus, Press(at)) => sim.plant(at),
            _ => {}
        }
    }
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    lab: Lab,
    stage: Stage,
    gif_settings: GifSettings,
    preview: Option<Preview>,
    last_canvas: Option<raster::Snapshot>,
    copied_until: Option<Instant>,
    next: Option<Instant>,
    pending: Option<Duration>,
    focused: bool,
    error: Option<String>,
}

impl App {
    fn new(options: Options) -> Result<Self, Box<dyn Error>> {
        let (ui, mut screens) = AppSession::start(
            view::definition()?,
            options.config.path,
            view::HELP,
            view::COMMANDS,
            view::setup,
        )?;
        screens.input.delegate_yank([view::SIM]);
        let settings = options.settings;
        let mut app = Self {
            stage: Stage::new(
                settings,
                ui.runtime.session().graphics().is_enabled(),
                options.frames,
            ),
            ui,
            screens,
            lab: Lab::new(settings),
            gif_settings: GifSettings::default(),
            preview: None,
            focused: true,
            last_canvas: None,
            copied_until: None,
            next: None,
            pending: None,
            error: None,
        };
        if options.frame_marker {
            if !app.stage.kitty {
                return Err("--frame-marker requires Kitty graphics".into());
            }
            app.stage.frame_marker = Some(0);
        }
        app.stage.perf = app.screens.screen.name() != "fullscreen";
        if !options.perf && app.stage.perf {
            app.show_inspector(false)?;
        }
        app.apply_initial_config()?;
        Ok(app)
    }

    fn period(&self) -> Duration {
        Duration::from_secs_f64(1. / self.lab.settings.fps as f64)
    }

    fn next_step(&self) -> Option<Instant> {
        // Hold at most one unsent update while the background writer is busy.
        self.next.filter(|_| {
            self.pending.is_none()
                && self.focused
                && !self.lab.paused
                && self.stage.meter.can_step()
        })
    }

    fn yank_canvas(&mut self) -> io::Result<()> {
        let png = self
            .last_canvas
            .as_ref()
            .ok_or_else(|| io::Error::other("No canvas frame to copy yet."))?
            .png()?;
        self.screens
            .input
            .clipboard()
            .write(view::SIM, Content::Png(png), Some(Vec::new()))?;
        self.copied_until = Some(Instant::now() + Duration::from_secs(2));
        Ok(())
    }

    fn preview_gif(&mut self) -> io::Result<()> {
        if self.stage.area.is_empty() {
            return Err(io::Error::other("No canvas to export yet"));
        }
        let canvas = self.stage.gif_canvas(self.lab.settings.width);
        self.preview = Some(Preview::start(
            &self.lab,
            self.stage.orbit,
            canvas,
            self.gif_settings,
        )?);
        self.stage.drag = None;
        self.next = None;
        self.pending = None;
        self.stage.meter.reset_window();
        // Myr otherwise handles an unclaimed 'y' as a pane copy, even inside the path editor.
        self.screens
            .input
            .delegate_yank([view::SIM, view::CONTROLS]);
        Ok(())
    }

    fn close_preview(&mut self) {
        self.preview = None;
        self.screens.input.delegate_yank([view::SIM]);
    }

    fn advance(&mut self) {
        let start = Instant::now();
        if self.lab.settings.tool == Tool::Beam
            && self.lab.step.is_multiple_of(4)
            && let Some((from, to)) = self.stage.drag_points(&self.lab.world)
        {
            self.lab.interact(Gesture::Hold(from, to));
        }
        self.lab.advance();
        self.pending = Some(start.elapsed());
        if let Some(id) = &mut self.stage.frame_marker {
            *id = id.wrapping_add(1);
        }
    }

    fn show_inspector(&mut self, visible: bool) -> Result<(), String> {
        let name = if visible { "lab" } else { "fullscreen" };
        let screen = self
            .ui
            .runtime
            .configuration()
            .screen(name)
            .ok_or_else(|| format!("Missing screen {name}"))?;
        let setup = view::setup(screen, self.ui.runtime.path().is_some())?;
        let mut next = ScreenSession::standalone(screen, setup)?;
        next.input.delegate_yank([view::SIM]);
        self.ui
            .configure_widgets(
                &next.screen,
                Panels {
                    lab: &self.lab,
                    stage: &mut self.stage,
                },
            )
            .map_err(|e| e.to_string())?;
        self.ui.host.close(&mut self.screens.focus);
        self.screens = next;
        self.stage.perf = visible;
        self.stage.drag = None;
        self.stage.meter.reset_window();
        Ok(())
    }

    fn apply(&mut self, new: Settings, replay: bool) {
        let old = self.lab.settings;
        if !replay && old == new {
            return;
        }
        self.lab.settings = new;
        let reset_camera = replay || old.scene != new.scene || old.count != new.count;
        if reset_camera {
            self.stage.orbit = raster::Orbit::for_scene(new.scene);
        }
        if reset_camera || old.seed != new.seed {
            self.lab.restart();
            self.stage.drag = None;
            self.pending = None;
        } else if old.binary != new.binary
            && matches!(new.scene, Scene::Binary { .. })
            && let World::Flow(sim) = &mut self.lab.world
        {
            sim.change_orbit(new.binary);
        }
        if old.tool != new.tool {
            self.stage.drag = None;
        }
        self.next = None;
        self.stage.meter.reset_window();
    }

    fn controls_pane(&self) -> PaneId {
        if self.stage.compact || !self.stage.perf {
            view::EDIT
        } else {
            view::CONTROLS
        }
    }

    fn control(&mut self, action: &str) {
        let mut s = self.lab.settings;
        match action {
            "gif" => {
                if let Err(error) = self.preview_gif() {
                    self.error = Some(error.to_string());
                }
            }
            "gifSettings" => self.focus_pane(view::GIF),
            "pause" => {
                self.lab.paused = !self.lab.paused;
                self.next = None;
                if !self.lab.paused {
                    self.stage.meter.reset_window();
                }
            }
            "step" => {
                self.lab.paused = true;
                self.advance();
            }
            "perf" => {
                if let Err(e) = self.show_inspector(!self.stage.perf) {
                    self.error = Some(e);
                }
            }
            "controls" => self.focus_pane(self.controls_pane()),
            "editRun" => self.focus_pane(view::EDIT),
            "restart" => self.apply(s, true),
            "merge" => {
                if let World::Flow(sim) = &mut self.lab.world {
                    sim.merge();
                }
            }
            _ => {
                match action {
                    "tiles" => s.tiles = !s.tiles,
                    "fps" => s = inspector::Field::Rate.adjust(s, true),
                    "larger" => s.width = (s.width * 2).min(cli::MAX_WIDTH),
                    "smaller" => s.width = (s.width / 2).max(cli::MIN_WIDTH),
                    "scene" => s = inspector::Field::Scene.adjust(s, true),
                    "tool" => s = inspector::Field::Tool.adjust(s, true),
                    "preset" => s = inspector::Field::Preset.adjust(s, true),
                    "more" => s.count = (s.count * 2).min(cli::MAX_COUNT),
                    "fewer" => s.count = (s.count / 2).max(cli::MIN_COUNT),
                    _ => return,
                }
                self.apply(s, false)
            }
        }
    }

    fn dismiss(&mut self) {
        if !self.ui.host.close(&mut self.screens.focus) {
            self.focus_pane(view::SIM);
        }
    }
}

impl Reloadable for App {
    fn reconfigure(&mut self, configuration: &Configuration) -> Result<(), String> {
        self.ui.reload_screen(
            &mut self.screens,
            configuration,
            view::setup,
            Panels {
                lab: &self.lab,
                stage: &mut self.stage,
            },
        )
    }
}

impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Message>> {
        self.ui.visit(
            &mut self.screens,
            "Particles",
            Panels {
                lab: &self.lab,
                stage: &mut self.stage,
            },
        )
    }

    fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        if action == Action::Yank && self.controls().active() == view::SIM {
            if let Err(error) = self.yank_canvas() {
                self.error = Some(match error.kind() {
                    io::ErrorKind::Unsupported => {
                        "PNG copy needs the local macOS clipboard.".into()
                    }
                    _ => error.to_string(),
                });
            }
            return true;
        }
        if action != Action::Custom("marker") {
            return false;
        }
        if self.stage.frame_marker.is_some() {
            self.stage.frame_marker = None;
        } else if self.stage.kitty {
            self.stage.frame_marker = Some(0);
        } else {
            self.error = Some("Frame markers require Kitty graphics".into());
        }
        self.stage.meter.reset_window();
        true
    }

    fn focus_pane(&mut self, mut id: PaneId) {
        if id == view::GIF && self.ui.host.floating() != Some(id) {
            self.stage.gif_dialog.open(self.gif_settings);
            self.next = None;
        }
        if id == view::CHOICES && self.stage.controls.field == inspector::Field::Seed {
            id = self.controls_pane();
            if id == view::EDIT {
                self.stage.editor.edit_seed();
            } else {
                self.stage.controls.edit_seed();
            }
        }
        if id == view::EDIT && self.ui.host.floating() != Some(id) {
            self.stage.draft = self.lab.settings;
            self.stage.editor.field = self.stage.controls.field;
        }
        if id == view::CHOICES && self.ui.host.floating() != Some(id) {
            self.stage.picker = self.stage.controls.field.picker(self.lab.settings);
        }
        let result = self.controls().open(id);
        if let Err(error) = result {
            self.error = Some(error);
        }
    }

    fn message(&mut self, message: Message) {
        match message {
            Message::Control(action) => self.control(action),
            Message::Choose => self.focus_pane(view::CHOICES),
            Message::Choice(ChoiceResult::Accept(index)) => {
                let values = self.stage.controls.field.values(self.lab.settings);
                self.dismiss();
                if let Some(&s) = values.get(index) {
                    self.apply(s, false);
                }
            }
            Message::Choice(ChoiceResult::None) => {}
            Message::Choice(ChoiceResult::Close) | Message::Cancel => self.dismiss(),
            Message::Draft(s) => self.stage.draft = s,
            Message::PreviewGif(settings) => {
                self.dismiss();
                self.gif_settings = settings;
                self.control("gif");
            }
            Message::InvalidSeed => {
                self.error = Some(format!("Seed must be from 0 to {}", u64::MAX));
            }
            Message::Apply(s) => {
                if self.ui.host.floating() == Some(view::EDIT) {
                    self.dismiss();
                }
                self.apply(s, false);
            }
            Message::Interact(event) => self.lab.interact(event),
            Message::Paint(x, y) => {
                if let World::Colony(colony) = &mut self.lab.world {
                    colony.paint(x, y)
                }
            }
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let kitty = self.ui.runtime.session().graphics().is_enabled();
        if self.stage.kitty != kitty {
            self.stage.kitty = kitty;
            self.stage.meter.reset_window();
        }
        self.stage.drawn = None;
        if let Some(preview) = &mut self.preview {
            let theme = self.ui.runtime.session().theme();
            preview.render(frame, &mut self.stage, theme, self.focused);
            return;
        }
        self.stage.area = Rect::default();
        let screen = self.prepare_screen(frame, if self.stage.perf { 2 } else { 1 }, None);
        self.stage.compact = !screen
            .panes
            .fixed_targets()
            .iter()
            .any(|t| t.id == view::PERFORMANCE);
        let mut actions = self.current_actions();
        let context = self.draw_widgets(frame, screen.panes);
        let visible = !self.stage.area.is_empty();
        let active = visible
            && matches!(context.pane, view::SIM | view::CONTROLS)
            && context.mode == Mode::Normal
            && self.focused;
        if !active {
            self.stage.drag = None;
        }
        if active && !self.lab.paused {
            let period = self.period();
            self.next.get_or_insert_with(|| Instant::now() + period);
        } else {
            if !active && self.next.is_some() {
                self.stage.meter.reset_window();
            }
            self.next = None;
        }
        let theme = self.theme();
        let status = if !self.focused {
            "Inactive"
        } else if context.mode == Mode::Insert
            || matches!(context.pane, view::EDIT | view::CHOICES | view::GIF)
        {
            "Editing"
        } else if self.lab.paused || !active {
            "Paused"
        } else {
            "Running"
        };
        view::heading(frame, screen.header, &self.lab, &self.stage, theme, status);
        let local = view::hints_for(&mut actions, context, self.lab.paused, screen.footer.width);
        let footer = if let Some(error) = &self.error {
            theme.line(error, Role::Negative)
        } else if self.copied_until.is_some() {
            theme.line("Copied canvas as PNG", Role::Positive)
        } else {
            let mode = if (context.pane == view::GIF
                || (context.pane == view::SIM && context.mode == Mode::Normal))
                && screen.footer.width < 57
            {
                context.mode.label()
            } else {
                self.screens.input.mode_label(context)
            };
            actions.hint_line(
                theme,
                screen.footer.width,
                mode,
                self.ui.standard_hints(context).unwrap_or(&local),
            )
        };
        frame.render_widget(footer, screen.footer);
        let step = self.pending.take().filter(|_| active);
        self.stage.meter.submit(step, self.stage.raster, kitty);
    }

    fn on_frame(&mut self, stats: terminal::FrameStats) {
        // Input can arrive while the next frame is still being written.
        self.last_canvas = self.stage.drawn.take();
        if self.stage.meter.presented(stats) {
            self.ui.finish();
        }
    }

    fn input_handled(&mut self) {
        self.error = None;
        self.copied_until = None;
    }

    fn on_input(&mut self, event: WidgetEvent) -> bool {
        if let Some(preview) = &mut self.preview {
            match preview.input(event) {
                Ok(Response::Ignored) => return false,
                Ok(Response::Redraw) => return true,
                Ok(Response::Close) => {}
                Err(error) => self.error = Some(error.to_string()),
            }
            self.close_preview();
            return true;
        }
        let now = Instant::now();
        let handled = self.widget_event(event);
        if handled && self.preview.is_none() {
            self.stage.meter.input(now);
        }
        handled
    }

    fn on_tick(&mut self, now: Instant) -> bool {
        if let Some(preview) = &mut self.preview {
            return preview.tick(now).unwrap_or_else(|error| {
                self.error = Some(error.to_string());
                self.close_preview();
                true
            });
        }
        let mut changed = self.poll_config();
        if self.copied_until.is_some_and(|until| now >= until) {
            self.copied_until = None;
            changed = true;
        }
        if let Some(due) = self.next_step()
            && now >= due
        {
            self.advance();
            self.next = Some((due + self.period()).max(now));
            true
        } else {
            changed
        }
    }

    fn wake_at(&self) -> Option<Instant> {
        if let Some(preview) = &self.preview {
            return preview.wake_at();
        }
        self.next_step().into_iter().chain(self.copied_until).min()
    }

    fn on_resize(&mut self, _: Size) {
        self.stage.drag = None;
        self.stage.ratio = None;
        self.stage.meter.reset_window();
    }

    fn on_terminal_focus(&mut self, focused: bool) -> bool {
        self.focused = focused;
        self.stage.drag = None;
        self.next = None;
        self.stage.meter.reset_window();
        true
    }

    fn use_background_output(&self) -> bool {
        true
    }

    fn tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Drag
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let Some(options) = cli::parse(std::env::args_os().skip(1))? else {
        return Ok(());
    };
    if let Some(clip) = options.clip {
        return clip.save(options.settings);
    }
    let mut app = App::new(options)?;
    terminal::run(&mut app)?;
    if let Some(report) = app.stage.meter.report() {
        let run = view::run_label(&app.lab, &app.stage);
        let inspector = if app.stage.perf { "on" } else { "off" };
        let marker = if app.stage.frame_marker.is_some() {
            " · frame marker"
        } else {
            ""
        };
        println!("{run} · inspector {inspector}{marker}\n{report}");
    }
    Ok(())
}

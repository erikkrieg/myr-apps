mod cli;
mod galaxies;
mod inspector;
mod perf;
mod physarum;
mod raster;
#[cfg(test)]
mod tests;
mod view;

use cli::{Options, Scene, Settings};
use galaxies::Encounter;
use myr::{
    choice::ChoiceResult,
    event::WidgetEvent,
    focus::{Mode, PaneId},
    keys::Action,
    layout::{Configuration, PaneControls, PaneWidgets, ScreenSession},
    render::{Frame, Rect, Size},
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    theme::Role,
};
use physarum::Colony;
use std::{
    error::Error,
    time::{Duration, Instant},
};
use view::{Message, Panels, Stage};

enum World {
    Colony(Colony),
    Encounter(Encounter),
}

impl World {
    fn new(s: Settings) -> Self {
        match s.scene {
            Scene::Physarum(pattern) => Self::Colony(Colony::new(s.count, s.seed, pattern)),
            Scene::Galaxies { head_on } => {
                Self::Encounter(Encounter::new(s.count, s.seed, head_on))
            }
        }
    }
}

const HEAD_ON_REPLAY_AT: u64 = 560;

struct Lab {
    settings: Settings,
    world: World,
    paused: bool,
    step: u64,
}

impl Lab {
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
        }
    }
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    lab: Lab,
    stage: Stage,
    next: Option<Instant>,
    pending: Option<Duration>,
    focused: bool,
    error: Option<String>,
}

impl App {
    fn new(options: Options) -> Result<Self, Box<dyn Error>> {
        let (ui, screens) = AppSession::start(
            view::definition()?,
            options.config.path,
            view::HELP,
            view::COMMANDS,
            view::setup,
        )?;
        let settings = options.settings;
        let mut app = Self {
            stage: Stage::new(
                settings,
                ui.runtime.session().graphics().is_enabled(),
                options.frames,
            ),
            ui,
            screens,
            lab: Lab {
                settings,
                world: World::new(settings),
                paused: false,
                step: 0,
            },
            focused: true,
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

    fn advance(&mut self) {
        let start = Instant::now();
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
        let next = ScreenSession::standalone(screen, setup)?;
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
            self.stage.orbit = raster::Orbit::default();
        }
        if reset_camera || old.seed != new.seed {
            self.lab.restart();
            self.stage.drag = None;
            self.pending = None;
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
            _ => {
                match action {
                    "tiles" => s.tiles = !s.tiles,
                    "fps" => s = inspector::Field::Rate.adjust(s, true),
                    "larger" => s.width = (s.width * 2).min(cli::MAX_WIDTH),
                    "smaller" => s.width = (s.width / 2).max(cli::MIN_WIDTH),
                    "scene" => s = inspector::Field::Scene.adjust(s, true),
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
            Message::InvalidSeed => {
                self.error = Some(format!("Seed must be from 0 to {}", u64::MAX));
            }
            Message::Apply(s) => {
                if self.ui.host.floating() == Some(view::EDIT) {
                    self.dismiss();
                }
                self.apply(s, false);
            }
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
        } else if context.mode == Mode::Insert || matches!(context.pane, view::EDIT | view::CHOICES)
        {
            "Editing"
        } else if self.lab.paused || !active {
            "Paused"
        } else {
            "Running"
        };
        view::heading(frame, screen.header, &self.lab, &self.stage, theme, status);
        let local = view::hints_for(&mut actions, context, self.lab.paused);
        let footer = if let Some(error) = &self.error {
            theme.line(error, Role::Negative)
        } else {
            actions.hint_line(
                theme,
                screen.footer.width,
                self.screens.input.mode_label(context),
                self.ui.standard_hints(context).unwrap_or(&local),
            )
        };
        frame.render_widget(footer, screen.footer);
        let step = self.pending.take().filter(|_| active);
        self.stage.meter.submit(step, self.stage.raster, kitty);
    }

    fn on_frame(&mut self, stats: terminal::FrameStats) {
        if self.stage.meter.presented(stats) {
            self.ui.finish();
        }
    }

    fn on_input(&mut self, event: WidgetEvent) -> bool {
        self.error = None;
        let now = Instant::now();
        let handled = self.widget_event(event);
        if handled {
            self.stage.meter.input(now);
        }
        handled
    }

    fn on_tick(&mut self, now: Instant) -> bool {
        let changed = self.poll_config();
        if let Some(due) = self.wake_at()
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
        // Hold at most one unsent update while the background writer is busy.
        self.next.filter(|_| {
            self.pending.is_none()
                && self.focused
                && !self.lab.paused
                && self.stage.meter.can_step()
        })
    }

    fn on_resize(&mut self, _: Size) {
        self.stage.ratio = None;
        self.stage.meter.reset_window();
    }

    fn on_terminal_focus(&mut self, focused: bool) -> bool {
        self.focused = focused;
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

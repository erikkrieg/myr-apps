mod cli;
mod galaxies;
mod perf;
mod physarum;
mod raster;
#[cfg(test)]
mod tests;
mod view;

use cli::{Options, Scene, Settings};
use galaxies::Encounter;
use myr::{
    actions::hints,
    event::WidgetEvent,
    focus::Mode,
    keys::Action,
    layout::{Configuration, PaneControls, PaneWidgets, ScreenSession},
    render::{Frame, Rect, Size},
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    theme::{Role, Theme},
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
        match &mut self.world {
            World::Colony(colony) => colony.step(),
            World::Encounter(_) if self.step >= galaxies::REPLAY_AT => self.restart(),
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
            stage: Stage {
                perf: options.perf,
                meter: perf::Meter::new(options.frames),
                kitty: ui.runtime.session().graphics().is_enabled(),
                ..Stage::default()
            },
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
    }

    fn control(&mut self, action: &str) {
        let settings = &mut self.lab.settings;
        match action {
            "pause" => self.lab.paused = !self.lab.paused,
            "step" => {
                self.lab.paused = true;
                self.advance();
                return;
            }
            "perf" => self.stage.perf = !self.stage.perf,
            "tiles" => settings.tiles = !settings.tiles,
            "fps" => {
                settings.fps = match settings.fps {
                    0..=14 => 15,
                    15..=29 => 30,
                    30..=59 => 60,
                    60..=119 => 120,
                    _ => 15,
                }
            }
            "larger" => settings.width = (settings.width * 2).min(cli::MAX_WIDTH),
            "smaller" => settings.width = (settings.width / 2).max(cli::MIN_WIDTH),
            "restart" | "scene" | "preset" | "more" | "fewer" => {
                match action {
                    "scene" => {
                        settings.scene = match settings.scene {
                            Scene::Galaxies { .. } => Scene::Physarum(physarum::Pattern::Veins),
                            Scene::Physarum(_) => Scene::Galaxies { head_on: false },
                        };
                    }
                    "preset" => {
                        settings.scene = match settings.scene {
                            Scene::Physarum(pattern) => Scene::Physarum(pattern.next()),
                            Scene::Galaxies { head_on } => Scene::Galaxies { head_on: !head_on },
                        }
                    }
                    "more" => settings.count = (settings.count * 2).min(cli::MAX_COUNT),
                    "fewer" => settings.count = (settings.count / 2).max(cli::MIN_COUNT),
                    _ => {}
                }
                self.lab.restart();
                self.stage.orbit = raster::Orbit::default();
                self.stage.drag = None;
                self.pending = None;
            }
            _ => return,
        }
        self.next = None;
        if !self.lab.paused || action != "pause" {
            self.stage.meter.reset_window();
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

    fn message(&mut self, message: Message) {
        match message {
            Message::Control(action) => self.control(action),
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
        let screen = self.prepare_screen(frame, 1, None);
        let actions = self.current_actions();
        let context = self.draw_widgets(frame, screen.panes);
        let visible = !self.stage.area.is_empty();
        let active =
            visible && context.pane == view::SIM && context.mode == Mode::Normal && self.focused;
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
        frame.render_widget(
            view::header(&self.lab, &self.stage, theme, screen.header.width),
            screen.header,
        );
        let local = [
            (Action::Custom("scene"), "scene"),
            (
                Action::Custom("pause"),
                if self.lab.paused { "play" } else { "pause" },
            ),
            (Action::Custom("perf"), "perf"),
            hints::HELP,
            (Action::Custom("preset"), "preset"),
            (Action::Custom("tiles"), "uploads"),
            (Action::Custom("more"), "more"),
            (Action::Custom("fewer"), "fewer"),
            (Action::Custom("larger"), "larger"),
            (Action::Custom("smaller"), "smaller"),
            (Action::Custom("fps"), "cap"),
            (Action::Custom("restart"), "replay"),
            hints::COMMANDS,
        ];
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
        let run = view::header(&app.lab, &app.stage, Theme::new(false), u16::MAX);
        let overlay = if app.stage.perf { "on" } else { "off" };
        println!("{run} · overlay {overlay}\n{report}");
    }
    Ok(())
}

mod actions;
mod config;
mod content;
mod diagnostics;
mod metrics;
mod routes;
mod views;

use config::Settings;
use diagnostics::Diagnostics;
use metrics::{Control, Model, Sampler};
use myr::{
    focus::{Context, PaneId},
    keys::Action,
    layout::{
        ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets, ScreenNavigation,
        ScreenSession,
    },
    render::{Alignment, Constraint, Frame, Layout, Line},
    screen::Router,
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    theme::{Role, Theme},
};
use routes::{Catalog, Page};
use std::{
    error::Error,
    path::PathBuf,
    time::{Duration, Instant},
};
use views::*;

enum WidgetMessage {
    Inspect(PaneId, String),
    Log(Action),
}
struct App {
    ui: AppSession,
    screens: ScreenSession,
    router: Router<Page, Option<PaneId>>,
    settings: Settings,
    utility_context: Option<(Context, Theme, &'static str, actions::RowState)>,
    hints: Vec<Line<'static>>,
    model: Model,
    views: Views,
    sampler: Option<Sampler>,
    paused: bool,
    demo: bool,
    diagnostics: Diagnostics,
}
impl App {
    fn new(demo: bool, path: Option<PathBuf>, live: bool) -> Result<Self, Box<dyn Error>> {
        let definition = config::definition()?;
        let runtime = if live {
            ConfigRuntime::watched(definition, path)?
        } else {
            ConfigRuntime::load(
                definition,
                path,
                None,
                std::env::var_os("NO_COLOR").is_none(),
            )?
        };
        let router = Router::new(Page::Monitor, &Catalog)?;
        let screens = ScreenSession::new(&router, runtime.configuration(), |_, screen| {
            actions::screen_setup(screen, runtime.path().is_some())
        })?;
        let ui = AppSession::new(runtime, HELP, COMMANDS, screens.focus.context().pane)?;
        let settings = Settings::from_config(ui.runtime.configuration())?;
        let mut model = Model::default();
        if demo {
            for i in 0..60 {
                model.accept(
                    metrics::synthetic(i, i as f64),
                    settings.history_seconds as f64,
                );
            }
        }
        let views = Views::new(&model.sample);
        let sampler = if live {
            Some(Sampler::spawn(
                demo,
                Duration::from_millis(settings.interval_ms),
            )?)
        } else {
            None
        };
        let mut app = Self {
            ui,
            screens,
            router,
            settings,
            utility_context: None,
            hints: Vec::new(),
            model,
            views,
            sampler,
            paused: false,
            demo,
            diagnostics: Diagnostics::default(),
        };
        app.apply_initial_config()?;
        if app
            .ui
            .runtime
            .configuration()
            .start_screen()
            .is_some_and(|screen| screen.name() == "processes")
        {
            app.navigate(ScreenNavigation::Goto(Page::Processes));
        } else {
            app.refresh_processes();
        }
        app.update_utilities();
        Ok(app)
    }
    fn context(&mut self) -> Context {
        self.controls().context()
    }
    fn update_utilities(&mut self) -> Context {
        let context = self.context();
        let theme = self.theme();
        let rows = actions::RowState::from_view(&self.views, context.pane);
        let source = (context, theme, self.screens.input.mode_label(context), rows);
        if self.utility_context == Some(source)
            || (self.ui.utilities.owns(context.pane) && self.utility_context.is_some())
        {
            return context;
        }
        let result = self.controls().refresh();
        match result {
            Ok(actions) => {
                self.utility_context = Some(source);
                self.hints = actions::hints(
                    context,
                    &actions,
                    theme,
                    self.views.show_history(context.pane),
                    rows,
                    self.ui.runtime.configuration().app().navigation_keys.value,
                );
            }
            Err(error) => self.diagnostics.record("help", error),
        }
        context
    }
    fn receive(&mut self, result: Result<metrics::Sample, String>) -> bool {
        match result {
            Ok(_) if self.paused => return false,
            Ok(sample) => {
                if self.views.sampling_failed {
                    self.diagnostics.dismiss(&["sampling"]);
                }
                self.views.sampling_failed = false;
                self.views.update(&self.model.sample, &sample);
                self.model
                    .accept(sample, self.settings.history_seconds as f64);
                self.refresh_processes();
            }
            Err(error) => {
                self.views.sampling_failed = true;
                self.diagnostics.record("sampling", error);
            }
        }
        true
    }
}

impl Reloadable for App {
    fn config_result(&mut self, result: Result<Configuration, myr::layout::Error>) {
        match result {
            Ok(config) => {
                let error = self.apply_config(config).err();
                self.diagnostics.result("config", error);
            }
            Err(error) => self.diagnostics.config_error(error),
        }
    }
    fn reconfigure(&mut self, configuration: &Configuration) -> Result<(), String> {
        let settings = Settings::from_config(configuration)?;

        self.ui.reload_screen(
            &mut self.screens,
            configuration,
            actions::screen_setup,
            content::Widgets {
                page: self.router.current().route(),
                logs: &mut self.diagnostics.pane,
                views: &mut self.views,
                model: &self.model,
                history_seconds: settings.history_seconds as f64,
            },
        )?;
        self.utility_context = None;
        self.refresh_processes();
        self.settings = settings;
        if let Some(sampler) = &self.sampler {
            sampler.send(Control::Interval(Duration::from_millis(
                settings.interval_ms,
            )));
        }
        Ok(())
    }
}

impl ConfiguredApplication for App {
    type Message = WidgetMessage;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui.visit(
            &mut self.screens,
            "Screen",
            content::Widgets {
                page: self.router.current().route(),
                logs: &mut self.diagnostics.pane,
                views: &mut self.views,
                model: &self.model,
                history_seconds: self.settings.history_seconds as f64,
            },
        )
    }

    fn set_error(&mut self, error: Option<String>) {
        self.diagnostics.result("input", error);
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        match action {
            Action::Custom("processes") => self.navigate(ScreenNavigation::Goto(Page::Processes)),
            Action::Accept => {
                let pane = self.controls().active();
                if !matches!(pane, CPU | MEMORY) {
                    return false;
                }
                self.navigate(ScreenNavigation::Goto(Page::Processes));
                self.views.rank_processes(pane);
            }
            Action::Escape | Action::Parent | Action::Back
                if self.ui.host.floating().is_none() && self.router.can_go_back() =>
            {
                self.navigate(ScreenNavigation::Back);
            }
            Action::Custom("pause") => {
                self.paused = !self.paused;
                if let Some(sampler) = &self.sampler {
                    sampler.send(Control::Pause(self.paused));
                }
            }

            Action::Custom("reloadConfig") => {
                self.ui.runtime.request_reload();
            }
            _ => return false,
        }
        true
    }

    fn input_handled(&mut self) {
        self.diagnostics.dismiss(&["input", "command"]);
    }

    fn message(&mut self, message: WidgetMessage) {
        match message {
            WidgetMessage::Inspect(pane, row) => self.inspect(pane, row),
            WidgetMessage::Log(action) => {
                self.action(action, 1);
            }
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let screen = self.prepare_screen(frame, 2, None);
        let theme = self.theme();
        let title = if self.demo {
            "myr monitor · demo"
        } else {
            "myr monitor"
        };
        let mut title = theme.line(title, Role::Strong);
        if self.router.current().route() != &Page::Monitor {
            let path = theme.span(format!("  ›  {}", self.router.title(&Catalog)), Role::Text);
            if title.width() + path.width() <= usize::from(screen.header.width) {
                title.spans.push(path);
            }
        }
        let s = &self.model.sample;
        let uptime = format!(
            "up {}d {:02}:{:02}",
            s.uptime / 86400,
            s.uptime / 3600 % 24,
            s.uptime / 60 % 60
        );
        let uptime_width = if title.width() + uptime.len() + 2 <= usize::from(screen.header.width) {
            uptime.len() as u16
        } else {
            0
        };
        let header = Layout::horizontal([Constraint::Min(0), Constraint::Length(uptime_width)])
            .split(screen.header);
        frame.render_widget(title, header[0]);
        frame.render_widget(
            theme.line(uptime, Role::Muted).alignment(Alignment::Right),
            header[1],
        );
        let context = self.update_utilities();
        self.draw_widgets(frame, screen.panes);
        let mode = self.screens.input.mode_label(context);
        let mut status = vec![
            theme.span(format!("{mode}  "), Role::Muted),
            theme.span(
                if self.views.sampling_failed {
                    "FAILED"
                } else if self.paused {
                    "PAUSED"
                } else if self.model.samples == 0 {
                    "SAMPLING"
                } else {
                    "LIVE"
                },
                if self.views.sampling_failed {
                    Role::Negative
                } else if self.paused {
                    Role::Warning
                } else {
                    Role::Positive
                },
            ),
        ];
        if let Some(table) = self.views.table(context.pane) {
            let rows = &table.session.picker.rows;
            if table.sort_is_open() {
                status.insert(2, theme.span(" · Sort", Role::Strong));
            } else if !rows.marked().is_empty() {
                let mut marks = format!(" · {} marked", rows.marked().len());
                let hidden = if table.session.picker.query.value().is_empty() {
                    0
                } else {
                    rows.hidden_marks()
                };
                if hidden > 0 {
                    marks.push_str(&format!(" ({hidden} hidden)"));
                }
                status.insert(2, theme.span(marks, Role::Strong));
            }
        }
        if let Some(error) = self.diagnostics.latest() {
            status.insert(2, theme.span(format!(" · {error}"), Role::Negative));
        } else if !self.ui.utilities.owns(context.pane) {
            let mut used = status.iter().map(|span| span.width()).sum::<usize>();
            let timing = theme.span(
                format!(
                    " · {:.1}s · {}s history",
                    self.settings.interval_ms as f64 / 1000.0,
                    self.settings.history_seconds
                ),
                Role::Muted,
            );
            if used + timing.width() + 26 <= usize::from(screen.footer.width) {
                used += timing.width();
                status.push(timing);
            }
            for hint in &self.hints {
                if used + hint.width() + 3 <= usize::from(screen.footer.width) {
                    status.push(theme.span(" · ", Role::Muted));
                    status.extend(hint.spans.iter().cloned());
                    used += hint.width() + 3;
                }
            }
        }
        frame.render_widget(Line::from(status), screen.footer);
    }
    fn on_tick(&mut self, _: Instant) -> bool {
        let mut changed = false;
        if let Some(sample) = self.sampler.as_ref().and_then(Sampler::take) {
            changed = self.receive(sample);
        }
        self.poll_config() | changed
    }
    fn on_editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        let error = self
            .ui
            .runtime
            .editor_finished(result)
            .err()
            .map(|e| e.to_string());
        self.diagnostics.result("config editor", error);
    }
    fn on_editor_notice(&mut self, message: &str) {
        self.diagnostics.record("config editor", message);
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.next_if(|arg| arg == "--export-catalog").is_some() {
        use std::io::Write;

        let path = args.next().ok_or("--export-catalog requires a path")?;
        if path.as_encoded_bytes().starts_with(b"-") || args.next().is_some() {
            return Err("Expected --export-catalog PATH alone".into());
        }
        let json = config::catalog()?.to_json()?;
        std::fs::File::create_new(path)?.write_all(json.as_bytes())?;
        return Ok(());
    }
    let mut demo = false;
    let mut config = ConfigArgs::new("myr-monitor");
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str().ok_or("Expected a UTF-8 option")? {
            "--demo" => demo = true,
            "--help" | "-h" => {
                println!(
                    "myr-monitor [--demo] [--config PATH | --no-config]\nmyr-monitor --export-catalog PATH (create a new file and exit)\n\nCPU, memory, disk and network monitor built with Myr.\nDefault: live read-only metrics; --demo uses synthetic data.\nUser configuration: $XDG_CONFIG_HOME/myr-monitor/ui.myr or ~/.config/myr-monitor/ui.myr\nPress ? for help; q quits."
                );
                return Ok(());
            }
            flag => return Err(format!("Unknown argument: {flag}").into()),
        }
    }
    let mut app = App::new(demo, config.path, true)?;
    terminal::run(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests;

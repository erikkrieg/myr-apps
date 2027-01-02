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
    actions::ActionCatalog,
    focus::{Context, Mode, PaneId},
    keys::Action,
    layout::{
        ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets, RoutedSession,
        ScreenNavigation, ScreenSession,
    },
    render::{Frame, Line, Span},
    screen::Router,
    terminal::{self, AppSession, Application, ConfiguredApplication},
    theme::{InterfaceStyle, Role},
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
    screens: RoutedSession<Page, ()>,
    settings: Settings,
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
        let mut router = Router::new(Page::Monitor, &Catalog)?;
        if runtime
            .configuration()
            .start_screen()
            .is_some_and(|screen| screen.name() == "processes")
        {
            router.visit(Page::Processes, &Catalog)?;
        }
        let (mut ui, screens) = AppSession::start_with_router(
            runtime,
            router,
            HELP,
            COMMANDS,
            |_, screen, has_path| actions::screen_setup(screen, has_path),
        )?;
        ui.set_pane_navigation(
            [CPU, MEMORY, NETWORK, DISKS, PROCESSES, DETAILS, LOGS],
            terminal::PaneNavigation::Restore,
        );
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
            settings,
            model,
            views,
            sampler,
            paused: false,
            demo,
            diagnostics: Diagnostics::default(),
        };
        app.refresh_processes();
        Ok(app)
    }
    #[cfg(test)]
    fn context(&mut self) -> Context {
        self.controls().context()
    }
    fn sampling_status(&self) -> Span<'static> {
        let (label, role) = if self.views.sampling_failed {
            ("FAILED", Role::Negative)
        } else if self.paused {
            ("PAUSED", Role::Warning)
        } else if self.model.samples == 0 {
            ("SAMPLING", Role::Positive)
        } else {
            ("LIVE", Role::Positive)
        };
        self.theme().span(label, role)
    }

    fn timing(&self) -> Span<'static> {
        self.theme().span(
            format!(
                " · {:.1}s · {}s history",
                self.settings.interval_ms as f64 / 1000.0,
                self.settings.history_seconds
            ),
            Role::Muted,
        )
    }

    fn footer(
        &self,
        context: Context,
        actions: &ActionCatalog,
        width: u16,
        sampling_in_header: bool,
    ) -> Line<'static> {
        let theme = self.theme();
        let mode = self.screens.input.mode_label(context);
        let mut status = Line::default();
        if !sampling_in_header {
            status.spans.push(self.sampling_status());
        }
        if let Some(error) = self.diagnostics.latest() {
            if !status.spans.is_empty() {
                status.spans.push(theme.span(" · ", Role::Muted));
            }
            status
                .spans
                .push(theme.span(error.to_owned(), Role::Negative));
            return actions.status_line(theme, width, mode, status, &[]);
        }
        if self.ui.utilities.owns(context.pane) {
            return actions.status_line(theme, width, mode, status, &[]);
        }
        if let Some(table) = self.views.table(context.pane) {
            let rows = table.rows();
            let label = if table.sort_is_open() {
                Some("Sort".to_owned())
            } else if !rows.marked().is_empty() {
                let mut marks = format!("{} marked", rows.marked().len());
                if !table.session.picker.query.value().is_empty() && rows.hidden_marks() > 0 {
                    marks.push_str(&format!(" ({} hidden)", rows.hidden_marks()));
                }
                Some(marks)
            } else {
                None
            };
            if let Some(label) = label {
                if !status.spans.is_empty() {
                    status.spans.push(theme.span(" · ", Role::Muted));
                }
                status.spans.push(theme.span(label, Role::Strong));
            }
        }
        if !sampling_in_header {
            let timing = self.timing();
            let used = mode.chars().count() + 2 + status.width();
            if used + timing.width() + 26 <= usize::from(width) {
                status.spans.push(timing);
            }
        }
        let mut hints = actions::hints(
            context,
            self.views.show_history(context.pane),
            actions::RowState::from_view(&self.views, context.pane),
            self.ui.runtime.configuration().app().navigation_keys.value,
        );
        if status.spans.is_empty()
            && context.mode == Mode::Normal
            && matches!(context.pane, CPU | MEMORY | DISKS | NETWORK)
        {
            hints.extend([
                (Action::FocusPane(CPU), "CPU"),
                (Action::FocusPane(MEMORY), "memory"),
                (Action::FocusPane(DISKS), "disks"),
                (Action::FocusPane(NETWORK), "network"),
            ]);
            return actions.pane_hint_line(theme, width, mode, context.pane, &hints);
        }
        actions.status_line(theme, width, mode, status, &hints)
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

impl ConfiguredApplication for App {
    type Message = WidgetMessage;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        (&mut self.ui, &mut self.screens)
    }

    fn prepare_config(
        &self,
        candidate: &Configuration,
    ) -> Result<impl FnOnce(&mut Self) + use<>, myr::layout::Error> {
        let settings = Settings::from_config(candidate)
            .map_err(|error| candidate.app().custom.values.error(error))?;
        Ok(move |app: &mut Self| {
            app.settings = settings;
            app.refresh_processes();
            if let Some(sampler) = &app.sampler {
                sampler.send(Control::Interval(Duration::from_millis(
                    settings.interval_ms,
                )));
            }
        })
    }

    fn on_config_error(&mut self, error: myr::layout::Error) {
        self.diagnostics.config_error(error);
    }

    fn on_config_applied(&mut self) {
        self.diagnostics.result("config", None);
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui
            .visit_controls(&mut self.screens, "Screen", |page, _| content::Widgets {
                page,
                logs: &mut self.diagnostics.pane,
                views: &mut self.views,
                model: &self.model,
                history_seconds: self.settings.history_seconds as f64,
            })
    }

    fn set_error(&mut self, error: Option<String>) {
        self.diagnostics.result("input", error);
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        match action {
            Action::Custom("processes") => self.navigate(ScreenNavigation::Goto(Page::Processes)),
            Action::Accept => {
                let pane = self.ui.active_pane(&self.screens);
                if !matches!(pane, CPU | MEMORY) {
                    return false;
                }
                self.navigate(ScreenNavigation::Goto(Page::Processes));
                self.views.rank_processes(pane);
            }
            Action::Escape | Action::Parent | Action::Back
                if self.ui.host.floating().is_none() && self.screens.router().can_go_back() =>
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
        let mut location = if self.demo {
            "demo".to_owned()
        } else {
            String::new()
        };
        if self.screens.current().route() != &Page::Monitor {
            if !location.is_empty() {
                location.push_str("  ›  ");
            }
            location.push_str(&self.screens.router().title(&Catalog));
        }
        let s = &self.model.sample;
        let uptime = format!(
            "up {}d {:02}:{:02}",
            s.uptime / 86400,
            s.uptime / 3600 % 24,
            s.uptime / 60 % 60
        );
        let width = frame.area().width;
        let theme = self.theme();
        let full = if theme.interface_style() == InterfaceStyle::Classic {
            None
        } else {
            let status = Line::from(vec![
                self.sampling_status(),
                self.timing(),
                theme.span(format!(" · {uptime}"), Role::Muted),
            ]);
            theme.try_app_heading(width, "myr monitor", &location, &status)
        };
        let sampling_in_header = full.is_some();
        let heading =
            full.unwrap_or_else(|| theme.app_heading(width, "myr monitor", &location, &uptime));
        self.draw_screen(
            frame,
            &[heading, Line::default()],
            |app, context, actions, width| app.footer(context, actions, width, sampling_in_header),
        );
    }
    fn on_tick(&mut self, _: Instant) -> bool {
        self.sampler
            .as_ref()
            .and_then(Sampler::take)
            .is_some_and(|sample| self.receive(sample))
    }
    fn on_config_editor_finished(&mut self, result: Result<bool, myr::layout::Error>) {
        self.diagnostics
            .result("config editor", result.err().map(|error| error.to_string()));
    }
    fn on_editor_notice(&mut self, message: &str) {
        self.diagnostics.record("config editor", message);
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if ConfigArgs::tools(&mut args, "Myr Monitor", config::definition)? {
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
                    "myr-monitor [--demo] [--config PATH | --no-config]\n\
                     CPU, memory, disk and network monitor built with Myr.\nDefault: live read-only metrics; --demo uses synthetic data.\nUser configuration: $XDG_CONFIG_HOME/myr-monitor/ui.myr or ~/.config/myr-monitor/ui.myr\nPress ? for help; q quits."
                );
                println!("\n{}", ConfigArgs::tools_help(env!("CARGO_PKG_NAME")));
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

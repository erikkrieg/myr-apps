mod actions;
mod config;
mod content;
mod diagnostics;
mod metrics;
mod views;

use config::Settings;
use diagnostics::Diagnostics;
use metrics::{Control, Model, Sampler};
use myr::{
    actions::ActionCatalog,
    focus::{Context, Focus},
    interaction::InputDispatcher,
    keys::Action,
    layout::{
        ConfigRuntime, Configuration, PaneControls, PaneWidgets, ResolvedScreen, WatchOptions,
    },
    pane::{Pane, PaneRender},
    render::{Constraint, Frame, Layout, Line, Paragraph, Wrap},
    terminal::{self, AppSession, Application, ConfiguredApplication},
    theme::{Role, Theme},
};
use std::{
    error::Error,
    path::PathBuf,
    time::{Duration, Instant},
};
use views::*;

enum WidgetMessage {
    Selection,
    Log(Action),
}
struct App {
    ui: AppSession,
    screen: ResolvedScreen,
    settings: Settings,
    focus: Focus,
    input: InputDispatcher,
    actions: ActionCatalog,
    utility_context: Option<(Context, Theme, &'static str)>,
    hint: Option<String>,
    model: Model,
    views: Views,
    sampler: Option<Sampler>,
    paused: bool,
    demo: bool,
    diagnostics: Diagnostics,
}
impl App {
    fn new(demo: bool, path: Option<PathBuf>, live: bool) -> Result<Self, Box<dyn Error>> {
        let mut runtime = ConfigRuntime::load(
            config::definition()?,
            path.clone(),
            live.then_some(WatchOptions {
                allow_initial_missing: true,
                ..Default::default()
            }),
            std::env::var_os("NO_COLOR").is_none(),
        )?;
        let mut diagnostics = Diagnostics::default();
        if let Some(error) = runtime.take_error() {
            diagnostics.config_error(error);
        }
        let configuration = runtime.configuration();
        let screen = configuration
            .start_screen()
            .ok_or("Missing start screen")?
            .clone();
        let settings = *configuration.app().custom.get::<Settings>().unwrap();
        let targets = screen.layout().panes();
        let origin = targets
            .iter()
            .find(|target| target.focusable)
            .ok_or("Monitor needs a focusable pane")?
            .id;
        let focus = Focus::new(targets, origin)?;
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
        let actions = actions::catalog(path.is_some(), &screen);
        let keymap = actions::keymap(&actions, &screen)?;
        let sampler = if live {
            Some(Sampler::spawn(
                demo,
                Duration::from_millis(settings.interval_ms),
            )?)
        } else {
            None
        };
        let mut app = Self {
            ui: AppSession::new(runtime, HELP, COMMANDS, origin)?,
            screen,
            settings,
            focus,
            input: InputDispatcher::new(keymap),
            actions,
            utility_context: None,
            hint: None,
            model,
            views,
            sampler,
            paused: false,
            demo,
            diagnostics,
        };
        content::Widgets {
            logs: &mut app.diagnostics.pane,
            views: &mut app.views,
            model: &app.model,
            history_seconds: app.settings.history_seconds as f64,
        }
        .configure(&app.screen, &mut app.ui.utilities)?;
        app.update_utilities();
        Ok(app)
    }
    fn context(&mut self) -> Context {
        self.controls().context()
    }
    fn update_utilities(&mut self) -> Context {
        let context = self.context();
        let theme = self.theme();
        let source = (context, theme, self.input.mode_label(context));
        if self.utility_context == Some(source)
            || (self.ui.utilities.owns(context.pane) && self.utility_context.is_some())
        {
            return context;
        }
        let result = self.controls().refresh();
        match result {
            Ok(actions) => {
                self.utility_context = Some(source);
                self.hint = actions::hint(context, &actions);
            }
            Err(error) => self.diagnostics.record("help", error),
        }
        context
    }
    fn config_result(&mut self, result: Result<Configuration, myr::layout::Error>) {
        match result {
            Ok(config) => {
                let error = self.apply_config(config).err();
                self.diagnostics.result("config", error);
            }
            Err(error) => self.diagnostics.config_error(error),
        }
    }
    fn apply_config(&mut self, configuration: Configuration) -> Result<(), String> {
        let screen = configuration
            .screen(self.screen.name())
            .ok_or("The active monitor screen cannot be removed while running")?
            .clone();
        let settings = *configuration
            .app()
            .custom
            .get::<Settings>()
            .ok_or("Missing monitor settings")?;
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        let actions = actions::catalog(self.ui.runtime.path().is_some(), &screen);
        let keymap = actions::keymap(&actions, &screen)?;
        content::Widgets {
            logs: &mut self.diagnostics.pane,
            views: &mut self.views,
            model: &self.model,
            history_seconds: settings.history_seconds as f64,
        }
        .configure(&screen, &mut self.ui.utilities)
        .map_err(|e| e.to_string())?;
        self.focus = focus;
        self.actions = actions;
        self.utility_context = None;
        self.input.set_keymap(keymap);
        self.screen = screen;
        self.settings = settings;
        if let Some(sampler) = &self.sampler {
            sampler.send(Control::Interval(Duration::from_millis(
                settings.interval_ms,
            )));
        }
        self.ui.runtime.publish(configuration);
        self.input.reset();
        Ok(())
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        if let Some(result) = render.draw_builtin(
            frame,
            settings,
            self.ui.runtime.session_mut(),
            Some(&mut self.ui.utilities),
        ) {
            if let Err(error) = result {
                self.diagnostics.record("help", error.to_string());
            }
            return;
        }
        let area = presentation.area;
        let theme = presentation.theme;
        if id == LOGS {
            if let Err(error) = self.diagnostics.pane.draw(frame, settings, presentation) {
                self.diagnostics.record("logs", error.to_string());
            }
            return;
        }
        let mut pane = Pane::from_definition(PANES.get(id))
            .with_title(settings.title.value.as_str())
            .focused(presentation.focused)
            .active(presentation.active);
        if !settings.border.value {
            pane = pane.borderless();
        }
        pane.with_widget(MetricWidget {
            id,
            model: &self.model,
            views: &mut self.views,
            history_seconds: self.settings.history_seconds as f64,
        })
        .draw(frame, area, theme);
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

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui.controls(
            &self.screen,
            &mut self.focus,
            &mut self.input,
            &self.actions,
            "Screen",
            content::Widgets {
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
        if let WidgetMessage::Log(action) = message {
            self.action(action, 1);
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let rows = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);
        let title = if self.demo {
            "myr monitor · demo"
        } else {
            "myr monitor"
        };
        let s = &self.model.sample;
        let uptime = format!(
            "up {}d {:02}:{:02}",
            s.uptime / 86400,
            s.uptime / 3600 % 24,
            s.uptime / 60 % 60
        );
        let header =
            Layout::horizontal([Constraint::Min(0), Constraint::Length(20)]).split(rows[0]);
        frame.render_widget(
            Paragraph::new(self.ui.runtime.session().theme().line(title, Role::Strong)),
            header[0],
        );
        frame.render_widget(
            Paragraph::new(self.ui.runtime.session().theme().line(uptime, Role::Muted))
                .alignment(myr::render::Alignment::Right),
            header[1],
        );
        let panes = self
            .ui
            .host
            .prepare(&self.screen, self.ui.size(), rows[1], &mut self.focus);
        let context = self.update_utilities();
        if let Some(error) = panes.error() {
            frame.render_widget(
                Paragraph::new(error.to_string()).wrap(Wrap { trim: true }),
                rows[1],
            );
        }
        let entered = context.mode != myr::focus::Mode::Pane;
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane)
        });
        let mode = self.input.mode_label(context);
        let mut status = vec![
            self.ui
                .runtime
                .session()
                .theme()
                .span(format!("{mode}  "), Role::Muted),
            self.ui.runtime.session().theme().span(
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
            self.ui.runtime.session().theme().span(
                format!(
                    " · {:.1}s · {}s history",
                    self.settings.interval_ms as f64 / 1000.0,
                    self.settings.history_seconds
                ),
                Role::Muted,
            ),
        ];
        if let Some(table) = self.views.table(context.pane) {
            let rows = &table.session.picker.rows;
            if table.sort_is_open() {
                status.insert(2, self.theme().span(" · Sort", Role::Strong));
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
                status.insert(2, self.theme().span(marks, Role::Strong));
            }
        }
        if let Some(error) = self.diagnostics.latest() {
            status.insert(2, self.theme().span(format!(" · {error}"), Role::Negative));
        } else if !self.ui.utilities.owns(context.pane)
            && let Some(hint) = &self.hint
            && status.iter().map(|span| span.width()).sum::<usize>() + hint.chars().count() + 3
                <= usize::from(rows[2].width)
        {
            status.push(self.theme().span(format!(" · {hint}"), Role::Muted));
        }
        frame.render_widget(Paragraph::new(Line::from(status)), rows[2]);
    }
    fn on_tick(&mut self, _: Instant) -> bool {
        let mut changed = false;
        if let Some(sample) = self.sampler.as_ref().and_then(Sampler::take) {
            changed = self.receive(sample);
        }
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.ui.runtime.poll(ready) {
            self.config_result(result);
            changed = true;
        }
        changed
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
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myr-monitor/ui.myr"));
    while let Some(arg) = args.next() {
        match arg.to_str().ok_or("Expected a UTF-8 option")? {
            "--demo" => demo = true,
            "--config" => {
                config = Some(PathBuf::from(
                    args.next().ok_or("--config requires a path")?,
                ))
            }
            "--no-config" => config = None,
            "--help" | "-h" => {
                println!(
                    "myr-monitor [--demo] [--config PATH | --no-config]\nmyr-monitor --export-catalog PATH (create a new file and exit)\n\nCPU, memory, disk and network monitor built with Myr.\nDefault: live read-only metrics; --demo uses synthetic data.\nUser configuration: $XDG_CONFIG_HOME/myr-monitor/ui.myr or ~/.config/myr-monitor/ui.myr\nPress ? for help; q quits."
                );
                return Ok(());
            }
            flag => return Err(format!("Unknown argument: {flag}").into()),
        }
    }
    let mut app = App::new(demo, config, true)?;
    terminal::run(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests;

mod actions;
mod config;
mod content;
mod diagnostics;
mod metrics;
mod views;

use config::Settings;
use diagnostics::Diagnostics;
use metrics::{Control, Model, Sampler};
use myr::crossterm::event::{Event, KeyEventKind};
use myr::ratatui::{
    Frame,
    layout::{Constraint, Layout, Size},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use myr::{
    actions::ActionCatalog,
    focus::{Context, Focus, PaneId},
    interaction::{InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes},
    keys::Action,
    layout::{ConfigRuntime, ConfigView, Configuration, ResolvedScreen, WatchOptions},
    pane::{Pane, PaneHost, PaneRender},
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::Event as WidgetEvent,
};
use std::{
    error::Error,
    path::PathBuf,
    time::{Duration, Instant},
};
use views::*;

enum WidgetMessage {
    Utility(UtilityMessage),
    Selection,
    Log(Action),
}
struct App {
    configuration: ConfigRuntime,
    screen: ResolvedScreen,
    settings: Settings,
    focus: Focus,
    access: PaneHost<()>,
    input: InputDispatcher,
    actions: ActionCatalog,
    utility_context: Option<(Context, Theme, &'static str)>,
    hint: Option<String>,
    model: Model,
    views: Views,
    utilities: UtilityPanes,
    sampler: Option<Sampler>,
    paused: bool,
    demo: bool,
    diagnostics: Diagnostics,
    terminal_size: Size,
    quit: bool,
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
        let theme = configuration.theme(std::env::var_os("NO_COLOR").is_none());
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
            configuration: runtime,
            screen,
            settings,
            focus,
            access: PaneHost::default(),
            input: InputDispatcher::new(keymap),
            actions,
            utility_context: None,
            hint: None,
            model,
            views,
            utilities: UtilityPanes::new(HELP, COMMANDS, origin, theme)?,
            sampler,
            paused: false,
            demo,
            diagnostics,
            terminal_size: Size::default(),
            quit: false,
        };
        content::configure(
            &app.screen,
            &mut app.utilities,
            &mut app.diagnostics.pane,
            &mut app.views,
            &app.model,
            app.settings.history_seconds as f64,
        )?;
        app.update_utilities();
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.access.focus(&self.focus).context().pane
    }
    fn context(&mut self) -> Context {
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.access, &mut self.focus)
            .context(|id| {
                content::select(
                    id,
                    &mut self.utilities,
                    &mut self.diagnostics.pane,
                    &mut self.views,
                    &self.model,
                    self.settings.history_seconds as f64,
                )
            })
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let mut actions = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.access, &mut self.focus)
            .active(|id| {
                content::select(
                    id,
                    &mut self.utilities,
                    &mut self.diagnostics.pane,
                    &mut self.views,
                    &self.model,
                    self.settings.history_seconds as f64,
                )
            })
            .expect("Valid monitor bindings")
            .actions(&self.actions);
        if matches!(self.active(), CPU | MEMORY | DISKS | NETWORK) {
            actions
                .entries
                .retain(|entry| !matches!(entry.action, Action::Left | Action::Right));
        }
        self.configuration.session().actions(actions)
    }
    fn update_utilities(&mut self) -> Context {
        let context = self.context();
        let theme = self.theme();
        let source = (context, theme, self.input.mode_label(context));
        if self.utility_context == Some(source)
            || (self.utilities.owns(context.pane) && self.utility_context.is_some())
        {
            return context;
        }
        let actions = self.current_actions();
        if let Err(error) = self.utilities.refresh(
            context.pane,
            &actions,
            ["Focused pane", "Screen", "Application"],
            theme,
        ) {
            self.diagnostics.record("help", error);
        } else {
            self.utility_context = Some(source);
            self.hint = actions::hint(context, &actions);
        }
        context
    }
    fn focus_pane(&mut self, id: PaneId) {
        self.update_utilities();
        self.access.open(
            id,
            self.screen.layout(),
            self.terminal_size,
            &mut self.focus,
        );
        self.input.reset();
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
        let actions = actions::catalog(self.configuration.path().is_some(), &screen);
        let keymap = actions::keymap(&actions, &screen)?;
        content::configure(
            &screen,
            &mut self.utilities,
            &mut self.diagnostics.pane,
            &mut self.views,
            &self.model,
            settings.history_seconds as f64,
        )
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
        self.configuration.publish(configuration);
        self.input.reset();
        Ok(())
    }
    fn action(&mut self, action: Action) {
        if self.configuration.session_mut().action(action)
            || self.access.navigate(&mut self.focus, action)
        {
            return;
        }
        match action {
            Action::Custom("quit") => self.quit = true,
            Action::Custom("pause") => {
                self.paused = !self.paused;
                if let Some(sampler) = &self.sampler {
                    sampler.send(Control::Pause(self.paused));
                }
            }
            Action::FocusPane(id) => self.focus_pane(id),
            Action::Help => self.focus_pane(HELP),
            Action::Commands => self.focus_pane(COMMANDS),
            Action::Custom("reloadConfig") => {
                self.configuration.request_reload();
            }
            Action::Custom(command)
                if command == "discardConfig" || command.starts_with("edit") =>
            {
                let pane = self.active();
                let error = self
                    .configuration
                    .edit_command(command, self.screen.name(), pane.0)
                    .err()
                    .map(|e| e.to_string());
                self.diagnostics.result("config editor", error);
            }
            _ => (),
        }
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        if let Some(result) = render.draw_builtin(
            frame,
            settings,
            self.configuration.session_mut(),
            Some(&mut self.utilities),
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
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let result = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.access, &mut self.focus)
            .event(event, Instant::now(), |id| {
                content::select(
                    id,
                    &mut self.utilities,
                    &mut self.diagnostics.pane,
                    &mut self.views,
                    &self.model,
                    self.settings.history_seconds as f64,
                )
            });
        if !matches!(result, Err(_) | Ok(InputResult::Ignored)) {
            self.diagnostics.dismiss(&["input", "command"]);
        }
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled | InputResult::Message(WidgetMessage::Selection)) => (),
            Ok(InputResult::Message(WidgetMessage::Utility(result))) => self.utility_result(result),
            Ok(InputResult::Message(WidgetMessage::Log(action))) => self.action(action),
            Ok(InputResult::Action(action, _)) => self.action(action),
            Ok(InputResult::Focus(id, mouse)) => {
                self.focus_pane(id);
                self.widget_event(WidgetEvent::Mouse(mouse));
            }
            Err(error) => self.diagnostics.record("input", error),
        }
        true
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
    fn utility_result(&mut self, message: UtilityMessage) {
        let intent = match self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.access, &mut self.focus)
            .complete_utility(
                &mut self.utilities,
                message,
                self.screen.layout(),
                self.terminal_size,
            ) {
            Ok(intent) => intent,
            Err(error) => {
                self.diagnostics.record("command", error);
                return;
            }
        };
        match intent {
            Some(UtilityIntent::Action(action) | UtilityIntent::Invocation(action, _)) => {
                self.widget_event(WidgetEvent::Action(action, 1));
            }
            None => (),
        }
    }
}

impl Application for App {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: self.configuration.session_mut(),
            screen: &self.screen,
            host: &mut self.access,
            focus: &mut self.focus,
            terminal: self.terminal_size,
            input: &mut self.input,
        })
    }
    fn action(&mut self, action: Action, _: usize) -> bool {
        App::action(self, action);
        true
    }
    fn theme(&self) -> Theme {
        self.configuration.session().theme()
    }
    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        self.terminal_size = area.as_size();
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
            Paragraph::new(
                self.configuration
                    .session()
                    .theme()
                    .line(title, Role::Strong),
            ),
            header[0],
        );
        frame.render_widget(
            Paragraph::new(
                self.configuration
                    .session()
                    .theme()
                    .line(uptime, Role::Muted),
            )
            .alignment(myr::ratatui::layout::Alignment::Right),
            header[1],
        );
        let panes = self
            .access
            .prepare(&self.screen, self.terminal_size, rows[1], &mut self.focus);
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
            self.configuration
                .session()
                .theme()
                .span(format!("{mode}  "), Role::Muted),
            self.configuration.session().theme().span(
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
            self.configuration.session().theme().span(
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
        } else if !self.utilities.owns(context.pane)
            && let Some(hint) = &self.hint
            && status.iter().map(|span| span.width()).sum::<usize>() + hint.chars().count() + 3
                <= usize::from(rows[2].width)
        {
            status.push(self.theme().span(format!(" · {hint}"), Role::Muted));
        }
        frame.render_widget(Paragraph::new(Line::from(status)), rows[2]);
    }
    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(key),
            Event::Paste(text) => WidgetEvent::Paste(text),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            Event::Resize(_, _) => return true,
            _ => return false,
        };
        self.widget_event(event)
    }
    fn tick(&mut self, _: Instant) -> bool {
        let mut changed = false;
        if let Some(sample) = self.sampler.as_ref().and_then(Sampler::take) {
            changed = self.receive(sample);
        }
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.configuration.poll(ready) {
            self.config_result(result);
            changed = true;
        }
        changed
    }
    fn finished(&self) -> bool {
        self.quit
    }
    fn capture_mouse(&self) -> bool {
        true
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.configuration.take_editor_request()
    }
    fn editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        let error = self
            .configuration
            .editor_finished(result)
            .err()
            .map(|e| e.to_string());
        self.diagnostics.result("config editor", error);
    }
    fn editor_notice(&mut self, message: &str) {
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

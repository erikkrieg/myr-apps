mod actions;
mod config;
mod content;
mod metrics;
mod views;

use config::Settings;
use content::Content;
use metrics::{Control, Model, Sampler};
use myr::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use myr::ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect, Size},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use myr::{
    Widget,
    actions::ActionCatalog,
    choice::{ChoiceDialog, ChoiceResult},
    commands::Commands,
    focus::{Context, Focus, PaneId},
    help::{Help, HelpPane},
    interaction::{CommandDialog, CommandResult, InputDispatcher, InputResult},
    keys::Action,
    layout::{
        self, ApplicationDefinition, ConfigEditor, ConfigWatcher, Configuration, EditScope,
        Overrides, ResolvedScreen, WatchOptions,
    },
    pane::{self, Pane, PaneHost, Placement, Presentation},
    terminal::{self, Application},
    theme::{Role, Theme, ThemePicker, ThemeSelection},
    widget::Event as WidgetEvent,
};
use std::{
    error::Error,
    path::PathBuf,
    time::{Duration, Instant},
};
use views::*;

enum Overlay {
    Themes(Box<ThemePicker>),
    Panes(Box<ChoiceDialog<PaneId>>),
    Error,
}
enum WidgetMessage {
    Command(CommandResult<()>),
    Action(Action),
    Selection,
}
struct App {
    definition: ApplicationDefinition,
    configuration: Configuration,
    theme_name: String,
    screen: ResolvedScreen,
    settings: Settings,
    focus: Focus,
    access: PaneHost<()>,
    input: InputDispatcher,
    actions: ActionCatalog,
    model: Model,
    views: Views,
    help: HelpPane,
    commands: CommandDialog,
    command_origin: PaneId,
    sampler: Option<Sampler>,
    paused: bool,
    demo: bool,
    theme: Theme,
    overlay: Option<Overlay>,
    terminal_size: Size,
    config_path: Option<PathBuf>,
    watcher: Option<ConfigWatcher>,
    pending: Option<Configuration>,
    editor: ConfigEditor,
    error: Option<String>,
    quit: bool,
}
impl App {
    fn new(demo: bool, path: Option<PathBuf>, live: bool) -> Result<Self, Box<dyn Error>> {
        let definition = config::definition()?;
        let mut configuration = definition.resolve(&Overrides::default())?;
        let mut initial_error = None;
        if let Some(path) = &path {
            match layout::read(path).and_then(|doc| definition.resolve(&doc.overrides)) {
                Ok(value) => configuration = value,
                Err(error) if path.exists() => initial_error = Some(error.to_string()),
                Err(_) => (),
            }
        }
        let screen = configuration
            .start_screen()
            .ok_or("Missing start screen")?
            .clone();
        let settings = *configuration.app().custom.get::<Settings>().unwrap();
        let focus = Focus::new(screen.layout().panes(), CPU)?;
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
        let views = Views::new(&model.sample, theme);
        let actions = actions::catalog(path.is_some(), &screen);
        let keymap = actions::keymap(&actions)?;
        let help = HelpPane::new(Help::new(&[]));
        let watcher = if live {
            path.as_ref()
                .map(|path| {
                    ConfigWatcher::spawn(
                        path,
                        definition.clone(),
                        WatchOptions {
                            allow_initial_missing: true,
                            ..Default::default()
                        },
                    )
                })
                .transpose()?
        } else {
            None
        };
        let sampler = if live {
            Some(Sampler::spawn(
                demo,
                Duration::from_millis(settings.interval_ms),
            )?)
        } else {
            None
        };
        let mut app = Self {
            theme_name: configuration.app().theme_name.value.clone(),
            configuration,
            definition,
            screen,
            settings,
            focus,
            access: PaneHost::default(),
            input: InputDispatcher::new(keymap),
            actions,
            model,
            views,
            help,
            commands: CommandDialog::from_commands(Commands::new(vec![]).unwrap(), theme),
            command_origin: CPU,
            sampler,
            paused: false,
            demo,
            theme,
            overlay: None,
            terminal_size: Size::default(),
            config_path: path,
            watcher,
            pending: None,
            editor: ConfigEditor::default(),
            error: initial_error,
            quit: false,
        };
        app.configure_widgets()?;
        app.update_help();
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.access.focus(&self.focus).context().pane
    }
    fn context(&mut self) -> Context {
        let host = self.access.focus(&self.focus).context();
        Content::select(
            host.pane,
            &mut self.help,
            &mut self.commands,
            &mut self.views,
            &self.model,
            self.settings.history_seconds as f64,
        )
        .context(host)
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let host = self.access.focus(&self.focus).context();
        Content::select(
            host.pane,
            &mut self.help,
            &mut self.commands,
            &mut self.views,
            &self.model,
            self.settings.history_seconds as f64,
        )
        .active(&self.input, host)
        .expect("Valid monitor bindings")
        .actions(&self.actions)
    }
    fn command_catalog(&mut self) -> Commands {
        self.current_actions()
            .commands()
            .expect("Unique action commands")
    }
    fn update_help(&mut self) {
        let help = self
            .current_actions()
            .help("Focused pane", "Screen", "Application");
        self.help.update(help);
    }
    fn focus_pane(&mut self, id: PaneId) {
        if id == COMMANDS && self.active() != COMMANDS {
            self.command_origin = self.active();
            let commands = self.command_catalog();
            self.commands.update_actions(commands, self.theme);
        }
        if id == HELP {
            self.update_help();
        }
        self.access.open(
            id,
            self.screen.layout(),
            self.terminal_size,
            &mut self.focus,
        );
        self.input.reset();
    }
    fn configure_widgets(&mut self) -> Result<(), layout::Error> {
        for id in [CPU, MEMORY, DISKS, NETWORK] {
            if let Some(settings) = self.screen.pane(id) {
                settings.widget.configure(&mut MetricWidget {
                    id,
                    model: &self.model,
                    views: &mut self.views,
                    history_seconds: self.settings.history_seconds as f64,
                })?;
            }
        }
        Ok(())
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
        self.focus = focus;
        self.actions = actions::catalog(self.config_path.is_some(), &screen);
        self.input.set_keymap(actions::keymap(&self.actions)?);
        self.screen = screen;
        self.settings = settings;
        self.configure_widgets().map_err(|e| e.to_string())?;
        if let Some(sampler) = &self.sampler {
            sampler.send(Control::Interval(Duration::from_millis(
                settings.interval_ms,
            )));
        }
        self.apply_theme(ThemeSelection {
            name: configuration.app().theme_name.value.clone(),
            theme: configuration.theme(self.theme.color),
        });
        self.configuration = configuration;
        self.input.reset();
        Ok(())
    }
    fn apply_theme(&mut self, selection: ThemeSelection) {
        self.theme = selection.theme;
        self.theme_name = selection.name;
        self.views.update(&self.model.sample, self.theme);
        let commands = self.command_catalog();
        self.commands.update_actions(commands, self.theme);
    }
    fn action(&mut self, action: Action) {
        if self.access.navigate(&mut self.focus, action) {
            return;
        }
        match action {
            Action::Custom("quit") => self.quit = true,
            Action::Custom("theme") => {
                let picker = ThemePicker::new(
                    self.configuration.theme_choices(self.theme.color),
                    ThemeSelection {
                        name: self.theme_name.clone(),
                        theme: self.theme,
                    },
                )
                .expect("Active theme belongs to the resolved configuration");
                self.input.reset();
                self.overlay = Some(Overlay::Themes(Box::new(picker)));
            }
            Action::Custom("pause") => {
                self.paused = !self.paused;
                if let Some(sampler) = &self.sampler {
                    sampler.send(Control::Pause(self.paused));
                }
            }
            Action::FocusPane(id) => self.focus_pane(id),
            Action::Help => self.focus_pane(HELP),
            Action::Commands => self.focus_pane(COMMANDS),
            Action::Custom("panes") => {
                self.overlay = Some(Overlay::Panes(Box::new(pane::pane_chooser(
                    &self.screen,
                    self.terminal_size,
                    self.theme,
                ))))
            }
            Action::Custom("errors") => self.overlay = Some(Overlay::Error),
            Action::Custom("reloadConfig") => {
                if let Some(watcher) = &self.watcher {
                    watcher.request_reload();
                }
            }
            Action::Custom("discardConfig") => {
                self.error = self.editor.discard().err().map(|e| e.to_string());
            }
            Action::Custom(command) if command.starts_with("edit") => {
                if let (Some(path), Some(scope)) = (
                    &self.config_path,
                    EditScope::from_command(command, self.screen.name(), self.active().0),
                ) {
                    match myr::editor::environment() {
                        Ok(editor) => {
                            self.error = self
                                .editor
                                .open(
                                    &self.definition,
                                    path,
                                    scope,
                                    Some(self.screen.name()),
                                    &editor,
                                )
                                .err()
                                .map(|e| e.to_string())
                        }
                        Err(error) => self.error = Some(error.to_string()),
                    }
                }
            }
            _ => (),
        }
    }
    fn draw_pane(&mut self, frame: &mut Frame, id: PaneId, area: Rect) {
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        let focused = self.active() == id && self.overlay.is_none();
        let presentation = Presentation {
            area,
            screen: frame.area(),
            focused,
            active: focused,
            theme: self.theme,
        };
        if id == HELP {
            if let Err(error) = self.help.draw(frame, settings, presentation) {
                self.error = Some(error.to_string());
            }
            return;
        }
        if id == COMMANDS {
            if let Err(error) = self.commands.draw(frame, settings, presentation) {
                self.error = Some(error.to_string());
            }
            return;
        }
        let mut pane = Pane::from_definition(PANES.get(id))
            .with_title(settings.title.value.as_str())
            .focused(focused);
        if !settings.border.value {
            pane = pane.borderless();
        }
        pane.with_widget(MetricWidget {
            id,
            model: &self.model,
            views: &mut self.views,
            history_seconds: self.settings.history_seconds as f64,
        })
        .draw(frame, area, self.theme);
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let now = Instant::now();
        let result = Content::select(
            self.active(),
            &mut self.help,
            &mut self.commands,
            &mut self.views,
            &self.model,
            self.settings.history_seconds as f64,
        )
        .event(
            &mut self.input,
            &mut self.access,
            &mut self.focus,
            event,
            now,
        );
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled | InputResult::Message(WidgetMessage::Selection)) => (),
            Ok(InputResult::Message(WidgetMessage::Command(result))) => self.command_result(result),
            Ok(
                InputResult::Action(action, _)
                | InputResult::Message(WidgetMessage::Action(action)),
            ) => self.action(action),
            Ok(InputResult::Focus(id, mouse)) => {
                if self.context().mode.is_text() && self.active() != COMMANDS {
                    self.widget_event(WidgetEvent::Action(Action::Accept, 1));
                }
                self.focus_pane(id);
                self.widget_event(WidgetEvent::Mouse(mouse));
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
    fn command_result(&mut self, result: CommandResult<()>) {
        match result {
            CommandResult::Close => self.focus_pane(self.command_origin),
            CommandResult::Action(action) | CommandResult::Invocation(action, _) => {
                self.focus_pane(self.command_origin);
                self.commands.reset_input();
                self.widget_event(WidgetEvent::Action(action, 1));
            }
            _ => (),
        }
    }
    fn overlay_event(&mut self, event: WidgetEvent) -> bool {
        let Some(overlay) = &mut self.overlay else {
            return false;
        };
        match overlay {
            Overlay::Themes(picker) => {
                if let Some(result) = picker.event(event, Instant::now()).message() {
                    if matches!(result, myr::theme::ThemePickerResult::Accept(_))
                        && let Some(path) = &self.config_path
                    {
                        match self.definition.save_theme(path, &result.selection().name) {
                            Ok(reload) => {
                                self.configuration = reload.configuration;
                                self.pending = None;
                                if let Some(watcher) = &self.watcher {
                                    watcher.request_reload();
                                }
                            }
                            Err(error) => {
                                picker.set_error(error.to_string());
                                return true;
                            }
                        }
                    }
                    self.apply_theme(result.selection().clone());
                    if result.finished() {
                        self.overlay = None;
                        self.input.reset();
                    }
                }
            }
            Overlay::Error => {
                if matches!(event, WidgetEvent::Key(key) if key.code == KeyCode::Esc) {
                    self.overlay = None;
                }
            }
            Overlay::Panes(dialog) => match dialog.event(event, Instant::now()).message() {
                Some(ChoiceResult::Accept(id)) => {
                    self.overlay = None;
                    self.focus_pane(id);
                }
                Some(ChoiceResult::Close) => self.overlay = None,
                _ => (),
            },
        }
        true
    }
}

impl Application for App {
    fn theme(&self) -> Theme {
        self.theme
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
            Paragraph::new(self.theme.line(title, Role::Strong)),
            header[0],
        );
        frame.render_widget(
            Paragraph::new(self.theme.line(uptime, Role::Muted))
                .alignment(myr::ratatui::layout::Alignment::Right),
            header[1],
        );
        if self.active() != COMMANDS {
            self.command_origin = self.active();
            let commands = self.command_catalog();
            self.commands.update_actions(commands, self.theme);
        }
        match self.access.arrange(
            self.screen.layout(),
            self.terminal_size,
            rows[1],
            &mut self.focus,
        ) {
            Ok(targets) => {
                for target in targets {
                    self.draw_pane(frame, target.id, target.area);
                }
            }
            Err(_) => frame.render_widget(
                Paragraph::new("Terminal too small. Enlarge it to at least 30 × 12.")
                    .wrap(Wrap { trim: true }),
                rows[1],
            ),
        }
        if let Some(id) = self.access.floating()
            && let Some(settings) = self.screen.pane(id)
        {
            let rect = settings.floating.area(rows[1]);
            frame.render_widget(myr::ratatui::widgets::Clear, rect);
            self.access.focus_mut(&mut self.focus).set_area(id, rect);
            self.draw_pane(frame, id, rect);
        }
        let mut status = vec![
            self.theme
                .span(format!("{}  ", self.context().mode.label()), Role::Muted),
            self.theme.span(
                if self.paused { "PAUSED" } else { "LIVE" },
                if self.paused {
                    Role::Warning
                } else {
                    Role::Positive
                },
            ),
            self.theme.span(
                format!(
                    " · {:.1}s · {}s history",
                    self.settings.interval_ms as f64 / 1000.0,
                    self.settings.history_seconds
                ),
                Role::Muted,
            ),
        ];
        if let Some(error) = &self.error {
            status.push(self.theme.span(format!(" · {error}"), Role::Negative));
        }
        frame.render_widget(Paragraph::new(Line::from(status)), rows[2]);
        if let Some(Overlay::Themes(picker)) = &mut self.overlay {
            picker.render_floating(frame, self.theme);
            return;
        }
        if let Some(overlay) = &mut self.overlay {
            let rect = pane::clear_overlay(
                frame,
                area,
                Placement::Center {
                    width: 90,
                    height: 24,
                },
            );
            match overlay {
                Overlay::Themes(_) => unreachable!("Theme picker rendered above"),
                Overlay::Panes(dialog) => dialog.render(frame, rect, self.theme),
                Overlay::Error => {
                    let inner = Pane::new("errors")
                        .focused(true)
                        .render(frame, rect, self.theme);
                    frame.render_widget(
                        Paragraph::new(self.error.as_deref().unwrap_or("No errors"))
                            .wrap(Wrap { trim: false }),
                        inner,
                    );
                }
            }
        }
    }
    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.quit = true;
                    return true;
                }
                WidgetEvent::Key(key)
            }
            Event::Paste(text) => WidgetEvent::Paste(text),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            Event::Resize(_, _) => return true,
            _ => return false,
        };
        self.overlay_event(event.clone()) || self.widget_event(event)
    }
    fn tick(&mut self, _: Instant) -> bool {
        let mut changed = false;
        if let Some(sample) = self.sampler.as_ref().and_then(Sampler::take) {
            changed = true;
            match sample {
                Ok(sample) if !self.paused => {
                    self.model
                        .accept(sample, self.settings.history_seconds as f64);
                    self.views.update(&self.model.sample, self.theme);
                }
                Err(error) => self.error = Some(error),
                _ => (),
            }
        }
        if let Some(result) = self.editor.poll(&self.definition) {
            changed = true;
            match result {
                Ok(true) => {
                    if let Some(w) = &self.watcher {
                        w.request_reload();
                    }
                }
                Err(error) => self.error = Some(error.to_string()),
                _ => (),
            }
        }
        if let Some(result) = self.watcher.as_mut().and_then(ConfigWatcher::take_update) {
            changed = true;
            match result {
                Ok(reload) => self.pending = Some(reload.configuration),
                Err(error) => {
                    self.pending = None;
                    self.error = Some(error.to_string());
                }
            }
        }
        if !self.context().mode.is_text()
            && self.overlay.is_none()
            && let Some(config) = self.pending.take()
        {
            self.error = self.apply_config(config).err();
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
        self.editor
            .take_command()
            .map(myr::editor::Request::from_environment)
    }
    fn editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        self.error = self
            .editor
            .finish(&self.definition, result)
            .err()
            .map(|e| e.to_string());
        if let Some(watcher) = &self.watcher {
            watcher.request_reload();
        }
    }
    fn editor_notice(&mut self, message: &str) {
        self.error = Some(message.into());
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut demo = false;
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myr-monitor/ui.myr"));
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => demo = true,
            "--config" => {
                config = Some(PathBuf::from(
                    args.next().ok_or("--config requires a path")?,
                ))
            }
            "--no-config" => config = None,
            "--help" | "-h" => {
                println!(
                    "myr-monitor [--demo] [--config PATH | --no-config]\n\nCPU, memory, disk and network monitor built with Myr.\nDefault: live read-only metrics; --demo uses synthetic data.\nUser configuration: $XDG_CONFIG_HOME/myr-monitor/ui.myr or ~/.config/myr-monitor/ui.myr\nPress ? for help; q quits."
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument: {arg}").into()),
        }
    }
    let mut app = App::new(demo, config, true)?;
    terminal::run(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests;

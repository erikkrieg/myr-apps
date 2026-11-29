mod config;
mod metrics;
mod views;

use config::{PanelSettings, Settings};
use metrics::{Control, Model, Sampler};
use myr::crossterm::event::{
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use myr::ratatui::{
    Frame,
    layout::{Constraint, Layout, Position, Rect, Size},
    style::{Color, Style},
    text::Line,
    widgets::{Block, Paragraph, Wrap},
};
use myr::{
    Widget,
    choice::{ChoiceDialog, ChoiceResult},
    commands::{Command, Commands},
    focus::{Context, Direction, Focus, Mode, PaneId},
    help::{Help, HelpPane},
    interaction::{CommandDialog, CommandResult},
    keys::{
        Action, Binding, BindingGroup, CommandScope, Dispatch, Key, Keymap, KeymapOptions, Keys,
    },
    layout::{
        self, ApplicationDefinition, ConfigEditor, ConfigWatcher, Configuration, EditScope,
        Overrides, ResolvedScreen, WatchOptions,
    },
    pane::{self, Pane, PaneHost, Placement, Presentation},
    pane_hotkeys::PaneMetadata,
    picker::{Item, Picker},
    screen::{Destination, Route, ScreenCatalog, ScreenDefinition, ScreenId},
    table::{Column, Sort, Table},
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

#[derive(Clone, PartialEq, Eq)]
struct MonitorRoute;
impl Route for MonitorRoute {
    fn screen_id(&self) -> ScreenId {
        ScreenId("monitor")
    }
}
struct CommandsOnly;
impl ScreenCatalog for CommandsOnly {
    type Route = MonitorRoute;
    type State = ();
    fn definitions(&self) -> &[ScreenDefinition] {
        &[]
    }
    fn load(&self, _: &MonitorRoute) -> Result<(), String> {
        Ok(())
    }
    fn title(&self, _: &MonitorRoute, _: &()) -> String {
        "monitor".into()
    }
    fn resolve(&self, _: &str, _: &MonitorRoute) -> Result<MonitorRoute, String> {
        Err("This monitor has one active screen".into())
    }
    fn complete(&self, _: &str, _: &MonitorRoute) -> Vec<Destination<MonitorRoute>> {
        vec![]
    }
}
enum Overlay {
    Commands(Box<CommandDialog<MonitorRoute>>),
    Panes(Box<ChoiceDialog<PaneId>>),
    Sort {
        pane: PaneId,
        dialog: Box<ChoiceDialog<usize>>,
        sorts: Vec<Sort>,
    },
    Error,
}
struct App {
    definition: ApplicationDefinition,
    screen: ResolvedScreen,
    settings: Settings,
    focus: Focus,
    access: PaneHost<()>,
    keymap: Keymap,
    keys: Keys,
    model: Model,
    views: Views,
    help: HelpPane,
    sampler: Option<Sampler>,
    paused: bool,
    demo: bool,
    theme: Theme,
    overlay: Option<Overlay>,
    overlay_area: Rect,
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
        let theme = Theme::new(std::env::var_os("NO_COLOR").is_none());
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
        let mut bindings = Keymap::standard();
        bindings.retain(|b| {
            !matches!(
                b.action,
                Action::Toggle
                    | Action::Visual
                    | Action::Insert
                    | Action::Parent
                    | Action::Back
                    | Action::Forward
                    | Action::Accept
            )
        });
        for (id, key, title) in [
            (CPU, 'c', "Focus cpu"),
            (MEMORY, 'm', "Focus memory"),
            (DISKS, 'd', "Focus disks"),
            (NETWORK, 'n', "Focus network"),
        ] {
            bindings.push(
                Binding::new(vec![Key::char(key)], Action::FocusPane(id), title)
                    .command_scope(CommandScope::Screen),
            );
        }
        bindings.push(Binding::new(
            vec![Key::char(' ')],
            Action::Custom("pause"),
            "Pause / resume sampling",
        ));
        bindings.push(Binding::new(
            vec![Key::char('q')],
            Action::Custom("quit"),
            "Quit monitor",
        ));
        for (key, action, label) in [
            ('j', Action::Down, "Scroll cores down"),
            ('k', Action::Up, "Scroll cores up"),
        ] {
            bindings.push(
                Binding::new(vec![Key::char(key)], action, label)
                    .pane(CPU)
                    .kind(myr::focus::Kind::Display)
                    .command_scope(CommandScope::Pane),
            );
        }
        bindings.extend([
            myr::table::sort_binding(DISKS),
            myr::table::sort_binding(NETWORK),
        ]);
        let keymap = Keymap::with_options(
            bindings,
            KeymapOptions {
                counted_motions: false,
            },
        )?;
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
            definition,
            screen,
            settings,
            focus,
            access: PaneHost::default(),
            keymap,
            keys: Keys::default(),
            model,
            views,
            help,
            sampler,
            paused: false,
            demo,
            theme,
            overlay: None,
            overlay_area: Rect::default(),
            terminal_size: Size::default(),
            config_path: path,
            watcher,
            pending: None,
            editor: ConfigEditor::default(),
            error: initial_error,
            quit: false,
        };
        app.update_help();
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.access.focus(&self.focus).context().pane
    }
    fn context(&self) -> Context {
        let context = self.access.focus(&self.focus).context();
        if context.mode == Mode::Pane {
            return context;
        }
        if context.pane == HELP {
            self.help.context(HELP).unwrap()
        } else if let Some(table) = self.views.table(context.pane) {
            table.context(context.pane).unwrap()
        } else {
            context
        }
    }
    fn commands(&self) -> Vec<Command> {
        let mut commands = vec![
            Command::new("quit", "Quit monitor", Action::Custom("quit")).aliases(&["q", "q!"]),
            Command::new("pause", "Pause or resume sampling", Action::Custom("pause")),
            Command::new(
                "panes",
                "Focus or open a hidden pane",
                Action::Custom("panes"),
            ),
            Command::new("help", "Show contextual help", Action::Help),
            Command::new("errors", "Inspect the last error", Action::Custom("errors")),
        ];
        if self.config_path.is_some() {
            commands.extend(layout::edit_commands());
            commands.push(Command::new(
                "reloadConfig",
                "Reload user configuration",
                Action::Custom("reloadConfig"),
            ));
        }
        commands
    }
    fn update_help(&mut self) {
        let bindings: Vec<_> = self.keymap.active(self.context()).collect();
        let groups = [
            ("Focused pane", CommandScope::Pane),
            ("Screen", CommandScope::Screen),
            ("Application", CommandScope::Application),
        ]
        .map(|(name, scope)| {
            (
                name,
                bindings
                    .iter()
                    .copied()
                    .filter(|b| b.command_scope == scope)
                    .collect(),
            )
        });
        let mut help = Help::new(&groups).with_commands(
            "Application",
            BindingGroup::Custom("Monitor"),
            self.commands()
                .into_iter()
                .filter(|c| !c.name.starts_with("edit")),
        );
        if self.config_path.is_some() {
            help = layout::edit_help(help, "Focused pane", "Screen", "Application");
        }
        self.help.update(help);
    }
    fn focus_pane(&mut self, id: PaneId) {
        if id == HELP {
            self.update_help();
        }
        self.access.open(
            id,
            self.screen.layout(),
            self.terminal_size,
            &mut self.focus,
        );
        self.keys.reset();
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
        self.screen = screen;
        self.settings = settings;
        if let Some(sampler) = &self.sampler {
            sampler.send(Control::Interval(Duration::from_millis(
                settings.interval_ms,
            )));
        }
        self.keys.reset();
        Ok(())
    }
    fn action(&mut self, action: Action) {
        match action {
            Action::Custom("quit") => self.quit = true,
            Action::Custom("pause") => {
                self.paused = !self.paused;
                if let Some(sampler) = &self.sampler {
                    sampler.send(Control::Pause(self.paused));
                }
            }
            Action::FocusPane(id) => self.focus_pane(id),
            Action::PaneMode => {
                self.access.focus_mut(&mut self.focus).set_mode(Mode::Pane);
            }
            Action::NormalMode => {
                self.access
                    .focus_mut(&mut self.focus)
                    .set_mode(Mode::Normal);
            }
            Action::FocusNext => self.access.focus_mut(&mut self.focus).cycle(false),
            Action::FocusPrevious => self.access.focus_mut(&mut self.focus).cycle(true),
            Action::FocusLeft => self
                .access
                .focus_mut(&mut self.focus)
                .move_to(Direction::Left),
            Action::FocusRight => self
                .access
                .focus_mut(&mut self.focus)
                .move_to(Direction::Right),
            Action::FocusUp => self
                .access
                .focus_mut(&mut self.focus)
                .move_to(Direction::Up),
            Action::FocusDown => self
                .access
                .focus_mut(&mut self.focus)
                .move_to(Direction::Down),
            Action::Escape => {
                if self.context().mode != Mode::Normal {
                    self.access
                        .focus_mut(&mut self.focus)
                        .set_mode(Mode::Normal);
                } else {
                    self.access.close(&mut self.focus);
                }
            }
            Action::Help => self.focus_pane(HELP),
            Action::Commands => {
                self.overlay = Some(Overlay::Commands(Box::new(
                    CommandDialog::new(
                        Commands::new(self.commands()).unwrap(),
                        &CommandsOnly,
                        &MonitorRoute,
                        self.theme,
                    )
                    .with_title("commands"),
                )))
            }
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
            Action::Sort => {
                if let Some(session) = self.views.table(self.active()) {
                    let choices = session.table.sort_choices();
                    let items = choices
                        .iter()
                        .enumerate()
                        .map(|(i, choice)| Item::new(i, &choice.label, ""))
                        .collect();
                    let mut picker = Picker::new(items).unwrap();
                    if let Some(index) = choices.iter().position(|c| Some(c.sort) == session.sort) {
                        picker.rows.select(&index);
                    }
                    let rows = choices
                        .iter()
                        .enumerate()
                        .map(|(i, c)| (i, c.label.clone()))
                        .collect();
                    let table = Table::new(
                        vec![Column::text("", |s: &String| s.clone().into()).unsortable()],
                        rows,
                        None,
                    )
                    .unwrap()
                    .without_header();
                    self.overlay = Some(Overlay::Sort {
                        pane: self.active(),
                        dialog: Box::new(ChoiceDialog::new(PaneId("sort"), "sort", picker, table)),
                        sorts: choices.iter().map(|c| c.sort).collect(),
                    });
                }
            }
            Action::Down if self.active() == CPU => {
                self.views.core_offset = self.views.core_offset.saturating_add(1)
            }
            Action::Up if self.active() == CPU => {
                self.views.core_offset = self.views.core_offset.saturating_sub(1)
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
        let key = match id {
            CPU => 'c',
            MEMORY => 'm',
            DISKS => 'd',
            NETWORK => 'n',
            _ => return,
        };
        let metadata = PaneMetadata::new(
            id,
            settings.title.value.as_str(),
            settings.title.value.contains(key).then_some(key),
        );
        let mut pane = match &metadata {
            Ok(metadata) => Pane::from_metadata(metadata),
            Err(_) => Pane::new(settings.title.value.as_str()),
        }
        .focused(focused);
        if !settings.border.value {
            pane = pane.borderless();
        }
        let panel = *settings.widget.get::<PanelSettings>().unwrap();
        pane.with_widget(MetricWidget {
            id,
            model: &self.model,
            views: &mut self.views,
            show_history: panel.show_history,
            history_seconds: self.settings.history_seconds as f64,
        })
        .draw(frame, area, self.theme);
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let id = self.active();
        if id == HELP {
            return !matches!(
                self.help.event(event, Instant::now()),
                myr::widget::Outcome::Ignored
            );
        }
        if let Some(table) = self.views.table_mut(id) {
            return !matches!(
                table.event(event, Instant::now()),
                myr::widget::Outcome::Ignored
            );
        }
        false
    }
    fn overlay_key(&mut self, key: myr::crossterm::event::KeyEvent) {
        let Some(mut overlay) = self.overlay.take() else {
            return;
        };
        let mut keep = true;
        let mut action = None;
        match &mut overlay {
            Overlay::Commands(dialog) => {
                match dialog.key(key, &CommandsOnly, &MonitorRoute, self.theme) {
                    CommandResult::Close => keep = false,
                    CommandResult::Action(a) | CommandResult::Invocation(a, _) => {
                        keep = false;
                        action = Some(a);
                    }
                    _ => (),
                }
            }
            Overlay::Error => {
                if key.code == KeyCode::Esc {
                    keep = false;
                }
            }
            Overlay::Panes(dialog) => {
                let result = choice_key(&mut self.keys, &self.keymap, dialog, key);
                match result {
                    ChoiceResult::Accept(id) => {
                        keep = false;
                        self.focus_pane(id);
                    }
                    ChoiceResult::Close => keep = false,
                    _ => (),
                }
            }
            Overlay::Sort {
                pane,
                dialog,
                sorts,
            } => {
                let result = choice_key(&mut self.keys, &self.keymap, dialog, key);
                match result {
                    ChoiceResult::Accept(index) => {
                        if let Some(table) = self.views.table_mut(*pane) {
                            self.error = table.set_sort(sorts[index]).err().map(str::to_string);
                        }
                        keep = false;
                    }
                    ChoiceResult::Close => keep = false,
                    _ => (),
                }
            }
        }
        if keep {
            self.overlay = Some(overlay);
        }
        if let Some(action) = action {
            self.action(action);
        }
    }
}
fn choice_mouse<Id: Clone + Ord>(
    dialog: &mut ChoiceDialog<Id>,
    mouse: myr::crossterm::event::MouseEvent,
) {
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            dialog.focus_at(Position::new(mouse.column, mouse.row));
        }
        MouseEventKind::ScrollDown => {
            dialog.picker.rows.scroll(3);
        }
        MouseEventKind::ScrollUp => {
            dialog.picker.rows.scroll(-3);
        }
        _ => (),
    }
}
fn choice_key<Id: Clone + Ord>(
    keys: &mut Keys,
    keymap: &Keymap,
    dialog: &mut ChoiceDialog<Id>,
    key: myr::crossterm::event::KeyEvent,
) -> ChoiceResult<Id> {
    if key.code == KeyCode::Enter {
        return dialog.action(Action::Accept);
    }
    if key.code == KeyCode::Char('/') && dialog.context().mode == Mode::Normal {
        dialog.begin_filter();
        return ChoiceResult::None;
    }
    match keys.feed(keymap, dialog.context(), key, Instant::now()) {
        Dispatch::Action(a, _) => dialog.action(a),
        Dispatch::Text(key) => {
            dialog.text(key);
            ChoiceResult::None
        }
        _ => ChoiceResult::None,
    }
}
impl Application for App {
    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        self.terminal_size = area.as_size();
        if self.theme.color {
            frame.render_widget(
                Block::new().style(
                    Style::default()
                        .bg(Color::Rgb(18, 20, 30))
                        .fg(Color::Rgb(217, 224, 237)),
                ),
                area,
            );
        }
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
        if let Some(overlay) = &mut self.overlay {
            let rect = pane::clear_overlay(
                frame,
                area,
                Placement::Center {
                    width: 90,
                    height: 24,
                },
            );
            self.overlay_area = rect;
            match overlay {
                Overlay::Commands(dialog) => dialog.render(frame, rect, self.theme),
                Overlay::Panes(dialog) => dialog.render(frame, rect, self.theme),
                Overlay::Sort { dialog, .. } => dialog.render(frame, rect, self.theme),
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
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.quit = true;
                    return true;
                }
                if self.overlay.is_some() {
                    self.overlay_key(key);
                    return true;
                }
                let context = self.context();
                if context.mode.is_text() && key.code == KeyCode::Enter {
                    self.widget_event(WidgetEvent::Action(Action::Accept, 1));
                    return true;
                }
                let dispatch = self.keys.feed(&self.keymap, context, key, Instant::now());
                match dispatch {
                    Dispatch::Action(action, count) => {
                        if context.mode == Mode::Pane
                            || (action == Action::Escape
                                && context.mode == Mode::Normal
                                && self.access.floating().is_some())
                            || !self.widget_event(WidgetEvent::Action(action, count.unwrap_or(1)))
                        {
                            self.action(action);
                        }
                    }
                    Dispatch::Text(key) => {
                        self.widget_event(WidgetEvent::Key(key));
                    }
                    _ => (),
                }
            }
            Event::Paste(text) => {
                if let Some(Overlay::Commands(dialog)) = &mut self.overlay {
                    dialog.paste(&text, &CommandsOnly, &MonitorRoute, self.theme);
                } else if let Some(Overlay::Panes(dialog)) = &mut self.overlay {
                    dialog.paste(&text);
                } else if let Some(Overlay::Sort { dialog, .. }) = &mut self.overlay {
                    dialog.paste(&text);
                } else if self.overlay.is_none() {
                    self.widget_event(WidgetEvent::Paste(text));
                }
            }
            Event::Mouse(mouse) => {
                if let Some(overlay) = &mut self.overlay {
                    let position = Position::new(mouse.column, mouse.row);
                    if !self.overlay_area.contains(position) {
                        return false;
                    }
                    match overlay {
                        Overlay::Commands(dialog) => match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                dialog.focus_at(position);
                            }
                            MouseEventKind::ScrollDown => {
                                dialog.scroll(3);
                            }
                            MouseEventKind::ScrollUp => {
                                dialog.scroll(-3);
                            }
                            _ => (),
                        },
                        Overlay::Panes(dialog) => choice_mouse(dialog, mouse),
                        Overlay::Sort { dialog, .. } => choice_mouse(dialog, mouse),
                        Overlay::Error => (),
                    }
                    return true;
                }
                if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    let position = Position::new(mouse.column, mouse.row);
                    if let Some(id) = self.access.focus(&self.focus).target_at(position) {
                        if self.context().mode.is_text() {
                            self.widget_event(WidgetEvent::Action(Action::Accept, 1));
                        }
                        self.access.focus_mut(&mut self.focus).focus(id);
                    }
                }
                if self.active() == CPU {
                    match mouse.kind {
                        MouseEventKind::ScrollDown => {
                            self.views.core_offset = self.views.core_offset.saturating_add(3)
                        }
                        MouseEventKind::ScrollUp => {
                            self.views.core_offset = self.views.core_offset.saturating_sub(3)
                        }
                        _ => (),
                    }
                } else {
                    self.widget_event(WidgetEvent::Mouse(mouse));
                }
            }
            Event::Resize(_, _) => (),
            _ => return false,
        }
        true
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

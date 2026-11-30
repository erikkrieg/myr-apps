mod config;
mod content;
mod fs;
mod routes;
#[cfg(test)]
mod tests;
mod views;
mod worker;

use content::Message;
use myr::ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect, Size},
    widgets::Paragraph,
};
use myr::{
    Widget,
    actions::ActionCatalog,
    choice::{ChoiceDialog, ChoiceResult},
    commands::Commands,
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers},
    focus::{Context, Focus, PaneId},
    help::{Help, HelpPane},
    interaction::{CommandDialog, CommandResult, InputDispatcher, InputResult},
    keys::Action,
    layout::{
        self, ApplicationDefinition, ConfigEditor, ConfigSession, ConfigView, ConfigWatcher,
        Configuration, EditScope, Overrides, ResolvedScreen, WatchOptions,
    },
    loading::LoadStatus,
    pane::{self, Pane, PaneHost, Placement, Presentation},
    screen::{Router, ScreenCatalog},
    table::TableWidget,
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::Event as WidgetEvent,
};
use routes::{Catalog, Directory};
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;

struct App {
    definition: ApplicationDefinition,
    configuration: ConfigSession,
    screen: ResolvedScreen,
    focus: Focus,
    host: PaneHost<()>,
    input: InputDispatcher,
    actions: ActionCatalog,
    router: Router<Directory, DirectoryView>,
    directory_worker: worker::Worker<Vec<fs::Entry>>,
    preview_worker: worker::Worker<String>,
    bookmarks: fs::Bookmarks,
    bookmark_table: TableWidget<PathBuf>,
    bookmark_path: Option<PathBuf>,
    help: HelpPane,
    commands: CommandDialog,
    command_origin: PaneId,
    chooser: Option<ChoiceDialog<PaneId>>,
    terminal_size: Size,
    config_path: Option<PathBuf>,
    watcher: Option<ConfigWatcher>,
    pending: Option<Configuration>,
    config_editor: ConfigEditor,
    file_editor: Option<myr::editor::Request>,
    editing_file: bool,
    error: Option<String>,
    quit: bool,
    demo_root: Option<PathBuf>,
}
impl App {
    fn new(
        directory: PathBuf,
        config_path: Option<PathBuf>,
        bookmark_path: Option<PathBuf>,
    ) -> Result<Self, Box<dyn Error>> {
        let definition = config::definition()?;
        let mut configuration = definition.resolve(&Overrides::default())?;
        let mut error = None;
        if let Some(path) = &config_path {
            match layout::read(path).and_then(|doc| definition.resolve(&doc.overrides)) {
                Ok(value) => configuration = value,
                Err(e) if path.exists() => error = Some(e.to_string()),
                Err(_) => (),
            }
        }
        let screen = configuration
            .start_screen()
            .ok_or("Missing browser screen")?
            .clone();
        let theme = configuration.theme(std::env::var_os("NO_COLOR").is_none());
        let actions = config::actions(config_path.is_some(), &screen);
        let input = InputDispatcher::new(config::keymap(&actions)?);
        let bookmark_data = bookmark_path
            .as_deref()
            .map(fs::Bookmarks::read)
            .transpose();
        let bookmarks = match bookmark_data {
            Ok(value) => value.unwrap_or_default(),
            Err(e) => {
                error = Some(format!("Cannot read bookmarks: {e}"));
                fs::Bookmarks::default()
            }
        };
        let watcher = config_path
            .as_ref()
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
            .transpose()?;
        let targets = screen.layout().panes();
        let initial = targets
            .iter()
            .find(|t| t.id == FILES)
            .or(targets.first())
            .ok_or("Browser layout has no panes")?
            .id;
        let mut app = Self {
            configuration: ConfigSession::new(
                definition.clone(),
                configuration,
                config_path.clone(),
                theme.color,
            ),
            focus: Focus::new(targets, initial)?,
            definition,
            screen,
            host: PaneHost::default(),
            input,
            actions,
            router: Router::new(Directory(directory), &Catalog)?,
            directory_worker: worker::Worker::new("directory-reader", fs::list)?,
            preview_worker: worker::Worker::new("file-preview", fs::preview)?,
            bookmark_table: views::bookmarks(&bookmarks.paths),
            bookmarks,
            bookmark_path,
            help: HelpPane::new(Help::new(&[])),
            commands: CommandDialog::from_commands(Commands::new(vec![])?, theme),
            command_origin: FILES,
            chooser: None,
            terminal_size: Size::default(),
            config_path,
            watcher,
            pending: None,
            config_editor: ConfigEditor::default(),
            file_editor: None,
            editing_file: false,
            error,
            quit: false,
            demo_root: None,
        };
        app.configure_widgets()?;
        app.refresh();
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.focus).context().pane
    }
    fn context(&mut self) -> Context {
        let host = self.host.focus(&self.focus).context();
        let widget = content::select(
            host.pane,
            &mut self.router.current_mut().state,
            &mut self.bookmark_table,
            &mut self.help,
            &mut self.commands,
        );
        let context = InputDispatcher::context_for(host, &widget);
        self.configuration.context(context)
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let host = self.host.focus(&self.focus).context();
        let widget = content::select(
            host.pane,
            &mut self.router.current_mut().state,
            &mut self.bookmark_table,
            &mut self.help,
            &mut self.commands,
        );
        let actions = self
            .input
            .active_for(host, &widget)
            .expect("Valid browser bindings")
            .actions(&self.actions);
        self.configuration.actions(actions)
    }
    fn focus_pane(&mut self, id: PaneId) {
        if id == COMMANDS && self.active() != COMMANDS {
            self.command_origin = self.active();
            let commands = self.current_actions().commands().expect("Unique commands");
            self.commands
                .update_actions(commands, self.configuration.theme());
        }
        if id == HELP {
            let help = self
                .current_actions()
                .help("Focused pane", "Directory", "Application");
            self.help.update(help);
        }
        self.host.open(
            id,
            self.screen.layout(),
            self.terminal_size,
            &mut self.focus,
        );
        self.input.reset();
    }
    fn configure_widgets(&mut self) -> Result<(), layout::Error> {
        for visit in self.router.screens_mut() {
            if let Some(settings) = self.screen.pane(FILES) {
                settings.widget.configure(&mut visit.state.files)?;
            }
        }
        if let Some(settings) = self.screen.pane(BOOKMARKS) {
            settings.widget.configure(&mut self.bookmark_table)?;
        }
        Ok(())
    }
    fn apply_config(&mut self, configuration: Configuration) -> Result<(), String> {
        let screen = configuration
            .screen("browser")
            .ok_or("Missing browser screen")?
            .clone();
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        let actions = config::actions(self.config_path.is_some(), &screen);
        let keymap = config::keymap(&actions)?;
        self.focus = focus;
        self.screen = screen;
        self.actions = actions;
        self.input.set_keymap(keymap);
        self.configure_widgets().map_err(|e| e.to_string())?;
        self.configuration.publish(configuration);
        Ok(())
    }
    fn refresh(&mut self) {
        let visit = self.router.current_id();
        let path = self.router.current().route().0.clone();
        let state = &mut self.router.current_mut().state;
        let request = state.listing.begin();
        if let Err(error) = self.directory_worker.submit(worker::Job {
            visit,
            request,
            path,
        }) {
            state.listing.complete(request, Err(error));
        }
        state.previewed = None;
        self.sync_preview();
    }
    fn sync_preview(&mut self) {
        let visit = self.router.current_id();
        let state = &mut self.router.current_mut().state;
        let selected = state.files.session.picker.rows.current().cloned();
        if selected == state.previewed {
            return;
        }
        state.previewed = selected.clone();
        state.preview.take();
        state.preview_scroll = Default::default();
        state.details_scroll = Default::default();
        if let Some(path) = selected {
            let request = state.preview.begin();
            if let Err(error) = self.preview_worker.submit(worker::Job {
                visit,
                request,
                path,
            }) {
                state.preview.complete(request, Err(error));
            }
        }
    }
    fn navigate(&mut self, directory: Directory) {
        match self.router.goto(directory, &Catalog) {
            Ok(true) => {
                self.focus_pane(FILES);
                self.configure_widgets().expect("Validated settings");
                self.refresh();
            }
            Ok(false) => self.focus_pane(FILES),
            Err(error) => self.error = Some(error),
        }
    }
    fn open(&mut self, path: PathBuf) {
        if self.active() == BOOKMARKS
            || self
                .router
                .current()
                .state
                .listing
                .value()
                .is_some_and(|entries| {
                    entries
                        .iter()
                        .any(|e| e.path == path && e.kind == fs::Kind::Directory)
                })
        {
            self.navigate(Directory(path));
        } else {
            self.focus_pane(PREVIEW);
        }
    }
    fn edit_file(&mut self) {
        let Some(entry) = self.router.current().state.selected() else {
            return;
        };
        if entry.kind != fs::Kind::File {
            self.error = Some("Select a regular file to open in $EDITOR".into());
            return;
        }
        let result = myr::editor::environment()
            .and_then(|editor| myr::editor::command(&editor, &entry.path));
        match result {
            Ok(command) => {
                self.file_editor = Some(myr::editor::Request::from_environment(command));
                self.editing_file = true;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn toggle_bookmark(&mut self) {
        let current = match self
            .bookmark_path
            .as_deref()
            .map(fs::Bookmarks::read)
            .transpose()
        {
            Ok(saved) => saved,
            Err(e) => {
                self.error = Some(format!("Cannot read bookmarks: {e}"));
                return;
            }
        };
        let next = current
            .as_ref()
            .unwrap_or(&self.bookmarks)
            .toggled(&self.router.current().route().0);
        if let Some(path) = &self.bookmark_path
            && let Err(e) = next.save(path)
        {
            self.error = Some(format!("Cannot save bookmarks: {e}"));
            return;
        }
        let next_table = views::bookmarks(&next.paths);
        let items = next_table.session.picker.items().to_vec();
        self.bookmark_table
            .replace_items(next_table.session.table, items)
            .unwrap();
        self.bookmarks = next;
    }
    fn action(&mut self, action: Action) {
        if self.configuration.action(action) || self.host.navigate(&mut self.focus, action) {
            return;
        }
        match action {
            Action::Custom("quit") => self.quit = true,
            Action::FocusPane(id) => self.focus_pane(id),
            Action::Help => self.focus_pane(HELP),
            Action::Commands => self.focus_pane(COMMANDS),
            Action::Parent => {
                if let Some(parent) = Catalog.parent(self.router.current().route()) {
                    self.navigate(parent);
                }
            }
            Action::Back | Action::Forward => {
                let moved = if action == Action::Back {
                    self.router.back()
                } else {
                    self.router.forward()
                };
                if moved {
                    self.focus_pane(FILES);
                    self.refresh();
                }
            }
            Action::Custom("refresh") => self.refresh(),
            Action::Custom("hidden") => {
                let state = &mut self.router.current_mut().state;
                state.show_hidden = !state.show_hidden;
                state.project();
                self.sync_preview();
            }
            Action::Custom("bookmark") => self.toggle_bookmark(),
            Action::Custom("editFile") => self.edit_file(),
            Action::Custom("panes") => {
                self.chooser = Some(pane::pane_chooser(
                    &self.screen,
                    self.terminal_size,
                    self.configuration.theme(),
                ))
            }
            Action::Custom("discardConfig") => {
                self.error = self.config_editor.discard().err().map(|e| e.to_string())
            }
            Action::Custom(command) if command.starts_with("edit") => {
                if let (Some(path), Some(scope)) = (
                    &self.config_path,
                    EditScope::from_command(command, self.screen.name(), self.active().0),
                ) {
                    let result = myr::editor::environment()
                        .map_err(|e| e.to_string())
                        .and_then(|editor| {
                            self.config_editor
                                .open(
                                    &self.definition,
                                    path,
                                    scope,
                                    Some(self.screen.name()),
                                    &editor,
                                )
                                .map_err(|e| e.to_string())
                        });
                    self.error = result.err();
                }
            }
            _ => (),
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let id = self.active();
        let result = {
            let mut widget = content::select(
                id,
                &mut self.router.current_mut().state,
                &mut self.bookmark_table,
                &mut self.help,
                &mut self.commands,
            );
            self.input.event(
                &mut self.host,
                &mut self.focus,
                &mut widget,
                event,
                Instant::now(),
            )
        };
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled) => (),
            Ok(InputResult::Action(action, _) | InputResult::Message(Message::Action(action))) => {
                self.action(action)
            }
            Ok(InputResult::Message(Message::Open(path))) => self.open(path),
            Ok(InputResult::Message(Message::Command(result))) => {
                self.focus_pane(self.command_origin);
                match result {
                    CommandResult::Invocation(Action::Custom("cd"), path) => {
                        self.commands.reset_input();
                        match Catalog.resolve(&path, self.router.current().route()) {
                            Ok(route) => self.navigate(route),
                            Err(error) => self.error = Some(error),
                        }
                    }
                    CommandResult::Action(action) | CommandResult::Invocation(action, _) => {
                        self.commands.reset_input();
                        self.widget_event(WidgetEvent::Action(action, 1));
                    }
                    _ => (),
                }
            }
            Ok(InputResult::Focus(id, mouse)) => {
                self.focus_pane(id);
                self.widget_event(WidgetEvent::Mouse(mouse));
            }
            Err(error) => self.error = Some(error),
        }
        self.sync_preview();
        true
    }
    fn draw_pane(&mut self, frame: &mut Frame, id: PaneId, area: Rect) {
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        let theme = self.configuration.theme();
        let focused = self.active() == id && self.chooser.is_none();
        let presentation = Presentation {
            area,
            screen: frame.area(),
            focused,
            active: focused,
            theme,
        };
        if self
            .configuration
            .draw_pane(frame, id, settings, presentation)
        {
            return;
        }
        if id == HELP {
            if let Err(e) = self.help.draw(frame, settings, presentation) {
                self.error = Some(e.to_string());
            }
            return;
        }
        if id == COMMANDS {
            if let Err(e) = self.commands.draw(frame, settings, presentation) {
                self.error = Some(e.to_string());
            }
            return;
        }
        let state = &mut self.router.current_mut().state;
        let mut pane = Pane::from_definition(PANES.get(id))
            .with_title(&settings.title.value)
            .focused(focused);
        if !settings.border.value {
            pane = pane.borderless();
        }
        let status = if id == FILES {
            LoadStatus::for_resource(&state.listing)
        } else if id == PREVIEW {
            LoadStatus::for_resource(&state.preview)
        } else {
            None
        };
        if let Some(status) = status {
            pane = pane.title_right(status.line(Instant::now(), theme));
        }
        match id {
            FILES => {
                if let Some(error) = state.listing.error() {
                    pane = pane.footer(pane::Footer::new(
                        theme.line(error.to_owned(), Role::Negative),
                    ));
                }
                pane.with_widget(&mut state.files).draw(frame, area, theme);
            }
            BOOKMARKS => {
                pane.with_widget(&mut self.bookmark_table)
                    .draw(frame, area, theme);
            }
            _ => {
                let text = if id == DETAILS {
                    state.details()
                } else {
                    state
                        .preview
                        .error()
                        .or_else(|| state.preview.value().map(String::as_str))
                        .unwrap_or(if state.preview.loading() {
                            "Reading preview…"
                        } else {
                            "Select a file to preview."
                        })
                        .to_owned()
                };
                let json = id == PREVIEW
                    && state
                        .selected()
                        .and_then(|e| e.path.extension())
                        .is_some_and(|e| e == "json" || e == "json5");
                let error = id == PREVIEW && state.preview.error().is_some();
                let mut text = TextContent {
                    text: &text,
                    scroll: if id == DETAILS {
                        &mut state.details_scroll
                    } else {
                        &mut state.preview_scroll
                    },
                    settings: Default::default(),
                    json,
                    error,
                };
                settings
                    .widget
                    .configure(&mut text)
                    .expect("Validated text settings");
                pane.with_widget(text).draw(frame, area, theme);
            }
        }
    }
}
impl Application for App {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: &mut self.configuration,
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            terminal: self.terminal_size,
        })
    }
    fn theme(&self) -> Theme {
        self.configuration.theme()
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
        let path = self.router.current().route();
        let label = self
            .demo_root
            .as_ref()
            .and_then(|root| path.0.strip_prefix(root).ok())
            .map(|relative| format!("demo / {}", fs::path_label(relative)))
            .unwrap_or_else(|| self.router.title(&Catalog));
        let title = format!("myr files · {label}");
        frame.render_widget(
            Paragraph::new(self.theme().line(title, Role::Strong)),
            rows[0],
        );
        if self.active() != COMMANDS {
            self.command_origin = self.active();
            let commands = self.current_actions().commands().expect("Unique commands");
            self.commands.update_actions(commands, self.theme());
        }
        match self.host.arrange(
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
            Err(_) => frame.render_widget(Paragraph::new("Resize to at least 26 × 12."), rows[1]),
        }
        if let Some(id) = self.host.floating()
            && let Some(settings) = self.screen.pane(id)
        {
            let rect = settings.floating.area(rows[1]);
            frame.render_widget(myr::ratatui::widgets::Clear, rect);
            self.host.focus_mut(&mut self.focus).set_area(id, rect);
            self.draw_pane(frame, id, rect);
        }
        let status = if let Some(error) = &self.error {
            self.theme().line(error.clone(), Role::Negative)
        } else {
            let state = &self.router.current().state;
            let entries = state.listing.value().map_or(0, Vec::len);
            let flags = format!(
                " · {entries} entries · dotfiles {} · ? help",
                if state.show_hidden { "shown" } else { "hidden" }
            );
            let mode = self.context().mode.label();
            self.theme().line(format!("{mode}{flags}"), Role::Muted)
        };
        frame.render_widget(Paragraph::new(status), rows[2]);
        if let Some(chooser) = &mut self.chooser {
            let rect = pane::clear_overlay(
                frame,
                area,
                Placement::Center {
                    width: 70,
                    height: 20,
                },
            );
            chooser.render(frame, rect, self.configuration.theme());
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
        if let Some(chooser) = &mut self.chooser {
            match chooser.event(event, Instant::now()).message() {
                Some(ChoiceResult::Accept(id)) => {
                    self.chooser = None;
                    self.focus_pane(id);
                }
                Some(ChoiceResult::Close) => self.chooser = None,
                _ => (),
            }
            return true;
        }
        self.widget_event(event)
    }
    fn tick(&mut self, _: Instant) -> bool {
        let mut changed = false;
        while let Ok(reply) = self.directory_worker.replies.try_recv() {
            if let Some(visit) = self.router.screen_mut(reply.job.visit)
                && visit
                    .state
                    .listing
                    .complete(reply.job.request, reply.result)
            {
                visit.state.project();
                changed = true;
            }
        }
        while let Ok(reply) = self.preview_worker.replies.try_recv() {
            if let Some(visit) = self.router.screen_mut(reply.job.visit) {
                changed |= visit
                    .state
                    .preview
                    .complete(reply.job.request, reply.result);
            }
        }
        self.sync_preview();
        if let Some(result) = self.config_editor.poll(&self.definition) {
            changed = true;
            match result {
                Ok(true) => {
                    if let Some(w) = &self.watcher {
                        w.request_reload();
                    }
                }
                Err(e) => self.error = Some(e.to_string()),
                _ => (),
            }
        }
        if let Some(result) = self.watcher.as_mut().and_then(ConfigWatcher::take_update) {
            changed = true;
            match result {
                Ok(reload) => self.pending = Some(reload.configuration),
                Err(e) => {
                    self.pending = None;
                    self.error = Some(e.to_string());
                }
            }
        }
        if let Some(config) = self.configuration.take_update() {
            self.pending = Some(config);
        }
        if !self.configuration.active()
            && !self.context().mode.is_text()
            && self.chooser.is_none()
            && let Some(config) = self.pending.take()
        {
            self.error = self.apply_config(config).err();
            changed = true;
        }
        changed
            || self.router.current().state.listing.loading()
            || self.router.current().state.preview.loading()
    }
    fn finished(&self) -> bool {
        self.quit
    }
    fn capture_mouse(&self) -> bool {
        true
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.file_editor.take().or_else(|| {
            self.config_editor
                .take_command()
                .map(myr::editor::Request::from_environment)
        })
    }
    fn editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        if self.editing_file {
            self.editing_file = false;
            self.error = match result {
                Ok(status) if status.success() => None,
                Ok(status) => Some(format!("Editor exited with {status}")),
                Err(e) => Some(e.to_string()),
            };
            self.refresh();
        } else {
            self.error = self
                .config_editor
                .finish(&self.definition, result)
                .err()
                .map(|e| e.to_string());
            if let Some(w) = &self.watcher {
                w.request_reload();
            }
        }
    }
    fn editor_notice(&mut self, message: &str) {
        self.error = Some(message.into());
    }
}
fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myr-files"))
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut directory = None;
    let mut demo = false;
    let mut config = config_dir().map(|p| p.join("ui.myr"));
    let mut bookmarks = config_dir().map(|p| p.join("bookmarks.json"));
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--demo") => demo = true,
            Some("--no-config") => {
                config = None;
                bookmarks = None;
            }
            Some("--config") => {
                config = Some(args.next().ok_or("--config requires a path")?.into())
            }
            Some("--bookmarks") => {
                bookmarks = Some(args.next().ok_or("--bookmarks requires a path")?.into())
            }
            Some("--help" | "-h") => {
                println!(
                    "myr-files [DIRECTORY] [--demo] [--config PATH | --no-config] [--bookmarks PATH]\n\nBrowse directories, inspect files and open regular files in $EDITOR.\n--demo creates a disposable workspace; --no-config disables saved settings/bookmarks.\nUser files: $XDG_CONFIG_HOME/myr-files/ or ~/.config/myr-files/\nPress ? for help; q quits."
                );
                return Ok(());
            }
            Some(flag) if flag.starts_with('-') => {
                return Err(format!("Unknown argument {flag}").into());
            }
            _ if directory.is_none() => directory = Some(PathBuf::from(arg)),
            _ => return Err("Provide one directory".into()),
        }
    }
    if demo && directory.is_some() {
        return Err("Use --demo or a directory, not both".into());
    }
    let demo = if demo { Some(fs::demo()?) } else { None };
    let directory = demo
        .as_ref()
        .map(|d| d.path().to_owned())
        .or(directory)
        .unwrap_or(std::env::current_dir()?);
    let directory = std::fs::canonicalize(directory)?;
    if !directory.is_dir() {
        return Err("Expected a directory".into());
    }
    if demo.is_some() {
        bookmarks = None;
    }
    let demo_root = demo.as_ref().map(|_| directory.clone());
    let mut app = App::new(directory, config, bookmarks)?;
    app.demo_root = demo_root;
    terminal::run(&mut app)?;
    Ok(())
}

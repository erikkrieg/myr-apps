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
    layout::{Constraint, Layout, Size},
    widgets::Paragraph,
};
use myr::{
    actions::ActionCatalog,
    crossterm::event::{Event, KeyEventKind},
    focus::{Context, PaneId},
    interaction::{InputResult, UtilityIntent, UtilityMessage, UtilityPanes},
    keys::Action,
    layout::{
        self, ConfigRuntime, ConfigView, Configuration, ScreenNavigation, ScreenSession,
        WatchOptions,
    },
    loading::LoadStatus,
    pane::{self, Pane, PaneHost, PaneRender},
    screen::{Router, ScreenCatalog},
    table::TableWidget,
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::Event as WidgetEvent,
};
use routes::{Catalog, Directory};
use std::{error::Error, path::PathBuf, sync::Arc, time::Instant};
use views::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorOwner {
    File,
    Configuration,
}

struct App {
    configuration: ConfigRuntime,
    screens: ScreenSession,
    host: PaneHost<()>,
    router: Router<Directory, DirectoryView>,
    directory_worker: worker::Worker<DirectoryUpdate, Option<Arc<Listing>>>,
    preview_worker: worker::Worker<Preview>,
    bookmarks: fs::Bookmarks,
    bookmark_table: TableWidget<PathBuf>,
    bookmark_path: Option<PathBuf>,
    utilities: UtilityPanes,
    terminal_size: Size,
    pending_file: Option<fs::Entry>,
    editor_owner: Option<EditorOwner>,
    error: Option<String>,
    hint: Option<&'static str>,
    quit: bool,
    demo_root: Option<PathBuf>,
}
impl App {
    fn new(
        directory: PathBuf,
        config_path: Option<PathBuf>,
        bookmark_path: Option<PathBuf>,
    ) -> Result<Self, Box<dyn Error>> {
        let mut runtime = ConfigRuntime::load(
            config::definition()?,
            config_path.clone(),
            Some(WatchOptions {
                allow_initial_missing: true,
                ..Default::default()
            }),
            std::env::var_os("NO_COLOR").is_none(),
        )?;
        let mut error = runtime.take_error().map(|e| e.to_string());
        let configuration = runtime.configuration();
        let theme = configuration.theme(std::env::var_os("NO_COLOR").is_none());
        let router = Router::new(Directory(directory), &Catalog)?;
        let screens = ScreenSession::new(&router, configuration, |_, screen| {
            config::screen_setup(screen, config_path.is_some())
        })?;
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
        let mut app = Self {
            configuration: runtime,
            screens,
            host: PaneHost::default(),
            router,
            directory_worker: worker::Worker::new("directory-reader", DirectoryUpdate::read)?,
            preview_worker: worker::Worker::new("file-preview", |path, ()| views::preview(path))?,
            bookmark_table: views::bookmarks(&bookmarks.paths),
            bookmarks,
            bookmark_path,
            utilities: UtilityPanes::new(HELP, COMMANDS, FILES, theme)?,
            terminal_size: Size::default(),
            pending_file: None,
            editor_owner: None,
            error,
            hint: None,
            quit: false,
            demo_root: None,
        };
        app.configure_widgets()?;
        app.refresh();
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.screens.focus).context().pane
    }
    fn context(&mut self) -> Context {
        self.configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .context(|id| {
                content::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.bookmark_table,
                    &mut self.utilities,
                )
            })
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let actions = self
            .configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .active(|id| {
                content::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.bookmark_table,
                    &mut self.utilities,
                )
            })
            .expect("Valid browser bindings")
            .actions(&self.screens.actions);
        self.configuration.session().actions(actions)
    }
    fn update_utilities(&mut self) -> ActionCatalog {
        let source = self.active();
        let actions = self.current_actions();
        if let Err(error) = self.utilities.refresh(
            source,
            &actions,
            ["Focused pane", "Directory", "Application"],
            self.configuration.session().theme(),
        ) {
            self.error = Some(error);
        }
        actions
    }
    fn focus_pane(&mut self, id: PaneId) {
        self.update_utilities();
        self.host.open(
            id,
            self.screens.screen.layout(),
            self.terminal_size,
            &mut self.screens.focus,
        );
        self.screens.input.reset();
    }
    fn prepare_widgets(
        &self,
        screen: &layout::ResolvedScreen,
    ) -> Result<impl FnOnce(&mut Self) + use<>, layout::Error> {
        use myr::Widget;

        let files = *screen.prepare_widget(FILES, &self.router.current().state.files)?;
        for visit in self.router.history().filter(|visit| !visit.is_current) {
            screen.prepare_widget(FILES, &visit.screen.state.files)?;
        }
        let bookmarks = *screen.prepare_widget(BOOKMARKS, &self.bookmark_table)?;
        Ok(move |app: &mut Self| {
            for visit in app.router.screens_mut() {
                visit.state.files.configure(&files);
            }
            app.bookmark_table.configure(&bookmarks);
        })
    }
    fn configure_widgets(&mut self) -> Result<(), layout::Error> {
        let apply = self.prepare_widgets(&self.screens.screen)?;
        apply(self);
        Ok(())
    }
    fn apply_config(&mut self, configuration: Configuration) -> Result<(), String> {
        let screen = configuration
            .screen("browser")
            .ok_or("Missing browser screen")?;
        let apply = self.prepare_widgets(screen).map_err(|e| e.to_string())?;
        let has_config = self.configuration.path().is_some();
        self.screens
            .refresh(&self.router, &configuration, |_, screen| {
                config::screen_setup(screen, has_config)
            })?;
        apply(self);
        self.configuration.publish(configuration);
        Ok(())
    }
    fn refresh(&mut self) {
        let visit = self.router.current_id();
        let path = self.router.current().route().0.clone();
        let state = &mut self.router.current_mut().state;
        let request = state.listing.begin();
        let job = worker::Job {
            visit,
            request,
            path,
        };
        if let Err(error) = self
            .directory_worker
            .submit(job, state.listing.value().cloned())
        {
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
        state.reset_preview();
        if let Some(path) = selected {
            let request = state.preview.begin();
            let job = worker::Job {
                visit,
                request,
                path: path.to_path_buf(),
            };
            if let Err(error) = self.preview_worker.submit(job, ()) {
                state.preview.complete(request, Err(error));
            }
        }
    }
    fn change_visit(&mut self, navigation: ScreenNavigation<Directory>) {
        self.host.close(&mut self.screens.focus);
        let has_config = self.configuration.path().is_some();
        match self.screens.navigate(
            &mut self.router,
            navigation,
            &Catalog,
            self.configuration.configuration(),
            &self.host,
            |_, screen| config::screen_setup(screen, has_config),
        ) {
            Ok(true) => {
                self.configure_widgets().expect("Validated settings");
                self.refresh();
            }
            Ok(false) => (),
            Err(error) => self.error = Some(error),
        }
    }
    fn navigate(&mut self, directory: Directory) {
        if self.router.current().route() == &directory {
            self.focus_pane(FILES);
        } else {
            self.change_visit(ScreenNavigation::Goto(directory));
        }
    }
    fn open(&mut self, path: PathBuf) {
        if self.active() == BOOKMARKS
            || self
                .router
                .current()
                .state
                .entry(&path)
                .is_some_and(|entry| entry.kind == fs::Kind::Directory)
        {
            self.navigate(Directory(path));
        } else {
            self.focus_pane(PREVIEW);
        }
    }
    fn edit_file(&mut self) {
        if self.pending_file.is_some() || self.editor_owner == Some(EditorOwner::File) {
            self.error = Some("A file edit is already pending or open".into());
            return;
        }
        let Some(entry) = self.router.current().state.selected() else {
            return;
        };
        if entry.kind != fs::Kind::File {
            self.hint = Some("Select a regular file to open in $EDITOR");
            return;
        }
        self.pending_file = Some(entry.clone());
    }
    fn next_editor_request(
        &mut self,
        editor: impl FnOnce() -> std::io::Result<String>,
    ) -> Option<myr::editor::Request> {
        if self.editor_owner.is_some() {
            return None;
        }
        if let Some(request) = self.configuration.take_editor_request() {
            self.editor_owner = Some(EditorOwner::Configuration);
            return Some(request);
        }
        let entry = self.pending_file.take()?;
        if let Err(error) = entry.verify_edit_target() {
            self.error = Some(format!(
                "Cannot edit {}: {error}. Refresh with r.",
                entry.name
            ));
            return None;
        }
        let command = editor().and_then(|value| myr::editor::command(&value, &entry.path));
        match command {
            Ok(command) => {
                self.editor_owner = Some(EditorOwner::File);
                Some(myr::editor::Request::from_environment(command))
            }
            Err(error) => {
                self.error = Some(error.to_string());
                None
            }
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
        if self.configuration.session_mut().action(action)
            || self.host.navigate(&mut self.screens.focus, action)
        {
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
            Action::Back => self.change_visit(ScreenNavigation::Back),
            Action::Forward => self.change_visit(ScreenNavigation::Forward),
            Action::Custom("refresh") => self.refresh(),
            Action::Custom("hidden") => {
                self.router.current_mut().state.toggle_hidden();
                self.sync_preview();
            }
            Action::Custom("bookmark") => self.toggle_bookmark(),
            Action::Custom("editFile") => self.edit_file(),
            Action::Custom(command)
                if command == "discardConfig" || command.starts_with("edit") =>
            {
                let pane = self.active();
                self.error = self
                    .configuration
                    .edit_command(command, self.screens.screen.name(), pane.0)
                    .err()
                    .map(|e| e.to_string());
            }
            _ => (),
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let result = self
            .configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .event(event, Instant::now(), |id| {
                content::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.bookmark_table,
                    &mut self.utilities,
                )
            });
        if !matches!(result, Ok(InputResult::Ignored)) {
            self.hint = None;
        }
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled) => (),
            Ok(InputResult::Action(action, _)) => self.action(action),
            Ok(InputResult::Message(Message::Open(path))) => self.open(path),
            Ok(InputResult::Message(Message::Utility(result))) => self.utility_result(result),
            Ok(InputResult::Focus(id, mouse)) => {
                self.focus_pane(id);
                self.widget_event(WidgetEvent::Mouse(mouse));
            }
            Err(error) => self.error = Some(error),
        }
        self.sync_preview();
        true
    }
    fn utility_result(&mut self, message: UtilityMessage) {
        let intent = match self
            .configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .complete_utility(
                &mut self.utilities,
                message,
                self.screens.screen.layout(),
                self.terminal_size,
            ) {
            Ok(intent) => intent,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        match intent {
            Some(UtilityIntent::Invocation(Action::Custom("cd"), path)) => {
                match Catalog.resolve(&path, self.router.current().route()) {
                    Ok(route) => self.navigate(route),
                    Err(error) => self.error = Some(error),
                }
            }
            Some(UtilityIntent::Action(action) | UtilityIntent::Invocation(action, _)) => {
                self.widget_event(WidgetEvent::Action(action, 1));
            }
            None => (),
        }
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screens.screen.pane(id) else {
            return;
        };
        if let Some(result) = render.draw_builtin(
            frame,
            settings,
            self.configuration.session_mut(),
            Some(&mut self.utilities),
        ) {
            if let Err(error) = result {
                self.error = Some(error.to_string());
            }
            return;
        }
        let area = presentation.area;
        let theme = presentation.theme;
        let state = &mut self.router.current_mut().state;
        let mut pane = Pane::from_definition(PANES.get(id))
            .with_title(&settings.title.value)
            .focused(presentation.focused)
            .active(presentation.active);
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
                let mut text = FileText::new(id, state);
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
            session: self.configuration.session_mut(),
            screen: &self.screens.screen,
            host: &mut self.host,
            focus: &mut self.screens.focus,
            terminal: self.terminal_size,
            input: &mut self.screens.input,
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
        let path = self.router.current().route();
        let label = self
            .demo_root
            .as_ref()
            .and_then(|root| path.0.strip_prefix(root).ok())
            .map(|relative| format!("demo / {}", fs::path_label(relative)))
            .unwrap_or_else(|| self.router.title(&Catalog));
        let mut title = self
            .theme()
            .line(format!("myr files · {label}"), Role::Strong);
        if title.width() > usize::from(area.width)
            && let Some((_, leaf)) = label.rsplit_once(std::path::MAIN_SEPARATOR)
        {
            title = self
                .theme()
                .line(format!("myr files · …/{leaf}"), Role::Strong);
        }
        let mut header = vec![myr::table::clip(&title, usize::from(area.width))];
        if let Some(message) = self.error.as_deref().or(self.hint) {
            header.push(self.theme().line(message.to_owned(), Role::Negative));
        }
        frame.render_widget(Paragraph::new(header), rows[0]);
        let panes = self.host.prepare(
            &self.screens.screen,
            self.terminal_size,
            rows[1],
            &mut self.screens.focus,
        );
        if let Some(error) = panes.error() {
            frame.render_widget(
                Paragraph::new(format!("Resize: {error}"))
                    .wrap(myr::ratatui::widgets::Wrap { trim: true }),
                rows[1],
            );
        }
        let actions = self.update_utilities();
        let context = self.context();
        let entered = context.mode != myr::focus::Mode::Pane;
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane)
        });
        let status = {
            let state = &self.router.current().state;
            let listing = state.listing.value();
            let mut text = self.screens.input.mode_label(context).to_string();
            if let Some(listing) = listing {
                let count = listing.entries.len();
                let dotfiles = if state.show_hidden { "shown" } else { "hidden" };
                let noun = if count == 1 { "entry" } else { "entries" };
                text.push_str(&format!(" · {count} {noun} · dotfiles {dotfiles}"));
            }
            let bindings = actions.bindings();
            let mut hint = |action, label: &str| {
                if let Some(binding) = bindings.iter().find(|b| b.action == action) {
                    text.push_str(&format!(" · {} {label}", binding.key_label()));
                }
            };
            hint(Action::Help, "help");
            let files = &state.files.session.picker;
            if context.pane == BOOKMARKS && self.bookmarks.paths.is_empty() {
                hint(Action::Custom("bookmark"), "bookmark directory");
            } else if context.pane == FILES
                && files.rows.ids().is_empty()
                && listing.is_some_and(|l| l.entries.len() > files.items().len())
            {
                hint(Action::Custom("hidden"), "show dotfiles");
            }
            self.theme().line(text, Role::Muted)
        };
        frame.render_widget(Paragraph::new(status), rows[2]);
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
        while let Ok(reply) = self.directory_worker.replies.try_recv() {
            if let Some(visit) = self.router.screen_mut(reply.job.visit)
                && visit.state.complete(reply.job.request, reply.result)
            {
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
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.configuration.poll(ready) {
            self.error = result
                .map_err(|e| e.to_string())
                .and_then(|config| self.apply_config(config))
                .err();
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
        self.next_editor_request(myr::editor::environment)
    }
    fn editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        match self.editor_owner.take() {
            Some(EditorOwner::File) => {
                self.error = match result {
                    Ok(status) if status.success() => None,
                    Ok(status) => Some(format!("Editor exited with {status}")),
                    Err(e) => Some(e.to_string()),
                };
                self.refresh();
            }
            Some(EditorOwner::Configuration) => {
                self.error = self
                    .configuration
                    .editor_finished(result)
                    .err()
                    .map(|e| e.to_string());
            }
            None => (),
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
    let mut directory = None;
    let mut demo = false;
    let mut config = config_dir().map(|p| p.join("ui.myr"));
    let mut bookmarks = config_dir().map(|p| p.join("bookmarks.json"));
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
                    "myr-files [DIRECTORY] [--demo] [--config PATH | --no-config] [--bookmarks PATH]\nmyr-files --export-catalog PATH (create a new file and exit)\n\nBrowse directories, inspect files and open regular files in $EDITOR.\n--demo creates a disposable workspace; --no-config disables saved settings/bookmarks.\nUser files: $XDG_CONFIG_HOME/myr-files/ or ~/.config/myr-files/\nPress ? for help; q quits."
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

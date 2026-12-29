mod config;
mod content;
mod desktop;
mod fs;
mod header;
mod history;
mod preview;
mod routes;
#[cfg(test)]
mod tests;
mod views;
mod yank;

use myr::{
    Widget,
    actions::{ActionCatalog, Hint, hints},
    event::WidgetEvent,
    focus::{Context, Mode, PaneId},
    history::HistoryResult,
    keys::Action,
    layout::{
        ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets, ScreenNavigation,
        ScreenSession,
    },
    navigation::HistoryEntryId,
    render::{Frame, Line},
    request::{LatestWorker, RequestId},
    screen::{Router, ScreenCatalog},
    table::TableWidget,
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    text::search,
};
use preview::Preview;
use routes::{Catalog, Directory};
use std::{error::Error, path::PathBuf, sync::Arc, time::Instant};
use views::*;

#[cfg(feature = "kitty")]
myr_app_picture::register_decoder!(DECODER);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorOwner {
    File,
    Configuration,
}

struct FileRequest {
    visit: HistoryEntryId,
    request: RequestId,
    path: fs::FileId,
}

impl FileRequest {
    fn result<T>(&self, result: std::io::Result<T>) -> Result<T, String> {
        result.map_err(|error| format!("{}: {error}", fs::path_label(&self.path)))
    }
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    router: Router<Directory, DirectoryView>,
    history: history::Visits,
    path_bar: header::PathBar,
    directory_worker: LatestWorker<FileRequest, DirectoryUpdate>,
    preview_worker: LatestWorker<FileRequest, Preview>,
    reader: Arc<preview::Reader>,
    yanks: yank::Yanks,
    opener: desktop::Opener,
    bookmarks: fs::Bookmarks,
    bookmark_table: TableWidget<PathBuf>,
    bookmark_path: Option<PathBuf>,
    pending_file: Option<fs::Entry>,
    editor_owner: Option<EditorOwner>,
    hint: Option<String>,
}
impl App {
    fn new(
        directory: PathBuf,
        config_path: Option<PathBuf>,
        bookmark_path: Option<PathBuf>,
    ) -> Result<Self, Box<dyn Error>> {
        let syntaxes = ConfigArgs::new("myr-files")
            .path
            .filter(|_| config_path.is_some())
            .map(|path| path.with_file_name("syntaxes"));
        let runtime = ConfigRuntime::watched(config::definition()?, config_path)?;
        let router = Router::new(Directory(directory.clone()), &Catalog)?;
        let history = history::Visits::new(history::entries(&router), runtime.session().theme())?;
        let (ui, mut screens) = AppSession::start_with_router(
            runtime,
            &router,
            HELP,
            COMMANDS,
            |_, screen, has_path| config::screen_setup(screen, has_path),
        )?;
        screens
            .input
            .delegate_yank([FILES, PREVIEW, DETAILS, BOOKMARKS]);
        let bookmark_data = bookmark_path
            .as_deref()
            .map(fs::Bookmarks::read)
            .transpose();
        let (bookmarks, bookmark_error) = match bookmark_data {
            Ok(value) => (value.unwrap_or_default(), None),
            Err(error) => (fs::Bookmarks::default(), Some(error)),
        };
        let mut app = Self {
            ui,
            screens,
            router,
            history,
            path_bar: header::PathBar::new(directory),
            directory_worker: LatestWorker::new("directory-reader")?,
            preview_worker: LatestWorker::new("file-preview")?,
            reader: Arc::new(preview::Reader::new(syntaxes)),
            yanks: yank::Yanks::new()?,
            opener: desktop::Opener::new(desktop::PROGRAM),
            bookmark_table: views::bookmarks(&bookmarks.paths),
            bookmarks,
            bookmark_path,
            pending_file: None,
            editor_owner: None,
            hint: None,
        };
        if let Some(error) = bookmark_error {
            let mut message = format!("Cannot read bookmarks: {error}");
            if let Some(config) = app.ui.runtime.take_error() {
                message.push_str(&format!(" · {config}"));
            }
            app.set_error(Some(message));
        }
        app.refresh();
        Ok(app)
    }
    fn demo(root: PathBuf, config: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
        let mut app = Self::new(root.clone(), config, None)?;
        let sample = if cfg!(feature = "kitty") && app.ui.runtime.session().graphics().is_enabled()
        {
            fs::DEMO_IMAGE
        } else {
            "README.md"
        };
        app.router.current_mut().state.select_on_load = Some(root.join(sample).into());
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.ui.host.focus(&self.screens.focus).context().pane
    }
    fn refresh(&mut self) {
        let visit = self.router.current_id();
        let path = fs::FileId::from(self.router.current().route().0.clone());
        let state = &mut self.router.current_mut().state;
        let previous = state.listing.value().cloned();
        let job = FileRequest {
            visit,
            request: state.listing.begin(),
            path: path.clone(),
        };
        self.directory_worker.submit(job, move |cancel| {
            DirectoryUpdate::read(&path, previous, || cancel.check())
        });
        state.previewed = None;
        self.sync_preview();
    }
    fn sync_preview(&mut self) {
        let visit = self.router.current_id();
        let state = &mut self.router.current_mut().state;
        let selected = state.files.rows().current().cloned();
        let graphics = self.ui.runtime.session().graphics().is_enabled()
            && (self.ui.host.floating() == Some(PREVIEW)
                || self.screens.focus.areas().any(|(id, _)| id == PREVIEW));
        let load_pixels = graphics && state.preview.value().is_some_and(Preview::needs_pixels);
        if selected != state.previewed {
            state.previewed = selected.clone();
            state.reset_preview();
        } else if load_pixels {
            state.preview.take();
        } else {
            return;
        }
        if let Some(path) = selected {
            let reader = self.reader.clone();
            let job = FileRequest {
                visit,
                request: state.preview.begin(),
                path: path.clone(),
            };
            self.preview_worker.submit(job, move |cancel| {
                reader.read(&path, graphics, || cancel.check())
            });
        } else {
            self.preview_worker.cancel();
        }
    }
    fn close_navigation_panes(&mut self) {
        self.ui.host.close(&mut self.screens.focus);
        if self.active() == HISTORY && self.screens.focus.areas().any(|(id, _)| id == FILES) {
            self.focus_pane(FILES);
        }
    }
    fn reset_history_pane(&mut self) {
        self.history
            .reset(history::entries(&self.router), self.theme())
            .expect("Router visit IDs are unique");
        if self.router.can_go_back() {
            // Keep Back in view even after a long run of Forward entries.
            self.history
                .event(WidgetEvent::Action(Action::Down, 1), Instant::now());
        }
    }
    fn change_visit(&mut self, navigation: ScreenNavigation<Directory>) {
        self.close_navigation_panes();
        let graphics = self.ui.runtime.session().graphics().is_enabled();
        let previous = self.router.current_id();
        let current = &self.router.current().route().0;
        let child = match &navigation {
            ScreenNavigation::Goto(parent) => current
                .strip_prefix(&parent.0)
                .ok()
                .and_then(|rest| rest.components().next())
                .map(|child| parent.0.join(child).into()),
            _ => None,
        };
        match self.ui.navigate(
            &mut self.screens,
            &mut self.router,
            navigation,
            &Catalog,
            |_, screen, has_path| config::screen_setup(screen, has_path),
            |visit, settings| {
                settings.configure(content::Widgets {
                    visit,
                    path_bar: &mut self.path_bar,
                    graphics,
                    bookmarks: &mut self.bookmark_table,
                    history: &mut self.history,
                })
            },
        ) {
            Ok(true) => {
                // Revisiting a directory always schedules fresh reads.
                if let Some(visit) = self.router.screen_mut(previous) {
                    visit.state.listing.cancel();
                    visit.state.reset_preview();
                }
                self.preview_worker.cancel();
                if let Some(child) = child {
                    self.router.current_mut().state.select_on_load = Some(child);
                }
                self.reset_history_pane();
                self.refresh();
            }
            Ok(false) => (),
            Err(error) => self.set_error(Some(error)),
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
        if self.active() == BOOKMARKS {
            self.navigate(Directory(path));
            return;
        }
        let Some(entry) = self.router.current().state.entry(&path) else {
            return;
        };
        match entry.kind {
            fs::Kind::Directory => self.navigate(Directory(path)),
            fs::Kind::File => {
                let error = self.opener.open(entry).err();
                self.set_error(error);
            }
            fs::Kind::Link | fs::Kind::Other => {
                self.hint = Some("Select a directory or a regular file to open".into());
            }
        }
    }
    fn edit_file(&mut self) {
        if self.pending_file.is_some() || self.editor_owner == Some(EditorOwner::File) {
            self.set_error(Some("A file edit is already pending or open".into()));
            return;
        }
        let Some(entry) = self.router.current().state.selected() else {
            return;
        };
        if entry.kind != fs::Kind::File {
            self.hint = Some("Select a regular file to open in $EDITOR".into());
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
        if let Some(request) = self.ui.runtime.take_editor_request() {
            self.editor_owner = Some(EditorOwner::Configuration);
            return Some(request);
        }
        let entry = self.pending_file.take()?;
        if let Err(error) = entry.verify_listed_file() {
            self.set_error(Some(format!(
                "Cannot edit {}: {error}. Refresh with r.",
                entry.name
            )));
            return None;
        }
        let command = editor().and_then(|value| myr::editor::command(&value, &entry.path));
        match command {
            Ok(command) => {
                self.editor_owner = Some(EditorOwner::File);
                Some(myr::editor::Request::from_environment(command))
            }
            Err(error) => {
                self.set_error(Some(error.to_string()));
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
                self.set_error(Some(format!("Cannot read bookmarks: {e}")));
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
            self.set_error(Some(format!("Cannot save bookmarks: {e}")));
            return;
        }
        let (table, items) = views::bookmark_rows(&next.paths);
        self.bookmark_table
            .replace_items(table, items)
            .expect("Unique bookmark paths");
        self.bookmarks = next;
    }

    fn footer(&self, context: Context, actions: &ActionCatalog, width: u16) -> Line<'static> {
        let state = &self.router.current().state;
        let listing = state.listing.value();
        let visible = state.files.rows().ids();
        let searching_text = context.pane == PREVIEW
            && (context.mode == Mode::Filter
                || actions
                    .entries
                    .iter()
                    .any(|entry| entry.action == search::FORWARD));
        let mut text = self.screens.input.mode_label(context).to_string();
        if context.pane == HISTORY {
            let count = self.router.history().count();
            let noun = if count == 1 { "visit" } else { "visits" };
            text.push_str(&format!(" · {count} {noun}"));
        } else if listing.is_some() && !searching_text {
            let count = visible.len();
            let dotfiles = if state.show_hidden { "shown" } else { "hidden" };
            let noun = if count == 1 { "entry" } else { "entries" };
            text.push_str(&format!(" · {count} {noun} · dotfiles {dotfiles}"));
        }
        let theme = self.theme();
        if let Some(standard) = self.ui.standard_hints(context) {
            return actions.hint_line(theme, width, &text, standard);
        }
        let image = state.preview.value().is_some_and(Preview::is_picture);
        let copy = match context.pane {
            PREVIEW if image => "copy image",
            PREVIEW => "copy contents",
            DETAILS => "copy details",
            _ => "copy path",
        };
        if searching_text {
            let local = [hints::HELP, (Action::Yank, copy)];
            return actions.hint_groups(theme, width, &text, &[hints::TEXT_SEARCH, &local]);
        }
        let row: &[Hint<'_>] = if context.pane == HISTORY
            && context.mode == Mode::Normal
            && self.history.selected().is_none()
        {
            &[hints::FILTER, (Action::Escape, "return")]
        } else if context.pane == HISTORY && context.mode == Mode::Normal {
            &[
                (Action::Accept, "jump"),
                (Action::Escape, "return"),
                hints::HELP,
            ]
        } else if context.pane == BOOKMARKS && self.bookmarks.paths.is_empty() {
            &[
                hints::HELP,
                (Action::Custom("bookmark"), "bookmark directory"),
            ]
        } else if context.pane == FILES
            && visible.is_empty()
            && listing.is_some_and(|l| l.entries.len() > state.files.session.picker.items().len())
        {
            &[hints::HELP, (Action::Custom("hidden"), "show dotfiles")]
        } else if context.pane == FILES
            && context.mode == Mode::Normal
            && state
                .selected()
                .is_some_and(|entry| entry.kind == fs::Kind::File)
        {
            if image {
                &[
                    hints::HELP,
                    (Action::Accept, "open"),
                    (Action::Yank, copy),
                    (Action::Custom("graphics"), "toggle image"),
                ]
            } else {
                &[hints::HELP, (Action::Accept, "open"), (Action::Yank, copy)]
            }
        } else if image && context.pane == PREVIEW {
            &[
                hints::HELP,
                (Action::Yank, copy),
                (Action::Custom("graphics"), "toggle image"),
            ]
        } else if matches!(context.pane, FILES | PREVIEW | DETAILS | BOOKMARKS) {
            &[hints::HELP, (Action::Yank, copy)]
        } else {
            &[hints::HELP]
        };
        actions.hint_line(theme, width, &text, row)
    }
}
impl Reloadable for App {
    fn reconfigure(&mut self, candidate: &Configuration) -> Result<(), String> {
        let screen = candidate
            .screen("browser")
            .ok_or("Missing browser screen")?;
        let bookmarks = *screen
            .prepare_widget(BOOKMARKS, &self.bookmark_table)
            .map_err(|error| error.to_string())?;
        let history = *screen
            .prepare_widget(HISTORY, &self.history)
            .map_err(|error| error.to_string())?;
        let has_config = self.ui.runtime.path().is_some();
        self.screens.refresh_visits(
            &mut self.router,
            candidate,
            |_, screen| config::screen_setup(screen, has_config),
            |visit, screen| {
                let files = *screen.prepare_widget(FILES, &visit.files)?;
                Ok(move |directory: &mut DirectoryView| directory.files.configure(&files))
            },
        )?;
        self.bookmark_table.configure(&bookmarks);
        self.history.configure(&history);
        Ok(())
    }
}

impl ConfiguredApplication for App {
    type Message = content::Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui.screen_controls(
            &mut self.screens,
            "Directory",
            content::Widgets {
                visit: self.router.current_mut(),
                path_bar: &mut self.path_bar,
                graphics: self.ui.runtime.session().graphics().is_enabled(),
                bookmarks: &mut self.bookmark_table,
                history: &mut self.history,
            },
        )
    }

    fn message(&mut self, message: Self::Message) {
        match message {
            content::Message::Open(path) => self.open(path),
            content::Message::History(HistoryResult::Jump(id))
                if id != self.router.current_id() =>
            {
                self.change_visit(ScreenNavigation::Jump(id));
            }
            content::Message::History(_) => self.close_navigation_panes(),
        }
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        if let Some(target) = yank::Target::resolve(self.active(), action) {
            self.yank(target);
            return true;
        }
        match action {
            Action::Parent | Action::Escape if self.ui.host.floating().is_none() => {
                if self.active() != FILES && self.screens.focus.areas().any(|(id, _)| id == FILES) {
                    self.focus_pane(FILES);
                } else {
                    self.change_visit(ScreenNavigation::Back);
                }
            }
            Action::Custom("directoryUp") => {
                if let Some(parent) = Catalog.parent(self.router.current().route()) {
                    self.navigate(parent);
                }
            }
            Action::Custom("directoryDown") => {
                if let Some(entry) = self.router.current().state.selected()
                    && entry.kind == fs::Kind::Directory
                {
                    self.navigate(Directory(entry.path.to_path_buf()));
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
            _ => return false,
        }
        true
    }

    fn on_command(&mut self, action: Action, path: String) {
        if action != Action::Custom("cd") {
            self.set_error(Some("Unexpected command arguments".into()));
            return;
        }
        match Catalog.resolve(&path, self.router.current().route()) {
            Ok(route) => self.navigate(route),
            Err(error) => self.set_error(Some(error)),
        }
    }

    fn input_handled(&mut self) {
        self.hint = None;
        self.yanks.dismiss();
    }

    fn on_input(&mut self, event: WidgetEvent) -> bool {
        if let Some(path) = self.path_bar.clicked(&event)
            && self.ui.host.floating().is_none()
            && self.controls().context().mode == Mode::Normal
            && !self.router.current().state.files.overlay_active()
        {
            self.navigate(Directory(path));
            return true;
        }
        let browsing = (self.active() == HISTORY).then(|| self.router.current_id());
        let handled = self.widget_event(event);
        if handled {
            if browsing == Some(self.router.current_id())
                && self.active() != HISTORY
                && self.ui.host.floating().is_none()
            {
                self.reset_history_pane();
            }
            self.sync_preview();
        }
        handled
    }

    fn use_background_output(&self) -> bool {
        cfg!(feature = "kitty")
    }

    fn render(&mut self, frame: &mut Frame) {
        let screen = self.prepare_screen(frame, 1, None);
        let actions = self.current_actions();
        let context = self.controls().context();
        let header = self.header(context, screen.header);
        frame.render_widget(header, screen.header);
        let context = self.draw_widgets(frame, screen.panes);
        let footer = self.footer(context, &actions, screen.footer.width);
        frame.render_widget(footer, screen.footer);
    }
    fn on_tick(&mut self, _: Instant) -> bool {
        let mut changed = false;
        if let Some((job, result)) = self.directory_worker.poll()
            && let Some(visit) = self.router.screen_mut(job.visit)
        {
            changed |= visit.state.complete(job.request, job.result(result));
        }
        self.sync_preview();
        if let Some((job, result)) = self.preview_worker.poll()
            && let Some(visit) = self.router.screen_mut(job.visit)
        {
            changed |= visit
                .state
                .preview
                .complete(job.request, job.result(result));
            self.sync_preview();
        }
        changed |= self.poll_yanks();
        if let Some(error) = self.opener.poll_error() {
            self.hint = Some(error);
            changed = true;
        }
        changed
            || self.router.current().state.listing.loading()
            || self.router.current().state.preview.loading()
    }
    fn editor_request(&mut self) -> Option<myr::editor::Request> {
        self.next_editor_request(myr::editor::environment)
    }
    fn on_editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        match self.editor_owner.take() {
            Some(EditorOwner::File) => {
                self.set_error(match result {
                    Ok(status) if status.success() => None,
                    Ok(status) => Some(format!("Editor exited with {status}")),
                    Err(e) => Some(e.to_string()),
                });
                self.refresh();
            }
            Some(EditorOwner::Configuration) => {
                let error = self
                    .ui
                    .runtime
                    .editor_finished(result)
                    .err()
                    .map(|e| e.to_string());
                self.set_error(error);
            }
            None => (),
        }
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    #[cfg(feature = "kitty")]
    if args.peek().is_some_and(|arg| arg == preview::HELPER) {
        preview::run_helper();
    }
    if ConfigArgs::export_catalog(&mut args, config::catalog)? {
        return Ok(());
    }
    let mut directory = None;
    let mut demo = false;
    let mut config = ConfigArgs::new("myr-files");
    let mut bookmarks = config
        .path
        .as_ref()
        .map(|p| p.with_file_name("bookmarks.json"));
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            if config.path.is_none() {
                bookmarks = None;
            }
            continue;
        }
        match arg.to_str() {
            Some("--demo") => demo = true,
            Some("--bookmarks") => {
                bookmarks = Some(args.next().ok_or("--bookmarks requires a path")?.into())
            }
            Some("--help" | "-h") => {
                println!(
                    "myr-files [DIRECTORY] [--demo] [--config PATH | --no-config] [--bookmarks PATH]\nmyr-files --export-catalog PATH (create a new file and exit)\n\nPress Enter to enter a directory or open a file with its default app.\nUse l for directories only and e to edit a regular file in $EDITOR.\n--demo creates a disposable workspace; --no-config disables saved settings/bookmarks.\nUser files: $XDG_CONFIG_HOME/myr-files/ or ~/.config/myr-files/\nPress ? for help; q quits."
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
    let mut app = if demo.is_some() {
        App::demo(directory, config.path)?
    } else {
        App::new(directory, config.path, bookmarks)?
    };
    terminal::run_configured(&mut app)?;
    Ok(())
}

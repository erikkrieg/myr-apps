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
mod worker;
mod yank;

use myr::{
    Widget,
    event::WidgetEvent,
    focus::{Mode, PaneId},
    history::HistoryResult,
    keys::Action,
    layout::{
        self, ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets,
        ScreenNavigation, ScreenSession,
    },
    loading::LoadStatus,
    pane::{self, PaneRender},
    render::{Constraint, Frame, Layout, Paragraph},
    screen::{Router, ScreenCatalog},
    table::TableWidget,
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    text::search,
    theme::Role,
};
use preview::Preview;
use routes::{Catalog, Directory};
use std::{error::Error, path::PathBuf, sync::Arc, time::Instant};
use views::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorOwner {
    File,
    Configuration,
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    router: Router<Directory, DirectoryView>,
    history: history::Visits,
    path_bar: header::PathBar,
    directory_worker: worker::Worker<DirectoryUpdate, Option<Arc<Listing>>>,
    preview_worker: worker::Worker<Preview, bool>,
    yanks: yank::Yanks,
    opener: desktop::Opener,
    bookmarks: fs::Bookmarks,
    bookmark_table: TableWidget<PathBuf>,
    bookmark_path: Option<PathBuf>,
    pending_file: Option<fs::Entry>,
    editor_owner: Option<EditorOwner>,
    error: Option<String>,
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
        let mut runtime = ConfigRuntime::watched(config::definition()?, config_path)?;
        let mut error = runtime.take_error().map(|e| e.to_string());
        let configuration = runtime.configuration();
        let router = Router::new(Directory(directory.clone()), &Catalog)?;
        let history = history::visits(&router, runtime.session().theme());
        let mut screens = ScreenSession::new(&router, configuration, |_, screen| {
            config::screen_setup(screen, runtime.path().is_some())
        })?;
        screens
            .input
            .delegate_yank([FILES, PREVIEW, DETAILS, BOOKMARKS]);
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
            ui: AppSession::new(runtime, HELP, COMMANDS, FILES)?,
            screens,
            router,
            history,
            path_bar: header::PathBar::new(directory),
            directory_worker: worker::Worker::new("directory-reader", DirectoryUpdate::read)?,
            preview_worker: worker::Worker::new("file-preview", preview::reader(syntaxes))?,
            yanks: yank::Yanks::new()?,
            opener: desktop::Opener::new(desktop::PROGRAM),
            bookmark_table: views::bookmarks(&bookmarks.paths),
            bookmarks,
            bookmark_path,
            pending_file: None,
            editor_owner: None,
            error,
            hint: None,
        };
        app.configure_widgets()?;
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
    fn configure_widgets(&mut self) -> Result<(), layout::Error> {
        self.ui.configure_widgets(
            &self.screens.screen,
            content::Widgets {
                directory: &mut self.router.current_mut().state,
                bookmarks: &mut self.bookmark_table,
                history: &mut self.history,
            },
        )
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
            let request = state.preview.begin();
            let job = worker::Job {
                visit,
                request,
                path: path.to_path_buf(),
            };
            if let Err(error) = self.preview_worker.submit(job, graphics) {
                state.preview.complete(request, Err(error));
            }
        }
    }
    fn close_navigation_panes(&mut self) {
        self.ui.host.close(&mut self.screens.focus);
        if self.active() == HISTORY && self.screens.focus.areas().any(|(id, _)| id == FILES) {
            self.focus_pane(FILES);
        }
    }
    fn reset_history_pane(&mut self) {
        self.history = history::visits(&self.router, self.theme());
        self.configure_widgets().expect("Validated settings");
    }
    fn change_visit(&mut self, navigation: ScreenNavigation<Directory>) {
        self.close_navigation_panes();
        let has_config = self.ui.runtime.path().is_some();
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
        match self.screens.navigate(
            &mut self.router,
            navigation,
            &Catalog,
            self.ui.runtime.configuration(),
            &self.ui.host,
            |_, screen| config::screen_setup(screen, has_config),
        ) {
            Ok(true) => {
                // Revisiting a directory always schedules a fresh preview.
                if let Some(visit) = self.router.screen_mut(previous) {
                    visit.state.reset_preview();
                }
                if let Some(child) = child {
                    self.router.current_mut().state.select_on_load = Some(child);
                }
                self.reset_history_pane();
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
        if self.active() == BOOKMARKS {
            self.navigate(Directory(path));
            return;
        }
        let Some(entry) = self.router.current().state.entry(&path) else {
            return;
        };
        match entry.kind {
            fs::Kind::Directory => self.navigate(Directory(path)),
            fs::Kind::File => self.error = self.opener.open(entry).err(),
            fs::Kind::Link | fs::Kind::Other => {
                self.hint = Some("Select a directory or a regular file to open".into());
            }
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
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screens.screen.pane(id) else {
            return;
        };
        let area = presentation.area;
        let theme = presentation.theme;
        let mut pane = presentation.pane_with(settings, PANES.get(id));
        let visit = self.router.current();
        let status = if id == FILES {
            LoadStatus::for_resource(&visit.state.listing)
        } else if id == PREVIEW {
            LoadStatus::for_resource(&visit.state.preview)
        } else {
            None
        };
        if let Some(status) = status {
            pane = pane.title_right(status.line(Instant::now(), theme));
        }
        if id == FILES {
            let path = &visit.route().0;
            let line = self.path_bar.line(path, pane.controls_area(area), theme);
            pane = pane.controls(line);
        }
        let state = &mut self.router.current_mut().state;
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
            HISTORY => {
                if (presentation.active || !self.history.query().is_empty())
                    && let Some(filter) = self.history.controls(theme)
                {
                    pane = pane.title_right(filter);
                }
                pane.with_widget(&mut self.history).draw(frame, area, theme);
            }
            _ => {
                #[cfg(feature = "kitty")]
                let graphics = self.ui.runtime.session().graphics().is_enabled();
                #[cfg(not(feature = "kitty"))]
                let graphics = false;
                #[cfg(feature = "kitty")]
                if id == PREVIEW
                    && graphics
                    && let Some(Preview::Image(picture)) = state.preview.value()
                    && picture.pixels.is_some()
                {
                    pane = pane.title_right(theme.line(picture.label.clone(), Role::Muted));
                }
                let mut content = state.content(id, graphics);
                settings
                    .widget
                    .configure(&mut content)
                    .expect("Validated text settings");
                pane.with_widget(content).draw(frame, area, theme);
            }
        }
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
        self.ui.visit(
            &mut self.screens,
            "Directory",
            content::Widgets {
                directory: &mut self.router.current_mut().state,
                bookmarks: &mut self.bookmark_table,
                history: &mut self.history,
            },
        )
    }

    fn set_error(&mut self, error: Option<String>) {
        self.error = error;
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
            self.error = Some("Unexpected command arguments".into());
            return;
        }
        match Catalog.resolve(&path, self.router.current().route()) {
            Ok(route) => self.navigate(route),
            Err(error) => self.error = Some(error),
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
        let area = frame.area();
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);
        let panes = self.controls().prepare(rows[1]);
        let actions = self.current_actions();
        let context = self.controls().context();
        let header = self.header(context, rows[0]);
        frame.render_widget(Paragraph::new(header), rows[0]);
        if let Some(error) = panes.error() {
            frame.render_widget(
                Paragraph::new(format!("Resize: {error}")).wrap(myr::render::Wrap { trim: true }),
                rows[1],
            );
        }
        let context = self.draw_panes(frame, panes, Self::draw_pane);
        let status = {
            let state = &self.router.current().state;
            let listing = state.listing.value();
            let files = &state.files.session.picker;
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
                let count = files.rows.ids().len();
                let dotfiles = if state.show_hidden { "shown" } else { "hidden" };
                let noun = if count == 1 { "entry" } else { "entries" };
                text.push_str(&format!(" · {count} {noun} · dotfiles {dotfiles}"));
            }
            let image = state.preview.value().is_some_and(Preview::is_picture);
            let copy = match context.pane {
                PREVIEW if image => "copy image",
                PREVIEW => "copy contents",
                DETAILS => "copy details",
                _ => "copy path",
            };
            let hints: &[(Action, &str)] =
                if context.pane == HISTORY && context.mode == Mode::Filter {
                    &[(Action::Accept, "keep filter"), (Action::Escape, "cancel")]
                } else if context.pane == HISTORY
                    && context.mode == Mode::Normal
                    && self.history.selected().is_none()
                {
                    &[(Action::Filter, "filter"), (Action::Escape, "return")]
                } else if context.pane == HISTORY && context.mode == Mode::Normal {
                    &[
                        (Action::Accept, "jump"),
                        (Action::Escape, "return"),
                        (Action::Help, "help"),
                    ]
                } else if context.pane == BOOKMARKS && self.bookmarks.paths.is_empty() {
                    &[
                        (Action::Help, "help"),
                        (Action::Custom("bookmark"), "bookmark directory"),
                    ]
                } else if context.pane == FILES
                    && files.rows.ids().is_empty()
                    && listing.is_some_and(|l| l.entries.len() > files.items().len())
                {
                    &[
                        (Action::Help, "help"),
                        (Action::Custom("hidden"), "show dotfiles"),
                    ]
                } else if context.pane == FILES
                    && context.mode == Mode::Normal
                    && state
                        .selected()
                        .is_some_and(|entry| entry.kind == fs::Kind::File)
                {
                    if image {
                        &[
                            (Action::Help, "help"),
                            (Action::Accept, "open"),
                            (Action::Yank, copy),
                            (Action::Custom("graphics"), "toggle image"),
                        ]
                    } else {
                        &[
                            (Action::Help, "help"),
                            (Action::Accept, "open"),
                            (Action::Yank, copy),
                        ]
                    }
                } else if searching_text && context.mode == Mode::Filter {
                    &[(Action::Accept, "keep search"), (Action::Escape, "cancel")]
                } else if searching_text {
                    &[
                        (search::FORWARD, "find"),
                        (search::BACKWARD, "backward"),
                        (search::NEXT, "next"),
                        (search::PREVIOUS, "previous"),
                        (Action::Help, "help"),
                        (Action::Yank, copy),
                    ]
                } else if image && context.pane == PREVIEW {
                    &[
                        (Action::Help, "help"),
                        (Action::Yank, copy),
                        (Action::Custom("graphics"), "toggle image"),
                    ]
                } else if matches!(context.pane, FILES | PREVIEW | DETAILS | BOOKMARKS) {
                    &[(Action::Help, "help"), (Action::Yank, copy)]
                } else {
                    &[(Action::Help, "help")]
                };
            actions.hint_line(self.theme(), rows[2].width, &text, hints)
        };
        frame.render_widget(Paragraph::new(status), rows[2]);
    }
    fn on_tick(&mut self, _: Instant) -> bool {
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
        changed |= self.poll_config();
        self.sync_preview();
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
                self.error = match result {
                    Ok(status) if status.success() => None,
                    Ok(status) => Some(format!("Editor exited with {status}")),
                    Err(e) => Some(e.to_string()),
                };
                self.refresh();
            }
            Some(EditorOwner::Configuration) => {
                self.error = self
                    .ui
                    .runtime
                    .editor_finished(result)
                    .err()
                    .map(|e| e.to_string());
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
    terminal::run(&mut app)?;
    Ok(())
}

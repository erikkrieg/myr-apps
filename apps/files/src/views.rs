use crate::{
    fs::{self, Entry, FileId, Kind},
    preview::{
        Preview, plain_lines,
        search::{self, Search},
    },
};
use myr::{
    Widget,
    focus::{Context, Kind as PaneKind, Mode, PaneId},
    keys::Binding,
    picker::{Item, Picker},
    render::Frame,
    request::{RequestId, Resource},
    scroll::ScrollState,
    table::{Column, Direction, Table, TableOptions, TableSession, TableWidget},
    text::{SemanticLine, TextSettings, TextView},
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::{
    convert::Infallible,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Instant, SystemTime},
};

pub const FILES: PaneId = PaneId("files");
pub const PREVIEW: PaneId = PaneId("preview");
pub const DETAILS: PaneId = PaneId("details");
pub const HISTORY: PaneId = PaneId("history");
pub const BOOKMARKS: PaneId = PaneId("bookmarks");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub const PANES: myr::pane_hotkeys::PaneSet<7> = myr::pane_set![
    (FILES, "files", 'f'),
    (PREVIEW, "preview", 'v'),
    (DETAILS, "details", 'd'),
    (HISTORY, "history", 'o'),
    (BOOKMARKS, "bookmarks", 'b'),
    (HELP, "help"),
    (COMMANDS, "commands"),
];
pub fn bytes(n: u64) -> String {
    let mut v = n as f64;
    let mut unit = "B";
    for candidate in ["KiB", "MiB", "GiB", "TiB"] {
        if v < 1024.0 {
            break;
        }
        v /= 1024.0;
        unit = candidate;
    }
    if unit == "B" {
        format!("{n} B")
    } else {
        format!("{v:.1} {unit}")
    }
}
fn age_bucket(time: Option<SystemTime>, now: SystemTime) -> Option<(u64, &'static str)> {
    let seconds = now.duration_since(time?).ok()?.as_secs();
    Some(match seconds {
        0..3600 => (seconds / 60, "m"),
        3600..86400 => (seconds / 3600, "h"),
        _ => (seconds / 86400, "d"),
    })
}
fn age(time: Option<SystemTime>, now: SystemTime) -> String {
    match age_bucket(time, now) {
        Some((0, _)) => "just now".into(),
        Some((count, unit)) => format!("{count}{unit} ago"),
        None => "—".into(),
    }
}

fn name_label(entry: &Entry) -> String {
    let mut name = entry.name.clone();
    if entry.kind == Kind::Directory {
        name.push('/');
    }
    name
}
fn name_key(entry: &Entry) -> (bool, Option<String>, FileId) {
    (
        entry.kind != Kind::Directory,
        entry
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_lowercase),
        entry.path.clone(),
    )
}
fn file_size(entry: &Entry) -> Option<u64> {
    (entry.kind == Kind::File).then_some(entry.bytes)
}
fn size_label(entry: &Entry) -> String {
    file_size(entry).map_or_else(|| "—".into(), bytes)
}
fn file_columns<'a>(now: SystemTime) -> Vec<Column<'a, &'a Entry>> {
    vec![
        Column::text("Name", |e: &&Entry| name_label(e).into())
            .role_by(|e| match e.kind {
                Kind::Directory => Role::Accent,
                Kind::Link => Role::Accent2,
                _ => Role::Text,
            })
            .sort_by(|e| name_key(e))
            .default_sort(Direction::Ascending),
        Column::content("Kind", |e: &&Entry| e.kind.label().into())
            .role(Role::Muted)
            .sort_by(|e| e.kind)
            .optional(),
        Column::value("Size", |e: &&Entry| size_label(e).into())
            .sort_by(|e| file_size(e))
            .optional(),
        Column::content("Modified", move |e: &&Entry| age(e.modified, now).into())
            .role(Role::Muted)
            .sort_by(|e| e.modified)
            .optional(),
    ]
}
pub fn file_table(entries: &[Entry], now: SystemTime) -> Table<FileId> {
    Table::new(
        file_columns(now),
        entries.iter().map(|e| (e.path.clone(), e)).collect(),
        None,
    )
    .unwrap()
}
pub fn items(entries: &[Entry], show_hidden: bool) -> Vec<Item<FileId>> {
    entries
        .iter()
        .filter(|e| show_hidden || !e.hidden)
        .map(|e| Item::new(e.path.clone(), &e.name, e.kind.label()))
        .collect()
}
pub fn table_widget<Id: Ord + Clone>(table: Table<Id>, items: Vec<Item<Id>>) -> TableWidget<Id> {
    let mut widget =
        TableWidget::new(TableSession::new(table, Picker::new(items).unwrap()).unwrap());
    widget.configure(&TableOptions {
        activate: true,
        ..Default::default()
    });
    widget
}
pub fn bookmarks(paths: &[PathBuf]) -> TableWidget<PathBuf> {
    table_widget(
        Table::new(
            vec![
                Column::text("Directory", |p: &PathBuf| fs::path_label(p).into())
                    .role(Role::Accent)
                    .sort_by(|p| p.clone())
                    .default_sort(Direction::Ascending),
            ],
            paths.iter().map(|p| (p.clone(), p.clone())).collect(),
            None,
        )
        .unwrap(),
        paths
            .iter()
            .map(|p| Item::new(p.clone(), fs::path_label(p), "Bookmarked directory"))
            .collect(),
    )
    .with_empty_message("No bookmarks shown.")
}
pub struct Listing {
    pub entries: Vec<Entry>,
    observed: SystemTime,
}
pub struct DirectoryUpdate {
    listing: Arc<Listing>,
    table: Option<Table<FileId>>,
}
impl DirectoryUpdate {
    pub fn read(path: &Path, previous: Option<Arc<Listing>>) -> std::io::Result<Self> {
        let entries = fs::list(path)?;
        Ok(Self::prepare(entries, SystemTime::now(), previous))
    }
    fn prepare(entries: Vec<Entry>, observed: SystemTime, previous: Option<Arc<Listing>>) -> Self {
        if let Some(listing) = previous
            && entries == listing.entries
            && entries.iter().all(|entry| {
                age_bucket(entry.modified, listing.observed) == age_bucket(entry.modified, observed)
            })
        {
            return Self {
                listing,
                table: None,
            };
        }
        Self {
            table: Some(file_table(&entries, observed)),
            listing: Arc::new(Listing { entries, observed }),
        }
    }
}

pub struct DirectoryView {
    pub listing: Resource<Arc<Listing>>,
    pub files: TableWidget<FileId>,
    pub preview: Resource<Preview>,
    pub search: Search,
    pub previewed: Option<FileId>,
    pub select_on_load: Option<FileId>,
    preview_scroll: ScrollState,
    details_scroll: ScrollState,
    details: Option<Vec<SemanticLine>>,
    pub show_hidden: bool,
}
impl Default for DirectoryView {
    fn default() -> Self {
        Self {
            listing: Resource::default(),
            files: table_widget(file_table(&[], SystemTime::now()), vec![])
                .with_controls_on_bottom_border()
                .with_empty_message("No files shown."),
            preview: Resource::default(),
            search: Search::default(),
            previewed: None,
            select_on_load: None,
            preview_scroll: ScrollState::default(),
            details_scroll: ScrollState::default(),
            details: None,
            show_hidden: false,
        }
    }
}
impl DirectoryView {
    pub fn selected(&self) -> Option<&Entry> {
        self.entry(self.files.session.picker.rows.current()?)
    }
    pub fn entry(&self, path: &Path) -> Option<&Entry> {
        let entries = &self.listing.value()?.entries;
        let index = entries
            .binary_search_by(|e| e.path.as_os_str().cmp(path.as_os_str()))
            .ok()?;
        entries.get(index)
    }
    pub fn complete(
        &mut self,
        request: RequestId,
        result: Result<DirectoryUpdate, String>,
    ) -> bool {
        let update = match result {
            Ok(update) => update,
            Err(error) => return self.listing.complete(request, Err(error)),
        };
        if !self.listing.complete(request, Ok(update.listing)) {
            return false;
        }
        if let Some(table) = update.table {
            let initial = self.select_on_load.take();
            if let Some(path) = &initial
                && self.entry(path).is_some_and(|entry| entry.hidden)
            {
                self.show_hidden = true;
            }
            self.project(table);
            if let Some(path) = initial {
                self.files.session.picker.rows.select(&path);
            }
            self.details = None;
        }
        true
    }
    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        if self.listing.value().is_some() {
            // Reuse the full listing's cells and ranks. Only picker membership changes.
            let table = std::mem::replace(
                &mut self.files.session.table,
                file_table(&[], SystemTime::now()),
            );
            self.project(table);
        }
    }
    fn project(&mut self, table: Table<FileId>) {
        let listing = self.listing.value().expect("Loaded directory");
        self.files
            .replace_items(table, items(&listing.entries, self.show_hidden))
            .expect("File paths are unique");
    }
    pub fn reset_preview(&mut self) {
        self.preview.take();
        self.search = Search::default();
        self.preview_scroll = ScrollState::default();
        self.details_scroll = ScrollState::default();
        self.details = None;
    }
    pub fn details(&self) -> String {
        let Some(e) = self.selected() else {
            return "Select a file to inspect its metadata.".into();
        };
        let mut text = format!(
            "{}\n\nKind      {}\nSize      {}\nModified  {}\nRead-only {}\n\nPath      {}",
            e.name,
            e.kind.label(),
            bytes(e.bytes),
            age(e.modified, self.listing.value().unwrap().observed),
            if e.readonly { "yes" } else { "no" },
            fs::path_label(&e.path)
        );
        if let Some(target) = &e.link {
            text.push_str(&format!("\nTarget    {}", fs::path_label(target)));
        }
        text
    }
}
pub struct FileView<'a> {
    id: PaneId,
    directory: &'a mut DirectoryView,
    settings: TextSettings,
    #[cfg(feature = "kitty")]
    graphics: bool,
}
impl<'a> FileView<'a> {
    pub fn new(id: PaneId, directory: &'a mut DirectoryView) -> Self {
        Self {
            id,
            directory,
            settings: TextSettings::default(),
            #[cfg(feature = "kitty")]
            graphics: false,
        }
    }

    #[cfg(feature = "kitty")]
    pub fn show_image(&mut self) -> Option<&str> {
        if self.id == PREVIEW
            && let Preview::Image(picture) = self.directory.preview.value()?
            && picture.pixels.is_some()
        {
            self.graphics = true;
            return Some(&picture.label);
        }
        None
    }

    fn shows_picture(&self) -> bool {
        self.id == PREVIEW
            && self
                .directory
                .preview
                .value()
                .is_some_and(Preview::is_picture)
    }
    fn searchable(&self) -> bool {
        self.id == PREVIEW
            && self
                .directory
                .preview
                .value()
                .and_then(Preview::source)
                .is_some()
    }
    fn scroll(&mut self) -> &mut ScrollState {
        if self.id == DETAILS {
            &mut self.directory.details_scroll
        } else {
            &mut self.directory.preview_scroll
        }
    }
}
impl Widget for FileView<'_> {
    type Settings = TextSettings;
    type Message = Infallible;
    fn render(&mut self, frame: &mut Frame, view: View) {
        let state = &mut *self.directory;
        let message;
        let mut text = if self.id == DETAILS {
            if state.details.is_none() {
                state.details = Some(plain_lines(&state.details()));
            }
            TextView::semantic(state.details.as_deref().unwrap(), &mut state.details_scroll)
        } else if let Some(content) = state.preview.value() {
            match content {
                Preview::Text {
                    lines,
                    source: Some(source),
                } if state.search.active() => {
                    return state.search.render(
                        frame,
                        view,
                        source,
                        lines,
                        &mut state.preview_scroll,
                        self.settings.wrap,
                    );
                }
                Preview::Text { lines, .. } => TextView::semantic(lines, &mut state.preview_scroll),
                #[cfg(feature = "kitty")]
                Preview::Image(picture) => return picture.render(frame, view, self.graphics),
            }
        } else {
            message = [if let Some(error) = state.preview.error() {
                SemanticLine::new(error.to_owned(), Role::Negative)
            } else if state.preview.loading() {
                SemanticLine::new("Reading preview…", Role::Text)
            } else {
                SemanticLine::new("Select a file to preview.", Role::Text)
            }];
            TextView::semantic(&message, &mut state.preview_scroll)
        };
        text.configure(&self.settings);
        text.render(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Infallible> {
        if self.shows_picture() {
            return Outcome::Ignored;
        }
        let state = &mut *self.directory;
        if self.id == PREVIEW
            && let Some(source) = state.preview.value().and_then(Preview::source)
            && state.search.handle(
                &event,
                source,
                &mut state.preview_scroll,
                self.settings.wrap,
            )
        {
            return Outcome::Handled;
        }
        TextView::new(&[], self.scroll()).event(event, now)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        if self.shows_picture() {
            return vec![];
        }
        let mut bindings = myr::text::bindings(pane);
        if self.searchable() {
            bindings.extend(search::bindings(pane));
        }
        bindings
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            mode: if self.searchable() && self.directory.search.editing() {
                Mode::Filter
            } else {
                Mode::Normal
            },
            kind: PaneKind::Display,
        })
    }
    fn configure(&mut self, settings: &TextSettings) {
        self.settings = *settings;
    }
}

#[cfg(test)]
mod measurements;

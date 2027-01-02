use crate::{
    fs::{self, Entry, FileId, Kind},
    preview::{Preview, notice_lines},
};
use myr::{
    Widget,
    focus::PaneId,
    picker::Item,
    render::Span,
    request::{RequestId, Resource},
    scroll::ScrollState,
    table::{Column, Direction, TableModel, TableOptions, TableState, TableWidget, Width},
    text::{SemanticLine, TextView},
    theme::Role,
    widget::{WidgetRef, no_message},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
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
                Kind::Directory => Role::Accent3,
                Kind::Link => Role::Accent2,
                _ => Role::Text,
            })
            .sort_by(|e| name_key(e))
            .default_sort(Direction::Ascending)
            .width(Width::Flexible { min: 12 }),
        Column::content("Kind", |e: &&Entry| e.kind.label().into())
            .role(Role::Muted)
            .sort_by(|e| e.kind)
            .optional(),
        Column::value("Size", |e: &&Entry| size_label(e).into())
            .sort_by(|e| file_size(e))
            .optional(),
        Column::value("Modified", move |e: &&Entry| age(e.modified, now).into())
            .role(Role::Muted)
            .sort_by(|e| e.modified)
            .optional(),
    ]
}
fn file_item(entry: &Entry) -> Item<FileId> {
    Item::new(entry.path.clone(), &entry.name, entry.kind.label())
}

pub fn file_table(entries: &[Entry], now: SystemTime) -> TableModel<FileId> {
    TableModel::new(file_columns(now), entries.iter().map(|e| (file_item(e), e)))
        .expect("Unique row per path")
}

pub fn table_widget<Id: Ord + Clone>(model: &TableModel<Id>) -> TableWidget<Id> {
    let mut widget = model.widget().with_controls_on_bottom_border();
    widget.configure(&TableOptions {
        activate: true,
        ..Default::default()
    });
    widget
}
pub fn bookmarks(paths: &[PathBuf]) -> TableWidget<PathBuf> {
    table_widget(&bookmark_rows(paths)).with_empty_message("No bookmarks shown.")
}

pub fn bookmark_rows(paths: &[PathBuf]) -> TableModel<PathBuf> {
    TableModel::new(
        vec![
            Column::text("Directory", |p: &&PathBuf| fs::path_label(p).into())
                .role(Role::Accent)
                .sort_by(|p| (*p).clone())
                .default_sort(Direction::Ascending),
        ],
        paths.iter().map(|p| {
            (
                Item::new(p.clone(), fs::path_label(p), "Bookmarked directory"),
                p,
            )
        }),
    )
    .expect("Unique bookmark paths")
}

pub struct Listing {
    pub entries: Vec<Entry>,
    pub observed: SystemTime,
    all: TableModel<FileId>,
    visible: Option<TableModel<FileId>>,
}
impl Listing {
    fn model(&self, show_hidden: bool) -> &TableModel<FileId> {
        if show_hidden {
            &self.all
        } else {
            self.visible.as_ref().unwrap_or(&self.all)
        }
    }

    pub fn read(
        path: &Path,
        previous: Option<Arc<Listing>>,
        check: impl Fn() -> std::io::Result<()>,
    ) -> std::io::Result<Arc<Self>> {
        let entries = fs::list_checked(path, &check)?;
        check()?;
        Ok(Self::prepare(entries, SystemTime::now(), previous))
    }
    fn prepare(
        entries: Vec<Entry>,
        observed: SystemTime,
        previous: Option<Arc<Listing>>,
    ) -> Arc<Self> {
        if let Some(listing) = previous
            && entries == listing.entries
            && entries.iter().all(|entry| {
                age_bucket(entry.modified, listing.observed) == age_bucket(entry.modified, observed)
            })
        {
            return listing;
        }
        let all = file_table(&entries, observed);
        let visible = entries.iter().any(|entry| entry.hidden).then(|| {
            let items = entries
                .iter()
                .filter(|entry| !entry.hidden)
                .map(file_item)
                .collect();
            TableModel::from_items(all.table().clone(), items)
                .expect("Visible entries belong to the directory")
        });
        Arc::new(Self {
            entries,
            observed,
            all,
            visible,
        })
    }
}

pub struct DirectoryView {
    pub listing: Resource<Arc<Listing>>,
    pub files: TableWidget<FileId>,
    inactive: Option<TableState<FileId>>,
    pub preview: Resource<Preview>,
    notice: SemanticLine,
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
            inactive: None,
            files: table_widget(&file_table(&[], SystemTime::now()))
                .with_empty_message("No files shown."),
            preview: Resource::default(),
            notice: SemanticLine::default(),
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
    pub fn leave(&mut self) {
        self.listing.cancel();
        self.reset_preview();
        self.inactive = self.files.take_state();
    }

    pub fn resume(&mut self) {
        if let Some(saved) = self.inactive.take() {
            self.files
                .restore_state(&saved)
                .expect("Same directory columns");
        }
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.entry(self.files.rows().current()?)
    }
    pub fn entry(&self, path: &Path) -> Option<&Entry> {
        let entries = &self.listing.value()?.entries;
        let index = entries
            .binary_search_by(|e| e.path.as_os_str().cmp(path.as_os_str()))
            .ok()?;
        entries.get(index)
    }
    pub fn complete(&mut self, request: RequestId, result: Result<Arc<Listing>, String>) -> bool {
        let update = match result {
            Ok(update) => update,
            Err(error) => return self.listing.complete(request, Err(error)),
        };
        let unchanged = self
            .listing
            .value()
            .is_some_and(|old| Arc::ptr_eq(old, &update));
        if !self.listing.complete(request, Ok(update)) {
            return false;
        }
        if !unchanged || self.select_on_load.is_some() {
            let initial = self.select_on_load.take();
            if let Some(path) = &initial
                && self.entry(path).is_some_and(|entry| entry.hidden)
            {
                self.show_hidden = true;
            }
            let listing = self.listing.value().expect("Loaded directory");
            self.files
                .replace_model(listing.model(self.show_hidden))
                .expect("File paths are unique");
            if let Some(path) = initial {
                self.files.rows_mut().select(&path);
            }
            self.details = None;
        }
        true
    }
    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        if let Some(listing) = self.listing.value() {
            self.files
                .replace_model(listing.model(self.show_hidden))
                .expect("File paths are unique");
        }
    }
    pub fn reset_preview(&mut self) {
        self.preview.take();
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

    fn detail_lines(&self, path_bar: &crate::header::PathBar) -> Vec<SemanticLine> {
        let Some(e) = self.selected() else {
            return notice_lines("Select a file to inspect its metadata.");
        };
        let path = fs::path_label(&path_bar.relative(&e.path));
        let mut fields = vec![
            ("Name", e.name.clone(), Role::Strong),
            ("Kind", e.format_label(), Role::Text),
            ("Size", size_label(e), Role::Text),
            (
                "Modified",
                age(e.modified, self.listing.value().unwrap().observed),
                Role::Text,
            ),
            (
                "Read-only",
                if e.readonly { "yes" } else { "no" }.into(),
                Role::Text,
            ),
            ("Path", path, Role::Accent3),
        ];
        if let Some(target) = &e.link {
            fields.push(("Target", fs::path_label(target), Role::Accent3));
        }
        fields
            .into_iter()
            .map(|(key, value, role)| {
                SemanticLine::spans([
                    (Span::raw(format!("{key:<11}")), Role::Muted),
                    (Span::raw(value), role),
                ])
                .without_search()
            })
            .collect()
    }

    pub fn content(
        &mut self,
        id: PaneId,
        _graphics: bool,
        path_bar: &crate::header::PathBar,
    ) -> WidgetRef<'_, crate::content::Message> {
        let text = if id == DETAILS {
            if self.details.is_none() {
                self.details = Some(self.detail_lines(path_bar));
            }
            TextView::semantic(self.details.as_deref().unwrap(), &mut self.details_scroll)
        } else {
            let lines = match self.preview.value() {
                Some(Preview::Text { lines }) => lines.as_slice(),
                #[cfg(feature = "kitty")]
                Some(Preview::Image(picture)) => {
                    let image = crate::preview::PictureView {
                        picture,
                        graphics: _graphics,
                    };
                    return WidgetRef::view(image, no_message);
                }
                None => {
                    self.notice = if let Some(error) = self.preview.error() {
                        SemanticLine::new(error.to_owned(), Role::Negative)
                    } else if self.preview.loading() {
                        SemanticLine::new("Reading preview…", Role::Text)
                    } else {
                        SemanticLine::new("Select a file to preview.", Role::Text)
                    }
                    .without_search();
                    std::slice::from_ref(&self.notice)
                }
            };
            TextView::semantic(lines, &mut self.preview_scroll)
        };
        WidgetRef::view(text, no_message)
    }
}

#[cfg(test)]
mod measurements;

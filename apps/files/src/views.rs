use crate::fs::{self, Entry, Kind};
use myr::ratatui::{Frame, text::Line};
use myr::{
    Widget,
    focus::{Context, Kind as PaneKind, Mode, PaneId},
    keys::Binding,
    picker::{Item, Picker},
    request::Resource,
    scroll::ScrollState,
    table::{Column, Direction, Table, TableOptions, TableSession, TableWidget},
    text::{TextSettings, TextView},
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::{
    convert::Infallible,
    path::PathBuf,
    time::{Instant, SystemTime},
};

pub const FILES: PaneId = PaneId("files");
pub const PREVIEW: PaneId = PaneId("preview");
pub const DETAILS: PaneId = PaneId("details");
pub const BOOKMARKS: PaneId = PaneId("bookmarks");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub const PANES: myr::pane_hotkeys::PaneSet<6> = myr::pane_set![
    (FILES, "files", 'f'),
    (PREVIEW, "preview", 'v'),
    (DETAILS, "details", 'd'),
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
fn age(time: Option<SystemTime>) -> String {
    match time.and_then(|t| SystemTime::now().duration_since(t).ok()) {
        Some(d) if d.as_secs() < 60 => "just now".into(),
        Some(d) if d.as_secs() < 3600 => format!("{}m ago", d.as_secs() / 60),
        Some(d) if d.as_secs() < 86400 => format!("{}h ago", d.as_secs() / 3600),
        Some(d) => format!("{}d ago", d.as_secs() / 86400),
        None => "—".into(),
    }
}
pub fn file_table(entries: &[Entry]) -> Table<PathBuf> {
    Table::new(
        vec![
            Column::text("Name", |e: &Entry| {
                format!(
                    "{}{}",
                    e.name,
                    if e.kind == Kind::Directory { "/" } else { "" }
                )
                .into()
            })
            .role_by(|e| match e.kind {
                Kind::Directory => Role::Accent,
                Kind::Link => Role::Accent2,
                _ => Role::Text,
            })
            .sort_by(|e| {
                (
                    e.kind != Kind::Directory,
                    e.name.to_lowercase(),
                    e.path.clone(),
                )
            })
            .default_sort(Direction::Ascending),
            Column::content("Kind", |e: &Entry| e.kind.label().into())
                .role(Role::Muted)
                .sort_by(|e| e.kind)
                .optional(),
            Column::value("Size", |e: &Entry| {
                if e.kind == Kind::File {
                    bytes(e.bytes)
                } else {
                    "—".into()
                }
                .into()
            })
            .sort_by(|e| e.bytes),
            Column::content("Modified", |e: &Entry| age(e.modified).into())
                .role(Role::Muted)
                .sort_by(|e| e.modified)
                .optional(),
        ],
        entries
            .iter()
            .map(|e| (e.path.clone(), e.clone()))
            .collect(),
        None,
    )
    .unwrap()
}
pub fn items(entries: &[Entry]) -> Vec<Item<PathBuf>> {
    entries
        .iter()
        .map(|e| Item::new(e.path.clone(), &e.name, e.kind.label()))
        .collect()
}
pub fn table_widget(table: Table<PathBuf>, items: Vec<Item<PathBuf>>) -> TableWidget<PathBuf> {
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
    .with_empty_message("No bookmarks. Press B to bookmark the current directory.")
}
pub struct DirectoryView {
    pub listing: Resource<Vec<Entry>>,
    pub files: TableWidget<PathBuf>,
    pub preview: Resource<String>,
    pub previewed: Option<PathBuf>,
    pub preview_scroll: ScrollState,
    pub details_scroll: ScrollState,
    pub show_hidden: bool,
}
impl Default for DirectoryView {
    fn default() -> Self {
        Self {
            listing: Resource::default(),
            files: table_widget(file_table(&[]), vec![])
                .with_empty_message("No files match. Use H to toggle hidden files."),
            preview: Resource::default(),
            previewed: None,
            preview_scroll: ScrollState::default(),
            details_scroll: ScrollState::default(),
            show_hidden: false,
        }
    }
}
impl DirectoryView {
    pub fn selected(&self) -> Option<&Entry> {
        let path = self.files.session.picker.rows.current()?;
        self.listing.value()?.iter().find(|e| &e.path == path)
    }
    pub fn project(&mut self) {
        let entries = self
            .listing
            .value()
            .into_iter()
            .flatten()
            .filter(|e| self.show_hidden || !e.hidden)
            .cloned()
            .collect::<Vec<_>>();
        self.files
            .replace_items(file_table(&entries), items(&entries))
            .unwrap();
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
            age(e.modified),
            if e.readonly { "yes" } else { "no" },
            fs::path_label(&e.path)
        );
        if let Some(target) = &e.link {
            text.push_str(&format!("\nTarget    {}", fs::path_label(target)));
        }
        text
    }
}
pub struct FileText<'a> {
    id: PaneId,
    directory: &'a mut DirectoryView,
    settings: TextSettings,
}
impl<'a> FileText<'a> {
    pub fn new(id: PaneId, directory: &'a mut DirectoryView) -> Self {
        Self {
            id,
            directory,
            settings: TextSettings::default(),
        }
    }
    fn scroll(&mut self) -> &mut ScrollState {
        if self.id == DETAILS {
            &mut self.directory.details_scroll
        } else {
            &mut self.directory.preview_scroll
        }
    }
}
impl Widget for FileText<'_> {
    type Settings = TextSettings;
    type Message = Infallible;
    fn render(&mut self, frame: &mut Frame, view: View) {
        let state = &self.directory;
        let text = if self.id == DETAILS {
            std::borrow::Cow::Owned(state.details())
        } else {
            std::borrow::Cow::Borrowed(
                state
                    .preview
                    .error()
                    .or_else(|| state.preview.value().map(String::as_str))
                    .unwrap_or(if state.preview.loading() {
                        "Reading preview…"
                    } else {
                        "Select a file to preview."
                    }),
            )
        };
        let json = self.id == PREVIEW
            && state
                .selected()
                .and_then(|e| e.path.extension())
                .is_some_and(|e| e == "json" || e == "json5");
        let error = self.id == PREVIEW && state.preview.error().is_some();
        let lines = if json && !error {
            myr::json5::highlight(&text, view.theme)
        } else {
            text.lines()
                .map(|line| {
                    view.theme.line(
                        line.to_owned(),
                        if error { Role::Negative } else { Role::Text },
                    )
                })
                .collect::<Vec<Line<'static>>>()
        };
        let settings = self.settings;
        let mut text = TextView::new(&lines, self.scroll());
        text.configure(&settings);
        text.render(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Infallible> {
        TextView::new(&[], self.scroll()).event(event, now)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        myr::text::bindings(pane)
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            mode: Mode::Normal,
            kind: PaneKind::Display,
        })
    }
    fn configure(&mut self, settings: &TextSettings) {
        self.settings = *settings;
    }
}

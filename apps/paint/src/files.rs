use crate::{App, Editor, Ink, views::*};
use myr::{
    Widget,
    crossterm::event::{MouseButton, MouseEventKind},
    focus::{Context, PaneId},
    form::Field,
    keys::{Action, Binding},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        widgets::{Paragraph, Wrap},
    },
    table::{Column, Table, TableOptions, TableSession, TableWidget},
    theme::Role,
    widget::{Event, Outcome, View},
};
use myr_paint::{
    Canvas, color,
    document::{self, Document},
};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

pub const PATH: PaneId = PaneId("path");
#[derive(Clone)]
pub enum Intent {
    Quit,
    New,
    Open(PathBuf),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Decision {
    Save,
    Discard,
    Cancel,
    Replace,
}

pub fn default_directory() -> Result<PathBuf, String> {
    let user = directories::UserDirs::new()
        .ok_or("Cannot find your home folder; use --documents-dir PATH")?;
    Ok(user
        .picture_dir()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| user.home_dir().join("Pictures"))
        .join("Myr Paint"))
}

pub struct FileState {
    pub directory: PathBuf,
    pub path: Option<PathBuf>,
    pub saved: Option<Document>,
    pending: Option<Intent>,
    replace: Option<(PaneId, PathBuf)>,
    pub notice: Option<String>,
    close_after_write: bool,
}
impl FileState {
    pub fn new(canvas: &Canvas, demo: bool, directory: PathBuf) -> Self {
        Self {
            directory,
            path: None,
            saved: (!demo).then(|| Document::capture(canvas, &[])),
            pending: None,
            replace: None,
            notice: None,
            close_after_write: true,
        }
    }
    pub fn dirty(&self, canvas: &Canvas, ink: &Ink) -> bool {
        self.saved
            .as_ref()
            .is_none_or(|doc| !doc.matches(canvas, &ink.custom))
    }
    pub fn cancel(&mut self) {
        self.pending = None;
        self.replace = None;
    }
}

pub fn file_editor(pane: PaneId, path: &str) -> Editor {
    let (button, hint) = match pane {
        OPEN_FILE => (
            "select document",
            "Open a .myrpaint document. Unsaved work is protected.",
        ),
        EXPORT_FILE => (
            "save export",
            ".png / .jpg / .jpeg / .svg · JPEG uses white for empty cells.",
        ),
        _ => (
            "save document",
            ".myrpaint keeps pixels, transparency and custom colors.",
        ),
    };
    Editor::new(vec![Field::new(PATH, "file path", path)], button, hint)
}

pub struct Prompt {
    table: TableWidget<Decision>,
    text: String,
}
impl Prompt {
    pub fn unsaved() -> Self {
        Self::new(
            "Save your work before continuing?",
            &[
                (Decision::Save, "Save work"),
                (Decision::Discard, "Discard changes"),
                (Decision::Cancel, "Cancel"),
            ],
        )
    }
    pub fn overwrite(path: &Path) -> Self {
        Self::new(
            &format!("Replace {}?", path.display()),
            &[
                (Decision::Cancel, "Cancel"),
                (Decision::Replace, "Replace file"),
            ],
        )
    }
    fn new(text: &str, choices: &[(Decision, &str)]) -> Self {
        let table = Table::new(
            vec![Column::text("", |s: &String| s.clone().into()).unsortable()],
            choices.iter().map(|(id, s)| (*id, s.to_string())).collect(),
            None,
        )
        .unwrap()
        .without_header();
        let picker = Picker::new(
            choices
                .iter()
                .map(|(id, s)| Item::new(*id, *s, ""))
                .collect(),
        )
        .unwrap();
        let mut table = TableWidget::new(TableSession::new(table, picker).unwrap());
        table.configure(&TableOptions {
            filtering: false,
            sorting: false,
            activate: true,
            ..Default::default()
        });
        Self {
            table,
            text: text.into(),
        }
    }
}
impl Widget for Prompt {
    type Settings = ();
    type Message = Decision;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.table.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.table.bindings(pane)
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let heading = Rect::new(
            view.area.x,
            view.area.y,
            view.area.width,
            view.area.height.min(3),
        );
        frame.render_widget(
            Paragraph::new(view.theme.line(&self.text, Role::Warning)).wrap(Wrap { trim: false }),
            heading,
        );
        let area = Rect::new(
            view.area.x,
            heading.bottom(),
            view.area.width,
            view.area.height - heading.height,
        );
        self.table.render(frame, View { area, ..view });
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Decision> {
        if matches!(event, Event::Action(Action::Escape | Action::Parent, _)) {
            return Outcome::Message(Decision::Cancel);
        }
        if let Event::Mouse(mouse) = &event
            && mouse.kind == MouseEventKind::Down(MouseButton::Left)
            && let Some(id) = self
                .table
                .session
                .picker
                .rows
                .row_at(Position::new(mouse.column, mouse.row))
        {
            return Outcome::Message(*id);
        }
        self.table.event(event, now)
    }
}
fn path(value: &str, native: bool, base: &Path) -> Result<PathBuf, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Enter a file path".into());
    }
    let mut path = if let Some(rest) = value.strip_prefix("~/") {
        PathBuf::from(std::env::var_os("HOME").ok_or("Cannot expand ~ without HOME")?).join(rest)
    } else {
        PathBuf::from(value)
    };
    if path.is_relative() {
        path = base.join(path);
    }
    if native && !path.is_dir() && path.extension().is_none() {
        path.set_extension("myrpaint");
    }
    Ok(path)
}
impl App {
    pub fn load_document(&mut self, path: PathBuf) -> Result<(), String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let document =
            Document::load(&path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        self.replace_document(document, Some(path));
        Ok(())
    }
    fn replace_document(&mut self, document: Document, path: Option<PathBuf>) {
        let (canvas, custom) = document.restore();
        self.canvas = canvas;
        self.ink = Ink::new();
        self.ink.custom = custom;
        for rgb in &self.ink.custom {
            if !self.ink.colors.iter().any(|(_, c)| c == rgb) {
                self.ink.colors.push((color::hex(*rgb), *rgb));
            }
        }
        self.files.path = path;
        self.files.saved = Some(document);
        self.files.notice = None;
        self.widgets.canvas = Default::default();
        self.widgets.tools = Choices::tools();
        self.widgets.presets = Choices::presets();
        self.refresh_palette();
        self.files.cancel();
    }
    pub fn request_quit(&mut self) {
        self.request_transition(Intent::Quit);
    }
    pub fn request_new(&mut self) {
        self.request_transition(Intent::New);
    }
    fn request_transition(&mut self, intent: Intent) {
        self.canvas.finish();
        if self.files.dirty(&self.canvas, &self.ink) {
            self.files.pending = Some(intent);
            self.widgets.unsaved = Prompt::unsaved();
            self.focus_pane(UNSAVED);
        } else {
            self.continue_with(intent);
        }
    }
    pub fn start_save(&mut self, quit: bool) {
        self.files.pending = quit.then_some(Intent::Quit);
        self.save_current();
    }
    fn save_current(&mut self) {
        self.files.close_after_write = true;
        self.canvas.finish();
        if let Some(path) = self.files.path.clone() {
            self.write_file(SAVE_FILE, path, true);
        } else {
            self.focus_pane(SAVE_FILE);
        }
    }
    pub fn prepare_file_pane(&mut self, id: PaneId) {
        let current = self
            .files
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                self.files
                    .directory
                    .join("untitled.myrpaint")
                    .to_string_lossy()
                    .into_owned()
            });
        match id {
            SAVE_FILE => self.widgets.save = file_editor(id, &current),
            OPEN_FILE => {
                self.files.cancel();
                let directory = self
                    .files
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(&self.files.directory)
                    .to_path_buf();
                if directory == self.files.directory
                    && let Err(error) = std::fs::create_dir_all(&directory)
                {
                    self.widgets.open.editor.error =
                        Some(format!("Cannot create documents folder: {error}"));
                    return;
                }
                self.browse_documents(directory);
            }
            EXPORT_FILE => {
                self.files.cancel();
                self.widgets.export = file_editor(
                    id,
                    &PathBuf::from(current)
                        .with_extension("png")
                        .to_string_lossy(),
                );
            }
            _ => (),
        }
    }
    pub fn submit_file(&mut self, id: PaneId, action: Action) {
        self.files.close_after_write = action != Action::Save;
        let value = match id {
            SAVE_FILE => self.widgets.save.value(PATH),
            OPEN_FILE => self.widgets.open.editor.value(PATH),
            _ => self.widgets.export.value(PATH),
        };
        let base = if id == OPEN_FILE {
            self.widgets.open.directory.as_path()
        } else {
            self.files
                .path
                .as_deref()
                .and_then(Path::parent)
                .unwrap_or(&self.files.directory)
        };
        let path = match path(value, id != EXPORT_FILE, base) {
            Ok(path) => path,
            Err(e) => {
                self.file_error(id, e);
                return;
            }
        };
        if id == OPEN_FILE {
            self.visit_document(path);
        } else {
            let replace = id == SAVE_FILE && self.files.path.as_ref() == Some(&path);
            self.write_file(id, path, replace);
        }
    }
    pub fn browse_documents(&mut self, directory: PathBuf) {
        let listing = (|| -> std::io::Result<_> {
            let directory = std::fs::canonicalize(directory)?;
            let mut entries = Vec::new();
            for entry in std::fs::read_dir(&directory)? {
                let entry = entry?;
                let path = entry.path();
                let metadata = match std::fs::metadata(&path) {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                };
                let folder = metadata.is_dir();
                if folder
                    || (metadata.is_file()
                        && path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("myrpaint")))
                {
                    let name = format!(
                        "{}{}",
                        entry.file_name().to_string_lossy(),
                        if folder { "/" } else { "" }
                    );
                    entries.push((path, name, folder));
                }
            }
            entries.sort_by(|a, b| {
                b.2.cmp(&a.2)
                    .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
                    .then_with(|| a.1.cmp(&b.1))
            });
            let selected = self
                .files
                .path
                .as_ref()
                .and_then(|p| std::fs::canonicalize(p).ok())
                .filter(|p| p.parent() == Some(directory.as_path()))
                .or_else(|| entries.iter().find(|e| !e.2).map(|e| e.0.clone()));
            let mut entries: Vec<_> = entries
                .into_iter()
                .map(|(path, name, _)| (path, name))
                .collect();
            if let Some(parent) = directory.parent() {
                entries.insert(0, (parent.to_path_buf(), "../".into()));
            }
            Ok((directory, entries, selected))
        })();
        match listing {
            Ok((directory, entries, selected)) => {
                self.widgets
                    .open
                    .show_directory(directory, entries, selected.as_deref());
                self.preview_document(self.widgets.open.selected());
            }
            Err(error) => {
                self.widgets.open.editor.error = Some(format!("Cannot browse folder: {error}"))
            }
        }
    }
    pub fn preview_document(&mut self, path: Option<PathBuf>) {
        self.widgets.open.preview = None;
        self.widgets.open.preview_error = None;
        if let Some(path) = path.filter(|p| p.is_file()) {
            match Document::load(&path) {
                Ok(document) => self.widgets.open.preview = Some(document.restore().0),
                Err(error) => {
                    self.widgets.open.preview_error = Some(format!("Cannot preview: {error}"))
                }
            }
        }
    }
    pub fn visit_document(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.browse_documents(path);
            return;
        }
        if let Err(e) = Document::load(&path) {
            self.file_error(OPEN_FILE, format!("Cannot open {}: {e}", path.display()));
            return;
        }
        self.request_transition(Intent::Open(path));
    }
    fn file_error(&mut self, id: PaneId, error: String) {
        match id {
            SAVE_FILE => self.widgets.save.error = Some(error),
            OPEN_FILE => self.widgets.open.editor.error = Some(error),
            _ => self.widgets.export.error = Some(error),
        }
    }
    fn write_file(&mut self, id: PaneId, path: PathBuf, replace: bool) {
        let document = Document::capture(&self.canvas, &self.ink.custom);
        let result = (|| {
            if path.parent() == Some(self.files.directory.as_path()) {
                std::fs::create_dir_all(&self.files.directory)?;
            }
            if id == SAVE_FILE {
                document.save(&path, replace)
            } else {
                document::export(&self.canvas, &path, replace)
            }
        })();
        match result {
            Ok(()) => {
                self.files.replace = None;
                if id == SAVE_FILE {
                    self.files.path = Some(path.clone());
                    self.files.saved = Some(document);
                    self.widgets.save.session.form.mark_saved();
                } else {
                    self.widgets.export.session.form.mark_saved();
                }
                self.files.notice = Some(format!(
                    "{} {}",
                    if id == SAVE_FILE { "Saved" } else { "Exported" },
                    path.display()
                ));
                if self.files.close_after_write || self.files.pending.is_some() {
                    self.focus_pane(CANVAS);
                } else {
                    self.focus_pane(id);
                    let editor = if id == SAVE_FILE {
                        &mut self.widgets.save
                    } else {
                        &mut self.widgets.export
                    };
                    editor.set(PATH, path.to_string_lossy().into_owned());
                    editor.error = None;
                    editor.session.form.mark_saved();
                }
                if id == SAVE_FILE
                    && let Some(intent) = self.files.pending.take()
                {
                    self.continue_with(intent);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                self.widgets.overwrite = Prompt::overwrite(&path);
                self.files.replace = Some((id, path));
                self.focus_pane(OVERWRITE);
            }
            Err(e) => {
                let pending = self.files.pending.take();
                self.focus_pane(id);
                self.files.pending = pending;
                let editor = if id == SAVE_FILE {
                    &mut self.widgets.save
                } else {
                    &mut self.widgets.export
                };
                editor.set(PATH, path.to_string_lossy().into_owned());
                editor.error = Some(format!("Cannot write {}: {e}", path.display()));
            }
        }
    }
    pub fn decide(&mut self, id: PaneId, decision: Decision) {
        if id == OVERWRITE {
            if let Some((pane, path)) = self.files.replace.take() {
                if decision == Decision::Replace {
                    self.write_file(pane, path, true);
                } else {
                    let pending = self.files.pending.take();
                    self.focus_pane(pane);
                    self.files.pending = pending;
                    let editor = if pane == SAVE_FILE {
                        &mut self.widgets.save
                    } else {
                        &mut self.widgets.export
                    };
                    editor.set(PATH, path.to_string_lossy().into_owned());
                }
            }
            return;
        }
        match decision {
            Decision::Save => self.save_current(),
            Decision::Discard => {
                if let Some(intent) = self.files.pending.take() {
                    self.continue_with(intent);
                } else {
                    self.focus_pane(CANVAS);
                }
            }
            _ => {
                self.files.cancel();
                self.focus_pane(CANVAS);
            }
        }
    }
    fn continue_with(&mut self, intent: Intent) {
        match intent {
            Intent::Quit => self.quit = true,
            Intent::New => {
                let document = Document::capture(&Canvas::new(48, 24), &[]);
                self.replace_document(document, None);
                self.focus_pane(CANVAS);
            }
            Intent::Open(path) => match self.load_document(path.clone()) {
                Ok(()) => self.focus_pane(CANVAS),
                Err(error) => {
                    self.focus_pane(OPEN_FILE);
                    self.widgets
                        .open
                        .editor
                        .set(PATH, path.to_string_lossy().into_owned());
                    self.widgets.open.editor.error = Some(error);
                }
            },
        }
    }
}

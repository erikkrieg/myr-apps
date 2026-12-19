use crate::{App, Editor, Ink, preview::Drawing, views::*};
use myr::{
    confirmation::Confirmation, focus::PaneId, form::Field, keys::Action,
    terminal::ConfiguredApplication,
};
use myr_paint::{
    Canvas, color,
    document::{self, Document, Revision},
};
use std::path::{Path, PathBuf};

pub const PATH: PaneId = PaneId("path");
pub enum Intent {
    Quit,
    New,
    Open(Box<Drawing>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Decision {
    Save,
    Discard,
    Cancel,
    Replace,
    SaveAs,
    Reload,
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

struct PendingWrite {
    pane: PaneId,
    path: PathBuf,
    revision: Option<Revision>,
}

pub struct FileState {
    pub directory: PathBuf,
    pub path: Option<PathBuf>,
    pub saved: Option<Document>,
    revision: Option<Revision>,
    pending: Option<Intent>,
    confirming: bool,
    replace: Option<PendingWrite>,
    pub notice: Option<String>,
    close_after_write: bool,
}
impl FileState {
    pub fn new(canvas: &Canvas, demo: bool, directory: PathBuf) -> Self {
        Self {
            directory,
            path: None,
            saved: (!demo).then(|| Document::capture(canvas, &[])),
            revision: None,
            pending: None,
            confirming: false,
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
        self.confirming = false;
        self.replace = None;
    }
    pub fn available(&self, id: PaneId) -> bool {
        match id {
            UNSAVED => self.confirming && self.pending.is_some(),
            OVERWRITE => self.replace.is_some(),
            _ => true,
        }
    }
    pub fn enter_content(&mut self, pane: PaneId) {
        if pane != SAVE_FILE || self.confirming || self.replace.is_some() {
            self.cancel();
        }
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

pub type Prompt = Confirmation<Decision>;
pub fn unsaved_prompt() -> Prompt {
    Confirmation::new(
        "Save your work before continuing?",
        vec![
            (Decision::Save, "Save work".into()),
            (Decision::Discard, "Discard changes".into()),
            (Decision::Cancel, "Cancel".into()),
        ],
        Decision::Cancel,
    )
    .unwrap()
    .with_initial(&Decision::Save)
    .unwrap()
}
pub fn overwrite_prompt(path: &Path) -> Prompt {
    Confirmation::new(
        format!("Replace {}?", path.display()),
        vec![
            (Decision::Cancel, "Cancel".into()),
            (Decision::Replace, "Replace file".into()),
        ],
        Decision::Cancel,
    )
    .unwrap()
}
fn conflict_prompt(path: &Path, missing: bool) -> Prompt {
    let mut choices = vec![
        (Decision::Cancel, "Cancel".into()),
        (Decision::SaveAs, "Save As".into()),
    ];
    let change = if missing {
        choices.push((Decision::Replace, "Recreate file".into()));
        "File deleted"
    } else {
        choices.push((Decision::Reload, "Reload and discard local edits".into()));
        choices.push((Decision::Replace, "Replace file on disk".into()));
        "File changed on disk"
    };
    Confirmation::new(
        format!("{change}: {}", path.display()),
        choices,
        Decision::Cancel,
    )
    .unwrap()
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
        let (document, revision) = Document::load_with_revision(&path)
            .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        self.replace_document(document, Some((path, revision)));
        Ok(())
    }
    fn replace_document(&mut self, document: Document, source: Option<(PathBuf, Revision)>) {
        let (canvas, custom) = document.restore();
        self.canvas = canvas;
        self.ink = Ink::new();
        self.ink.custom = custom;
        for rgb in &self.ink.custom {
            if !self.ink.colors.iter().any(|(_, c)| c == rgb) {
                self.ink.colors.push((color::hex(*rgb), *rgb));
            }
        }
        (self.files.path, self.files.revision) = source.unzip();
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
        self.files.cancel();
        if self.files.dirty(&self.canvas, &self.ink) {
            if self.active() == SAVE_FILE && !self.widgets.save.prepare_submission() {
                return;
            }
            self.files.pending = Some(intent);
            self.files.confirming = true;
            self.widgets.unsaved = unsaved_prompt();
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
            self.write_file(SAVE_FILE, path, self.files.revision.clone());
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
                self.widgets.open.clear_preview();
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
        let Some(editor) = self.widgets.editor(id) else {
            return;
        };
        if !editor.prepare_submission() {
            return;
        }
        let value = editor.value(PATH).to_owned();
        self.files.close_after_write = action != Action::Save;
        let base = if id == OPEN_FILE {
            self.widgets.open.directory.as_path()
        } else {
            self.files
                .path
                .as_deref()
                .and_then(Path::parent)
                .unwrap_or(&self.files.directory)
        };
        let path = match path(&value, id != EXPORT_FILE, base) {
            Ok(path) => path,
            Err(e) => {
                self.file_error(id, e);
                return;
            }
        };
        if id == OPEN_FILE {
            self.visit_document(path);
        } else {
            let expected = if self.current_document(id, &path) {
                self.files.revision.clone()
            } else {
                None
            };
            self.write_file(id, path, expected);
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
        let browser = &mut self.widgets.open;
        browser.clear_preview();
        browser.editor.error = None;
        if let Some(path) = path {
            browser.loader.request(path, false);
        }
    }
    pub fn visit_document(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.widgets.open.clear_preview();
            self.browse_documents(path);
            return;
        }
        let browser = &mut self.widgets.open;
        browser.editor.error = None;
        if let Some(drawing) = browser.loaded.take()
            && cfg!(unix)
            && drawing.path == path
            && drawing.current()
        {
            self.request_transition(Intent::Open(Box::new(drawing)));
            return;
        }
        browser.preview = None;
        browser.preview_error = None;
        browser.loader.request(path, true);
    }
    pub fn poll_document(&mut self) -> bool {
        let active = self.active();
        let browser = &mut self.widgets.open;
        let Some((request, result)) = browser.loader.poll() else {
            return false;
        };
        if self.screens.screen.name() != "documents"
            || (request.open && active != OPEN_FILE)
            || (!request.open && browser.selected().as_ref() != Some(&request.path))
        {
            return false;
        }
        let result = result.and_then(|drawing| {
            if drawing.current() {
                Ok(drawing)
            } else {
                Err(std::io::Error::other("File changed while reading. Retry."))
            }
        });
        match result {
            Ok(drawing) if request.open => {
                self.request_transition(Intent::Open(Box::new(drawing)));
            }
            Ok(drawing) => {
                browser.preview = Some(drawing.document.restore().0);
                browser.loaded = Some(drawing);
            }
            Err(error) if !request.open && error.kind() == std::io::ErrorKind::IsADirectory => (),
            Err(error) => {
                browser.preview_error = Some(format!("Cannot preview: {error}"));
                if request.open {
                    browser.editor.error =
                        Some(format!("Cannot open {}: {error}", request.path.display()));
                }
            }
        }
        true
    }
    fn file_error(&mut self, id: PaneId, error: String) {
        match id {
            SAVE_FILE => self.widgets.save.error = Some(error),
            OPEN_FILE => self.widgets.open.editor.error = Some(error),
            _ => self.widgets.export.error = Some(error),
        }
    }
    fn current_document(&self, id: PaneId, path: &Path) -> bool {
        id == SAVE_FILE && self.files.path.as_deref() == Some(path)
    }
    fn write_file(&mut self, id: PaneId, path: PathBuf, expected: Option<Revision>) {
        let document = Document::capture(&self.canvas, &self.ink.custom);
        let result = (|| {
            if path.parent() == Some(self.files.directory.as_path()) {
                std::fs::create_dir_all(&self.files.directory)?;
            }
            if id == SAVE_FILE {
                document.save_checked(&path, expected.as_ref()).map(Some)
            } else {
                document::export_checked(&self.canvas, &path, expected.as_ref()).map(|()| None)
            }
        })();
        match result {
            Ok(revision) => {
                self.files.replace = None;
                if id == SAVE_FILE {
                    self.files.path = Some(path.clone());
                    self.files.revision = revision;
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
                let pending = self.files.pending.take();
                if self.files.close_after_write || pending.is_some() {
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
                    && let Some(intent) = pending
                {
                    self.continue_with(intent);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let revision = match Revision::destination(&path) {
                    Ok(revision) => revision,
                    Err(error) => {
                        self.write_error(id, &path, error);
                        return;
                    }
                };
                self.widgets.overwrite = if self.current_document(id, &path) {
                    conflict_prompt(&path, revision.is_none())
                } else {
                    overwrite_prompt(&path)
                };
                self.files.notice = None;
                self.files.replace = Some(PendingWrite {
                    pane: id,
                    path,
                    revision,
                });
                self.focus_pane(OVERWRITE);
            }
            Err(error) => self.write_error(id, &path, error),
        }
    }
    fn write_error(&mut self, id: PaneId, path: &Path, error: std::io::Error) {
        self.files.notice = None;
        self.return_to_file(id, path);
        self.file_error(id, format!("Cannot write {}: {error}", path.display()));
    }
    fn return_to_file(&mut self, id: PaneId, path: &Path) {
        let pending = self.files.pending.take();
        self.focus_pane(id);
        self.files.pending = pending;
        if let Some(editor) = self.widgets.editor(id) {
            editor.set(PATH, path.to_string_lossy().into_owned());
        }
    }
    pub fn decide(&mut self, id: PaneId, decision: Decision) {
        if id != self.active() || !self.files.available(id) || !matches!(id, UNSAVED | OVERWRITE) {
            return;
        }
        if id == OVERWRITE {
            let Some(PendingWrite {
                pane,
                path,
                revision,
            }) = self.files.replace.take()
            else {
                return;
            };
            match decision {
                Decision::Replace => self.write_file(pane, path, revision),
                Decision::SaveAs => self.focus_pane(SAVE_FILE),
                Decision::Reload => {
                    self.files.cancel();
                    self.focus_pane(CANVAS);
                    if let Err(error) = self.load_document(path) {
                        self.files.notice = Some(error);
                    }
                }
                _ if self.current_document(pane, &path) => {
                    self.files.cancel();
                    self.return_from_prompt();
                }
                _ if self.last_content == pane => self.open_pane(pane),
                _ => self.return_to_file(pane, &path),
            }
            return;
        }
        self.files.confirming = false;
        match decision {
            Decision::Save => self.save_current(),
            Decision::Discard => {
                if let Some(intent) = self.files.pending.take() {
                    self.continue_with(intent);
                }
            }
            _ => {
                self.files.cancel();
                self.return_from_prompt();
            }
        }
    }
    fn continue_with(&mut self, intent: Intent) {
        match intent {
            Intent::Quit => self.ui.finish(),
            Intent::New => {
                let document = Document::capture(&Canvas::new(48, 24), &[]);
                self.replace_document(document, None);
                self.focus_pane(CANVAS);
            }
            Intent::Open(drawing) => {
                if drawing.current() {
                    self.replace_document(drawing.document, Some((drawing.path, drawing.revision)));
                    self.focus_pane(CANVAS);
                } else {
                    self.focus_pane(OPEN_FILE);
                    self.widgets.open.clear_preview();
                    self.widgets.open.editor.error = Some("File changed. Select it again.".into());
                }
            }
        }
    }
}

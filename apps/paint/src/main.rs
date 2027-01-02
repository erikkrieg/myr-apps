mod config;
mod editors;
mod files;
mod open;
mod preview;
#[cfg(test)]
mod tests;
mod views;

use editors::{ColorEditor, Editor};
use files::{FileState, Intent, OverwriteDecision};
use myr::{
    actions::{ActionCatalog, Availability, Hint, hints},
    confirmation::{Confirmation, UnsavedChanges, UnsavedDecision},
    event::WidgetEvent,
    focus::{Context, Mode, PaneId},
    form,
    keys::Action,
    layout::{ConfigArgs, ConfigSession, PaneControls, PaneWidgets, ScreenSession},
    render::{Frame, Line, Size},
    terminal::{self, AppSession, Application, ConfiguredApplication},
    theme::Role,
    widget::WidgetRef,
};
use myr_paint::{Brush, COLORS, Canvas, Point, Rgb, Tool, color, document::MAX_CUSTOM_COLORS};
use open::{OpenBrowser, OpenMessage};
use std::{borrow::Cow, convert::identity, error::Error, path::PathBuf, time::Instant};
use views::*;

pub enum Message {
    Action(Action),
    Begin(Point),
    Extend(Option<Point>),
    End(Option<Point>),
    Cancel,
    Stroke(Point, Point),
    Tool(usize),
    Color(usize),
    Palette(usize),
    Editor(PaneId, Action),
    Unsaved(UnsavedDecision<Intent>),
    Overwrite(OverwriteDecision),
    OpenDocument(OpenMessage),
    BrushSize(bool),
    Undo,
    Redo,
}
struct Ink {
    tool: Tool,
    brush: Brush,
    colors: Vec<(String, Rgb)>,
    custom: Vec<Rgb>,
    color: usize,
    preset: usize,
}
impl Ink {
    fn new() -> Self {
        Self {
            tool: Tool::Pencil,
            brush: Brush::default(),
            colors: COLORS
                .iter()
                .map(|(n, rgb)| (n.to_string(), *rgb))
                .collect(),
            custom: Vec::new(),
            color: 2,
            preset: 0,
        }
    }
    fn rgb(&self) -> Rgb {
        self.colors[self.color].1
    }
    fn name(&self) -> &str {
        &self.colors[self.color].0
    }
    fn select_color(&mut self, rgb: Rgb) -> Result<(), String> {
        if let Some(index) = self.colors.iter().position(|(_, color)| *color == rgb) {
            self.color = index;
            return Ok(());
        }
        if self.custom.len() >= MAX_CUSTOM_COLORS {
            return Err(format!(
                "Limit of {MAX_CUSTOM_COLORS} custom colors reached. Choose an existing color."
            ));
        }
        self.custom.push(rgb);
        self.colors.push((color::hex(rgb), rgb));
        self.color = self.colors.len() - 1;
        Ok(())
    }
}
struct Widgets {
    canvas: CanvasView,
    tools: Choices,
    palette: Choices,
    presets: Choices,
    brush: Editor,
    resize: Editor,
    color: ColorEditor,
    save: Editor,
    open: OpenBrowser,
    export: Editor,
    unsaved: UnsavedChanges<Intent>,
    overwrite: Confirmation<OverwriteDecision>,
}
impl Widgets {
    fn editor(&mut self, id: PaneId) -> Option<&mut Editor> {
        Some(match id {
            BRUSH => &mut self.brush,
            RESIZE => &mut self.resize,
            COLOR_PICKER => &mut self.color.editor,
            SAVE_FILE => &mut self.save,
            OPEN_FILE => &mut self.open.editor,
            EXPORT_FILE => &mut self.export,
            _ => return None,
        })
    }
    fn panes<'a>(&'a mut self, canvas: &'a Canvas, ink: &'a Ink) -> PaintWidgets<'a> {
        PaintWidgets {
            widgets: self,
            canvas,
            ink,
            preview_canvas: false,
        }
    }

    fn select<'a>(
        &'a mut self,
        id: PaneId,
        canvas: &'a Canvas,
        ink: &'a Ink,
    ) -> WidgetRef<'a, Message> {
        match id {
            TOOLS => WidgetRef::retained(&mut self.tools, |c| c.message(Message::Tool)),
            PALETTE => WidgetRef::retained(&mut self.palette, |c| c.message(Message::Color)),
            PRESETS => WidgetRef::retained(&mut self.presets, |c| c.message(Message::Palette)),
            SAVE_FILE => WidgetRef::retained(&mut self.save, |a| Message::Editor(SAVE_FILE, a)),
            OPEN_FILE => WidgetRef::retained(&mut self.open, Message::OpenDocument),
            EXPORT_FILE => {
                WidgetRef::retained(&mut self.export, |a| Message::Editor(EXPORT_FILE, a))
            }
            UNSAVED => WidgetRef::retained(&mut self.unsaved, Message::Unsaved),
            OVERWRITE => WidgetRef::retained(&mut self.overwrite, Message::Overwrite),
            BRUSH => WidgetRef::retained(&mut self.brush, |a| Message::Editor(BRUSH, a)),
            RESIZE => WidgetRef::retained(&mut self.resize, |a| Message::Editor(RESIZE, a)),
            COLOR_PICKER => {
                WidgetRef::retained(&mut self.color, |a| Message::Editor(COLOR_PICKER, a))
            }
            _ => WidgetRef::view(
                CanvasWidget {
                    canvas,
                    state: &mut self.canvas,
                    ink,
                },
                identity,
            ),
        }
    }
}

struct PaintWidgets<'a> {
    widgets: &'a mut Widgets,
    canvas: &'a Canvas,
    ink: &'a Ink,
    preview_canvas: bool,
}

impl PaneWidgets for PaintWidgets<'_> {
    type Message = Message;

    fn configure_when_omitted(&self, _id: PaneId) -> bool {
        true
    }

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        if id == CANVAS && self.preview_canvas {
            return WidgetRef::view(open::CanvasPreview(&self.widgets.open), identity);
        }
        self.widgets.select(id, self.canvas, self.ink)
    }

    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        |context, action| match (context.pane, action) {
            (UNSAVED | OVERWRITE, Action::Save | Action::SaveClose | form::SUBMIT) => {
                Availability::Unavailable
            }
            _ => Availability::Available,
        }
    }

    fn action_label(&self, context: Context, action: Action) -> Option<Cow<'static, str>> {
        let label = match (context.pane, action) {
            (OPEN_FILE, Action::Save | Action::SaveClose) if self.widgets.open.path_focused() => {
                "Open file or folder"
            }
            (EXPORT_FILE, Action::Save) => "Export image",
            (EXPORT_FILE, Action::SaveClose) => "Export image and close pane",
            (SAVE_FILE, Action::SaveClose) => "Save document and close pane",
            (BRUSH | RESIZE | COLOR_PICKER, Action::Save) => "Apply changes",
            (BRUSH | RESIZE | COLOR_PICKER, Action::SaveClose) => "Apply changes and close pane",
            _ => return None,
        };
        Some(label.into())
    }
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    widgets: Widgets,
    canvas: Canvas,
    ink: Ink,
    files: FileState,
}
impl App {
    fn new(demo: bool, path: Option<PathBuf>, documents: PathBuf) -> Result<Self, Box<dyn Error>> {
        let (ui, mut screens) = AppSession::start(
            config::definition()?,
            path,
            HELP,
            COMMANDS,
            config::screen_setup,
        )?;
        screens
            .focus
            .set_temporary_panes([OPEN_FILE, UNSAVED, OVERWRITE]);
        let canvas = if demo {
            Canvas::demo()
        } else {
            Canvas::new(48, 24)
        };
        let files = FileState::new(&canvas, demo, std::path::absolute(documents)?);
        let ink = Ink::new();
        let mut palette = Choices::palette(&ink.colors);
        palette.table.content.rows_mut().select(&ink.color);
        let mut app = Self {
            screens,
            ui,
            widgets: Widgets {
                canvas: CanvasView::default(),
                tools: Choices::tools(),
                palette,
                presets: Choices::presets(),
                brush: Editor::brush(Brush::default()),
                resize: Editor::resize(48, 24),
                color: ColorEditor::new(COLORS[2].1),
                save: files::file_editor(
                    SAVE_FILE,
                    &files.directory.join("untitled.myrpaint").to_string_lossy(),
                ),
                open: OpenBrowser::new()?,
                export: files::file_editor(
                    EXPORT_FILE,
                    &files.directory.join("untitled.png").to_string_lossy(),
                ),
                unsaved: UnsavedChanges::with_labels(
                    "Save your work before continuing?",
                    "Save work",
                    "Discard changes",
                    "Cancel",
                ),
                overwrite: files::overwrite_prompt(std::path::Path::new("")),
            },
            canvas,
            files,
            ink,
        };
        if app.screens.screen().name() == "documents" {
            app.prepare_file_pane(OPEN_FILE);
        }
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.ui.active_pane(&self.screens)
    }

    fn update_availability(&mut self) {
        for id in [UNSAVED, OVERWRITE] {
            self.screens
                .focus
                .set_available(id, self.pane_available(id));
        }
    }

    fn footer(&self, context: Context, actions: &ActionCatalog, width: u16) -> Line<'static> {
        use Action::{Accept, Custom, Escape, FocusNext};
        let theme = self.theme();
        let mode = self.screens.input.mode_label(context);
        if let Some(line) = self.ui.error_line(Some(mode)) {
            return line;
        }
        if context.pane == CANVAS
            && context.mode == Mode::Normal
            && let Some(notice) = &self.files.notice
        {
            return theme.line(format!("{mode} · {notice}"), Role::Muted);
        }
        let row = |title: &str, entries: &[Hint<'_>]| {
            if title.is_empty() {
                actions.hint_line(theme, width, mode, entries)
            } else {
                actions.hint_line(theme, width, &format!("{mode} · {title}"), entries)
            }
        };
        if context.mode == Mode::Filter && context.pane == OPEN_FILE {
            return row("", &[(Accept, "accept"), (Escape, "cancel filter")]);
        }
        if let Some(standard) = self.ui.standard_hints(context) {
            return row("", standard);
        }
        let form = |editor: &Editor| {
            let session = &editor.session;
            if context.mode == Mode::Normal && session.has_editor_draft() {
                return row(
                    "",
                    &[
                        (form::EDIT, "retry edit"),
                        (form::DISCARD_EDIT, "discard editor draft"),
                    ],
                );
            }
            let back = if context.pane == OPEN_FILE {
                "list"
            } else {
                "cancel"
            };
            let local = [
                (Escape, back),
                (Custom("editPath"), "path"),
                (form::EDIT, "edit JSON"),
            ];
            let extra = if context.mode == Mode::Normal {
                &local[..]
            } else {
                &[]
            };
            actions.hint_groups(theme, width, mode, &[session.hints(), extra])
        };
        let select = |title: &str| row(title, &[(Accept, "select"), (FocusNext, "next")]);
        match context.pane {
            CANVAS => {
                let verb = match self.ink.tool {
                    Tool::Pencil => "paint",
                    Tool::Eraser => "erase",
                };
                row(
                    "",
                    &[(Custom("dab"), verb), (Custom("undo"), "undo"), hints::HELP],
                )
            }
            OPEN_FILE if self.widgets.open.path_focused() => form(&self.widgets.open.editor),
            OPEN_FILE if self.widgets.open.loader.loading() => row("Loading document…", &[]),
            OPEN_FILE if self.widgets.open.selected().is_none() => row(
                "",
                &[
                    (Custom("editPath"), "path"),
                    hints::FILTER,
                    (Escape, "back"),
                    (Custom("focusPath"), "focus path"),
                ],
            ),
            OPEN_FILE => row(
                "",
                &[
                    (Accept, "open"),
                    (Escape, "back"),
                    (Custom("editPath"), "path"),
                    hints::FILTER,
                    (Custom("focusPath"), "focus path"),
                ],
            ),
            UNSAVED => row("Unsaved", hints::CHOOSE),
            OVERWRITE => row("Conflict", hints::CHOOSE),
            SAVE_FILE => form(&self.widgets.save),
            EXPORT_FILE => form(&self.widgets.export),
            BRUSH => form(&self.widgets.brush),
            RESIZE => form(&self.widgets.resize),
            COLOR_PICKER => form(&self.widgets.color.editor),
            TOOLS => select("Tools"),
            PALETTE => select("Colors"),
            PRESETS => select("Palettes"),
            _ => row("", &[hints::FILTER, (Escape, "back"), hints::HELP]),
        }
    }
    fn switch_screen(&mut self, name: &str, initial: PaneId) -> Result<(), String> {
        self.ui.switch_screen(
            &mut self.screens,
            name,
            Some(initial),
            self.widgets.panes(&self.canvas, &self.ink),
        )?;
        self.sync_file_actions();
        Ok(())
    }
    fn sync_file_actions(&mut self) {
        let id = self.active();
        if id != OPEN_FILE {
            self.widgets.open.loader.cancel_open();
        }
        if !ConfigSession::owns_pane(id) && !matches!(id, HELP | COMMANDS | UNSAVED | OVERWRITE) {
            self.enter_content(id);
        }
    }
    fn reconcile_focus(&mut self) -> bool {
        // The framework chooser can move the host without dispatching FocusPane.
        let id = self.active();
        if !self.pane_available(id) {
            self.ui.dismiss_pane(&mut self.screens, id);
            return false;
        }
        if id == OPEN_FILE && self.screens.screen().name() != "documents" {
            self.focus_pane(OPEN_FILE);
            return false;
        }
        self.sync_file_actions();
        true
    }
    fn leave_browser(&mut self, pane: PaneId) {
        self.widgets.open.clear_preview();
        let error = self.switch_screen("paint", pane).err();
        self.set_error(error);
    }
    fn close_browser(&mut self) {
        self.leave_browser(self.screens.focus.origin(OPEN_FILE).unwrap_or(CANVAS));
    }
    fn return_from_prompt(&mut self) {
        let prompt = self.active();
        if self.screens.screen().name() == "documents" {
            self.close_browser();
        } else {
            self.ui.dismiss_pane(&mut self.screens, prompt);
        }
    }
    fn open_pane(&mut self, id: PaneId) {
        match self.try_focus_pane(id) {
            Ok(true) => self.sync_file_actions(),
            Ok(false) => (),
            Err(error) => self.set_error(Some(error)),
        }
    }
    fn paint(&self) -> myr_paint::Pixel {
        (self.ink.tool == Tool::Pencil).then_some(self.ink.rgb())
    }
    fn clamp_cursor(&mut self) {
        self.widgets.canvas.cursor.0 = self.widgets.canvas.cursor.0.min(self.canvas.width() - 1);
        self.widgets.canvas.cursor.1 = self.widgets.canvas.cursor.1.min(self.canvas.height() - 1);
        self.widgets.canvas.follow = true;
    }
    fn refresh_palette(&mut self) {
        self.widgets.palette = Choices::palette(&self.ink.colors);
        self.widgets
            .palette
            .table
            .content
            .rows_mut()
            .select(&self.ink.color);
    }
    fn apply_resize(&mut self) -> Result<(), (PaneId, String)> {
        use editors::{HEIGHT, WIDTH};
        let size = |id| self.widgets.resize.number(id).map_err(|error| (id, error));
        let width = size(WIDTH)?;
        let height = size(HEIGHT)?;
        self.canvas.resize(width, height).map_err(|error| {
            let invalid = if Canvas::DIMENSIONS.contains(&width) {
                HEIGHT
            } else {
                WIDTH
            };
            (invalid, error.to_string())
        })
    }
    fn editor_action(&mut self, id: PaneId, action: Action) {
        if !matches!(action, Action::Save | Action::SaveClose | form::SUBMIT) {
            self.action(action, 1);
            return;
        }
        if matches!(id, SAVE_FILE | OPEN_FILE | EXPORT_FILE) {
            self.submit_file(id, action);
            return;
        }
        if !self
            .widgets
            .editor(id)
            .is_some_and(Editor::prepare_submission)
        {
            return;
        }
        let result = match id {
            BRUSH => self
                .widgets
                .brush
                .brush_value()
                .map(|brush| self.ink.brush = brush)
                .map_err(|error| (editors::SIZE, error)),
            RESIZE => self.apply_resize(),
            COLOR_PICKER => self
                .widgets
                .color
                .value()
                .and_then(|rgb| {
                    self.ink.select_color(rgb)?;
                    self.refresh_palette();
                    Ok(())
                })
                .map_err(|error| (editors::COLOR, error)),
            _ => return,
        };
        let editor = self.widgets.editor(id).unwrap();
        match result {
            Err((field, error)) => editor.reject(field, error),
            Ok(()) => {
                editor.error = None;
                editor.session.form.mark_saved();
                self.files.notice = None;
                self.clamp_cursor();
                if matches!(action, Action::SaveClose | form::SUBMIT) {
                    self.focus_pane(CANVAS);
                }
            }
        }
    }
}
impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        self.update_availability();
        (&mut self.ui, &mut self.screens)
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        let preview_canvas =
            self.screens.screen().name() == "documents" && self.active() == OPEN_FILE;
        let mut widgets = self.widgets.panes(&self.canvas, &self.ink);
        widgets.preview_canvas = preview_canvas;
        self.ui.screen_controls(&mut self.screens, "Paint", widgets)
    }

    fn focus_pane(&mut self, id: PaneId) {
        if !self.pane_available(id) {
            return;
        }
        if id == OPEN_FILE && self.screens.screen().name() != "documents" {
            match self.switch_screen("documents", OPEN_FILE) {
                Ok(()) => self.prepare_file_pane(OPEN_FILE),
                Err(error) => self.set_error(Some(error)),
            }
            return;
        }
        if id == CANVAS && self.screens.screen().name() == "documents" {
            self.leave_browser(CANVAS);
            return;
        }
        let preparing = self.active() != id && self.screens.input.editor_owner() != Some(id);
        if preparing {
            match id {
                BRUSH => self.widgets.brush = Editor::brush(self.ink.brush),
                RESIZE => {
                    self.widgets.resize = Editor::resize(self.canvas.width(), self.canvas.height())
                }
                COLOR_PICKER => self.widgets.color = ColorEditor::new(self.ink.rgb()),
                SAVE_FILE | OPEN_FILE | EXPORT_FILE => self.prepare_file_pane(id),
                _ => (),
            }
        }
        if !ConfigSession::owns_pane(id)
            && !self.ui.utilities.owns(id)
            && let Some(pane) = self.screens.screen().pane(id)
        {
            let result =
                pane.widget
                    .configure(&mut self.widgets.select(id, &self.canvas, &self.ink));
            if let Err(error) = result {
                self.set_error(Some(error.to_string()));
                return;
            }
        }
        if preparing
            && id != OPEN_FILE
            && let Some(editor) = self.widgets.editor(id)
        {
            if matches!(id, COLOR_PICKER | SAVE_FILE | EXPORT_FILE) {
                editor.session.open_new();
            } else {
                editor.session.open();
            }
        }
        self.open_pane(id);
    }

    fn on_quit(&mut self) {
        self.request_quit();
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        if matches!(action, Action::FocusPane(UNSAVED | OVERWRITE)) {
            return true;
        }
        let active = self.active();
        if matches!(action, Action::Escape | Action::Parent) {
            match active {
                UNSAVED => {
                    self.decide_unsaved(UnsavedDecision::Cancel);
                    return true;
                }
                OVERWRITE => {
                    self.decide_overwrite(OverwriteDecision::Cancel);
                    return true;
                }
                SAVE_FILE | OPEN_FILE | EXPORT_FILE => self.cancel_transition(),
                _ => (),
            }
            if active == OPEN_FILE && self.screens.screen().name() == "documents" {
                self.close_browser();
                return true;
            }
        }
        if matches!(action, Action::Save | Action::SaveClose | form::SUBMIT)
            && (active != OPEN_FILE || self.widgets.open.path_focused())
            && self.widgets.editor(active).is_some()
        {
            self.editor_action(active, action);
            return true;
        }
        match action {
            Action::Custom("new") => self.request_new(),
            Action::FORCE_QUIT => self.ui.finish(),
            Action::Save => self.start_save(false),
            Action::SaveClose => self.start_save(true),
            Action::FocusPane(_) => {
                self.cancel_transition();
                return false;
            }
            _ => return false,
        }
        true
    }

    fn on_input(&mut self, event: WidgetEvent) -> bool {
        if !self.reconcile_focus() {
            return true;
        }
        let handled = self.widget_event(event);
        if handled {
            self.reconcile_focus();
        }
        handled
    }

    fn message(&mut self, message: Message) {
        if matches!(
            message,
            Message::Begin(_) | Message::Stroke(..) | Message::Undo | Message::Redo
        ) {
            self.files.notice = None;
        }
        match message {
            Message::Action(action) => {
                self.action(action, 1);
            }
            Message::Begin(point) => self.canvas.begin_brush(point, self.paint(), self.ink.brush),
            Message::Extend(point) => self.canvas.extend(point),
            Message::End(point) => {
                if point.is_some() {
                    self.canvas.extend(point);
                }
                self.canvas.finish();
            }
            Message::Cancel => self.canvas.finish(),
            Message::Stroke(start, end) => {
                self.canvas.begin_brush(start, self.paint(), self.ink.brush);
                self.canvas.extend(Some(end));
                self.canvas.finish();
            }
            Message::Tool(index) => {
                self.ink.tool = if index == 0 {
                    Tool::Pencil
                } else {
                    Tool::Eraser
                };
                self.widgets.tools.table.content.rows_mut().select(&index);
            }
            Message::Color(index) => {
                self.ink.color = index;
                self.widgets.palette.table.content.rows_mut().select(&index);
            }
            Message::Undo => {
                self.canvas.undo();
                self.clamp_cursor();
            }
            Message::Redo => {
                self.canvas.redo();
                self.clamp_cursor();
            }
            Message::BrushSize(larger) => {
                let size = self.ink.brush.size();
                self.ink.brush = Brush::new(
                    if larger {
                        (size + 1).min(64)
                    } else {
                        size.saturating_sub(1).max(1)
                    },
                    self.ink.brush.shape(),
                )
                .unwrap();
            }
            Message::Palette(index) => {
                self.ink.preset = index;
                self.ink.colors = palette_colors(index);
                for rgb in &self.ink.custom {
                    if !self.ink.colors.iter().any(|(_, c)| c == rgb) {
                        self.ink.colors.push((color::hex(*rgb), *rgb));
                    }
                }
                self.ink.color = 0;
                self.refresh_palette();
            }
            Message::Editor(id, action) => self.editor_action(id, action),
            Message::Unsaved(decision) => self.decide_unsaved(decision),
            Message::Overwrite(decision) => self.decide_overwrite(decision),
            Message::OpenDocument(message) => match message {
                OpenMessage::Action(action) => self.editor_action(OPEN_FILE, action),
                OpenMessage::Visit(path) => self.visit_document(path),
                OpenMessage::Preview(path) => self.preview_document(path),
            },
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        self.reconcile_focus();
        let theme = self.theme();
        let width = frame.area().width;
        let file = self
            .files
            .path
            .as_ref()
            .map(|path| {
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
            })
            .unwrap_or_else(|| "untitled".into());
        let title = if self.files.dirty(&self.canvas, &self.ink) {
            theme
                .try_app_heading(width, "myr paint", &format!("{file} *"), &Line::default())
                .unwrap_or_else(|| theme.app_heading(width, "myr paint", &format!("* {file}"), ""))
        } else {
            theme.app_heading(width, "myr paint", &file, "")
        };
        let header = [
            title,
            theme.line(
                format!(
                    "{} · {} · {} painted · undo {} · redo {}",
                    self.ink.tool.label(),
                    self.ink.name(),
                    self.canvas.painted(),
                    self.canvas.undo_count(),
                    self.canvas.redo_count()
                ),
                Role::Muted,
            ),
        ];
        self.widgets.canvas.area = Default::default();
        self.draw_screen(frame, &header, |app, context, actions, width| {
            let footer = app.footer(context, actions, width);
            myr::table::clip(&footer, usize::from(width))
        });
    }
    fn on_resize(&mut self, _: Size) {
        self.widgets.canvas.area = Default::default();
        self.widgets.canvas.follow = true;
    }

    fn on_tick(&mut self, _: Instant) -> bool {
        self.poll_document()
    }
    fn tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Motion
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if ConfigArgs::screen_tools(
        &mut args,
        "Myr Paint",
        config::definition,
        config::screen_setup,
    )? {
        return Ok(());
    }
    let mut demo = false;
    let mut document = None;
    let mut documents = None;
    let mut config = ConfigArgs::new("myr-paint");
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str() {
            Some("--documents-dir") => {
                documents = Some(PathBuf::from(
                    args.next().ok_or("--documents-dir requires a path")?,
                ))
            }
            Some("--demo") => demo = true,
            Some("--help" | "-h") => {
                println!(
                    "myr-paint [DOCUMENT.myrpaint] [--demo] [--documents-dir PATH] [--config PATH | --no-config]\n\
                     Drag to draw. hjkl moves. P then hjkl paints while moving. Shift+H/J/K/L changes panes.\nd pencil · e eraser · u undo · Ctrl-r redo.\nc canvas; t tools; a palette; b brush; r resize; n new color; ? help; :theme; q quits.\nUser configuration: $XDG_CONFIG_HOME/myr-paint/ui.myr or ~/.config/myr-paint/ui.myr\n:new starts a blank drawing; Ctrl-s / :w saves an editable .myrpaint document; :openFile loads one; :export writes PNG/JPEG/SVG.\nDefault documents: Pictures/Myr Paint in your user folders. Relative file-pane paths use that folder or the current document folder.\nq asks about unsaved work; :q! discards and exits."
                );
                println!("\n{}", ConfigArgs::tools_help(env!("CARGO_PKG_NAME")));
                return Ok(());
            }
            Some(flag) if flag.starts_with('-') => {
                return Err(format!("Unknown argument {flag}").into());
            }
            _ if document.is_none() => document = Some(PathBuf::from(arg)),
            _ => return Err(format!("Unknown argument {arg:?}").into()),
        }
    }
    if demo && document.is_some() {
        return Err("Choose either --demo or a document path".into());
    }
    let mut app = App::new(
        demo,
        config.path,
        documents.map(Ok).unwrap_or_else(files::default_directory)?,
    )?;
    if let Some(path) = document {
        app.load_document(path)?;
    }
    terminal::run(&mut app)?;
    Ok(())
}

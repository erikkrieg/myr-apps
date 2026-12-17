mod config;
mod editors;
mod files;
mod open;
mod preview;
#[cfg(test)]
mod tests;
mod views;

use editors::{ColorEditor, Editor};
use files::{Decision, FileState, Prompt};
use myr::{
    Widget,
    actions::ActionCatalog,
    crossterm::event::{Event, KeyEventKind, MouseButton},
    focus::{Context, Focus, Mode, PaneId},
    interaction::{InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes},
    keys::Action,
    layout::{
        ConfigRuntime, ConfigSession, ConfigView, Configuration, ResolvedScreen, WatchOptions,
    },
    pane::{Pane, PaneHost, PaneRender},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Size},
        widgets::Paragraph,
    },
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::{Event as WidgetEvent, WidgetRef},
};
use myr_paint::{Brush, COLORS, Canvas, Point, Rgb, Tool, color, document::MAX_CUSTOM_COLORS};
use open::{OpenBrowser, OpenMessage};
use std::{error::Error, path::PathBuf, time::Instant};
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
    Decide(PaneId, Decision),
    OpenDocument(OpenMessage),
    BrushSize(bool),
    Undo,
    Redo,
    Utility(UtilityMessage),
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
    unsaved: Prompt,
    overwrite: Prompt,
    utilities: UtilityPanes,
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
    fn configure(
        &mut self,
        screen: &ResolvedScreen,
        canvas: &Canvas,
        ink: &Ink,
    ) -> Result<(), String> {
        for (id, pane) in screen.panes() {
            if !ConfigSession::owns_pane(id) {
                pane.widget
                    .validate(&self.select(id, canvas, ink))
                    .map_err(|e| e.to_string())?;
            }
        }
        for (id, pane) in screen.panes() {
            if !ConfigSession::owns_pane(id) {
                pane.widget
                    .configure(&mut self.select(id, canvas, ink))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn select<'a>(
        &'a mut self,
        id: PaneId,
        canvas: &'a Canvas,
        ink: &'a Ink,
    ) -> WidgetRef<'a, Message> {
        if let Some(widget) = self.utilities.widget(id) {
            return WidgetRef::new(widget, Message::Utility);
        }
        match id {
            TOOLS => WidgetRef::new(&mut self.tools, |c| c.message(Message::Tool)),
            PALETTE => WidgetRef::new(&mut self.palette, |c| c.message(Message::Color)),
            PRESETS => WidgetRef::new(&mut self.presets, |c| c.message(Message::Palette)),
            SAVE_FILE => WidgetRef::new(&mut self.save, |a| Message::Editor(SAVE_FILE, a)),
            OPEN_FILE => WidgetRef::new(&mut self.open, Message::OpenDocument),
            EXPORT_FILE => WidgetRef::new(&mut self.export, |a| Message::Editor(EXPORT_FILE, a)),
            UNSAVED => WidgetRef::new(&mut self.unsaved, |d| Message::Decide(UNSAVED, d)),
            OVERWRITE => WidgetRef::new(&mut self.overwrite, |d| Message::Decide(OVERWRITE, d)),
            BRUSH => WidgetRef::new(&mut self.brush, |a| Message::Editor(BRUSH, a)),
            RESIZE => WidgetRef::new(&mut self.resize, |a| Message::Editor(RESIZE, a)),
            COLOR_PICKER => WidgetRef::new(&mut self.color, |a| Message::Editor(COLOR_PICKER, a)),
            _ => WidgetRef::new(
                CanvasWidget {
                    canvas,
                    state: &mut self.canvas,
                    ink,
                },
                |m| m,
            ),
        }
    }
}
struct App {
    configuration: ConfigRuntime,
    screen: ResolvedScreen,
    focus: Focus,
    host: PaneHost<()>,
    input: InputDispatcher,
    actions: ActionCatalog,
    widgets: Widgets,
    canvas: Canvas,
    ink: Ink,
    files: FileState,
    last_content: PaneId,
    browser_origin: PaneId,
    terminal_size: Size,
    error: Option<String>,
    quit: bool,
}
impl App {
    fn new(demo: bool, path: Option<PathBuf>, documents: PathBuf) -> Result<Self, Box<dyn Error>> {
        let mut runtime = ConfigRuntime::load(
            config::definition()?,
            path.clone(),
            Some(WatchOptions {
                allow_initial_missing: true,
                ..Default::default()
            }),
            std::env::var_os("NO_COLOR").is_none(),
        )?;
        let error = runtime.take_error().map(|e| e.to_string());
        let screen = runtime
            .configuration()
            .start_screen()
            .ok_or("Missing paint screen")?
            .clone();
        let actions = config::actions(path.is_some(), &screen);
        let input = InputDispatcher::new(config::keymap(&actions)?);
        let targets = screen.layout().panes();
        let initial_pane = if screen.name() == "documents" {
            OPEN_FILE
        } else {
            CANVAS
        };
        let initial = targets
            .iter()
            .find(|p| p.id == initial_pane)
            .or(targets.first())
            .ok_or("No panes in paint screen")?
            .id;
        let theme = runtime.session().theme();

        let canvas = if demo {
            Canvas::demo()
        } else {
            Canvas::new(48, 24)
        };
        let files = FileState::new(&canvas, demo, std::path::absolute(documents)?);
        let ink = Ink::new();
        let mut palette = Choices::palette(&ink.colors);
        palette.table.content.session.picker.rows.select(&ink.color);
        let mut app = Self {
            focus: Focus::new(targets, initial)?,
            screen,
            configuration: runtime,
            host: PaneHost::default(),
            input,
            actions,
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
                open: OpenBrowser::new(),
                export: files::file_editor(
                    EXPORT_FILE,
                    &files.directory.join("untitled.png").to_string_lossy(),
                ),
                unsaved: files::unsaved_prompt(),
                overwrite: files::overwrite_prompt(std::path::Path::new("")),
                utilities: UtilityPanes::new(HELP, COMMANDS, CANVAS, theme)?,
            },
            canvas,
            files,
            ink,
            last_content: if matches!(initial, UNSAVED | OVERWRITE) {
                CANVAS
            } else {
                initial
            },
            browser_origin: CANVAS,
            terminal_size: Size::default(),
            error,
            quit: false,
        };
        app.widgets
            .utilities
            .commands
            .set_exact_name_actions(&[Action::Custom("forceQuit")]);
        if app.screen.name() == "documents" {
            app.prepare_file_pane(OPEN_FILE);
        }
        app.widgets.configure(&app.screen, &app.canvas, &app.ink)?;
        Ok(app)
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.focus).context().pane
    }
    fn context(&mut self) -> Context {
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .context(|id| self.widgets.select(id, &self.canvas, &self.ink))
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let actions = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .active(|id| self.widgets.select(id, &self.canvas, &self.ink))
            .expect("Valid paint bindings")
            .actions(&self.actions);
        let mut actions = self.configuration.session().actions(actions);
        let id = self.active();
        if matches!(id, UNSAVED | OVERWRITE) {
            actions
                .entries
                .retain(|entry| !matches!(entry.action, Action::Save | Action::SaveClose));
        } else if matches!(id, BRUSH | RESIZE | COLOR_PICKER | SAVE_FILE | EXPORT_FILE)
            || (id == OPEN_FILE && self.widgets.open.path_focused())
        {
            for entry in &mut actions.entries {
                entry.label = match (id, entry.action) {
                    (OPEN_FILE, Action::Save | Action::SaveClose) => "Open file or folder".into(),
                    (EXPORT_FILE, Action::Save) => "Export image".into(),
                    (EXPORT_FILE, Action::SaveClose) => "Export image and close pane".into(),
                    (SAVE_FILE, Action::SaveClose) => "Save document and close pane".into(),
                    (SAVE_FILE, _) => continue,
                    (_, Action::Save) => "Apply changes".into(),
                    (_, Action::SaveClose) => "Apply changes and close pane".into(),
                    _ => continue,
                };
            }
        }
        actions
    }
    fn update_utilities(&mut self) -> ActionCatalog {
        let source = self.active();
        let actions = self.current_actions();
        if let Err(error) = self.widgets.utilities.refresh(
            source,
            &actions,
            ["Focused pane", "Paint", "Application"],
            self.configuration.session().theme(),
        ) {
            self.error = Some(error);
        }
        actions
    }
    fn hint(&self, mode: Mode, actions: &ActionCatalog) -> &'static str {
        let bound = |action| {
            actions
                .entries
                .iter()
                .any(|entry| entry.action == action && !entry.shortcuts.is_empty())
        };
        match mode {
            Mode::Pane => return "Select pane · Enter focus",
            Mode::Filter => return "Enter accept · Esc cancel filter",
            Mode::Insert => return "Edit field · Enter finish input",
            Mode::Command => return "Enter run · Esc cancel",
            _ => (),
        }
        match self.active() {
            CANVAS if bound(Action::Custom("dab")) => match self.ink.tool {
                Tool::Pencil => "Space paint · u undo · ? help",
                Tool::Eraser => "Space erase · u undo · ? help",
            },
            OPEN_FILE if self.widgets.open.loader.loading() => "Loading document…",
            OPEN_FILE if self.widgets.open.path_focused() => "Path · s open · Esc list",
            OPEN_FILE if self.widgets.open.selected().is_none() => "i path · / filter · Esc back",
            OPEN_FILE if bound(Action::Custom("editPath")) => {
                "Enter open · Esc back · i path · / filter"
            }
            UNSAVED => "Unsaved · Enter choose · Esc cancel",
            OVERWRITE => "Conflict · Enter choose · Esc cancel",
            SAVE_FILE => "i edit · s save · Esc cancel",
            EXPORT_FILE => "i edit · s export · Esc cancel",
            BRUSH => "Brush · i edit · s apply · Esc cancel",
            RESIZE => "Resize · i edit · s apply · Esc cancel",
            COLOR_PICKER => "Color · i edit · s apply · Esc cancel",
            TOOLS => "Tools · Enter select · Tab next",
            PALETTE => "Colors · Enter select · Tab next",
            PRESETS => "Palettes · Enter select · Tab next",
            HELP => "/ filter · Esc back",
            COMMANDS => "Enter run · Esc back",
            _ if bound(Action::Filter) => "/ filter · Esc back",
            _ => "? help",
        }
    }
    fn switch_screen(&mut self, name: &str, initial: PaneId) -> Result<(), String> {
        let screen = self
            .configuration
            .configuration()
            .screen(name)
            .ok_or("Missing Paint screen")?
            .clone();
        let actions = config::actions(self.configuration.path().is_some(), &screen);
        let keymap = config::keymap(&actions)?;
        let targets = screen.layout().panes();
        let active = targets
            .iter()
            .find(|target| target.id == initial)
            .or(targets.first())
            .ok_or("No panes in Paint screen")?
            .id;
        let mut focus = Focus::new(targets, active)?;
        let mut host = PaneHost::default();
        host.open(initial, screen.layout(), self.terminal_size, &mut focus);
        self.widgets.configure(&screen, &self.canvas, &self.ink)?;
        self.host = host;
        self.focus = focus;
        self.screen = screen;
        self.actions = actions;
        self.input.set_keymap(keymap);
        self.remember_focus();
        Ok(())
    }
    fn remember_focus(&mut self) {
        let id = self.active();
        if id != OPEN_FILE {
            self.widgets.open.loader.cancel_open();
        }
        if !ConfigSession::owns_pane(id) && !matches!(id, HELP | COMMANDS | UNSAVED | OVERWRITE) {
            self.files.enter_content(id);
            self.last_content = id;
        }
    }
    fn reconcile_focus(&mut self) -> bool {
        // The framework chooser can move the host without dispatching FocusPane.
        let id = self.active();
        if !self.files.available(id) {
            self.open_pane(self.last_content);
            return false;
        }
        if id == OPEN_FILE && self.screen.name() != "documents" {
            self.focus_pane(OPEN_FILE);
            return false;
        }
        self.remember_focus();
        true
    }
    fn leave_browser(&mut self, pane: PaneId) {
        self.widgets.open.clear_preview();
        self.error = self.switch_screen("paint", pane).err();
    }
    fn return_from_prompt(&mut self) {
        if self.last_content == OPEN_FILE {
            self.leave_browser(self.browser_origin);
        } else {
            self.open_pane(self.last_content);
        }
    }
    fn focus_pane(&mut self, id: PaneId) {
        if !self.files.available(id) {
            return;
        }
        if id == OPEN_FILE && self.screen.name() != "documents" {
            self.browser_origin = self.last_content;
            match self.switch_screen("documents", OPEN_FILE) {
                Ok(()) => self.prepare_file_pane(OPEN_FILE),
                Err(error) => self.error = Some(error),
            }
            return;
        }
        if id == CANVAS && self.screen.name() == "documents" {
            self.leave_browser(CANVAS);
            return;
        }
        let preparing = self.active() != id && self.input.editor_owner() != Some(id);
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
            && let Some(pane) = self.screen.pane(id)
            && let Err(error) =
                pane.widget
                    .configure(&mut self.widgets.select(id, &self.canvas, &self.ink))
        {
            self.error = Some(error.to_string());
            return;
        }
        if preparing
            && id != OPEN_FILE
            && let Some(editor) = self.widgets.editor(id)
        {
            editor.session.open();
        }
        self.update_utilities();
        self.open_pane(id);
    }
    fn open_pane(&mut self, id: PaneId) {
        self.host.open(
            id,
            self.screen.layout(),
            self.terminal_size,
            &mut self.focus,
        );
        self.input.reset();
        self.remember_focus();
    }
    fn apply_config(&mut self, configuration: Configuration) -> Result<(), String> {
        let screen = configuration
            .screen(self.screen.name())
            .ok_or("Missing active Paint screen")?
            .clone();
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        let actions = config::actions(self.configuration.path().is_some(), &screen);
        let keymap = config::keymap(&actions)?;
        self.widgets.configure(&screen, &self.canvas, &self.ink)?;
        if let Some(outcome) = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .cancel_pointer(Instant::now(), |id| {
                self.widgets.select(id, &self.canvas, &self.ink)
            })
            && let Some(message) = outcome.message()
        {
            self.message(message);
        }
        self.focus = focus;
        self.screen = screen;
        self.actions = actions;
        self.input.set_keymap(keymap);
        self.configuration.publish(configuration);
        Ok(())
    }
    fn action(&mut self, action: Action) {
        if matches!(action, Action::FocusPane(UNSAVED | OVERWRITE)) {
            return;
        }
        if matches!(action, Action::Escape | Action::Parent)
            && matches!(self.active(), UNSAVED | OVERWRITE)
        {
            self.decide(self.active(), Decision::Cancel);
            return;
        }
        if matches!(action, Action::Escape | Action::Parent)
            && matches!(self.active(), SAVE_FILE | OPEN_FILE | EXPORT_FILE)
        {
            self.files.cancel();
        }
        if matches!(action, Action::Escape | Action::Parent)
            && self.active() == OPEN_FILE
            && self.screen.name() == "documents"
        {
            self.leave_browser(self.browser_origin);
            return;
        }
        if self.configuration.session_mut().action(action)
            || self.host.navigate(&mut self.focus, action)
        {
            self.reconcile_focus();
            return;
        }
        let active = self.active();
        if matches!(
            action,
            Action::Save | Action::SaveClose | Action::Custom("submit")
        ) {
            if matches!(active, UNSAVED | OVERWRITE) {
                return;
            }
            if (active != OPEN_FILE || self.widgets.open.path_focused())
                && self.widgets.editor(active).is_some()
            {
                self.editor_action(active, action);
                return;
            }
        }
        match action {
            Action::QUIT => self.request_quit(),
            Action::Custom("new") => self.request_new(),
            Action::Custom("forceQuit") => self.quit = true,
            Action::Save => self.start_save(false),
            Action::SaveClose => self.start_save(true),
            Action::FocusPane(id) => {
                self.files.cancel();
                self.focus_pane(id);
            }
            Action::Help => self.focus_pane(HELP),
            Action::Commands => self.focus_pane(COMMANDS),
            Action::Custom(command)
                if command == "discardConfig" || command.starts_with("edit") =>
            {
                let pane = self.active();
                self.error = self
                    .configuration
                    .edit_command(command, self.screen.name(), pane.0)
                    .err()
                    .map(|e| e.to_string());
            }
            _ => (),
        }
    }
    fn paint(&self) -> myr_paint::Pixel {
        (self.ink.tool == Tool::Pencil).then_some(self.ink.rgb())
    }
    fn message(&mut self, message: Message) {
        if matches!(
            message,
            Message::Begin(_) | Message::Stroke(..) | Message::Undo | Message::Redo
        ) {
            self.files.notice = None;
        }
        match message {
            Message::Action(action) => self.action(action),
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
                self.widgets
                    .tools
                    .table
                    .content
                    .session
                    .picker
                    .rows
                    .select(&index);
            }
            Message::Color(index) => {
                self.ink.color = index;
                self.widgets
                    .palette
                    .table
                    .content
                    .session
                    .picker
                    .rows
                    .select(&index);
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
            Message::Decide(id, decision) => self.decide(id, decision),
            Message::OpenDocument(message) => match message {
                OpenMessage::Action(action) => self.editor_action(OPEN_FILE, action),
                OpenMessage::Visit(path) => self.visit_document(path),
                OpenMessage::Preview(path) => self.preview_document(path),
            },
            Message::Utility(message) => {
                let intent = match self
                    .configuration
                    .session_mut()
                    .input(&mut self.input, &mut self.host, &mut self.focus)
                    .complete_utility(
                        &mut self.widgets.utilities,
                        message,
                        self.screen.layout(),
                        self.terminal_size,
                    ) {
                    Ok(intent) => intent,
                    Err(error) => {
                        self.error = Some(error);
                        return;
                    }
                };
                if let Some(UtilityIntent::Action(action) | UtilityIntent::Invocation(action, _)) =
                    intent
                {
                    self.widget_event(WidgetEvent::Action(action, 1));
                }
            }
        }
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
            .session
            .picker
            .rows
            .select(&self.ink.color);
    }
    fn editor_action(&mut self, id: PaneId, action: Action) {
        if !matches!(
            action,
            Action::Save | Action::SaveClose | Action::Custom("submit")
        ) {
            self.action(action);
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
        let result: Result<(), String> = match id {
            BRUSH => self
                .widgets
                .brush
                .brush_value()
                .map(|brush| self.ink.brush = brush),
            RESIZE => self
                .widgets
                .resize
                .number(editors::WIDTH)
                .and_then(|w| self.widgets.resize.number(editors::HEIGHT).map(|h| (w, h)))
                .and_then(|(w, h)| self.canvas.resize(w, h).map_err(str::to_string)),
            COLOR_PICKER => self.widgets.color.value().and_then(|rgb| {
                self.ink.select_color(rgb)?;
                self.refresh_palette();
                Ok(())
            }),
            _ => return,
        };
        let editor = match id {
            BRUSH => &mut self.widgets.brush,
            RESIZE => &mut self.widgets.resize,
            _ => &mut self.widgets.color.editor,
        };
        match result {
            Err(error) => editor.error = Some(error),
            Ok(()) => {
                editor.error = None;
                editor.session.form.mark_saved();
                self.files.notice = None;
                self.clamp_cursor();
                if matches!(action, Action::SaveClose | Action::Custom("submit")) {
                    self.focus_pane(CANVAS);
                }
            }
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        if !self.reconcile_focus() {
            return true;
        }
        let result = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| {
                self.widgets.select(id, &self.canvas, &self.ink)
            });
        if !self.reconcile_focus() {
            return true;
        }
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled) => (),
            Ok(InputResult::Message(message)) => self.message(message),
            Ok(InputResult::Action(action, _)) => self.action(action),
            Ok(InputResult::Focus(id, mouse)) => {
                self.focus_pane(id);
                if self.active() == id && self.files.available(id) {
                    self.widget_event(WidgetEvent::Mouse(mouse));
                }
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        if !self.files.available(id) {
            return;
        }
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        if let Some(result) = render.draw_builtin(
            frame,
            settings,
            self.configuration.session_mut(),
            Some(&mut self.widgets.utilities),
        ) {
            if let Err(error) = result {
                self.error = Some(error.to_string());
            }
            return;
        }
        let area = presentation.area;
        let theme = presentation.theme;
        let mut pane = Pane::from_definition(PANES.get(id))
            .with_title(&settings.title.value)
            .focused(presentation.focused)
            .active(presentation.active);
        if !settings.border.value {
            pane = pane.borderless();
        }
        if id == CANVAS && self.screen.name() == "documents" && self.active() == OPEN_FILE {
            pane.with_widget(open::CanvasPreview(&self.widgets.open))
                .draw(frame, area, theme);
        } else {
            pane.with_widget(self.widgets.select(id, &self.canvas, &self.ink))
                .draw(frame, area, theme);
        }
    }
}
impl Application for App {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: self.configuration.session_mut(),
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            terminal: self.terminal_size,
            input: &mut self.input,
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
        self.reconcile_focus();
        let rows = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);
        let theme = self.theme();
        frame.render_widget(
            Paragraph::new(vec![
                theme.line(
                    format!(
                        "myr paint · {}{}",
                        self.files
                            .path
                            .as_ref()
                            .map(|p| p
                                .file_name()
                                .unwrap_or(p.as_os_str())
                                .to_string_lossy()
                                .into_owned())
                            .unwrap_or_else(|| "untitled".into()),
                        if self.files.dirty(&self.canvas, &self.ink) {
                            " *"
                        } else {
                            ""
                        }
                    ),
                    Role::Strong,
                ),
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
            ]),
            rows[0],
        );
        let panes = self
            .host
            .prepare(&self.screen, self.terminal_size, rows[1], &mut self.focus);
        let actions = self.update_utilities();
        self.widgets.canvas.area = Default::default();
        if panes.error().is_some() {
            let hint = if self.screen.name() == "documents" {
                "Open needs 24×9 or larger."
            } else {
                "Enlarge the terminal to draw."
            };
            frame.render_widget(Paragraph::new(hint), rows[1]);
        }
        let entered = self.context().mode != Mode::Pane;
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane)
        });
        let context = self.context();
        let mode = self.input.mode_label(context);
        let notice = self
            .files
            .notice
            .as_deref()
            .filter(|_| self.active() == CANVAS && context.mode == Mode::Normal);
        let width = usize::from(rows[2].width);
        let footer = match (&self.error, notice) {
            (Some(error), _) => theme.line(format!("{mode} · {error}"), Role::Negative),
            (None, Some(notice)) => theme.line(format!("{mode} · {notice}"), Role::Muted),
            (None, None) => {
                let hint = self.hint(context.mode, &actions);
                let mut line = theme.line(mode, Role::Muted);
                for command in hint.split(" · ") {
                    let span = theme.span(format!(" · {command}"), Role::Muted);
                    if line.width() + span.width() <= width {
                        line.spans.push(span);
                    }
                }
                line
            }
        };
        frame.render_widget(Paragraph::new(myr::table::clip(&footer, width)), rows[2]);
    }
    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(key),
            Event::Paste(text) => WidgetEvent::Paste(text),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            Event::Resize(_, _) => {
                self.widgets.canvas.area = Default::default();
                self.widgets.canvas.follow = true;
                return true;
            }
            _ => return false,
        };
        self.widget_event(event)
    }
    fn tick(&mut self, _: Instant) -> bool {
        let mut changed = self.poll_document();
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.configuration.poll(ready) {
            self.error = result
                .map_err(|e| e.to_string())
                .and_then(|c| self.apply_config(c))
                .err();
            changed = true;
        }
        changed
    }
    fn finished(&self) -> bool {
        self.quit
    }
    fn mouse_tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Motion
    }
    fn pointer_cancelled(&mut self, pane: PaneId, button: MouseButton) -> bool {
        let result = self
            .widgets
            .select(pane, &self.canvas, &self.ink)
            .event(WidgetEvent::PointerCancelled(button), Instant::now());
        if let Some(message) = result.message() {
            self.message(message);
        }
        true
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.configuration.take_editor_request().or_else(|| {
            self.configuration
                .session_mut()
                .input(&mut self.input, &mut self.host, &mut self.focus)
                .take_editor_request(|id| self.widgets.select(id, &self.canvas, &self.ink))
        })
    }
    fn editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        if self.input.editor_owner().is_some() {
            let outcome = self.input.editor_finished(result, |id| {
                self.widgets.select(id, &self.canvas, &self.ink)
            });
            if let Some(message) = outcome.and_then(|o| o.message()) {
                self.message(message);
            }
            return;
        }
        self.error = self
            .configuration
            .editor_finished(result)
            .err()
            .map(|e| e.to_string());
    }
    fn editor_notice(&mut self, message: &str) {
        self.error = Some(message.into());
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut demo = false;
    let mut document = None;
    let mut documents = None;
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myr-paint/ui.myr"));
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--documents-dir" => {
                documents = Some(PathBuf::from(
                    args.next().ok_or("--documents-dir requires a path")?,
                ))
            }
            "--demo" => demo = true,
            "--no-config" => config = None,
            "--config" => config = Some(args.next().ok_or("--config requires a path")?.into()),
            "--help" | "-h" => {
                println!(
                    "myr-paint [DOCUMENT.myrpaint] [--demo] [--documents-dir PATH] [--config PATH | --no-config]\n\nDrag to draw. hjkl moves. P then hjkl paints while moving. Shift+H/J/K/L changes panes.\nd pencil · e eraser · u undo · Ctrl-r redo.\nc canvas; t tools; a palette; b brush; r resize; n new color; ? help; :theme; q quits.\nUser configuration: $XDG_CONFIG_HOME/myr-paint/ui.myr or ~/.config/myr-paint/ui.myr\n:new starts a blank drawing; Ctrl-s / :w saves an editable .myrpaint document; :openFile loads one; :export writes PNG/JPEG/SVG.\nDefault documents: Pictures/Myr Paint in your user folders. Relative file-pane paths use that folder or the current document folder.\nq asks about unsaved work; :q! discards and exits."
                );
                return Ok(());
            }
            _ if !arg.starts_with('-') && document.is_none() => document = Some(PathBuf::from(arg)),
            _ => return Err(format!("Unknown argument {arg}").into()),
        }
    }
    if demo && document.is_some() {
        return Err("Choose either --demo or a document path".into());
    }
    let mut app = App::new(
        demo,
        config,
        documents.map(Ok).unwrap_or_else(files::default_directory)?,
    )?;
    if let Some(path) = document {
        app.load_document(path)?;
    }
    terminal::run(&mut app)?;
    Ok(())
}

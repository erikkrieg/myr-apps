use crate::{
    editors::Editor,
    files::file_editor,
    preview::{Drawing, Loader},
    views::OPEN_FILE,
};
use myr::{
    Widget,
    crossterm::event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Context, Mode, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        style::{Color, Style},
        widgets::{Paragraph, Wrap},
    },
    table::{
        Column, SelectionEvent, SelectionTable, Table, TableOptions, TableSession, TableWidget,
    },
    theme::Role,
    widget::{Event, Outcome, View},
};
use myr_paint::Canvas;
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

pub enum OpenMessage {
    Action(Action),
    Visit(PathBuf),
    Preview(Option<PathBuf>),
}

pub struct OpenBrowser {
    pub editor: Editor,
    pub directory: PathBuf,
    pub table: SelectionTable<PathBuf>,
    pub loader: Loader,
    pub loaded: Option<Drawing>,
    pub preview: Option<Canvas>,
    pub preview_error: Option<String>,
    settings: myr::form::FormSettings,
    path_focused: bool,
    path_area: Rect,
    list_area: Rect,
}
impl OpenBrowser {
    pub fn new() -> Self {
        Self {
            editor: file_editor(OPEN_FILE, ""),
            directory: PathBuf::from("."),
            table: Self::table(Vec::new()),
            loader: Loader::default(),
            loaded: None,
            preview: None,
            preview_error: None,
            settings: Default::default(),
            path_focused: false,
            path_area: Rect::default(),
            list_area: Rect::default(),
        }
    }
    fn table(entries: Vec<(PathBuf, String)>) -> SelectionTable<PathBuf> {
        let picker = Picker::new(
            entries
                .iter()
                .map(|(path, name)| Item::new(path.clone(), name, ""))
                .collect(),
        )
        .unwrap();
        let table = Table::new(
            vec![Column::text("documents", |name: &String| name.clone().into()).unsortable()],
            entries,
            None,
        )
        .unwrap()
        .without_header();
        let mut table = TableWidget::new(TableSession::new(table, picker).unwrap());
        table.configure(&TableOptions {
            multi_select: false,
            filtering: true,
            sorting: false,
            activate: true,
            ..Default::default()
        });
        table.with_selection_events().with_hover_selection(true)
    }
    pub fn show_directory(
        &mut self,
        directory: PathBuf,
        entries: Vec<(PathBuf, String)>,
        selected: Option<&Path>,
    ) {
        self.editor = file_editor(OPEN_FILE, &directory.to_string_lossy());
        self.editor.configure(&self.settings);
        self.directory = directory;
        self.table = Self::table(entries);
        if let Some(selected) = selected {
            self.table
                .session
                .picker
                .rows
                .select(&selected.to_path_buf());
        }
        self.path_focused = false;
        self.clear_preview();
    }
    pub fn clear_preview(&mut self) {
        self.loader.cancel();
        self.loaded = None;
        self.preview = None;
        self.preview_error = None;
    }
    pub fn selected(&self) -> Option<PathBuf> {
        self.table.session.picker.rows.current().cloned()
    }
    pub fn path_focused(&self) -> bool {
        self.path_focused
    }
    fn edit_path(&mut self, now: Instant) {
        self.path_focused = true;
        if self.settings.open == myr::form::FormOpen::Editor && self.settings.editor_enabled {
            self.editor.session.open();
        } else {
            self.editor.event(Event::Action(Action::Insert, 1), now);
        }
    }
}
impl Widget for OpenBrowser {
    type Settings = myr::form::FormSettings;
    type Message = OpenMessage;
    fn configure(&mut self, settings: &Self::Settings) {
        self.settings = *settings;
        self.editor.configure(settings);
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.editor.take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<OpenMessage> {
        match self.editor.editor_finished(result) {
            Outcome::Message(action) => Outcome::Message(OpenMessage::Action(action)),
            Outcome::Handled => Outcome::Handled,
            Outcome::Ignored => Outcome::Ignored,
        }
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        if self.path_focused {
            self.editor.context(pane)
        } else {
            self.table.context(pane)
        }
    }
    fn commands(&self) -> Vec<myr::commands::Command> {
        if self.path_focused {
            self.editor.commands()
        } else {
            Vec::new()
        }
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = if self.path_focused {
            self.editor.bindings(pane)
        } else {
            self.table.bindings(pane)
        };
        if !self.path_focused {
            for (key, action, label) in [
                (Key::char('i'), "editPath", "Enter a file or folder path"),
                (
                    Key::code(KeyCode::Backspace),
                    "parentFolder",
                    "Browse parent folder",
                ),
                (Key::ctrl('r'), "refreshFolder", "Refresh folder"),
            ] {
                bindings.push(
                    Binding::new(vec![key], Action::Custom(action), label)
                        .command(action)
                        .pane(pane)
                        .command_scope(CommandScope::Pane),
                );
            }
            bindings.push(
                Binding::new(
                    vec![Key::code(KeyCode::Tab)],
                    Action::Custom("editPath"),
                    "Enter a file or folder path",
                )
                .pane(pane)
                .command_scope(CommandScope::Pane),
            );
        }
        bindings
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<OpenMessage> {
        let clicked = matches!(&event, Event::Mouse(m)
            if m.kind == MouseEventKind::Down(MouseButton::Left));
        if clicked || matches!(event, Event::Key(_) | Event::Paste(_) | Event::Action(..)) {
            self.loader.cancel_open();
        }
        match event {
            Event::Action(Action::Custom("editPath"), _) => {
                self.edit_path(now);
                return Outcome::Handled;
            }
            Event::Action(Action::Escape, _)
                if self.path_focused && self.editor.session.mode() == Mode::Normal =>
            {
                self.path_focused = false;
                return Outcome::Handled;
            }
            Event::Action(Action::Custom("parentFolder"), _) => {
                return self
                    .directory
                    .parent()
                    .map(|p| Outcome::Message(OpenMessage::Visit(p.to_path_buf())))
                    .unwrap_or(Outcome::Handled);
            }
            Event::Action(Action::Custom("refreshFolder"), _) => {
                return Outcome::Message(OpenMessage::Visit(self.directory.clone()));
            }
            _ => (),
        }
        if let Event::Mouse(mouse) = &event {
            let position = Position::new(mouse.column, mouse.row);
            if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                if self.path_area.contains(position) && !self.path_focused {
                    self.edit_path(now);
                    return Outcome::Handled;
                }
                if self.list_area.contains(position) {
                    self.path_focused = false;
                }
            }
        }
        if self.path_focused {
            return match self.editor.event(event, now) {
                Outcome::Message(action) => Outcome::Message(OpenMessage::Action(action)),
                Outcome::Handled => Outcome::Handled,
                Outcome::Ignored => Outcome::Ignored,
            };
        }
        match self.table.event(event, now) {
            Outcome::Message(SelectionEvent::Activated(path)) => {
                Outcome::Message(OpenMessage::Visit(path))
            }
            Outcome::Message(SelectionEvent::Changed(path)) => {
                Outcome::Message(OpenMessage::Preview(path))
            }
            Outcome::Handled => Outcome::Handled,
            Outcome::Ignored => Outcome::Ignored,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let header_height = if self.path_focused {
            view.area.height.min(7)
        } else {
            view.area.height.saturating_sub(3).min(3)
        };
        self.path_area = Rect::new(view.area.x, view.area.y, view.area.width, header_height);
        if self.path_focused {
            self.editor.render(
                frame,
                View {
                    area: self.path_area,
                    ..view
                },
            );
        } else if header_height > 0 {
            let mut lines = Vec::new();
            let error = self.editor.error.as_ref().or(self.preview_error.as_ref());
            if header_height > 1 || error.is_none() {
                let mut path = view
                    .theme
                    .line(self.directory.to_string_lossy(), Role::Text);
                let width = usize::from(self.path_area.width);
                if path.width() > width
                    && let Some(name) = self.directory.file_name()
                {
                    path = view
                        .theme
                        .line(format!("…/{}", name.to_string_lossy()), Role::Text);
                }
                lines.push(myr::table::clip(&path, width));
            }
            if let Some(error) = error {
                lines.push(view.theme.line(error, Role::Negative));
            } else if header_height > 1 {
                lines.push(
                    view.theme
                        .line("Backspace parent · Ctrl-r refresh", Role::Muted),
                );
            }
            frame.render_widget(Paragraph::new(lines), self.path_area);
        }
        let body = Rect::new(
            view.area.x,
            self.path_area.bottom(),
            view.area.width,
            view.area.height - header_height,
        );
        let list = body;
        self.list_area = list;
        self.table.render(
            frame,
            View {
                area: list,
                outer: list,
                bordered: false,
                focused: view.focused && !self.path_focused,
                ..view
            },
        );
        if self.table.session.picker.rows.ids().is_empty() && list.height > 1 {
            frame.render_widget(
                Paragraph::new(view.theme.line("No matching documents", Role::Muted)),
                Rect::new(list.x, list.y + 1, list.width, list.height - 1),
            );
        }
    }
}

pub struct CanvasPreview<'a>(pub &'a OpenBrowser);
impl Widget for CanvasPreview<'_> {
    type Settings = ();
    type Message = crate::Message;
    fn configure(&mut self, _: &()) {}
    fn render(&mut self, frame: &mut Frame, view: View) {
        if self.0.loader.loading() {
            frame.render_widget(
                Paragraph::new(view.theme.line("Loading document…", Role::Muted)),
                view.area,
            );
        } else if let Some(error) = &self.0.preview_error {
            frame.render_widget(
                Paragraph::new(view.theme.line(error, Role::Negative)).wrap(Wrap { trim: false }),
                view.area,
            );
        } else if let Some(canvas) = &self.0.preview {
            let name = self
                .0
                .selected()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            let label = format!(
                "{name} · {} × {} · {} painted",
                canvas.width(),
                canvas.height(),
                canvas.painted()
            );
            frame.render_widget(
                Paragraph::new(view.theme.line(label, Role::Accent)),
                Rect::new(
                    view.area.x,
                    view.area.y,
                    view.area.width,
                    view.area.height.min(1),
                ),
            );
            let area = Rect::new(
                view.area.x,
                view.area.y + view.area.height.min(2),
                view.area.width,
                view.area.height.saturating_sub(2),
            );
            render_image(frame, area, canvas, view);
        } else {
            frame.render_widget(
                Paragraph::new(
                    view.theme
                        .line("Focus a saved document to view it here", Role::Muted),
                ),
                view.area,
            );
        }
    }
}
fn render_image(frame: &mut Frame, area: Rect, canvas: &Canvas, view: View) {
    if area.width < 2 || area.height == 0 {
        return;
    }
    let scale = (f64::from(area.width / 2) / canvas.width() as f64)
        .min(f64::from(area.height) / canvas.height() as f64)
        .min(1.0);
    let width = (canvas.width() as f64 * scale).floor().max(1.0) as u16;
    let height = (canvas.height() as f64 * scale).floor().max(1.0) as u16;
    let x = area.x + (area.width - width * 2) / 2;
    for row in 0..height {
        for col in 0..width {
            let left = usize::from(col) * canvas.width() / usize::from(width);
            let right = usize::from(col + 1) * canvas.width() / usize::from(width);
            let top = usize::from(row) * canvas.height() / usize::from(height);
            let bottom = usize::from(row + 1) * canvas.height() / usize::from(height);
            let mut channels = [0u64; 3];
            let mut count = 0;
            // Include every source pixel so isolated marks survive a smaller viewport.
            for y in top..bottom {
                for x in left..right {
                    if let Some(rgb) = canvas.pixels()[y * canvas.width() + x] {
                        for (sum, value) in channels.iter_mut().zip(rgb) {
                            *sum += u64::from(value);
                        }
                        count += 1;
                    }
                }
            }
            let rgb = if count > 0 {
                channels.map(|c| (c / count) as u8)
            } else if (row + col).is_multiple_of(2) {
                [235, 239, 244]
            } else {
                [215, 222, 231]
            };
            let (text, style) = if view.theme.color {
                (
                    "  ",
                    Style::default().bg(Color::Rgb(rgb[0], rgb[1], rgb[2])),
                )
            } else {
                (
                    if count > 0 { "##" } else { "··" },
                    view.theme.style(Role::Text),
                )
            };
            frame.render_widget(
                Paragraph::new(text).style(style),
                Rect::new(x + col * 2, area.y + row, 2, 1),
            );
        }
    }
}

use crate::{editors::Editor, files::file_editor, views::OPEN_FILE};
use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind},
    focus::{Context, Mode, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        style::{Color, Style},
        widgets::{Block, Padding, Paragraph, Wrap},
    },
    table::{Column, Table, TableOptions, TableSession, TableWidget},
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
    pub table: TableWidget<PathBuf>,
    pub preview: Option<Canvas>,
    pub preview_error: Option<String>,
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
            preview: None,
            preview_error: None,
            path_focused: false,
            path_area: Rect::default(),
            list_area: Rect::default(),
        }
    }
    fn table(entries: Vec<(PathBuf, String)>) -> TableWidget<PathBuf> {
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
            filtering: true,
            sorting: false,
            activate: true,
            ..Default::default()
        });
        table
    }
    pub fn show_directory(
        &mut self,
        directory: PathBuf,
        entries: Vec<(PathBuf, String)>,
        selected: Option<&Path>,
    ) {
        self.editor = file_editor(OPEN_FILE, &directory.to_string_lossy());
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
        self.preview = None;
        self.preview_error = None;
    }
    pub fn editing_path(&self) -> bool {
        self.path_focused
    }
    pub fn selected(&self) -> Option<PathBuf> {
        self.table.session.picker.rows.current().cloned()
    }
    fn edit_path(&mut self, now: Instant) {
        self.path_focused = true;
        self.editor.event(
            Event::Key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE)),
            now,
        );
    }
}
impl Widget for OpenBrowser {
    type Settings = ();
    type Message = OpenMessage;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        if self.path_focused {
            self.editor.context(pane)
        } else {
            self.table.context(pane)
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
            if !self.path_focused
                && self.table.session.mode() == Mode::Normal
                && matches!(
                    mouse.kind,
                    MouseEventKind::Moved | MouseEventKind::Down(MouseButton::Left)
                )
                && let Some(path) = self.table.session.picker.rows.row_at(position).cloned()
            {
                if self.selected().as_ref() != Some(&path) {
                    self.table.session.picker.rows.select(&path);
                    return Outcome::Message(OpenMessage::Preview(Some(path)));
                }
                return if mouse.kind == MouseEventKind::Moved {
                    Outcome::Ignored
                } else {
                    Outcome::Handled
                };
            }
        }
        if self.path_focused {
            return match self.editor.event(event, now) {
                Outcome::Message(action) => Outcome::Message(OpenMessage::Action(action)),
                Outcome::Handled => Outcome::Handled,
                Outcome::Ignored => Outcome::Ignored,
            };
        }
        let before = self.selected();
        let outcome = self.table.event(event, now);
        match outcome {
            Outcome::Message(path) => Outcome::Message(OpenMessage::Visit(path)),
            _ if before != self.selected() => {
                Outcome::Message(OpenMessage::Preview(self.selected()))
            }
            Outcome::Handled => Outcome::Handled,
            _ => Outcome::Ignored,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let header_height = if self.path_focused { 7 } else { 3 }.min(view.area.height);
        self.path_area = Rect::new(view.area.x, view.area.y, view.area.width, header_height);
        if self.path_focused {
            self.editor.render(
                frame,
                View {
                    area: self.path_area,
                    ..view
                },
            );
        } else {
            frame.render_widget(
                Paragraph::new(vec![
                    view.theme
                        .line(self.directory.to_string_lossy(), Role::Text),
                    view.theme.line(
                        self.editor.error.as_deref().unwrap_or(
                            "i file path · Enter open · Backspace parent · Ctrl-r refresh",
                        ),
                        if self.editor.error.is_some() {
                            Role::Negative
                        } else {
                            Role::Muted
                        },
                    ),
                ])
                .wrap(Wrap { trim: false }),
                self.path_area,
            );
        }
        let body = Rect::new(
            view.area.x,
            self.path_area.bottom(),
            view.area.width,
            view.area.height - header_height,
        );
        let (list, preview) = if body.width >= 68 {
            let width = body.width / 2;
            (
                Rect::new(body.x, body.y, width, body.height),
                Rect::new(
                    body.x + width + 1,
                    body.y,
                    body.width - width - 1,
                    body.height,
                ),
            )
        } else {
            let height = body.height / 2;
            (
                Rect::new(body.x, body.y, body.width, height),
                Rect::new(body.x, body.y + height, body.width, body.height - height),
            )
        };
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
        let block = Block::bordered()
            .title(" preview ")
            .border_style(view.theme.style(Role::Muted))
            .padding(Padding::uniform(1));
        let area = block.inner(preview);
        frame.render_widget(block, preview);
        if let Some(error) = &self.preview_error {
            frame.render_widget(
                Paragraph::new(view.theme.line(error, Role::Negative)).wrap(Wrap { trim: false }),
                area,
            );
        } else if let Some(canvas) = &self.preview {
            thumbnail(frame, area, canvas, view);
        } else {
            frame.render_widget(
                Paragraph::new(
                    view.theme
                        .line("Select a .myrpaint file to preview", Role::Muted),
                )
                .wrap(Wrap { trim: false }),
                area,
            );
        }
    }
}
fn thumbnail(frame: &mut Frame, area: Rect, canvas: &Canvas, view: View) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    let scale = (f64::from(area.width / 2) / canvas.width() as f64)
        .min(f64::from(area.height - 1) / canvas.height() as f64)
        .min(1.0);
    let width = (canvas.width() as f64 * scale).floor().max(1.0) as u16;
    let height = (canvas.height() as f64 * scale).floor().max(1.0) as u16;
    let x = area.x + (area.width - width * 2) / 2;
    for row in 0..height {
        for col in 0..width {
            let source_x = usize::from(col) * canvas.width() / usize::from(width);
            let source_y = usize::from(row) * canvas.height() / usize::from(height);
            let pixel = canvas.pixels()[source_y * canvas.width() + source_x];
            let rgb = pixel.unwrap_or(if (row + col).is_multiple_of(2) {
                [235, 239, 244]
            } else {
                [215, 222, 231]
            });
            let (text, style) = if view.theme.color {
                (
                    "  ",
                    Style::default().bg(Color::Rgb(rgb[0], rgb[1], rgb[2])),
                )
            } else {
                (
                    if pixel.is_some() { "##" } else { "··" },
                    view.theme.style(Role::Text),
                )
            };
            frame.render_widget(
                Paragraph::new(text).style(style),
                Rect::new(x + col * 2, area.y + row, 2, 1),
            );
        }
    }
    frame.render_widget(
        Paragraph::new(view.theme.line(
            format!(
                "{} × {} · {} painted",
                canvas.width(),
                canvas.height(),
                canvas.painted()
            ),
            Role::Muted,
        )),
        Rect::new(area.x, area.bottom() - 1, area.width, 1),
    );
}

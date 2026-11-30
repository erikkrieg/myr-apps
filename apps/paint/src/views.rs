use crate::{Ink, Message};
use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind},
    focus::{Context, Kind, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        style::{Color, Style},
        text::{Line, Span},
        widgets::Paragraph,
    },
    table::{Column, Table, TableOptions, TableSession, TableWidget},
    theme::Role,
    widget::{Event, Outcome, View},
};
use myr_paint::{Canvas, Point, Rgb, Tool};
use std::time::Instant;

pub const CANVAS: PaneId = PaneId("canvas");
pub const TOOLS: PaneId = PaneId("tools");
pub const PALETTE: PaneId = PaneId("palette");
pub const BRUSH: PaneId = PaneId("brush");
pub const RESIZE: PaneId = PaneId("resize");
pub const COLOR_PICKER: PaneId = PaneId("newColor");
pub const PRESETS: PaneId = PaneId("palettes");
pub const SAVE_FILE: PaneId = PaneId("saveFile");
pub const OPEN_FILE: PaneId = PaneId("openFile");
pub const EXPORT_FILE: PaneId = PaneId("exportFile");
pub const UNSAVED: PaneId = PaneId("unsaved");
pub const OVERWRITE: PaneId = PaneId("overwrite");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub const PANES: myr::pane_hotkeys::PaneSet<14> = myr::pane_set![
    (CANVAS, "canvas", 'c'),
    (TOOLS, "tools", 't'),
    (PALETTE, "palette", 'a'),
    (BRUSH, "brush", 'b'),
    (RESIZE, "resize canvas", 'r'),
    (COLOR_PICKER, "new color", 'n'),
    (PRESETS, "palettes"),
    (SAVE_FILE, "save document"),
    (OPEN_FILE, "open document", 'o'),
    (EXPORT_FILE, "export image"),
    (UNSAVED, "unsaved work"),
    (OVERWRITE, "replace file"),
    (HELP, "help"),
    (COMMANDS, "commands"),
];

pub struct CanvasView {
    pub cursor: Point,
    pub area: Rect,
    pub left: usize,
    pub top: usize,
    pub follow: bool,
}
impl Default for CanvasView {
    fn default() -> Self {
        Self {
            cursor: (0, 0),
            area: Rect::default(),
            left: 0,
            top: 0,
            follow: true,
        }
    }
}
impl CanvasView {
    fn cell_at(&self, pos: Position) -> Option<Point> {
        self.area.contains(pos).then(|| {
            (
                self.left + ((pos.x - self.area.x) / 2) as usize,
                self.top + (pos.y - self.area.y) as usize,
            )
        })
    }
}
pub struct CanvasWidget<'a> {
    pub canvas: &'a Canvas,
    pub state: &'a mut CanvasView,
    pub ink: &'a Ink,
}
impl Widget for CanvasWidget<'_> {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}
    fn captures_pointer(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = Vec::new();
        for (key, arrow, name, label) in [
            ('h', KeyCode::Left, "left", "Move left"),
            ('j', KeyCode::Down, "down", "Move down"),
            ('k', KeyCode::Up, "up", "Move up"),
            ('l', KeyCode::Right, "right", "Move right"),
        ] {
            for key in [Key::char(key), Key::code(arrow)] {
                bindings.push(binding(pane, key, name, label));
            }
        }
        for (key, name, label) in [
            (Key::char('H'), "paintLeft", "Paint left"),
            (Key::char('J'), "paintDown", "Paint down"),
            (Key::char('K'), "paintUp", "Paint up"),
            (Key::char('L'), "paintRight", "Paint right"),
            (Key::char(' '), "dab", "Paint current cell"),
            (Key::code(KeyCode::Enter), "dab", "Paint current cell"),
            (Key::char('d'), "pencil", "Select pencil"),
            (Key::char('e'), "eraser", "Select eraser"),
            (Key::char('u'), "undo", "Undo stroke"),
            (Key::ctrl('r'), "redo", "Redo stroke"),
            (Key::char('['), "smallerBrush", "Smaller brush"),
            (Key::char(']'), "largerBrush", "Larger brush"),
        ] {
            bindings.push(binding(pane, key, name, label));
        }
        bindings
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<Message> {
        match event {
            Event::PointerCancelled(MouseButton::Left) => Outcome::Message(Message::Cancel),
            Event::Mouse(mouse) => {
                let point = self.state.cell_at(Position::new(mouse.column, mouse.row));
                match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        let Some(point) = point else {
                            return Outcome::Ignored;
                        };
                        self.state.cursor = point;
                        Outcome::Message(Message::Begin(point))
                    }
                    MouseEventKind::Drag(MouseButton::Left) => {
                        if let Some(point) = point {
                            self.state.cursor = point;
                        }
                        Outcome::Message(Message::Extend(point))
                    }
                    MouseEventKind::Up(MouseButton::Left) => {
                        if let Some(point) = point {
                            self.state.cursor = point;
                        }
                        Outcome::Message(Message::End(point))
                    }
                    MouseEventKind::ScrollUp
                    | MouseEventKind::ScrollDown
                    | MouseEventKind::ScrollLeft
                    | MouseEventKind::ScrollRight
                        if !self.canvas.drawing() =>
                    {
                        let horizontal = mouse.modifiers.contains(KeyModifiers::SHIFT)
                            || matches!(
                                mouse.kind,
                                MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight
                            );
                        let forward = matches!(
                            mouse.kind,
                            MouseEventKind::ScrollDown | MouseEventKind::ScrollRight
                        );
                        let (offset, maximum) = if horizontal {
                            (
                                &mut self.state.left,
                                self.canvas
                                    .width()
                                    .saturating_sub((self.state.area.width / 2) as usize),
                            )
                        } else {
                            (
                                &mut self.state.top,
                                self.canvas
                                    .height()
                                    .saturating_sub(self.state.area.height as usize),
                            )
                        };
                        *offset = if forward {
                            offset.saturating_add(3).min(maximum)
                        } else {
                            offset.saturating_sub(3)
                        };
                        self.state.follow = false;
                        Outcome::Handled
                    }
                    _ => Outcome::Ignored,
                }
            }
            Event::Action(Action::Custom(action), count) => {
                match action {
                    "smallerBrush" => return Outcome::Message(Message::BrushSize(false)),
                    "largerBrush" => return Outcome::Message(Message::BrushSize(true)),
                    "pencil" => return Outcome::Message(Message::Tool(0)),
                    "eraser" => return Outcome::Message(Message::Tool(1)),
                    "undo" => return Outcome::Message(Message::Undo),
                    "redo" => return Outcome::Message(Message::Redo),
                    "dab" => {
                        return Outcome::Message(Message::Stroke(
                            self.state.cursor,
                            self.state.cursor,
                        ));
                    }
                    _ => (),
                }
                let (x, y) = self.state.cursor;
                let step = |n| match action {
                    "left" | "paintLeft" => Some((x.saturating_sub(n), y)),
                    "right" | "paintRight" => {
                        Some((x.saturating_add(n).min(self.canvas.width() - 1), y))
                    }
                    "up" | "paintUp" => Some((x, y.saturating_sub(n))),
                    "down" | "paintDown" => {
                        Some((x, y.saturating_add(n).min(self.canvas.height() - 1)))
                    }
                    _ => None,
                };
                let Some(end) = step(count) else {
                    return Outcome::Ignored;
                };
                let start = step(1).unwrap();
                self.state.cursor = end;
                self.state.follow = true;
                if action.starts_with("paint") {
                    Outcome::Message(Message::Stroke(start, end))
                } else {
                    Outcome::Handled
                }
            }
            _ => Outcome::Ignored,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let area = view.area;
        self.state.area = Rect::default();
        let cols = (area.width / 2) as usize;
        let rows = area.height.saturating_sub(3) as usize;
        if cols == 0 || rows == 0 {
            return;
        }
        let cols = cols.min(self.canvas.width());
        let rows = rows.min(self.canvas.height());
        self.state.left = self.state.left.min(self.canvas.width() - cols);
        self.state.top = self.state.top.min(self.canvas.height() - rows);
        let (x, y) = self.state.cursor;
        if self.state.follow {
            self.state.left = self.state.left.min(x).max(x.saturating_sub(cols - 1));
            self.state.top = self.state.top.min(y).max(y.saturating_sub(rows - 1));
            self.state.follow = false;
        }
        let grid = Rect::new(
            area.x + (area.width - cols as u16 * 2) / 2,
            area.y + 2,
            cols as u16 * 2,
            rows as u16,
        );
        self.state.area = grid;
        frame.render_widget(
            Paragraph::new(view.theme.line(
                format!(
                    "{} × {} · {} · {} · {} {}",
                    self.canvas.width(),
                    self.canvas.height(),
                    self.ink.tool.label(),
                    self.ink.name(),
                    self.ink.brush.shape().label(),
                    self.ink.brush.size()
                ),
                Role::Accent,
            )),
            Rect::new(area.x, area.y, area.width, 1),
        );
        let footprint: std::collections::BTreeSet<_> = self
            .ink
            .brush
            .footprint(self.state.cursor, self.canvas.width(), self.canvas.height())
            .into_iter()
            .collect();
        let (left_edge, right_edge) = match self.ink.tool {
            Tool::Pencil => ("[", "]"),
            Tool::Eraser => ("{", "}"),
        };
        for row in 0..rows {
            for col in 0..cols {
                let point = (self.state.left + col, self.state.top + row);
                let pixel = self.canvas.pixels()[point.1 * self.canvas.width() + point.0];
                let rgb = pixel.unwrap_or(if (point.0 + point.1).is_multiple_of(2) {
                    [235, 239, 244]
                } else {
                    [215, 222, 231]
                });
                let fg =
                    if u32::from(rgb[0]) * 299 + u32::from(rgb[1]) * 587 + u32::from(rgb[2]) * 114
                        > 140000
                    {
                        Color::Black
                    } else {
                        Color::White
                    };
                let (text, style) = if view.theme.color {
                    (
                        "  ",
                        Style::default()
                            .bg(Color::Rgb(rgb[0], rgb[1], rgb[2]))
                            .fg(fg),
                    )
                } else {
                    (
                        if pixel.is_some() { "##" } else { "··" },
                        view.theme.style(Role::Text),
                    )
                };
                let cell = Rect::new(grid.x + col as u16 * 2, grid.y + row as u16, 2, 1);
                frame.render_widget(Paragraph::new(text).style(style), cell);
                if view.focused && footprint.contains(&point) {
                    if point.0 == 0 || !footprint.contains(&(point.0 - 1, point.1)) {
                        frame.buffer_mut()[(cell.x, cell.y)].set_symbol(left_edge);
                    }
                    if !footprint.contains(&(point.0 + 1, point.1)) {
                        frame.buffer_mut()[(cell.x + 1, cell.y)].set_symbol(right_edge);
                    }
                }
            }
        }
        frame.render_widget(
            Paragraph::new(view.theme.line(
                format!(
                    "col {} · row {} · view {},{}",
                    x + 1,
                    y + 1,
                    self.state.left + 1,
                    self.state.top + 1
                ),
                Role::Muted,
            )),
            Rect::new(area.x, area.bottom() - 1, area.width, 1),
        );
    }
}
fn binding(pane: PaneId, key: Key, name: &'static str, label: &'static str) -> Binding {
    Binding::new(vec![key], Action::Custom(name), label)
        .command(name)
        .pane(pane)
        .kind(Kind::Display)
        .command_scope(CommandScope::Pane)
        .group(BindingGroup::Editing)
}

pub enum Choice {
    Selected(usize),
    Action(Action),
}
impl Choice {
    pub fn message(self, selected: fn(usize) -> Message) -> Message {
        match self {
            Self::Selected(index) => selected(index),
            Self::Action(action) => Message::Action(action),
        }
    }
}

pub struct Choices {
    pub table: TableWidget<usize>,
    hint: &'static str,
    pub buttons: Vec<(&'static str, Action, Rect)>,
}
impl Choices {
    pub fn new(lines: Vec<Line<'static>>, hint: &'static str) -> Self {
        let items = lines
            .iter()
            .enumerate()
            .map(|(i, l)| Item::new(i, l.to_string(), ""))
            .collect();
        let table = Table::new(
            vec![Column::text("", |l: &Line<'static>| l.clone()).unsortable()],
            lines.into_iter().enumerate().collect(),
            None,
        )
        .unwrap()
        .without_header();
        let mut table =
            TableWidget::new(TableSession::new(table, Picker::new(items).unwrap()).unwrap());
        table.configure(&TableOptions {
            filtering: false,
            sorting: false,
            activate: true,
            ..Default::default()
        });
        Self {
            table,
            hint,
            buttons: Vec::new(),
        }
    }
    pub fn tools() -> Self {
        Self::new(vec!["Pencil []  d".into(), "Eraser {}  e".into()], "").with_buttons(&[
            ("b brush", Action::FocusPane(BRUSH)),
            ("r resize", Action::FocusPane(RESIZE)),
            ("new file", Action::Custom("new")),
            ("o open", Action::FocusPane(OPEN_FILE)),
            ("save", Action::FocusPane(SAVE_FILE)),
            ("export", Action::FocusPane(EXPORT_FILE)),
        ])
    }
    pub fn palette(colors: &[(String, Rgb)]) -> Self {
        let mut choices = Self::new(
            colors
                .iter()
                .map(|(name, [r, g, b])| {
                    Line::from(vec![
                        Span::styled("██", Style::default().fg(Color::Rgb(*r, *g, *b))),
                        Span::raw(format!(" {name}")),
                    ])
                })
                .collect(),
            "n new color · :palette",
        );
        choices.buttons = vec![
            (
                "n new color",
                Action::FocusPane(COLOR_PICKER),
                Rect::default(),
            ),
            ("s palettes", Action::FocusPane(PRESETS), Rect::default()),
        ];
        choices
    }
}
impl Choices {
    fn with_buttons(mut self, buttons: &[(&'static str, Action)]) -> Self {
        self.buttons = buttons
            .iter()
            .map(|(label, action)| (*label, *action, Rect::default()))
            .collect();
        self
    }
}
impl Widget for Choices {
    type Settings = ();
    type Message = Choice;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.table.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = self.table.bindings(pane);
        if pane == PALETTE {
            bindings.push(
                Binding::new(
                    vec![Key::char('s')],
                    Action::FocusPane(PRESETS),
                    "Choose drawing palette",
                )
                .command("palette")
                .pane(pane),
            );
        }
        bindings
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let mut positions = Vec::new();
        let (mut x, mut y) = (0u16, 0u16);
        for (label, _, _) in &self.buttons {
            let width = (label.len() as u16 + 4).min(view.area.width);
            if x > 0 && x + width > view.area.width {
                x = 0;
                y += 1;
            }
            positions.push((x, y, width));
            x += width + 1;
        }
        let reserved = if self.buttons.is_empty() { 2 } else { y + 2 };
        let body = Rect::new(
            view.area.x,
            view.area.y,
            view.area.width,
            view.area.height.saturating_sub(reserved),
        );
        self.table.render(frame, View { area: body, ..view });
        for ((label, _, rect), (x, y, width)) in self.buttons.iter_mut().zip(positions) {
            *rect = Rect::default();
            if view.area.height >= reserved {
                *rect = Rect::new(view.area.x + x, body.bottom() + 1 + y, width, 1);
                frame.render_widget(
                    Paragraph::new(view.theme.line(format!("[ {label} ]"), Role::Keybind)),
                    *rect,
                );
            }
        }
        if self.buttons.is_empty() && view.area.height >= 2 {
            frame.render_widget(
                Paragraph::new(view.theme.line(self.hint, Role::Muted)),
                Rect::new(view.area.x, view.area.bottom() - 1, view.area.width, 1),
            );
        }
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Choice> {
        if let Event::Mouse(mouse) = &event
            && mouse.kind == MouseEventKind::Down(MouseButton::Left)
            && let Some((_, action, _)) = self
                .buttons
                .iter()
                .find(|(_, _, rect)| rect.contains(Position::new(mouse.column, mouse.row)))
        {
            return Outcome::Message(Choice::Action(*action));
        }
        let before = self.table.session.picker.rows.current().copied();
        let clicked = matches!(&event,Event::Mouse(m) if m.kind==MouseEventKind::Down(MouseButton::Left) && self.table.session.picker.rows.row_at(Position::new(m.column,m.row)).is_some());
        let result = self.table.event(event, now);
        let after = self.table.session.picker.rows.current().copied();
        if (clicked || before != after)
            && let Some(id) = after
        {
            Outcome::Message(Choice::Selected(id))
        } else {
            match result {
                Outcome::Message(id) => Outcome::Message(Choice::Selected(id)),
                Outcome::Handled => Outcome::Handled,
                Outcome::Ignored => Outcome::Ignored,
            }
        }
    }
}

pub const PALETTES: [&str; 4] = ["Classic", "Catppuccin Mocha", "Catppuccin Latte", "Dracula"];
pub fn palette_colors(index: usize) -> Vec<(String, Rgb)> {
    use myr::theme::{BuiltinTheme, ThemeColor};
    if index == 0 {
        return myr_paint::COLORS
            .iter()
            .map(|(n, rgb)| (n.to_string(), *rgb))
            .collect();
    }
    let palette = match index {
        1 => BuiltinTheme::CatppuccinMocha,
        2 => BuiltinTheme::CatppuccinLatte,
        _ => BuiltinTheme::Dracula,
    }
    .palette();
    [
        ("Accent", palette.accent),
        ("Accent 2", palette.accent2),
        ("Accent 3", palette.accent3),
        ("Accent 4", palette.accent4),
        ("Text", palette.text),
        ("Background", palette.background),
        ("Positive", palette.positive),
        ("Negative", palette.negative),
        ("Warning", palette.warning),
    ]
    .into_iter()
    .filter_map(|(name, color)| {
        let ThemeColor::Rgb(r, g, b) = color else {
            return None;
        };
        Some((name.to_string(), [r, g, b]))
    })
    .collect()
}
impl Choices {
    pub fn presets() -> Self {
        Self::new(
            PALETTES.into_iter().map(Line::from).collect(),
            "Click or j/k to choose",
        )
    }
}

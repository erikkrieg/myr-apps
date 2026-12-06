use crate::Message;
use myr::{
    Widget,
    crossterm::event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Kind, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        style::Modifier,
        text::Line,
        widgets::{Paragraph, Wrap},
    },
    scroll::ScrollState,
    table::{Column, Table, TableOptions, TableSession, TableWidget},
    text::TextView,
    theme::Role,
    widget::{Event, Outcome, View},
};
use myrsweeper::{Difficulty, Game, Phase};
use std::time::{Duration, Instant};

pub const BOARD: PaneId = PaneId("board");
pub const STATUS: PaneId = PaneId("status");
pub const NEW_GAME: PaneId = PaneId("newGame");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub const PANES: myr::pane_hotkeys::PaneSet<5> = myr::pane_set![
    (BOARD, "board", 'b'),
    (STATUS, "status"),
    (NEW_GAME, "new game", 'n'),
    (HELP, "help"),
    (COMMANDS, "commands"),
];

#[derive(Default)]
pub struct BoardView {
    pub cursor: usize,
    pub area: Rect,
    pub left: usize,
    pub top: usize,
}
impl BoardView {
    fn cell_at(&self, pos: Position, width: usize) -> Option<usize> {
        self.area.contains(pos).then(|| {
            (self.top + (pos.y - self.area.y) as usize) * width
                + self.left
                + ((pos.x - self.area.x) / 3) as usize
        })
    }
}
pub struct Board<'a> {
    pub game: &'a Game,
    pub state: &'a mut BoardView,
}
impl Widget for Board<'_> {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = Vec::new();
        for (key, arrow, action, label) in [
            ('h', KeyCode::Left, "left", "Move cell left"),
            ('j', KeyCode::Down, "down", "Move cell down"),
            ('k', KeyCode::Up, "up", "Move cell up"),
            ('l', KeyCode::Right, "right", "Move cell right"),
        ] {
            for key in [Key::char(key), Key::code(arrow)] {
                bindings.push(
                    Binding::new(vec![key], Action::Custom(action), label)
                        .command(action)
                        .pane(pane)
                        .kind(Kind::Display)
                        .command_scope(CommandScope::Pane)
                        .group(BindingGroup::Movement),
                );
            }
        }
        for (key, action, label) in [
            (
                Key::code(KeyCode::Enter),
                "reveal",
                "Reveal cell / clear flagged neighbors",
            ),
            (
                Key::char(' '),
                "reveal",
                "Reveal cell / clear flagged neighbors",
            ),
            (Key::char('f'), "flag", "Flag / unflag cell"),
            (Key::char('c'), "chord", "Clear neighbors when flags match"),
        ] {
            bindings.push(
                Binding::new(vec![key], Action::Custom(action), label)
                    .command(action)
                    .pane(pane)
                    .kind(Kind::Display)
                    .command_scope(CommandScope::Pane)
                    .group(BindingGroup::Custom("Game")),
            );
        }
        bindings
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<Message> {
        let width = self.game.width();
        match event {
            Event::Action(Action::Custom(action), count) => {
                let (x, y) = (self.state.cursor % width, self.state.cursor / width);
                self.state.cursor = match action {
                    "left" => y * width + x.saturating_sub(count),
                    "right" => y * width + x.saturating_add(count).min(width - 1),
                    "up" => y.saturating_sub(count) * width + x,
                    "down" => y.saturating_add(count).min(self.game.height() - 1) * width + x,
                    "reveal" => {
                        return Outcome::Message(
                            if self.game.cells()[self.state.cursor].revealed {
                                Message::Chord(self.state.cursor)
                            } else {
                                Message::Reveal(self.state.cursor)
                            },
                        );
                    }
                    "flag" => return Outcome::Message(Message::Flag(self.state.cursor)),
                    "chord" => return Outcome::Message(Message::Chord(self.state.cursor)),
                    _ => return Outcome::Ignored,
                };
                Outcome::Handled
            }
            Event::Mouse(mouse) => {
                let MouseEventKind::Down(button) = mouse.kind else {
                    return Outcome::Ignored;
                };
                let Some(index) = self
                    .state
                    .cell_at(Position::new(mouse.column, mouse.row), width)
                else {
                    return Outcome::Ignored;
                };
                self.state.cursor = index;
                Outcome::Message(match button {
                    MouseButton::Left if self.game.cells()[index].revealed => Message::Chord(index),
                    MouseButton::Left => Message::Reveal(index),
                    MouseButton::Right => Message::Flag(index),
                    MouseButton::Middle => Message::Chord(index),
                })
            }
            _ => Outcome::Ignored,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let area = view.area;
        let theme = view.theme;
        self.state.area = Rect::default();
        let cols = ((area.width.saturating_sub(3) / 3) as usize).min(self.game.width());
        let rows = (area.height.saturating_sub(4) as usize).min(self.game.height());
        if cols == 0 || rows == 0 {
            frame.render_widget(
                Paragraph::new("Enlarge the board pane to play.").wrap(Wrap { trim: false }),
                area,
            );
            return;
        }
        let (x, y) = (
            self.state.cursor % self.game.width(),
            self.state.cursor / self.game.width(),
        );
        self.state.left = self
            .state
            .left
            .min(x)
            .max(x.saturating_sub(cols - 1))
            .min(self.game.width() - cols);
        self.state.top = self
            .state
            .top
            .min(y)
            .max(y.saturating_sub(rows - 1))
            .min(self.game.height() - rows);
        let grid = Rect::new(
            area.x + 3 + (area.width - 3 - cols as u16 * 3) / 2,
            area.y + 2 + (area.height - 4 - rows as u16) / 2,
            cols as u16 * 3,
            rows as u16,
        );
        self.state.area = grid;
        frame.render_widget(
            Paragraph::new(theme.line(
                format!(
                    "{} · {} mines · {}",
                    self.game.difficulty.label(),
                    self.game.mines(),
                    self.game.phase().label()
                ),
                Role::Accent,
            )),
            Rect::new(area.x, area.y, area.width, 1),
        );
        for col in 0..cols {
            frame.render_widget(
                Paragraph::new(
                    theme.line(format!("{:>2}", self.state.left + col + 1), Role::Muted),
                ),
                Rect::new(grid.x + col as u16 * 3, grid.y - 1, 3, 1),
            );
        }
        for row in 0..rows {
            frame.render_widget(
                Paragraph::new(theme.line(format!("{:>2}", self.state.top + row + 1), Role::Muted)),
                Rect::new(grid.x - 3, grid.y + row as u16, 2, 1),
            );
            for col in 0..cols {
                let index = (self.state.top + row) * self.game.width() + self.state.left + col;
                let cell = self.game.cells()[index];
                let ended = matches!(self.game.phase(), Phase::Lost | Phase::Won);
                let (symbol, role) = if ended && cell.flagged && !cell.mine {
                    ('x', Role::Negative)
                } else if cell.flagged {
                    ('F', Role::Warning)
                } else if cell.mine && ended {
                    ('*', Role::Negative)
                } else if !cell.revealed {
                    ('■', Role::Muted)
                } else if cell.adjacent == 0 {
                    ('·', Role::Muted)
                } else {
                    (
                        char::from(b'0' + cell.adjacent),
                        match cell.adjacent {
                            1 => Role::Accent,
                            2 => Role::Accent2,
                            3 => Role::Accent3,
                            4 => Role::Accent4,
                            _ => Role::Strong,
                        },
                    )
                };
                let selected = index == self.state.cursor && view.focused;
                let text = if selected {
                    format!("[{symbol}]")
                } else {
                    format!(" {symbol} ")
                };
                let style = if cell.flagged {
                    theme
                        .base_style()
                        .patch(theme.style(role))
                        .add_modifier(Modifier::REVERSED)
                } else if selected && theme.color {
                    theme.cursor()
                } else if selected {
                    theme.style(Role::Strong)
                } else {
                    theme.style(role)
                };
                frame.render_widget(
                    Paragraph::new(text).style(style),
                    Rect::new(grid.x + col as u16 * 3, grid.y + row as u16, 3, 1),
                );
            }
        }
        frame.render_widget(
            Paragraph::new(theme.line(
                format!("row {} · col {} · hjkl move", y + 1, x + 1),
                Role::Muted,
            )),
            Rect::new(area.x, area.bottom() - 1, area.width, 1),
        );
    }
}

pub struct Status<'a> {
    pub game: &'a Game,
    pub scroll: &'a mut ScrollState,
    pub now: Duration,
}
impl Widget for Status<'_> {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        myr::text::bindings(pane)
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Message> {
        match TextView::new(&[], self.scroll).event(event, now) {
            Outcome::Ignored => Outcome::Ignored,
            _ => Outcome::Handled,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let t = view.theme;
        let game = self.game;
        let phase = match game.phase() {
            Phase::Won => Role::Positive,
            Phase::Lost => Role::Negative,
            _ => Role::Accent,
        };
        let lines = vec![
            t.line(game.phase().label(), phase), Line::default(),
            t.line(game.difficulty.label(), Role::Strong),
            t.line(format!("{} × {} cells", game.width(), game.height()), Role::Muted),
            Line::default(),
            t.line(format!("{:03} seconds", game.elapsed(self.now).as_secs()), Role::Accent2),
            t.line(format!("{} / {} flags", game.flags(), game.mines()), Role::Warning),
            t.line(format!("{} / {} safe cells", game.revealed(), game.cells().len()-game.mines()), Role::Text),
            Line::default(),
            t.line("Enter / click  reveal", Role::Text),
            t.line("f / right click  flag", Role::Text),
            t.line("c / middle click  clear neighbors", Role::Text),
            t.line("n  choose a new game", Role::Text),
            Line::default(),
            t.line(match game.phase() {
                Phase::Ready => "Your first reveal and its neighbors are safe.",
                Phase::Playing => "Numbers count neighboring mines. Clear a number when its adjacent flags match.",
                Phase::Won => "Every safe cell is clear. Press n to play again.",
                Phase::Lost => "* mine · x incorrect flag. Press n to try again.",
            }, Role::Muted),
        ];
        TextView::new(&lines, self.scroll).render(frame, view);
    }
}

pub fn difficulties() -> TableWidget<Difficulty> {
    let table = Table::new(
        vec![
            Column::text("Difficulty", |d: &Difficulty| d.label().into()).unsortable(),
            Column::content("Board", |d: &Difficulty| {
                let (w, h, _) = d.dimensions();
                format!("{w} × {h}").into()
            })
            .unsortable(),
            Column::value("Mines", |d: &Difficulty| {
                d.dimensions().2.to_string().into()
            })
            .unsortable(),
        ],
        Difficulty::ALL.into_iter().map(|d| (d, d)).collect(),
        None,
    )
    .unwrap();
    let items = Difficulty::ALL
        .into_iter()
        .map(|d| Item::new(d, d.label(), "Start a new board"))
        .collect();
    let mut widget =
        TableWidget::new(TableSession::new(table, Picker::new(items).unwrap()).unwrap());
    widget.configure(&TableOptions {
        multi_select: false,
        filtering: false,
        sorting: false,
        activate: true,
        ..Default::default()
    });
    widget
}

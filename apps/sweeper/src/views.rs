use crate::Message;
use myr::{
    Widget,
    crossterm::event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Kind, PaneId},
    graphics::Graphic,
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
use myrsweeper::{Cell, Difficulty, Game, Phase};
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

const REVEAL: KeyCode = KeyCode::Enter;
const FLAG: char = 'f';
const CHORD: char = 'c';
const REVEAL_HINT: &str = "Reveal cell or open unflagged neighbors";
const MOVES: [(char, KeyCode, &str, &str); 4] = [
    ('h', KeyCode::Left, "left", "Move cell left"),
    ('j', KeyCode::Down, "down", "Move cell down"),
    ('k', KeyCode::Up, "up", "Move cell up"),
    ('l', KeyCode::Right, "right", "Move cell right"),
];

#[derive(Default)]
pub struct BoardView {
    #[cfg(feature = "voxel")]
    pub island: crate::voxel::Island,
    #[cfg(feature = "voxel")]
    island_visible: bool,
    pub cursor: usize,
    pub area: Rect,
    pub left: usize,
    pub top: usize,
}
impl BoardView {
    fn cell_at(&self, pos: Position, width: usize) -> Option<usize> {
        #[cfg(feature = "voxel")]
        if self.island_visible {
            return self.island.cell_at(pos);
        }
        self.area.contains(pos).then(|| {
            (self.top + (pos.y - self.area.y) as usize) * width
                + self.left
                + ((pos.x - self.area.x) / 3) as usize
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Face {
    Covered,
    Flag,
    WrongFlag,
    Mine,
    Open(u8),
}

impl Face {
    pub(crate) fn visible(cell: Cell, phase: Phase) -> Self {
        let ended = matches!(phase, Phase::Lost | Phase::Won);
        if ended && cell.flagged && !cell.mine {
            Self::WrongFlag
        } else if cell.flagged {
            Self::Flag
        } else if cell.mine && ended {
            Self::Mine
        } else if cell.revealed {
            Self::Open(cell.adjacent)
        } else {
            Self::Covered
        }
    }

    pub(crate) fn text(self) -> (char, Role) {
        match self {
            Self::WrongFlag => ('x', Role::Negative),
            Self::Flag => ('F', Role::Warning),
            Self::Mine => ('*', Role::Negative),
            Self::Covered => ('■', Role::Muted),
            Self::Open(0) => ('·', Role::Muted),
            Self::Open(count) => (
                char::from(b'0' + count),
                match count {
                    1 => Role::Accent,
                    2 => Role::Accent2,
                    3 => Role::Accent3,
                    4 => Role::Accent4,
                    _ => Role::Strong,
                },
            ),
        }
    }
}

pub struct Board<'a> {
    pub game: &'a Game,
    pub state: &'a mut BoardView,
    #[cfg(feature = "kitty")]
    pub graphics: myr::graphics::Mode,
    #[cfg(feature = "kitty")]
    pub art: &'a mut crate::graphics::BoardArt,
}
impl Widget for Board<'_> {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = Vec::new();
        for (key, arrow, action, label) in MOVES {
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
            (Key::code(REVEAL), "reveal", REVEAL_HINT),
            (Key::char(' '), "reveal", REVEAL_HINT),
            (Key::char(FLAG), "flag", "Flag / unflag cell"),
            (
                Key::char(CHORD),
                "chord",
                "Open unflagged neighbors when flags match",
            ),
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
        #[cfg(feature = "voxel")]
        if self.graphics != myr::graphics::Mode::Unavailable {
            let mut bind = |key, action, label| {
                bindings.push(
                    Binding::new(vec![Key::char(key)], Action::Custom(action), label)
                        .command(action)
                        .pane(pane)
                        .kind(Kind::Display)
                        .command_scope(CommandScope::Pane)
                        .group(BindingGroup::Custom("Game")),
                );
            };
            bind('v', "cycleView", "Cycle Kitty tiles / Voxel Island / text");
            if self.graphics == myr::graphics::Mode::Graphics && self.state.island.options.enabled {
                bind('m', "motion", "Pause / resume island motion");
                bind('d', "clues", "Switch digit / dot clues");
                if self.game.phase() == Phase::Lost {
                    bind('r', "replay", "Replay the blast");
                }
            }
        }
        #[cfg(all(feature = "kitty", not(feature = "voxel")))]
        if self.graphics != myr::graphics::Mode::Unavailable {
            bindings.push(
                Binding::new(
                    vec![Key::char('v')],
                    Action::Custom("graphics"),
                    "Toggle text / Kitty graphics",
                )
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
                #[cfg(feature = "voxel")]
                if self.graphics != myr::graphics::Mode::Unavailable {
                    let island = &mut self.state.island;
                    if action == "cycleView" {
                        return Outcome::Message(Message::CycleView);
                    }
                    if self.graphics == myr::graphics::Mode::Graphics && island.options.enabled {
                        match action {
                            "motion" => {
                                island.options.paused = !island.options.paused;
                                return Outcome::Handled;
                            }
                            "clues" => {
                                island.options.dots = !island.options.dots;
                                return Outcome::Handled;
                            }
                            "replay" if self.game.phase() == Phase::Lost => {
                                island.replay();
                                return Outcome::Handled;
                            }
                            _ => {}
                        }
                    }
                }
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
                let pos = Position::new(mouse.column, mouse.row);
                let Some(index) = self.state.cell_at(pos, width) else {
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
        #[cfg(feature = "voxel")]
        {
            self.state.island_visible =
                self.graphics == myr::graphics::Mode::Graphics && self.state.island.options.enabled;
        }
        #[cfg(feature = "voxel")]
        if self.state.island_visible {
            self.state.area = self
                .state
                .island
                .render(frame, view, self.game, self.state.cursor);
            return;
        }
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
        let difficulty = self.game.difficulty.label();
        let mut title = theme.line(
            format!(
                "{difficulty} · {} mines · {}",
                self.game.mines(),
                self.game.phase().label()
            ),
            Role::Accent,
        );
        #[cfg(feature = "kitty")]
        if self.graphics == myr::graphics::Mode::Graphics
            && title.width() + " · Kitty".chars().count() <= usize::from(area.width)
        {
            title.spans.push(theme.span(" · Kitty", Role::Muted));
        }
        if title.width() > usize::from(area.width) {
            title = theme.line(difficulty, Role::Accent);
        }
        frame.render_widget(
            Paragraph::new(title),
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
                let face = Face::visible(cell, self.game.phase());
                let (symbol, role) = face.text();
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
                let area = Rect::new(grid.x + col as u16 * 3, grid.y + row as u16, 3, 1);
                let tile = Graphic::new(Paragraph::new(text).style(style));
                #[cfg(feature = "kitty")]
                let tile = tile.image(|| self.art.image(theme.palette(), face, selected));
                frame.render_widget(tile, area);
            }
        }
        let mut position = theme.line(format!("row {} · col {}", y + 1, x + 1), Role::Muted);
        let keys: String = MOVES.iter().map(|entry| entry.0).collect();
        let movement = theme.hint_line(&[(&keys, "move")]);
        if view.focused && position.width() + 3 + movement.width() <= usize::from(area.width) {
            position.spans.push(theme.span(" · ", Role::Muted));
            position.spans.extend(movement.spans);
        }
        frame.render_widget(
            Paragraph::new(position),
            Rect::new(area.x, area.bottom() - 1, area.width, 1),
        );
    }
}

pub struct Status<'a> {
    #[cfg(feature = "voxel")]
    pub island: bool,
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
        let mut lines = vec![
            t.line(game.phase().label(), phase),
            Line::default(),
            t.line(game.difficulty.label(), Role::Strong),
            t.line(
                format!("{} × {} cells", game.width(), game.height()),
                Role::Muted,
            ),
            Line::default(),
            t.line(
                format!("{:03} seconds", game.elapsed(self.now).as_secs()),
                Role::Accent2,
            ),
            t.line(
                format!("{} / {} flags", game.flags(), game.mines()),
                Role::Warning,
            ),
            t.line(
                format!(
                    "{} / {} safe cells",
                    game.revealed(),
                    game.cells().len() - game.mines()
                ),
                Role::Text,
            ),
            Line::default(),
            t.line("Board controls", Role::Strong),
            t.hint_line(&[(&Key::code(REVEAL).label(), "/ click  reveal")]),
            t.hint_line(&[(&FLAG.to_string(), "/ right click  flag")]),
            t.hint_line(&[(
                &CHORD.to_string(),
                "/ middle click  open unflagged neighbors",
            )]),
        ];
        if let Some(key) = PANES.get(NEW_GAME).shortcut() {
            lines.push(t.hint_line(&[(&key.to_string(), "new game")]));
        }
        #[cfg(feature = "voxel")]
        if self.island {
            lines.push(t.hint_line(&[("v", "switch view"), ("d", "clues")]));
            lines.push(t.hint_line(&[("m", "pause / resume motion")]));
            if game.phase() == Phase::Lost {
                lines.push(t.hint_line(&[("r", "replay blast")]));
            }
        }
        let note = match game.phase() {
            Phase::Ready => "Your first reveal and its neighbors are safe.",
            Phase::Playing => concat!(
                "Numbers count nearby mines. Open unflagged neighbors when the flag count ",
                "matches the number. A wrong flag can expose a mine."
            ),
            Phase::Won => "Every safe cell is clear.",
            #[cfg(feature = "voxel")]
            Phase::Lost if self.island => {
                "Connected mines leave stepped craters. An × marks an incorrect flag."
            }
            Phase::Lost => "* mine · x incorrect flag.",
        };
        lines.push(Line::default());
        lines.push(t.line(note, Role::Muted));
        TextView::new(&lines, self.scroll).render(frame, view);
    }
}

pub fn difficulties() -> TableWidget<Difficulty> {
    let table = Table::new(
        vec![
            Column::content("Difficulty", |d: &Difficulty| d.label().into()).unsortable(),
            Column::content("Board", |d: &Difficulty| {
                let (w, h, _) = d.dimensions();
                format!("{w} × {h}").into()
            })
            .unsortable()
            .optional(),
            Column::value("Mines", |d: &Difficulty| {
                d.dimensions().2.to_string().into()
            })
            .unsortable()
            .optional(),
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

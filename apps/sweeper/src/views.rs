use crate::{
    Message,
    grid::{CellPixels, Grid, Scale},
    perf::{Display, Meter},
    zoom::ZoomBar,
};
use myr::{
    Widget,
    commands::Command,
    crossterm::event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Kind, PaneId},
    graphics::Graphic,
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        buffer::Buffer,
        layout::{Position, Rect},
        style::Modifier,
        text::Line,
        widgets::{Paragraph, Wrap},
    },
    scroll::ScrollState,
    table::{Column, SelectionTable, Table, TableOptions, TableSession, TableWidget},
    text::TextView,
    theme::{Role, Theme},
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
    (STATUS, "status", 't'),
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
    pub grid: Grid,
    pub scale: Scale,
    zoom: ZoomBar,
    pixels: Option<CellPixels>,
}

impl BoardView {
    pub fn new_game(&mut self) {
        *self = Self {
            scale: self.scale,
            #[cfg(feature = "voxel")]
            island: self.island.next_game(),
            ..Self::default()
        };
    }

    #[cfg(feature = "voxel")]
    pub fn cells_changed(&mut self, game: &Game) {
        if self.island_visible && !self.grid.area.is_empty() {
            self.island.cells_changed(game);
        }
    }

    pub fn resize(&mut self) {
        self.grid.area = Rect::default();
        self.pixels = None;
        self.zoom = ZoomBar::default();
        #[cfg(feature = "voxel")]
        self.island.resize();
    }

    fn cell_at(&self, pos: Position, width: usize) -> Option<usize> {
        #[cfg(feature = "voxel")]
        if self.island_visible {
            return self.island.cell_at(self.grid, pos, width);
        }
        self.grid.cell_at(pos, width)
    }

    fn pixels(&mut self) -> CellPixels {
        #[cfg(feature = "kitty")]
        return *self.pixels.get_or_insert_with(CellPixels::terminal);
        #[cfg(not(feature = "kitty"))]
        *self.pixels.get_or_insert_with(CellPixels::default)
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

pub(crate) struct CellText {
    pub face: Face,
    pub selected: bool,
    pub theme: Theme,
}

impl myr::ratatui::widgets::Widget for CellText {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let (symbol, role) = self.face.text();
        let flagged = matches!(self.face, Face::Flag | Face::WrongFlag);
        let theme = self.theme;
        let style = if flagged {
            theme
                .base_style()
                .patch(theme.style(role))
                .add_modifier(Modifier::REVERSED)
        } else if self.selected && theme.color {
            theme.cursor()
        } else if self.selected {
            theme.style(Role::Strong)
        } else {
            theme.style(role)
        };
        let x = area.x + area.width / 2;
        let y = area.y + area.height / 2;
        if area.width == 1 {
            let style = if self.selected {
                theme
                    .cursor()
                    .add_modifier(Modifier::REVERSED | Modifier::UNDERLINED)
            } else {
                theme.style(role)
            };
            buf[(x, y)].set_char(symbol).set_style(style);
            return;
        }
        let text = match (area.width, self.selected) {
            (2, true) => format!("›{symbol}"),
            (2, false) => format!(" {symbol}"),
            (_, true) => format!("[{symbol}]"),
            (_, false) => format!(" {symbol} "),
        };
        buf.set_string(x - 1, y, text, style);
    }
}

pub struct Board<'a> {
    pub game: &'a Game,
    pub state: &'a mut BoardView,
    pub meter: Option<&'a mut Meter>,
    #[cfg(feature = "kitty")]
    pub graphics: myr::graphics::Mode,
    #[cfg(feature = "kitty")]
    pub art: &'a mut crate::graphics::BoardArt,
}
impl Board<'_> {
    fn pixels(&mut self) -> CellPixels {
        let pixels = self.state.pixels();
        #[cfg(feature = "kitty")]
        if self.graphics == myr::graphics::Mode::Graphics {
            return pixels.graphics();
        }
        pixels
    }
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
            (Key::char('='), "zoomReset", "Fit the board to the pane"),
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
                bind('u', "cursor", "Cycle island cursor");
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
    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("zoomIn", "Zoom in one step", Action::Custom("zoomIn")),
            Command::new("zoomOut", "Zoom out one step", Action::Custom("zoomOut")),
        ]
    }
    fn captures_pointer(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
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
                    if self.graphics == myr::graphics::Mode::Graphics
                        && island.options.enabled
                        && island.control(action, self.game.phase())
                    {
                        return Outcome::Handled;
                    }
                }
                let pixels = self.pixels();
                if self.state.scale.change(action, self.state.grid, pixels) {
                    return Outcome::Handled;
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
            Event::PointerCancelled(MouseButton::Left) => {
                self.state.zoom.cancel();
                Outcome::Handled
            }
            Event::Mouse(mouse) => {
                let pixels = self.pixels();
                if self
                    .state
                    .zoom
                    .mouse(mouse, &mut self.state.scale, self.state.grid, pixels)
                {
                    return Outcome::Handled;
                }
                let MouseEventKind::Down(button) = mouse.kind else {
                    return Outcome::Ignored;
                };
                let pos = Position::new(mouse.column, mouse.row);
                #[cfg(feature = "voxel")]
                if button == MouseButton::Left
                    && self.state.island_visible
                    && let Some(action) = self.state.island.control_at(pos)
                    && self.state.island.control(action, self.game.phase())
                {
                    return Outcome::Handled;
                }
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
        let pixels = self.pixels();
        let grid =
            self.state
                .grid
                .layout(area, self.game, self.state.cursor, self.state.scale, pixels);
        #[cfg(feature = "voxel")]
        let (grid, island_area) = {
            self.state.island_visible = self.graphics == myr::graphics::Mode::Graphics
                && self.state.island.options.enabled
                && grid.raster.width != 0
                && !grid.area.is_empty();
            if self.state.island_visible {
                let layout =
                    self.state
                        .island
                        .layout(self.game, area, grid, self.state.scale, pixels);
                let grid = layout.grid;
                let occupied = self.state.island.render_board(
                    frame,
                    view,
                    self.game,
                    self.state.cursor,
                    layout,
                );
                (grid, Some(occupied))
            } else {
                self.state.island.hide();
                (grid, None)
            }
        };
        self.state.grid = grid;
        if grid.area.is_empty() {
            self.state.zoom = ZoomBar::default();
            if let Some(meter) = &mut self.meter {
                meter.view(Display::Hidden);
            }
            frame.render_widget(
                Paragraph::new("Enlarge the board pane to play.").wrap(Wrap { trim: false }),
                area,
            );
            return;
        }
        let mut heading = self
            .state
            .zoom
            .draw(frame, view, grid, self.state.scale, pixels);
        if let Some(meter) = &mut self.meter {
            let occupied = Rect::new(
                grid.area.x.saturating_sub(3),
                grid.area.y.saturating_sub(1),
                grid.area.width + 3,
                grid.area.height + 1,
            );
            let display = Display::Text;
            #[cfg(feature = "kitty")]
            let display =
                if self.graphics == myr::graphics::Mode::Graphics && grid.raster.width != 0 {
                    Display::Tiles
                } else {
                    display
                };
            #[cfg(feature = "voxel")]
            let (display, occupied) =
                island_area.map_or((display, occupied), |area| (Display::Voxel, area));
            meter.view(display);
            meter.render(frame, view, occupied, &mut heading);
        }
        #[cfg(feature = "voxel")]
        if island_area.is_some() {
            self.state.island.render_controls(
                frame,
                view,
                self.game,
                self.state.cursor,
                grid,
                heading,
            );
            if let Some(meter) = &mut self.meter {
                meter.drawn(
                    self.state.cursor,
                    self.state.island.cells_ready(),
                    self.state.island.completed_time(),
                );
            }
            return;
        }
        if let Some(meter) = &mut self.meter {
            meter.drawn(self.state.cursor, true, None);
        }
        let style = "Text";
        #[cfg(feature = "kitty")]
        let style = if self.graphics == myr::graphics::Mode::Graphics && grid.raster.width != 0 {
            "Kitty tiles"
        } else {
            style
        };
        let difficulty = self.game.difficulty.label();
        let label = if usize::from(frame.area().width)
            < crate::title::FULL_STATS_WIDTH + 2 + difficulty.len()
        {
            difficulty
        } else {
            style
        };
        frame.render_widget(theme.line(label, Role::Accent), heading);
        let label_spacing = if self.game.width() >= 10 { 3 } else { 2 };
        let sparse_labels = grid.area.width < label_spacing * grid.columns();
        for col in 0..grid.columns() {
            let rect = grid.rect(col, 0);
            let number = grid.left + usize::from(col) + 1;
            if sparse_labels && number != 1 && !number.is_multiple_of(5) {
                continue;
            }
            let x = rect.x + rect.width / 2 - 1;
            frame.render_widget(
                theme.span(format!("{number:>2}"), Role::Muted),
                Rect::new(x, rect.y - 1, 2, 1),
            );
        }
        for row in 0..grid.rows() {
            let rect = grid.rect(0, row);
            let number = grid.top + usize::from(row) + 1;
            frame.render_widget(
                Paragraph::new(theme.line(format!("{number:>2}"), Role::Muted)),
                Rect::new(rect.x - 3, rect.y + rect.height / 2, 2, 1),
            );
        }
        #[cfg(feature = "kitty")]
        let joined = self.graphics == myr::graphics::Mode::Graphics && grid.fractional();
        for (index, area) in grid.cells(self.game.width()) {
            let face = Face::visible(self.game.cells()[index], self.game.phase());
            let selected = index == self.state.cursor && view.focused;
            let tile = Graphic::new(CellText {
                face,
                selected,
                theme,
            });
            #[cfg(feature = "kitty")]
            let tile = tile.image(|| {
                (!joined && grid.raster.width != 0)
                    .then(|| self.art.image(theme.palette(), grid.raster, face, selected))
            });
            frame.render_widget(tile, area);
        }
        #[cfg(feature = "kitty")]
        if joined {
            let image = self.art.board(
                theme.palette(),
                grid,
                self.game,
                view.focused.then_some(self.state.cursor),
            );
            frame.render_widget(image, grid.area);
        }
        let mut position = grid.position(self.state.cursor, self.game, theme, area.width);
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
        lines.push(t.hint_line(&[("scroll", "zoom"), ("=", "fit")]));
        if let Some(key) = PANES.get(NEW_GAME).shortcut() {
            lines.push(t.hint_line(&[(&key.to_string(), "new game")]));
        }
        #[cfg(feature = "voxel")]
        if self.island {
            lines.push(t.hint_line(&[("v", "switch view"), ("d", "clues")]));
            lines.push(t.hint_line(&[("m", "motion"), ("u", "cursor")]));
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
                "Connected mines leave stepped craters. A broken flag marks a wrong guess."
            }
            Phase::Lost => "* mine · x incorrect flag.",
        };
        lines.push(Line::default());
        lines.push(t.line(note, Role::Muted));
        TextView::new(&lines, self.scroll).render(frame, view);
    }
}

pub fn difficulties() -> SelectionTable<Difficulty> {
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
    widget.with_selection_events().with_click_activation(true)
}

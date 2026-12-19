//! Board state, bindings and input. Rendering uses the same grid as pointer input.
mod cell;
mod display;
mod render;

pub(crate) use cell::{CellText, Face};
pub(crate) use display::{Display, Style};

use crate::{
    Message,
    grid::{CellPixels, Grid, Scale},
    perf::Meter,
    zoom::ZoomBar,
};
use myr::{
    Widget,
    commands::Command,
    crossterm::event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Kind, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    ratatui::{
        Frame,
        layout::{Position, Rect},
    },
    widget::{Event, Outcome, View},
};
use myrsweeper::Game;
use std::time::Instant;

pub(crate) const REVEAL: KeyCode = KeyCode::Enter;
pub(crate) const FLAG: char = 'f';
pub(crate) const CHORD: char = 'c';
const REVEAL_HINT: &str = "Reveal cell or open unflagged neighbors";
const MOVES: [(char, KeyCode, &str, &str); 4] = [
    ('h', KeyCode::Left, "left", "Move cell left"),
    ('j', KeyCode::Down, "down", "Move cell down"),
    ('k', KeyCode::Up, "up", "Move cell up"),
    ('l', KeyCode::Right, "right", "Move cell right"),
];

#[derive(Default)]
pub struct BoardView {
    #[cfg(feature = "kitty")]
    art: crate::graphics::BoardArt,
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
            #[cfg(feature = "kitty")]
            art: std::mem::take(&mut self.art),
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

pub struct Board<'a> {
    pub game: &'a Game,
    pub state: &'a mut BoardView,
    pub meter: Option<&'a mut Meter>,
    pub display: Display,
}
impl Board<'_> {
    fn pixels(&mut self) -> CellPixels {
        let pixels = self.state.pixels();
        #[cfg(feature = "kitty")]
        if self.display.current != Style::Text {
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
        let mut bind = |key, action, label| {
            bindings.push(
                Binding::new(vec![key], Action::Custom(action), label)
                    .command(action)
                    .pane(pane)
                    .kind(Kind::Display)
                    .command_scope(CommandScope::Pane)
                    .group(BindingGroup::Custom("Game")),
            );
        };
        bind(Key::code(REVEAL), "reveal", REVEAL_HINT);
        bind(Key::char(' '), "reveal", REVEAL_HINT);
        bind(Key::char('='), "zoomReset", "Fit the board to the pane");
        bind(Key::char(FLAG), "flag", "Flag / unflag cell");
        bind(
            Key::char(CHORD),
            "chord",
            "Open unflagged neighbors when flags match",
        );
        if self.display.next.is_some() {
            let label = if cfg!(feature = "voxel") {
                "Cycle Kitty tiles / Voxel Island / text"
            } else {
                "Toggle text / Kitty graphics"
            };
            bind(Key::char('v'), "cycleView", label);
        }
        #[cfg(feature = "voxel")]
        if self.display.current == Style::Voxel {
            bind(Key::char('m'), "motion", "Pause / resume island motion");
            bind(Key::char('d'), "clues", "Switch digit / dot clues");
            bind(Key::char('u'), "cursor", "Cycle island cursor");
            if self.game.phase() == myrsweeper::Phase::Lost {
                bind(Key::char('r'), "replay", "Replay the blast");
            }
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
                if action == "cycleView"
                    && let Some(style) = self.display.next
                {
                    return Outcome::Message(Message::Show(style));
                }
                #[cfg(feature = "voxel")]
                if self.display.current == Style::Voxel
                    && self.state.island.control(action, self.game.phase())
                {
                    return Outcome::Handled;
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
        self.draw(frame, view);
    }
}

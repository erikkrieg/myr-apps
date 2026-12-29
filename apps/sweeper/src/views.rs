//! Wire the pane catalog to retained widgets and an immutable game snapshot.
use crate::{
    Message,
    board::{Board, BoardView, CHORD, Display, FLAG, REVEAL, Style},
    perf,
};
use myr::{
    Widget,
    focus::PaneId,
    keys::{Binding, Key},
    layout::PaneWidgets,
    pane::{Footer, Pane, PaneRender},
    picker::Item,
    render::{Frame, Line},
    scroll::ScrollState,
    table::{Column, SelectionTable, Table, TableWidget},
    text::TextView,
    theme::Role,
    widget::{Event, Outcome, View, WidgetRef},
};
use myrsweeper::{Difficulty, Game, Phase};
use std::{
    convert::identity,
    time::{Duration, Instant},
};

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

#[derive(Clone, Copy)]
pub struct ViewState {
    pub new_game: bool,
    pub now: Duration,
    pub display: Display,
}

pub struct Widgets {
    pub perf: Option<perf::Meter>,
    pub show_perf: bool,
    pub board: BoardView,
    pub status: ScrollState,
    pub choices: SelectionTable<Difficulty>,
}

pub struct GameWidgets<'a> {
    pub widgets: &'a mut Widgets,
    pub game: &'a Game,
    pub view: ViewState,
}

impl PaneWidgets for GameWidgets<'_> {
    type Message = Message;

    fn decorate<'a>(&mut self, render: PaneRender, pane: Pane<'a>) -> Pane<'a> {
        let area = render.presentation.area;
        if render.id == NEW_GAME && area.height >= 8 && area.width >= 24 {
            let theme = render.presentation.theme;
            pane.footer(Footer::new(theme.line("Click a row to start", Role::Muted)))
        } else {
            pane
        }
    }

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        let widgets = &mut *self.widgets;
        match id {
            NEW_GAME => WidgetRef::retained(&mut widgets.choices, Message::Difficulty),
            STATUS => WidgetRef::view(
                Status {
                    game: self.game,
                    scroll: &mut widgets.status,
                    now: self.view.now,
                    new_game: self.view.new_game,
                    island: self.view.display.current == Style::Voxel,
                },
                identity,
            ),
            _ => WidgetRef::view(
                Board {
                    game: self.game,
                    state: &mut widgets.board,
                    meter: widgets.perf.as_mut().filter(|_| widgets.show_perf),
                    display: self.view.display,
                },
                identity,
            ),
        }
    }
}

struct Status<'a> {
    pub island: bool,
    pub new_game: bool,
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
        if self.new_game
            && let Some(key) = PANES.get(NEW_GAME).shortcut()
        {
            lines.push(t.hint_line(&[(&key.to_string(), "new game")]));
        }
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
    TableWidget::from_items(table, items)
        .expect("One row per difficulty")
        .with_selection_events()
        .with_click_activation(true)
}

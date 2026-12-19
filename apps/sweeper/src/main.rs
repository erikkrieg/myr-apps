mod board;
mod cli;
mod config;
#[cfg(feature = "kitty")]
mod graphics;
mod grid;
mod perf;
#[cfg(test)]
mod tests;
mod title;
mod views;
#[cfg(feature = "voxel")]
mod voxel;
mod zoom;

use board::{BoardView, Display, Style};
use myr::{
    event::WidgetEvent,
    focus::Mode,
    interaction::ActiveInput,
    keys::Action,
    layout::{
        ConfigRuntime, Configuration, PaneControls, PaneWidgets, ScreenSession, WatchOptions,
    },
    pane::{Footer, Pane, PaneRender},
    render::{Constraint, Frame, Layout, Line, Paragraph, Size},
    scroll::ScrollState,
    table::SelectionEvent,
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    theme::Role,
};
use myrsweeper::{Difficulty, Game, Phase};
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;

pub enum Message {
    Show(Style),
    Reveal(usize),
    Flag(usize),
    Chord(usize),
    Difficulty(SelectionEvent<Difficulty>),
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    widgets: Widgets,
    prefer_voxel: bool,
    game: Game,
    random: fastrand::Rng,
    clock: Instant,
    displayed_second: u64,
    error: Option<String>,
}
impl App {
    fn new(
        difficulty: Difficulty,
        seed: u64,
        path: Option<PathBuf>,
    ) -> Result<Self, Box<dyn Error>> {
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
            .ok_or("Missing game screen")?
            .clone();
        let screens =
            ScreenSession::standalone(&screen, config::screen_setup(&screen, path.is_some())?)?;
        let mut choices = difficulties();
        choices.session.picker.rows.select(&difficulty);
        let mut app = Self {
            screens,
            ui: AppSession::new(runtime, HELP, COMMANDS, BOARD)?,
            prefer_voxel: false,
            widgets: Widgets {
                perf: None,
                board: BoardView::default(),
                status: ScrollState::default(),
                choices,
            },
            game: Game::new(difficulty, seed),
            random: fastrand::Rng::with_seed(seed),
            clock: Instant::now(),
            displayed_second: 0,
            error,
        };
        let view = app.view_state();
        app.ui.configure_widgets(
            &app.screens.screen,
            GameWidgets {
                widgets: &mut app.widgets,
                game: &app.game,
                view,
            },
        )?;
        Ok(app)
    }
    fn view_state(&self) -> ViewState {
        ViewState {
            show_perf: false,
            now: self.clock.elapsed(),
            display: Display::new(self.ui.runtime.session().graphics(), self.prefer_voxel),
        }
    }
    fn footer(&self, active: &ActiveInput, width: u16) -> Line<'static> {
        let theme = self.theme();
        let mode = self.screens.input.mode_label(active.context);
        if let Some(error) = &self.error {
            return theme.line(format!("{mode} · {error}"), Role::Negative);
        }
        let hints: &[(Action, &str)] = match (active.context.mode, active.context.pane) {
            (Mode::Pane, _) => &[(Action::NormalMode, "use pane"), (Action::Help, "help")],
            (Mode::Command, _) => &[(Action::Accept, "run"), (Action::Escape, "cancel")],
            (Mode::Filter, _) => &[(Action::Accept, "apply"), (Action::Escape, "cancel")],
            (_, NEW_GAME) => &[(Action::Accept, "start"), (Action::Escape, "cancel")],
            (_, HELP) => &[(Action::Filter, "filter"), (Action::Escape, "close")],
            (_, STATUS) if self.ui.host.floating() == Some(STATUS) => &[(Action::Escape, "close")],
            (_, BOARD | STATUS) => &[
                (
                    Action::Custom("cycleView"),
                    self.view_state().display.next.map_or("view", Style::hint),
                ),
                (Action::FocusPane(NEW_GAME), "new"),
                (Action::Help, "help"),
                (Action::FocusPane(STATUS), "status"),
                (Action::Commands, "commands"),
            ],
            _ => &[(Action::Accept, "choose"), (Action::Escape, "cancel")],
        };
        // Keep the scope and primary shortcuts visible on a compact board.
        let mode = if width < 30 {
            mode.strip_suffix(" · NORMAL").unwrap_or(mode)
        } else {
            mode
        };
        let mut line = theme.line(mode, Role::Muted);
        for &(action, label) in hints {
            if let Some(binding) = active.bindings().find(|b| b.action == action) {
                let hint = theme.hint_line(&[(&binding.key_label(), label)]);
                if line.width() + 3 + hint.width() <= usize::from(width) {
                    line.spans.push(theme.span(" · ", Role::Muted));
                    line.spans.extend(hint.spans);
                }
            }
        }
        line
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender, show_perf: bool) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screens.screen.pane(id) else {
            return;
        };
        if let Some(result) = render.draw_builtin(
            frame,
            settings,
            self.ui.runtime.session_mut(),
            Some(&mut self.ui.utilities),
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
        if id == NEW_GAME && area.height >= 8 && area.width >= 24 {
            pane = pane.footer(Footer::new(theme.line("Click a row to start", Role::Muted)));
        }
        let mut view = self.view_state();
        view.show_perf = show_perf;
        pane.with_widget(self.widgets.select(id, &self.game, view))
            .draw(frame, area, theme);
    }
}
impl Reloadable for App {
    fn reconfigure(&mut self, configuration: &Configuration) -> Result<(), String> {
        let view = self.view_state();
        self.ui.reload_screen(
            &mut self.screens,
            configuration,
            config::screen_setup,
            GameWidgets {
                widgets: &mut self.widgets,
                game: &self.game,
                view,
            },
        )
    }
}

impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        let view = self.view_state();
        self.ui.visit(
            &mut self.screens,
            "Game",
            GameWidgets {
                widgets: &mut self.widgets,
                game: &self.game,
                view,
            },
        )
    }

    fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        if action != Action::Custom("perf") {
            return false;
        }
        self.widgets.perf = self.widgets.perf.is_none().then(perf::Meter::default);
        true
    }

    fn message(&mut self, message: Message) {
        #[cfg(feature = "voxel")]
        let edits_cells = matches!(
            message,
            Message::Reveal(_) | Message::Flag(_) | Message::Chord(_)
        );
        let now = self.clock.elapsed();
        match message {
            Message::Show(style) => {
                self.prefer_voxel = style == Style::Voxel;
                self.ui
                    .runtime
                    .session_mut()
                    .set_graphics(style.preference());
            }
            Message::Reveal(index) => self.game.reveal(index, now),
            Message::Flag(index) => self.game.toggle_flag(index),
            Message::Chord(index) => self.game.chord(index, now),
            Message::Difficulty(SelectionEvent::Changed(_)) => {}
            Message::Difficulty(SelectionEvent::Activated(difficulty)) => {
                self.game = Game::new(difficulty, self.random.u64(..));
                self.widgets.board.new_game();
                self.widgets.status = ScrollState::default();
                self.focus_pane(BOARD);
            }
        }
        #[cfg(feature = "voxel")]
        if edits_cells {
            self.widgets.board.cells_changed(&self.game);
        }
    }

    fn use_background_output(&self) -> bool {
        cfg!(feature = "kitty")
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let theme = self.theme();
        let heading = title::line(&self.game, self.clock.elapsed(), theme, area.width);
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);
        frame.render_widget(heading, rows[0]);
        let anchor = (self.ui.host.floating() == Some(NEW_GAME)).then_some(BOARD);
        let panes = self.ui.host.prepare_anchored(
            &self.screens.screen,
            self.ui.size(),
            rows[1],
            &mut self.screens.focus,
            anchor,
        );
        let active = self.controls().refresh_with_input();
        let context = match &active {
            Ok((input, _)) => input.context,
            Err(_) => self.controls().context(),
        };
        #[cfg(feature = "voxel")]
        {
            self.widgets.board.island.deadline = None;
        }
        if panes.error().is_some() {
            frame.render_widget(Paragraph::new("Enlarge the terminal to play."), rows[1]);
        }
        let entered = context.mode != Mode::Pane;
        let show_perf = context.pane == BOARD
            && context.mode == Mode::Normal
            && active.is_ok()
            && self.error.is_none()
            && panes.error().is_none();
        if !show_perf && let Some(meter) = &mut self.widgets.perf {
            meter.view(None);
        }
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane, show_perf)
        });
        #[cfg(feature = "voxel")]
        if self.widgets.board.island.deadline.is_none()
            || context.pane != BOARD
            || context.mode != Mode::Normal
        {
            self.widgets.board.island.idle();
        }
        let footer = match active {
            Ok((input, _)) => self.footer(&input, rows[2].width),
            Err(error) => self.theme().line(error, Role::Negative),
        };
        frame.render_widget(Paragraph::new(footer), rows[2]);
    }
    fn on_frame(&mut self, stats: terminal::FrameStats) {
        if let Some(meter) = &mut self.widgets.perf {
            meter.presented(stats);
        }
    }
    fn on_resize(&mut self, _: Size) {
        self.widgets.board.resize();
    }

    #[cfg(feature = "voxel")]
    fn on_terminal_focus(&mut self, focused: bool) -> bool {
        self.widgets.board.island.backgrounded = !focused;
        self.widgets.board.island.idle();
        true
    }

    fn on_input(&mut self, event: WidgetEvent) -> bool {
        let counts = |game: &Game| (game.flags(), game.revealed(), game.phase());
        let start = self.widgets.perf.as_ref().map(|_| {
            (
                Instant::now(),
                self.widgets.board.cursor,
                self.game.seed(),
                counts(&self.game),
            )
        });
        let changed = self.widget_event(event);
        if changed
            && let (Some(meter), Some((when, before, seed, cells))) =
                (&mut self.widgets.perf, start)
        {
            meter.input(when, before, self.widgets.board.cursor);
            if self.game.seed() == seed && counts(&self.game) != cells {
                meter.edit(when);
            }
        }
        changed
    }
    fn wake_at(&self) -> Option<Instant> {
        let next = self.widgets.perf.as_ref().and_then(perf::Meter::deadline);
        #[cfg(feature = "voxel")]
        let next = next
            .into_iter()
            .chain(self.widgets.board.island.deadline)
            .min();
        next
    }
    fn on_tick(&mut self, now: Instant) -> bool {
        let second = self.game.elapsed(self.clock.elapsed()).as_secs();
        let mut changed = self.game.phase() == Phase::Playing && second != self.displayed_second;
        #[cfg(feature = "voxel")]
        {
            changed |= self.widgets.board.island.tick(now);
        }
        self.displayed_second = second;
        changed |= self.poll_config();
        if let Some(meter) = &mut self.widgets.perf {
            changed |= meter.tick(now, changed);
        }
        changed
    }
    fn tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Drag
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let Some(args) = cli::parse()? else {
        return Ok(());
    };
    let mut app = App::new(args.difficulty, args.seed, args.config)?;
    app.widgets.perf = args.perf.then(perf::Meter::default);
    app.prefer_voxel = args.voxel;
    terminal::run(&mut app)?;
    Ok(())
}

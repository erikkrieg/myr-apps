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

use myr::{
    Widget,
    actions::ActionCatalog,
    crossterm::event::{Event, KeyEventKind, MouseButton},
    focus::{Context, Focus, Mode, PaneId},
    interaction::{
        ActiveInput, InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes,
    },
    keys::Action,
    layout::{ConfigRuntime, ConfigView, Configuration, ResolvedScreen, WatchOptions},
    pane::{Footer, Pane, PaneHost, PaneRender},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Size},
        text::Line,
        widgets::Paragraph,
    },
    scroll::ScrollState,
    table::{SelectionEvent, SelectionTable},
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::{Event as WidgetEvent, WidgetRef},
};
use myrsweeper::{Difficulty, Game, Phase};
use std::{
    error::Error,
    path::PathBuf,
    time::{Duration, Instant},
};
use views::*;

pub enum Message {
    #[cfg(feature = "voxel")]
    CycleView,
    Reveal(usize),
    Flag(usize),
    Chord(usize),
    Difficulty(SelectionEvent<Difficulty>),
    Utility(UtilityMessage),
}
struct ViewState {
    show_perf: bool,
    now: Duration,
    #[cfg(feature = "kitty")]
    graphics: myr::graphics::Mode,
}

struct Widgets {
    perf: Option<perf::Meter>,
    board: BoardView,
    #[cfg(feature = "kitty")]
    art: graphics::BoardArt,
    status: ScrollState,
    choices: SelectionTable<Difficulty>,
    utilities: UtilityPanes,
}
impl Widgets {
    fn select<'a>(
        &'a mut self,
        id: PaneId,
        game: &'a Game,
        view: ViewState,
    ) -> WidgetRef<'a, Message> {
        if let Some(widget) = self.utilities.widget(id) {
            return WidgetRef::new(widget, Message::Utility);
        }
        match id {
            NEW_GAME => WidgetRef::new(&mut self.choices, Message::Difficulty),
            STATUS => WidgetRef::new(
                Status {
                    game,
                    scroll: &mut self.status,
                    now: view.now,
                    #[cfg(feature = "voxel")]
                    island: view.graphics == myr::graphics::Mode::Graphics
                        && self.board.island.options.enabled,
                },
                |m| m,
            ),
            _ => WidgetRef::new(
                Board {
                    game,
                    state: &mut self.board,
                    meter: self.perf.as_mut().filter(|_| view.show_perf),
                    #[cfg(feature = "kitty")]
                    graphics: view.graphics,
                    #[cfg(feature = "kitty")]
                    art: &mut self.art,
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
    game: Game,
    random: fastrand::Rng,
    clock: Instant,
    displayed_second: u64,
    terminal_size: Size,
    error: Option<String>,
    quit: bool,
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
        let actions = config::actions(path.is_some(), &screen);
        let input = InputDispatcher::new(config::keymap(&actions)?);
        let targets = screen.layout().panes();
        let initial = targets
            .iter()
            .find(|p| p.id == BOARD)
            .or(targets.first())
            .ok_or("No panes in game screen")?
            .id;
        let theme = runtime.session().theme();
        let mut choices = difficulties();
        choices.session.picker.rows.select(&difficulty);
        Ok(Self {
            focus: Focus::new(targets, initial)?,
            screen,
            configuration: runtime,
            host: PaneHost::default(),
            input,
            actions,
            widgets: Widgets {
                perf: None,
                board: BoardView::default(),
                #[cfg(feature = "kitty")]
                art: graphics::BoardArt::default(),
                status: ScrollState::default(),
                choices,
                utilities: UtilityPanes::new(HELP, COMMANDS, BOARD, theme)?,
            },
            game: Game::new(difficulty, seed),
            random: fastrand::Rng::with_seed(seed),
            clock: Instant::now(),
            displayed_second: 0,
            terminal_size: Size::default(),
            error,
            quit: false,
        })
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.focus).context().pane
    }
    fn view_state(&self) -> ViewState {
        ViewState {
            show_perf: false,
            now: self.clock.elapsed(),
            #[cfg(feature = "kitty")]
            graphics: self.configuration.session().graphics(),
        }
    }
    fn context(&mut self) -> Context {
        let view = self.view_state();
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .context(|id| self.widgets.select(id, &self.game, view))
    }
    fn update_utilities(&mut self) -> ActiveInput {
        let view = self.view_state();
        let active = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .active(|id| self.widgets.select(id, &self.game, view))
            .expect("Valid game bindings");
        let actions = self
            .configuration
            .session()
            .actions(active.actions(&self.actions));
        if let Err(error) = self.widgets.utilities.refresh(
            active.context.pane,
            &actions,
            ["Focused pane", "Game", "Application"],
            self.configuration.session().theme(),
        ) {
            self.error = Some(error);
        }
        active
    }
    fn footer(&self, active: &ActiveInput, width: u16) -> Line<'static> {
        let theme = self.theme();
        let mode = self.input.mode_label(active.context);
        if let Some(error) = &self.error {
            return theme.line(format!("{mode} · {error}"), Role::Negative);
        }
        let hints: &[(Action, &str)] = match (active.context.mode, active.context.pane) {
            (Mode::Pane, _) => &[(Action::NormalMode, "use pane"), (Action::Help, "help")],
            (Mode::Command, _) => &[(Action::Accept, "run"), (Action::Escape, "cancel")],
            (Mode::Filter, _) => &[(Action::Accept, "apply"), (Action::Escape, "cancel")],
            (_, NEW_GAME) => &[(Action::Accept, "start"), (Action::Escape, "cancel")],
            (_, HELP) => &[(Action::Filter, "filter"), (Action::Escape, "close")],
            (_, STATUS) if self.host.floating() == Some(STATUS) => &[(Action::Escape, "close")],
            (_, BOARD | STATUS) => &[
                #[cfg(feature = "voxel")]
                (
                    Action::Custom("cycleView"),
                    if self.configuration.session().graphics() != myr::graphics::Mode::Graphics {
                        "tiles"
                    } else if self.widgets.board.island.options.enabled {
                        "text"
                    } else {
                        "voxel"
                    },
                ),
                #[cfg(all(feature = "kitty", not(feature = "voxel")))]
                (
                    Action::Custom("graphics"),
                    if self.configuration.session().graphics() == myr::graphics::Mode::Graphics {
                        "text"
                    } else {
                        "graphics"
                    },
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
    fn focus_pane(&mut self, id: PaneId) {
        self.update_utilities();
        self.host.open(
            id,
            self.screen.layout(),
            self.terminal_size,
            &mut self.focus,
        );
        self.input.reset();
    }
    fn apply_config(&mut self, configuration: Configuration) -> Result<(), String> {
        let screen = configuration
            .screen("game")
            .ok_or("Missing game screen")?
            .clone();
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        let actions = config::actions(self.configuration.path().is_some(), &screen);
        let keymap = config::keymap(&actions)?;
        let view = self.view_state();
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .cancel_pointer(Instant::now(), |id| {
                self.widgets.select(id, &self.game, view)
            });
        self.focus = focus;
        self.screen = screen;
        self.actions = actions;
        self.input.set_keymap(keymap);
        self.configuration.publish(configuration);
        Ok(())
    }
    fn action(&mut self, action: Action) {
        if self.configuration.session_mut().action(action)
            || self.host.navigate(&mut self.focus, action)
        {
            return;
        }
        match action {
            Action::QUIT => self.quit = true,
            Action::Custom("perf") => {
                self.widgets.perf = self.widgets.perf.is_none().then(perf::Meter::default);
            }
            Action::FocusPane(id) => self.focus_pane(id),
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
    fn message(&mut self, message: Message) {
        #[cfg(feature = "voxel")]
        let edits_cells = matches!(
            message,
            Message::Reveal(_) | Message::Flag(_) | Message::Chord(_)
        );
        let now = self.clock.elapsed();
        match message {
            #[cfg(feature = "voxel")]
            Message::CycleView => {
                let options = &mut self.widgets.board.island.options;
                let graphics = self.configuration.session().graphics();
                if graphics == myr::graphics::Mode::Graphics && !options.enabled {
                    options.enabled = true;
                } else {
                    options.enabled = false;
                    self.configuration
                        .session_mut()
                        .action(Action::Custom("graphics"));
                }
            }
            Message::Reveal(index) => self.game.reveal(index, now),
            Message::Flag(index) => self.game.toggle_flag(index),
            Message::Chord(index) => self.game.chord(index, now),
            Message::Difficulty(SelectionEvent::Changed(_)) => {}
            Message::Difficulty(SelectionEvent::Activated(difficulty)) => {
                self.game = Game::new(difficulty, self.random.u64(..));
                #[cfg(feature = "voxel")]
                let options = self.widgets.board.island.options;
                let scale = self.widgets.board.scale;
                self.widgets.board = BoardView::default();
                self.widgets.board.scale = scale;
                #[cfg(feature = "voxel")]
                {
                    self.widgets.board.island.options = options;
                }
                self.widgets.status = ScrollState::default();
                self.focus_pane(BOARD);
            }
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
        #[cfg(feature = "voxel")]
        if edits_cells {
            self.widgets.board.cells_changed(&self.game);
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let view = self.view_state();
        let result = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| {
                self.widgets.select(id, &self.game, view)
            });
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled) => (),
            Ok(InputResult::Message(message)) => self.message(message),
            Ok(InputResult::Action(action, _)) => self.action(action),
            Ok(InputResult::Focus(id, mouse)) => {
                self.focus_pane(id);
                self.widget_event(WidgetEvent::Mouse(mouse));
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender, show_perf: bool) {
        let PaneRender { id, presentation } = render;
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
        if id == NEW_GAME && area.height >= 8 && area.width >= 24 {
            pane = pane.footer(Footer::new(theme.line("Click a row to start", Role::Muted)));
        }
        let mut view = self.view_state();
        view.show_perf = show_perf;
        pane.with_widget(self.widgets.select(id, &self.game, view))
            .draw(frame, area, theme);
    }
}
impl Application for App {
    #[cfg(feature = "kitty")]
    fn background_output(&self) -> bool {
        true
    }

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
        let theme = self.theme();
        let heading = title::line(&self.game, self.clock.elapsed(), theme, area.width);
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);
        frame.render_widget(heading, rows[0]);
        let anchor = (self.host.floating() == Some(NEW_GAME)).then_some(BOARD);
        let panes = self.host.prepare_anchored(
            &self.screen,
            self.terminal_size,
            rows[1],
            &mut self.focus,
            anchor,
        );
        let active = self.update_utilities();
        #[cfg(feature = "voxel")]
        {
            self.widgets.board.island.deadline = None;
        }
        if panes.error().is_some() {
            frame.render_widget(Paragraph::new("Enlarge the terminal to play."), rows[1]);
        }
        let entered = active.context.mode != Mode::Pane;
        let show_perf = active.context.pane == BOARD
            && active.context.mode == Mode::Normal
            && self.error.is_none()
            && panes.error().is_none();
        if !show_perf && let Some(meter) = &mut self.widgets.perf {
            meter.view(perf::Display::Hidden);
        }
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane, show_perf)
        });
        #[cfg(feature = "voxel")]
        if self.widgets.board.island.deadline.is_none()
            || active.context.pane != BOARD
            || active.context.mode != Mode::Normal
        {
            self.widgets.board.island.idle();
        }
        let footer = self.footer(&active, rows[2].width);
        frame.render_widget(Paragraph::new(footer), rows[2]);
    }
    fn frame_presented(&mut self, stats: terminal::FrameStats) {
        if let Some(meter) = &mut self.widgets.perf {
            meter.presented(stats);
        }
    }
    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(key),
            Event::Paste(text) => WidgetEvent::Paste(text),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            #[cfg(feature = "voxel")]
            Event::FocusGained | Event::FocusLost => {
                self.widgets.board.island.backgrounded = event == Event::FocusLost;
                self.widgets.board.island.idle();
                return true;
            }
            Event::Resize(_, _) => {
                self.widgets.board.resize();
                return true;
            }
            _ => return false,
        };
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
    fn next_tick(&self) -> Option<Instant> {
        let next = self.widgets.perf.as_ref().and_then(perf::Meter::deadline);
        #[cfg(feature = "voxel")]
        let next = next
            .into_iter()
            .chain(self.widgets.board.island.deadline)
            .min();
        next
    }
    fn tick(&mut self, now: Instant) -> bool {
        let second = self.game.elapsed(self.clock.elapsed()).as_secs();
        let mut changed = self.game.phase() == Phase::Playing && second != self.displayed_second;
        #[cfg(feature = "voxel")]
        {
            changed |= self.widgets.board.island.tick(now);
        }
        self.displayed_second = second;
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.configuration.poll(ready) {
            self.error = result
                .map_err(|e| e.to_string())
                .and_then(|c| self.apply_config(c))
                .err();
            changed = true;
        }
        if let Some(meter) = &mut self.widgets.perf {
            changed |= meter.tick(now, changed);
        }
        changed
    }
    fn finished(&self) -> bool {
        self.quit
    }
    fn capture_mouse(&self) -> bool {
        true
    }
    fn mouse_tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Drag
    }
    fn pointer_cancelled(&mut self, pane: PaneId, button: MouseButton) -> bool {
        let view = self.view_state();
        let result = self
            .widgets
            .select(pane, &self.game, view)
            .event(WidgetEvent::PointerCancelled(button), Instant::now());
        if let Some(message) = result.message() {
            self.message(message);
        }
        true
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.configuration.take_editor_request()
    }
    fn editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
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
    let mut difficulty = Difficulty::Beginner;
    #[cfg(feature = "voxel")]
    let mut voxel = false;
    let mut perf = false;
    let mut seed = fastrand::u64(..);
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myrsweeper/ui.myr"));
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            #[cfg(feature = "voxel")]
            "--voxel" => voxel = true,
            "--perf" => perf = true,
            "--no-config" => config = None,
            "--config" => config = Some(args.next().ok_or("--config requires a path")?.into()),
            "--seed" => seed = args.next().ok_or("--seed requires a number")?.parse()?,
            "--difficulty" => {
                let name = args
                    .next()
                    .ok_or("--difficulty requires beginner, intermediate or expert")?;
                difficulty = Difficulty::ALL
                    .into_iter()
                    .find(|d| d.label().eq_ignore_ascii_case(&name))
                    .ok_or("Unknown difficulty")?;
            }
            "--help" | "-h" => {
                println!(
                    "myrsweeper [--difficulty beginner|intermediate|expert] [--seed NUMBER] [--perf] [--config PATH | --no-config]\n\nEnter/click reveals; f/right click flags; hjkl/arrows move; n starts a new game.\nThe title shows time, flags and safe cells. Press t for status and Esc to return.\nDrag the slider or run :zoomIn or :zoomOut. Click Fit or press = to fit the board.\nUse --perf to start with performance metrics or :perf to toggle them.\nUser configuration: $XDG_CONFIG_HOME/myrsweeper/ui.myr or ~/.config/myrsweeper/ui.myr\nThe board lives for this session. Press ? for help; q quits."
                );
                #[cfg(all(feature = "kitty", not(feature = "voxel")))]
                println!(
                    "Kitty graphics start automatically on supported terminals. Use :graphics to switch views, or v on the board."
                );
                #[cfg(feature = "voxel")]
                println!(
                    "Use --voxel to start in Voxel Island on a supported terminal. Press v on the board to cycle tiles, voxel and text. In Voxel Island, m pauses motion, d changes clues, u cycles cursors and r replays a loss."
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument {arg}").into()),
        }
    }
    let mut app = App::new(difficulty, seed, config)?;
    app.widgets.perf = perf.then(perf::Meter::default);
    #[cfg(feature = "voxel")]
    {
        app.widgets.board.island.options.enabled = voxel;
    }
    terminal::run(&mut app)?;
    Ok(())
}

mod config;
#[cfg(test)]
mod tests;
mod views;

use myr::{
    actions::ActionCatalog,
    crossterm::event::{Event, KeyEventKind},
    focus::{Context, Focus, PaneId},
    interaction::{InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes},
    keys::Action,
    layout::{ConfigRuntime, ConfigView, Configuration, ResolvedScreen, WatchOptions},
    pane::{Pane, PaneHost, Presentation},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Rect, Size},
        widgets::{Clear, Paragraph},
    },
    scroll::ScrollState,
    table::TableWidget,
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
    Reveal(usize),
    Flag(usize),
    Chord(usize),
    NewGame(Difficulty),
    Utility(UtilityMessage),
}
struct Widgets {
    board: BoardView,
    status: ScrollState,
    choices: TableWidget<Difficulty>,
    utilities: UtilityPanes,
}
impl Widgets {
    fn select<'a>(
        &'a mut self,
        id: PaneId,
        game: &'a Game,
        now: Duration,
    ) -> WidgetRef<'a, Message> {
        if let Some(widget) = self.utilities.widget(id) {
            return WidgetRef::new(widget, Message::Utility);
        }
        match id {
            NEW_GAME => WidgetRef::new(&mut self.choices, Message::NewGame),
            STATUS => WidgetRef::new(
                Status {
                    game,
                    scroll: &mut self.status,
                    now,
                },
                |m| m,
            ),
            _ => WidgetRef::new(
                Board {
                    game,
                    state: &mut self.board,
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
                board: BoardView::default(),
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
    fn context(&mut self) -> Context {
        let now = self.clock.elapsed();
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .context(|id| self.widgets.select(id, &self.game, now))
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let now = self.clock.elapsed();
        let actions = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .active(|id| self.widgets.select(id, &self.game, now))
            .expect("Valid game bindings")
            .actions(&self.actions);
        self.configuration.session().actions(actions)
    }
    fn update_utilities(&mut self) {
        let source = self.active();
        let actions = self.current_actions();
        if let Err(error) = self.widgets.utilities.refresh(
            source,
            &actions,
            ["Focused pane", "Game", "Application"],
            self.configuration.session().theme(),
        ) {
            self.error = Some(error);
        }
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
            Action::Custom("quit") => self.quit = true,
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
        let now = self.clock.elapsed();
        match message {
            Message::Reveal(index) => self.game.reveal(index, now),
            Message::Flag(index) => self.game.toggle_flag(index),
            Message::Chord(index) => self.game.chord(index, now),
            Message::NewGame(difficulty) => {
                self.game = Game::new(difficulty, self.random.u64(..));
                self.widgets.board = BoardView::default();
                self.widgets.status = ScrollState::default();
                self.focus_pane(BOARD);
            }
            Message::Utility(message) => {
                let Some(result) = self.widgets.utilities.complete(message) else {
                    return;
                };
                let intent = result.restore(
                    &mut self.host,
                    &mut self.focus,
                    self.screen.layout(),
                    self.terminal_size,
                );
                self.input.reset();
                if let Some(UtilityIntent::Invocation(action, arguments)) = &intent {
                    match self.configuration.session_mut().invoke(*action, arguments) {
                        Ok(true) => return,
                        Err(error) => {
                            self.error = Some(error.to_string());
                            return;
                        }
                        Ok(false) => (),
                    }
                }
                if let Some(UtilityIntent::Action(action) | UtilityIntent::Invocation(action, _)) =
                    intent
                {
                    self.widget_event(WidgetEvent::Action(action, 1));
                }
            }
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let now = self.clock.elapsed();
        let result = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| {
                self.widgets.select(id, &self.game, now)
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
    fn draw_pane(&mut self, frame: &mut Frame, id: PaneId, area: Rect) {
        let entered = self.context().mode != myr::focus::Mode::Pane;
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        let theme = self.configuration.session().theme();
        let focused = self.active() == id;
        let presentation = Presentation {
            area,
            screen: frame.area(),
            focused,
            active: focused && entered,
            theme,
        };
        if self
            .configuration
            .session_mut()
            .draw_pane(frame, id, settings, presentation)
        {
            return;
        }
        if let Some(result) = self
            .widgets
            .utilities
            .draw(frame, id, settings, presentation)
        {
            if let Err(e) = result {
                self.error = Some(e.to_string());
            }
            return;
        }
        let mut pane = Pane::from_definition(PANES.get(id))
            .with_title(&settings.title.value)
            .focused(focused)
            .active(entered);
        if !settings.border.value {
            pane = pane.borderless();
        }
        pane.with_widget(self.widgets.select(id, &self.game, self.clock.elapsed()))
            .draw(frame, area, theme);
    }
}
impl Application for App {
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
        let rows = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);
        let theme = self.theme();
        let mut heading = vec![theme.line(
            format!("myrsweeper · {}", self.game.difficulty.label()),
            Role::Strong,
        )];
        if !self
            .screen
            .layout()
            .select(self.terminal_size)
            .panes()
            .any(|pane| pane.id == STATUS)
        {
            heading.push(theme.line(
                format!(
                    "{} · {:03} seconds · {} / {} flags",
                    self.game.phase().label(),
                    self.game.elapsed(self.clock.elapsed()).as_secs(),
                    self.game.flags(),
                    self.game.mines()
                ),
                Role::Muted,
            ));
        }
        frame.render_widget(Paragraph::new(heading), rows[0]);
        self.update_utilities();
        match self.host.arrange(
            self.screen.layout(),
            self.terminal_size,
            rows[1],
            &mut self.focus,
        ) {
            Ok(targets) => {
                for target in targets {
                    self.draw_pane(frame, target.id, target.area);
                }
            }
            Err(_) => frame.render_widget(Paragraph::new("Enlarge the terminal to play."), rows[1]),
        }
        if let Some(id) = self.host.floating()
            && let Some(settings) = self.screen.pane(id)
        {
            let rect = settings.floating.area(rows[1]);
            frame.render_widget(Clear, rect);
            self.host.focus_mut(&mut self.focus).set_area(id, rect);
            self.draw_pane(frame, id, rect);
        }
        let context = self.context();
        let mode = self.input.mode_label(context);
        let footer = match &self.error {
            Some(error) => theme.line(format!("{mode} · {error}"), Role::Negative),
            None => theme.line(
                format!("{mode} · n new game · ? help · :theme"),
                Role::Muted,
            ),
        };
        frame.render_widget(Paragraph::new(footer), rows[2]);
    }
    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(key),
            Event::Paste(text) => WidgetEvent::Paste(text),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            Event::Resize(_, _) => return true,
            _ => return false,
        };
        self.widget_event(event)
    }
    fn tick(&mut self, _: Instant) -> bool {
        let second = self.game.elapsed(self.clock.elapsed()).as_secs();
        let mut changed = self.game.phase() == Phase::Playing && second != self.displayed_second;
        self.displayed_second = second;
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.configuration.poll(ready) {
            self.error = result
                .map_err(|e| e.to_string())
                .and_then(|c| self.apply_config(c))
                .err();
            changed = true;
        }
        changed
    }
    fn finished(&self) -> bool {
        self.quit
    }
    fn capture_mouse(&self) -> bool {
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
    let mut seed = fastrand::u64(..);
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myrsweeper/ui.myr"));
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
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
                    "myrsweeper [--difficulty beginner|intermediate|expert] [--seed NUMBER] [--config PATH | --no-config]\n\nEnter/click reveals; f/right click flags; hjkl/arrows move; n starts a new game.\nUser configuration: $XDG_CONFIG_HOME/myrsweeper/ui.myr or ~/.config/myrsweeper/ui.myr\nThe board lives for this session. Press ? for help; q quits."
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument {arg}").into()),
        }
    }
    terminal::run(&mut App::new(difficulty, seed, config)?)?;
    Ok(())
}

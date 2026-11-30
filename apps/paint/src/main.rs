mod config;
#[cfg(test)]
mod tests;
mod views;

use myr::{
    Widget,
    actions::ActionCatalog,
    crossterm::event::{Event, KeyEventKind, MouseButton},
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
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::{Event as WidgetEvent, WidgetRef},
};
use myr_paint::{COLORS, Canvas, Point, Tool};
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;

pub enum Message {
    Begin(Point),
    Extend(Option<Point>),
    End(Option<Point>),
    Cancel,
    Stroke(Point, Point),
    Tool(usize),
    Color(usize),
    Undo,
    Redo,
    Utility(UtilityMessage),
}
struct Widgets {
    canvas: CanvasView,
    tools: Choices,
    palette: Choices,
    utilities: UtilityPanes,
}
impl Widgets {
    fn select<'a>(
        &'a mut self,
        id: PaneId,
        canvas: &'a Canvas,
        tool: Tool,
        color: usize,
    ) -> WidgetRef<'a, Message> {
        if let Some(widget) = self.utilities.widget(id) {
            return WidgetRef::new(widget, Message::Utility);
        }
        match id {
            TOOLS => WidgetRef::new(&mut self.tools, Message::Tool),
            PALETTE => WidgetRef::new(&mut self.palette, Message::Color),
            _ => WidgetRef::new(
                CanvasWidget {
                    canvas,
                    state: &mut self.canvas,
                    tool,
                    color,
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
    canvas: Canvas,
    tool: Tool,
    color: usize,
    terminal_size: Size,
    error: Option<String>,
    quit: bool,
}
impl App {
    fn new(demo: bool, path: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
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
            .ok_or("Missing paint screen")?
            .clone();
        let actions = config::actions(path.is_some(), &screen);
        let input = InputDispatcher::new(config::keymap(&actions)?);
        let targets = screen.layout().panes();
        let initial = targets
            .iter()
            .find(|p| p.id == CANVAS)
            .or(targets.first())
            .ok_or("No panes in paint screen")?
            .id;
        let theme = runtime.session().theme();

        Ok(Self {
            focus: Focus::new(targets, initial)?,
            screen,
            configuration: runtime,
            host: PaneHost::default(),
            input,
            actions,
            widgets: Widgets {
                canvas: CanvasView::default(),
                tools: Choices::tools(),
                palette: Choices::palette(),
                utilities: UtilityPanes::new(HELP, COMMANDS, CANVAS, theme)?,
            },
            canvas: if demo {
                Canvas::demo()
            } else {
                Canvas::new(48, 24)
            },
            tool: Tool::Pencil,
            color: 2,
            terminal_size: Size::default(),
            error,
            quit: false,
        })
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.focus).context().pane
    }
    fn context(&mut self) -> Context {
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .context(|id| self.widgets.select(id, &self.canvas, self.tool, self.color))
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let actions = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .active(|id| self.widgets.select(id, &self.canvas, self.tool, self.color))
            .expect("Valid paint bindings")
            .actions(&self.actions);
        self.configuration.session().actions(actions)
    }
    fn update_utilities(&mut self) {
        let source = self.active();
        let actions = self.current_actions();
        if let Err(error) = self.widgets.utilities.refresh(
            source,
            &actions,
            ["Focused pane", "Paint", "Application"],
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
            .screen("paint")
            .ok_or("Missing paint screen")?
            .clone();
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        let actions = config::actions(self.configuration.path().is_some(), &screen);
        let keymap = config::keymap(&actions)?;
        if let Some(outcome) = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .cancel_pointer(Instant::now(), |id| {
                self.widgets.select(id, &self.canvas, self.tool, self.color)
            })
            && let Some(message) = outcome.message()
        {
            self.message(message);
        }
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
    fn paint(&self) -> myr_paint::Pixel {
        (self.tool == Tool::Pencil).then_some(COLORS[self.color].1)
    }
    fn message(&mut self, message: Message) {
        match message {
            Message::Begin(point) => self.canvas.begin(point, self.paint()),
            Message::Extend(point) => self.canvas.extend(point),
            Message::End(point) => {
                if point.is_some() {
                    self.canvas.extend(point);
                }
                self.canvas.finish();
            }
            Message::Cancel => self.canvas.finish(),
            Message::Stroke(start, end) => {
                self.canvas.begin(start, self.paint());
                self.canvas.extend(Some(end));
                self.canvas.finish();
            }
            Message::Tool(index) => {
                self.tool = if index == 0 {
                    Tool::Pencil
                } else {
                    Tool::Eraser
                };
                self.widgets.tools.table.session.picker.rows.select(&index);
            }
            Message::Color(index) => {
                self.color = index;
                self.widgets
                    .palette
                    .table
                    .session
                    .picker
                    .rows
                    .select(&index);
            }
            Message::Undo => self.canvas.undo(),
            Message::Redo => self.canvas.redo(),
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
                if let Some(UtilityIntent::Action(action) | UtilityIntent::Invocation(action, _)) =
                    intent
                {
                    self.widget_event(WidgetEvent::Action(action, 1));
                }
            }
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let result = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| {
                self.widgets.select(id, &self.canvas, self.tool, self.color)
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
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        let theme = self.configuration.session().theme();
        let focused = self.active() == id;
        let presentation = Presentation {
            area,
            screen: frame.area(),
            focused,
            active: focused,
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
            .focused(focused);
        if !settings.border.value {
            pane = pane.borderless();
        }
        pane.with_widget(self.widgets.select(id, &self.canvas, self.tool, self.color))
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
        frame.render_widget(
            Paragraph::new(vec![
                theme.line("myr paint · session only", Role::Strong),
                theme.line(
                    format!(
                        "{} · {} · {} painted · undo {} · redo {}",
                        self.tool.label(),
                        COLORS[self.color].0,
                        self.canvas.painted(),
                        self.canvas.undo_count(),
                        self.canvas.redo_count()
                    ),
                    Role::Muted,
                ),
            ]),
            rows[0],
        );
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
            Err(_) => frame.render_widget(Paragraph::new("Enlarge the terminal to draw."), rows[1]),
        }
        if let Some(id) = self.host.floating()
            && let Some(settings) = self.screen.pane(id)
        {
            let rect = settings.floating.area(rows[1]);
            frame.render_widget(Clear, rect);
            self.host.focus_mut(&mut self.focus).set_area(id, rect);
            self.draw_pane(frame, id, rect);
        }
        let mode = self.context().mode.label();
        let footer = match &self.error {
            Some(error) => theme.line(format!("{mode} · {error}"), Role::Negative),
            None => theme.line(
                if area.width < 70 {
                    format!("{mode} · HJKL paint · u undo · ? help")
                } else {
                    format!("{mode} · drag / HJKL paint · u undo · ? help · :theme")
                },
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
            Event::Resize(_, _) => {
                self.widgets.canvas.follow = true;
                return true;
            }
            _ => return false,
        };
        self.widget_event(event)
    }
    fn tick(&mut self, _: Instant) -> bool {
        let mut changed = false;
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
    fn mouse_tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Drag
    }
    fn pointer_cancelled(&mut self, pane: PaneId, button: MouseButton) -> bool {
        let result = self
            .widgets
            .select(pane, &self.canvas, self.tool, self.color)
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
    let mut demo = false;
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myr-paint/ui.myr"));
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => demo = true,
            "--no-config" => config = None,
            "--config" => config = Some(args.next().ok_or("--config requires a path")?.into()),
            "--help" | "-h" => {
                println!(
                    "myr-paint [--demo] [--config PATH | --no-config]\n\nDrag to draw; hjkl moves; HJKL paints while moving; d pencil; e eraser; u undo; Ctrl-r redo.\nc canvas; t tools; a palette; ? help; :theme; q quits.\nUser configuration: $XDG_CONFIG_HOME/myr-paint/ui.myr or ~/.config/myr-paint/ui.myr\nDrawings are session-only; saving and export are not available yet."
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument {arg}").into()),
        }
    }
    terminal::run(&mut App::new(demo, config)?)?;
    Ok(())
}

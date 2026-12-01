mod config;
mod document;
mod library;
mod reader;
mod routes;
#[cfg(test)]
mod tests;
mod views;

use library::{Library, Source};
use myr::{
    actions::ActionCatalog,
    crossterm::event::{Event, KeyEventKind},
    focus::{Context, Focus, Mode, PaneId},
    interaction::{InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes},
    keys::Action,
    layout::{ConfigRuntime, ConfigView, Configuration, ResolvedScreen, WatchOptions},
    pane::{Pane, PaneHost, Presentation},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Rect, Size},
        widgets::{Clear, Paragraph},
    },
    screen::{Route, Router},
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::Event as WidgetEvent,
};
use routes::Location;
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;

struct App {
    configuration: ConfigRuntime,
    library: Library,
    router: Router<Location, Visit>,
    screen: ResolvedScreen,
    focus: Focus,
    host: PaneHost<()>,
    input: InputDispatcher,
    actions: ActionCatalog,
    utilities: UtilityPanes,
    terminal_size: Size,
    error: Option<String>,
    quit: bool,
}
impl App {
    fn new(
        library: Library,
        initial: Option<Source>,
        path: Option<PathBuf>,
    ) -> Result<Self, Box<dyn Error>> {
        let mut configuration = ConfigRuntime::load(
            config::definition()?,
            path.clone(),
            Some(WatchOptions {
                allow_initial_missing: true,
                ..Default::default()
            }),
            std::env::var_os("NO_COLOR").is_none(),
        )?;
        let error = configuration.take_error().map(|e| e.to_string());
        let initial = initial.or_else(|| {
            (configuration
                .configuration()
                .start_screen()
                .is_some_and(|s| s.name() == "reader"))
            .then(|| library.entries.first().map(|e| e.source.clone()))
            .flatten()
        });
        let route = initial.map_or(Location::Library, |s| Location::Document(s, String::new()));
        let screen = configuration
            .configuration()
            .screen(route.screen_id().0)
            .ok_or("Missing initial screen")?
            .clone();
        let actions = config::actions(matches!(route, Location::Document(..)), path.is_some());
        let input = InputDispatcher::new(config::keymap(
            &actions,
            matches!(route, Location::Document(..)),
        )?);
        let targets = screen.layout().panes();
        let first = targets.first().ok_or("Screen needs a pane")?.id;
        let mut app = Self {
            utilities: UtilityPanes::new(HELP, COMMANDS, first, configuration.session().theme())?,
            router: Router::new(route, &library)?,
            library,
            configuration,
            screen,
            focus: Focus::new(targets, first)?,
            host: PaneHost::default(),
            input,
            actions,
            terminal_size: Size::default(),
            error,
            quit: false,
        };
        app.configure_widgets()?;
        Ok(app)
    }
    fn context(&mut self) -> Context {
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .context(|id| {
                views::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.utilities,
                )
            })
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.focus).context().pane
    }
    fn update_utilities(&mut self) {
        let source = self.active();
        let actions = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .active(|id| {
                views::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.utilities,
                )
            })
            .expect("Validated reader bindings")
            .actions(&self.actions);
        let actions = self.configuration.session().actions(actions);
        if let Err(e) = self.utilities.refresh(
            source,
            &actions,
            ["Focused pane", "Document", "Application"],
            self.theme(),
        ) {
            self.error = Some(e);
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
    fn configure_widgets(&mut self) -> Result<(), myr::layout::Error> {
        for visit in self.router.screens_mut() {
            let screen = self
                .configuration
                .configuration()
                .screen(visit.route().screen_id().0)
                .expect("Registered screen");
            match &mut visit.state.body {
                Body::Library(table) => {
                    if let Some(s) = screen.pane(DOCUMENTS) {
                        s.widget.configure(table.as_mut())?;
                    }
                }
                Body::Reader(reader) => {
                    if let Some(s) = screen.pane(PAGE) {
                        s.widget.configure(reader)?;
                    }
                }
            }
            if let Some(s) = screen.pane(CONTENTS) {
                s.widget.configure(&mut visit.state.contents)?;
            }
        }
        Ok(())
    }
    fn activate_route(&mut self) -> Result<(), String> {
        let is_reader = matches!(self.router.current().route(), Location::Document(..));
        let screen = self
            .configuration
            .configuration()
            .screen(self.router.current().route().screen_id().0)
            .ok_or("Missing screen")?
            .clone();
        let actions = config::actions(is_reader, self.configuration.path().is_some());
        let keymap = config::keymap(&actions, is_reader)?;
        let targets = screen.layout().panes();
        let first = targets.first().ok_or("Screen needs a pane")?.id;
        let mut focus = if let Some(f) = self.router.current().state.focus.clone() {
            f
        } else {
            Focus::new(targets.clone(), first)?
        };
        focus.replace_targets(targets)?;
        self.screen = screen;
        self.actions = actions;
        self.input.set_keymap(keymap);
        self.focus = focus;
        self.configure_widgets().map_err(|e| e.to_string())?;
        Ok(())
    }
    fn remember(&mut self) {
        self.router.current_mut().state.focus = Some(self.focus.clone());
        if let Some(reader) = self.router.current_mut().state.page_mut() {
            reader.layout = None;
        }
    }
    fn navigate(&mut self, route: Location) {
        if self.router.current().route() == &route {
            if let Location::Document(_, fragment) = route
                && let Some(reader) = self.router.current_mut().state.page_mut()
            {
                match reader.document.anchor(&fragment) {
                    Ok(anchor) => reader.jump(anchor),
                    Err(e) => self.error = Some(e),
                }
            }
            return;
        }
        self.remember();
        match self.router.goto(route, &self.library) {
            Ok(_) => self.error = self.activate_route().err(),
            Err(e) => self.error = Some(e),
        }
    }
    fn follow(&mut self, link: String) {
        let Location::Document(source, _) = self.router.current().route() else {
            return;
        };
        match self.library.resolve(source, &link) {
            Ok((s, f)) => self.navigate(Location::Document(s, f)),
            Err(e) => self.error = Some(e),
        }
    }
    fn action(&mut self, action: Action) {
        if self.configuration.session_mut().action(action)
            || self.host.navigate(&mut self.focus, action)
        {
            return;
        }
        self.error = None;
        match action {
            Action::Custom("quit") => self.quit = true,
            Action::FocusPane(id) => self.focus_pane(id),
            Action::Help => self.focus_pane(HELP),
            Action::Commands => self.focus_pane(COMMANDS),
            Action::Parent | Action::Custom("library") => self.navigate(Location::Library),
            Action::Back | Action::Forward => {
                self.remember();
                let moved = if action == Action::Back {
                    self.router.back()
                } else {
                    self.router.forward()
                };
                if moved {
                    self.error = self.activate_route().err();
                }
            }
            Action::Custom("nextPage" | "previousPage") => {
                if let Some(r) = self.router.current_mut().state.page_mut() {
                    r.turn(action == Action::Custom("nextPage"), 1);
                }
            }
            Action::Custom(command)
                if command == "discardConfig" || command.starts_with("edit") =>
            {
                self.error = self
                    .configuration
                    .edit_command(command, self.screen.name(), self.active().0)
                    .err()
                    .map(|e| e.to_string());
            }
            _ => (),
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let result = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| {
                views::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.utilities,
                )
            });
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled) => (),
            Ok(InputResult::Action(a, _)) => self.action(a),
            Ok(InputResult::Message(Message::Open(s))) => {
                self.navigate(Location::Document(s, String::new()))
            }
            Ok(InputResult::Message(Message::Link(s))) => self.follow(s),
            Ok(InputResult::Message(Message::Heading(i))) => {
                let fragment = self
                    .router
                    .current()
                    .state
                    .page()
                    .and_then(|r| r.document.headings.get(i))
                    .map(|h| format!("#{}", h.slug));
                self.host.close(&mut self.focus);
                self.input.reset();
                if let Some(s) = fragment {
                    self.follow(s);
                }
            }
            Ok(InputResult::Message(Message::Utility(m))) => self.utility_result(m),
            Ok(InputResult::Focus(id, mouse)) => {
                self.focus_pane(id);
                self.widget_event(WidgetEvent::Mouse(mouse));
            }
            Err(e) => self.error = Some(e),
        }
        true
    }
    fn utility_result(&mut self, message: UtilityMessage) {
        let Some(result) = self.utilities.complete(message) else {
            return;
        };
        let intent = result.restore(
            &mut self.host,
            &mut self.focus,
            self.screen.layout(),
            self.terminal_size,
        );
        self.input.reset();
        if let Some(UtilityIntent::Invocation(a, args)) = &intent {
            match self.configuration.session_mut().invoke(*a, args) {
                Ok(true) => return,
                Err(e) => {
                    self.error = Some(e.to_string());
                    return;
                }
                Ok(false) => (),
            }
        }
        if let Some(UtilityIntent::Action(a) | UtilityIntent::Invocation(a, _)) = intent {
            self.widget_event(WidgetEvent::Action(a, 1));
        }
    }
    fn draw_pane(&mut self, frame: &mut Frame, id: PaneId, area: Rect) {
        let entered = self.context().mode != Mode::Pane;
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
        if let Some(result) = self.utilities.draw(frame, id, settings, presentation) {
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
        let mut widget = views::select(
            id,
            &mut self.router.current_mut().state,
            &mut self.utilities,
        );
        if let Err(e) = settings.widget.configure(&mut widget) {
            self.error = Some(e.to_string());
            return;
        }
        pane.with_widget(widget).draw(frame, area, theme);
    }
    fn apply_config(&mut self, candidate: Configuration) -> Result<(), String> {
        for name in ["library", "reader"] {
            if candidate.screen(name).is_none() {
                return Err(format!("Missing {name} screen"));
            }
        }
        let screen = candidate
            .screen(self.router.current().route().screen_id().0)
            .unwrap();
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        self.focus = focus;
        self.router.current_mut().state.focus = Some(self.focus.clone());
        self.configuration.publish(candidate);
        self.activate_route()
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
    fn action(&mut self, a: Action, _: usize) -> bool {
        App::action(self, a);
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
        let title = format!("myread / {}", self.router.title(&self.library));
        let subtitle = match self.router.current().route() {
            Location::Library => format!(
                "{} documents · / filter · Enter open",
                self.library.entries.len()
            ),
            Location::Document(s, _) => s.label(),
        };
        frame.render_widget(
            Paragraph::new(vec![
                self.theme().line(title, Role::Strong),
                self.theme().line(subtitle, Role::Muted),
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
                for t in targets {
                    self.draw_pane(frame, t.id, t.area);
                }
            }
            Err(_) => frame.render_widget(Paragraph::new("Resize to at least 26 × 12."), rows[1]),
        }
        if let Some(id) = self.host.floating()
            && let Some(s) = self.screen.pane(id)
        {
            let rect = s.floating.area(rows[1]);
            frame.render_widget(Clear, rect);
            self.host.focus_mut(&mut self.focus).set_area(id, rect);
            self.draw_pane(frame, id, rect);
        }
        let context = self.context();
        let mode = self.input.mode_label(context);
        let hint = if self.router.current().state.page().is_some() {
            "PgUp/PgDn pages · Ctrl-o back · c contents · ? help"
        } else {
            "Enter documents · ? help · :theme · q quit"
        };
        frame.render_widget(
            Paragraph::new(self.theme().line(
                format!("{mode} · {}", self.error.as_deref().unwrap_or(hint)),
                if self.error.is_some() {
                    Role::Negative
                } else {
                    Role::Muted
                },
            )),
            rows[2],
        );
    }
    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                self.widget_event(WidgetEvent::Key(k))
            }
            Event::Mouse(m) => self.widget_event(WidgetEvent::Mouse(m)),
            Event::Paste(s) => self.widget_event(WidgetEvent::Paste(s)),
            Event::Resize(..) => true,
            _ => false,
        }
    }
    fn tick(&mut self, _: Instant) -> bool {
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.configuration.poll(ready) {
            self.error = result
                .map_err(|e| e.to_string())
                .and_then(|c| self.apply_config(c))
                .err();
            true
        } else {
            false
        }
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
    let mut path = None;
    let mut demo = false;
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myread/ui.myr"));
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--demo") => demo = true,
            Some("--no-config") => config = None,
            Some("--config") => config = Some(args.next().ok_or("--config needs a path")?.into()),
            Some("--help" | "-h") => {
                println!(
                    "myread [PATH | --demo] [--config PATH | --no-config]\n\nRead a local Markdown file or browse a directory. No path opens the demo library.\nScreen: h/l pages · Enter links · Escape library\nLinks: hjkl select · Enter follow · Escape page turning\nCtrl-o back · Ctrl-f forward · c contents · :navigationKeys · :theme · q quit\nConfig: ~/.config/myread/ui.myr (or XDG_CONFIG_HOME/myread/ui.myr)"
                );
                return Ok(());
            }
            Some(s) if s.starts_with('-') => return Err(format!("Unknown argument: {s}").into()),
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => return Err("Provide one file or directory".into()),
        }
    }
    if demo && path.is_some() {
        return Err("Choose a path or --demo".into());
    }
    let (library, initial) = if let Some(p) = path {
        let p = p.canonicalize()?;
        if p.is_dir() {
            (Library::directory(&p)?, None)
        } else {
            (Library::file(p.clone()), Some(Source::File(p)))
        }
    } else {
        (Library::demo(), None)
    };
    terminal::run(&mut App::new(library, initial, config)?)?;
    Ok(())
}

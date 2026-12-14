mod config;
mod document;
mod library;
mod reader;
#[cfg(test)]
mod reading_tests;
mod routes;
#[cfg(test)]
mod tests;
mod views;

use library::{Library, Source};
use myr::{
    actions::ActionCatalog,
    crossterm::event::{Event, KeyEventKind},
    focus::{Context, Mode, PaneId},
    interaction::{InputResult, UtilityIntent, UtilityMessage, UtilityPanes},
    keys::Action,
    layout::{
        ConfigRuntime, ConfigView, Configuration, ScreenNavigation, ScreenSession, WatchOptions,
    },
    pane::{PaneHost, PaneRender},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Size},
        widgets::Paragraph,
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
    screens: ScreenSession,
    host: PaneHost<()>,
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
        let router = Router::new(route, &library)?;
        let screens = ScreenSession::new(&router, configuration.configuration(), |route, _| {
            config::screen_setup(route, path.is_some())
        })?;
        let first = screens.focus.context().pane;
        let mut app = Self {
            utilities: UtilityPanes::new(HELP, COMMANDS, first, configuration.session().theme())?,
            router,
            library,
            configuration,
            screens,
            host: PaneHost::default(),
            terminal_size: Size::default(),
            error,
            quit: false,
        };
        app.router
            .current_mut()
            .state
            .configure(&app.screens.screen)?;
        Ok(app)
    }
    fn context(&mut self) -> Context {
        self.configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .context(|id| {
                views::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.utilities,
                )
            })
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.screens.focus).context().pane
    }
    fn update_utilities(&mut self) -> ActionCatalog {
        let source = self.active();
        let actions = self
            .configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .active(|id| {
                views::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.utilities,
                )
            })
            .expect("Validated reader bindings")
            .actions(&self.screens.actions);
        let actions = self.configuration.session().actions(actions);
        if let Err(e) = self.utilities.refresh(
            source,
            &actions,
            ["Focused pane", "Document", "Application"],
            self.theme(),
        ) {
            self.error = Some(e);
        }
        actions
    }
    fn focus_pane(&mut self, id: PaneId) {
        self.update_utilities();
        self.host.open(
            id,
            self.screens.screen.layout(),
            self.terminal_size,
            &mut self.screens.focus,
        );
        self.screens.input.reset();
    }
    fn change_visit(&mut self, navigation: ScreenNavigation<Location>) {
        let previous = self.router.current_id();
        let has_config = self.configuration.path().is_some();
        let config = self.configuration.configuration();
        let setup = |route: &Location, _: &myr::layout::ResolvedScreen| {
            config::screen_setup(route, has_config)
        };
        let result = match navigation {
            ScreenNavigation::Goto(route) => self
                .screens
                .visit(
                    &mut self.router,
                    route,
                    &self.library,
                    config,
                    &self.host,
                    setup,
                )
                .map(|()| true),
            other => self.screens.navigate(
                &mut self.router,
                other,
                &self.library,
                config,
                &self.host,
                setup,
            ),
        };
        match result {
            Ok(true) => {
                if let Some(reader) = self
                    .router
                    .screen_mut(previous)
                    .and_then(|v| v.state.page_mut())
                {
                    reader.release_layout();
                }
                self.error = self
                    .router
                    .current_mut()
                    .state
                    .configure(&self.screens.screen)
                    .err()
                    .map(|e| e.to_string());
            }
            Ok(false) => (),
            Err(e) => self.error = Some(e),
        }
    }
    fn navigate(&mut self, route: Location) {
        self.error = None;
        let visit = self.router.current();
        if let (Location::Document(from, _), Location::Document(to, fragment)) =
            (visit.route(), &route)
            && from == to
            && let Some(reader) = visit.state.page()
        {
            match reader.document.anchor(fragment) {
                Ok(anchor) if reader.at(anchor) => return,
                Ok(_) => (),
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            }
        } else if visit.route() == &route {
            return;
        }
        self.change_visit(ScreenNavigation::Goto(route));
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
            || self.host.navigate(&mut self.screens.focus, action)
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
            Action::Back => self.change_visit(ScreenNavigation::Back),
            Action::Forward => self.change_visit(ScreenNavigation::Forward),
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
                    .edit_command(command, self.screens.screen.name(), self.active().0)
                    .err()
                    .map(|e| e.to_string());
            }
            _ => (),
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let input = matches!(
            event,
            WidgetEvent::Key(_) | WidgetEvent::Action(..) | WidgetEvent::Paste(_)
        );
        let result = self
            .configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .event(event, Instant::now(), |id| {
                views::select(
                    id,
                    &mut self.router.current_mut().state,
                    &mut self.utilities,
                )
            });
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled) => {
                if input {
                    self.error = None;
                }
            }
            Ok(InputResult::Action(a, _)) => self.action(a),
            Ok(InputResult::Message(Message::Open(s))) => {
                self.navigate(Location::Document(s, String::new()))
            }
            Ok(InputResult::Message(Message::Link(s))) => self.follow(s),
            Ok(InputResult::Message(Message::Heading(i))) => {
                let visit = self.router.current();
                let heading = visit.state.page().and_then(|r| r.document.headings.get(i));
                self.host.close(&mut self.screens.focus);
                self.screens.input.reset();
                if let (Location::Document(source, _), Some(heading)) = (visit.route(), heading) {
                    self.navigate(Location::Document(source.clone(), heading.slug.clone()));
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
        let intent = match self
            .configuration
            .session_mut()
            .input(
                &mut self.screens.input,
                &mut self.host,
                &mut self.screens.focus,
            )
            .complete_utility(
                &mut self.utilities,
                message,
                self.screens.screen.layout(),
                self.terminal_size,
            ) {
            Ok(intent) => intent,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        if let Some(UtilityIntent::Action(a) | UtilityIntent::Invocation(a, _)) = intent {
            self.widget_event(WidgetEvent::Action(a, 1));
        }
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screens.screen.pane(id) else {
            return;
        };
        if let Some(result) = render.draw_builtin(
            frame,
            settings,
            self.configuration.session_mut(),
            Some(&mut self.utilities),
        ) {
            if let Err(error) = result {
                self.error = Some(error.to_string());
            }
            return;
        }
        let area = presentation.area;
        let theme = presentation.theme;
        let pane = presentation.pane(settings);
        let widget = views::select(
            id,
            &mut self.router.current_mut().state,
            &mut self.utilities,
        );
        pane.with_widget(widget).draw(frame, area, theme);
    }
    fn apply_config(&mut self, candidate: Configuration) -> Result<(), String> {
        for name in ["library", "reader"] {
            if candidate.screen(name).is_none() {
                return Err(format!("Missing {name} screen"));
            }
        }
        let prepared = self
            .router
            .history()
            .map(|visit| {
                let screen = candidate
                    .screen(visit.screen.route().screen_id().0)
                    .expect("Registered screen");
                visit.screen.state.prepare_settings(screen)
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let has_config = self.configuration.path().is_some();
        self.screens.refresh(&self.router, &candidate, |route, _| {
            config::screen_setup(route, has_config)
        })?;
        for (visit, apply) in self.router.screens_mut().zip(prepared) {
            apply(&mut visit.state);
        }
        self.configuration.publish(candidate);
        Ok(())
    }
}
impl Application for App {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: self.configuration.session_mut(),
            screen: &self.screens.screen,
            host: &mut self.host,
            focus: &mut self.screens.focus,
            terminal: self.terminal_size,
            input: &mut self.screens.input,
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
            Location::Library => format!("{} documents", self.library.entries.len()),
            Location::Document(s, _) => s.label(),
        };
        frame.render_widget(
            Paragraph::new(vec![
                self.theme().line(title, Role::Strong),
                self.theme().line(subtitle, Role::Muted),
            ]),
            rows[0],
        );
        let panes = self.host.prepare(
            &self.screens.screen,
            self.terminal_size,
            rows[1],
            &mut self.screens.focus,
        );
        if panes.error().is_some() {
            let min = if self.router.current().state.page().is_some() {
                config::PAGE_MIN
            } else {
                config::LIST_MIN
            };
            let hint = if rows[1].width < min.width || rows[1].height < min.height {
                format!("Need {}×{}", min.width, min.height + 3)
            } else {
                "Enlarge terminal".to_string()
            };
            frame.render_widget(Paragraph::new(hint), rows[1]);
        }
        let entered = self.context().mode != Mode::Pane;
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane)
        });
        let actions = self.update_utilities();
        let context = self.context();
        let mode = self.screens.input.mode_label(context);
        let bound = |action| {
            actions
                .entries
                .iter()
                .any(|entry| entry.action == action && !entry.shortcuts.is_empty())
        };
        let hint = match context.pane {
            _ if context.mode == Mode::Filter => "Enter apply · Esc cancel",
            COMMANDS => "Commands",
            HELP => "Help",
            PAGE if bound(Action::Accept) && context.mode == Mode::Normal => {
                "Enter follow · Tab next · PgUp/PgDn pages · ? help"
            }
            PAGE if bound(Action::Custom("nextPage")) => "PgUp/PgDn pages · c contents · ? help",
            DOCUMENTS | CONTENTS if context.mode == Mode::Normal && bound(Action::Filter) => {
                "/ filter · Enter open · ? help"
            }
            _ => "? help",
        };
        let status = match &self.error {
            Some(error) if area.width < 60 => format!("! {error}"),
            Some(error) => format!("{mode} · {error}"),
            None => format!("{mode} · {hint}"),
        };
        frame.render_widget(
            Paragraph::new(self.theme().line(
                status,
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
                    "myread [PATH | --demo] [--config PATH | --no-config]\n\nRead a local Markdown file or browse a directory. No path opens the demo library.\nPgUp/PgDn pages · b library · ? current controls\nDefault profile: Enter links · Esc page turning · Esc again for library\nLinks: Tab/Shift-Tab select · Enter follow\nCtrl-o back · Ctrl-f forward · c contents · :navigationKeys · :theme · q quit\nConfig: ~/.config/myread/ui.myr (or XDG_CONFIG_HOME/myread/ui.myr)"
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

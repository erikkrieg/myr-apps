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
    focus::Mode,
    keys::Action,
    layout::{
        ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets, ScreenNavigation,
        ScreenSession,
    },
    pane::PaneRender,
    render::{Constraint, Frame, Layout, Paragraph},
    screen::Router,
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    theme::Role,
};
use routes::Location;
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;

struct App {
    ui: AppSession,
    library: Library,
    router: Router<Location, Visit>,
    screens: ScreenSession,
    error: Option<String>,
}
impl App {
    fn new(
        library: Library,
        initial: Option<Source>,
        path: Option<PathBuf>,
    ) -> Result<Self, Box<dyn Error>> {
        let mut configuration = ConfigRuntime::watched(config::definition()?, path)?;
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
            config::screen_setup(route, configuration.path().is_some())
        })?;
        let first = screens.focus.context().pane;
        let mut app = Self {
            ui: AppSession::new(configuration, HELP, COMMANDS, first)?,
            router,
            library,
            screens,
            error,
        };
        app.router
            .current_mut()
            .state
            .configure(&app.screens.screen)?;
        Ok(app)
    }
    fn change_visit(&mut self, navigation: ScreenNavigation<Location>) {
        let previous = self.router.current_id();
        let has_config = self.ui.runtime.path().is_some();
        let config = self.ui.runtime.configuration();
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
                    &self.ui.host,
                    setup,
                )
                .map(|()| true),
            other => self.screens.navigate(
                &mut self.router,
                other,
                &self.library,
                config,
                &self.ui.host,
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
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screens.screen.pane(id) else {
            return;
        };
        let area = presentation.area;
        let theme = presentation.theme;
        let pane = presentation.pane(settings);
        let widget = self.router.current_mut().state.select(id);
        pane.with_widget(widget).draw(frame, area, theme);
    }
}
impl Reloadable for App {
    fn reconfigure(&mut self, candidate: &Configuration) -> Result<(), String> {
        for name in ["library", "reader"] {
            if candidate.screen(name).is_none() {
                return Err(format!("Missing {name} screen"));
            }
        }
        let has_config = self.ui.runtime.path().is_some();
        self.screens.refresh_visits(
            &mut self.router,
            candidate,
            |route, _| config::screen_setup(route, has_config),
            Visit::prepare_settings,
        )
    }
}

impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui.visit(
            &mut self.screens,
            "Document",
            &mut self.router.current_mut().state,
        )
    }

    fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    fn on_action(&mut self, action: Action, count: usize) -> bool {
        match action {
            Action::Parent if self.ui.host.floating().is_none() => self.navigate(Location::Library),
            Action::Custom("library") => self.navigate(Location::Library),
            Action::Back => self.change_visit(ScreenNavigation::Back),
            Action::Forward => self.change_visit(ScreenNavigation::Forward),
            Action::Custom("nextPage" | "previousPage") => {
                if let Some(reader) = self.router.current_mut().state.page_mut() {
                    reader.turn(action == Action::Custom("nextPage"), count);
                }
            }
            _ => return false,
        }
        true
    }

    fn input_handled(&mut self) {
        self.error = None;
    }

    fn message(&mut self, message: Message) {
        match message {
            Message::Open(source) => self.navigate(Location::Document(source, String::new())),
            Message::Link(link) => self.follow(link),
            Message::Heading(i) => {
                let visit = self.router.current();
                let heading = visit.state.page().and_then(|r| r.document.headings.get(i));
                self.ui.host.close(&mut self.screens.focus);
                self.screens.input.reset();
                if let (Location::Document(source, _), Some(heading)) = (visit.route(), heading) {
                    self.navigate(Location::Document(source.clone(), heading.slug.clone()));
                }
            }
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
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
        let panes = self.controls().prepare(rows[1]);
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
        let actions = self.current_actions();
        let context = self.draw_panes(frame, panes, Self::draw_pane);
        let mode = self.screens.input.mode_label(context);
        let theme = self.theme();
        let status = match &self.error {
            Some(error) if area.width < 60 => theme.line(format!("! {error}"), Role::Negative),
            Some(error) => theme.line(format!("{mode} · {error}"), Role::Negative),
            None => {
                let hints: &[(Action, &str)] = match (context.mode, context.pane) {
                    (Mode::Filter, _) => &[(Action::Accept, "apply"), (Action::Escape, "cancel")],
                    (_, COMMANDS) => &[(Action::Accept, "run"), (Action::Escape, "cancel")],
                    (_, HELP) => &[(Action::Filter, "filter"), (Action::Escape, "close")],
                    (Mode::Pane, _) => &[(Action::NormalMode, "use pane"), (Action::Help, "help")],
                    (_, PAGE) => &[
                        (Action::Accept, "follow"),
                        (Action::Right, "next link"),
                        (Action::Custom("previousPage"), "pages"),
                        (Action::Custom("nextPage"), "pages"),
                        (Action::FocusPane(CONTENTS), "contents"),
                        (Action::Help, "help"),
                    ],
                    (_, DOCUMENTS | CONTENTS) => &[
                        (Action::Filter, "filter"),
                        (Action::Accept, "open"),
                        (Action::Help, "help"),
                    ],
                    _ => &[(Action::Help, "help")],
                };
                actions.hint_line(theme, rows[2].width, mode, hints)
            }
        };
        frame.render_widget(Paragraph::new(status), rows[2]);
    }
    fn on_tick(&mut self, _: Instant) -> bool {
        self.poll_config()
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut path = None;
    let mut demo = false;
    let mut config = ConfigArgs::new("myread");
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str() {
            Some("--demo") => demo = true,
            Some("--help" | "-h") => {
                println!(
                    "myread [PATH | --demo] [--config PATH | --no-config]\n\nRead a local Markdown file or browse a directory. No path opens the demo library.\nPgUp/PgDn pages · b library · ? current controls\nShift+H/J/K/L switch panes · Esc returns to the library\nLinks: Tab/Shift-Tab select · Enter follow\nCtrl-o back · Ctrl-f forward · c contents · :navigationKeys · :theme · q quit\nConfig: ~/.config/myread/ui.myr (or XDG_CONFIG_HOME/myread/ui.myr)"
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
    terminal::run(&mut App::new(library, initial, config.path)?)?;
    Ok(())
}

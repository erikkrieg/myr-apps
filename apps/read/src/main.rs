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
    focus::{Context, Mode},
    keys::Action,
    layout::{
        ConfigRuntime, Configuration, PaneControls, PaneWidgets, ScreenNavigation, ScreenSession,
        WatchOptions,
    },
    pane::PaneRender,
    render::{Constraint, Frame, Layout, Paragraph},
    screen::{Route, Router},
    terminal::{self, AppSession, Application, ConfiguredApplication},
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
    fn context(&mut self) -> Context {
        self.controls().context()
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
        let pane = presentation.pane(settings);
        let widget = self.router.current_mut().state.select(id);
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
        let has_config = self.ui.runtime.path().is_some();
        self.screens.refresh(&self.router, &candidate, |route, _| {
            config::screen_setup(route, has_config)
        })?;
        for (visit, apply) in self.router.screens_mut().zip(prepared) {
            apply(&mut visit.state);
        }
        self.ui.runtime.publish(candidate);
        Ok(())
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
        let panes = self.ui.host.prepare(
            &self.screens.screen,
            self.ui.size(),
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
        let actions = self.current_actions();
        let entered = self.context().mode != Mode::Pane;
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane)
        });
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
    fn on_tick(&mut self, _: Instant) -> bool {
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.ui.runtime.poll(ready) {
            self.error = result
                .map_err(|e| e.to_string())
                .and_then(|c| self.apply_config(c))
                .err();
            true
        } else {
            false
        }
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
    terminal::run(&mut App::new(library, initial, config)?)?;
    Ok(())
}

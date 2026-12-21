mod config;
mod document;
mod library;
mod pictures;
mod reader;
#[cfg(test)]
mod reading_tests;
mod routes;
#[cfg(test)]
mod tests;
mod views;

use document::Format;
use library::{Library, Source};
use myr::{
    actions::{ActionCatalog, Hint, hints},
    focus::{Context, Mode, NavigationKeys},
    keys::Action,
    layout::{
        ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets, ScreenNavigation,
        ScreenSession,
    },
    render::{Frame, Line},
    screen::Router,
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    theme::Role,
};
use routes::Location;
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;

#[cfg(feature = "kitty")]
myr_app_picture::register_decoder!(DECODER);

struct App {
    ui: AppSession,
    library: Library,
    router: Router<Location, Visit>,
    screens: ScreenSession,
    error: Option<String>,
    #[cfg(feature = "kitty")]
    loading: Option<pictures::Loading>,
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
            #[cfg(feature = "kitty")]
            loading: None,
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
    fn footer(&self, context: Context, actions: &ActionCatalog, width: u16) -> Line<'static> {
        let mode = self.screens.input.mode_label(context);
        let theme = self.theme();
        if let Some(error) = &self.error {
            let message = if width < 60 {
                format!("! {error}")
            } else {
                format!("{mode} · {error}")
            };
            return theme.line(message, Role::Negative);
        }
        let page = self
            .router
            .current()
            .state
            .page()
            .filter(|_| context.pane == PAGE);
        let format = page.map(|reader| &reader.document.format);
        let row: &[Hint<'_>] = match (context.mode, context.pane) {
            (Mode::Normal, PAGE) => match format {
                Some(Format::Details(_)) => &[(Action::Yank, "copy path")],
                Some(Format::Source) => &[
                    (Action::Custom("previousPage"), "pages"),
                    (Action::Custom("nextPage"), "pages"),
                    (Action::Yank, "copy page"),
                ],
                _ => &[
                    (Action::Custom("previousPage"), "pages"),
                    (Action::Custom("nextPage"), "pages"),
                    (Action::Right, "links"),
                    (Action::Left, "links"),
                ],
            },
            (Mode::Normal, DOCUMENTS | CONTENTS) => &[hints::FILTER, (Action::Accept, "open")],
            _ => {
                let standard = self.ui.standard_hints(context).unwrap_or(&[hints::HELP]);
                return actions.hint_line(theme, width, mode, standard);
            }
        };
        let contents = (Action::FocusPane(CONTENTS), "contents");
        let links: &[Hint<'_>] = match (format, page) {
            (Some(Format::Markdown), Some(reader)) => match reader.toggle_hint() {
                Some(action) => &[(Action::Accept, action), (Action::Toggle, action), contents],
                None => &[(Action::Accept, reader.follow_hint()), contents],
            },
            _ => &[],
        };
        let back = self.escape_goes_back().then_some((Action::Escape, "back"));
        actions.hint_groups(
            theme,
            width,
            mode,
            &[row, links, back.as_slice(), &[hints::HELP]],
        )
    }

    fn escape_goes_back(&self) -> bool {
        if !self.router.can_go_back() || self.ui.host.floating().is_some() {
            return false;
        }
        match self.ui.runtime.configuration().app().navigation_keys.value {
            NavigationKeys::EscapeEnter => false,
            NavigationKeys::ShiftHjkl => self.screens.screen.back_to_parent().value,
            NavigationKeys::Hl => true,
        }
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
            Action::Parent | Action::Escape if self.ui.host.floating().is_none() => {
                self.change_visit(ScreenNavigation::Back);
            }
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

    fn use_background_output(&self) -> bool {
        cfg!(feature = "kitty")
    }

    fn render(&mut self, frame: &mut Frame) {
        #[cfg(feature = "kitty")]
        if let Some(reader) = self.router.current_mut().state.page_mut()
            && reader
                .pictures
                .configure(self.ui.runtime.session().graphics().is_enabled())
        {
            reader.layout = None;
        }
        let title = format!("myread / {}", self.router.title(&self.library));
        let subtitle = match self.router.current().route() {
            Location::Library => format!("{} documents", self.library.entries.len()),
            Location::Document(s, _) => s.label(),
        };
        let theme = self.theme();
        let header = [
            theme.line(title, Role::Strong),
            theme.line(subtitle, Role::Muted),
        ];
        self.draw_screen(frame, &header, Self::footer);
    }
    #[cfg(feature = "kitty")]
    fn wake_at(&self) -> Option<Instant> {
        let pending = self.loading.is_some()
            || self
                .router
                .current()
                .state
                .page()
                .is_some_and(|reader| reader.pictures.pending().is_some());
        pending.then(|| Instant::now() + std::time::Duration::from_millis(20))
    }

    fn on_tick(&mut self, _: Instant) -> bool {
        let changed = self.poll_config();
        #[cfg(feature = "kitty")]
        let changed = self.poll_pictures() || changed;
        changed
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    #[cfg(feature = "kitty")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == myr_app_picture::HELPER)
    {
        myr_app_picture::run_helper();
    }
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
                    "myread [PATH | --demo] [--config PATH | --no-config]\n\n\
                     Read a local Markdown file or browse a directory. Run without a path for the demo.\n\
                     h/l previous/next page · n/N next/previous link, image or summary · Enter open\n\
                     Esc or Ctrl-o back · Ctrl-f forward · b library · c contents\n\
                     Shift+H/J/K/L switch panes · ? help · :navigationKeys · :theme · q quit\n\
                     Config: ~/.config/myread/ui.myr (or XDG_CONFIG_HOME/myread/ui.myr)"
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

mod config;
mod document;
#[cfg(feature = "kitty")]
mod edition;
mod library;
mod pictures;
mod reader;
#[cfg(test)]
mod reading_tests;
mod reload;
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
    watch: Option<reload::Watch>,
    #[cfg(feature = "kitty")]
    edition: edition::Edition,
    #[cfg(feature = "kitty")]
    loading: Option<pictures::Loading>,
    #[cfg(feature = "kitty")]
    backgrounded: bool,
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
            watch: None,
            #[cfg(feature = "kitty")]
            edition: edition::Edition::default(),
            #[cfg(feature = "kitty")]
            loading: None,
            #[cfg(feature = "kitty")]
            backgrounded: false,
        };
        app.router
            .current_mut()
            .state
            .configure(&app.screens.screen)?;
        app.watch_document();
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
                #[cfg(feature = "kitty")]
                let mut book = None;
                if let Some(reader) = self
                    .router
                    .screen_mut(previous)
                    .and_then(|v| v.state.page_mut())
                {
                    #[cfg(feature = "kitty")]
                    {
                        book = reader
                            .book
                            .take()
                            .map(|book| (book, reader.document.clone()));
                    }
                    reader.release_layout();
                }
                #[cfg(feature = "kitty")]
                if let Some((mut book, old)) = book
                    && let Some(reader) = self.router.current_mut().state.page_mut()
                {
                    book.follow(std::sync::Arc::ptr_eq(&old, &reader.document));
                    reader.book = Some(book);
                }
                self.error = self
                    .router
                    .current_mut()
                    .state
                    .configure(&self.screens.screen)
                    .err()
                    .map(|e| e.to_string());
                self.watch_document();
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
            Ok((s, f)) => {
                #[cfg(feature = "kitty")]
                let play = matches!(s, Source::Preview(_))
                    && self.ui.runtime.session().graphics().is_enabled();
                #[cfg(feature = "kitty")]
                let previous = self.router.current_id();
                self.navigate(Location::Document(s, f));
                #[cfg(feature = "kitty")]
                if play
                    && previous != self.router.current_id()
                    && let Some(reader) = self.router.current_mut().state.page_mut()
                {
                    reader.pictures.play_on_open = true;
                }
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn footer(&self, context: Context, actions: &ActionCatalog, width: u16) -> Line<'static> {
        let mode = self.screens.input.mode_label(context);
        let theme = self.theme();
        if let Some(error) = self
            .error
            .as_ref()
            .or_else(|| self.watch.as_ref()?.error.as_ref())
        {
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
        let play = page.and_then(reader::Reader::play_hint);
        let row: &[Hint<'_>] = match (context.mode, context.pane) {
            (Mode::Normal, PAGE) => match (format, play) {
                (Some(Format::Details(_)), Some(hint)) => {
                    &[(Action::Toggle, hint), (Action::Yank, "copy path")]
                }
                (Some(Format::Details(_)), _) => &[(Action::Yank, "copy path")],
                (Some(Format::Source), _) => &[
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
        let links: &[Hint<'_>] = match (format, page, play) {
            (Some(Format::Markdown), Some(reader), Some(hint)) => &[
                (Action::Toggle, hint),
                (Action::Accept, reader.follow_hint()),
                contents,
            ],
            (Some(Format::Markdown), Some(reader), None) => match reader.toggle_hint() {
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
            #[cfg(feature = "kitty")]
            Action::Custom("arcane") => {
                if !self.ui.runtime.session().graphics().is_enabled() {
                    self.error = Some("Arcane needs Kitty graphics. Check :graphics.".into());
                } else if let Err(error) = self.toggle_arcane() {
                    self.error = Some(error);
                }
            }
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
        if let Some(reader) = self.router.current_mut().state.page_mut() {
            let session = self.ui.runtime.session();
            let graphics = session.graphics().is_enabled();
            let arcane = graphics
                && self.edition.is_book(&self.ui.runtime)
                && frame.area().width >= 40
                && frame.area().height >= 16;
            if reader.pictures.configure(graphics) {
                reader.layout = None;
            }
            if reader.enable_book(arcane) {
                self.draw_screen(frame, &[], Self::footer);
                return;
            }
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
        let page = self.router.current().state.page();
        let next = page
            .filter(|_| self.motion_visible())
            .and_then(|r| r.pictures.wake_at());
        let pending =
            self.loading.is_some() || page.is_some_and(|r| r.pictures.pending().is_some());
        pending
            .then(|| Instant::now() + std::time::Duration::from_millis(20))
            .into_iter()
            .chain(next)
            .chain(self.next_frame())
            .min()
    }

    #[cfg(feature = "kitty")]
    fn tracking(&self) -> terminal::MouseTracking {
        // Drag is the lightest Myr mode that also requests terminal focus events.
        if self.ui.runtime.session().graphics().is_available() {
            terminal::MouseTracking::Drag
        } else {
            terminal::MouseTracking::Buttons
        }
    }

    #[cfg(feature = "kitty")]
    fn on_terminal_focus(&mut self, focused: bool) -> bool {
        self.backgrounded = !focused;
        focused
    }

    fn on_tick(&mut self, _now: Instant) -> bool {
        let changed = self.poll_config();
        #[cfg(feature = "kitty")]
        if changed {
            self.after_config_reload();
        }
        let changed = self.poll_document() || changed;
        #[cfg(feature = "kitty")]
        let changed =
            self.poll_pictures() || self.next_frame().is_some_and(|at| _now >= at) || changed;
        #[cfg(feature = "kitty")]
        if self.motion_visible()
            && let Some(reader) = self.router.current_mut().state.page_mut()
        {
            return reader.pictures.tick(_now).unwrap_or_else(|e| {
                self.error = Some(e);
                true
            }) || changed;
        }
        changed
    }
}

#[cfg(feature = "kitty")]
impl App {
    fn next_frame(&self) -> Option<Instant> {
        if !self.motion_visible() {
            return None;
        }
        self.router
            .current()
            .state
            .page()
            .and_then(|r| r.book.as_ref())
            .and_then(|b| b.next_frame())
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
    let mut arcane = false;
    let mut config = ConfigArgs::new("myread");
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str() {
            Some("--demo") => demo = true,
            Some("--arcane") => arcane = true,
            Some("--help" | "-h") => {
                println!(
                    "myread [PATH | --demo] [--arcane] [--config PATH | --no-config]\n\n\
                     --arcane · Start with the arcane theme in a Kitty-compatible terminal\n\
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
    } else if arcane {
        Library::arcane()
    } else {
        (Library::demo(), None)
    };
    let mut app = App::new(library, initial, config.path)?;
    #[cfg(feature = "kitty")]
    if arcane {
        app.launch_arcane();
    }
    terminal::run(&mut app)?;
    Ok(())
}

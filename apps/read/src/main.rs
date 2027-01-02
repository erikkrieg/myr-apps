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
        ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets, RoutedSession,
        ScreenNavigation, ScreenSession,
    },
    render::{Frame, Line},
    screen::Router,
    terminal::{self, AppSession, Application, ConfiguredApplication},
    theme::{InterfaceStyle, Role},
};
use routes::Location;
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;

#[cfg(feature = "kitty")]
myr_app_picture::register_decoder!(DECODER);

struct App {
    ui: AppSession,
    library: Library,
    screens: RoutedSession<Location, Visit>,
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
        let runtime = ConfigRuntime::watched(config::definition()?, path)?;
        let initial = initial.or_else(|| {
            (runtime
                .configuration()
                .start_screen()
                .is_some_and(|s| s.name() == "reader"))
            .then(|| library.entries.first().map(|e| e.source.clone()))
            .flatten()
        });
        let route = initial.map_or(Location::Library, |s| Location::Document(s, String::new()));
        let router = Router::new(route, &library)?;
        let (mut ui, screens) =
            AppSession::start_with_router(runtime, router, HELP, COMMANDS, config::screen_setup)?;
        ui.set_pane_navigation([CONTENTS], terminal::PaneNavigation::DismissTo(PAGE));
        ui.set_pane_navigation([DOCUMENTS, PAGE], terminal::PaneNavigation::Dismiss);
        let mut app = Self {
            ui,
            library,
            screens,
            watch: None,
            #[cfg(feature = "kitty")]
            edition: edition::Edition::default(),
            #[cfg(feature = "kitty")]
            loading: None,
            #[cfg(feature = "kitty")]
            backgrounded: false,
        };
        app.watch_document();
        Ok(app)
    }
    fn change_visit(&mut self, navigation: ScreenNavigation<Location>) {
        let previous = self.screens.current_id();
        let result = self.ui.navigate(
            &mut self.screens,
            navigation,
            &self.library,
            |_, state, settings| settings.configure(state),
        );
        match result {
            Ok(true) => {
                #[cfg(feature = "kitty")]
                let mut book = None;
                if let Some(reader) = self.screens.state_mut(previous).and_then(Visit::page_mut) {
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
                    && let Some(reader) = self.screens.current_state_mut().page_mut()
                {
                    book.follow(std::sync::Arc::ptr_eq(&old, &reader.document));
                    reader.book = Some(book);
                }
                self.set_error(None);
                self.watch_document();
            }
            Ok(false) => (),
            Err(e) => self.set_error(Some(e)),
        }
    }
    fn navigate(&mut self, route: Location) {
        self.set_error(None);
        let visit = self.screens.current();
        if let (Location::Document(from, _), Location::Document(to, fragment)) =
            (visit.route(), &route)
            && from == to
            && let Some(reader) = visit.state.page()
        {
            match reader.document.anchor(fragment) {
                Ok(anchor) if reader.at(anchor) => {
                    if self.ui.active_pane(&self.screens) == CONTENTS {
                        self.ui.dismiss_pane(&mut self.screens, CONTENTS);
                    }
                    return;
                }
                Ok(_) => (),
                Err(error) => {
                    self.set_error(Some(error));
                    return;
                }
            }
        } else if visit.route() == &route {
            return;
        }
        self.change_visit(ScreenNavigation::Visit(route));
    }
    fn follow(&mut self, link: String) {
        let Location::Document(source, _) = self.screens.current().route() else {
            return;
        };
        match self.library.resolve(source, &link) {
            Ok((s, f)) => {
                #[cfg(feature = "kitty")]
                let play = matches!(s, Source::Preview(_))
                    && self.ui.runtime.session().graphics().is_enabled();
                #[cfg(feature = "kitty")]
                let previous = self.screens.current_id();
                self.navigate(Location::Document(s, f));
                #[cfg(feature = "kitty")]
                if play
                    && previous != self.screens.current_id()
                    && let Some(reader) = self.screens.current_state_mut().page_mut()
                {
                    reader.pictures.play_on_open = true;
                }
            }
            Err(e) => self.set_error(Some(e)),
        }
    }
    fn footer(&self, context: Context, actions: &ActionCatalog, width: u16) -> Line<'static> {
        let mode = self.screens.input.mode_label(context);
        let theme = self.theme();
        if let Some(error) = self
            .ui
            .error()
            .as_deref()
            .or_else(|| self.watch.as_ref()?.error.as_deref())
        {
            let message = if width < 60 {
                format!("! {error}")
            } else {
                format!("{mode} · {error}")
            };
            return theme.line(message, Role::Negative);
        }
        let page = self
            .screens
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
        if !self.screens.router().can_go_back() || self.ui.host.floating().is_some() {
            return false;
        }
        match self.ui.runtime.configuration().app().navigation_keys.value {
            NavigationKeys::EscapeEnter => false,
            NavigationKeys::ShiftHjkl => self.screens.screen().back_to_parent().value,
            NavigationKeys::Hl => true,
        }
    }
}
impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        (&mut self.ui, &mut self.screens)
    }

    fn prepare_config(
        &self,
        candidate: &Configuration,
    ) -> Result<impl FnOnce(&mut Self) + use<>, myr::layout::Error> {
        for name in ["library", "reader"] {
            if candidate.screen(name).is_none() {
                return Err(myr::layout::Error::new(
                    &candidate.app().start_screen.source,
                    format!("Missing {name} screen"),
                ));
            }
        }
        let apply = self
            .screens
            .prepare_inactive(candidate, Visit::prepare_settings)?;
        Ok(move |app: &mut Self| apply(&mut app.screens))
    }

    #[cfg(feature = "kitty")]
    fn on_config_applied(&mut self) {
        self.set_error(None);
        self.after_config_reload();
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui
            .visit_controls(&mut self.screens, "Document", |_, state| state)
    }

    fn on_action(&mut self, action: Action, count: usize) -> bool {
        match action {
            #[cfg(feature = "kitty")]
            Action::Custom("arcane") => {
                if !self.ui.runtime.session().graphics().is_enabled() {
                    self.set_error(Some("Arcane needs Kitty graphics. Check :graphics.".into()));
                } else if let Err(error) = self.toggle_arcane() {
                    self.set_error(Some(error));
                }
            }
            Action::Parent | Action::Escape if self.ui.host.floating().is_none() => {
                self.change_visit(ScreenNavigation::Back);
            }
            Action::Custom("library") => self.navigate(Location::Library),
            Action::Back => self.change_visit(ScreenNavigation::Back),
            Action::Forward => self.change_visit(ScreenNavigation::Forward),
            Action::Custom("nextPage" | "previousPage") => {
                if let Some(reader) = self.screens.current_state_mut().page_mut() {
                    reader.turn(action == Action::Custom("nextPage"), count);
                }
            }
            _ => return false,
        }
        true
    }

    fn input_handled(&mut self) {
        self.set_error(None);
    }

    fn message(&mut self, message: Message) {
        match message {
            Message::Open(source) => self.navigate(Location::Document(source, String::new())),
            Message::Link(link) => self.follow(link),
            Message::Heading(i) => {
                let visit = self.screens.current();
                let target = match visit.route() {
                    Location::Document(source, _) => visit
                        .state
                        .page()
                        .and_then(|r| r.document.headings.get(i))
                        .map(|heading| Location::Document(source.clone(), heading.slug.clone())),
                    _ => None,
                };
                if let Some(target) = target {
                    self.navigate(target);
                }
            }
        }
    }

    fn use_background_output(&self) -> bool {
        cfg!(feature = "kitty")
    }

    fn render(&mut self, frame: &mut Frame) {
        #[cfg(feature = "kitty")]
        if let Some(reader) = self.screens.current_state_mut().page_mut() {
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
        let title = self.screens.router().title(&self.library);
        let subtitle = match self.screens.current().route() {
            Location::Library => format!("{} documents", self.library.entries.len()),
            Location::Document(s, _) => s.label(),
        };
        let theme = self.theme();
        let header = [
            if theme.interface_style() == InterfaceStyle::Classic {
                theme.line(format!("myread / {title}"), Role::Strong)
            } else {
                theme.app_heading(frame.area().width, "myread", &title, "")
            },
            theme.line(subtitle, Role::Muted),
        ];
        self.draw_screen(frame, &header, Self::footer);
    }
    #[cfg(feature = "kitty")]
    fn wake_at(&self) -> Option<Instant> {
        let page = self.screens.current().state.page();
        let next = page
            .filter(|_| self.motion_visible())
            .and_then(|r| r.pictures.wake_at());
        let pending = self.loading.is_none()
            && page.is_some_and(|r| {
                r.pictures.pending().is_some()
                    || (self.motion_visible() && r.pictures.has_request())
            });
        pending
            .then(Instant::now)
            .into_iter()
            .chain(next)
            .chain(self.next_frame())
            .min()
    }

    #[cfg(feature = "kitty")]
    fn report_terminal_focus(&self) -> bool {
        self.ui.runtime.session().graphics().is_available()
    }

    #[cfg(feature = "kitty")]
    fn on_terminal_focus(&mut self, focused: bool) -> bool {
        self.backgrounded = !focused;
        focused
    }

    fn on_tick(&mut self, _now: Instant) -> bool {
        let changed = self.poll_document();
        #[cfg(feature = "kitty")]
        let changed =
            self.poll_pictures() || self.next_frame().is_some_and(|at| _now >= at) || changed;
        #[cfg(feature = "kitty")]
        if self.motion_visible()
            && let Some(reader) = self.screens.current_state_mut().page_mut()
        {
            return reader.pictures.tick(_now).unwrap_or_else(|e| {
                self.set_error(Some(e));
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
        self.screens
            .current()
            .state
            .page()
            .and_then(|r| r.book.as_ref())
            .and_then(|b| b.next_frame())
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    #[cfg(feature = "kitty")]
    if args
        .peek()
        .is_some_and(|arg| arg == myr_app_picture::HELPER)
    {
        myr_app_picture::run_helper();
    }
    if ConfigArgs::tools(&mut args, "myread", config::definition)? {
        return Ok(());
    }
    let mut path = None;
    let mut demo = false;
    let mut arcane = false;
    let mut config = ConfigArgs::new("myread");
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str() {
            Some("--demo") => demo = true,
            Some("--arcane") => arcane = true,
            Some("--help" | "-h") => {
                println!(
                    "myread [PATH | --demo] [--arcane] [--config PATH | --no-config]\n\
                     --arcane · Start with the arcane theme in a Kitty-compatible terminal\n\
                     Read a local Markdown file or browse a directory. Run without a path for the demo.\n\
                     h/l previous/next page · n/N next/previous link, image or summary · Enter open\n\
                     Esc or Ctrl-o back · Ctrl-f forward · b library · c contents\n\
                     Shift+H/J/K/L switch panes · ? help · :navigationKeys · :theme · q quit\n\
                     Config: ~/.config/myread/ui.myr (or XDG_CONFIG_HOME/myread/ui.myr)"
                );
                println!("\n{}", ConfigArgs::tools_help(env!("CARGO_PKG_NAME")));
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

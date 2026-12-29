use super::*;
use myr::event::{Event, KeyCode, KeyEvent, KeyModifiers};
impl App {
    pub(super) fn ready(library: Library, initial: Option<Source>, path: Option<PathBuf>) -> Self {
        let mut app = Self::new(library, initial, path).unwrap();
        app.initialize().unwrap();
        app
    }
}

fn key(app: &mut App, code: KeyCode) {
    terminal::dispatch(app, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}
#[test]
fn validate_unvisited_reader_widgets_without_restricting_the_guide() {
    let definition = config::definition().unwrap();
    let resolve =
        |input| definition.resolve(&myr::layout::parse("custom.myr", input).unwrap().overrides);
    let error = resolve("screen reader [page documents]").unwrap_err();
    assert_eq!(error.source.name, "custom.myr");
    assert!(error.message.contains("documents"));
    assert!(resolve("screen reader [page guide]").is_ok());
}

#[test]
fn linked_visits_preserve_reading_state_and_failed_links_leave_it_intact() {
    let mut app = App::ready(
        Library::demo(),
        Some(Source::Demo("welcome.md".into())),
        None,
    );
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    let reader = app.screens.current_state_mut().page_mut().unwrap();
    reader.reflow(40, 8);
    reader.turn(true, 1);
    let position = reader.anchor;
    assert_eq!(app.controls().context().mode, Mode::Normal);
    app.follow("field-guide.md#on-the-ridge".into());
    assert_eq!(
        app.screens.current().state.page().unwrap().document.title,
        "The field guide"
    );
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    assert_eq!(app.controls().context().mode, Mode::Normal);
    let count = app.screens.history().count();
    app.follow("missing.md".into());
    assert!(app.ui.error().is_some());
    assert_eq!(app.screens.history().count(), count);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current().state.page().unwrap().anchor, position);
    assert_eq!(app.controls().context().mode, Mode::Normal);
    app.action(Action::Forward, 1);
    assert_eq!(
        app.screens.current().state.page().unwrap().document.title,
        "The field guide"
    );
}
#[test]
fn page_turns_and_escape_at_the_start_keep_the_opening_visit() {
    let mut app = App::ready(
        Library::demo(),
        Some(Source::Demo("welcome.md".into())),
        None,
    );
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    app.screens
        .current_state_mut()
        .page_mut()
        .unwrap()
        .reflow(40, 8);
    let opening = app.screens.current_id();
    for (code, index) in [
        (KeyCode::Char('l'), 1),
        (KeyCode::Char('h'), 0),
        (KeyCode::PageDown, 1),
        (KeyCode::PageUp, 0),
    ] {
        key(&mut app, code);
        assert_eq!(app.screens.current().state.page().unwrap().page, index);
        assert_eq!(app.controls().context().mode, Mode::Normal);
    }
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current_id(), opening);
    assert_eq!(app.screens.history().count(), 1);

    key(&mut app, KeyCode::Char('b'));
    assert_eq!(app.screens.current().route(), &Location::Library);
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.screens.current_id(), opening);
    assert!(app.screens.router().can_go_forward());
}

#[test]
fn invalid_second_visit_preserves_library_input_focus_and_publication() {
    use myr::{
        keys::{Binding, Key, Keymap},
        layout::{Options, PaneCatalog, WidgetSettings, parse},
    };
    let mut app = App::ready(Library::demo(), None, None);
    let library = app.screens.current_id();
    let book = Location::Document(Source::Demo("welcome.md".into()), String::new());
    app.navigate(book);
    app.change_visit(ScreenNavigation::Back);
    assert!(app.screens.router().can_go_forward());
    let theme = app.theme();
    let prefix = Action::Custom("libraryShortcut");
    app.screens.input.set_keymap(
        Keymap::new(vec![Binding::new(
            vec![Key::char('z'), Key::char('z')],
            prefix,
            "Library shortcut",
        )])
        .unwrap(),
    );
    let Body::Library(table) = &mut app.screens.current_state_mut().body else {
        panic!("Expected library")
    };
    table.session.picker.query.set("welcome");
    table.session.picker.refresh();
    let options = table.options();
    let selected = table.rows().current().cloned();
    key(&mut app, KeyCode::Char('z'));
    let focus = app.screens.focus.context();
    assert_eq!(app.screens.input.pending_label(), "z");

    let mut definition = config::definition().unwrap();
    let mut panes: Vec<_> = definition.panes.iter().cloned().collect();
    let page = panes.iter_mut().find(|pane| pane.id == PAGE).unwrap();
    page.widget = WidgetSettings::open(Options::default());
    definition.panes = PaneCatalog::new(panes).unwrap();
    let changes = parse(
        "candidate.myr",
        "app {theme:'paper', navigationKeys:'hl'}
         pane documents {filtering:false, sorting:false}
         screen library {title:'Changed'} [contents]",
    )
    .unwrap();
    let candidate = definition.resolve(&changes.overrides).unwrap();
    let error = app.apply_config(candidate).unwrap_err();
    assert!(error.contains("different Rust type"), "{error}");
    assert_eq!(app.screens.current_id(), library);
    assert!(app.screens.router().can_go_forward());
    assert_eq!(app.screens.focus.context(), focus);
    assert_ne!(app.screens.screen().title().value, "Changed");
    assert_eq!(app.theme(), theme);
    assert_eq!(app.ui.runtime.configuration().theme(theme.color), theme);
    assert_eq!(app.screens.input.pending_label(), "z");
    assert!(
        app.screens
            .input
            .active(focus, vec![])
            .unwrap()
            .bindings()
            .any(|binding| binding.action == prefix)
    );
    let Body::Library(table) = &app.screens.current().state.body else {
        panic!("Expected library")
    };
    assert_eq!(table.options(), options);
    assert_eq!(table.session.picker.query.value(), "welcome");
    assert_eq!(table.rows().current(), selected.as_ref());

    let valid = config::definition()
        .unwrap()
        .resolve(&changes.overrides)
        .unwrap();
    app.apply_config(valid).unwrap();
    assert_eq!(app.screens.current_id(), library);
    assert!(app.screens.router().can_go_forward());
    assert_eq!(app.screens.screen().title().value, "Changed");
    assert_eq!(
        app.theme().palette(),
        myr::theme::BuiltinTheme::Paper.palette()
    );
    let Body::Library(table) = &app.screens.current().state.body else {
        panic!("Expected library")
    };
    assert!(!table.options().filtering);
    assert!(!table.options().sorting);
}

#[test]
fn settings_reach_new_and_retained_visits_without_resetting_reading_position() {
    use myr::{layout, render::Surface};
    let mut app = App::ready(Library::demo(), None, None);
    let library_visit = app.screens.current_id();
    app.navigate(Location::Document(
        Source::Demo("welcome.md".into()),
        String::new(),
    ));
    let mut terminal = Surface::new(110, 32);
    terminal.draw(|frame| app.draw(frame));
    app.screens
        .current_state_mut()
        .page_mut()
        .unwrap()
        .turn(true, 1);
    let anchor = app.screens.current().state.page().unwrap().anchor;
    let current = app.screens.current_id();
    let definition = config::definition().unwrap();
    let document = layout::parse(
        "test",
        "pane page { maxWidth: 40 } pane documents { sorting: false }",
    )
    .unwrap();
    app.apply_config(definition.resolve(&document.overrides).unwrap())
        .unwrap();
    assert_eq!(app.screens.current_id(), current);
    assert_eq!(app.screens.current().state.page().unwrap().anchor, anchor);
    let Body::Library(table) = &app.screens.state_mut(library_visit).unwrap().body else {
        panic!("Expected library")
    };
    assert!(!table.options().sorting);
    terminal.draw(|frame| app.draw(frame));
    assert_eq!(
        app.screens
            .current()
            .state
            .page()
            .unwrap()
            .layout
            .as_ref()
            .unwrap()
            .width,
        40
    );
    app.navigate(Location::Document(
        Source::Demo("field-guide.md".into()),
        String::new(),
    ));
    terminal.draw(|frame| app.draw(frame));
    assert_eq!(
        app.screens
            .current()
            .state
            .page()
            .unwrap()
            .layout
            .as_ref()
            .unwrap()
            .width,
        40
    );
    app.action(Action::Back, 1);
    assert_eq!(app.screens.current().state.page().unwrap().anchor, anchor);
    terminal.draw(|frame| app.draw(frame));
    assert_eq!(
        app.screens
            .current()
            .state
            .page()
            .unwrap()
            .layout
            .as_ref()
            .unwrap()
            .width,
        40
    );
}

#[test]
fn yank_and_command_use_framework_defaults_without_changing_the_visit() {
    use myr::render::Surface;
    let mut app = App::ready(
        Library::demo(),
        Some(Source::Demo("welcome.md".into())),
        None,
    );
    let mut terminal = Surface::new(110, 32);
    terminal.draw(|f| terminal::draw(&mut app, f));
    assert_eq!(app.controls().context().mode, Mode::Normal);
    let visit = app.screens.current_id();
    let page = app.screens.current().state.page().unwrap().page;
    key(&mut app, KeyCode::Char('y'));
    let text = app
        .configuration()
        .unwrap()
        .input
        .clipboard()
        .take_copy()
        .unwrap();
    assert!(text.contains("A small library of journeys"));
    assert!(text.contains("Welcome to myread."));
    assert!(!text.contains(['┌', '┐', '│', '└', '┘']));
    key(&mut app, KeyCode::Char(':'));
    for c in "yank".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    assert!(
        app.configuration()
            .unwrap()
            .input
            .clipboard()
            .take_copy()
            .is_none()
    );
    key(&mut app, KeyCode::Enter);
    terminal.draw(|f| terminal::draw(&mut app, f));
    assert_eq!(
        app.configuration().unwrap().input.clipboard().take_copy(),
        Some(text)
    );
    assert_eq!(app.screens.current_id(), visit);
    assert_eq!(app.screens.current().state.page().unwrap().page, page);
    assert_eq!(app.controls().active(), PAGE);
    assert_eq!(app.controls().context().mode, Mode::Normal);
}

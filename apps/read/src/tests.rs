use super::*;
use myr::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
fn key(app: &mut App, code: KeyCode) {
    terminal::dispatch(app, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}
#[test]
fn linked_visits_preserve_reading_state_and_failed_links_leave_it_intact() {
    let mut app = App::new(
        Library::demo(),
        Some(Source::Demo("welcome.md".into())),
        None,
    )
    .unwrap();
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    let reader = app.router.current_mut().state.page_mut().unwrap();
    reader.reflow(40, 8);
    reader.turn(true, 1);
    let position = reader.anchor;
    app.screens.focus.set_mode(Mode::Normal);
    app.follow("field-guide.md#on-the-ridge".into());
    assert_eq!(
        app.router.current().state.page().unwrap().document.title,
        "The field guide"
    );
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    assert_eq!(app.context().mode, Mode::Pane);
    let count = app.router.history().count();
    app.follow("missing.md".into());
    assert!(app.error.is_some());
    assert_eq!(app.router.history().count(), count);
    app.action(Action::Back);
    assert_eq!(app.router.current().state.page().unwrap().anchor, position);
    assert_eq!(app.context().mode, Mode::Normal);
    app.action(Action::Forward);
    assert_eq!(
        app.router.current().state.page().unwrap().document.title,
        "The field guide"
    );
}
#[test]
fn page_turns_are_screen_actions_and_never_create_history() {
    let mut app = App::new(
        Library::demo(),
        Some(Source::Demo("welcome.md".into())),
        None,
    )
    .unwrap();
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    app.router
        .current_mut()
        .state
        .page_mut()
        .unwrap()
        .reflow(40, 8);
    key(&mut app, KeyCode::Char('l'));
    assert_eq!(app.router.current().state.page().unwrap().page, 1);
    assert_eq!(app.router.history().count(), 1);
    key(&mut app, KeyCode::Enter);
    let page = app.router.current().state.page().unwrap().page;
    key(&mut app, KeyCode::Char('l'));
    assert_eq!(app.router.current().state.page().unwrap().page, page);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current().route(), &Location::Library);
    terminal::dispatch(&mut app, Event::Resize(80, 24));
    assert_eq!(app.context().mode, Mode::Pane);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current().route(), &Location::Library);
}

#[test]
fn settings_reach_new_and_retained_visits_without_resetting_reading_position() {
    use myr::{
        layout,
        ratatui::{Terminal, backend::TestBackend},
    };
    let mut app = App::new(Library::demo(), None, None).unwrap();
    let library_visit = app.router.current_id();
    app.navigate(Location::Document(
        Source::Demo("welcome.md".into()),
        String::new(),
    ));
    let mut terminal = Terminal::new(TestBackend::new(110, 32)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    app.router
        .current_mut()
        .state
        .page_mut()
        .unwrap()
        .turn(true, 1);
    let anchor = app.router.current().state.page().unwrap().anchor;
    let current = app.router.current_id();
    let definition = config::definition().unwrap();
    let document = layout::parse(
        "test",
        "pane page { maxWidth: 40 } pane documents { sorting: false }",
    )
    .unwrap();
    app.apply_config(definition.resolve(&document.overrides).unwrap())
        .unwrap();
    assert_eq!(app.router.current_id(), current);
    assert_eq!(app.router.current().state.page().unwrap().anchor, anchor);
    let Body::Library(table) = &app.router.screen_mut(library_visit).unwrap().state.body else {
        panic!("Expected library")
    };
    assert!(!table.options().sorting);
    terminal.draw(|frame| app.draw(frame)).unwrap();
    assert_eq!(
        app.router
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
    terminal.draw(|frame| app.draw(frame)).unwrap();
    assert_eq!(
        app.router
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
    app.action(Action::Back);
    assert_eq!(app.router.current().state.page().unwrap().anchor, anchor);
    terminal.draw(|frame| app.draw(frame)).unwrap();
    assert_eq!(
        app.router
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
    use myr::ratatui::{Terminal, backend::TestBackend};
    let mut app = App::new(
        Library::demo(),
        Some(Source::Demo("welcome.md".into())),
        None,
    )
    .unwrap();
    let mut terminal = Terminal::new(TestBackend::new(110, 32)).unwrap();
    terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
    key(&mut app, KeyCode::Enter);
    terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
    let visit = app.router.current_id();
    let page = app.router.current().state.page().unwrap().page;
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
    terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
    assert_eq!(
        app.configuration().unwrap().input.clipboard().take_copy(),
        Some(text)
    );
    assert_eq!(app.router.current_id(), visit);
    assert_eq!(app.router.current().state.page().unwrap().page, page);
    assert_eq!(app.active(), PAGE);
    assert_eq!(app.context().mode, Mode::Normal);
}

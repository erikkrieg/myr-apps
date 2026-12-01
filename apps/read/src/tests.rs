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

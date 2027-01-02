use super::*;
use myr::{
    event::{KeyCode, KeyEvent, KeyModifiers, WidgetEvent},
    render::Surface,
};
fn ready(store: Store, path: Option<PathBuf>) -> App {
    let mut app = App::new(store, path).unwrap();
    app.initialize().unwrap();
    app
}
fn app() -> App {
    ready(Store::demo(), None)
}
fn draw(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Surface::new(width, height);
    terminal.draw(|f| app.draw(f));
    terminal.text()
}

fn press(app: &mut App, keys: impl IntoIterator<Item = KeyCode>) {
    for code in keys {
        let key = match code {
            KeyCode::BackTab => KeyEvent::new(code, KeyModifiers::SHIFT),
            _ => code.into(),
        };
        app.input(WidgetEvent::Key(key));
    }
}

#[test]
fn insert_flows_through_the_form_and_selects_the_saved_task() {
    use KeyCode::{BackTab, Char, Enter, Tab};
    let mut app = app();
    let list = draw(&mut app, 100, 38);
    assert!(list.contains("o insert"), "{list}");
    press(&mut app, [Char('o'), Char('t'), Char('d'), Tab, Char('j')]);
    assert!(draw(&mut app, 100, 38).contains("current todo → doing"));
    assert_eq!(app.widgets.editor.session.form.value(STATUS), Some("todo"));
    press(
        &mut app,
        [
            Tab,
            Char('j'),
            Tab,
            Char('p'),
            Tab,
            Char('a'),
            Enter,
            Char('b'),
            Tab,
        ],
    );
    assert!(app.widgets.editor.session.focus.is_focused(SAVE));
    assert_eq!(app.controls().context().mode, Mode::Insert);
    press(&mut app, [Char('s'), BackTab, Tab, Tab, BackTab]);
    assert_eq!(app.controls().context().mode, Mode::Insert);
    assert_eq!(app.store.tasks.len(), 6);
    press(&mut app, [Enter]);
    assert_eq!(app.active(), TASKS);
    let task = app.store.tasks.last().unwrap();
    assert_eq!(app.store.tasks.len(), 7);
    assert_eq!(task.title, "td");
    assert_eq!(task.status, "doing");
    assert_eq!(task.priority, "high");
    assert_eq!(task.project, "p");
    assert_eq!(task.notes, "a\nb");
    assert_eq!(app.widgets.tasks.content.rows().current(), Some(&task.id));
}

#[test]
fn review_stays_in_normal_and_save_requires_activation() {
    use KeyCode::{BackTab, Char, Enter, Esc, Tab};
    let mut app = app();
    draw(&mut app, 100, 38);
    press(
        &mut app,
        [
            Char('e'),
            Tab,
            BackTab,
            BackTab,
            BackTab,
            Char('t'),
            Char('d'),
        ],
    );
    assert_eq!(app.active(), EDITOR);
    assert_eq!(app.controls().context().mode, Mode::Normal);
    assert!(app.widgets.editor.session.focus.is_focused(NOTES));
    press(&mut app, [Char('i'), Char('z'), Esc]);
    let original = app.store.tasks.clone();
    app.focus_pane(TASKS);
    assert!(draw(&mut app, 100, 38).contains("e to resume editing"));
    press(&mut app, [Char('e')]);
    assert!(app.widgets.editor.session.focus.is_focused(NOTES));
    press(&mut app, [Char('s'), Char('i')]);
    assert!(app.widgets.editor.session.focus.is_focused(SAVE));
    assert_eq!(app.store.tasks, original);
    press(&mut app, [Enter]);
    assert_eq!(app.active(), TASKS);
    assert_ne!(app.store.tasks, original);
}

#[test]
fn form_commands_save_in_place_and_close_the_same_task() {
    use KeyCode::{Char, Enter};
    let mut app = app();
    draw(&mut app, 100, 38);
    let command = |app: &mut App, command: &str| {
        press(app, command.chars().map(Char));
        press(app, [Enter]);
    };
    command(&mut app, ":new");
    assert_eq!(app.controls().context().mode, Mode::Insert);
    press(&mut app, [Char('A'), Enter]);
    command(&mut app, ":w");
    assert_eq!(app.active(), EDITOR);
    assert_eq!(app.store.tasks.last().unwrap().title, "A");
    assert!(!app.dirty_draft());
    press(&mut app, [Char('i'), Char('B'), Enter]);
    command(&mut app, ":wq");
    assert_eq!(app.active(), TASKS);
    assert_eq!(app.store.tasks.len(), 7);
    assert_eq!(app.store.tasks.last().unwrap().title, "AB");
}

#[test]
fn an_invalid_new_title_gets_focus_until_corrected() {
    use KeyCode::{Char, Enter, Esc};
    let mut app = app();
    draw(&mut app, 80, 24);
    press(&mut app, [Char('n'), Esc, Char('s'), Enter, Char(' ')]);
    assert!(draw(&mut app, 80, 24).contains("Title must contain"));
    assert!(app.widgets.editor.session.focus.is_focused(TITLE));
    assert_eq!(app.controls().context().mode, Mode::Insert);
    press(&mut app, [Char('B')]);
    assert!(!draw(&mut app, 80, 24).contains("Title must contain"));
}

#[test]
fn short_forms_keep_the_active_input_and_submit_visible() {
    let mut app = app();
    draw(&mut app, 100, 38);
    press(&mut app, [KeyCode::Char('o')]);
    app.input(WidgetEvent::Paste("Pack lunch".into()));
    for (width, height) in [(40, 14), (30, 12), (80, 24)] {
        let screen = draw(&mut app, width, height);
        assert!(screen.contains("Pack lunch"), "{screen}");
        assert!(screen.contains("save changes"), "{screen}");
    }
}

#[test]
fn changing_interface_style_keeps_the_draft_and_storage_hint() {
    use KeyCode::{Char, Enter, Esc};
    let mut app = app();
    draw(&mut app, 120, 32);
    press(&mut app, [Char('o')]);
    app.input(WidgetEvent::Paste("Book a ferry".into()));
    press(&mut app, [Esc]);
    press(&mut app, ":style commander".chars().map(Char));
    press(&mut app, [Enter]);
    let output = draw(&mut app, 120, 32);
    let heading = output.lines().next().unwrap();
    assert!(
        heading.contains("MYR TODO") && heading.contains("Demo") && heading.contains("tasks"),
        "{output}"
    );
    assert_eq!(app.active(), EDITOR);
    assert_eq!(
        app.widgets.editor.session.form.value(TITLE),
        Some("Book a ferry")
    );
}

#[test]
fn graphics_command_switches_buttons_without_losing_the_draft() {
    let mut app = app();
    let initial = app.ui.runtime.session().graphics();
    draw(&mut app, 100, 38);
    press(&mut app, [KeyCode::Char('o')]);
    app.input(WidgetEvent::Paste("Ferry".into()));
    app.input(WidgetEvent::Key(KeyEvent::new(
        KeyCode::Char('g'),
        KeyModifiers::CONTROL,
    )));
    assert_eq!(app.ui.runtime.session().graphics(), initial);
    assert_eq!(app.controls().context().mode, Mode::Insert);
    if initial.is_available() {
        press(&mut app, [KeyCode::Esc]);
        press(&mut app, ":graphics".chars().map(KeyCode::Char));
        assert_eq!(app.active(), COMMANDS);
        press(&mut app, [KeyCode::Enter]);
        assert_ne!(
            app.ui.runtime.session().graphics().is_enabled(),
            initial.is_enabled()
        );
    }
    assert_eq!(app.active(), EDITOR);
    assert_eq!(app.widgets.editor.session.form.value(TITLE), Some("Ferry"));
}

#[test]
fn removing_the_unsaved_prompt_rejects_the_layout() {
    let definition = config::definition().unwrap();
    for input in [
        "screen tasks {floating:['editor','help','commands']} [tasks]",
        "pane unsaved {focusable:false}",
    ] {
        let doc = myr::layout::parse("custom.myr", input).unwrap();
        let error = definition.resolve(&doc.overrides).unwrap_err();
        assert_eq!(error.source.name, "custom.myr");
        assert!(error.message.contains("unsaved"));
    }
}

#[test]
fn task_selection_and_marks_survive_a_too_small_screen() {
    let mut app = app();
    let rows = app.widgets.tasks.content.rows_mut();
    rows.select(&2);
    rows.mark(2);
    assert!(draw(&mut app, 80, 24).contains("1 marked (0 hidden)"));
    for (width, height) in [(21, 9), (22, 8)] {
        let screen = draw(&mut app, width, height);
        assert!(screen.contains("Need 22×9"), "{screen}");
    }
    let minimum = draw(&mut app, 22, 9);
    assert!(
        minimum.lines().nth(2).unwrap().contains("tasks") && !minimum.contains("Need"),
        "{minimum}"
    );
    let restored = draw(&mut app, 80, 24);
    assert!(restored.contains("1 marked (0 hidden)"), "{restored}");
    assert_eq!(app.active(), TASKS);
    assert_eq!(app.detail_id, Some(2));
}

#[test]
fn details_shortcuts_fit_at_eighty_columns() {
    let mut app = app();
    draw(&mut app, 80, 24);
    app.input(WidgetEvent::Key(KeyCode::Char('d').into()));
    let details = draw(&mut app, 80, 24);
    assert!(
        details.contains("/ find · ? backward · n next · N previous"),
        "{details}"
    );
    assert!(details.contains("y copy · t tasks"), "{details}");
}

#[test]
fn new_detail_views_keep_the_reloaded_wrapping_setting() {
    let mut app = app();
    let id = app.store.tasks[0].id;
    app.store.tasks[0].notes = "sketch ".repeat(50);
    app.widgets.tasks.content.rows_mut().select(&id);
    draw(&mut app, 120, 40);
    let wrapped = app.widgets.details.scroll.metrics().total;
    let settings = myr::layout::parse("ui.myr", "pane details {wrap: false}").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&settings.overrides)
            .unwrap(),
    )
    .unwrap();
    for width in [120, 100] {
        draw(&mut app, width, 40);
        assert!(app.widgets.details.scroll.metrics().total < wrapped);
        assert_eq!(app.detail_id, Some(id));
    }
}

#[test]
fn details_search_keeps_task_shortcuts_and_selection_independent() {
    let mut app = app();
    let id = app.store.tasks[0].id;
    app.store.tasks[0].notes = "First sketch\nSecond sketch".into();
    app.widgets.tasks.content.rows_mut().select(&id);
    draw(&mut app, 120, 40);
    let key = |app: &mut App, code: KeyCode| {
        app.input(WidgetEvent::Key(code.into()));
    };
    key(&mut app, KeyCode::Char('/'));
    app.input(WidgetEvent::Paste("sketch".into()));
    let filter = draw(&mut app, 120, 40);
    assert!(filter.contains("└ / sketch"), "{filter}");
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 120, 40);
    assert_eq!(app.detail_id, Some(id));
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('/'));
    app.input(WidgetEvent::Paste("sketch".into()));
    let live = draw(&mut app, 120, 40);
    assert!(
        live.lines()
            .any(|row| row.contains("└ / Filter") && row.contains("└ /sketch [1/2]"))
            && live.contains("SEARCH · Enter keep search · Esc cancel"),
        "{live}"
    );
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('n'));
    assert!(draw(&mut app, 120, 40).contains("[2/2]"));
    assert_eq!(app.detail_id, Some(id));
    key(&mut app, KeyCode::Char('t'));
    key(&mut app, KeyCode::Char('j'));
    assert!(!draw(&mut app, 120, 40).contains("/sketch"));
    assert_ne!(app.detail_id, Some(id));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.active(), EDITOR);
}

#[test]
fn batch_draft_captures_ids_and_only_applies_changed_fields() {
    let mut app = app();
    draw(&mut app, 120, 40);
    app.widgets.tasks.content.rows_mut().mark(1);
    app.widgets.tasks.content.rows_mut().mark(2);
    let before = app.store.tasks.clone();
    app.action(Action::Custom("editTasks"), 1);
    assert_eq!(app.widgets.editor.targets, vec![1, 2]);
    assert_eq!(app.widgets.editor.session.form.value(STATUS), None);
    assert!(draw(&mut app, 120, 40).contains("Mixed values"));
    app.widgets.tasks.content.rows_mut().select(&6);
    app.widgets
        .editor
        .session
        .form
        .set_value(PROJECT, "")
        .unwrap();
    assert!(app.save(true));
    for (task, old) in app.store.tasks.iter().zip(before) {
        assert_eq!(task.title, old.title);
        assert_eq!(task.status, old.status);
        assert_eq!(task.priority, old.priority);
        if [1, 2].contains(&task.id) {
            assert_eq!(task.project, "");
        } else {
            assert_eq!(task, &old);
        }
    }
    assert_eq!(app.widgets.tasks.content.rows().marked().len(), 2);
}
#[test]
fn new_save_again_does_not_duplicate_and_failed_validation_keeps_draft() {
    let mut app = app();
    draw(&mut app, 80, 24);
    app.action(Action::Custom("newTask"), 1);
    assert!(!app.save(false));
    assert_eq!(app.store.tasks.len(), 6);
    app.widgets
        .editor
        .session
        .form
        .set_value(TITLE, "A new task")
        .unwrap();
    assert!(app.save(false));
    assert_eq!(app.store.tasks.len(), 7);
    let created = app.store.tasks.last().unwrap();
    assert_eq!(
        (
            created.status.as_str(),
            created.priority.as_str(),
            created.project.as_str(),
            created.notes.as_str()
        ),
        ("todo", "normal", "", "")
    );
    app.widgets
        .editor
        .session
        .form
        .set_value(TITLE, "Revised title")
        .unwrap();
    assert!(app.save(true));
    assert_eq!(app.store.tasks.len(), 7);
    assert_eq!(app.store.tasks.last().unwrap().title, "Revised title");
}
#[test]
fn unsaved_quit_cancel_and_discard_preserve_saved_records() {
    let mut app = app();
    draw(&mut app, 100, 30);
    app.request(Intent::Edit(vec![1]));
    let before = app.store.tasks.clone();
    app.widgets
        .editor
        .session
        .form
        .set_value(TITLE, "Draft")
        .unwrap();
    app.action(Action::Custom("quit"), 1);
    assert_eq!(app.active(), UNSAVED);
    assert!(!app.finished());
    app.input(WidgetEvent::Key(KeyCode::Char('?').into()));
    assert_eq!(app.active(), HELP);
    app.input(WidgetEvent::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), UNSAVED);
    assert!(app.widgets.unsaved.is_pending());
    app.input(WidgetEvent::Key(KeyCode::Esc.into()));
    assert_eq!(app.active(), EDITOR);
    app.action(Action::Custom("quit"), 1);
    app.input(WidgetEvent::Key(KeyCode::Char('j').into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert!(app.finished());
    assert_eq!(app.store.tasks, before);
}
#[test]
fn cancelling_a_draft_prompt_preserves_the_editor_and_its_original_row() {
    for origin in [TASKS, DETAILS] {
        let mut app = app();
        app.widgets.tasks.content.rows_mut().select(&2);
        draw(&mut app, 120, 35);
        app.focus_pane(origin);
        app.request(Intent::Edit(vec![2]));
        app.widgets
            .editor
            .session
            .form
            .set_value(TITLE, "Keep this")
            .unwrap();
        app.request(Intent::Close);
        assert_eq!(app.active(), UNSAVED);
        draw(&mut app, 50, 22);
        app.input(WidgetEvent::Key(KeyCode::Esc.into()));
        assert_eq!(app.active(), EDITOR);
        assert!(app.dirty_draft());
        app.request(Intent::Close);
        app.input(WidgetEvent::Key(KeyCode::Char('j').into()));
        app.input(WidgetEvent::Key(KeyCode::Enter.into()));
        assert_eq!(app.active(), origin);
        assert_eq!(app.widgets.tasks.content.rows().current(), Some(&2));
    }
}

#[test]
fn partial_force_quit_preserves_the_draft_until_the_name_is_completed() {
    let mut app = app();
    draw(&mut app, 100, 30);
    app.request(Intent::Edit(vec![1]));
    let before = app.store.tasks.clone();
    app.widgets
        .editor
        .session
        .form
        .set_value(TITLE, "Draft")
        .unwrap();
    app.request(Intent::Quit);
    app.input(WidgetEvent::Key(KeyCode::Char(':').into()));
    draw(&mut app, 100, 30);
    app.input(WidgetEvent::Paste("force".into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert!(!app.finished());
    assert!(app.dirty_draft());
    assert!(app.widgets.unsaved.is_pending());
    app.input(WidgetEvent::Key(KeyCode::Tab.into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert!(app.finished());
    assert_eq!(app.store.tasks, before);
}

#[test]
fn fresh_confirmation_saves_after_escape_and_after_discard() {
    use myr::event::KeyCode::{Char, Enter, Esc};
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tasks.json");
    let config = folder.path().join("ui.myr");
    std::fs::write(&config, "app {navigationKeys:'hl'}").unwrap();
    let mut store = Store::load(path.clone()).unwrap();
    store
        .save(&[], &Patch::from([("title".into(), "Original".into())]))
        .unwrap();
    let original = std::fs::read(&path).unwrap();
    let mut app = ready(store, Some(config));
    draw(&mut app, 120, 40);
    let press = |app: &mut App, key: myr::event::KeyCode| {
        app.input(WidgetEvent::Key(key.into()));
        draw(app, 120, 40);
    };
    for (title, leave) in [("Discard me", Esc), ("Keep me", Char('q'))] {
        press(&mut app, Enter);
        assert_eq!(app.active(), EDITOR);
        app.widgets
            .editor
            .session
            .form
            .set_value(TITLE, title)
            .unwrap();
        press(&mut app, leave);
        assert_eq!(app.active(), UNSAVED);
        if leave == Esc {
            press(&mut app, Char('j'));
            press(&mut app, Enter);
            assert_eq!(app.active(), TASKS);
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
    }
    press(&mut app, Char('j'));
    press(&mut app, Esc);
    assert_eq!(app.active(), EDITOR);
    assert!(app.widgets.editor.session.is_dirty());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    press(&mut app, Char('q'));
    press(&mut app, Enter);
    assert!(app.finished());
    drop(app);
    let saved = Store::load(path).unwrap();
    assert_eq!(saved.tasks.len(), 1);
    assert_eq!(saved.tasks[0].title, "Keep me");
}
#[test]
fn inactive_dialogs_refuse_direct_and_host_focus_and_stale_decisions() {
    let mut app = app();
    draw(&mut app, 120, 40);
    app.focus_pane(DETAILS);
    let before = app.store.tasks.clone();
    for id in [UNSAVED, EDITOR] {
        app.action(Action::FocusPane(id), 1);
        app.focus_pane(id);
        assert_eq!(app.active(), DETAILS);
        let layout = app.screens.screen().layout().clone();
        app.ui
            .host
            .open(id, &layout, app.ui.size(), &mut app.screens.focus);
        let text = draw(&mut app, 120, 40);
        assert!(!text.contains("Save this task draft"));
        assert_eq!(app.active(), DETAILS);
    }
    app.request(Intent::Edit(vec![1]));
    app.widgets
        .editor
        .session
        .form
        .set_value(TITLE, "Draft")
        .unwrap();
    app.action(Action::FocusPane(UNSAVED), 1);
    assert_eq!(app.active(), EDITOR);
    app.request(Intent::Quit);
    app.input(WidgetEvent::Key(KeyCode::Esc.into()));
    for choice in [
        UnsavedDecision::Save(Intent::Quit),
        UnsavedDecision::Discard(Intent::Quit),
        UnsavedDecision::Cancel,
    ] {
        app.message(Message::Decide(choice));
        assert_eq!(app.active(), EDITOR);
        assert!(app.widgets.editor.session.is_dirty());
        assert!(!app.finished());
        assert_eq!(app.store.tasks, before);
    }
    app.request(Intent::Close);
    app.input(WidgetEvent::Key(KeyCode::Char('j').into()));
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert_eq!(app.active(), DETAILS);
    app.message(Message::Decide(UnsavedDecision::Cancel));
    assert_eq!(app.active(), DETAILS);
    assert!(!app.widgets.editor.active);
}
#[test]
fn configuration_reload_preserves_draft_and_selection() {
    let mut app = app();
    draw(&mut app, 120, 40);
    app.request(Intent::Edit(vec![1, 2]));
    app.widgets
        .editor
        .session
        .form
        .set_value(PROJECT, "Draft project")
        .unwrap();
    app.apply_config(app.ui.runtime.configuration().clone())
        .unwrap();
    assert_eq!(
        app.widgets.editor.session.form.value(PROJECT),
        Some("Draft project")
    );
    for (width, height) in [(120, 40), (80, 24), (60, 20)] {
        let text = draw(&mut app, width, height);
        assert!(text.contains("2 tasks selected"));
        assert!(text.contains("save changes"));
    }
}

#[test]
fn edit_follows_the_selection_even_while_commands_is_open() {
    let mut app = app();
    draw(&mut app, 120, 40);
    let edit = Action::Custom("editTasks");
    assert!(app.current_actions().hint_key(edit).is_some());
    app.focus_pane(COMMANDS);
    app.input(WidgetEvent::Paste("edit".into()));
    app.widgets
        .tasks
        .content
        .rows_mut()
        .set_visible(vec![])
        .unwrap();
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert_eq!(app.active(), TASKS);
    assert!(!app.widgets.editor.active);
    let actions = app.current_actions();
    for action in [Action::Accept, Action::Toggle, Action::Visual, edit] {
        assert!(actions.hint_key(action).is_none());
    }
    app.widgets.tasks.content.rows_mut().mark(1);
    assert!(app.current_actions().hint_key(edit).is_some());
    app.input(WidgetEvent::Key(KeyCode::Char('e').into()));
    assert_eq!(app.active(), EDITOR);
    assert_eq!(app.widgets.editor.targets, [1]);
}

#[test]
fn visual_selection_can_open_batch_editor_and_form_commands_win() {
    let mut app = app();
    draw(&mut app, 120, 40);
    for key in ['V', 'j', 'e'] {
        app.input(WidgetEvent::Key(myr::event::KeyCode::Char(key).into()));
    }
    assert_eq!(app.active(), EDITOR);
    assert_eq!(app.widgets.editor.targets.len(), 2);
    assert!(!app.widgets.tasks.content.rows().is_visual());
    app.input(WidgetEvent::Action(Action::Commands, 1));
    assert_eq!(app.active(), COMMANDS);
    app.input(WidgetEvent::Paste("edit".into()));
    let picker = draw(&mut app, 120, 40);
    assert!(picker.contains("Edit form as JSON"), "{picker}");
    assert!(!picker.contains("Edit selected tasks"));
    app.input(WidgetEvent::Action(Action::Escape, 1));
    assert_eq!(app.active(), EDITOR);
    assert_eq!(app.widgets.editor.targets.len(), 2);
    assert_eq!(app.controls().context().mode, myr::focus::Mode::Normal);
    let actions = app.current_actions();
    assert!(actions.entries.iter().any(|a| a.action == form::EDIT));
}

#[test]
#[cfg(unix)]
fn invalid_editor_draft_prevents_quit_or_saving_old_values() {
    use myr::Widget;
    use std::os::unix::process::ExitStatusExt;
    let mut app = app();
    draw(&mut app, 100, 30);
    app.request(Intent::Edit(vec![1]));
    let before = app.store.tasks.clone();
    app.widgets.editor.session.edit_with("unused-test-editor");
    let request = app.widgets.editor.session.take_editor_request().unwrap();
    let path = PathBuf::from(request.command.get_args().last().unwrap());
    assert!(!app.save(false));
    assert_eq!(app.store.tasks, before);
    std::fs::write(&path, "not json").unwrap();
    app.widgets
        .editor
        .session
        .editor_finished(Ok(std::process::ExitStatus::from_raw(0)));
    assert!(!app.widgets.editor.session.form.is_dirty());
    assert!(app.widgets.editor.session.is_dirty());
    for action in [Action::Save, Action::SaveClose, form::SUBMIT] {
        app.message(Message::Editor(action));
        assert_eq!(app.active(), EDITOR);
        assert_eq!(app.store.tasks, before);
    }
    app.action(Action::Custom("quit"), 1);
    assert_eq!(app.active(), UNSAVED);
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert!(!app.finished());
    assert_eq!(app.active(), EDITOR);
    assert_eq!(app.store.tasks, before);
    app.widgets.editor.session.action(form::DISCARD_EDIT, 1);
    assert!(!app.widgets.editor.session.is_dirty());
    app.action(Action::Custom("quit"), 1);
    assert!(app.finished());
}

#[test]
fn details_preserve_description_lines_and_whitespace() {
    let mut app = app();
    app.store.tasks[0].notes = "\nFirst paragraph\n\n  Second paragraph\n\n".into();
    let lines = detail_lines(Some(&app.store.tasks[0]), app.theme());
    assert_eq!(
        lines
            .iter()
            .skip(5)
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["", "First paragraph", "", "  Second paragraph", "", ""]
    );
    app.widgets
        .tasks
        .content
        .rows_mut()
        .select(&app.store.tasks[0].id);
    let rendered = draw(&mut app, 120, 40);
    let rows: Vec<_> = rendered.lines().collect();
    let first = rows
        .iter()
        .position(|r| r.contains("First paragraph"))
        .unwrap();
    let second = rows
        .iter()
        .position(|r| r.contains("Second paragraph"))
        .unwrap();
    assert_eq!(second, first + 2);
    assert_eq!(
        rows[second].find("Second paragraph"),
        rows[first].find("First paragraph").map(|x| x + 2)
    );

    app.store.tasks[0].notes.clear();
    assert_eq!(
        detail_lines(Some(&app.store.tasks[0]), app.theme())[5].to_string(),
        "No notes"
    );
    app.store.tasks[0].notes = "\n\n".into();
    assert_eq!(
        detail_lines(Some(&app.store.tasks[0]), app.theme()).len(),
        8
    );
}

#[test]
fn failed_save_keeps_the_prepared_draft_dirty_for_retry() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tasks.json");
    let mut app = ready(Store::load(path.clone()).unwrap(), None);
    draw(&mut app, 100, 30);
    app.request(Intent::New);
    app.widgets
        .editor
        .session
        .form
        .set_value(TITLE, "Retry task")
        .unwrap();
    app.widgets
        .editor
        .session
        .form
        .set_value(NOTES, "First\n\nSecond")
        .unwrap();
    std::fs::write(&path, "external change").unwrap();
    assert!(!app.save(true));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external change");
    assert!(app.store.tasks.is_empty());
    assert_eq!(app.active(), EDITOR);
    assert!(app.widgets.editor.session.is_dirty());
    assert_eq!(
        app.widgets.editor.session.form.value(NOTES),
        Some("First\n\nSecond")
    );
    std::fs::remove_file(&path).unwrap();
    assert!(app.save(false));
    assert!(!app.widgets.editor.session.is_dirty());
    assert!(app.save(true));
    assert_eq!(app.store.tasks.len(), 1);
    drop(app);
    let store = Store::load(path).unwrap();
    assert_eq!(store.tasks[0].title, "Retry task");
    assert_eq!(store.tasks[0].notes, "First\n\nSecond");
}

fn shared_tasks() -> (tempfile::TempDir, App, Store) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tasks.json");
    let mut other = Store::load(path.clone()).unwrap();
    for title in ["First", "Second"] {
        other
            .save(&[], &Patch::from([("title".into(), title.into())]))
            .unwrap();
    }
    let mut app = ready(Store::load(path).unwrap(), None);
    draw(&mut app, 120, 40);
    (folder, app, other)
}

#[test]
fn a_remote_reorder_waits_until_the_visual_range_is_committed() {
    let (_folder, mut app, mut other) = shared_tasks();
    other
        .save(&[], &Patch::from([("title".into(), "Third".into())]))
        .unwrap();
    assert!(app.on_tick(app.next_refresh));
    let rows = app.widgets.tasks.content.rows_mut();
    rows.begin_visual();
    rows.select(&2);
    assert_eq!(rows.action_targets(), [1, 2]);
    other
        .save(&[1], &Patch::from([("title".into(), "Z".into())]))
        .unwrap();
    assert!(!app.on_tick(app.next_refresh));
    app.action(Action::Custom("editTasks"), 1);
    assert!(app.on_tick(app.next_refresh));
    assert_eq!(app.store.tasks[0].title, "Z");
    assert_eq!(app.widgets.editor.targets, [1, 2]);
    assert_eq!(app.widgets.tasks.content.rows().action_targets(), [1, 2]);
}

#[test]
fn leaving_insert_or_resetting_a_draft_applies_the_deferred_revision() {
    for dirty in [false, true] {
        let (_folder, mut app, mut other) = shared_tasks();
        app.request(Intent::Edit(vec![1]));
        if dirty {
            app.widgets
                .editor
                .session
                .form
                .set_value(TITLE, "Draft")
                .unwrap();
        } else {
            app.input(WidgetEvent::Key(KeyCode::Char('i').into()));
        }
        other
            .save(&[1], &Patch::from([("title".into(), "Revised".into())]))
            .unwrap();
        let now = app.next_refresh;
        assert!(app.on_tick(now));
        assert_eq!(
            app.widgets.editor.session.form.value(TITLE),
            Some(if dirty { "Draft" } else { "First" })
        );
        if dirty {
            assert!(!app.save(false));
            assert!(app.widgets.editor.session.form.reset_field(TITLE));
        } else {
            app.input(WidgetEvent::Key(KeyCode::Esc.into()));
        }
        assert!(app.on_tick(now));
        assert_eq!(
            app.widgets.editor.session.form.value(TITLE),
            Some("Revised")
        );
        assert!(app.widgets.editor.error.is_none());
        assert!(!app.dirty_draft());
        assert!(!app.on_tick(app.next_refresh));
    }
}

#[test]
fn refresh_follows_ids_and_preserves_a_draft_on_an_unrelated_edit() {
    let (_folder, mut app, mut other) = shared_tasks();
    let rows = app.widgets.tasks.content.rows_mut();
    rows.select(&2);
    rows.mark(1);
    app.request(Intent::Edit(vec![2]));
    other
        .save(&[2], &Patch::from([("title".into(), "Ahead".into())]))
        .unwrap();
    assert!(app.on_tick(app.next_refresh));
    let rows = app.widgets.tasks.content.rows();
    assert_eq!(rows.current(), Some(&2));
    assert!(rows.marked().contains(&1));
    assert_eq!(app.widgets.editor.session.form.value(TITLE), Some("Ahead"));
    assert!(!app.dirty_draft());
    app.widgets
        .editor
        .session
        .form
        .set_value(NOTES, "Draft")
        .unwrap();
    other
        .save(&[1], &Patch::from([("priority".into(), "high".into())]))
        .unwrap();
    assert!(app.on_tick(app.next_refresh));
    assert_eq!(app.store.tasks[0].priority, "high");
    assert!(app.dirty_draft());
    assert!(app.save(false));
    app.widgets
        .editor
        .session
        .form
        .set_value(NOTES, "Revised")
        .unwrap();
    assert!(app.save(true));
    assert!(other.refresh().unwrap());
    assert_eq!(other.tasks[0].priority, "high");
    assert_eq!(other.tasks[1].notes, "Revised");
}

#[test]
fn refresh_during_confirmation_never_rebases_a_dirty_batch() {
    let (_folder, mut app, mut other) = shared_tasks();
    app.request(Intent::Edit(vec![1, 2]));
    app.widgets
        .editor
        .session
        .form
        .set_value(PROJECT, "Draft")
        .unwrap();
    app.request(Intent::Quit);
    other
        .save(&[2], &Patch::from([("notes".into(), "Changed".into())]))
        .unwrap();
    assert!(app.on_tick(app.next_refresh));
    assert_eq!(app.active(), UNSAVED);
    app.input(WidgetEvent::Key(KeyCode::Enter.into()));
    assert!(!app.finished());
    assert_eq!(app.active(), EDITOR);
    assert!(app.dirty_draft());
    assert_eq!(
        app.widgets.editor.session.form.value(PROJECT),
        Some("Draft")
    );
    assert_eq!(app.widgets.editor.error.as_deref(), Some(TASK_CONFLICT));
    assert!(!app.save(true));
    assert!(!other.refresh().unwrap());
    assert_eq!(app.store.tasks, other.tasks);
}

#[test]
fn refresh_reports_bad_data_until_the_file_recovers() {
    let (folder, mut app, other) = shared_tasks();
    let path = folder.path().join("tasks.json");
    let valid = std::fs::read(&path).unwrap();
    std::fs::write(&path, "broken").unwrap();
    assert!(app.on_tick(app.next_refresh));
    assert!(draw(&mut app, 100, 30).contains("Cannot read tasks"));
    assert_eq!(app.store.tasks, other.tasks);
    assert!(!app.on_tick(app.next_refresh));
    std::fs::write(&path, valid).unwrap();
    assert!(app.on_tick(app.next_refresh));
    assert!(!draw(&mut app, 100, 30).contains("Cannot read tasks"));
}

#[test]
fn intervening_writer_wins_first_and_existing_saves_and_draft_can_retry() {
    use std::fs;
    for existing in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        if existing {
            store
                .save(&[], &Patch::from([("title".into(), "Original".into())]))
                .unwrap();
        }
        let before = store.tasks.clone();
        let mut app = ready(store, None);
        draw(&mut app, 120, 40);
        app.request(if existing {
            Intent::Edit(vec![1])
        } else {
            Intent::New
        });
        app.widgets
            .editor
            .session
            .form
            .set_value(TITLE, "Draft")
            .unwrap();
        app.store.before_commit = Some(|path| {
            if path.exists() {
                fs::copy(path, path.with_extension("original")).unwrap();
            }
            fs::write(path, b"independent edit\n").unwrap();
        });
        app.request(Intent::Quit);
        app.input(WidgetEvent::Key(KeyCode::Enter.into()));
        assert!(!app.finished());
        assert!(!app.widgets.unsaved.is_pending());
        assert_eq!(app.active(), EDITOR);
        assert!(app.widgets.editor.session.is_dirty());
        assert_eq!(app.widgets.editor.session.form.value(TITLE), Some("Draft"));
        assert_eq!(app.store.tasks, before);
        assert_eq!(fs::read(&path).unwrap(), b"independent edit\n");
        if existing {
            fs::write(&path, fs::read(path.with_extension("original")).unwrap()).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        assert!(app.save(true));
        drop(app);
        let saved = Store::load(path).unwrap();
        assert_eq!(saved.tasks.len(), 1);
        assert_eq!(saved.tasks[0].title, "Draft");
    }
}

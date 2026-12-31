use myr::{
    Widget,
    button::Button,
    event::{KeyCode, KeyEventKind, KeyModifiers},
    focus::{Mode, PaneId},
    form::{self, Field, Form, FormSession},
    keys::Action,
    widget::{Event, Outcome},
};
use std::{collections::BTreeSet, time::Instant};

const SUBMIT: PaneId = PaneId("submit");
const CANCEL: PaneId = PaneId("cancel");

pub fn dialog(fields: Vec<Field>, label: &str) -> FormSession {
    let form = Form::new(fields)
        .unwrap()
        .with_submit(Button::new(SUBMIT, label, 's').unwrap().focus_on_shortcut())
        .unwrap()
        .with_cancel(CANCEL)
        .unwrap();
    FormSession::new(form, SUBMIT, 's').unwrap()
}

pub type InvalidField = (PaneId, &'static str);

pub struct SettingsForm {
    pub session: FormSession,
    rejected: BTreeSet<PaneId>,
}

impl SettingsForm {
    pub fn new(fields: Vec<Field>, label: &str) -> Self {
        Self {
            session: dialog(fields, label).with_host_commands(),
            rejected: BTreeSet::new(),
        }
    }

    pub fn value(&self, id: PaneId) -> Result<&str, InvalidField> {
        if self.rejected.contains(&id) {
            return Err((id, "Paste one value at a time"));
        }
        Ok(self.session.form.value(id).expect("visible setting"))
    }

    pub fn feedback(&self, (id, message): InvalidField) -> Option<&'static str> {
        let editing = self.session.mode() == Mode::Insert && self.session.focus.is_focused(id);
        (!editing || self.rejected.contains(&id)).then_some(message)
    }

    pub fn submit<T>(&mut self, draft: Result<T, InvalidField>) -> Outcome<T> {
        match draft {
            Ok(value) => Outcome::Message(value),
            Err((id, _)) => {
                self.session.focus.focus(id);
                Outcome::Handled
            }
        }
    }

    pub fn reset(&mut self, values: &[(PaneId, &str)]) {
        for &(id, value) in values {
            self.session.form.set_value(id, value).unwrap();
        }
        self.rejected.clear();
    }

    // Accept digits and pastes directly in Normal. After a rejected paste,
    // keep the old value visible but don't silently submit it.
    pub fn event(&mut self, mut event: Event, now: Instant, allow_auto: bool) -> Outcome<Action> {
        let session = &mut self.session;
        let id = session.focus.context().pane;
        if session.form.input_mut(id).is_none() {
            return session.event(event, now);
        }
        let start = match &event {
            Event::Key(key)
                if key.kind != KeyEventKind::Release
                    && !key.modifiers.intersects(
                        KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
                    ) =>
            {
                matches!(key.code, KeyCode::Char('0'..='9'))
                    || allow_auto && matches!(key.code, KeyCode::Char('a' | 'A'))
            }
            Event::Action(form::RESET_FIELD | form::CLEAR_FIELD, _) => {
                self.rejected.remove(&id);
                false
            }
            Event::Paste(text) => {
                let text = text.trim();
                if text.is_empty() || text.chars().any(char::is_control) {
                    self.rejected.insert(id);
                    return Outcome::Handled;
                }
                event = Event::Paste(text.to_owned());
                true
            }
            _ => false,
        };
        if start && session.mode() == Mode::Normal {
            session.action(Action::Insert, 1);
        }
        let old = self
            .rejected
            .contains(&id)
            .then(|| session.form.value(id).unwrap().to_owned());
        let outcome = session.event(event, now);
        if start || old.is_some_and(|value| session.form.value(id) != Some(&value)) {
            self.rejected.remove(&id);
        }
        outcome
    }
}

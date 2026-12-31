use super::Field;
use crate::{
    cli::{MAX_COUNT, MAX_WIDTH, MIN_COUNT, MIN_WIDTH, Settings},
    forms,
    scene::Scene,
    view::Message,
};
use myr::{
    Widget,
    commands::Command,
    focus::{Context, Kind, Mode, PaneId},
    form::{self, SelectInput, SelectOption, Step},
    keys::{Action, Binding},
    render::Frame,
    widget::{Event, Outcome, View},
};
use std::{collections::BTreeMap, time::Instant};

impl Field {
    fn id(self) -> PaneId {
        PaneId(match self {
            Self::Scene => "scene",
            Self::Preset => "preset",
            Self::Tool => "tool",
            Self::MassRatio => "massRatio",
            Self::Separation => "separation",
            Self::Count => "count",
            Self::Seed => "seed",
            Self::Width => "width",
            Self::Rate => "rate",
            Self::Upload => "upload",
        })
    }

    fn number(self, s: Settings) -> Option<String> {
        Some(match self {
            Self::Count => s.count.to_string(),
            Self::Seed => s.seed.to_string(),
            Self::Width => s.width.to_string(),
            Self::Rate => s.fps.to_string(),
            _ => return None,
        })
    }

    fn control(self, s: Settings) -> form::Field {
        if let Some(value) = self.number(s) {
            let label = match self {
                Self::Width => "Width (px)",
                Self::Rate => "Target (Hz)",
                _ => self.label(),
            };
            return form::Field::new(self.id(), label, value).on_adjust(move |text, step| {
                let current = self.read(s, text).ok()?;
                self.number(self.adjust(current, step == Step::Next))
            });
        }
        let choices = self.values(s);
        let index = choices
            .iter()
            .position(|&v| v == s)
            .expect("current option");
        let count = choices.len();
        let options = choices
            .into_iter()
            .enumerate()
            .map(|(i, value)| SelectOption::new(i.to_string(), self.value(value)))
            .collect();
        let input = SelectInput::new(options, &index.to_string()).unwrap();
        form::Field::select(self.id(), self.label(), input).on_adjust(move |text, step| {
            Some(
                self.next_index(text.parse().ok()?, count, step == Step::Next)
                    .to_string(),
            )
        })
    }

    fn read(self, mut s: Settings, text: &str) -> Result<Settings, &'static str> {
        let text = text.trim();
        match self {
            Self::Count => {
                s.count = text
                    .parse()
                    .ok()
                    .filter(|n| (MIN_COUNT..=MAX_COUNT).contains(n))
                    .ok_or("Particles must be 100–500000")?
            }
            Self::Seed => {
                s.seed = text
                    .parse()
                    .map_err(|_| "Seed must be 0–18446744073709551615")?
            }
            Self::Width => {
                s.width = text
                    .parse()
                    .ok()
                    .filter(|n| (MIN_WIDTH..=MAX_WIDTH).contains(n))
                    .ok_or("Width must be 160–1920 px")?
            }
            Self::Rate => {
                s.fps = text
                    .parse()
                    .ok()
                    .filter(|n| (1..=120).contains(n))
                    .ok_or("Target must be 1–120 Hz")?
            }
            _ => {
                let index = text.parse::<usize>().map_err(|_| "Choose a value")?;
                s = *self.values(s).get(index).ok_or("Choose a value")?;
            }
        }
        Ok(s)
    }
}

pub struct RunEditor {
    pub fields: forms::SettingsForm,
    initial: Settings,
    scene: Scene,
    kitty: bool,
    hidden: BTreeMap<PaneId, String>,
}

impl RunEditor {
    pub fn new(initial: Settings, kitty: bool, focus: Field) -> Self {
        let mut fields = Self::controls(initial, initial.scene, kitty);
        fields.session.focus.focus(focus.id());
        Self {
            fields,
            initial,
            scene: initial.scene,
            kitty,
            hidden: BTreeMap::new(),
        }
    }

    fn controls(initial: Settings, scene: Scene, kitty: bool) -> forms::SettingsForm {
        let defaults = initial.with_scene(scene);
        let controls = Field::visible(defaults, kitty)
            .into_iter()
            .map(|field| {
                field.control(if field == Field::Scene {
                    initial
                } else {
                    defaults
                })
            })
            .collect();
        forms::SettingsForm::new(controls, "apply settings")
    }

    pub fn draft(&self) -> Result<Settings, forms::InvalidField> {
        Field::visible(self.initial.with_scene(self.scene), self.kitty)
            .into_iter()
            .try_fold(self.initial, |s, field| {
                let id = field.id();
                field
                    .read(s, self.fields.value(id)?)
                    .map_err(|err| (id, err))
            })
    }

    // A different scene owns its own presets and tools. Keep unrelated drafts,
    // including exact values that are incomplete or temporarily hidden.
    fn refresh(&mut self, kitty: bool) {
        let selected = self.fields.session.form.value(Field::Scene.id()).unwrap();
        let scene = Field::Scene.read(self.initial, selected).unwrap().scene;
        let changed = !self.scene.same_kind(scene);
        if !changed && self.kitty == kitty {
            return;
        }
        let focus = self.fields.session.focus.context();
        let mut next = Self::controls(self.initial, scene, kitty).session;
        self.hidden.extend(
            self.fields
                .session
                .form
                .changes()
                .map(|(id, value)| (id, value.to_owned())),
        );
        if changed {
            self.hidden.remove(&Field::Preset.id());
            self.hidden.remove(&Field::Tool.id());
        }
        self.hidden
            .retain(|id, text| next.form.set_value(*id, text).is_err());
        if !next.focus.focus(focus.pane) {
            next.focus.focus(Field::Rate.id());
        } else if focus.mode == Mode::Insert {
            if focus.kind == Kind::Button {
                next.open_new();
                next.action(Action::FocusPrevious, 1);
            } else {
                next.action(Action::Insert, 1);
            }
        }
        self.scene = scene;
        self.kitty = kitty;
        self.fields.session = next;
    }

    pub fn graphics(&mut self, kitty: bool) {
        if kitty != self.kitty {
            self.refresh(kitty);
        }
    }
}

impl Widget for RunEditor {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.fields.session.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        Widget::bindings(&self.fields.session, pane)
    }
    fn commands(&self) -> Vec<Command> {
        self.fields.session.commands()
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Message> {
        let id = self.fields.session.focus.context().pane;
        let result = self.fields.event(event, now, false);
        if id == Field::Scene.id() {
            self.refresh(self.kitty);
        }
        match result {
            Outcome::Message(Action::Escape) => Outcome::Message(Message::Cancel),
            Outcome::Message(form::SUBMIT | Action::Save | Action::SaveClose) => {
                self.fields.submit(self.draft()).map(Message::Apply)
            }
            Outcome::Ignored => Outcome::Ignored,
            _ => Outcome::Handled,
        }
    }

    fn render(&mut self, frame: &mut Frame, view: View) {
        let error = self.draft().err().and_then(|err| self.fields.feedback(err));
        self.fields
            .session
            .render_with_feedback(frame, view, "", error);
    }
}

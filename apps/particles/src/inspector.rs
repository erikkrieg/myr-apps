use crate::{
    cli::{MAX_COUNT, MAX_WIDTH, MIN_COUNT, MIN_WIDTH, Scene, Settings},
    physarum::Pattern,
    view::{self, Message, entry, inset, row},
};
use myr::{
    Widget,
    choice::ChoiceDialog,
    event::{KeyCode, MouseButton, MouseEventKind},
    focus::PaneId,
    keys::{Action, Binding, CommandScope, Key},
    picker::{Item, Picker},
    render::{Frame, Rect},
    table::{Column, Table, Width},
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::time::Instant;

impl Scene {
    pub fn title(self) -> &'static str {
        match self {
            Self::Physarum(_) => "Physarum 2D",
            Self::Galaxies { .. } => "Galaxies 3D",
        }
    }

    pub fn preset(self) -> String {
        match self {
            Self::Physarum(p) => format!("{p:?}"),
            Self::Galaxies { head_on: true } => "Head-on".into(),
            Self::Galaxies { head_on: false } => "Flyby".into(),
        }
    }
}

impl Settings {
    pub fn count_label(self) -> String {
        if self.count < 1000 {
            self.count.to_string()
        } else {
            format!("{},{:03}", self.count / 1000, self.count % 1000)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Field {
    Scene,
    Preset,
    #[default]
    Count,
    Seed,
    Width,
    Rate,
    Upload,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Scene => "Scene",
            Self::Preset => "Preset",
            Self::Count => "Particles",
            Self::Seed => "Seed",
            Self::Width => "Width",
            Self::Rate => "Target",
            Self::Upload => "Upload",
        }
    }

    fn value(self, s: Settings) -> String {
        match self {
            Self::Scene => s.scene.title().into(),
            Self::Preset => s.scene.preset(),
            Self::Count => s.count_label(),
            Self::Seed => s.seed.to_string(),
            Self::Width => format!("{} px", s.width),
            Self::Rate => format!("{} Hz", s.fps),
            Self::Upload => if s.tiles { "Tiles" } else { "Full frame" }.into(),
        }
    }

    pub fn values(self, s: Settings) -> Vec<Settings> {
        match self {
            Self::Scene => match s.scene {
                Scene::Physarum(_) => vec![
                    s,
                    Settings {
                        scene: Scene::Galaxies { head_on: false },
                        ..s
                    },
                ],
                Scene::Galaxies { .. } => vec![
                    Settings {
                        scene: Scene::Physarum(Pattern::Veins),
                        ..s
                    },
                    s,
                ],
            },
            Self::Preset => match s.scene {
                Scene::Physarum(_) => [
                    Pattern::Veins,
                    Pattern::Bloom,
                    Pattern::Foam,
                    Pattern::Currents,
                ]
                .map(|pattern| Settings {
                    scene: Scene::Physarum(pattern),
                    ..s
                })
                .to_vec(),
                Scene::Galaxies { .. } => [false, true]
                    .map(|head_on| Settings {
                        scene: Scene::Galaxies { head_on },
                        ..s
                    })
                    .to_vec(),
            },
            Self::Count => steps(
                s.count,
                &[
                    MIN_COUNT, 500, 1_000, 2_000, 5_000, 10_000, 20_000, 40_000, 100_000, 250_000,
                    MAX_COUNT,
                ],
                |count| Settings { count, ..s },
            ),
            Self::Seed => steps(
                s.seed,
                &[0, 1, 7, 21, 42, 99, 123, 256, 512, 2026],
                |seed| Settings { seed, ..s },
            ),
            Self::Width => steps(
                s.width,
                &[MIN_WIDTH, 320, 480, 640, 800, 960, 1280, 1600, MAX_WIDTH],
                |width| Settings { width, ..s },
            ),
            Self::Rate => steps(s.fps, &[15, 30, 60, 120], |fps| Settings { fps, ..s }),
            Self::Upload => [false, true].map(|tiles| Settings { tiles, ..s }).to_vec(),
        }
    }

    pub fn adjust(self, s: Settings, forward: bool) -> Settings {
        let values = self.values(s);
        let current = values
            .iter()
            .position(|v| *v == s)
            .expect("current value included");
        let delta = if forward { 1 } else { -1 };
        let limit = values.len();
        let index = if matches!(self, Self::Count | Self::Width) {
            current.saturating_add_signed(delta).min(limit - 1)
        } else {
            (current as isize + delta).rem_euclid(limit as isize) as usize
        };
        values[index]
    }

    pub fn picker(self, s: Settings) -> ChoiceDialog<usize> {
        let values = self.values(s);
        let items: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(id, &v)| (id, self.value(v)))
            .collect();
        let mut picker = Picker::new(
            items
                .iter()
                .map(|(id, label)| Item::new(*id, label, "").search_terms(label.replace(',', "")))
                .collect(),
        )
        .expect("enumerated choices");
        if let Some(index) = values.iter().position(|v| *v == s) {
            picker.rows.select(&index);
        }
        let column = Column::text(self.label(), |value: &String| value.clone().into())
            .role(Role::Text)
            .unsortable()
            .width(Width::Flexible { min: 6 });
        let table = Table::new(vec![column], items, None).expect("enumerated choices");
        ChoiceDialog::new(view::CHOICES, self.label(), picker, table)
    }
}

fn steps<T: Copy + Ord>(current: T, presets: &[T], apply: impl Fn(T) -> Settings) -> Vec<Settings> {
    let mut values = presets.to_vec();
    if let Err(index) = values.binary_search(&current) {
        values.insert(index, current);
    }
    values.into_iter().map(apply).collect()
}

#[derive(Default)]
pub struct Cursor {
    pub field: Field,
    rows: Vec<(Field, Rect)>,
    edit: Rect,
    cancel: Rect,
}

pub struct Fields<'a> {
    pub cursor: &'a mut Cursor,
    pub settings: Settings,
    pub editing: bool,
    pub kitty: bool,
}

impl Fields<'_> {
    fn fields(&self) -> &'static [Field] {
        use Field::*;
        if self.kitty {
            &[Scene, Preset, Count, Seed, Width, Rate, Upload]
        } else {
            &[Scene, Preset, Count, Seed, Rate]
        }
    }

    fn move_by(&mut self, delta: isize) -> Outcome<Message> {
        let fields = self.fields();
        let index = fields
            .iter()
            .position(|f| *f == self.cursor.field)
            .unwrap_or_default();
        self.cursor.field = fields[index.saturating_add_signed(delta).min(fields.len() - 1)];
        Outcome::Handled
    }

    fn accept(&self) -> Outcome<Message> {
        Outcome::Message(if self.editing {
            Message::Apply(self.settings)
        } else {
            Message::Choose
        })
    }
}

impl Widget for Fields<'_> {
    type Settings = ();
    type Message = Message;

    fn configure(&mut self, _: &()) {}

    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut keys = if self.editing {
            Vec::new()
        } else {
            view::shortcuts(pane, self.kitty)
        };
        let mut bind = |key, action, label| {
            keys.push(
                Binding::new(vec![key], action, label)
                    .pane(pane)
                    .command_scope(CommandScope::Pane),
            )
        };
        for (key, arrow, action, label) in [
            ('j', KeyCode::Down, Action::Down, "Next setting"),
            ('k', KeyCode::Up, Action::Up, "Previous setting"),
            ('h', KeyCode::Left, Action::Left, "Previous value"),
            ('l', KeyCode::Right, Action::Right, "Next value"),
        ] {
            bind(Key::char(key), action, label);
            bind(Key::code(arrow), action, label);
        }
        bind(
            Key::code(KeyCode::Enter),
            Action::Accept,
            if self.editing {
                "Apply settings"
            } else {
                "Choose a value"
            },
        );
        bind(
            Key::code(KeyCode::Esc),
            Action::Escape,
            if self.editing {
                "Discard changes"
            } else {
                "Return to canvas"
            },
        );
        keys
    }

    fn event(&mut self, event: Event, _: Instant) -> Outcome<Message> {
        match event {
            Event::Action(Action::Down, _) => self.move_by(1),
            Event::Action(Action::Up, _) => self.move_by(-1),
            Event::Action(action @ (Action::Left | Action::Right), _) => {
                let new = self
                    .cursor
                    .field
                    .adjust(self.settings, action == Action::Right);
                Outcome::Message(if self.editing {
                    Message::Draft(new)
                } else {
                    Message::Apply(new)
                })
            }
            Event::Action(Action::Accept, _) => self.accept(),
            Event::Action(Action::Escape, _) => Outcome::Message(Message::Cancel),
            Event::Action(Action::Custom(action), _) if !self.editing => view::shortcut(action),
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollUp => self.move_by(-1),
                MouseEventKind::ScrollDown => self.move_by(1),
                MouseEventKind::Down(MouseButton::Left) => {
                    let p = (m.column, m.row).into();
                    if self.cursor.cancel.contains(p) {
                        return Outcome::Message(Message::Cancel);
                    }
                    if self.cursor.edit.contains(p) {
                        return if self.editing {
                            self.accept()
                        } else {
                            Outcome::Message(Message::Control("editRun"))
                        };
                    }
                    if let Some(&(field, _)) =
                        self.cursor.rows.iter().find(|(_, area)| area.contains(p))
                    {
                        self.cursor.field = field;
                        if !self.editing {
                            return self.accept();
                        }
                    }
                    Outcome::Handled
                }
                _ => Outcome::Ignored,
            },
            _ => Outcome::Ignored,
        }
    }

    fn render(&mut self, frame: &mut Frame, view: View) {
        let t = view.theme;
        let a = inset(view.area);
        let fields = self.fields();
        if !fields.contains(&self.cursor.field) {
            self.cursor.field = Field::Rate;
        }
        self.cursor.rows.clear();
        self.cursor.edit = Rect::default();
        self.cursor.cancel = Rect::default();
        let body = a.height.saturating_sub(u16::from(self.editing));
        let grouped = usize::from(body) >= fields.len() + 3;
        let index = fields
            .iter()
            .position(|f| *f == self.cursor.field)
            .unwrap_or_default();
        let start = (index + 1).saturating_sub(usize::from(body));
        let mut y = 0;
        for (i, &field) in fields.iter().enumerate().skip(start) {
            if grouped && (i == 0 || i == 4) {
                y += u16::from(i == 4);
                frame.render_widget(
                    t.line(if i == 0 { "Simulation" } else { "Renderer" }, Role::Accent),
                    row(a, y),
                );
                y += 1;
            }
            if y >= body {
                break;
            }
            let line = row(a, y);
            let active = view.focused && self.cursor.field == field;
            let mut value = field.value(self.settings);
            if active && field.label().len() + value.len() + 5 <= usize::from(a.width) {
                value = format!("‹ {value} ›");
            }
            entry(
                frame,
                t,
                line,
                field.label(),
                &value,
                if active { Role::Accent } else { Role::Accent2 },
                active,
            );
            self.cursor.rows.push((field, line));
            y += 1;
        }
        if a.height > y && a.width >= 14 {
            let r = row(a, a.height - 1);
            let button = if self.editing {
                "[ Enter apply ]"
            } else {
                "[ e edit run ]"
            };
            self.cursor.edit = Rect::new(r.x, r.y, button.len() as u16, 1).intersection(r);
            frame.render_widget(t.line(button, Role::Strong), self.cursor.edit);
            if self.editing && a.width >= 31 {
                let button = "[ Esc cancel ]";
                self.cursor.cancel =
                    Rect::new(r.right() - button.len() as u16, r.y, button.len() as u16, 1);
                frame.render_widget(t.line(button, Role::Text), self.cursor.cancel);
            }
        }
    }
}

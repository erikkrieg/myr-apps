mod editor;
pub use editor::RunEditor;
mod scenes;
pub use scenes::SceneChoices;

use crate::{
    cli::{MAX_COUNT, MAX_WIDTH, MIN_COUNT, MIN_WIDTH, Settings},
    scene::Scene,
    view::{self, Message, entry, inset, row},
};
use myr::{
    Widget,
    button::{ActionButton, ButtonIcon},
    choice::ChoiceDialog,
    event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Context, Kind, Mode, PaneId},
    input::TextInput,
    keys::{Action, Binding, Key},
    pane,
    picker::Item,
    render::{Frame, Rect},
    table::{Column, TableModel, Width},
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::time::Instant;

pub fn count_label(count: usize) -> String {
    if count < 1000 {
        count.to_string()
    } else {
        format!("{},{:03}", count / 1000, count % 1000)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Field {
    Scene,
    Preset,
    Tool,
    MassRatio,
    Separation,
    #[default]
    Count,
    Seed,
    Width,
    Rate,
    Upload,
}

impl Field {
    fn visible(settings: Settings, kitty: bool) -> Vec<Self> {
        let mut fields = vec![Self::Scene, Self::Preset];
        if settings.scene.tools().len() > 1 {
            fields.push(Self::Tool);
        }
        if matches!(settings.scene, Scene::Binary { .. }) {
            fields.extend([Self::MassRatio, Self::Separation]);
        }
        fields.extend([Self::Count, Self::Seed]);
        if kitty {
            fields.push(Self::Width);
        }
        fields.push(Self::Rate);
        if kitty {
            fields.push(Self::Upload);
        }
        fields
    }

    fn label(self) -> &'static str {
        match self {
            Self::Scene => "Scene",
            Self::Preset => "Preset",
            Self::Tool => "Tool",
            Self::MassRatio => "Mass ratio",
            Self::Separation => "Separation",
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
            Self::Preset => s.scene.preset().into(),
            Self::Tool => s.tool.label().into(),
            Self::MassRatio => format!("{}:1", s.binary.ratio),
            Self::Separation => format!("{:.1}", s.binary.distance()),
            Self::Count => count_label(s.count),
            Self::Seed => s.seed.to_string(),
            Self::Width => format!("{} px", s.width),
            Self::Rate => format!("{} Hz", s.fps),
            Self::Upload => if s.tiles { "Tiles" } else { "Full frame" }.into(),
        }
    }

    pub fn values(self, s: Settings) -> Vec<Settings> {
        match self {
            Self::Scene => Scene::ALL
                .into_iter()
                .map(|scene| {
                    if scene.same_kind(s.scene) {
                        s
                    } else {
                        s.with_scene(scene)
                    }
                })
                .collect(),
            Self::Preset => s
                .scene
                .presets()
                .iter()
                .map(|&(scene, _)| s.with_scene(scene))
                .collect(),
            Self::Tool => s
                .scene
                .tools()
                .iter()
                .map(|&tool| Settings { tool, ..s })
                .collect(),
            Self::MassRatio => steps(s.binary.ratio, &[1, 2, 3, 4, 6, 8], |ratio| {
                let mut next = s;
                next.binary.ratio = ratio;
                next
            }),
            Self::Separation => steps(
                s.binary.separation,
                &[12, 16, 20, 24, 28, 32, 36],
                |separation| {
                    let mut next = s;
                    next.binary.separation = separation;
                    next
                },
            ),
            Self::Count => steps(
                s.count,
                &[
                    MIN_COUNT, 500, 1_000, 2_000, 5_000, 10_000, 20_000, 40_000, 100_000, 250_000,
                    MAX_COUNT,
                ],
                |count| Settings { count, ..s },
            ),
            Self::Seed => Vec::new(),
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
        if self == Self::Seed {
            let seed = s.seed.saturating_add_signed(if forward { 1 } else { -1 });
            return Settings { seed, ..s };
        }
        let values = self.values(s);
        let current = values
            .iter()
            .position(|v| *v == s)
            .expect("current value included");
        values[self.next_index(current, values.len(), forward)]
    }

    fn next_index(self, current: usize, limit: usize, forward: bool) -> usize {
        let delta = if forward { 1 } else { -1 };
        if matches!(
            self,
            Self::Count | Self::Width | Self::MassRatio | Self::Separation
        ) {
            current.saturating_add_signed(delta).min(limit - 1)
        } else {
            (current as isize + delta).rem_euclid(limit as isize) as usize
        }
    }

    pub fn picker(self, s: Settings) -> ChoiceDialog<usize> {
        if self == Self::Scene {
            return scenes::dialog(s.scene);
        }
        let values = self.values(s);
        let choices = values.iter().enumerate().map(|(id, &value)| {
            let label = self.value(value);
            (
                Item::new(id, &label, "").search_terms(label.replace(',', "")),
                label,
            )
        });
        let column = Column::text(self.label(), |value: &String| value.clone().into())
            .role(Role::Text)
            .unsortable()
            .width(Width::Flexible { min: 6 });
        let model = TableModel::new(vec![column], choices).expect("enumerated choices");
        let mut dialog = ChoiceDialog::from_model(view::CHOICES, self.label(), &model);
        if let Some(index) = values.iter().position(|v| *v == s) {
            dialog.picker.rows.select(&index);
        }
        dialog
    }
}

fn steps<T: Copy + Ord>(current: T, presets: &[T], apply: impl Fn(T) -> Settings) -> Vec<Settings> {
    let mut values = presets.to_vec();
    if let Err(index) = values.binary_search(&current) {
        values.insert(index, current);
    }
    values.into_iter().map(apply).collect()
}

pub struct Cursor {
    pub field: Field,
    seed: Option<TextInput>,
    rows: Vec<(Field, Rect)>,
    edit: Rect,
    cancel: Rect,
    edit_run: ActionButton,
    set_seed: ActionButton,
    cancel_seed: ActionButton,
}

impl Default for Cursor {
    fn default() -> Self {
        Self {
            field: Field::default(),
            seed: None,
            rows: Vec::new(),
            edit: Rect::default(),
            cancel: Rect::default(),
            edit_run: ActionButton::new("edit run", Action::Custom("editRun"))
                .icon(ButtonIcon::Edit)
                .shortcut(Key::char('e')),
            set_seed: ActionButton::new("set", Action::Accept)
                .icon(ButtonIcon::Check)
                .shortcut(Key::code(KeyCode::Enter)),
            cancel_seed: ActionButton::new("cancel", Action::Escape)
                .shortcut(Key::code(KeyCode::Esc)),
        }
    }
}

impl Cursor {
    pub fn edit_seed(&mut self) -> &mut TextInput {
        self.field = Field::Seed;
        self.seed.get_or_insert_default()
    }

    pub fn seed_input(&self) -> Option<u64> {
        self.seed.as_ref()?.value().parse().ok()
    }
}

pub struct Fields<'a> {
    pub cursor: &'a mut Cursor,
    pub settings: Settings,
    pub kitty: bool,
    pub can_merge: bool,
}

impl Fields<'_> {
    fn move_by(&mut self, delta: isize) -> Outcome<Message> {
        self.cursor.seed = None;
        let fields = Field::visible(self.settings, self.kitty);
        let index = fields
            .iter()
            .position(|f| *f == self.cursor.field)
            .unwrap_or_default();
        self.cursor.field = fields[index.saturating_add_signed(delta).min(fields.len() - 1)];
        Outcome::Handled
    }

    fn accept(&mut self) -> Outcome<Message> {
        if self.cursor.seed.is_some() {
            let Some(seed) = self.cursor.seed_input() else {
                return Outcome::Message(Message::InvalidSeed);
            };
            self.cursor.seed = None;
            return Outcome::Message(Message::Apply(Settings {
                seed,
                ..self.settings
            }));
        }
        Outcome::Message(Message::Choose)
    }

    fn cancel(&mut self) -> Outcome<Message> {
        if self.cursor.seed.take().is_some() {
            Outcome::Handled
        } else {
            Outcome::Message(Message::Cancel)
        }
    }
}

impl Widget for Fields<'_> {
    type Settings = ();
    type Message = Message;

    fn configure(&mut self, _: &()) {}

    fn context(&self, pane: PaneId) -> Option<Context> {
        self.cursor.seed.as_ref().map(|_| Context {
            pane,
            kind: Kind::Input,
            mode: Mode::Insert,
        })
    }

    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        if self.cursor.seed.is_some() {
            return Vec::new();
        }
        let mut keys = view::shortcuts(pane, self.kitty, self.settings.scene, self.can_merge);
        let seed = self.cursor.field == Field::Seed;
        view::field_keys(
            pane,
            &mut keys,
            seed.then_some("Type or paste a seed"),
            if seed {
                "Enter a seed"
            } else {
                "Choose a value"
            },
            "Return to canvas",
        );
        keys
    }

    fn event(&mut self, event: Event, _: Instant) -> Outcome<Message> {
        let seed = self.cursor.field == Field::Seed;
        match event {
            Event::Action(Action::Insert, _) if seed => {
                self.cursor.edit_seed();
                Outcome::Handled
            }
            Event::Key(key)
                if seed
                    && (self.cursor.seed.is_some()
                        || matches!(key.code, KeyCode::Char('0'..='9'))) =>
            {
                self.cursor.edit_seed().edit(key);
                Outcome::Handled
            }
            Event::Paste(text) if seed => {
                let text = text.trim();
                if text.chars().any(char::is_control) {
                    return Outcome::Message(Message::InvalidSeed);
                }
                self.cursor.edit_seed().insert(text);
                Outcome::Handled
            }
            Event::Action(Action::Down, _) => self.move_by(1),
            Event::Action(Action::Up, _) => self.move_by(-1),
            Event::Action(action @ (Action::Left | Action::Right), _) => {
                let new = self
                    .cursor
                    .field
                    .adjust(self.settings, action == Action::Right);
                Outcome::Message(Message::Apply(new))
            }
            Event::Action(Action::Accept, _) => self.accept(),
            Event::Action(Action::Escape, _) => self.cancel(),
            Event::Action(Action::Custom(action), _) => view::shortcut(action),
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollUp => self.move_by(-1),
                MouseEventKind::ScrollDown => self.move_by(1),
                MouseEventKind::Down(MouseButton::Left) => {
                    let p = (m.column, m.row).into();
                    if self.cursor.cancel.contains(p) {
                        return self.cancel();
                    }
                    if self.cursor.edit.contains(p) {
                        return if self.cursor.seed.is_some() {
                            self.accept()
                        } else {
                            Outcome::Message(Message::Control("editRun"))
                        };
                    }
                    if let Some(&(field, _)) =
                        self.cursor.rows.iter().find(|(_, area)| area.contains(p))
                    {
                        self.cursor.field = field;
                        if field == Field::Seed {
                            self.cursor.edit_seed();
                            return Outcome::Handled;
                        }
                        self.cursor.seed = None;
                        return self.accept();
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
        let mut a = inset(view.area);
        let fields = Field::visible(self.settings, self.kitty);
        if !view.focused {
            self.cursor.seed = None;
        }
        if !fields.contains(&self.cursor.field) {
            self.cursor.field = Field::Rate;
        }
        self.cursor.rows.clear();
        self.cursor.edit = Rect::default();
        self.cursor.cancel = Rect::default();
        let entering = self.cursor.seed.is_some();
        let body = a.height.saturating_sub(u16::from(entering));
        let grouped = usize::from(body) >= fields.len() + 3;
        let index = fields
            .iter()
            .position(|f| *f == self.cursor.field)
            .unwrap_or_default();
        let start = (index + 1).saturating_sub(usize::from(body));
        if usize::from(body) < fields.len() && body > 0 && a.width > 1 {
            if a.right() == view.area.right() {
                a.width -= 1;
            }
            if start > 0 {
                frame.render_widget(t.line("↑", Role::Muted), Rect::new(a.right(), a.y, 1, 1));
            }
            if start + usize::from(body) < fields.len() {
                frame.render_widget(
                    t.line("↓", Role::Muted),
                    Rect::new(a.right(), a.y + body - 1, 1, 1),
                );
            }
        }
        let renderer = if self.kitty {
            Field::Width
        } else {
            Field::Rate
        };
        let mut y = 0;
        for (i, &field) in fields.iter().enumerate().skip(start) {
            if grouped && (i == 0 || field == renderer) {
                y += u16::from(i != 0);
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
            self.cursor.rows.push((field, line));
            y += 1;
            if field == Field::Seed
                && let Some(input) = &self.cursor.seed
            {
                let mut area = line;
                let label = t.line("Seed › ", Role::Accent);
                let offset = area.width.min(label.width() as u16);
                frame.render_widget(label, line);
                area.x += offset;
                area.width -= offset;
                if input.value().is_empty() {
                    frame.render_widget(t.line("Type a number", Role::Muted), area);
                }
                pane::input(frame, area, input, active, t);
                continue;
            }
            let mut value = field.value(self.settings);
            if field == Field::Scene && field.label().len() + value.len() + 1 > usize::from(a.width)
            {
                value = self.settings.scene.compact_title().into();
            }
            if field == Field::Seed && value.len() + 5 > usize::from(a.width) {
                let digits = usize::from(a.width).saturating_sub(6);
                value = format!("…{}", &value[value.len() - digits..]);
            }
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
        }
        if a.height > y && a.width >= 14 {
            let r = row(a, a.height - 1);
            if entering {
                self.cursor.edit = self.cursor.set_seed.render(frame, r, false, t);
                if r.width >= 28 {
                    let space = Rect::new(r.right() - 12, r.y, 12, 1);
                    self.cursor.cancel = self.cursor.cancel_seed.render(frame, space, false, t);
                }
            } else {
                self.cursor.edit = self.cursor.edit_run.render(frame, r, false, t);
            }
        }
    }
}

use crate::{scene::Scene, view::CHOICES};
use myr::{
    Widget,
    choice::{ChoiceDialog, ChoiceResult, ChoiceSettings},
    event::{MouseButton, MouseEventKind},
    focus::{Context, PaneId},
    keys::Binding,
    picker::Item,
    render::{Frame, Position},
    scroll::wheel_delta,
    selection::{Motion, Rows},
    table::{Column, Table, TableModel, Width},
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::{mem, time::Instant};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Space,
    Galaxy,
    BlackHole,
    Stars,
    Biology,
}

impl Group {
    fn path(scene: Scene) -> &'static [Self] {
        match scene {
            Scene::Physarum(_) => &[Self::Biology],
            Scene::Galaxies { .. } => &[Self::Space, Self::Galaxy],
            Scene::Supernova { .. } | Scene::Planets { .. } => &[Self::Space, Self::Stars],
            Scene::Tidal { .. }
            | Scene::Lensing { .. }
            | Scene::Photons(_)
            | Scene::Disk { .. }
            | Scene::Binary { .. } => &[Self::Space, Self::BlackHole],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Space => "Space",
            Self::Galaxy => "Galaxy",
            Self::BlackHole => "Black Hole",
            Self::Stars => "Stars & planets",
            Self::Biology => "Biology",
        }
    }

    fn id(self) -> usize {
        Scene::ALL.len() + self as usize
    }
}

struct Entry {
    label: String,
    role: Role,
    dimension: &'static str,
}

pub(super) fn dialog(current: Scene) -> ChoiceDialog<usize> {
    let mut items = Vec::new();
    let mut entries = Vec::new();
    for (id, scene) in Scene::ALL.into_iter().enumerate() {
        let path = Group::path(scene);
        let mut terms = String::new();
        for (depth, &group) in path.iter().enumerate() {
            terms.push_str(group.label());
            terms.push(' ');
            if !entries.iter().any(|(key, _)| *key == group.id()) {
                entries.push((
                    group.id(),
                    Entry {
                        label: format!("{}{}", "  ".repeat(depth), group.label()),
                        role: if depth == 0 {
                            Role::Accent
                        } else {
                            Role::Accent2
                        },
                        dimension: "",
                    },
                ));
            }
        }
        let title = scene.title();
        let (name, dimension) = title.rsplit_once(' ').unwrap_or((title, ""));
        let label = match scene {
            Scene::Galaxies { .. } => "Collide",
            _ => name,
        };
        items.push(Item::new(id, title, "").search_terms(format!("{terms}{label} {dimension}")));
        entries.push((
            id,
            Entry {
                label: format!("{}{}", "  ".repeat(path.len()), label),
                role: Role::Text,
                dimension,
            },
        ));
    }
    items.sort_by_key(|item| Group::path(Scene::ALL[item.id]));
    let current = Scene::ALL
        .iter()
        .position(|scene| scene.same_kind(current))
        .expect("known scene");
    let columns = vec![
        Column::text("Scene", |entry: &Entry| entry.label.clone().into())
            .role_by(|entry| entry.role)
            .unsortable()
            .width(Width::Flexible { min: 12 }),
        Column::value("View", |entry: &Entry| entry.dimension.into())
            .role(Role::Muted)
            .unsortable()
            .optional(),
    ];
    let table = Table::new(columns, entries, None).expect("unique scene and group rows");
    let model = TableModel::from_items(table, items).expect("Every selectable scene has a row");
    let mut dialog = ChoiceDialog::from_model(CHOICES, "Scene", &model);
    dialog.picker.rows.select(&current);
    dialog
}

pub struct SceneChoices<'a> {
    pub dialog: &'a mut ChoiceDialog<usize>,
    pub outline: &'a mut Rows<usize>,
}

impl SceneChoices<'_> {
    fn layout(&mut self) {
        let rows = &self.dialog.picker.rows;
        let mut outline = Vec::new();
        let mut previous: &[Group] = &[];
        for &id in rows.ids() {
            let path = Group::path(Scene::ALL[id]);
            for (level, group) in path.iter().enumerate() {
                if previous.get(level) != Some(group) {
                    outline.push(group.id());
                }
            }
            outline.push(id);
            previous = path;
        }
        self.outline
            .set_visible(outline)
            .expect("one row per group and scene");
        if rows.cursor() == 0 {
            // Scrolling back to the first selectable row should reveal its parents.
            self.outline.scroll(i32::MIN);
        }
        if let Some(id) = rows.current() {
            self.outline.select(id);
        }
    }
}

impl Widget for SceneChoices<'_> {
    type Settings = ChoiceSettings;
    type Message = ChoiceResult<usize>;

    fn configure(&mut self, settings: &ChoiceSettings) {
        self.dialog.configure(settings);
    }

    fn context(&self, pane: PaneId) -> Option<Context> {
        Widget::context(self.dialog, pane)
    }

    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.dialog.bindings(pane)
    }

    fn render(&mut self, frame: &mut Frame, view: View) {
        self.layout();
        // Only the rendered table contains headings. Myr navigates and filters scene IDs.
        mem::swap(self.outline, &mut self.dialog.picker.rows);
        self.dialog.render_in(frame, view, frame.area());
        mem::swap(self.outline, &mut self.dialog.picker.rows);
        self.dialog
            .picker
            .rows
            .viewport(self.outline.scroll_metrics().visible);
    }

    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        if let Event::Mouse(mouse) = &event {
            let position = Position::new(mouse.column, mouse.row);
            if mouse.kind == MouseEventKind::Down(MouseButton::Left)
                && self.dialog.filter_input().is_none()
                && let Some(id) = self.outline.row_at(position)
            {
                self.dialog.picker.rows.select(id);
                return Outcome::Handled;
            }
            if let Some(delta) = wheel_delta(*mouse) {
                let motion = if delta > 0 {
                    Motion::Down(1)
                } else {
                    Motion::Up(1)
                };
                self.dialog.picker.rows.move_cursor(motion);
                return Outcome::Handled;
            }
        }
        let result = self.dialog.event(event, now);
        if self.dialog.filter_input().is_some() {
            let rows = &mut self.dialog.picker.rows;
            let mut ids = rows.ids().to_vec();
            ids.sort_by_key(|&id| Group::path(Scene::ALL[id]));
            rows.set_visible(ids).expect("unique scene matches");
        }
        result
    }
}

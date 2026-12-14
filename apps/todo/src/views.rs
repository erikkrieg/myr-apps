use crate::model::Task;
use myr::{
    Widget,
    button::{ActionButton, ActionPanel, Button},
    confirmation::Confirmation,
    focus::{Context, PaneId},
    form::{Field, Form, FormSession, FormSettings, SelectInput, SelectOption},
    keys::{Action, Binding, Key},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::Rect,
        text::Line,
        widgets::{Paragraph, Wrap},
    },
    table::{Column, Direction, Table, TableSession, TableWidget},
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::time::Instant;
pub const TASKS: PaneId = PaneId("tasks");
pub const DETAILS: PaneId = PaneId("details");
pub const EDITOR: PaneId = PaneId("editor");
pub const UNSAVED: PaneId = PaneId("unsaved");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub const TITLE: PaneId = PaneId("title");
pub const STATUS: PaneId = PaneId("status");
pub const PRIORITY: PaneId = PaneId("priority");
pub const PROJECT: PaneId = PaneId("project");
pub const NOTES: PaneId = PaneId("notes");
const SAVE: PaneId = PaneId("save");
pub const PANES: myr::pane_hotkeys::PaneSet<6> = myr::pane_set![
    (TASKS, "tasks", 't'),
    (DETAILS, "details", 'd'),
    (EDITOR, "edit tasks"),
    (UNSAVED, "unsaved changes"),
    (HELP, "help"),
    (COMMANDS, "commands"),
];
pub fn table(tasks: &[Task]) -> Table<u64> {
    Table::new(
        vec![
            Column::text("Task", |t: &Task| t.title.clone().into())
                .sort_by(|t| t.title.to_lowercase())
                .default_sort(Direction::Ascending),
            Column::content("Status", |t: &Task| t.status.clone().into())
                .role_by(|t| match t.status.as_str() {
                    "done" => Role::Positive,
                    "doing" => Role::Accent2,
                    _ => Role::Text,
                })
                .sort_by(|t| match t.status.as_str() {
                    "todo" => 0,
                    "doing" => 1,
                    _ => 2,
                }),
            Column::content("Priority", |t: &Task| t.priority.clone().into())
                .role_by(|t| {
                    if t.priority == "high" {
                        Role::Warning
                    } else {
                        Role::Muted
                    }
                })
                .sort_by(|t| match t.priority.as_str() {
                    "low" => 0,
                    "normal" => 1,
                    _ => 2,
                }),
            Column::content("Project", |t: &Task| {
                if t.project.is_empty() {
                    "—".into()
                } else {
                    t.project.clone().into()
                }
            })
            .role(Role::Accent)
            .sort_by(|t| t.project.clone())
            .optional(),
        ],
        tasks.iter().map(|t| (t.id, t.clone())).collect(),
        None,
    )
    .unwrap()
}
pub fn items(tasks: &[Task]) -> Vec<Item<u64>> {
    tasks
        .iter()
        .map(|t| {
            Item::new(
                t.id,
                &t.title,
                format!("{} {} {} {}", t.status, t.priority, t.project, t.notes),
            )
        })
        .collect()
}
pub type TaskList = ActionPanel<TableWidget<u64>>;
pub fn task_list(tasks: &[Task]) -> TaskList {
    ActionPanel::new(
        TableWidget::new(
            TableSession::new(table(tasks), Picker::new(items(tasks)).unwrap()).unwrap(),
        )
        .with_empty_message("No tasks."),
        vec![
            ActionButton::new("new", Action::Custom("newTask")).shortcut(Key::char('n')),
            ActionButton::new("edit selected", Action::Custom("editTasks"))
                .shortcut(Key::char('e'))
                .editable(),
        ],
    )
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Decision {
    Save,
    Discard,
    Cancel,
}
pub fn unsaved() -> Confirmation<Decision> {
    Confirmation::new(
        "Save this task draft before continuing?",
        vec![
            (Decision::Save, "Save changes".into()),
            (Decision::Discard, "Discard changes".into()),
            (Decision::Cancel, "Keep editing".into()),
        ],
        Decision::Cancel,
    )
    .unwrap()
    .with_initial(&Decision::Save)
    .unwrap()
}
pub struct Editor {
    pub session: FormSession,
    pub targets: Vec<u64>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub active: bool,
}
impl Editor {
    pub fn new(tasks: &[&Task]) -> Self {
        let blank = Task::blank(0);
        let first = tasks.first().copied().unwrap_or(&blank);
        let batch = tasks.len() > 1;
        let mut fields = vec![];
        if !batch {
            fields.push(Field::new(TITLE, "title", &first.title));
        }
        for (id, label, choices, value) in [
            (
                STATUS,
                "status",
                vec!["todo", "doing", "done"],
                first.status.as_str(),
            ),
            (
                PRIORITY,
                "priority",
                vec!["low", "normal", "high"],
                first.priority.as_str(),
            ),
        ] {
            let field = Field::select(
                id,
                label,
                SelectInput::new(
                    choices
                        .into_iter()
                        .map(|s| SelectOption::new(s, s))
                        .collect(),
                    value,
                )
                .unwrap(),
            );
            let mixed = tasks.iter().any(|t| {
                if id == STATUS {
                    t.status != value
                } else {
                    t.priority != value
                }
            });
            fields.push(if mixed { field.mixed() } else { field });
        }
        let project = Field::new(PROJECT, "project", &first.project);
        fields.push(if tasks.iter().any(|t| t.project != first.project) {
            project.mixed()
        } else {
            project
        });
        if !batch {
            fields.push(Field::textarea(NOTES, "notes", &first.notes, 3));
        }
        let form = Form::new(fields)
            .unwrap()
            .with_submit(Button::new(SAVE, "save changes", 's').unwrap())
            .unwrap();
        Self {
            session: FormSession::new(form, SAVE, 's').unwrap(),
            targets: tasks.iter().map(|t| t.id).collect(),
            error: None,
            notice: None,
            active: true,
        }
    }
    fn expire_notice_on_change(&mut self) {
        if self.notice.is_some() && self.session.is_dirty() {
            self.notice = None;
        }
    }
}
impl Widget for Editor {
    type Settings = FormSettings;
    type Message = Action;
    fn configure(&mut self, s: &FormSettings) {
        self.session.configure(s);
    }
    fn context(&self, id: PaneId) -> Option<Context> {
        self.session.context(id)
    }
    fn bindings(&self, id: PaneId) -> Vec<Binding> {
        if self.active {
            Widget::bindings(&self.session, id)
        } else {
            vec![]
        }
    }
    fn commands(&self) -> Vec<myr::commands::Command> {
        if self.active {
            self.session.commands()
        } else {
            vec![]
        }
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.session.take_editor_request()
    }
    fn editor_finished(&mut self, r: std::io::Result<std::process::ExitStatus>) -> Outcome<Action> {
        let outcome = self.session.editor_finished(r);
        self.expire_notice_on_change();
        outcome
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Action> {
        if !self.active {
            return Outcome::Ignored;
        }
        let leave = matches!(event, Event::Action(Action::Escape | Action::Parent, _));
        let outcome = self.session.event(event, now);
        self.expire_notice_on_change();
        match outcome {
            Outcome::Ignored if leave => Outcome::Message(Action::Escape),
            outcome => outcome,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        if !self.active {
            frame.render_widget(
                Paragraph::new("Select tasks and press e, or n to create a task."),
                view.area,
            );
            return;
        }
        let count = self.targets.len();
        let heading = if count == 0 {
            "new task".into()
        } else {
            format!(
                "{} task{} selected",
                count,
                if count == 1 { "" } else { "s" }
            )
        };
        let mut header = vec![view.theme.line(heading, Role::Strong)];
        if count > 1 {
            header.push(view.theme.line("Only changed fields apply.", Role::Muted));
        }
        let header = Paragraph::new(header).wrap(Wrap { trim: false });
        let height = (header.line_count(view.area.width) as u16).min(view.area.height);
        frame.render_widget(
            header,
            Rect {
                height,
                ..view.area
            },
        );
        let message = self
            .error
            .as_deref()
            .or(self.notice.as_deref())
            .unwrap_or("");
        let footer = Paragraph::new(view.theme.line(
            message,
            if self.error.is_some() {
                Role::Negative
            } else {
                Role::Positive
            },
        ))
        .wrap(Wrap { trim: false });
        let bottom = (footer.line_count(view.area.width) as u16)
            .max(1)
            .min(view.area.height.saturating_sub(height));
        let body = Rect::new(
            view.area.x,
            view.area.y + height,
            view.area.width,
            view.area.height.saturating_sub(height + bottom),
        );
        frame.render_widget(
            footer,
            Rect::new(view.area.x, body.bottom(), view.area.width, bottom),
        );
        Widget::render(&mut self.session, frame, View { area: body, ..view });
    }
}
pub fn detail_lines(task: Option<&Task>, theme: myr::theme::Theme) -> Vec<Line<'static>> {
    let Some(t) = task else {
        return vec![theme.line("Select a task to see its details.", Role::Muted)];
    };
    let mut lines = vec![
        theme.line(&t.title, Role::Strong),
        Line::default(),
        theme.line(
            format!("{} · {} priority", t.status, t.priority),
            Role::Accent2,
        ),
        theme.line(
            if t.project.is_empty() {
                "No project".into()
            } else {
                t.project.clone()
            },
            Role::Accent,
        ),
        Line::default(),
    ];
    if t.notes.is_empty() {
        lines.push(theme.line("No notes", Role::Text));
    } else {
        lines.extend(t.notes.split('\n').map(|line| theme.line(line, Role::Text)));
    }
    lines
}

#[derive(Default)]
pub struct Details {
    pub lines: Vec<Line<'static>>,
    pub scroll: myr::scroll::ScrollState,
    settings: myr::text::TextSettings,
}
impl Widget for Details {
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        Some(self.scroll.text_area().into_iter().collect())
    }
    fn copy_text(&self) -> Option<String> {
        Some(
            self.lines
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    type Settings = myr::text::TextSettings;
    type Message = std::convert::Infallible;
    fn configure(&mut self, s: &Self::Settings) {
        self.settings = *s;
    }
    fn context(&self, id: PaneId) -> Option<Context> {
        Some(Context {
            pane: id,
            kind: myr::focus::Kind::Display,
            mode: myr::focus::Mode::Normal,
        })
    }
    fn bindings(&self, id: PaneId) -> Vec<Binding> {
        myr::text::bindings(id)
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let mut text = myr::text::TextView::new(&self.lines, &mut self.scroll);
        text.configure(&self.settings);
        text.render(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        myr::text::TextView::new(&self.lines, &mut self.scroll).event(event, now)
    }
}

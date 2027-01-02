use crate::model::{INVALID_TITLE, Task};
use myr::{
    Widget,
    button::{ActionButton, ActionPanel, Button, ButtonIcon},
    focus::{Context, Mode, PaneId},
    form::{Field, Form, FormSession, FormSettings, SelectInput, SelectOption},
    keys::{Action, Binding, Key},
    picker::Item,
    render::{Frame, Line, Paragraph, Rect, Wrap},
    table::{Column, Direction, TableModel, TableWidget},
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
pub const SAVE: PaneId = PaneId("save");
pub const PANES: myr::pane_hotkeys::PaneSet<6> = myr::pane_set![
    (TASKS, "tasks", 't'),
    (DETAILS, "details", 'd'),
    (EDITOR, "edit tasks"),
    (UNSAVED, "unsaved changes"),
    (HELP, "help"),
    (COMMANDS, "commands"),
];
pub fn task_model(tasks: &[Task]) -> TableModel<u64> {
    TableModel::new(
        vec![
            Column::text("Task", |t: &&Task| t.title.clone().into())
                .sort_by(|t| t.title.to_lowercase())
                .default_sort(Direction::Ascending),
            Column::content("Status", |t: &&Task| t.status.clone().into())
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
            Column::content("Priority", |t: &&Task| t.priority.clone().into())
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
            Column::content("Project", |t: &&Task| {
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
        tasks.iter().map(|t| {
            let detail = format!("{} {} {} {}", t.status, t.priority, t.project, t.notes);
            (Item::new(t.id, &t.title, detail), t)
        }),
    )
    .expect("One row per task ID")
}
pub type TaskList = ActionPanel<TableWidget<u64>>;
pub fn task_list(tasks: &[Task]) -> TaskList {
    ActionPanel::new(
        task_model(tasks)
            .widget()
            .with_controls_on_bottom_border()
            .with_empty_message("No tasks."),
        vec![
            ActionButton::new("Insert", Action::Custom("newTask"))
                .shortcut(Key::char('o'))
                .icon(ButtonIcon::Add),
            ActionButton::new("Edit selected", Action::Custom("editTasks"))
                .shortcut(Key::char('e'))
                .icon(ButtonIcon::Edit)
                .editable(),
        ],
    )
}
pub struct Editor {
    pub session: FormSession,
    pub targets: Vec<u64>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub refresh_pending: bool,
    pub active: bool,
}
impl Editor {
    pub fn new(tasks: &[&Task]) -> Self {
        Self {
            session: FormSession::new(Self::form(tasks), SAVE, 's')
                .unwrap()
                .with_host_commands(),
            targets: tasks.iter().map(|t| t.id).collect(),
            error: None,
            notice: None,
            refresh_pending: false,
            active: true,
        }
    }
    pub fn can_refresh(&self) -> bool {
        !self.session.is_dirty() && self.session.mode() == Mode::Normal
    }
    pub fn form(tasks: &[&Task]) -> Form {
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
        Form::new(fields)
            .unwrap()
            .with_submit(
                Button::new(SAVE, "save changes", 's')
                    .unwrap()
                    .focus_on_shortcut(),
            )
            .unwrap()
    }
    fn tip(&self) -> &'static str {
        match (self.session.mode(), self.session.focus.context().pane) {
            (Mode::Insert, STATUS | PRIORITY) => {
                "j/k to choose. Tab accepts and moves on. Enter accepts in place."
            }
            (Mode::Insert, SAVE) => "Enter saves. Tab continues editing. Esc returns to Normal.",
            (Mode::Insert, NOTES) => "Enter adds a line. Tab moves to Save without submitting.",
            (Mode::Insert, _) => "Tab continues. Enter or Esc returns to Normal.",
            (Mode::Normal, SAVE) => "Enter saves and closes. Press k to return to the fields.",
            (Mode::Normal, _) => "Tab or j/k moves between fields. Press i or Enter to edit.",
            _ => "",
        }
    }
    fn refresh_feedback(&mut self) {
        if self.notice.is_some() && self.session.is_dirty() {
            self.notice = None;
        }
        if self.error.as_deref() == Some(INVALID_TITLE)
            && self
                .session
                .form
                .value(TITLE)
                .is_some_and(Task::valid_title)
        {
            self.error = None;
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
        self.refresh_feedback();
        outcome
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Action> {
        if !self.active {
            return Outcome::Ignored;
        }
        let leave = matches!(event, Event::Action(Action::Escape | Action::Parent, _));
        let outcome = self.session.event(event, now);
        self.refresh_feedback();
        match outcome {
            Outcome::Ignored if leave => Outcome::Message(Action::Escape),
            outcome => outcome,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        if !self.active {
            frame.render_widget(
                Paragraph::new("Press o to insert a task or e to edit selected tasks."),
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
        let mut title = view.theme.line(heading, Role::Strong);
        if view.focused {
            title.push_span(view.theme.span("   ·   ", Role::Muted));
            title
                .spans
                .extend(self.session.status_line(view.theme).spans);
        }
        let mut header = vec![title];
        if count > 1 {
            header.push(view.theme.line("Only changed fields apply.", Role::Muted));
        }
        // Keep a three-row field and the compact submit button visible.
        let spare = view.area.height.saturating_sub(5);
        let (message, role) = match (&self.error, &self.notice) {
            (Some(error), _) => (error.as_str(), Role::Negative),
            (_, Some(notice)) => (notice.as_str(), Role::Positive),
            _ if view.focused && spare >= 3 => (self.tip(), Role::Muted),
            _ => ("", Role::Muted),
        };
        let footer = Paragraph::new(view.theme.line(message, role)).wrap(Wrap { trim: false });
        let bottom = if message.is_empty() {
            0
        } else {
            (footer.line_count(view.area.width) as u16).min(spare)
        };
        let header = Paragraph::new(header).wrap(Wrap { trim: false });
        let height = (header.line_count(view.area.width) as u16).min(spare - bottom);
        frame.render_widget(
            header,
            Rect {
                height,
                ..view.area
            },
        );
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
}

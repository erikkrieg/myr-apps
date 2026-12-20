mod config;
mod model;
#[cfg(test)]
mod tests;
mod views;
use model::{Patch, Store};
use myr::{
    actions::ActionCatalog,
    button::ActionPanelMessage,
    confirmation::Confirmation,
    focus::{Context, Kind, Mode, PaneId},
    form::SubmissionMode,
    keys::Action,
    layout::{ConfigArgs, ConfigRuntime, Configuration, PaneControls, PaneWidgets, ScreenSession},
    pane::PaneRender,
    render::{Constraint, Frame, Layout, Line, Paragraph},
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    text::{TextView, search},
    theme::Role,
    widget::WidgetRef,
};
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;
enum Message {
    List(ActionPanelMessage<u64>),
    Editor(Action),
    Decide(Decision),
}
struct Widgets {
    tasks: TaskList,
    details: Details,
    editor: Editor,
    unsaved: Confirmation<Decision>,
}

impl PaneWidgets for Widgets {
    type Message = Message;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            TASKS => WidgetRef::new(&mut self.tasks, Message::List),
            EDITOR => WidgetRef::new(&mut self.editor, Message::Editor),
            UNSAVED => WidgetRef::new(&mut self.unsaved, Message::Decide),
            _ => WidgetRef::new(
                TextView::new(&self.details.lines, &mut self.details.scroll),
                |never| match never {},
            ),
        }
    }

    fn filter_actions(&self, context: Context, actions: &mut ActionCatalog) {
        let rows = &self.tasks.content.session.picker.rows;
        if context.pane == TASKS
            && context.mode == Mode::Normal
            && context.kind == Kind::Rows
            && rows.current().is_none()
        {
            actions.entries.retain(|entry| match entry.action {
                Action::Accept | Action::Toggle | Action::Visual => false,
                Action::Custom("editTasks") => !rows.marked().is_empty(),
                _ => true,
            });
        }
    }
}

#[derive(Clone)]
enum Intent {
    Quit,
    Close,
    New,
    Edit(Vec<u64>),
}
struct App {
    ui: AppSession,
    screens: ScreenSession,
    widgets: Widgets,
    store: Store,
    pending: Option<Intent>,
    last_content: PaneId,
    editor_origin: PaneId,
    error: Option<String>,
    detail_id: Option<u64>,
}
impl App {
    fn new(store: Store, path: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
        let mut configuration = ConfigRuntime::watched(config::definition()?, path)?;
        let error = configuration.take_error().map(|e| e.to_string());
        let screen = configuration
            .configuration()
            .start_screen()
            .ok_or("Missing tasks screen")?
            .clone();
        let targets = screen.layout().panes();
        let initial = targets
            .iter()
            .find(|p| p.id == TASKS)
            .or_else(|| targets.iter().find(|p| !matches!(p.id, EDITOR | UNSAVED)))
            .ok_or("No task panes")?
            .id;
        let screens = ScreenSession::standalone(
            &screen,
            config::screen_setup(&screen, configuration.path().is_some())?.focus(initial),
        )?;
        let mut editor = Editor::new(&[]);
        editor.active = false;
        let mut widgets = Widgets {
            tasks: task_list(&store.tasks),
            details: Details::default(),
            editor,
            unsaved: unsaved(),
        };
        let mut ui = AppSession::new(configuration, HELP, COMMANDS, TASKS)?;
        ui.utilities
            .commands
            .set_exact_name_actions(&[Action::Custom("forceQuit")]);
        ui.configure_widgets(&screen, &mut widgets)?;
        Ok(Self {
            ui,
            screens,
            widgets,
            store,
            pending: None,
            last_content: initial,
            editor_origin: TASKS,
            error,
            detail_id: None,
        })
    }
    fn active(&self) -> PaneId {
        self.ui.host.focus(&self.screens.focus).context().pane
    }
    fn update_availability(&mut self) {
        self.screens
            .focus
            .set_available(EDITOR, self.widgets.editor.active);
        self.screens
            .focus
            .set_available(UNSAVED, self.pending.is_some() && self.dirty_draft());
    }
    fn footer_hints(&self, context: Context) -> &'static [(Action, &'static str)] {
        match (context.mode, context.pane) {
            (Mode::Pane, _) => &[
                (Action::NormalMode, "use pane"),
                (Action::FocusNext, "next pane"),
                (Action::Help, "help"),
                (Action::Custom("navigationKeys"), ""),
            ],
            (Mode::Command, _) => &[(Action::Accept, "run"), (Action::Escape, "cancel")],
            (Mode::Filter, DETAILS) => {
                &[(Action::Accept, "keep search"), (Action::Escape, "cancel")]
            }
            (Mode::Filter, _) => &[(Action::Accept, "apply filter"), (Action::Escape, "cancel")],
            (Mode::Insert, _) => &[
                (Action::Escape, "leave input"),
                (Action::FocusNext, "next field"),
            ],
            (Mode::Visual, TASKS) => &[
                (Action::Toggle, "mark range"),
                (Action::Custom("editTasks"), "edit selected"),
                (Action::Escape, "clear selection"),
            ],
            (_, TASKS) if self.widgets.tasks.content.sort_is_open() => {
                &[(Action::Accept, "apply sort"), (Action::Escape, "cancel")]
            }
            (_, TASKS) if context.kind == Kind::Button => &[
                (Action::Accept, "activate"),
                (Action::FocusNext, "task list"),
            ],
            (_, TASKS) => &[
                (Action::Toggle, "mark"),
                (Action::Custom("editTasks"), "edit selected"),
                (Action::Custom("newTask"), "new"),
                (Action::Filter, "filter"),
                (Action::Sort, "sort"),
                (Action::Help, "help"),
                (Action::Custom("navigationKeys"), ""),
            ],
            (_, DETAILS) => &[
                (search::FORWARD, "find"),
                (search::NEXT, "next"),
                (search::PREVIOUS, "previous"),
                (Action::Yank, "copy details"),
                (Action::FocusPane(TASKS), "tasks"),
                (Action::Help, "help"),
            ],
            (_, EDITOR) if self.widgets.editor.session.has_editor_draft() => &[
                (Action::Custom("editForm"), "retry edit"),
                (Action::Custom("discardFormEdit"), "discard editor draft"),
                (Action::Escape, "close"),
            ],
            (_, EDITOR) => &[
                (Action::Insert, "edit field"),
                (Action::Custom("submit"), "save and close"),
                (Action::Save, "save"),
                (Action::Escape, "close"),
                (Action::Custom("clearFormField"), "clear field"),
                (Action::Custom("resetFormField"), "restore field"),
            ],
            (_, UNSAVED) => &[(Action::Accept, "choose"), (Action::Escape, "keep editing")],
            (_, HELP) => &[(Action::Filter, "filter help"), (Action::Escape, "close")],
            _ => &[(Action::Accept, "choose"), (Action::Escape, "cancel")],
        }
    }
    fn footer(&self, context: Context, actions: &ActionCatalog, width: u16) -> Line<'static> {
        let mode = self.screens.input.mode_label(context);
        let theme = self.theme();
        if let Some(error) = &self.error {
            return theme.line(format!("{mode} · {error}"), Role::Negative);
        }
        actions.hint_line(theme, width, mode, self.footer_hints(context))
    }
    fn dirty_draft(&self) -> bool {
        self.widgets.editor.active && self.widgets.editor.session.is_dirty()
    }
    fn remember_focus(&mut self) {
        let active = self.active();
        if matches!(active, TASKS | DETAILS | EDITOR) {
            self.pending = None;
            self.last_content = active;
        }
    }
    fn request(&mut self, intent: Intent) {
        if self.dirty_draft() {
            self.widgets.unsaved = unsaved();
            self.pending = Some(intent);
            self.focus_pane(UNSAVED);
        } else {
            self.finish(intent);
        }
    }
    fn finish(&mut self, intent: Intent) {
        self.pending = None;
        match intent {
            Intent::Quit => self.ui.finish(),
            Intent::Close => {
                self.widgets.editor.active = false;
                self.focus_pane(self.editor_origin);
            }
            Intent::New | Intent::Edit(_) => {
                if matches!(self.last_content, TASKS | DETAILS) {
                    self.editor_origin = self.last_content;
                }
                let tasks = match intent {
                    Intent::Edit(ids) => self.store.tasks_for_edit(&ids),
                    _ => vec![],
                };
                self.widgets.editor = Editor::new(&tasks);
                if let Some(settings) = self.screens.screen.pane(EDITOR)
                    && let Err(e) = settings.widget.configure(&mut self.widgets.editor)
                {
                    self.error = Some(e.to_string());
                    return;
                }
                self.focus_pane(EDITOR);
                self.widgets.editor.session.open();
            }
        }
    }
    fn save(&mut self, close: bool) -> bool {
        let editor = &mut self.widgets.editor;
        if !editor.active {
            return false;
        }
        let mode = if editor.targets.is_empty() {
            SubmissionMode::All
        } else {
            SubmissionMode::Changes
        };
        let submission = match editor.session.prepare_submission(mode) {
            Ok(submission) => submission,
            Err(error) => {
                editor.error = Some(error.to_string());
                self.focus_pane(EDITOR);
                return false;
            }
        };
        let patch: Patch = submission
            .values()
            .map(|(id, value)| (id.0.to_string(), value.to_string()))
            .collect();
        if !editor.targets.is_empty() && patch.is_empty() {
            editor.notice = Some("No changes to save".into());
            if close {
                self.finish(Intent::Close);
            }
            return true;
        }
        match self.store.save(&editor.targets, &patch) {
            Err(error) => {
                editor.error = Some(error);
                self.focus_pane(EDITOR);
                false
            }
            Ok(ids) => {
                editor.targets = ids;
                editor.session.form.mark_saved();
                editor.error = None;
                editor.notice = Some(format!("Saved {} task(s)", editor.targets.len()));
                self.widgets
                    .tasks
                    .content
                    .replace_items(table(&self.store.tasks), items(&self.store.tasks))
                    .unwrap();
                if close {
                    self.finish(Intent::Close);
                }
                true
            }
        }
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screens.screen.pane(id) else {
            return;
        };
        let area = presentation.area;
        let theme = presentation.theme;
        let pane = presentation.pane_with(settings, PANES.get(id));
        let mut widget = self.widgets.select(id);
        if id == DETAILS {
            settings
                .widget
                .configure(&mut widget)
                .expect("Validated text settings");
        }
        pane.with_widget(widget).draw(frame, area, theme);
    }
}
impl Reloadable for App {
    fn reconfigure(&mut self, configuration: &Configuration) -> Result<(), String> {
        self.ui.reload_screen(
            &mut self.screens,
            configuration,
            config::screen_setup,
            &mut self.widgets,
        )
    }
}

impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.update_availability();
        self.ui.visit(&mut self.screens, "Tasks", &mut self.widgets)
    }

    fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    fn on_quit(&mut self) {
        self.request(Intent::Quit);
    }

    fn input_handled(&mut self) {
        self.remember_focus();
    }

    fn focus_pane(&mut self, id: PaneId) {
        let result = self.controls().open(id);
        if let Err(error) = result {
            self.error = Some(error);
        }
        self.remember_focus();
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        match action {
            Action::Custom("forceQuit") => self.ui.finish(),
            Action::Escape if self.active() == UNSAVED => {
                self.message(Message::Decide(Decision::Cancel))
            }
            Action::Escape if self.active() == EDITOR => self.request(Intent::Close),
            Action::Custom("newTask") => self.request(Intent::New),
            Action::Custom("editTasks") => {
                let rows = &mut self.widgets.tasks.content.session.picker.rows;
                let ids = rows.action_targets();
                if !ids.is_empty() {
                    rows.commit_visual();
                    self.request(Intent::Edit(ids));
                }
            }
            _ => return false,
        }
        true
    }

    fn message(&mut self, message: Message) {
        match message {
            Message::List(ActionPanelMessage::Content(id)) => self.request(Intent::Edit(vec![id])),
            Message::List(ActionPanelMessage::Action(action)) => {
                self.action(action, 1);
            }
            Message::Editor(action) => match action {
                Action::Save => {
                    self.save(false);
                }
                Action::SaveClose | Action::Custom("submit") => {
                    self.save(true);
                }
                _ => {
                    self.action(action, 1);
                }
            },
            Message::Decide(choice) => {
                if self.active() != UNSAVED || !self.dirty_draft() {
                    return;
                }
                let Some(intent) = self.pending.take() else {
                    return;
                };
                if choice == Decision::Cancel {
                    self.focus_pane(self.last_content);
                } else if choice == Decision::Discard || self.save(false) {
                    self.finish(intent);
                }
            }
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        self.update_availability();
        let rows = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(area);
        let theme = self.theme();
        let selected = self
            .widgets
            .tasks
            .content
            .session
            .picker
            .rows
            .current()
            .copied();
        if self.detail_id != selected {
            self.widgets.details.scroll = Default::default();
            self.detail_id = selected;
        }
        self.widgets.details.lines = detail_lines(
            selected.and_then(|id| self.store.tasks.iter().find(|t| t.id == id)),
            theme,
        );
        let marks = self
            .widgets
            .tasks
            .content
            .session
            .picker
            .rows
            .marked()
            .len();
        let hidden = self
            .widgets
            .tasks
            .content
            .session
            .picker
            .rows
            .hidden_marks();
        frame.render_widget(
            Paragraph::new(vec![
                theme.line(
                    format!(
                        "myr todo · {} tasks · {} marked ({} hidden)",
                        self.store.tasks.len(),
                        marks,
                        hidden
                    ),
                    Role::Strong,
                ),
                theme.line(
                    if self.store.path.is_some() {
                        "Changes save to your task file"
                    } else {
                        "Demo · changes stay in memory"
                    },
                    Role::Muted,
                ),
            ]),
            rows[0],
        );
        let panes = self.controls().prepare(rows[1]);
        self.remember_focus();
        let actions = self.current_actions();
        if panes.error().is_some() {
            frame.render_widget(
                Paragraph::new("Enlarge the terminal to view tasks."),
                rows[1],
            );
        }
        let context = self.draw_panes(frame, panes, Self::draw_pane);
        let footer = self.footer(context, &actions, rows[2].width);
        frame.render_widget(Paragraph::new(footer), rows[2]);
    }
    fn on_tick(&mut self, _: Instant) -> bool {
        self.poll_config()
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let dirs =
        directories::ProjectDirs::from("", "", "myr-todo").ok_or("Cannot find user directories")?;
    let mut config = ConfigArgs::new("myr-todo");
    let mut data = None;
    let mut demo = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str().ok_or("Expected a UTF-8 option")? {
            "--demo" => demo = true,
            "--data" => data = Some(PathBuf::from(args.next().ok_or("--data requires a path")?)),
            "--help" | "-h" => {
                println!(
                    "myr-todo [--demo | --data PATH] [--config PATH | --no-config]\n\nShift+H/J/K/L switch panes · Esc cancels or goes back · :navigationKeys selects controls\nn new task · e edit selected · Space mark · V select range · / filter · s sort\ni / Enter edit a field · s save and close · :w save · :wq save and close\n:clear clears a field · :resetField restores it · e / :edit edits form JSON\nq quits, asking about unsaved drafts; :q! discards and quits\nDefault task file: {}\nConfig: ~/.config/myr-todo/ui.myr (or XDG_CONFIG_HOME/myr-todo/ui.myr)\n--demo uses synthetic data and never saves tasks to disk",
                    dirs.data_dir().join("tasks.json").display()
                );
                return Ok(());
            }
            flag => return Err(format!("Unknown argument {flag}").into()),
        }
    }
    if demo && data.is_some() {
        return Err("Choose either --demo or --data".into());
    }
    let store = if demo {
        Store::demo()
    } else {
        Store::load(data.unwrap_or_else(|| dirs.data_dir().join("tasks.json")))?
    };
    terminal::run(&mut App::new(store, config.path)?)?;
    Ok(())
}

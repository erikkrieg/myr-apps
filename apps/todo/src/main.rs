mod config;
mod model;
#[cfg(test)]
mod tests;
mod views;
use model::{Patch, Store, TASK_CONFLICT, Task};
use myr::{
    actions::{ActionCatalog, Availability, Hint, hints},
    button::ActionPanelMessage,
    confirmation::{UnsavedChanges, UnsavedDecision},
    focus::{Context, Kind, Mode, PaneId},
    form::{self, SubmissionMode},
    keys::Action,
    layout::{ConfigArgs, PaneControls, PaneWidgets, ScreenSession},
    render::{Frame, Line},
    terminal::{self, AppSession, Application, ConfiguredApplication},
    text::TextView,
    theme::Role,
    widget::{WidgetRef, no_message},
};
use std::{
    error::Error,
    path::PathBuf,
    time::{Duration, Instant},
};
use views::*;
enum Message {
    List(ActionPanelMessage<u64>),
    Editor(Action),
    Decide(UnsavedDecision<Intent>),
}
struct Widgets {
    tasks: TaskList,
    details: Details,
    editor: Editor,
    unsaved: UnsavedChanges<Intent>,
}

impl PaneWidgets for Widgets {
    type Message = Message;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            TASKS => WidgetRef::retained(&mut self.tasks, Message::List),
            EDITOR => WidgetRef::retained(&mut self.editor, Message::Editor),
            UNSAVED => WidgetRef::retained(&mut self.unsaved, Message::Decide),
            _ => WidgetRef::view(
                TextView::new(&self.details.lines, &mut self.details.scroll),
                no_message,
            ),
        }
    }

    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        let rows = self.tasks.content.rows();
        let empty = rows.current().is_none();
        let any_marked = !rows.marked().is_empty();
        let can_resume = self.editor.active;
        move |context, action| {
            if context.pane == EDITOR && matches!(action, Action::FocusPane(TASKS | DETAILS)) {
                return Availability::Unavailable;
            }
            if context.pane != TASKS || !empty {
                return Availability::Available;
            }
            match action {
                Action::Accept | Action::Toggle | Action::Visual
                    if context.mode == Mode::Normal && context.kind == Kind::Rows =>
                {
                    Availability::Unavailable
                }
                Action::Custom("editTasks") if !any_marked && !can_resume => {
                    Availability::Unavailable
                }
                _ => Availability::Available,
            }
        }
    }
}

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
    edit_base: Vec<Task>,
    next_refresh: Instant,
    refresh_error: Option<String>,
    detail_id: Option<u64>,
}
impl App {
    fn new(store: Store, path: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
        let (ui, mut screens) = AppSession::start(
            config::definition()?,
            path,
            HELP,
            COMMANDS,
            config::screen_setup,
        )?;
        screens.focus.set_temporary_panes([EDITOR, UNSAVED]);
        let mut editor = Editor::new(&[]);
        editor.active = false;
        let widgets = Widgets {
            tasks: task_list(&store.tasks),
            details: Details::default(),
            editor,
            unsaved: UnsavedChanges::with_labels(
                "Save this task draft before continuing?",
                "Save changes",
                "Discard changes",
                "Keep editing",
            ),
        };
        Ok(Self {
            ui,
            screens,
            widgets,
            store,
            edit_base: vec![],
            next_refresh: Instant::now(),
            refresh_error: None,
            detail_id: None,
        })
    }
    fn active(&self) -> PaneId {
        self.ui.active_pane(&self.screens)
    }
    fn update_availability(&mut self) {
        self.screens
            .focus
            .set_available(EDITOR, self.widgets.editor.active);
        self.screens.focus.set_available(
            UNSAVED,
            self.widgets.unsaved.is_pending() && self.dirty_draft(),
        );
    }
    fn footer(&self, context: Context, actions: &ActionCatalog, width: u16) -> Line<'static> {
        let mode = self.screens.input.mode_label(context);
        let theme = self.theme();
        if let Some(line) = self.ui.error_line(Some(mode)) {
            return line;
        }
        let row: &[Hint<'_>] = match (context.mode, context.pane) {
            (Mode::Visual, TASKS) => &[
                (Action::Toggle, "mark range"),
                (Action::Custom("editTasks"), "edit selected"),
                (Action::Escape, "clear selection"),
            ],
            (Mode::Normal, TASKS) if self.widgets.tasks.content.sort_is_open() => {
                &[(Action::Accept, "apply sort"), hints::CANCEL]
            }
            (Mode::Normal, TASKS) if context.kind == Kind::Button => &[
                (Action::Accept, "activate"),
                (Action::FocusNext, "task list"),
            ],
            (Mode::Normal, TASKS) => &[
                (Action::Custom("newTask"), "insert"),
                (
                    Action::Custom("editTasks"),
                    if self.widgets.editor.active {
                        "resume draft"
                    } else {
                        "edit"
                    },
                ),
                (Action::Toggle, "mark"),
                hints::FILTER,
                hints::SORT,
                hints::HELP,
                hints::NAVIGATION_KEYS,
            ],
            (Mode::Normal, DETAILS) => {
                let local = [
                    (Action::Yank, "copy"),
                    (Action::FocusPane(TASKS), "tasks"),
                    hints::HELP,
                ];
                return actions.hint_groups(theme, width, mode, &[hints::TEXT_SEARCH, &local]);
            }
            (Mode::Normal, EDITOR) if self.widgets.editor.session.has_editor_draft() => &[
                (form::EDIT, "retry edit"),
                (form::DISCARD_EDIT, "discard editor draft"),
                hints::CLOSE,
            ],
            (Mode::Normal | Mode::Insert, EDITOR) => {
                let form = &self.widgets.editor.session;
                let local = [
                    hints::CLOSE,
                    (form::CLEAR_FIELD, "clear field"),
                    (form::RESET_FIELD, "restore field"),
                ];
                let extra = if context.mode == Mode::Normal {
                    &local[..]
                } else {
                    &[]
                };
                return actions.hint_groups(theme, width, mode, &[form.hints(), extra]);
            }
            (Mode::Normal, UNSAVED) => {
                &[(Action::Accept, "choose"), (Action::Escape, "keep editing")]
            }
            _ => self.ui.standard_hints(context).unwrap_or(hints::CHOOSE),
        };
        actions.hint_line(theme, width, mode, row)
    }
    fn dirty_draft(&self) -> bool {
        self.widgets.editor.active && self.widgets.editor.session.is_dirty()
    }
    fn cancel_stale_prompt(&mut self) {
        let active = self.active();
        if matches!(active, TASKS | DETAILS | EDITOR) {
            self.widgets.unsaved.cancel();
        }
    }
    fn cancel_prompt(&mut self) {
        self.widgets.unsaved.cancel();
        self.ui.dismiss_pane(&mut self.screens, UNSAVED);
    }
    fn request(&mut self, intent: Intent) {
        if self.dirty_draft() {
            self.widgets.unsaved.request(intent);
            self.focus_pane(UNSAVED);
        } else {
            self.finish(intent);
        }
    }
    fn finish(&mut self, intent: Intent) {
        self.widgets.unsaved.cancel();
        match intent {
            Intent::Quit => self.ui.finish(),
            Intent::Close => {
                self.widgets.editor.active = false;
                self.edit_base.clear();
                self.ui.dismiss_pane(&mut self.screens, EDITOR);
            }
            Intent::New | Intent::Edit(_) => {
                let tasks = match intent {
                    Intent::Edit(ids) => {
                        let tasks = self.store.tasks_for_edit(&ids);
                        if tasks.len() != ids.len() {
                            self.cancel_prompt();
                            self.set_error(Some("A selected task no longer exists".into()));
                            return;
                        }
                        tasks
                    }
                    _ => vec![],
                };
                self.widgets.editor = Editor::new(&tasks);
                self.edit_base = tasks.into_iter().cloned().collect();
                if let Some(settings) = self.screens.screen().pane(EDITOR)
                    && let Err(e) = settings.widget.configure(&mut self.widgets.editor)
                {
                    self.set_error(Some(e.to_string()));
                    return;
                }
                self.focus_pane(EDITOR);
                if self.edit_base.is_empty() {
                    self.widgets.editor.session.open_new();
                } else {
                    self.widgets.editor.session.open();
                }
            }
        }
    }
    fn refresh_list(&mut self) {
        self.widgets
            .tasks
            .content
            .replace_model(&task_model(&self.store.tasks))
            .unwrap();
    }
    fn refresh_editor(&mut self) {
        let editor = &mut self.widgets.editor;
        editor.refresh_pending = false;
        if !editor.active || editor.targets.is_empty() {
            return;
        }
        let tasks = self.store.tasks_for_edit(&editor.targets);
        if self.edit_base.iter().eq(tasks.iter().copied()) {
            if editor.error.as_deref() == Some(TASK_CONFLICT) {
                editor.error = None;
            }
        } else if tasks.len() != editor.targets.len() || !editor.can_refresh() {
            editor.refresh_pending = tasks.len() == editor.targets.len();
            editor.error = Some(TASK_CONFLICT.into());
        } else {
            editor.session.form = Editor::form(&tasks);
            self.edit_base = tasks.into_iter().cloned().collect();
            editor.error = None;
            editor.notice = Some("Updated from disk".into());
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
        if self
            .edit_base
            .iter()
            .ne(self.store.tasks_for_edit(&editor.targets))
        {
            editor.error = Some(TASK_CONFLICT.into());
            self.focus_pane(EDITOR);
            return false;
        }
        match self.store.save(&editor.targets, &patch) {
            Err(error) => {
                if error == model::INVALID_TITLE && editor.session.focus.focus(TITLE) {
                    editor.session.action(Action::Insert, 1);
                }
                editor.error = Some(error);
                self.focus_pane(EDITOR);
                false
            }
            Ok(ids) => {
                self.edit_base = self
                    .store
                    .tasks_for_edit(&ids)
                    .into_iter()
                    .cloned()
                    .collect();
                editor.targets = ids;
                editor.session.form.mark_saved();
                editor.error = None;
                editor.notice = Some(format!("Saved {} task(s)", editor.targets.len()));
                self.refresh_error = None;
                self.refresh_list();
                if let [id] = self.widgets.editor.targets.as_slice() {
                    self.widgets.tasks.content.rows_mut().select(id);
                }
                if close {
                    self.finish(Intent::Close);
                }
                true
            }
        }
    }
}
impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        self.update_availability();
        (&mut self.ui, &mut self.screens)
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui
            .screen_controls(&mut self.screens, "Tasks", &mut self.widgets)
    }

    fn on_quit(&mut self) {
        self.request(Intent::Quit);
    }

    fn on_tick(&mut self, now: Instant) -> bool {
        if self.widgets.editor.refresh_pending && self.widgets.editor.can_refresh() {
            self.refresh_editor();
            return true;
        }
        if self.store.path.is_none()
            || now < self.next_refresh
            || self.widgets.tasks.content.rows().is_visual()
        {
            return false;
        }
        self.next_refresh = now + Duration::from_millis(500);
        match self.store.refresh() {
            Ok(changed) => {
                if changed {
                    self.refresh_list();
                    self.refresh_editor();
                }
                self.refresh_error.take().is_some() || changed
            }
            Err(error) => {
                let changed = self.refresh_error.as_ref() != Some(&error);
                self.refresh_error = Some(error);
                changed
            }
        }
    }

    fn input_handled(&mut self) {
        self.cancel_stale_prompt();
    }

    fn focus_pane(&mut self, id: PaneId) {
        if let Err(error) = self.try_focus_pane(id) {
            self.set_error(Some(error));
        }
        self.cancel_stale_prompt();
    }

    fn on_action(&mut self, action: Action, _: usize) -> bool {
        match action {
            Action::FORCE_QUIT => self.ui.finish(),
            Action::Escape | Action::Parent if self.active() == UNSAVED => {
                self.cancel_prompt();
            }
            Action::Escape if self.active() == EDITOR => self.request(Intent::Close),
            Action::Custom("newTask") => self.request(Intent::New),
            Action::Custom("editTasks") if self.widgets.editor.active => self.focus_pane(EDITOR),
            Action::Custom("editTasks") => {
                let rows = self.widgets.tasks.content.rows_mut();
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
                Action::SaveClose | form::SUBMIT => {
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
                match choice {
                    UnsavedDecision::Save(intent) => {
                        if self.save(false) {
                            self.finish(intent);
                        }
                    }
                    UnsavedDecision::Discard(intent) => self.finish(intent),
                    UnsavedDecision::Cancel => self.cancel_prompt(),
                }
            }
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let theme = self.theme();
        let rows = self.widgets.tasks.content.rows();
        let selected = rows.current().copied();
        if self.detail_id != selected {
            self.widgets.details.scroll = Default::default();
            self.detail_id = selected;
        }
        self.widgets.details.lines = detail_lines(
            selected.and_then(|id| self.store.tasks.iter().find(|t| t.id == id)),
            theme,
        );
        let active = self.active();
        let mut header = [
            theme.line(
                format!(
                    "myr todo · {} tasks · {} marked ({} hidden)",
                    self.store.tasks.len(),
                    rows.marked().len(),
                    rows.hidden_marks()
                ),
                Role::Strong,
            ),
            match &self.refresh_error {
                Some(error) => theme.line(error.clone(), Role::Negative),
                None if self.widgets.editor.active && matches!(active, TASKS | DETAILS) => {
                    let keys = if active == DETAILS { "t then e" } else { "e" };
                    theme.line(
                        format!("Draft open · {keys} to resume editing"),
                        Role::Warning,
                    )
                }
                None if self.store.path.is_some() => {
                    theme.line("Changes save to your task file", Role::Muted)
                }
                None => theme.line("Demo · changes stay in memory", Role::Muted),
            },
        ];
        let graphics = self.ui.runtime.session().graphics();
        if graphics.is_available() {
            let style = if graphics.is_enabled() {
                "Kitty"
            } else {
                "Text"
            };
            let toggle = theme.span("Ctrl-g", Role::Keybind);
            let label = format!("  ·  {style} buttons  ");
            if header[0].width() + label.len() + toggle.width() <= usize::from(frame.area().width) {
                header[0].push_span(theme.span(label, Role::Accent2));
                header[0].push_span(toggle);
            } else {
                header[0].spans.splice(
                    ..0,
                    [
                        theme.span(format!("{style} "), Role::Accent2),
                        toggle,
                        theme.span(" · ", Role::Muted),
                    ],
                );
            }
        }
        self.draw_screen(frame, &header, Self::footer);
        self.cancel_stale_prompt();
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if ConfigArgs::screen_tools(
        &mut args,
        "Myr Todo",
        config::definition,
        config::screen_setup,
    )? {
        return Ok(());
    }
    let dirs =
        directories::ProjectDirs::from("", "", "myr-todo").ok_or("Cannot find user directories")?;
    let mut config = ConfigArgs::new("myr-todo");
    let mut data = None;
    let mut demo = false;
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str().ok_or("Expected a UTF-8 option")? {
            "--demo" => demo = true,
            "--data" => data = Some(PathBuf::from(args.next().ok_or("--data requires a path")?)),
            "--help" | "-h" => {
                println!(
                    "myr-todo [--demo | --data PATH] [--config PATH | --no-config]\n\
                     Shift+H/J/K/L switch panes · Esc cancels or goes back · :navigationKeys selects controls\nn new task · e edit selected · Space mark · V select range · / filter · s sort\ni / Enter edit a field · s save and close · :w save · :wq save and close\n:clear clears a field · :resetField restores it · e / :edit edits form JSON\nq quits, asking about unsaved drafts; :q! discards and quits\nDefault task file: {}\nConfig: ~/.config/myr-todo/ui.myr (or XDG_CONFIG_HOME/myr-todo/ui.myr)\n--demo uses synthetic data and never saves tasks to disk",
                    dirs.data_dir().join("tasks.json").display()
                );
                println!("\n{}", ConfigArgs::tools_help(env!("CARGO_PKG_NAME")));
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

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
    crossterm::event::{Event, KeyCode, KeyEventKind},
    focus::{Context, Focus, Kind, Mode, PaneId},
    form::SubmissionMode,
    interaction::{InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes},
    keys::{Action, Key},
    layout::{
        ConfigRuntime, ConfigSession, ConfigView, Configuration, ResolvedScreen, WatchOptions,
    },
    pane::{Pane, PaneHost, PaneRender},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Size},
        text::Line,
        widgets::Paragraph,
    },
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::{Event as WidgetEvent, WidgetRef},
};
use std::{error::Error, path::PathBuf, time::Instant};
use views::*;
enum Message {
    List(ActionPanelMessage<u64>),
    Editor(Action),
    Decide(Decision),
    Utility(UtilityMessage),
}
struct Widgets {
    tasks: TaskList,
    details: Details,
    editor: Editor,
    unsaved: Confirmation<Decision>,
    utilities: UtilityPanes,
}
impl Widgets {
    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        if let Some(widget) = self.utilities.widget(id) {
            return WidgetRef::new(widget, Message::Utility);
        }
        match id {
            TASKS => WidgetRef::new(&mut self.tasks, Message::List),
            EDITOR => WidgetRef::new(&mut self.editor, Message::Editor),
            UNSAVED => WidgetRef::new(&mut self.unsaved, Message::Decide),
            _ => WidgetRef::new(&mut self.details, |never| match never {}),
        }
    }
    fn configure(&mut self, screen: &ResolvedScreen) -> Result<(), String> {
        for (id, pane) in screen.panes() {
            if !ConfigSession::owns_pane(id) {
                pane.widget
                    .validate(&self.select(id))
                    .map_err(|e| e.to_string())?;
            }
        }
        for (id, pane) in screen.panes() {
            if !ConfigSession::owns_pane(id) {
                pane.widget
                    .configure(&mut self.select(id))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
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
    configuration: ConfigRuntime,
    screen: ResolvedScreen,
    focus: Focus,
    host: PaneHost<()>,
    input: InputDispatcher,
    actions: ActionCatalog,
    widgets: Widgets,
    store: Store,
    pending: Option<Intent>,
    last_content: PaneId,
    editor_origin: PaneId,
    terminal_size: Size,
    error: Option<String>,
    quit: bool,
    detail_id: Option<u64>,
}
impl App {
    fn new(store: Store, path: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
        let mut configuration = ConfigRuntime::load(
            config::definition()?,
            path.clone(),
            Some(WatchOptions {
                allow_initial_missing: true,
                ..Default::default()
            }),
            std::env::var_os("NO_COLOR").is_none(),
        )?;
        let error = configuration.take_error().map(|e| e.to_string());
        let screen = configuration
            .configuration()
            .start_screen()
            .ok_or("Missing tasks screen")?
            .clone();
        let actions = config::actions(path.is_some(), &screen);
        let input = InputDispatcher::new(config::keymap(&actions)?);
        let targets = screen.layout().panes();
        let initial = targets
            .iter()
            .find(|p| p.id == TASKS)
            .or_else(|| targets.iter().find(|p| !matches!(p.id, EDITOR | UNSAVED)))
            .ok_or("No task panes")?
            .id;
        let mut editor = Editor::new(&[]);
        editor.active = false;
        let mut widgets = Widgets {
            tasks: task_list(&store.tasks),
            details: Details::default(),
            editor,
            unsaved: unsaved(),
            utilities: UtilityPanes::new(HELP, COMMANDS, TASKS, configuration.session().theme())?,
        };
        widgets
            .utilities
            .commands
            .set_exact_name_actions(&[Action::Custom("forceQuit")]);
        widgets.configure(&screen)?;
        Ok(Self {
            configuration,
            screen,
            focus: Focus::new(targets, initial)?,
            host: PaneHost::default(),
            input,
            actions,
            widgets,
            store,
            pending: None,
            last_content: initial,
            editor_origin: TASKS,
            terminal_size: Size::default(),
            error,
            quit: false,
            detail_id: None,
        })
    }
    fn active(&self) -> PaneId {
        self.host.focus(&self.focus).context().pane
    }
    fn context(&mut self) -> Context {
        self.configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .context(|id| self.widgets.select(id))
    }
    fn current_actions(&mut self) -> ActionCatalog {
        let active = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .active(|id| self.widgets.select(id))
            .expect("Valid todo bindings");
        let mut actions = active.actions(&self.actions);
        let rows = &self.widgets.tasks.content.session.picker.rows;
        if active.context.pane == TASKS
            && active.context.mode == Mode::Normal
            && active.context.kind == Kind::Rows
            && rows.current().is_none()
        {
            actions.entries.retain(|entry| match entry.action {
                Action::Accept | Action::Toggle | Action::Visual => false,
                Action::Custom("editTasks") => !rows.marked().is_empty(),
                _ => true,
            });
        }
        self.configuration.session().actions(actions)
    }
    fn update_utilities(&mut self) -> ActionCatalog {
        let source = self.active();
        let actions = self.current_actions();
        if let Err(error) = self.widgets.utilities.refresh(
            source,
            &actions,
            ["Focused pane", "Tasks", "Application"],
            self.configuration.session().theme(),
        ) {
            self.error = Some(error);
        }
        actions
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
        let mode = self.input.mode_label(context);
        let theme = self.theme();
        if let Some(error) = &self.error {
            return theme.line(format!("{mode} · {error}"), Role::Negative);
        }
        let mut line = theme.line(mode, Role::Muted);
        let bindings = actions.bindings();
        let command_key = bindings
            .iter()
            .find(|binding| binding.action == Action::Commands);
        for &(action, label) in self.footer_hints(context) {
            let key = bindings
                .iter()
                .filter(|b| b.action == action)
                .min_by_key(|b| b.keys != [Key::code(KeyCode::Enter)])
                .map(|binding| binding.key_label())
                .or_else(|| {
                    let prefix = command_key?.key_label();
                    let entry = actions
                        .entries
                        .iter()
                        .find(|entry| entry.action == action)?;
                    Some(format!("{prefix}{}", entry.command.as_ref()?.name))
                });
            let Some(key) = key else { continue };
            let hint = theme.hint_line(&[(&key, label)]);
            if line.width() + 3 + hint.width() <= usize::from(width) {
                line.spans.push(theme.span(" · ", Role::Muted));
                line.spans.extend(hint.spans);
            }
        }
        line
    }
    fn dirty_draft(&self) -> bool {
        self.widgets.editor.active && self.widgets.editor.session.is_dirty()
    }
    fn available(&self, id: PaneId) -> bool {
        match id {
            UNSAVED => self.pending.is_some() && self.dirty_draft(),
            EDITOR => self.widgets.editor.active,
            _ => true,
        }
    }
    fn remember_focus(&mut self) {
        let active = self.active();
        if active != UNSAVED {
            self.pending = None;
        }
        if matches!(active, TASKS | DETAILS | EDITOR) {
            self.last_content = active;
        }
    }
    fn reconcile_focus(&mut self) -> bool {
        // The framework chooser can change the host directly, bypassing FocusPane.
        if !self.available(self.active()) {
            self.pending = None;
            self.focus_pane(self.last_content);
            return false;
        }
        self.remember_focus();
        true
    }
    fn focus_pane(&mut self, id: PaneId) {
        if !self.available(id) {
            return;
        }
        self.update_utilities();
        self.host.open(
            id,
            self.screen.layout(),
            self.terminal_size,
            &mut self.focus,
        );
        self.input.reset();
        self.remember_focus();
    }
    fn apply_config(&mut self, configuration: Configuration) -> Result<(), String> {
        let screen = configuration
            .screen("tasks")
            .ok_or("Missing tasks screen")?
            .clone();
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        let actions = config::actions(self.configuration.path().is_some(), &screen);
        let keymap = config::keymap(&actions)?;
        self.widgets.configure(&screen)?;
        self.focus = focus;
        self.screen = screen;
        self.actions = actions;
        self.input.set_keymap(keymap);
        self.configuration.publish(configuration);
        Ok(())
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
            Intent::Quit => self.quit = true,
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
                if let Some(settings) = self.screen.pane(EDITOR)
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
    fn action(&mut self, action: Action) {
        match action {
            Action::FocusPane(id) if !self.available(id) => return,
            Action::Custom("quit") => {
                self.request(Intent::Quit);
                return;
            }
            Action::Custom("forceQuit") => {
                self.quit = true;
                return;
            }
            Action::Escape if self.active() == UNSAVED => {
                self.message(Message::Decide(Decision::Cancel));
                return;
            }
            Action::Escape if self.active() == EDITOR => {
                self.request(Intent::Close);
                return;
            }
            Action::Custom("newTask") => {
                self.request(Intent::New);
                return;
            }
            Action::Custom("editTasks") => {
                let ids = self
                    .widgets
                    .tasks
                    .content
                    .session
                    .picker
                    .rows
                    .action_targets();
                if !ids.is_empty() {
                    self.widgets
                        .tasks
                        .content
                        .session
                        .picker
                        .rows
                        .commit_visual();
                    self.request(Intent::Edit(ids));
                }
                return;
            }
            _ => (),
        }
        if self.configuration.session_mut().action(action)
            || self.host.navigate(&mut self.focus, action)
        {
            self.reconcile_focus();
            return;
        }
        match action {
            Action::FocusPane(id) => self.focus_pane(id),
            Action::Help => self.focus_pane(HELP),
            Action::Commands => self.focus_pane(COMMANDS),
            Action::Custom(command)
                if command == "discardConfig" || command.starts_with("edit") =>
            {
                let pane = self.active();
                self.error = self
                    .configuration
                    .edit_command(command, self.screen.name(), pane.0)
                    .err()
                    .map(|e| e.to_string());
            }
            _ => (),
        }
    }
    fn message(&mut self, message: Message) {
        match message {
            Message::List(ActionPanelMessage::Content(id)) => self.request(Intent::Edit(vec![id])),
            Message::List(ActionPanelMessage::Action(action)) => self.action(action),
            Message::Editor(action) => match action {
                Action::Save => {
                    self.save(false);
                }
                Action::SaveClose | Action::Custom("submit") => {
                    self.save(true);
                }
                _ => self.action(action),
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
            Message::Utility(message) => {
                let intent = match self
                    .configuration
                    .session_mut()
                    .input(&mut self.input, &mut self.host, &mut self.focus)
                    .complete_utility(
                        &mut self.widgets.utilities,
                        message,
                        self.screen.layout(),
                        self.terminal_size,
                    ) {
                    Ok(intent) => intent,
                    Err(error) => {
                        self.error = Some(error);
                        return;
                    }
                };
                if let Some(UtilityIntent::Action(action) | UtilityIntent::Invocation(action, _)) =
                    intent
                {
                    self.widget_event(WidgetEvent::Action(action, 1));
                }
            }
        }
    }
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        if !self.reconcile_focus() {
            return true;
        }
        let result = self
            .configuration
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| self.widgets.select(id));
        if !self.reconcile_focus() {
            return true;
        }
        match result {
            Ok(InputResult::Ignored) => return false,
            Ok(InputResult::Handled) => (),
            Ok(InputResult::Message(message)) => self.message(message),
            Ok(InputResult::Action(action, _)) => self.action(action),
            Ok(InputResult::Focus(id, mouse)) => {
                self.focus_pane(id);
                if self.available(id) && self.active() == id {
                    self.widget_event(WidgetEvent::Mouse(mouse));
                }
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
    fn draw_pane(&mut self, frame: &mut Frame, render: PaneRender) {
        let PaneRender { id, presentation } = render;
        if !self.available(id) {
            return;
        }
        let Some(settings) = self.screen.pane(id) else {
            return;
        };
        if let Some(result) = render.draw_builtin(
            frame,
            settings,
            self.configuration.session_mut(),
            Some(&mut self.widgets.utilities),
        ) {
            if let Err(error) = result {
                self.error = Some(error.to_string());
            }
            return;
        }
        let area = presentation.area;
        let theme = presentation.theme;
        let mut pane = Pane::from_definition(PANES.get(id))
            .with_title(&settings.title.value)
            .focused(presentation.focused)
            .active(presentation.active);
        if !settings.border.value {
            pane = pane.borderless();
        }
        pane.with_widget(self.widgets.select(id))
            .draw(frame, area, theme);
    }
}
impl Application for App {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: self.configuration.session_mut(),
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            terminal: self.terminal_size,
            input: &mut self.input,
        })
    }
    fn action(&mut self, action: Action, _: usize) -> bool {
        App::action(self, action);
        true
    }
    fn theme(&self) -> Theme {
        self.configuration.session().theme()
    }
    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        self.terminal_size = area.as_size();
        self.reconcile_focus();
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
        let panes = self
            .host
            .prepare(&self.screen, self.terminal_size, rows[1], &mut self.focus);
        let actions = self.update_utilities();
        if panes.error().is_some() {
            frame.render_widget(
                Paragraph::new("Enlarge the terminal to view tasks."),
                rows[1],
            );
        }
        let entered = self.context().mode != Mode::Pane;
        panes.draw(frame, self.theme(), entered, |frame, pane| {
            self.draw_pane(frame, pane)
        });
        let context = self.context();
        let footer = self.footer(context, &actions, rows[2].width);
        frame.render_widget(Paragraph::new(footer), rows[2]);
    }
    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(key),
            Event::Paste(text) => WidgetEvent::Paste(text),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            Event::Resize(_, _) => return true,
            _ => return false,
        };
        self.widget_event(event)
    }
    fn tick(&mut self, _: Instant) -> bool {
        let ready = !self.context().mode.is_text();
        if let Some(result) = self.configuration.poll(ready) {
            self.error = result
                .map_err(|e| e.to_string())
                .and_then(|c| self.apply_config(c))
                .err();
            true
        } else {
            false
        }
    }
    fn finished(&self) -> bool {
        self.quit
    }
    fn capture_mouse(&self) -> bool {
        true
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.configuration.take_editor_request().or_else(|| {
            self.configuration
                .session_mut()
                .input(&mut self.input, &mut self.host, &mut self.focus)
                .take_editor_request(|id| self.widgets.select(id))
        })
    }
    fn editor_finished(&mut self, result: std::io::Result<std::process::ExitStatus>) {
        if self.input.editor_owner().is_some() {
            if let Some(message) = self
                .input
                .editor_finished(result, |id| self.widgets.select(id))
                .and_then(|o| o.message())
            {
                self.message(message);
            }
        } else {
            self.error = self
                .configuration
                .editor_finished(result)
                .err()
                .map(|e| e.to_string());
        }
    }
    fn editor_notice(&mut self, message: &str) {
        self.error = Some(message.into());
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let dirs =
        directories::ProjectDirs::from("", "", "myr-todo").ok_or("Cannot find user directories")?;
    let mut config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myr-todo/ui.myr"));
    let mut data = None;
    let mut demo = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => demo = true,
            "--no-config" => config = None,
            "--config" => {
                config = Some(PathBuf::from(
                    args.next().ok_or("--config requires a path")?,
                ))
            }
            "--data" => data = Some(PathBuf::from(args.next().ok_or("--data requires a path")?)),
            "--help" | "-h" => {
                println!(
                    "myr-todo [--demo | --data PATH] [--config PATH | --no-config]\n\nhjkl select pane · Enter enters · Esc leaves · :navigationKeys toggles controls\nn new task · e edit selected · Space mark · V select range · / filter · s sort\ni / Enter edit a field · s save and close · :w save · :wq save and close\n:clear clears a field · :resetField restores it · e / :edit edits form JSON\nq quits, asking about unsaved drafts; :q! discards and quits\nDefault task file: {}\nConfig: ~/.config/myr-todo/ui.myr (or XDG_CONFIG_HOME/myr-todo/ui.myr)\n--demo uses synthetic data and never saves tasks to disk",
                    dirs.data_dir().join("tasks.json").display()
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument {arg}").into()),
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
    terminal::run(&mut App::new(store, config)?)?;
    Ok(())
}

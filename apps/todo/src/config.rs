use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::{Kind, Mode},
    help::HelpPane,
    interaction::CommandDialog,
    keys::{Action, Binding, CommandScope, DefaultBindings, Key, Keymap},
    layout::{self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, WidgetSettings},
    ratatui::layout::Size,
    table::TableOptions,
    text::TextSettings,
};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TableSettings {
    filtering: bool,
    sorting: bool,
}
pub fn definition() -> Result<ApplicationDefinition, Box<dyn std::error::Error>> {
    let mut panes = vec![];
    for id in [TASKS, DETAILS, EDITOR, UNSAVED] {
        let is_table = id == TASKS;
        panes.push(PaneSpec {
            id,
            name: id.0.to_string().into(),
            kind: if is_table || id == UNSAVED {
                Kind::Rows
            } else if id == EDITOR {
                Kind::Input
            } else {
                Kind::Display
            },
            minimum: Size::new(22, 6),
            widget: if is_table {
                WidgetSettings::new(
                    Options::object([("filtering", true.into()), ("sorting", true.into())]),
                    |values| {
                        let s: TableSettings = values.decode()?;
                        Ok(TableOptions {
                            filtering: s.filtering,
                            sorting: s.sorting,
                            activate: true,
                            multi_select: true,
                            ..Default::default()
                        })
                    },
                )
            } else if id == EDITOR {
                myr::form::FormSettings::layout_settings()
            } else if id == UNSAVED {
                Default::default()
            } else {
                WidgetSettings::new(Options::object([("wrap", true.into())]), |v| {
                    v.decode::<TextSettings>()
                })
            },
            defaults: Default::default(),
        });
    }
    panes.extend([
        HelpPane::spec("help", HELP),
        CommandDialog::<()>::spec("commands", COMMANDS),
    ]);
    Ok(
        layout::parse("app.myr", include_str!("app.myr"))?
            .application(&PaneCatalog::new(panes)?)?,
    )
}
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(
        ActionDefinition::from(
            Command::new("quit", "Quit todo manager", Action::Custom("quit")).aliases(&["q"]),
        )
        .shortcut(Shortcut {
            modes: vec![Mode::Normal, Mode::Pane],
            ..Shortcut::new(vec![Key::char('q')])
        }),
    );
    actions.define(ActionDefinition::from(
        Command::new(
            "forceQuit",
            "Discard draft and quit",
            Action::Custom("forceQuit"),
        )
        .aliases(&["q!"]),
    ));
    actions.define(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
    for (key, action, command, label, modes) in [
        ('n', "newTask", "new", "Create a task", vec![Mode::Normal]),
        (
            'e',
            "editTasks",
            "edit",
            "Edit selected tasks",
            vec![Mode::Normal, Mode::Visual],
        ),
    ] {
        actions.entries.push(
            Binding::new(vec![Key::char(key)], Action::Custom(action), label)
                .pane(TASKS)
                .modes(&modes)
                .command(command)
                .command_scope(CommandScope::Pane)
                .into(),
        );
    }
    for mut binding in PANES.bindings() {
        if let Action::FocusPane(id) = binding.action {
            binding.label = format!(
                "Focus {}",
                screen
                    .pane(id)
                    .map(|p| p.title.value.as_str())
                    .unwrap_or(id.0)
            )
            .into();
        }
        actions.entries.push(binding.into());
    }
    if has_config {
        actions.entries.extend(layout::edit_actions());
    }
    actions
}
pub fn keymap(actions: &ActionCatalog) -> Result<Keymap, String> {
    let mut bindings = Keymap::defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation]);
    bindings.extend(actions.bindings());
    bindings.push(
        Binding::new(vec![Key::ctrl('c')], Action::Custom("quit"), "Quit").modes(&[
            Mode::Normal,
            Mode::Visual,
            Mode::Insert,
            Mode::Filter,
            Mode::Command,
            Mode::Pane,
        ]),
    );
    Keymap::new(bindings)
}

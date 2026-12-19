use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition},
    commands::Command,
    focus::{Kind, Mode},
    interaction::UtilityPanes,
    keys::{Action, Binding, CommandScope, Key},
    layout::{self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, WidgetSettings},
    render::Size,
    table::TableOptions,
    text::TextSettings,
};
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
                TableOptions {
                    activate: true,
                    ..Default::default()
                }
                .filter_sort_settings()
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
    panes.extend(UtilityPanes::specs(HELP, COMMANDS));
    Ok(
        layout::parse("app.myr", include_str!("app.myr"))?
            .application(&PaneCatalog::new(panes)?)?,
    )
}
pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    layout::ScreenSetup::standard(actions(has_config, screen))
}
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(ActionDefinition::from(
        Command::new(
            "forceQuit",
            "Discard draft and quit",
            Action::Custom("forceQuit"),
        )
        .aliases(&["q!"]),
    ));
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
    actions.add_panes(screen, &PANES);
    actions.add_standard_commands(has_config);
    actions
}

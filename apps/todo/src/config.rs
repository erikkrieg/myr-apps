use crate::views::*;
use myr::{
    actions::ActionCatalog,
    commands::Command,
    focus::{Kind, Mode},
    form::FormSettings,
    keys::{Action, Binding, CommandScope, Key},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec},
    render::Size,
    table::TableOptions,
    text::TextSettings,
};

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let minimum = Size::new(22, 6);
    let tasks = TableOptions {
        activate: true,
        ..Default::default()
    };
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            PaneSpec::new(TASKS, Kind::Rows, minimum).with_settings(tasks.filter_sort_settings()),
            PaneSpec::new(DETAILS, Kind::Display, minimum)
                .with_settings(TextSettings::default().layout_settings()),
            PaneSpec::new(EDITOR, Kind::Input, minimum)
                .with_settings(FormSettings::layout_settings()),
            PaneSpec::new(UNSAVED, Kind::Rows, minimum),
        ],
    )?
    .check_screens(|screen| screen.require_focus([EDITOR, UNSAVED]));
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let initial = [TASKS, DETAILS]
        .into_iter()
        .find(|id| screen.layout().is_focusable(*id))
        .ok_or("No task panes")?;
    Ok(layout::ScreenSetup::standard(actions(has_config, screen))?.focus(initial))
}
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(Command::force_quit().into());
    if myr::graphics::Mode::detect().is_available() {
        actions.define(
            Binding::new(
                vec![Key::ctrl('g')],
                Action::Custom("graphics"),
                "Switch text and Kitty buttons",
            )
            .modes(&[Mode::Normal, Mode::Insert, Mode::Visual, Mode::Pane])
            .into(),
        );
    }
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

#[test]
fn catalog_checks_task_list_details_and_editor_settings() {
    let catalog = definition().unwrap().tooling_catalog("Myr Todo").unwrap();
    catalog.validate().unwrap();
    for input in [
        "pane tasks { sorting: 1 }",
        "pane details { wrap: 'yes' }",
        "pane editor { editor: { mode: 'unknown' } }",
    ] {
        let document = layout::parse("ui.myr", input).unwrap();
        assert!(catalog.resolve(&document).is_err(), "{input}");
    }
}

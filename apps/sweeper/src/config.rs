use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition},
    commands::Command,
    focus::Kind,
    keys::Action,
    layout::{self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, WidgetSettings},
    render::Size,
    table::TableOptions,
};

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let choices = WidgetSettings::new(Options::default(), |options| {
        options.only(&[])?;
        Ok(TableOptions {
            multi_select: false,
            filtering: false,
            sorting: false,
            activate: true,
            ..Default::default()
        })
    });
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            PaneSpec::new(BOARD, Kind::Display, Size::new(18, 9)),
            PaneSpec::new(STATUS, Kind::Display, Size::new(20, 8)),
            PaneSpec::new(NEW_GAME, Kind::Rows, Size::new(18, 8)).with_settings(choices),
        ],
    )?;
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    Ok(layout::ScreenSetup::standard(actions(has_config, screen))?.focus(BOARD))
}
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(ActionDefinition::from(
        Command::quit().aliases(&["q", "q!"]),
    ));
    actions.define(
        ActionDefinition::new(
            Action::Custom("perf"),
            "Toggle frame rate and cursor performance",
        )
        .command("perf"),
    );
    actions.define(
        ActionDefinition::new(
            Action::FocusPane(NEW_GAME),
            "Choose difficulty and start a new game",
        )
        .command("newGame"),
    );
    actions.add_panes(screen, &PANES);
    actions.add_standard_commands(has_config);
    actions
}

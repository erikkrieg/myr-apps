use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition},
    commands::Command,
    focus::Kind,
    help::HelpPane,
    interaction::CommandDialog,
    keys::{Action, DefaultBindings, Keymap},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec},
    render::Size,
};
use std::error::Error;
pub fn definition() -> Result<ApplicationDefinition, Box<dyn Error>> {
    let mut panes = Vec::new();
    for (id, kind, minimum) in [
        (BOARD, Kind::Display, Size::new(18, 9)),
        (STATUS, Kind::Display, Size::new(20, 8)),
        (NEW_GAME, Kind::Rows, Size::new(18, 8)),
    ] {
        panes.push(PaneSpec {
            name: id.0.to_owned().into(),
            id,
            kind,
            minimum,
            widget: if id == NEW_GAME {
                layout::WidgetSettings::new(layout::Options::default(), |options| {
                    options.only(&[])?;
                    Ok(myr::table::TableOptions {
                        multi_select: false,
                        filtering: false,
                        sorting: false,
                        activate: true,
                        ..Default::default()
                    })
                })
            } else {
                Default::default()
            },
            defaults: Default::default(),
        });
    }
    panes.push(HelpPane::spec("help", HELP));
    panes.push(CommandDialog::<()>::spec("commands", COMMANDS));
    Ok(
        layout::parse("app.myr", include_str!("app.myr"))?
            .application(&PaneCatalog::new(panes)?)?,
    )
}
pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let actions = actions(has_config, screen);
    let keymap = keymap(&actions)?;
    Ok(layout::ScreenSetup::new(actions, keymap).focus(BOARD))
}
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(ActionDefinition::from(
        Command::quit().aliases(&["q", "q!"]),
    ));
    actions.define(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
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
    Keymap::application(actions.bindings())?
        .with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])
}

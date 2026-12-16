use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::{Kind, Mode},
    help::HelpPane,
    interaction::CommandDialog,
    keys::{Action, Binding, DefaultBindings, Key, Keymap},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec},
    ratatui::layout::Size,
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
            widget: Default::default(),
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
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(
        ActionDefinition::from(
            Command::new("quit", "Quit myrsweeper", Action::Custom("quit")).aliases(&["q", "q!"]),
        )
        .shortcut(Shortcut::new(vec![Key::char('q')])),
    );
    actions.define(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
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

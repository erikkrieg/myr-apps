use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::{Context, Kind, Mode},
    keys::{Action, DefaultBindings, Key, Keymap},
    layout,
};

pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let actions = catalog(has_config, screen);
    let keymap = keymap(&actions, screen)?;
    Ok(layout::ScreenSetup::new(actions, keymap))
}
pub fn catalog(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut catalog = ActionCatalog::default();
    let targets = screen.layout().panes();
    let available = |id| targets.iter().any(|p| p.id == id && p.focusable);
    catalog.define(ActionDefinition::from(
        Command::quit().aliases(&["q", "q!"]),
    ));
    let mut pause = Shortcut::new(vec![Key::char(' ')]);
    pause.modes.push(Mode::Visual);
    catalog.define(
        ActionDefinition::new(Action::Custom("pause"), "Pause / resume sampling")
            .command("pause")
            .shortcut(pause),
    );
    if available(HELP) {
        catalog.define(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
    }
    if available(LOGS) {
        catalog.define(ActionDefinition::from(
            Command::new("logs", "Inspect session errors", Action::FocusPane(LOGS))
                .aliases(&["errors"]),
        ));
    }
    for mut binding in PANES.bindings() {
        if let Action::FocusPane(id) = binding.action {
            if !available(id) {
                continue;
            }
            let title = screen
                .pane(id)
                .map(|p| p.title.value.as_str())
                .filter(|t| !t.is_empty())
                .unwrap_or(id.0);
            binding.label = format!("Focus {title}").into();
        }
        catalog.entries.push(binding.into());
    }
    if has_config {
        catalog.entries.extend(layout::edit_actions());
        catalog.define(
            ActionDefinition::new(Action::Custom("reloadConfig"), "Reload user configuration")
                .command("reloadConfig"),
        );
    }
    catalog
}

pub fn hint(context: Context, actions: &ActionCatalog) -> Option<String> {
    let action = match context.mode {
        Mode::Pane => Action::NormalMode,
        Mode::Filter => Action::Accept,
        Mode::Visual => Action::Yank,
        Mode::Normal if context.kind == Kind::Rows => Action::Toggle,
        Mode::Normal if context.kind == Kind::List => Action::Accept,
        Mode::Normal if context.pane == CPU => Action::Down,
        Mode::Normal if context.pane == MEMORY => Action::Custom("pause"),
        _ => return None,
    };
    let entry = actions
        .entries
        .iter()
        .find(|entry| entry.action == action)?;
    let shortcut = entry.shortcuts.first()?;
    let key = shortcut.keys.first()?.label();
    Some(format!("{key} {}", entry.label))
}

pub fn keymap(actions: &ActionCatalog, screen: &layout::ResolvedScreen) -> Result<Keymap, String> {
    let mut bindings = Keymap::defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation]);
    let targets = screen.layout().panes();
    bindings.retain(|binding| match binding.action {
        Action::Help => targets.iter().any(|p| p.id == HELP && p.focusable),
        Action::Commands => targets.iter().any(|p| p.id == COMMANDS && p.focusable),
        _ => true,
    });
    for binding in &mut bindings {
        if binding.action == Action::Commands && !binding.modes.contains(&Mode::Visual) {
            binding.modes.push(Mode::Visual);
        }
        if matches!(binding.action, Action::FocusNext | Action::FocusPrevious)
            && binding.modes.contains(&Mode::Normal)
            && !binding.modes.contains(&Mode::Filter)
        {
            binding.modes.push(Mode::Filter);
        }
    }
    bindings.extend(actions.bindings());
    Keymap::application(bindings)
}

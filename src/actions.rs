use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::Kind,
    keys::{Action, Binding, CommandScope, Key, Keymap, KeymapOptions},
    layout, pane,
};

pub fn catalog(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut catalog = ActionCatalog::default();
    catalog.define(
        ActionDefinition::from(
            Command::new("quit", "Quit monitor", Action::Custom("quit")).aliases(&["q", "q!"]),
        )
        .shortcut(Shortcut::new(vec![Key::char('q')])),
    );
    catalog.define(
        ActionDefinition::new(Action::Custom("pause"), "Pause / resume sampling")
            .command("pause")
            .shortcut(Shortcut::new(vec![Key::char(' ')])),
    );
    catalog.define(pane::panes_action());
    catalog.define(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
    catalog.define(
        ActionDefinition::new(Action::Custom("errors"), "Inspect the last error").command("errors"),
    );
    for mut binding in PANES.bindings() {
        if let Action::FocusPane(id) = binding.action {
            let title = screen
                .pane(id)
                .map(|p| p.title.value.as_str())
                .filter(|t| !t.is_empty())
                .unwrap_or(id.0);
            binding.label = format!("Focus {title}").into();
        }
        catalog.entries.push(binding.into());
    }
    for (key, action, label) in [
        ('j', Action::Down, "Scroll cores down"),
        ('k', Action::Up, "Scroll cores up"),
    ] {
        catalog.entries.push(
            Binding::new(vec![Key::char(key)], action, label)
                .pane(CPU)
                .kind(Kind::Display)
                .command_scope(CommandScope::Pane)
                .into(),
        );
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

pub fn keymap(actions: &ActionCatalog) -> Result<Keymap, String> {
    let bindings = Keymap::standard()
        .into_iter()
        .filter(|b| {
            b.kind != Some(Kind::Rows)
                && !matches!(
                    b.action,
                    Action::Toggle
                        | Action::Visual
                        | Action::Insert
                        | Action::Parent
                        | Action::Back
                        | Action::Forward
                        | Action::Accept
                )
        })
        .chain(actions.bindings())
        .collect();
    Keymap::with_options(
        bindings,
        KeymapOptions {
            counted_motions: false,
        },
    )
}

use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::{Kind, Mode},
    help::HelpPane,
    interaction::CommandDialog,
    keys::{Action, Binding, DefaultBindings, Key, Keymap, KeymapOptions},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec},
    ratatui::layout::Size,
};
use std::error::Error;
pub fn definition() -> Result<ApplicationDefinition, Box<dyn Error>> {
    let mut panes = Vec::new();
    for (id, kind, minimum) in [
        (CANVAS, Kind::Display, Size::new(16, 8)),
        (TOOLS, Kind::Rows, Size::new(16, 5)),
        (PALETTE, Kind::Rows, Size::new(16, 10)),
        (PRESETS, Kind::Rows, Size::new(22, 7)),
        (BRUSH, Kind::Input, Size::new(24, 12)),
        (RESIZE, Kind::Input, Size::new(24, 12)),
        (COLOR_PICKER, Kind::Input, Size::new(24, 14)),
        (SAVE_FILE, Kind::Input, Size::new(24, 10)),
        (OPEN_FILE, Kind::Rows, Size::new(24, 6)),
        (EXPORT_FILE, Kind::Input, Size::new(24, 10)),
        (UNSAVED, Kind::Rows, Size::new(24, 8)),
        (OVERWRITE, Kind::Rows, Size::new(24, 8)),
    ] {
        panes.push(PaneSpec {
            name: id.0.to_owned().into(),
            id,
            kind,
            minimum,
            widget: if matches!(
                id,
                BRUSH | RESIZE | COLOR_PICKER | SAVE_FILE | OPEN_FILE | EXPORT_FILE
            ) {
                myr::form::FormSettings::layout_settings()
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
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(
        ActionDefinition::from(
            Command::new("quit", "Quit Myr Paint", Action::Custom("quit")).aliases(&["q"]),
        )
        .shortcut(Shortcut::new(vec![Key::char('q')])),
    );
    actions.define(ActionDefinition::from(
        Command::new(
            "forceQuit",
            "Discard unsaved work and quit",
            Action::Custom("forceQuit"),
        )
        .aliases(&["q!"]),
    ));
    actions.define(
        ActionDefinition::from(
            Command::new("w", "Save editable document", Action::Save).aliases(&["save"]),
        )
        .shortcut(Shortcut::new(vec![Key::ctrl('s')])),
    );
    actions.define(ActionDefinition::from(Command::new(
        "wq",
        "Save editable document and quit",
        Action::SaveClose,
    )));
    actions.define(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
    actions.define(ActionDefinition::new(Action::Custom("new"), "New file").command("new"));
    for (id, name, label) in [
        (SAVE_FILE, "saveAs", "Save editable document as"),
        (OPEN_FILE, "openFile", "Open editable document"),
        (EXPORT_FILE, "export", "Export PNG, JPEG or SVG"),
        (BRUSH, "brush", "Set brush size and shape"),
        (RESIZE, "resize", "Resize canvas"),
        (COLOR_PICKER, "newColor", "Add a custom drawing color"),
        (PRESETS, "palette", "Choose a drawing palette"),
    ] {
        actions.define(ActionDefinition::new(Action::FocusPane(id), label).command(name));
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
    Keymap::with_options(
        bindings,
        KeymapOptions {
            counted_motions: true,
        },
    )
}

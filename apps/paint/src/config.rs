use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::Kind,
    form::FormSettings,
    keys::{Action, DefaultBindings, Key, Keymap, KeymapOptions},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec},
    render::Size,
};

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let form = |id, kind, minimum| {
        PaneSpec::new(id, kind, minimum).with_settings(FormSettings::layout_settings())
    };
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            PaneSpec::new(CANVAS, Kind::Display, Size::new(16, 8)),
            PaneSpec::new(TOOLS, Kind::Rows, Size::new(16, 5)),
            PaneSpec::new(PALETTE, Kind::Rows, Size::new(16, 10)),
            PaneSpec::new(PRESETS, Kind::Rows, Size::new(22, 7)),
            form(BRUSH, Kind::Input, Size::new(24, 12)),
            form(RESIZE, Kind::Input, Size::new(24, 12)),
            form(COLOR_PICKER, Kind::Input, Size::new(24, 14)),
            form(SAVE_FILE, Kind::Input, Size::new(24, 10)),
            form(OPEN_FILE, Kind::Rows, Size::new(24, 6)),
            form(EXPORT_FILE, Kind::Input, Size::new(24, 10)),
            PaneSpec::new(UNSAVED, Kind::Rows, Size::new(24, 8)),
            PaneSpec::new(OVERWRITE, Kind::Rows, Size::new(24, 8)),
        ],
    )?;
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let actions = actions(has_config, screen);
    let keymap = keymap(&actions)?;
    let initial = if screen.name() == "documents" {
        OPEN_FILE
    } else {
        CANVAS
    };
    Ok(layout::ScreenSetup::new(actions, keymap).focus(initial))
}
pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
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
    actions.add_panes(screen, &PANES);
    actions.add_standard_commands(has_config);
    actions
}
pub fn keymap(actions: &ActionCatalog) -> Result<Keymap, String> {
    Keymap::application_with_options(
        actions.bindings(),
        KeymapOptions {
            counted_motions: true,
        },
    )?
    .with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])
}

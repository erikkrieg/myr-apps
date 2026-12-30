use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::Kind,
    form::FormSettings,
    keys::{Action, Key, KeymapOptions},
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
    )?
    .check_screens(|screen| {
        screen.require_focus([UNSAVED, SAVE_FILE, OVERWRITE])?;
        if screen.name() == "documents" {
            screen.require_focus([OPEN_FILE])?;
        }
        Ok(())
    });
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let actions = actions(has_config, screen);
    let options = KeymapOptions {
        counted_motions: true,
    };
    let initial = if screen.name() == "documents" {
        OPEN_FILE
    } else {
        CANVAS
    };
    Ok(layout::ScreenSetup::standard_with(actions, options, [])?.focus(initial))
}
fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(Command::force_quit().into());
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

#[test]
fn catalog_checks_editor_options_on_every_form() {
    let catalog = definition().unwrap().tooling_catalog("Myr Paint").unwrap();
    catalog.validate().unwrap();
    for pane in [
        BRUSH,
        RESIZE,
        COLOR_PICKER,
        SAVE_FILE,
        OPEN_FILE,
        EXPORT_FILE,
    ] {
        let input = format!("pane {} {{ editor: {{ open: 'unknown' }} }}", pane.0);
        let document = layout::parse("ui.myr", &input).unwrap();
        assert!(catalog.resolve(&document).is_err(), "{input}");
    }
}

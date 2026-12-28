use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::Kind,
    keys::{Action, BindingGroup, CommandScope, Key, KeymapOptions},
    layout::{self, ApplicationDefinition, PaneCatalog, PaneSpec},
    render::Size,
    table::TableOptions,
    text::TextSettings,
};

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let minimum = Size::new(22, 6);
    let options = TableOptions {
        activate: true,
        ..Default::default()
    };
    let table =
        |id| PaneSpec::new(id, Kind::Rows, minimum).with_settings(options.filter_sort_settings());
    let text = |id| {
        PaneSpec::new(id, Kind::Display, minimum)
            .with_settings(TextSettings::default().layout_settings())
    };
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            table(FILES),
            table(BOOKMARKS),
            text(PREVIEW),
            text(DETAILS),
            crate::history::Visits::spec("history", HISTORY),
        ],
    )?;
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

pub fn catalog() -> Result<layout::catalog::Catalog, Box<dyn std::error::Error>> {
    Ok(definition()?.tooling_catalog("Myr Files")?)
}

pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config_path: bool,
) -> Result<layout::ScreenSetup, String> {
    let mut actions = ActionCatalog::default();
    actions.define(ActionDefinition::from(
        Command::quit().aliases(&["q", "q!"]),
    ));
    let files_key = |key| Shortcut {
        pane: Some(FILES),
        ..Shortcut::new(vec![Key::char(key)])
    };
    actions.define(
        ActionDefinition::new(Action::Custom("directoryUp"), "Open parent directory")
            .scope(CommandScope::Screen)
            .group(BindingGroup::ScreenNavigation)
            .command("parent")
            .shortcut(files_key('h')),
    );
    actions.define(
        ActionDefinition::new(Action::Custom("directoryDown"), "Enter selected directory")
            .scope(CommandScope::Pane)
            .shortcut(files_key('l')),
    );
    for (action, label, command, key) in [
        (
            Action::Custom("refresh"),
            "Refresh directory and preview",
            "refresh",
            'r',
        ),
        (
            Action::Custom("hidden"),
            "Toggle hidden files",
            "hidden",
            '.',
        ),
        (
            Action::Custom("bookmark"),
            "Bookmark / unbookmark directory",
            "bookmark",
            'B',
        ),
        (
            Action::Custom("editFile"),
            "Open selected file in $EDITOR",
            "editFile",
            'e',
        ),
    ] {
        actions.define(
            ActionDefinition::new(action, label)
                .scope(CommandScope::Screen)
                .command(command)
                .shortcut(Shortcut::new(vec![Key::char(key)])),
        );
    }
    actions.define(
        ActionDefinition::new(Action::Back, "Previous directory visit")
            .command("back")
            .shortcut(Shortcut::new(vec![Key::ctrl('o')])),
    );
    actions
        .define(ActionDefinition::new(Action::Forward, "Next directory visit").command("forward"));
    actions.define(ActionDefinition::from(
        Command::new("cd", "Open directory path", Action::Custom("cd")).with_arguments(),
    ));
    for (command, label, _) in crate::yank::COMMANDS {
        actions.define(
            ActionDefinition::new(Action::Custom(command), label)
                .scope(CommandScope::Screen)
                .command(command),
        );
    }
    actions.add_panes(screen, &PANES);
    actions.define(
        ActionDefinition::new(Action::FocusPane(HISTORY), "Focus directory history")
            .command("history"),
    );
    actions.add_standard_commands(has_config_path);
    let options = KeymapOptions {
        counted_motions: true,
    };
    Ok(layout::ScreenSetup::standard_with(actions, options, [])?.focus(FILES))
}

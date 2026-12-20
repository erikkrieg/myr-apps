use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::Kind,
    interaction::UtilityPanes,
    keys::{Action, BindingGroup, CommandScope, DefaultBindings, Key, Keymap, KeymapOptions},
    layout::{self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, WidgetSettings},
    render::Size,
    table::TableOptions,
    text::TextSettings,
};
pub fn definition() -> Result<ApplicationDefinition, Box<dyn std::error::Error>> {
    let mut panes = vec![];
    for id in [FILES, BOOKMARKS, PREVIEW, DETAILS] {
        let is_table = matches!(id, FILES | BOOKMARKS);
        panes.push(PaneSpec {
            id,
            name: id.0.to_string().into(),
            kind: if is_table { Kind::Rows } else { Kind::Display },
            minimum: Size::new(22, 6),
            widget: if is_table {
                TableOptions {
                    activate: true,
                    ..Default::default()
                }
                .filter_sort_settings()
            } else {
                WidgetSettings::new(Options::object([("wrap", true.into())]), |v| {
                    v.decode::<TextSettings>()
                })
            },
            defaults: Default::default(),
        });
    }
    panes.push(crate::history::Visits::spec("history", HISTORY));
    panes.extend(UtilityPanes::specs(HELP, COMMANDS));
    Ok(
        layout::parse("app.myr", include_str!("app.myr"))?
            .application(&PaneCatalog::new(panes)?)?,
    )
}

pub fn catalog() -> Result<layout::catalog::Catalog, Box<dyn std::error::Error>> {
    use layout::catalog::{Kind, Setting};

    let mut catalog = definition()?.tooling_catalog("Myr Files")?;
    let boolean = |key: &str, description: &str| Setting {
        path: vec![key.into()],
        kind: Some(Kind::Boolean),
        description: description.into(),
        choices: vec![],
    };
    for pane in &mut catalog.panes {
        match pane.definition.name.value.as_str() {
            "files" | "bookmarks" => pane.settings.extend([
                boolean("filtering", "Allow filtering rows"),
                boolean("sorting", "Allow sorting rows"),
            ]),
            "preview" | "details" => pane.settings.push(boolean("wrap", "Wrap long lines")),
            _ => {}
        }
    }
    Ok(catalog)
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
    let keys = Keymap::application_with_options(
        actions.bindings(),
        KeymapOptions {
            counted_motions: true,
        },
    )?
    .with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])?;
    Ok(layout::ScreenSetup::new(actions, keys).focus(FILES))
}

use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::Kind,
    help::HelpPane,
    interaction::CommandDialog,
    keys::{Action, CommandScope, DefaultBindings, Key, Keymap},
    layout::{self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, WidgetSettings},
    ratatui::layout::Size,
    table::TableOptions,
    text::TextSettings,
};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TableSettings {
    filtering: bool,
    sorting: bool,
}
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
                WidgetSettings::new(
                    Options::object([("filtering", true.into()), ("sorting", true.into())]),
                    |values| {
                        let s: TableSettings = values.decode()?;
                        Ok(TableOptions {
                            filtering: s.filtering,
                            sorting: s.sorting,
                            activate: true,
                            ..Default::default()
                        })
                    },
                )
            } else {
                WidgetSettings::new(Options::object([("wrap", true.into())]), |v| {
                    v.decode::<TextSettings>()
                })
            },
            defaults: Default::default(),
        });
    }
    panes.extend([
        HelpPane::spec("help", HELP),
        CommandDialog::<()>::spec("commands", COMMANDS),
    ]);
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

pub fn actions(has_config: bool, screen: &layout::ResolvedScreen) -> ActionCatalog {
    let mut result = ActionCatalog::default();
    result.define(
        ActionDefinition::from(
            Command::new("quit", "Quit file browser", Action::Custom("quit")).aliases(&["q", "q!"]),
        )
        .shortcut(Shortcut::new(vec![Key::char('q')])),
    );
    for (action, label, command, key) in [
        (Action::Parent, "Open parent directory", "parent", 'h'),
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
            'H',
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
        result.define(
            ActionDefinition::new(action, label)
                .scope(CommandScope::Screen)
                .command(command)
                .shortcut(Shortcut::new(vec![Key::char(key)])),
        );
    }
    result.define(
        ActionDefinition::new(Action::Back, "Previous directory visit")
            .command("back")
            .shortcut(Shortcut::new(vec![Key::ctrl('o')])),
    );
    result
        .define(ActionDefinition::new(Action::Forward, "Next directory visit").command("forward"));
    result.define(ActionDefinition::from(
        Command::new("cd", "Open directory path", Action::Custom("cd")).with_arguments(),
    ));
    result.define(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
    for mut binding in PANES.bindings() {
        if let Action::FocusPane(id) = binding.action {
            binding.label = format!(
                "Focus {}",
                screen
                    .pane(id)
                    .map(|s| s.title.value.as_str())
                    .unwrap_or(id.0)
            )
            .into();
        }
        result.entries.push(binding.into());
    }
    if has_config {
        result.entries.extend(layout::edit_actions());
    }
    result
}
pub fn keymap(actions: &ActionCatalog) -> Result<Keymap, String> {
    let mut bindings = Keymap::defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation]);
    bindings.extend(actions.bindings());
    bindings.push(
        myr::keys::Binding::new(vec![Key::ctrl('c')], Action::Custom("quit"), "Quit").modes(&[
            myr::focus::Mode::Normal,
            myr::focus::Mode::Visual,
            myr::focus::Mode::Filter,
            myr::focus::Mode::Insert,
            myr::focus::Mode::Command,
            myr::focus::Mode::Pane,
        ]),
    );
    Keymap::new(bindings)
}

pub fn screen_setup(
    screen: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let actions = actions(has_config, screen);
    let keymap = keymap(&actions)?;
    Ok(layout::ScreenSetup::new(actions, keymap).focus(FILES))
}

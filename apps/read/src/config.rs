use crate::{reader, views::*};
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    event::KeyCode,
    focus::{Kind, Mode},
    keys::{Action, BindingGroup, CommandScope, DefaultBindings, Key},
    layout::{self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, WidgetSettings},
    render::Size,
    table::TableOptions,
};

pub const LIST_MIN: Size = Size::new(20, 8);
pub const PAGE_MIN: Size = Size::new(20, 6);

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let list = |id| {
        let options = TableOptions {
            sorting: id == DOCUMENTS,
            activate: true,
            ..Default::default()
        };
        PaneSpec::new(id, Kind::Rows, LIST_MIN).with_settings(options.filter_sort_settings())
    };
    let guide = WidgetSettings::new(Options::default(), |_| Ok(()));
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            list(DOCUMENTS),
            list(CONTENTS),
            PaneSpec::new(PAGE, Kind::Display, PAGE_MIN).with_settings(page_settings()),
            PaneSpec::new(GUIDE, Kind::Display, Size::new(20, 5)).with_settings(guide),
        ],
    )?
    .check_screens(|screen| match screen.name() {
        "reader" => screen.allow_only(&[PAGE, CONTENTS, GUIDE, HELP, COMMANDS]),
        "library" => screen.allow_only(&[DOCUMENTS, CONTENTS, GUIDE, HELP, COMMANDS]),
        _ => Ok(()),
    });
    layout::parse("app.myr", include_str!("app.myr"))?.application(&panes)
}

fn page_settings() -> WidgetSettings {
    let width = reader::Settings::default().max_width;
    let defaults = Options::object([(
        "maxWidth",
        Options::new(layout::Value::Number(width.to_string())),
    )]);
    WidgetSettings::new(defaults, |options| {
        let settings: reader::Settings = options.decode()?;
        if !(20..=240).contains(&settings.max_width) {
            return Err(options.error("maxWidth must be between 20 and 240"));
        }
        Ok(settings)
    })
}
fn actions(reader: bool, has_config: bool) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(ActionDefinition::from(
        Command::quit().aliases(&["q", "q!"]),
    ));
    for (action, label, command, key) in [
        (Action::Back, "Previous visit", "back", Key::ctrl('o')),
        (Action::Forward, "Next visit", "forward", Key::ctrl('f')),
        (
            Action::Custom("library"),
            "Open library",
            "library",
            Key::char('b'),
        ),
    ] {
        actions.define(
            ActionDefinition::new(action, label)
                .command(command)
                .shortcut(Shortcut {
                    modes: vec![Mode::Normal, Mode::Pane],
                    ..Shortcut::new(vec![key])
                }),
        );
    }
    if reader {
        #[cfg(feature = "kitty")]
        if myr::graphics::Mode::detect().is_available() {
            actions.define(
                ActionDefinition::new(Action::Custom("arcane"), "Toggle the arcane theme (Kitty)")
                    .command("arcane"),
            );
        }
        let page_key = |key| Shortcut {
            modes: vec![Mode::Normal, Mode::Pane],
            pane: Some(PAGE),
            ..Shortcut::new(vec![key])
        };
        for (command, label, key, alternate) in [
            ("previousPage", "Previous page", 'h', KeyCode::PageUp),
            ("nextPage", "Next page", 'l', KeyCode::PageDown),
        ] {
            actions.define(
                ActionDefinition::new(Action::Custom(command), label)
                    .scope(CommandScope::Pane)
                    .group(BindingGroup::Movement)
                    .command(command)
                    .shortcut(page_key(Key::code(alternate)))
                    .shortcut(page_key(Key::char(key))),
            );
        }
        actions.define(
            ActionDefinition::new(Action::FocusPane(CONTENTS), "Document contents")
                .command("contents")
                .shortcut(Shortcut {
                    modes: vec![Mode::Normal, Mode::Pane],
                    ..Shortcut::new(vec![Key::char('c')])
                }),
        );
    }
    actions.add_standard_commands(has_config);
    actions
}

pub fn screen_setup(
    route: &crate::routes::Location,
    _: &layout::ResolvedScreen,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let reader = matches!(route, crate::routes::Location::Document(..));
    let actions = actions(reader, has_config);
    layout::ScreenSetup::standard_with(
        actions,
        Default::default(),
        [DefaultBindings::ScreenNavigation],
    )
}

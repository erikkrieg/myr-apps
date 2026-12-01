use crate::{reader, views::*};
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    crossterm::event::KeyCode,
    focus::{Kind, Mode},
    help::HelpPane,
    interaction::CommandDialog,
    keys::{Action, CommandScope, DefaultBindings, Key, Keymap},
    layout::{self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, WidgetSettings},
    ratatui::layout::Size,
    table::TableOptions,
};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TableSettings {
    filtering: bool,
    sorting: bool,
}
pub fn definition() -> Result<ApplicationDefinition, Box<dyn std::error::Error>> {
    let tables = [DOCUMENTS, CONTENTS].into_iter().map(|id| PaneSpec {
        id,
        name: id.0.to_string().into(),
        kind: Kind::Rows,
        minimum: Size::new(20, 5),
        widget: WidgetSettings::new(
            Options::object([
                ("filtering", true.into()),
                ("sorting", (id == DOCUMENTS).into()),
            ]),
            |o| {
                let v: TableSettings = o.decode()?;
                Ok(TableOptions {
                    filtering: v.filtering,
                    sorting: v.sorting,
                    activate: true,
                    ..Default::default()
                })
            },
        ),
        defaults: Default::default(),
    });
    let mut panes: Vec<_> = tables.collect();
    panes.extend([
        PaneSpec {
            id: PAGE,
            name: PAGE.0.to_string().into(),
            kind: Kind::Display,
            minimum: Size::new(20, 6),
            widget: WidgetSettings::new(
                Options::object([("maxWidth", Options::new(layout::Value::Number("92".into())))]),
                |o| {
                    let s: reader::Settings = o.decode()?;
                    if !(20..=240).contains(&s.max_width) {
                        return Err(o.error("maxWidth must be between 20 and 240"));
                    }
                    Ok(s)
                },
            ),
            defaults: Default::default(),
        },
        PaneSpec {
            id: GUIDE,
            name: GUIDE.0.to_string().into(),
            kind: Kind::Display,
            minimum: Size::new(20, 5),
            widget: WidgetSettings::new(Options::object([] as [(&str, Options); 0]), |_| Ok(())),
            defaults: Default::default(),
        },
        HelpPane::spec("help", HELP),
        CommandDialog::<()>::spec("commands", COMMANDS),
    ]);
    Ok(
        layout::parse("app.myr", include_str!("app.myr"))?
            .application(&PaneCatalog::new(panes)?)?,
    )
}
pub fn actions(reader: bool, has_config: bool) -> ActionCatalog {
    let mut actions = ActionCatalog::default();
    actions.define(
        ActionDefinition::from(
            Command::new("quit", "Quit myread", Action::Custom("quit")).aliases(&["q", "q!"]),
        )
        .shortcut(Shortcut {
            modes: vec![Mode::Normal, Mode::Pane],
            ..Shortcut::new(vec![Key::char('q')])
        }),
    );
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
        for (action, label, command, key, pagekey) in [
            (
                Action::Custom("previousPage"),
                "Previous page",
                "previousPage",
                'h',
                KeyCode::PageUp,
            ),
            (
                Action::Custom("nextPage"),
                "Next page",
                "nextPage",
                'l',
                KeyCode::PageDown,
            ),
        ] {
            actions.define(
                ActionDefinition::new(action, label)
                    .scope(CommandScope::Screen)
                    .command(command)
                    .shortcut(Shortcut {
                        modes: vec![Mode::Pane],
                        pane: Some(PAGE),
                        ..Shortcut::new(vec![Key::char(key)])
                    })
                    .shortcut(Shortcut {
                        modes: vec![Mode::Normal, Mode::Pane],
                        pane: Some(PAGE),
                        ..Shortcut::new(vec![Key::code(pagekey)])
                    }),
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
    actions.define(ActionDefinition::new(Action::Help, "Contextual help").command("help"));
    if has_config {
        actions.entries.extend(layout::edit_actions());
    }
    actions
}
pub fn keymap(actions: &ActionCatalog, reader: bool) -> Result<Keymap, String> {
    let mut bindings = Keymap::defaults([
        DefaultBindings::Common,
        DefaultBindings::PaneNavigation,
        DefaultBindings::ScreenNavigation,
    ]);
    if reader {
        bindings.retain(|b| {
            !(b.modes.contains(&Mode::Pane)
                && matches!(b.keys.as_slice(),[k] if *k==Key::char('h')||*k==Key::char('l')))
        });
    }
    bindings.extend(actions.bindings());
    bindings.push(
        myr::keys::Binding::new(vec![Key::ctrl('c')], Action::Custom("quit"), "Quit").modes(&[
            Mode::Normal,
            Mode::Pane,
            Mode::Insert,
            Mode::Filter,
            Mode::Visual,
            Mode::Command,
        ]),
    );
    Keymap::new(bindings)
}

pub fn screen_setup(
    route: &crate::routes::Location,
    has_config: bool,
) -> Result<layout::ScreenSetup, String> {
    let reader = matches!(route, crate::routes::Location::Document(..));
    let actions = actions(reader, has_config);
    let keymap = keymap(&actions, reader)?;
    Ok(layout::ScreenSetup::new(actions, keymap))
}

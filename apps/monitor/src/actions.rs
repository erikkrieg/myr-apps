use crate::views::*;
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    focus::{Context, Kind, Mode, NavigationKeys, PaneId},
    keys::{Action, DefaultBindings, Key, Keymap},
    layout,
    render::Line,
    theme::Theme,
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
    if screen.name() == "monitor" {
        catalog.define(
            ActionDefinition::new(Action::Custom("processes"), "Show processes")
                .command("processes")
                .shortcut(Shortcut::new(vec![Key::char('P')])),
        );
    } else {
        catalog.define(ActionDefinition::from(Command::new(
            "back",
            "Return to the previous view",
            Action::Back,
        )));
    }
    let mut pause = Shortcut::new(vec![Key::char(' ')]);
    pause.modes.push(Mode::Visual);
    catalog.define(
        ActionDefinition::new(Action::Custom("pause"), "Pause / resume sampling")
            .command("pause")
            .shortcut(pause),
    );
    if available(LOGS) {
        catalog.define(ActionDefinition::from(
            Command::new("logs", "Inspect session errors", Action::FocusPane(LOGS))
                .aliases(&["errors"]),
        ));
    }
    catalog.add_panes(screen, &PANES);
    catalog.add_standard_commands(has_config);
    catalog.entries.retain(|entry| match entry.action {
        Action::Help => available(HELP),
        Action::FocusPane(id) => available(id),
        _ => true,
    });
    if has_config {
        catalog.define(
            ActionDefinition::new(Action::Custom("reloadConfig"), "Reload user configuration")
                .command("reloadConfig"),
        );
    }
    catalog
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RowState {
    selected: bool,
    marked: bool,
}
impl RowState {
    pub fn from_view(views: &Views, pane: PaneId) -> Self {
        let rows = views.table(pane).map(|table| &table.session.picker.rows);
        Self {
            selected: rows.is_some_and(|rows| rows.current().is_some()),
            marked: rows.is_some_and(|rows| !rows.marked().is_empty()),
        }
    }
}

pub fn hints(
    context: Context,
    actions: &ActionCatalog,
    theme: Theme,
    history: bool,
    rows: RowState,
    navigation: NavigationKeys,
) -> Vec<Line<'static>> {
    let mut hints = Vec::new();
    let mut hint = |action, label: &str| {
        if let Some(key) = actions.hint_key(action) {
            hints.push(theme.hint_line(&[(&key, label)]));
        }
    };
    match context.mode {
        Mode::Pane => hint(Action::NormalMode, "Enter focused pane"),
        Mode::Filter => hint(Action::Accept, "Accept filter"),
        Mode::Visual => hint(Action::Yank, "copy rows"),
        Mode::Normal if context.kind == Kind::List => hint(Action::Accept, "choose"),
        Mode::Normal => {
            match context.pane {
                CPU => hint(Action::Accept, "rank by CPU"),
                MEMORY => hint(Action::Accept, "rank by memory"),
                DISKS | NETWORK | PROCESSES if rows.selected => hint(Action::Accept, "details"),
                DISKS | NETWORK | PROCESSES | DETAILS => (),
                _ => return hints,
            }
            if rows.marked {
                hint(Action::Escape, "clear marks");
            } else if matches!(context.pane, PROCESSES | DETAILS)
                && navigation == NavigationKeys::EscapeEnter
            {
                hint(Action::Back, "back");
            } else if matches!(context.pane, PROCESSES | DETAILS) {
                hint(Action::Escape, "back");
            } else {
                hint(Action::Custom("processes"), "processes");
            }
            match context.pane {
                CPU => hint(Action::Down, "Scroll cores down"),
                DISKS | NETWORK | PROCESSES if rows.selected => hint(Action::Toggle, "Toggle mark"),
                DISKS | NETWORK | PROCESSES => hint(Action::Filter, "filter"),
                _ => hint(Action::Custom("pause"), "pause / resume"),
            }
            if history && context.pane != DISKS {
                hint(Action::Custom("graphics"), "toggle graphs");
            }
        }
        _ => (),
    }
    hints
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

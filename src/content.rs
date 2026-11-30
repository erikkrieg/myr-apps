use crate::{WidgetMessage, metrics::Model, views::*};
use myr::{focus::PaneId, help::HelpPane, interaction::CommandDialog, widget::WidgetRef};

pub fn select<'a>(
    pane: PaneId,
    help: &'a mut HelpPane,
    commands: &'a mut CommandDialog,
    views: &'a mut Views,
    model: &'a Model,
    history_seconds: f64,
) -> WidgetRef<'a, WidgetMessage> {
    match pane {
        HELP => WidgetRef::new(help, WidgetMessage::Action),
        COMMANDS => WidgetRef::new(commands, WidgetMessage::Command),
        id => WidgetRef::new(
            MetricWidget {
                id,
                model,
                views,
                history_seconds,
            },
            |_| WidgetMessage::Selection,
        ),
    }
}

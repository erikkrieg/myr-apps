use crate::{WidgetMessage, metrics::Model, views::*};
use myr::{focus::PaneId, interaction::UtilityPanes, logs::LogPane, widget::WidgetRef};

pub fn select<'a>(
    pane: PaneId,
    utilities: &'a mut UtilityPanes,
    logs: &'a mut LogPane,
    views: &'a mut Views,
    model: &'a Model,
    history_seconds: f64,
) -> WidgetRef<'a, WidgetMessage> {
    if let Some(widget) = utilities.widget(pane) {
        return WidgetRef::new(widget, WidgetMessage::Utility);
    }
    if pane == LOGS {
        return WidgetRef::new(logs, WidgetMessage::Log);
    }
    WidgetRef::new(
        MetricWidget {
            id: pane,
            model,
            views,
            history_seconds,
        },
        |_| WidgetMessage::Selection,
    )
}

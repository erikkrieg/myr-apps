use crate::{WidgetMessage, metrics::Model, views::*};
use myr::{focus::PaneId, interaction::UtilityPanes, widget::WidgetRef};

pub fn select<'a>(
    pane: PaneId,
    utilities: &'a mut UtilityPanes,
    views: &'a mut Views,
    model: &'a Model,
    history_seconds: f64,
) -> WidgetRef<'a, WidgetMessage> {
    if let Some(widget) = utilities.widget(pane) {
        return WidgetRef::new(widget, WidgetMessage::Utility);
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

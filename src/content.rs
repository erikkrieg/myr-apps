use crate::{WidgetMessage, metrics::Model, views::*};
use myr::{
    actions::ActionCatalog,
    focus::{Context, PaneId},
    keys::Action,
    layout::PaneWidgets,
    logs::LogPane,
    pane::{Pane, PaneRender},
    widget::WidgetRef,
};

pub(super) struct Widgets<'a> {
    pub logs: &'a mut LogPane,
    pub views: &'a mut Views,
    pub model: &'a Model,
    pub history_seconds: f64,
}

impl PaneWidgets for Widgets<'_> {
    type Message = WidgetMessage;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, WidgetMessage> {
        if id == LOGS {
            return WidgetRef::new(&mut *self.logs, WidgetMessage::Log);
        }
        WidgetRef::new(
            MetricWidget {
                id,
                model: self.model,
                views: self.views,
                history_seconds: self.history_seconds,
            },
            |_| WidgetMessage::Selection,
        )
    }

    fn decorate<'a>(&mut self, render: PaneRender, mut pane: Pane<'a>) -> Pane<'a> {
        if render.id == LOGS {
            pane.controls = self.logs.controls(render.presentation.theme);
        }
        pane
    }

    fn filter_actions(&self, context: Context, actions: &mut ActionCatalog) {
        if matches!(context.pane, CPU | MEMORY | DISKS | NETWORK) {
            actions
                .entries
                .retain(|entry| !matches!(entry.action, Action::Left | Action::Right));
        }
    }
}

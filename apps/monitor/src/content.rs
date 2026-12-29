use crate::{WidgetMessage, metrics::Model, routes::Page, views::*};
use myr::{
    actions::Availability,
    focus::{Context, PaneId},
    keys::Action,
    layout::PaneWidgets,
    logs::LogPane,
    pane::{Pane, PaneRender},
    widget::WidgetRef,
};

pub(super) struct Widgets<'a> {
    pub page: &'a Page,
    pub logs: &'a mut LogPane,
    pub views: &'a mut Views,
    pub model: &'a Model,
    pub history_seconds: f64,
}

impl PaneWidgets for Widgets<'_> {
    type Message = WidgetMessage;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, WidgetMessage> {
        if id == LOGS {
            return WidgetRef::retained(self.logs, WidgetMessage::Log);
        }
        WidgetRef::view(
            MetricWidget {
                id,
                page: self.page,
                model: self.model,
                views: self.views,
                history_seconds: self.history_seconds,
            },
            move |row| WidgetMessage::Inspect(id, row),
        )
    }

    fn decorate<'a>(&mut self, render: PaneRender, mut pane: Pane<'a>) -> Pane<'a> {
        if render.id == LOGS {
            pane.controls = self.logs.controls(render.presentation.theme);
        }
        pane
    }

    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        |context, action| match (context.pane, action) {
            (
                CPU | MEMORY | DISKS | NETWORK | PROCESSES | DETAILS,
                Action::Left | Action::Right,
            ) => Availability::Hidden,
            _ => Availability::Available,
        }
    }
}

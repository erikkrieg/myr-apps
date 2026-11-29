use crate::{WidgetMessage, metrics::Model, views::*};
use myr::{
    focus::{Context, Focus, PaneId},
    help::HelpPane,
    interaction::{ActiveInput, CommandDialog, InputDispatcher, InputResult},
    pane::PaneHost,
    widget::Event,
};
use std::time::Instant;

pub enum Content<'a> {
    Help(&'a mut HelpPane),
    Commands(&'a mut CommandDialog),
    Metrics(MetricWidget<'a>),
}
impl<'a> Content<'a> {
    pub fn select(
        pane: PaneId,
        help: &'a mut HelpPane,
        commands: &'a mut CommandDialog,
        views: &'a mut Views,
        model: &'a Model,
        history_seconds: f64,
    ) -> Self {
        match pane {
            HELP => Self::Help(help),
            COMMANDS => Self::Commands(commands),
            id => Self::Metrics(MetricWidget {
                id,
                model,
                views,
                show_history: true,
                history_seconds,
            }),
        }
    }
    pub fn context(&self, host: Context) -> Context {
        match self {
            Self::Help(widget) => InputDispatcher::context_for(host, widget),
            Self::Commands(widget) => InputDispatcher::context_for(host, widget),
            Self::Metrics(widget) => InputDispatcher::context_for(host, widget),
        }
    }
    pub fn active(&self, input: &InputDispatcher, host: Context) -> Result<ActiveInput, String> {
        match self {
            Self::Help(widget) => input.active_for(host, widget),
            Self::Commands(widget) => input.active_for(host, widget),
            Self::Metrics(widget) => input.active_for(host, widget),
        }
    }
    pub fn event(
        &mut self,
        input: &mut InputDispatcher,
        host: &mut PaneHost<()>,
        focus: &mut Focus,
        event: Event,
        now: Instant,
    ) -> Result<InputResult<WidgetMessage>, String> {
        match self {
            Self::Help(widget) => input
                .event(host, focus, widget, event, now)
                .map(|r| r.map_message(WidgetMessage::Action)),
            Self::Commands(widget) => input
                .event(host, focus, widget, event, now)
                .map(|r| r.map_message(WidgetMessage::Command)),
            Self::Metrics(widget) => input
                .event(host, focus, widget, event, now)
                .map(|r| r.map_message(|_| WidgetMessage::Selection)),
        }
    }
}

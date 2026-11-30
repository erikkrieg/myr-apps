use crate::{WidgetMessage, metrics::Model, views::*};
use myr::{
    focus::PaneId,
    interaction::UtilityPanes,
    layout::{ConfigSession, Error, ResolvedScreen},
    logs::LogPane,
    widget::WidgetRef,
};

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

pub fn configure(
    screen: &ResolvedScreen,
    utilities: &mut UtilityPanes,
    logs: &mut LogPane,
    views: &mut Views,
    model: &Model,
    history_seconds: f64,
) -> Result<(), Error> {
    for (id, pane) in screen.panes() {
        if !ConfigSession::owns_pane(id) {
            pane.widget
                .validate(&select(id, utilities, logs, views, model, history_seconds))?;
        }
    }
    for (id, pane) in screen.panes() {
        if !ConfigSession::owns_pane(id) {
            pane.widget.configure(&mut select(
                id,
                utilities,
                logs,
                views,
                model,
                history_seconds,
            ))?;
        }
    }
    Ok(())
}

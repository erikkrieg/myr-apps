use crate::{WidgetMessage, metrics::Model, views::*};
use myr::{
    actions::ActionCatalog,
    focus::{Context, PaneId},
    interaction::UtilityPanes,
    keys::Action,
    layout::{ConfigSession, Error, PaneWidgets, ResolvedScreen},
    logs::LogPane,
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

    fn filter_actions(&self, context: Context, actions: &mut ActionCatalog) {
        if matches!(context.pane, CPU | MEMORY | DISKS | NETWORK) {
            actions
                .entries
                .retain(|entry| !matches!(entry.action, Action::Left | Action::Right));
        }
    }
}

impl Widgets<'_> {
    pub fn configure(
        &mut self,
        screen: &ResolvedScreen,
        utilities: &mut UtilityPanes,
    ) -> Result<(), Error> {
        let panes = || {
            screen
                .panes()
                .filter(|(id, _)| !ConfigSession::owns_pane(*id))
        };
        for (id, pane) in panes() {
            if let Some(widget) = utilities.widget(id) {
                pane.widget.validate(&widget)?;
            } else {
                pane.widget.validate(&self.select(id))?;
            }
        }
        for (id, pane) in panes() {
            if let Some(mut widget) = utilities.widget(id) {
                pane.widget.configure(&mut widget)?;
            } else {
                pane.widget.configure(&mut self.select(id))?;
            }
        }
        Ok(())
    }
}

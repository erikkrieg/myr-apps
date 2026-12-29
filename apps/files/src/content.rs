use crate::{header::PathBar, routes::Directory, views::*, yank};
use myr::{
    actions::ActionCatalog,
    focus::{Context, Mode, PaneId},
    history::HistoryResult,
    keys::Action,
    layout::PaneWidgets,
    loading::LoadStatus,
    navigation::HistoryEntryId,
    pane::{Footer, Pane, PaneRender},
    table::TableWidget,
    theme::Role,
    widget::WidgetRef,
};
use std::{path::PathBuf, time::Instant};

pub enum Message {
    Open(PathBuf),
    History(HistoryResult<HistoryEntryId>),
}

pub struct Widgets<'a> {
    pub directory: &'a Directory,
    pub state: &'a mut DirectoryView,
    pub path_bar: &'a mut PathBar,
    pub graphics: bool,
    pub bookmarks: &'a mut TableWidget<PathBuf>,
    pub history: &'a mut crate::history::Visits,
}

impl PaneWidgets for Widgets<'_> {
    type Message = Message;

    fn configure_when_omitted(&self, id: PaneId) -> bool {
        matches!(id, FILES | BOOKMARKS | HISTORY)
    }

    fn filter_actions(&self, context: Context, actions: &mut ActionCatalog) {
        actions.entries.retain_mut(|entry| {
            if context.pane == FILES
                && context.mode == Mode::Normal
                && entry.action == Action::Accept
            {
                entry.label = "Enter directory or open file with default app".into();
            }
            if entry.action == Action::Yank {
                entry.label = match context.pane {
                    FILES | BOOKMARKS => "Copy absolute paths",
                    PREVIEW => "Copy original file contents",
                    DETAILS => "Copy full details",
                    _ => return true,
                }
                .into();
            }
            if let Action::Custom(name) = entry.action
                && yank::COMMANDS
                    .iter()
                    .any(|(command, _, _)| name == *command)
            {
                return yank::Target::resolve(context.pane, entry.action).is_some();
            }
            true
        });
    }

    fn decorate<'a>(&mut self, render: PaneRender, mut pane: Pane<'a>) -> Pane<'a> {
        let PaneRender { id, presentation } = render;
        let theme = presentation.theme;
        let state = &self.state;
        let status = match id {
            FILES => LoadStatus::for_resource(&state.listing),
            PREVIEW => LoadStatus::for_resource(&state.preview),
            _ => None,
        };
        if let Some(status) = status {
            pane = pane.title_right(status.line(Instant::now(), theme));
        }
        match id {
            FILES => {
                let row = pane.controls_area(presentation.area);
                pane = pane.controls(self.path_bar.line(&self.directory.0, row, theme));
                if let Some(error) = state.listing.error() {
                    pane = pane.footer(Footer::new(theme.line(error.to_owned(), Role::Negative)));
                }
            }
            HISTORY if presentation.active || !self.history.query().is_empty() => {
                if let Some(filter) = self.history.controls(theme) {
                    pane = pane.title_right(filter);
                }
            }
            #[cfg(feature = "kitty")]
            PREVIEW if self.graphics => {
                if let Some(crate::preview::Preview::Image(picture)) = state.preview.value()
                    && picture.pixels.is_some()
                {
                    pane = pane.title_right(theme.line(picture.label.clone(), Role::Muted));
                }
            }
            _ => {}
        }
        pane
    }

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            HISTORY => WidgetRef::new(&mut *self.history, Message::History),
            BOOKMARKS => WidgetRef::new(&mut *self.bookmarks, Message::Open),
            FILES => WidgetRef::new(&mut self.state.files, |path| {
                Message::Open(path.to_path_buf())
            }),
            id => self.state.content(id, self.graphics).configure_on_select(),
        }
    }
}

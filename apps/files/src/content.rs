use crate::{views::*, yank};
use myr::{
    actions::ActionCatalog,
    focus::{Context, Mode, PaneId},
    history::HistoryResult,
    keys::Action,
    layout::PaneWidgets,
    navigation::HistoryEntryId,
    table::TableWidget,
    widget::WidgetRef,
};
use std::path::PathBuf;

pub enum Message {
    Open(PathBuf),
    History(HistoryResult<HistoryEntryId>),
}

pub struct Widgets<'a> {
    pub directory: &'a mut DirectoryView,
    pub bookmarks: &'a mut TableWidget<PathBuf>,
    pub history: &'a mut crate::history::Visits,
}

impl PaneWidgets for Widgets<'_> {
    type Message = Message;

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

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            HISTORY => WidgetRef::new(&mut *self.history, Message::History),
            BOOKMARKS => WidgetRef::new(&mut *self.bookmarks, Message::Open),
            FILES => WidgetRef::new(&mut self.directory.files, |path| {
                Message::Open(path.to_path_buf())
            }),
            id => WidgetRef::new(FileView::new(id, self.directory), |never| match never {}),
        }
    }
}

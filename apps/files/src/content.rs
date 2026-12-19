use crate::views::*;
use myr::{
    focus::PaneId, history::HistoryResult, layout::PaneWidgets, navigation::HistoryEntryId,
    table::TableWidget, widget::WidgetRef,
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

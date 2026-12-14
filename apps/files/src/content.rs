use crate::views::*;
use myr::{
    focus::PaneId,
    interaction::{UtilityMessage, UtilityPanes},
    table::TableWidget,
    widget::WidgetRef,
};
use std::path::PathBuf;
pub enum Message {
    Open(PathBuf),
    Utility(UtilityMessage),
}
pub fn select<'a>(
    id: PaneId,
    directory: &'a mut DirectoryView,
    bookmarks: &'a mut TableWidget<PathBuf>,
    utilities: &'a mut UtilityPanes,
) -> WidgetRef<'a, Message> {
    if let Some(widget) = utilities.widget(id) {
        return WidgetRef::new(widget, Message::Utility);
    }
    match id {
        BOOKMARKS => WidgetRef::new(bookmarks, Message::Open),
        FILES => WidgetRef::new(&mut directory.files, |path| {
            Message::Open(path.to_path_buf())
        }),
        id => WidgetRef::new(FileText::new(id, directory), |never| match never {}),
    }
}

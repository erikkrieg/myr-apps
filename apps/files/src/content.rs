use crate::views::*;
use myr::{focus::PaneId, layout::PaneWidgets, table::TableWidget, widget::WidgetRef};
use std::path::PathBuf;

pub struct Widgets<'a> {
    pub directory: &'a mut DirectoryView,
    pub bookmarks: &'a mut TableWidget<PathBuf>,
}

impl PaneWidgets for Widgets<'_> {
    type Message = PathBuf;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, PathBuf> {
        match id {
            BOOKMARKS => WidgetRef::new(&mut *self.bookmarks, |path| path),
            FILES => WidgetRef::new(&mut self.directory.files, |path| path.to_path_buf()),
            id => WidgetRef::new(FileText::new(id, self.directory), |never| match never {}),
        }
    }
}

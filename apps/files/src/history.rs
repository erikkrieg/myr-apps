use crate::{fs, routes::Directory, views::DirectoryView};
use myr::{
    history::{HistoryEntry, HistoryPane},
    navigation::HistoryEntryId,
    screen::Router,
};
use std::path::Path;

pub type Visits = HistoryPane<HistoryEntryId>;

fn visit_label(path: &Path, current: &Path) -> String {
    let Some(name) = path.file_name() else {
        return fs::path_label(path);
    };
    let label = fs::display(name.to_string_lossy());
    if path != current
        && current.file_name() == Some(name)
        && let Some(parent) = path.parent().and_then(Path::file_name)
    {
        format!("{}/{label}/", fs::display(parent.to_string_lossy()))
    } else {
        format!("{label}/")
    }
}

pub fn entries(router: &Router<Directory, DirectoryView>) -> Vec<HistoryEntry<HistoryEntryId>> {
    let here = &router.current().route().0;
    let mut entries: Vec<_> = router
        .history()
        .rev()
        .map(|visit| {
            let path = &visit.screen.route().0;
            let title = visit_label(path, here);
            HistoryEntry {
                id: visit.id,
                title,
                context: String::new(),
                is_current: visit.is_current,
            }
        })
        .collect();
    let current = entries
        .iter()
        .position(|v| v.is_current)
        .expect("Current visit");
    if current > 0 {
        entries[current - 1].context = "Forward".into();
    }
    if current + 1 < entries.len() {
        entries[current + 1].context = "Back".into();
    }
    entries
}

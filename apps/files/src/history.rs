use crate::{fs, routes::Directory, views::DirectoryView};
use myr::{
    Widget,
    event::WidgetEvent,
    history::{HistoryEntry, HistoryPane},
    keys::Action,
    navigation::HistoryEntryId,
    screen::Router,
    theme::Theme,
};
use std::{path::Path, time::Instant};

pub type Visits = HistoryPane<HistoryEntryId>;

fn visit_label(path: &Path, current: &Path, demo_root: Option<&Path>) -> String {
    if Some(path) == demo_root {
        return "/demo".into();
    }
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

pub fn visits(
    router: &Router<Directory, DirectoryView>,
    demo_root: Option<&Path>,
    theme: Theme,
) -> Visits {
    let here = &router.current().route().0;
    let mut entries: Vec<_> = router
        .history()
        .rev()
        .map(|visit| {
            let path = &visit.screen.route().0;
            let title = visit_label(path, here, demo_root);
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
    let has_back = current + 1 < entries.len();
    if has_back {
        entries[current + 1].context = "Back".into();
    }
    let mut pane = Visits::new(entries, theme).expect("Router visit IDs are unique");
    if has_back {
        // Follow Back so a long forward history can't push it below the viewport.
        pane.event(WidgetEvent::Action(Action::Down, 1), Instant::now());
    }
    pane
}

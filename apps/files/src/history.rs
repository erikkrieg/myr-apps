use crate::{
    App, fs,
    routes::Directory,
    views::{DirectoryView, FILES, HISTORY},
};
use myr::{
    Widget,
    actions::ActionCatalog,
    event::WidgetEvent,
    focus::{Context, Mode, NavigationKeys},
    history::{HistoryEntry, HistoryPane},
    keys::Action,
    navigation::HistoryEntryId,
    render::Line,
    screen::Router,
    terminal::Application,
    theme::{Role, Theme},
};
use std::{path::Path, time::Instant};

pub type Visits = HistoryPane<HistoryEntryId>;

pub fn visits(
    router: &Router<Directory, DirectoryView>,
    demo_root: Option<&Path>,
    theme: Theme,
) -> Visits {
    let mut entries: Vec<_> = router
        .history()
        .rev()
        .map(|visit| {
            let path = &visit.screen.route().0;
            let title = if Some(path.as_path()) == demo_root {
                "demo /".to_owned()
            } else if let Some(name) = path.file_name() {
                format!("{}/", fs::display(name.to_string_lossy()))
            } else {
                fs::path_label(path)
            };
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

impl App {
    pub(super) fn header(
        &self,
        context: Context,
        actions: &ActionCatalog,
        width: u16,
    ) -> Vec<Line<'static>> {
        let theme = self.theme();
        let title = theme.line("myr files · ", Role::Strong);
        let mut lines =
            vec![self.with_path(title, &self.router.current().route().0, Role::Strong, width)];
        if let Some(message) = self.error.as_deref().or(self.hint) {
            lines.push(theme.line(message.to_owned(), Role::Negative));
        } else if context.mode == Mode::Normal && context.pane == HISTORY {
            if let Some(&id) = self.history.selected()
                && let Some(visit) = self
                    .router
                    .history()
                    .rev()
                    .find(|v| v.id == id && !v.is_current)
            {
                let hint = theme.hint_line(&[("Enter", "jump to ")]);
                lines.push(self.with_path(hint, &visit.screen.route().0, Role::Text, width));
            }
        } else if context.mode == Mode::Normal
            && context.pane == FILES
            && self.ui.host.floating().is_none()
            && !self.router.current().state.files.overlay_active()
        {
            let mut hint = Line::default();
            if self.ui.runtime.configuration().app().navigation_keys.value
                == NavigationKeys::ShiftHjkl
                && let Some(back) = self
                    .router
                    .history()
                    .rev()
                    .skip_while(|v| !v.is_current)
                    .nth(1)
            {
                let prefix = theme.hint_line(&[("Esc", "back to ")]);
                hint = self.with_path(prefix, &back.screen.route().0, Role::Text, width);
            }
            if !self.screens.focus.areas().any(|(id, _)| id == HISTORY)
                && let Some(key) = actions.hint_key(Action::FocusPane(HISTORY))
            {
                let shortcut = theme.hint_line(&[(&key, "history")]);
                if hint.width() == 0 {
                    hint = shortcut;
                } else if hint.width() + 3 + shortcut.width() <= usize::from(width) {
                    hint.spans.push(theme.span(" · ", Role::Muted));
                    hint.spans.extend(shortcut.spans);
                }
            }
            lines.push(hint);
        }
        lines
    }

    fn with_path(
        &self,
        mut line: Line<'static>,
        path: &Path,
        role: Role,
        width: u16,
    ) -> Line<'static> {
        let label = match self
            .demo_root
            .as_ref()
            .and_then(|root| path.strip_prefix(root).ok())
        {
            Some(relative) if relative.as_os_str().is_empty() => "demo /".into(),
            Some(relative) => format!("demo / {}", fs::path_label(relative)),
            None => fs::path_label(path),
        };
        let available = usize::from(width).saturating_sub(line.width());
        let label = fit_path(&label, available);
        line.spans.push(self.theme().span(label, role));
        line
    }
}

fn fit_path(label: &str, width: usize) -> String {
    if Line::raw(label).width() <= width {
        return label.to_owned();
    }
    let mut suffix = label;
    while let Some((_, rest)) = suffix.split_once(std::path::MAIN_SEPARATOR) {
        suffix = rest;
        if !rest.contains(std::path::MAIN_SEPARATOR) || Line::raw(rest).width() + 2 <= width {
            return myr::table::clip(&Line::raw(format!("…/{rest}")), width).to_string();
        }
    }
    myr::table::clip(&Line::raw(label), width).to_string()
}

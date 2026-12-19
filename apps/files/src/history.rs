use crate::{
    App, fs,
    routes::Directory,
    views::{DirectoryView, FILES, HISTORY},
};
use myr::{
    Widget,
    event::{MouseButton, MouseEventKind, WidgetEvent},
    focus::{Context, Mode, NavigationKeys},
    history::{HistoryEntry, HistoryPane},
    keys::Action,
    navigation::HistoryEntryId,
    render::{Line, Position, Rect},
    screen::Router,
    terminal::Application,
    theme::{Role, Theme},
};
use std::{path::Path, time::Instant};

pub type Visits = HistoryPane<HistoryEntryId>;
type Entry = HistoryEntry<HistoryEntryId>;

pub struct Strip {
    older: Vec<Entry>,
    current: String,
    forward: Option<Entry>,
    links: Vec<(Rect, HistoryEntryId)>,
}

impl Strip {
    fn new(entries: &[Entry], current: usize) -> Self {
        Self {
            older: entries[current + 1..].iter().take(3).cloned().collect(),
            current: entries[current].title.clone(),
            forward: current.checked_sub(1).map(|i| entries[i].clone()),
            links: Vec::new(),
        }
    }

    pub fn clicked(&self, event: &WidgetEvent) -> Option<HistoryEntryId> {
        let WidgetEvent::Mouse(mouse) = event else {
            return None;
        };
        if mouse.kind != MouseEventKind::Down(MouseButton::Left) || !mouse.modifiers.is_empty() {
            return None;
        }
        let cell = Position::new(mouse.column, mouse.row);
        self.links
            .iter()
            .find(|(area, _)| area.contains(cell))
            .map(|(_, id)| *id)
    }

    fn line(&mut self, area: Rect, theme: Theme, escape: bool) -> Line<'static> {
        let width = usize::from(area.width);
        let mut line = Line::default();
        if (self.older.is_empty() && self.forward.is_none()) || width < 12 || area.height < 2 {
            return line;
        }
        let arrow = match (self.older.is_empty(), escape) {
            (true, _) => "",
            (false, true) => " ← Esc  ",
            (false, false) => " ←  ",
        };
        let space = width - Line::raw(arrow).width() - 2;
        let clip = |s: &str, n| myr::table::clip(&Line::raw(s), n).to_string();
        // Keep Back and Current readable before adding more distant visits.
        let back = self.older.first().map(|entry| {
            let current_width = Line::raw(&self.current).width().min(space / 2);
            (entry.id, clip(&entry.title, space - current_width))
        });
        let back_width = back.as_ref().map_or(0, |(_, s)| Line::raw(s).width());
        let current = clip(&self.current, space - back_width);
        let mut remaining = space - back_width - Line::raw(&current).width();
        let mut fits = |entry: &&Entry| {
            let cost = Line::raw(&entry.title).width() + 3;
            if cost > remaining {
                return false;
            }
            remaining -= cost;
            true
        };
        let forward = self.forward.as_ref().filter(&mut fits);
        let extra = self.older.iter().skip(1).take_while(fits).count();
        let mut link = |line: &mut Line<'static>, id, label: &str, role| {
            let x = area.x + line.width() as u16;
            let cells = Line::raw(label).width() as u16;
            self.links.push((Rect::new(x, area.y + 1, cells, 1), id));
            line.spans.push(theme.span(label, role));
        };
        for visit in self.older.iter().skip(1).take(extra).rev() {
            link(&mut line, visit.id, &visit.title, Role::Muted);
            line.spans.push(theme.span(" · ", Role::Muted));
        }
        if let Some((id, back)) = back {
            link(&mut line, id, &back, Role::Text);
            line.spans.push(theme.span(arrow, Role::Muted));
        }
        line.spans
            .push(theme.span(format!("[{current}]"), Role::Accent));
        if let Some(next) = forward {
            line.spans.push(theme.span(" → ", Role::Muted));
            link(&mut line, next.id, &next.title, Role::Muted);
        }
        line
    }
}

fn visit_label(path: &Path, current: &Path, demo_root: Option<&Path>) -> String {
    if Some(path) == demo_root {
        return "demo /".into();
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
) -> (Visits, Strip) {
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
    let strip = Strip::new(&entries, current);
    let mut pane = Visits::new(entries, theme).expect("Router visit IDs are unique");
    if has_back {
        // Follow Back so a long forward history can't push it below the viewport.
        pane.event(WidgetEvent::Action(Action::Down, 1), Instant::now());
    }
    (pane, strip)
}

impl App {
    pub(super) fn header(&mut self, context: Context, area: Rect) -> Vec<Line<'static>> {
        self.history_strip.links.clear();
        let width = area.width;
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
        } else if self.ui.host.floating().is_none() {
            let escape = context.pane == FILES
                && context.mode == Mode::Normal
                && !self.router.current().state.files.overlay_active()
                && self.ui.runtime.configuration().app().navigation_keys.value
                    == NavigationKeys::ShiftHjkl;
            lines.push(self.history_strip.line(area, theme, escape));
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

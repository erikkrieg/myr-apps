use crate::{App, fs, views::HISTORY};
use myr::{
    event::{MouseButton, MouseEventKind, WidgetEvent},
    focus::{Context, Mode},
    render::{Line, Position, Rect},
    terminal::Application,
    theme::{InterfaceStyle, Role, Theme},
};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

pub struct PathBar {
    start: PathBuf,
    links: Vec<(Rect, PathBuf)>,
}

impl PathBar {
    pub fn new(start: PathBuf) -> Self {
        Self {
            start,
            links: Vec::new(),
        }
    }

    pub fn relative(&self, path: &Path) -> PathBuf {
        relative_parts(&self.start, path)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    pub fn line(&mut self, path: &Path, row: Rect, theme: Theme) -> Line<'static> {
        path_line(
            &self.start,
            path,
            usize::from(row.width),
            theme,
            |x, cells, dir| {
                let rect = Rect::new(row.x + x as u16, row.y, cells as u16, row.height);
                self.links.push((rect, dir.to_owned()));
            },
        )
    }

    pub fn clicked(&self, event: &WidgetEvent) -> Option<PathBuf> {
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
            .map(|(_, path)| path.clone())
    }
}

fn relative_parts<'a>(start: &'a Path, path: &'a Path) -> Vec<(&'a Path, &'a OsStr)> {
    let mut parts = Vec::new();
    let mut common = start;
    while !path.starts_with(common) {
        let Some(parent) = common.parent() else {
            return vec![(path, path.as_os_str())];
        };
        parts.push((parent, OsStr::new("..")));
        common = parent;
    }
    if common == start {
        parts.push((start, OsStr::new(".")));
    }
    let first_child = parts.len();
    for dir in path.ancestors().take_while(|dir| *dir != common) {
        if let Some(name) = dir.file_name() {
            parts.push((dir, name));
        }
    }
    parts[first_child..].reverse();
    parts
}

fn path_line(
    start: &Path,
    path: &Path,
    width: usize,
    theme: Theme,
    mut link: impl FnMut(usize, usize, &Path),
) -> Line<'static> {
    let mut parents: Vec<_> = relative_parts(start, path)
        .into_iter()
        .map(|(dir, name)| (dir, fs::display(name.to_string_lossy())))
        .collect();
    let (_, leaf) = parents.pop().expect("The path includes its destination");
    let leaf = theme.line(leaf, Role::Text);
    let mut remaining = leaf.width();
    for (_, label) in &mut parents {
        label.push('/');
        remaining += Line::raw(label.as_str()).width();
    }

    let mut line = Line::default();
    let mut x = 0;
    let mut shortened = false;
    for (dir, label) in parents {
        let span = theme.span(label, Role::Muted);
        let cells = span.width();
        let fits = x + remaining <= width;
        let anchor = matches!(span.content.as_ref(), "./" | "../");
        remaining -= cells;
        if fits || (anchor && !shortened && x + cells + 2 < width) {
            link(x, cells, dir);
            line.spans.push(span);
            x += cells;
        } else if !shortened && x + 2 < width {
            line.spans.push(theme.span("…/", Role::Muted));
            x += 2;
            shortened = true;
        }
    }
    line.spans
        .extend(myr::table::clip(&leaf, width.saturating_sub(x)).spans);
    line
}

impl App {
    pub(super) fn header(&mut self, context: Context, width: u16) -> Line<'static> {
        self.path_bar.links.clear();
        let theme = self.theme();
        let width = usize::from(width);
        let mut title = theme.line("myr files", Role::Strong);
        let detail = if let Some((message, role)) = self.yanks.feedback() {
            theme.line(message, role)
        } else if let Some(line) = self.ui.error_line(None) {
            line
        } else if let Some(message) = &self.hint {
            theme.line(message, Role::Negative)
        } else if context.mode == Mode::Normal
            && context.pane == HISTORY
            && let Some(&id) = self.history.selected()
            && let Some(visit) = self.screens.history().find(|v| v.id == id && !v.is_current)
        {
            let mut hint = theme.hint_line(&[("Enter", "jump to ")]);
            let room = width.saturating_sub(hint.width());
            hint.spans.extend(
                path_line(
                    &self.path_bar.start,
                    &visit.screen.route().0,
                    room,
                    theme,
                    |_, _, _| {},
                )
                .spans,
            );
            hint
        } else {
            Line::default()
        };
        if detail.spans.is_empty() && theme.interface_style() != InterfaceStyle::Classic {
            let visit = self.screens.current();
            let folder = visit.route().0.file_name().map_or_else(
                || "/".to_owned(),
                |name| {
                    let name = fs::display(name.to_string_lossy());
                    if theme.interface_style() == InterfaceStyle::Desktop {
                        name
                    } else {
                        format!("{name} /")
                    }
                },
            );
            let state = &visit.state;
            let count = state.files.rows().ids().len();
            let status = if state.listing.value().is_some() {
                let noun = if count == 1 { "entry" } else { "entries" };
                let hidden = if state.show_hidden {
                    " · dotfiles shown"
                } else {
                    ""
                };
                format!("{count} {noun}{hidden}")
            } else {
                String::new()
            };
            return theme.app_heading(width as u16, "myr files", &folder, &status);
        }
        if !detail.spans.is_empty() {
            if theme.interface_style() != InterfaceStyle::Classic
                && let Some(heading) = theme.try_app_heading(width as u16, "myr files", "", &detail)
            {
                return heading;
            }
            if title.width() + 3 + detail.width() <= width {
                title.spans.push(theme.span(" · ", Role::Muted));
                title.spans.extend(detail.spans);
            } else {
                title = detail;
            }
        }
        title
    }
}

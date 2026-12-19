use crate::{App, fs, views::HISTORY};
use myr::{
    event::{MouseButton, MouseEventKind, WidgetEvent},
    focus::{Context, Mode},
    render::{Line, Position, Rect},
    terminal::Application,
    theme::{Role, Theme},
};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct PathBar {
    links: Vec<(Rect, PathBuf)>,
}

impl PathBar {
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

fn path_line(
    path: &Path,
    demo_root: Option<&Path>,
    width: usize,
    theme: Theme,
    mut link: impl FnMut(usize, usize, &Path),
) -> Line<'static> {
    let mut parts = Vec::new();
    let mut used = 0;
    for dir in path.ancestors() {
        let demo = Some(dir) == demo_root;
        let mut label = if demo {
            "/demo".to_owned()
        } else if let Some(name) = dir.file_name() {
            fs::display(name.to_string_lossy())
        } else {
            fs::path_label(dir)
        };
        if dir != path && !label.ends_with('/') {
            label.push('/');
        }
        let cells = Line::raw(&label).width();
        used += cells;
        parts.push((dir, label, cells));
        if used > width || demo {
            break;
        }
    }

    let mut line = Line::default();
    if used > width {
        while parts.len() > 1 && used + 2 > width {
            used -= parts.pop().unwrap().2;
        }
        if used + 2 <= width {
            line.spans.push(theme.span("…/", Role::Muted));
        }
    }
    let mut x = line.width();
    for (dir, label, cells) in parts.into_iter().rev() {
        if dir == path {
            line.spans.push(theme.span(label, Role::Text));
        } else {
            link(x, cells, dir);
            line.spans.push(theme.span(label, Role::Muted));
        }
        x += cells;
    }
    if x > width {
        return myr::table::clip(&line, width);
    }
    line
}

impl App {
    pub(super) fn header(&mut self, context: Context, area: Rect) -> Vec<Line<'static>> {
        self.path_bar.links.clear();
        let theme = self.theme();
        let width = usize::from(area.width);
        let root = self.demo_root.as_deref();
        let mut title = theme.line("myr files", Role::Strong);
        let detail = if let Some(message) = self.error.as_deref().or(self.hint) {
            theme.line(message, Role::Negative)
        } else if context.mode == Mode::Normal
            && context.pane == HISTORY
            && let Some(&id) = self.history.selected()
            && let Some(visit) = self.router.history().find(|v| v.id == id && !v.is_current)
        {
            let mut hint = theme.hint_line(&[("Enter", "jump to ")]);
            let room = width.saturating_sub(hint.width());
            hint.spans
                .extend(path_line(&visit.screen.route().0, root, room, theme, |_, _, _| {}).spans);
            hint
        } else {
            Line::default()
        };
        if !detail.spans.is_empty() {
            if title.width() + 3 + detail.width() <= width {
                title.spans.push(theme.span(" · ", Role::Muted));
                title.spans.extend(detail.spans);
            } else {
                title = detail;
            }
        }
        let path = path_line(
            &self.router.current().route().0,
            root,
            width,
            theme,
            |x, cells, dir| {
                if area.height >= 2 {
                    let rect = Rect::new(area.x + x as u16, area.y + 1, cells as u16, 1);
                    self.path_bar.links.push((rect, dir.to_owned()));
                }
            },
        );
        vec![title, path]
    }
}

use crate::document::{Document, Ink, Pagination, Position};
use myr::{
    Widget,
    crossterm::event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, Key},
    ratatui::{
        Frame,
        layout::Rect,
        style::Modifier,
        text::{Line, Span},
        widgets::Paragraph,
    },
    theme::Role,
    widget::{Event, Outcome, View},
};
use serde::Deserialize;
use std::{sync::Arc, time::Instant};

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Settings {
    pub max_width: u16,
}
impl Default for Settings {
    fn default() -> Self {
        Self { max_width: 92 }
    }
}
pub struct Reader {
    pub document: Arc<Document>,
    pub anchor: Position,
    pub layout: Option<Pagination>,
    pub page: usize,
    pub selected: Option<usize>,
    settings: Settings,
    hits: Vec<(usize, Rect)>,
    link_cursor: Option<(u16, u16)>,
    area: Rect,
}
impl Reader {
    pub fn new(document: Arc<Document>, anchor: Position) -> Self {
        Self {
            document,
            anchor,
            layout: None,
            page: 0,
            selected: None,
            settings: Settings::default(),
            hits: vec![],
            link_cursor: None,
            area: Rect::default(),
        }
    }
    pub fn reflow(&mut self, width: u16, height: u16) {
        if self
            .layout
            .as_ref()
            .is_some_and(|p| p.width == width.max(1) && p.height == height.max(1))
        {
            return;
        }
        self.link_cursor = None;
        let layout = Pagination::new(&self.document, width, height);
        self.page = layout.page_at(self.anchor);
        self.layout = Some(layout);
        self.retain_link();
    }
    pub fn turn(&mut self, forward: bool, count: usize) {
        let Some(layout) = &self.layout else {
            return;
        };
        let page = if forward {
            self.page.saturating_add(count).min(layout.pages.len() - 1)
        } else {
            self.page.saturating_sub(count)
        };
        if page != self.page {
            self.page = page;
            self.anchor = layout.pages[page]
                .first()
                .map_or(Position::default(), |l| l.position());
            self.selected = None;
            self.link_cursor = None;
            self.retain_link();
        }
    }
    pub fn jump(&mut self, anchor: Position) {
        self.anchor = anchor;
        self.page = self.layout.as_ref().map_or(0, |p| p.page_at(anchor));
        self.selected = None;
        self.link_cursor = None;
        self.retain_link();
    }
    pub fn page_count(&self) -> usize {
        self.layout.as_ref().map_or(1, |p| p.pages.len())
    }
    pub fn target(&self) -> Option<&str> {
        self.selected
            .and_then(|id| self.document.links.get(id).map(String::as_str))
    }
    pub fn visible_links(&self) -> Vec<usize> {
        let mut links = vec![];
        if let Some(layout) = &self.layout {
            for l in &layout.pages[self.page] {
                for g in &self.document.blocks[l.block].glyphs[l.start..l.end] {
                    if let Some(id) = g.link
                        && !links.contains(&id)
                    {
                        links.push(id);
                    }
                }
            }
        }
        links
    }
    fn retain_link(&mut self) {
        let links = self.visible_links();
        if self.selected.is_none_or(|s| !links.contains(&s)) {
            self.selected = links.first().copied();
        }
    }
    fn move_link(&mut self, action: Action) {
        let links = self.visible_links();
        let Some(current) = self.selected else {
            self.selected = links.first().copied();
            return;
        };
        let origin = self.link_cursor.or_else(|| {
            self.hits
                .iter()
                .find(|(id, _)| *id == current)
                .map(|(_, rect)| (rect.x, rect.y))
        });
        if matches!(action, Action::Up | Action::Down)
            && let Some(origin) = origin
        {
            let next = self
                .hits
                .iter()
                .filter(|(id, r)| {
                    *id != current
                        && if action == Action::Down {
                            r.y > origin.1
                        } else {
                            r.y < origin.1
                        }
                })
                .min_by_key(|(_, r)| (r.y.abs_diff(origin.1), r.x.abs_diff(origin.0)));
            if let Some((id, rect)) = next {
                self.selected = Some(*id);
                self.link_cursor = Some((rect.x, rect.y));
            }
        } else if let Some(index) = links.iter().position(|id| *id == current) {
            let next = if matches!(action, Action::Left | Action::Up) {
                index.saturating_sub(1)
            } else {
                (index + 1).min(links.len() - 1)
            };
            self.selected = Some(links[next]);
            self.link_cursor = None;
        }
    }
}
impl Widget for Reader {
    type Settings = Settings;
    type Message = String;
    fn configure(&mut self, settings: &Settings) {
        self.settings = *settings;
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            kind: Kind::Display,
            mode: Mode::Normal,
        })
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings: Vec<_> = [
            (Key::char('h'), Action::Left, "Previous link"),
            (Key::char('l'), Action::Right, "Next link"),
            (Key::char('j'), Action::Down, "Link below"),
            (Key::char('k'), Action::Up, "Link above"),
            (Key::code(KeyCode::Left), Action::Left, "Previous link"),
            (Key::code(KeyCode::Right), Action::Right, "Next link"),
            (Key::code(KeyCode::Down), Action::Down, "Link below"),
            (Key::code(KeyCode::Up), Action::Up, "Link above"),
            (Key::code(KeyCode::Tab), Action::Right, "Next link"),
            (Key::code(KeyCode::BackTab), Action::Left, "Previous link"),
            (Key::code(KeyCode::Enter), Action::Accept, "Follow link"),
        ]
        .into_iter()
        .map(|(key, action, label)| Binding::new(vec![key], action, label).pane(pane))
        .collect();
        bindings.push(Binding::new(vec![Key::char('y')], Action::Yank, "Copy page").pane(pane));
        bindings
    }
    fn copy_text(&self) -> Option<String> {
        Some(self.layout.as_ref().map_or_else(String::new, |p| {
            p.pages[self.page]
                .iter()
                .map(|l| {
                    self.document.blocks[l.block].glyphs[l.start..l.end]
                        .iter()
                        .map(|g| g.text.as_str())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        }))
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        Some(vec![self.area])
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<String> {
        match event {
            Event::Action(
                a @ (Action::Left | Action::Right | Action::Up | Action::Down),
                count,
            ) => {
                for _ in 0..count.min(self.hits.len().max(1)) {
                    self.move_link(a);
                }
                Outcome::Handled
            }
            Event::Action(Action::Accept, _) => self
                .target()
                .map_or(Outcome::Handled, |s| Outcome::Message(s.to_string())),
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                if let Some((id, _)) = self
                    .hits
                    .iter()
                    .find(|(_, r)| r.contains((m.column, m.row).into()))
                {
                    self.selected = Some(*id);
                    self.link_cursor = Some((m.column, m.row));
                    return Outcome::Message(self.document.links[*id].clone());
                }
                Outcome::Handled
            }
            _ => Outcome::Ignored,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let margin = 2.min(view.area.width.saturating_sub(1) / 2);
        let width = view
            .area
            .width
            .saturating_sub(margin * 2)
            .min(self.settings.max_width)
            .max(1);
        let height = view.area.height.saturating_sub(2).max(1);
        self.reflow(width, height);
        self.area = Rect::new(
            view.area.x + view.area.width.saturating_sub(width) / 2,
            view.area.y,
            width.min(view.area.width),
            height.min(view.area.height),
        );
        self.hits.clear();
        let mut lines = vec![];
        for (row, l) in self.layout.as_ref().unwrap().pages[self.page]
            .iter()
            .enumerate()
        {
            let mut spans = vec![];
            let mut x = self.area.x;
            for g in &self.document.blocks[l.block].glyphs[l.start..l.end] {
                let role = if g.link.is_some() {
                    Role::Accent2
                } else {
                    match g.ink {
                        Ink::Text => Role::Text,
                        Ink::Heading => Role::Accent,
                        Ink::Code => Role::Accent3,
                        Ink::Quote => Role::Muted,
                    }
                };
                let mut style = view.theme.style(role);
                if g.bold || g.ink == Ink::Heading {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if g.italic {
                    style = style.add_modifier(Modifier::ITALIC);
                }
                if g.strike {
                    style = style.add_modifier(Modifier::CROSSED_OUT);
                }
                if let Some(id) = g.link {
                    style = style.add_modifier(Modifier::UNDERLINED);
                    if view.focused && self.selected == Some(id) {
                        style = view.theme.cursor().add_modifier(Modifier::UNDERLINED);
                    }
                    self.hits
                        .push((id, Rect::new(x, self.area.y + row as u16, g.width, 1)));
                }
                spans.push(Span::styled(g.text.clone(), style));
                x += g.width;
            }
            lines.push(Line::from(spans));
        }
        frame.render_widget(Paragraph::new(lines), self.area);
        if view.area.height >= 2 {
            let target = if view.focused {
                self.target().unwrap_or("No links on this page")
            } else {
                "h/l pages · Enter links · Esc library"
            };
            let progress = format!("page {} / {} · {target}", self.page + 1, self.page_count());
            frame.render_widget(
                Paragraph::new(view.theme.line(progress, Role::Muted)),
                Rect::new(view.area.x, view.area.bottom() - 1, view.area.width, 1),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::ratatui::{Terminal, backend::TestBackend};
    use myr::theme::Theme;

    #[test]
    fn vertical_movement_remembers_the_reached_line_of_a_wrapped_link() {
        let doc = Arc::new(Document::parse(
            "[left](left.md) other words [a wrapped link](wrapped.md)",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        let mut terminal = Terminal::new(TestBackend::new(24, 8)).unwrap();
        terminal
            .draw(|frame| {
                reader.render(
                    frame,
                    View {
                        area: frame.area(),
                        outer: frame.area(),
                        focused: true,
                        bordered: false,
                        theme: Theme::new(true),
                    },
                )
            })
            .unwrap();
        assert_eq!(reader.target(), Some("left.md"));
        reader.event(Event::Action(Action::Down, 1), Instant::now());
        assert_eq!(reader.target(), Some("wrapped.md"));
        reader.event(Event::Action(Action::Up, 1), Instant::now());
        assert_eq!(reader.target(), Some("left.md"));
    }
}

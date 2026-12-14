use crate::document::{Document, Ink, Pagination, Position};
use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind},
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
    links: Vec<(usize, Position)>,
    link_anchor: Option<Position>,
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
            links: vec![],
            link_anchor: None,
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
        let layout = Pagination::new(&self.document, width, height);
        self.page = layout.page_at(self.link_anchor.unwrap_or(self.anchor));
        self.layout = Some(layout);
        self.refresh_page_links();
    }
    pub fn release_layout(&mut self) {
        self.layout = None;
        self.links.clear();
        self.hits.clear();
        self.link_cursor = None;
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
            self.link_anchor = None;
            self.refresh_page_links();
        }
    }
    pub fn at(&self, anchor: Position) -> bool {
        self.anchor == anchor
            && self
                .layout
                .as_ref()
                .is_none_or(|p| p.page_at(anchor) == self.page)
    }
    pub fn page_count(&self) -> usize {
        self.layout.as_ref().map_or(1, |p| p.pages.len())
    }
    pub fn target(&self) -> Option<&str> {
        self.selected
            .and_then(|id| self.document.links.get(id).map(String::as_str))
    }
    fn refresh_page_links(&mut self) {
        self.link_cursor = None;
        self.hits.clear();
        self.links.clear();
        for line in &self.layout.as_ref().unwrap().pages[self.page] {
            for glyph in line.start..line.end {
                let g = &self.document.blocks[line.block].glyphs[glyph];
                if let Some(id) = g.link
                    && g.width > 0
                    && g.text != " "
                    && self.links.last().is_none_or(|&(last, _)| id != last)
                {
                    let position = Position {
                        block: line.block,
                        glyph,
                    };
                    self.links.push((id, position));
                }
            }
        }
        if self.link_anchor.is_some() {
            self.selected = self
                .selected
                .filter(|s| self.links.iter().any(|(id, _)| id == s));
        } else {
            self.selected = self.links.first().map(|&(id, _)| id);
        }
    }
    // Only an entered link should displace the reading position on resize.
    fn pin_link(&mut self) {
        self.link_anchor = self
            .links
            .iter()
            .find_map(|&(id, position)| (self.selected == Some(id)).then_some(position));
    }
    fn move_link(&mut self, action: Action) {
        let Some(current) = self.selected else {
            self.selected = self.links.first().map(|&(id, _)| id);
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
        } else if let Some(index) = self.links.iter().position(|&(id, _)| id == current) {
            let next = if matches!(action, Action::Left | Action::Up) {
                index.saturating_sub(1)
            } else {
                (index + 1).min(self.links.len() - 1)
            };
            self.selected = Some(self.links[next].0);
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
        if self.layout.is_some() && self.selected.is_none() {
            return vec![];
        }
        [
            (Key::char('h'), Action::Left, "Previous link"),
            (Key::char('l'), Action::Right, "Next link"),
            (Key::char('j'), Action::Down, "Link below"),
            (Key::char('k'), Action::Up, "Link above"),
            (Key::code(KeyCode::Left), Action::Left, "Previous link"),
            (Key::code(KeyCode::Right), Action::Right, "Next link"),
            (Key::code(KeyCode::Down), Action::Down, "Link below"),
            (Key::code(KeyCode::Up), Action::Up, "Link above"),
            (Key::code(KeyCode::Tab), Action::Right, "Next link"),
            (
                Key {
                    code: KeyCode::BackTab,
                    modifiers: KeyModifiers::SHIFT,
                },
                Action::Left,
                "Previous link",
            ),
            (Key::code(KeyCode::Enter), Action::Accept, "Follow link"),
        ]
        .into_iter()
        .map(|(key, action, label)| Binding::new(vec![key], action, label).pane(pane))
        .collect()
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
                for _ in 0..count.min(self.links.len()) {
                    self.move_link(a);
                }
                self.pin_link();
                Outcome::Handled
            }
            Event::Action(Action::Accept, _) => {
                self.pin_link();
                self.target()
                    .map_or(Outcome::Handled, |s| Outcome::Message(s.to_string()))
            }
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                if let Some(&(id, _)) = self
                    .hits
                    .iter()
                    .find(|(_, r)| r.contains((m.column, m.row).into()))
                {
                    self.selected = Some(id);
                    self.link_cursor = Some((m.column, m.row));
                    self.pin_link();
                    return Outcome::Message(self.document.links[id].clone());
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
        if view.focused && self.link_anchor.is_none() {
            self.pin_link();
        }
        let area = Rect::new(
            view.area.x + view.area.width.saturating_sub(width) / 2,
            view.area.y,
            width.min(view.area.width),
            height.min(view.area.height),
        );
        if self.area != area {
            self.link_cursor = None;
            self.area = area;
        }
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
                        style = view
                            .theme
                            .cursor()
                            .add_modifier(Modifier::UNDERLINED | Modifier::REVERSED);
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
            let progress = format!("page {} / {}", self.page + 1, self.page_count());
            let count = self.links.len();
            let status = if view.focused
                && let Some(id) = self.selected
                && let Some(index) = self.links.iter().position(|&(link, _)| link == id)
            {
                format!("[{}/{count}] {}", index + 1, self.document.links[id])
            } else if count == 0 {
                "No links".to_owned()
            } else {
                format!("Links {count}")
            };
            let compact = view.area.width < 40 && view.area.height >= 3;
            let lines = if compact {
                vec![
                    view.theme.line(progress, Role::Muted),
                    view.theme.line(status, Role::Muted),
                ]
            } else {
                vec![
                    view.theme
                        .line(format!("{progress} · {status}"), Role::Muted),
                ]
            };
            let rows = lines.len() as u16;
            frame.render_widget(
                Paragraph::new(lines),
                Rect::new(
                    view.area.x,
                    view.area.bottom() - rows,
                    view.area.width,
                    rows,
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::ratatui::{Terminal, backend::TestBackend};
    use myr::theme::Theme;

    fn draw(reader: &mut Reader, width: u16, height: u16, color: bool) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                reader.render(
                    frame,
                    View {
                        area: frame.area(),
                        outer: frame.area(),
                        focused: true,
                        bordered: false,
                        theme: Theme::new(color),
                    },
                )
            })
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn only_entered_links_move_the_view_and_plain_text_identifies_the_choice() {
        let doc = Arc::new(Document::parse(
            "First\n\nSecond\n\n[Same](a.md) [Same](b.md)",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        reader.reflow(30, 8);
        reader.reflow(16, 3);
        assert_eq!(reader.page, 0);
        assert_eq!(reader.target(), None);
        reader.reflow(30, 8);
        reader.event(Event::Action(Action::Right, 1), Instant::now());
        let plain = draw(&mut reader, 20, 5, false);
        assert!(plain.contains("[2/2] b.md"));
        assert_eq!(reader.page, 1);
    }

    #[test]
    fn vertical_movement_remembers_the_reached_line_of_a_wrapped_link() {
        let doc = Arc::new(Document::parse(
            "[left](left.md) other words [a wrapped link](wrapped.md)",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        draw(&mut reader, 24, 8, true);
        assert_eq!(reader.target(), Some("left.md"));
        reader.event(Event::Action(Action::Down, 1), Instant::now());
        assert_eq!(reader.target(), Some("wrapped.md"));
        reader.event(Event::Action(Action::Up, 1), Instant::now());
        assert_eq!(reader.target(), Some("left.md"));
    }
}

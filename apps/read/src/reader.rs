use crate::document::{Band, Document, Format, Ink, Link, Pagination, Position};
#[cfg(feature = "kitty")]
use crate::pictures::Target;
use myr::{
    Widget,
    event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind},
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    render::{Frame, Line, Modifier, Paragraph, Rect, Span, Style, Wrap},
    theme::Role,
    widget::{Event, Outcome, View},
};
use serde::Deserialize;
use std::{collections::BTreeSet, sync::Arc, time::Instant};

#[cfg(feature = "kitty")]
mod arcane;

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
    pub pictures: crate::pictures::Pictures,
    pub anchor: Position,
    pub layout: Option<Pagination>,
    pub page: usize,
    restore_page: Option<SavedPage>,
    spread: usize,
    #[cfg(feature = "kitty")]
    pub book: Option<arcane::Book>,
    #[cfg(feature = "kitty")]
    font_coverage: Option<bool>,
    pub selected: Option<usize>,
    links: Vec<(usize, Position)>,
    expanded: BTreeSet<usize>,
    link_anchor: Option<Position>,
    settings: Settings,
    hits: Vec<(usize, Rect)>,
    link_cursor: Option<(u16, u16)>,
    area: Rect,
}
struct SavedPage {
    number: usize,
    link: Option<usize>,
}
impl Reader {
    pub fn new(document: Arc<Document>, anchor: Position) -> Self {
        Self {
            expanded: document.expanded_at(anchor),
            document,
            pictures: Default::default(),
            anchor,
            layout: None,
            page: 0,
            restore_page: None,
            spread: 1,
            #[cfg(feature = "kitty")]
            book: None,
            #[cfg(feature = "kitty")]
            font_coverage: None,
            selected: None,
            links: vec![],
            link_anchor: None,
            settings: Settings::default(),
            hits: vec![],
            link_cursor: None,
            area: Rect::default(),
        }
    }
    pub fn reload(&mut self, document: Arc<Document>) {
        // Block and link IDs belong to one parse. Restore the page after measuring the new one.
        self.restore_page.get_or_insert(SavedPage {
            number: self.page,
            link: self
                .links
                .iter()
                .position(|&(id, _)| Some(id) == self.selected),
        });
        self.expanded = document.restore_sections(&self.document, &self.expanded);
        self.document = document;
        self.anchor = Position::default();
        self.link_anchor = None;
        self.layout = None;
        self.selected = None;
        self.links.clear();
        self.hits.clear();
        self.link_cursor = None;
        #[cfg(feature = "kitty")]
        {
            self.font_coverage = None;
            self.pictures.stop();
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
        let standard = || {
            Pagination::layout(
                &self.document,
                width,
                height,
                &self.pictures,
                &self.expanded,
            )
        };
        #[cfg(feature = "kitty")]
        let layout = if let Some(book) = &mut self.book {
            book.invalidate();
            Pagination::typeset(
                &self.document,
                width,
                height,
                &self.pictures,
                &self.expanded,
                Some(arcane::measure),
            )
        } else {
            standard()
        };
        #[cfg(not(feature = "kitty"))]
        let layout = standard();
        let restore = self.restore_page.take();
        if let Some(saved) = &restore {
            self.page = self.first_page(saved.number.min(layout.pages.len() - 1));
            self.anchor = layout.page_start(self.page);
        } else {
            self.page = self.first_page(layout.page_at(self.link_anchor.unwrap_or(self.anchor)));
        }
        self.layout = Some(layout);
        self.refresh_page_links();
        if let Some(index) = restore.and_then(|saved| saved.link)
            && let Some(&(id, _)) = self.links.get(index)
        {
            self.selected = Some(id);
        }
    }
    pub fn release_layout(&mut self) {
        #[cfg(feature = "kitty")]
        {
            self.pictures.play_on_open = false;
        }
        self.layout = None;
        self.spread = 1;
        self.pictures.show(std::iter::empty());
        self.links.clear();
        self.hits.clear();
        self.link_cursor = None;
    }
    fn first_page(&self, page: usize) -> usize {
        page / self.spread * self.spread
    }
    fn visible_pages(&self) -> std::ops::Range<usize> {
        self.page..(self.page + self.spread).min(self.page_count())
    }
    fn page_text(&self, page: usize) -> String {
        let Some(layout) = &self.layout else {
            return String::new();
        };
        layout.pages[page]
            .iter()
            .map(|line| {
                line.glyphs(&self.document)
                    .map(|g| g.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn turn(&mut self, forward: bool, count: usize) {
        let Some(layout) = &self.layout else {
            return;
        };
        let count = count.saturating_mul(self.spread);
        let page = self.first_page(if forward {
            self.page.saturating_add(count).min(layout.pages.len() - 1)
        } else {
            self.page.saturating_sub(count)
        });
        if page != self.page {
            #[cfg(feature = "kitty")]
            if let Some(book) = &mut self.book
                && !book.try_turn(self.page, page)
            {
                return;
            }
            #[cfg(feature = "kitty")]
            self.pictures.stop();
            self.page = page;
            self.anchor = layout.page_start(page);
            self.link_anchor = None;
            self.refresh_page_links();
        }
    }
    pub fn at(&self, anchor: Position) -> bool {
        self.anchor == anchor
            && self
                .layout
                .as_ref()
                .is_none_or(|p| self.first_page(p.page_at(anchor)) == self.page)
    }
    pub fn page_count(&self) -> usize {
        self.layout.as_ref().map_or(1, |p| p.pages.len())
    }
    fn selection(&self) -> Option<&Link> {
        self.document.links.get(self.selected?)
    }
    pub fn target(&self) -> Option<&str> {
        match self.selection()? {
            Link::Url(url) | Link::Image(url) => Some(url),
            Link::Summary(_) => None,
        }
    }
    pub fn follow_hint(&self) -> &'static str {
        match self.selection() {
            Some(Link::Image(_)) if self.play_hint().is_some() => "play larger",
            Some(Link::Image(_)) if self.pictures.enabled() => "view image",
            Some(Link::Image(_)) => "file details",
            _ => "follow",
        }
    }
    #[cfg(feature = "kitty")]
    fn animation(&self) -> Option<&Target> {
        let target = if let Some(selected) = self.selected {
            // A thumbnail may itself link to a different picture or chapter.
            let (_, position) = self.links.iter().find(|(id, _)| *id == selected)?;
            self.document.blocks[position.block].figure_for_link(selected)?
        } else {
            &Target::Linked
        };
        self.pictures.animated(target).then_some(target)
    }

    pub fn play_hint(&self) -> Option<&'static str> {
        #[cfg(feature = "kitty")]
        if let Some(target) = self.animation() {
            return Some(self.pictures.play_hint(target, self.selected));
        }
        None
    }
    pub fn toggle_hint(&self) -> Option<&'static str> {
        let Link::Summary(block) = self.selection()? else {
            return None;
        };
        Some(if self.expanded.contains(block) {
            "collapse"
        } else {
            "expand"
        })
    }
    fn activate(&mut self) -> Outcome<String> {
        self.pin_link();
        if let Some(url) = self.target() {
            return Outcome::Message(url.to_owned());
        }
        if let Some(&Link::Summary(block)) = self.selection() {
            if !self.expanded.remove(&block) {
                self.expanded.insert(block);
            }
            self.anchor = Position { block, glyph: 0 };
            if let Some(layout) = self.layout.take() {
                self.reflow(layout.width, layout.height);
            }
        }
        Outcome::Handled
    }
    fn refresh_page_links(&mut self) {
        self.link_cursor = None;
        self.hits.clear();
        let layout = self.layout.as_ref().unwrap();
        let pages = self.visible_pages();
        self.pictures.show(
            layout.pages[pages.clone()]
                .iter()
                .flatten()
                .flat_map(|line| line.targets(&self.document)),
        );
        let mut seen = BTreeSet::new();
        self.links = pages
            .flat_map(|page| layout.links(&self.document, page))
            .filter(|(id, _)| seen.insert(*id))
            .collect();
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
                .min_by_key(|(_, r)| {
                    let seam = self.area.x + self.area.width / 2;
                    let opposite = self.spread == 2 && (r.x < seam) != (origin.0 < seam);
                    (opposite, r.y.abs_diff(origin.1), r.x.abs_diff(origin.0))
                });
            if let Some((id, rect)) = next {
                self.selected = Some(*id);
                self.link_cursor = Some((rect.x, rect.y));
            }
        } else if let Some(index) = self.links.iter().position(|&(id, _)| id == current) {
            let next = if matches!(action, Action::Left | Action::Up) {
                index.checked_sub(1).unwrap_or(self.links.len() - 1)
            } else {
                (index + 1) % self.links.len()
            };
            self.selected = Some(self.links[next].0);
            self.link_cursor = None;
        }
    }
}

impl Band {
    fn paint(self, frame: &mut Frame, view: View, area: Rect, row: u16) {
        let palette = view.theme.palette();
        let (end, amount) = match self {
            Self::TableHeader => (palette.accent, 0.28),
            Self::TableRow => (palette.text, 0.10),
            Self::CodeBlock => (palette.accent3, 0.13),
        };
        let tint = view.theme.gradient(palette.background, end).at(amount);
        let y = area.y + row;
        let band = Rect::new(area.x.saturating_sub(1), y, area.width.saturating_add(2), 1)
            .intersection(view.area);
        if Some(tint) != view.theme.base_style().bg {
            frame
                .buffer_mut()
                .set_style(band, Style::default().bg(tint));
        } else if !band.is_empty()
            && band.left() > view.area.left()
            && band.right() < view.area.right()
        {
            for edge in [band.left() - 1, band.right()] {
                frame.buffer_mut()[(edge, y)]
                    .set_symbol("│")
                    .set_style(view.theme.style(Role::Muted));
            }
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
        let toggle = if self.play_hint().is_some() {
            Some("Play or pause animation")
        } else {
            (self.layout.is_none() || self.toggle_hint().is_some()).then_some("Toggle details")
        }
        .map(|description| {
            Binding::new(vec![Key::char(' ')], Action::Toggle, description)
                .pane(pane)
                .command_scope(CommandScope::Pane)
        });
        if self.layout.is_some() && self.selected.is_none() {
            return toggle.into_iter().collect();
        }
        [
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
            (Key::char('n'), Action::Right, "Next link"),
            (Key::char('N'), Action::Left, "Previous link"),
            (
                Key::code(KeyCode::Enter),
                Action::Accept,
                match self.selection() {
                    Some(Link::Summary(_)) => "Toggle details",
                    Some(Link::Image(_)) if self.play_hint().is_some() => "Play in the full pane",
                    Some(Link::Image(_)) if self.pictures.enabled() => "View image",
                    Some(Link::Image(_)) => "Show file details",
                    _ => "Follow link",
                },
            ),
        ]
        .into_iter()
        .map(|(key, action, label)| {
            Binding::new(vec![key], action, label)
                .pane(pane)
                .command_scope(CommandScope::Pane)
        })
        .chain(toggle)
        .collect()
    }
    fn copy_text(&self) -> Option<String> {
        if let Format::Details(path) = &self.document.format {
            return Some(path.clone());
        }
        Some(
            self.visible_pages()
                .map(|page| self.page_text(page))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        Some(vec![self.area])
    }
    fn event(&mut self, event: Event, _now: Instant) -> Outcome<String> {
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
            Event::Action(Action::Accept, _) => self.activate(),
            Event::Action(Action::Toggle, _) if self.toggle_hint().is_some() => self.activate(),
            #[cfg(feature = "kitty")]
            Event::Action(Action::Toggle, _) => {
                if let Some(target) = self.animation().cloned() {
                    self.pin_link();
                    self.pictures.toggle(target, self.selected, _now);
                    return Outcome::Handled;
                }
                Outcome::Ignored
            }
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                if let Some(&(id, _)) = self
                    .hits
                    .iter()
                    .find(|(_, r)| r.contains((m.column, m.row).into()))
                {
                    self.selected = Some(id);
                    self.link_cursor = Some((m.column, m.row));
                    return self.activate();
                }
                #[cfg(feature = "kitty")]
                if self.book.is_some() {
                    self.click_margin(m.column, m.row);
                }
                Outcome::Handled
            }
            _ => Outcome::Ignored,
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        #[cfg(feature = "kitty")]
        if self.book.is_some() {
            self.render_arcane(frame, view);
            self.status(frame, view);
            return;
        }
        let (width, reserved) = if self
            .pictures
            .size(&crate::pictures::Target::Linked)
            .is_some()
        {
            (view.area.width, Self::status_rows(view.area))
        } else {
            let margin = 2.min(view.area.width.saturating_sub(1) / 2);
            (
                (view.area.width - margin * 2).min(self.settings.max_width),
                2,
            )
        };
        let width = width.max(1);
        let height = view.area.height.saturating_sub(reserved).max(1);
        self.reflow(width, height);
        if view.focused && self.link_anchor.is_none() && self.pictures.pending().is_none() {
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
        let mut pictures = vec![];
        for l in &self.layout.as_ref().unwrap().pages[self.page] {
            if l.rows == 0 {
                continue;
            }
            let row = lines.len();
            for placement in l.placements(&self.document) {
                let mut region = placement.area;
                region.x += self.area.x;
                region.y += self.area.y + row as u16;
                let region = region.intersection(self.area);
                if let Some(link) = placement.link {
                    self.hits.push((link, region));
                }
                pictures.push((region, placement));
            }
            if let Some(band) = l.band {
                band.paint(frame, view, self.area, row as u16);
                if matches!(band, Band::CodeBlock)
                    && let Some(code) = l.code(&self.document, view.theme)
                {
                    lines.push(code);
                    continue;
                }
            }
            let mut spans = vec![];
            let mut x = self.area.x;
            for g in l.text_runs(&self.document, false) {
                let role = if g.link.is_some() {
                    Role::Accent2
                } else {
                    match g.ink {
                        Ink::Text => Role::Text,
                        Ink::Heading => Role::Accent,
                        Ink::Code => Role::Accent3,
                        Ink::Muted | Ink::Rule => Role::Muted,
                    }
                };
                let mut style = view.theme.style(role);
                if g.ink == Ink::Rule && view.theme.color {
                    style = style.remove_modifier(Modifier::DIM);
                }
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
            lines.resize(row + usize::from(l.rows), Line::default());
        }
        frame.render_widget(Paragraph::new(lines), self.area);
        for (area, picture) in pictures {
            let border = picture.target.border();
            if area.width <= border * 2 || area.height <= border * 2 {
                continue;
            }
            if border > 0 && view.focused && picture.link.is_some() && picture.link == self.selected
            {
                // Selected text is reversed, so its visible highlight is the cursor foreground.
                self.pictures
                    .draw_border(frame, area, view.theme.cursor().fg.unwrap_or_default());
            }
            let area = Rect::new(
                area.x + border,
                area.y + border,
                area.width - 2 * border,
                area.height - 2 * border,
            );
            let label = Paragraph::new(picture.alt)
                .style(view.theme.style(Role::Muted))
                .centered()
                .wrap(Wrap { trim: true });
            let image = myr::graphics::Graphic::new(label)
                .image(|| self.pictures.frame(picture.target, picture.link).cloned());
            frame.render_widget(image, area);
        }
        self.status(frame, view);
    }
}

impl Reader {
    fn status_rows(area: Rect) -> u16 {
        match area.height {
            0 | 1 => 0,
            3.. if area.width < 40 => 2,
            _ => 1,
        }
    }

    fn status(&self, frame: &mut Frame, view: View) {
        let rows = Self::status_rows(view.area);
        if rows > 0 {
            let end = self.visible_pages().end;
            let progress = if end > self.page + 1 {
                format!("pages {}–{end} / {}", self.page + 1, self.page_count())
            } else {
                format!("page {} / {}", self.page + 1, self.page_count())
            };
            let count = self.links.len();
            let status = if view.focused
                && let Some(id) = self.selected
                && let Some(index) = self.links.iter().position(|&(link, _)| link == id)
            {
                let target = match &self.document.links[id] {
                    Link::Url(url) | Link::Image(url) => url.as_str(),
                    Link::Summary(block) if self.expanded.contains(block) => "Expanded",
                    Link::Summary(_) => "Collapsed",
                };
                format!("[{}/{count}] {target}", index + 1)
            } else if count == 0 {
                match self.document.format {
                    Format::Markdown => "No links",
                    Format::Source => "Text preview",
                    Format::Details(_) => self.pictures.label().unwrap_or("File details"),
                }
                .to_owned()
            } else {
                format!("Links {count}")
            };
            #[cfg(feature = "kitty")]
            let status = if self.font_coverage == Some(false) {
                format!("{status} · Using text for characters outside the book fonts")
            } else {
                status
            };
            let lines = if rows == 2 {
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
    use myr::render::Surface;
    use myr::theme::{BuiltinTheme, Theme};

    pub(super) fn draw(reader: &mut Reader, width: u16, height: u16, color: bool) -> String {
        surface(reader, width, height, Theme::new(color)).text()
    }

    fn surface(reader: &mut Reader, width: u16, height: u16, theme: Theme) -> Surface {
        let mut terminal = Surface::new(width, height);
        terminal.draw(|frame| {
            theme.background(frame, frame.area());
            reader.render(
                frame,
                View {
                    area: frame.area(),
                    outer: frame.area(),
                    focused: true,
                    bordered: false,
                    theme,
                },
            )
        });
        terminal
    }

    #[test]
    fn compact_details_parse_markdown_and_leave_code_and_unmatched_tags_alone() {
        let doc = Document::parse(
            "<details><summary><h3>**More** `info`</h3></summary>[Part](#part)</details>\n\n\
             <details open>Visible text</details>\n\n\
             `<details>inline</details>`\n\n\
             ```html\n<details><summary>sample</summary></details>\n```\n\n\
             <details>\n<summary>Unfinished</summary>\n\nStill visible",
            "guide",
        );
        let mut reader = Reader::new(Arc::new(doc), Position::default());
        let screen = draw(&mut reader, 82, 32, true);
        assert!(screen.contains("▸ More info") && !screen.contains("Part"));
        assert!(screen.contains("▾ Details") && screen.contains("Visible text"));
        assert!(screen.contains("<details>inline</details>"));
        assert!(screen.contains("<details><summary>sample</summary></details>"));
        assert!(screen.contains("Still visible"));
        assert_eq!(reader.links.len(), 2);
        reader.activate();
        reader.move_link(Action::Right);
        assert_eq!(reader.target(), Some("#part"));
    }

    #[test]
    fn banding_follows_the_row_across_wraps_and_page_breaks() {
        let doc = Arc::new(Document::parse(
            "Key | Action\n--- | ---\nA | The first action wraps here\nB | Second\nC | Third\n",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        let theme = Theme::builtin(BuiltinTheme::CatppuccinMocha, true);
        let first = surface(&mut reader, 30, 6, theme);
        let cells = first.buffer();
        let header = cells[(2, 0)].bg;
        let stripe = cells[(2, 2)].bg;
        let paper = cells[(0, 2)].bg;
        assert_ne!(header, paper);
        assert_ne!(header, stripe);
        assert_ne!(stripe, paper);
        assert!((1..29).all(|x| cells[(x, 2)].bg == stripe && cells[(x, 3)].bg == stripe));

        reader.turn(true, 1);
        let next = surface(&mut reader, 30, 6, theme);
        assert_eq!(next.buffer()[(2, 0)].bg, header);
        assert_eq!(next.buffer()[(2, 2)].bg, paper);
        assert_eq!(next.buffer()[(2, 3)].bg, stripe);
        let copy = reader.copy_text();
        let mono = surface(&mut reader, 30, 6, Theme::new(false));
        assert_eq!(mono.buffer()[(0, 2)].symbol(), " ");
        assert_eq!(mono.buffer()[(0, 3)].symbol(), "│");
        assert_eq!(reader.copy_text(), copy);
    }

    #[test]
    fn table_cells_wrap_in_their_own_columns_and_copy_in_place() {
        let doc = Arc::new(Document::parse(
            "| Key or command | Action |\n| --- | --- |\n\
             | `j` / `k` | Move through the files in the current directory |\n\
             | `n` | [Next match](#match) |",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        let screen = draw(&mut reader, 46, 16, true);
        let copy = reader.copy_text().unwrap();
        assert!(!copy.contains('|'), "{copy}");
        let lines: Vec<_> = copy.lines().collect();
        let column = lines[0].find("Action").unwrap();
        let next = lines
            .iter()
            .find(|line| line.contains("Next match"))
            .unwrap();
        assert_eq!(lines[2].find("Move through"), Some(column));
        assert_eq!(next.find("Next match"), Some(column));
        assert!(next.starts_with('n'));
        assert!(lines[3].starts_with(' '));
        assert!(screen.contains("Next match"));
        assert_eq!(reader.target(), Some("#match"));
        assert_eq!(
            reader.hits[0].1.x,
            reader.area.x + unicode_width::UnicodeWidthStr::width(&lines[0][..column]) as u16
        );
    }

    #[test]
    fn controls_heading_travels_with_the_header_and_rows_stay_intact() {
        let doc = Arc::new(Document::parse(
            "Intro\n\nBefore\n\n## Controls\n\n\
             | Key | Action |\n| --- | --- |\n\
             | One | The first action |\n\
             | Two | The second action |\n\
             | Three | The third action extends over two lines |\n\
             | Four | The last action |\n",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        reader.reflow(30, 7);
        let copy = reader.copy_text().unwrap();
        assert!(!copy.contains("Controls"), "{copy}");
        reader.turn(true, 1);
        let first = reader.copy_text().unwrap();
        assert!(first.starts_with("Controls\n\nKey"), "{first}");
        assert!(first.contains("One") && first.contains("Two") && !first.contains("Three"));
        reader.turn(true, 1);
        let second = reader.copy_text().unwrap();
        assert!(
            second.starts_with("Key") && second.contains("Three") && second.contains("Four"),
            "{second}"
        );
        let anchor = reader.anchor;
        reader.reflow(23, 7);
        let current = reader.copy_text().unwrap();
        assert!(current.contains("Three"), "{current}");
        assert_eq!(reader.layout.as_ref().unwrap().page_at(anchor), reader.page);
    }

    #[test]
    fn wrapped_links_in_neighboring_cells_each_have_one_stop() {
        let doc = Arc::new(Document::parse(
            "First | Second\n---|---\n\
             [An example of a wrapped left cell](left.md) | [A link in the right cell](right.md)",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        draw(&mut reader, 34, 16, true);
        assert_eq!(reader.links.len(), 2);
        assert_eq!(reader.target(), Some("left.md"));
        reader.event(Event::Action(Action::Right, 1), Instant::now());
        assert_eq!(reader.target(), Some("right.md"));
        draw(&mut reader, 22, 18, false);
        assert_eq!(reader.target(), Some("right.md"));
        assert!(
            reader
                .copy_text()
                .unwrap()
                .contains("Second\n  A link in the")
        );
        reader.event(Event::Action(Action::Right, 1), Instant::now());
        assert_eq!(reader.target(), Some("left.md"));
    }

    #[test]
    fn tables_measure_display_cells_and_respect_markdown_alignment() {
        let doc = Arc::new(Document::parse(
            "Name | Side | Score\n:---|:---:|---:\n\
             **界** | e\u{301} | 7\n\
             A\\|B | east | 1200\n\
             xyz | | 0\n\n\
             ```\nCode | only\n--- | ---\n```",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        reader.reflow(19, 20);
        let copy = reader.copy_text().unwrap();
        assert!(copy.contains("Name │ Side │ Score"), "{copy}");
        assert!(copy.contains("界   │  e\u{301}   │     7"), "{copy}");
        assert!(copy.contains("A|B  │ east │  1200"), "{copy}");
        assert!(copy.contains("xyz  │      │     0"), "{copy}");
        assert!(copy.contains("Code | only\n--- | ---"), "{copy}");

        for width in [20, 32, 92, 240] {
            reader.reflow(width, 20);
            let copy = reader.copy_text().unwrap();
            for row in copy.lines().take(5) {
                assert_eq!(
                    unicode_width::UnicodeWidthStr::width(row),
                    usize::from(width),
                    "{row}"
                );
            }
        }
    }

    #[test]
    fn fenced_colors_follow_the_theme_and_survive_wrapping_with_unicode_and_blank_lines() {
        let doc = Arc::new(Document::parse(
            "```rust,no_run\n/* a\n\nb */\nlet x = \"界e\u{301} hello\";\n```\n\n```unknown\nlet y\n```",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        for name in [BuiltinTheme::CatppuccinMocha, BuiltinTheme::CatppuccinLatte] {
            let theme = Theme::builtin(name, true);
            let narrow = surface(&mut reader, 16, 14, theme);
            let cells = narrow.buffer();
            assert_eq!(cells[(2, 2)].fg, theme.style(Role::Muted).fg.unwrap());
            assert_eq!(cells[(2, 4)].symbol(), " ");
            assert_eq!(cells[(3, 4)].symbol(), "h");
            assert_eq!(cells[(3, 4)].fg, theme.style(Role::CodeString).fg.unwrap());
            assert_eq!(cells[(2, 6)].fg, theme.style(Role::Accent3).fg.unwrap());
            let wide = surface(&mut reader, 42, 14, theme);
            assert!(wide.text().contains("let x = \"界e\u{301} hello\";"));
            assert!(
                reader
                    .copy_text()
                    .unwrap()
                    .contains("/* a\n\nb */\nlet x = \"界e\u{301} hello\";")
            );
        }
    }

    #[test]
    fn code_blocks_fill_the_reading_width_including_wrapped_and_blank_lines() {
        let doc = Arc::new(Document::parse(
            "`inline`\n\n```sh\n0123456789012345678901\n\n  echo ok\n```\n\n    indented\n\n```\n```\n\nProse follows.",
            "test",
        ));
        let mut reader = Reader::new(doc, Position::default());
        for name in [BuiltinTheme::CatppuccinMocha, BuiltinTheme::CatppuccinLatte] {
            let page = surface(&mut reader, 24, 16, Theme::builtin(name, true));
            let cells = page.buffer();
            let paper = cells[(0, 0)].bg;
            let code = cells[(2, 2)].bg;
            assert_ne!(code, paper);
            for y in [2, 3, 4, 5, 7] {
                assert!((1..23).all(|x| cells[(x, y)].bg == code));
                assert_eq!(cells[(0, y)].bg, paper);
                assert_eq!(cells[(23, y)].bg, paper);
            }
            for y in [0, 1, 6, 8, 9] {
                assert_eq!(cells[(2, y)].bg, paper);
            }
            assert!(
                reader
                    .copy_text()
                    .unwrap()
                    .contains("01\n\n  echo ok\n\nindented\n\nProse follows.")
            );
        }
    }

    #[test]
    fn reflow_at_a_repeated_header_keeps_the_visible_body_row() {
        let text = format!(
            "[Key](keys.md) | Value\n--- | ---\n{}",
            (1..=20)
                .map(|i| format!("a{i} | row-{i:02}\n"))
                .collect::<String>()
        );
        let doc = Arc::new(Document::parse(&text, "test"));
        let mut reader = Reader::new(doc, Position::default());
        draw(&mut reader, 42, 10, true);
        reader.turn(true, 1);
        draw(&mut reader, 42, 10, true);
        assert!(reader.copy_text().unwrap().contains("row-07"));
        assert_eq!(reader.target(), Some("keys.md"));
        draw(&mut reader, 36, 10, true);
        assert!(reader.copy_text().unwrap().contains("row-07"));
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

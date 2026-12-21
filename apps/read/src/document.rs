use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

mod code;
mod details;
mod figures;
mod table;
use code::Highlight;
use table::Table;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Text,
    Heading,
    Code,
    Muted,
    Rule,
}
#[derive(Clone, Debug, Default)]
pub struct Glyph {
    pub text: String,
    pub width: u16,
    pub ink: Ink,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub link: Option<usize>,
}
#[derive(Default, Debug)]
pub struct Block {
    pub glyphs: Vec<Glyph>,
    pub heading: bool,
    pub literal: bool,
    detail_item: bool,
    figures: Vec<figures::Figure>,
    highlight: Highlight,
    table: Option<Box<Table>>,
}
#[derive(Debug)]
pub struct Heading {
    pub title: String,
    pub slug: String,
    pub block: usize,
}
#[derive(Default, Debug)]
pub enum Format {
    #[default]
    Markdown,
    Source,
    Details(String),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    Url(String),
    Image(String),
    Summary(usize),
}
#[derive(Default, Debug)]
pub struct Document {
    pub format: Format,
    pub title: String,
    pub blocks: Vec<Block>,
    pub links: Vec<Link>,
    sections: BTreeMap<usize, details::Section>,
    pub headings: Vec<Heading>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub block: usize,
    pub glyph: usize,
}
impl Document {
    pub fn parse(source: &str, fallback: &str) -> Self {
        let mut doc = Self {
            title: fallback.into(),
            ..Self::default()
        };
        let mut block = Block::default();
        let mut ink = Ink::Text;
        let mut fence = None;
        let (mut bold, mut italic, mut strike) = (0usize, 0usize, 0usize);
        let mut link = None;
        let mut image_link = None;
        let mut image_depth = 0usize;
        let mut quote = 0usize;
        let mut lists: Vec<Option<u64>> = vec![];
        let mut explicit_slug = None;
        let mut next_suffix = BTreeMap::new();
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_HEADING_ATTRIBUTES;
        let (markdown, mut boundaries) = details::prepare(source, options);
        let mut sections = Vec::new();
        for (event, span) in Parser::new_ext(&markdown, options).into_offset_iter() {
            let mut text = String::new();
            let mut flush = false;
            let mut local_ink = ink;
            match event {
                Event::Start(Tag::Heading { id, .. }) => {
                    push_block(&mut doc.blocks, &mut block);
                    block.heading = true;
                    ink = Ink::Heading;
                    explicit_slug = id.map(|v| v.into_string());
                }
                Event::End(TagEnd::Heading(_)) => {
                    let title: String = block.glyphs.iter().map(|g| g.text.as_str()).collect();
                    let base = explicit_slug.take().unwrap_or_else(|| slug(&title));
                    if doc.headings.is_empty() {
                        doc.title = title.clone();
                    }
                    doc.headings.push(Heading {
                        title,
                        slug: unique_slug(base, &mut next_suffix),
                        block: doc.blocks.len(),
                    });
                    push_block(&mut doc.blocks, &mut block);
                    ink = if quote > 0 { Ink::Muted } else { Ink::Text };
                }
                Event::Start(Tag::Table(alignments)) => {
                    push_block(&mut doc.blocks, &mut block);
                    block.table = Some(Box::new(Table::new(alignments)));
                }
                Event::End(TagEnd::TableCell) => {
                    if let Some(table) = &mut block.table {
                        table.end_cell(block.glyphs.len());
                    }
                }
                Event::End(TagEnd::Table) => flush = true,
                Event::Start(Tag::CodeBlock(kind)) => {
                    push_block(&mut doc.blocks, &mut block);
                    block.literal = true;
                    if let CodeBlockKind::Fenced(info) = kind
                        && !info.is_empty()
                    {
                        fence = Some(info);
                    }
                    ink = Ink::Code;
                }
                Event::End(TagEnd::CodeBlock) => {
                    if let Some(info) = fence.take() {
                        block.highlight = Highlight::fence(&block.glyphs, &info);
                    }
                    flush = true;
                    ink = Ink::Text;
                }
                Event::Start(Tag::BlockQuote(_)) => {
                    quote += 1;
                    ink = Ink::Muted;
                }
                Event::End(TagEnd::BlockQuote(_)) => {
                    quote = quote.saturating_sub(1);
                    ink = Ink::Text;
                    flush = true;
                }
                Event::Start(Tag::List(start)) => lists.push(start),
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                    flush = true;
                }
                Event::Start(Tag::Item) => {
                    push_block(&mut doc.blocks, &mut block);
                    block.detail_item = !sections.is_empty();
                    let indent = lists.len().saturating_sub(1) + usize::from(block.detail_item);
                    text.push_str(&"  ".repeat(indent));
                    match lists.last_mut() {
                        Some(Some(n)) => {
                            text.push_str(&format!("{n}. "));
                            *n += 1;
                        }
                        _ => text.push_str("• "),
                    }
                }
                Event::End(TagEnd::Item | TagEnd::Paragraph) => flush = true,
                Event::Start(Tag::Strong | Tag::TableHead) => bold += 1,
                Event::End(TagEnd::Strong | TagEnd::TableHead) => bold = bold.saturating_sub(1),
                Event::Start(Tag::Emphasis) => italic += 1,
                Event::End(TagEnd::Emphasis) => italic = italic.saturating_sub(1),
                Event::Start(Tag::Strikethrough) => strike += 1,
                Event::End(TagEnd::Strikethrough) => strike = strike.saturating_sub(1),
                Event::Start(Tag::Link { dest_url, .. }) if image_depth == 0 => {
                    link = Some(doc.links.len());
                    doc.links.push(Link::Url(dest_url.into_string()));
                }
                Event::End(TagEnd::Link) if image_depth == 0 => link = None,
                Event::Start(Tag::Image { dest_url, .. }) => {
                    if image_depth == 0 {
                        let url = dest_url.into_string();
                        if link.is_none() && !url.is_empty() {
                            image_link = Some(doc.links.len());
                            doc.links.push(Link::Image(url.clone()));
                        }
                        if !block.heading {
                            block.start_figure(url);
                        }
                    }
                    image_depth += 1;
                    text.push_str("[image: ");
                }
                Event::End(TagEnd::Image) => {
                    image_depth -= 1;
                    if image_depth == 0 {
                        block.end_figure();
                    }
                    text.push(']');
                }
                Event::Text(value) => text.push_str(&value),
                Event::Code(value) => {
                    text.push_str(&value);
                    local_ink = Ink::Code;
                }
                Event::SoftBreak => text.push(' '),
                Event::HardBreak => text.push('\n'),
                Event::TaskListMarker(done) => text.push_str(if done { "[x] " } else { "[ ] " }),
                Event::Rule => {
                    push_block(&mut doc.blocks, &mut block);
                    text.push_str("────────");
                    flush = true;
                }
                Event::Html(value) | Event::InlineHtml(value) => {
                    if let Some(edge) = boundaries.remove(&span.start) {
                        push_block(&mut doc.blocks, &mut block);
                        doc.boundary(edge, &mut sections);
                        continue;
                    }
                    text.push_str(&value);
                    local_ink = Ink::Code;
                }
                _ => (),
            }
            block
                .glyphs
                .extend(glyphs(&clean_text(&text)).map(|g| Glyph {
                    ink: local_ink,
                    bold: bold > 0,
                    italic: italic > 0,
                    strike: strike > 0,
                    link: link.or(image_link),
                    ..g
                }));
            if image_depth == 0 {
                image_link = None;
            }
            if flush {
                push_block(&mut doc.blocks, &mut block);
            }
        }
        push_block(&mut doc.blocks, &mut block);
        if doc.blocks.is_empty() {
            doc.blocks.push(Block::default());
        }
        doc
    }
    pub fn expanded_at(&self, anchor: Position) -> BTreeSet<usize> {
        self.sections
            .iter()
            .filter_map(|(&start, section)| {
                (section.open || start < anchor.block && anchor.block < section.end)
                    .then_some(start)
            })
            .collect()
    }
    pub fn anchor(&self, fragment: &str) -> Result<Position, String> {
        if fragment.is_empty() {
            return Ok(Position::default());
        }
        match self.format {
            Format::Source => return self.line_anchor(fragment),
            Format::Details(_) => return Ok(Position::default()),
            Format::Markdown => (),
        }
        self.headings
            .iter()
            .find(|h| h.slug == fragment)
            .map(|h| Position {
                block: h.block,
                glyph: 0,
            })
            .ok_or_else(|| format!("No heading #{fragment} in {}", self.title))
    }
}
fn push_block(blocks: &mut Vec<Block>, block: &mut Block) {
    let block = std::mem::take(block);
    if block.table.is_some() || !block.glyphs.is_empty() {
        blocks.push(block);
    }
}
fn unique_slug(base: String, next_suffix: &mut BTreeMap<String, usize>) -> String {
    let mut candidate = base.clone();
    while let Some(suffix) = next_suffix.get_mut(&base) {
        candidate = format!("{base}-{suffix}");
        *suffix += 1;
        if !next_suffix.contains_key(&candidate) {
            break;
        }
    }
    next_suffix.insert(candidate.clone(), 1);
    candidate
}
fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_whitespace() {
                Some('-')
            } else if c.is_alphanumeric() || c == '-' || c == '_' {
                Some(c)
            } else {
                None
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
enum Run {
    Source(Range<usize>),
    Decoration(Glyph),
    Picture {
        range: Range<usize>,
        area: myr::render::Rect,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum Band {
    TableHeader,
    TableRow,
    CodeBlock,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub band: Option<Band>,
    pub rows: u16,
    block: usize,
    runs: Vec<Run>,
    repeated: bool,
}

impl Line {
    fn new(block: usize) -> Self {
        Self {
            block,
            rows: 1,
            runs: Vec::new(),
            repeated: false,
            band: None,
        }
    }

    fn text(block: usize, range: Range<usize>) -> Self {
        Self {
            runs: vec![Run::Source(range)],
            ..Self::new(block)
        }
    }

    pub fn glyphs<'a>(&'a self, doc: &'a Document) -> impl Iterator<Item = &'a Glyph> {
        self.text_runs(doc, true)
    }

    pub fn text_runs<'a>(
        &'a self,
        doc: &'a Document,
        include_alt: bool,
    ) -> impl Iterator<Item = &'a Glyph> {
        self.runs.iter().flat_map(move |run| match run {
            Run::Source(range) => &doc.blocks[self.block].glyphs[range.clone()],
            Run::Decoration(glyph) => std::slice::from_ref(glyph),
            Run::Picture { range, .. } if include_alt => {
                &doc.blocks[self.block].glyphs[range.clone()]
            }
            Run::Picture { .. } => &[],
        })
    }

    fn ranges(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        self.runs.iter().filter_map(|run| match run {
            Run::Source(range) => Some(range.clone()),
            Run::Decoration(_) => None,
            Run::Picture { range, .. } => Some(range.clone()),
        })
    }

    fn position(&self) -> Option<Position> {
        if self.repeated {
            return None;
        }
        self.ranges().next().map(|range| Position {
            block: self.block,
            glyph: range.start,
        })
    }
}

#[derive(Debug)]
pub struct Pagination {
    pub pages: Vec<Vec<Line>>,
    pub width: u16,
    pub height: u16,
    used: usize,
}
impl Pagination {
    #[cfg(test)]
    fn new(doc: &Document, width: u16, height: u16) -> Self {
        Self::layout(
            doc,
            width,
            height,
            &Default::default(),
            &doc.expanded_at(Position::default()),
        )
    }

    pub fn layout(
        doc: &Document,
        width: u16,
        height: u16,
        pictures: &crate::pictures::Pictures,
        expanded: &BTreeSet<usize>,
    ) -> Self {
        let mut layout = Self {
            pages: vec![vec![]],
            width: width.max(1),
            height: height.max(1),
            used: 0,
        };
        let mut skip_until = 0;
        for (b, block) in doc.blocks.iter().enumerate() {
            if b < skip_until {
                continue;
            }
            let mut gap = Line::new(b);
            if let Some(section) = doc.sections.get(&b) {
                let open = expanded.contains(&b);
                if !open {
                    skip_until = section.end;
                } else if section.end > b + 1 {
                    layout.keep_together(2);
                }
                layout.summary(b, block, open);
            } else if let Some(table) = &block.table {
                table.paginate(&mut layout, doc, b, pictures);
            } else {
                if block.heading {
                    layout.keep_together(3);
                }
                let start = block.paginate_figures(&mut layout, b, pictures);
                layout.wrap(b, block, start..block.glyphs.len());
                if start > 0 && start == block.glyphs.len() {
                    // The frame supplies the visual gap. Keep the paragraph break for copying.
                    gap.rows = 0;
                }
            }
            let continues_list = (block.detail_item || expanded.contains(&b))
                && doc.blocks.get(b + 1).is_some_and(|next| next.detail_item);
            if !continues_list && layout.remaining() > 0 {
                layout.push(gap);
            }
        }
        layout
    }

    fn wrap(&mut self, index: usize, block: &Block, span: Range<usize>) {
        for range in block.wrap(span, usize::from(self.width)) {
            let mut line = Line::text(index, range);
            line.band = block.literal.then_some(Band::CodeBlock);
            self.push(line);
        }
    }

    fn remaining(&self) -> usize {
        usize::from(self.height) - self.used
    }

    fn keep_together(&mut self, lines: usize) {
        if self.remaining() < lines.min(usize::from(self.height)) {
            self.pages.push(vec![]);
            self.used = 0;
        }
    }

    fn begin_table(&mut self, doc: &Document, index: usize, lines: usize) {
        if self.remaining() >= lines {
            return;
        }
        let page = self.pages.last_mut().unwrap();
        if index > 0
            && doc.blocks[index - 1].heading
            && let Some(start) = page.iter().position(|line| line.block == index - 1)
            && start > 0
            && page.len() - start + lines <= usize::from(self.height)
        {
            let heading = page.split_off(start);
            self.used = heading.len();
            self.pages.push(heading);
        } else {
            self.keep_together(lines);
        }
    }

    fn push(&mut self, line: Line) {
        let rows = usize::from(line.rows);
        self.keep_together(rows);
        self.used += rows;
        self.pages.last_mut().unwrap().push(line);
    }

    pub fn page_start(&self, page: usize) -> Position {
        self.pages[page]
            .iter()
            .find_map(Line::position)
            .unwrap_or_default()
    }

    pub fn links(&self, doc: &Document, page: usize) -> Vec<(usize, Position)> {
        let mut links = BTreeMap::new();
        let start = self.page_start(page);
        for line in &self.pages[page] {
            let block = line.block;
            for glyph in line.ranges().flatten() {
                let g = &doc.blocks[block].glyphs[glyph];
                if let Some(id) = g.link
                    && g.width > 0
                    && g.text != " "
                {
                    // A repeated heading belongs to the page it labels on resize.
                    let position = if line.repeated {
                        start
                    } else {
                        Position { block, glyph }
                    };
                    links.entry(id).or_insert(position);
                }
            }
        }
        // Wrapped columns can interleave links. IDs follow Markdown source order.
        links.into_iter().collect()
    }

    pub fn page_at(&self, position: Position) -> usize {
        self.pages
            .iter()
            .position(|page| {
                page.iter().any(|line| {
                    line.block == position.block
                        && !line.repeated
                        && line.ranges().any(|range| range.contains(&position.glyph))
                })
            })
            .unwrap_or_else(|| {
                (0..self.pages.len())
                    .rfind(|&page| self.page_start(page) <= position)
                    .unwrap_or(0)
            })
    }
}

fn clean_text(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => clean.push_str("    "),
            '\n' => clean.push(c),
            c if c.is_control() => clean.push('�'),
            c => clean.push(c),
        }
    }
    clean
}

fn glyphs(text: &str) -> impl Iterator<Item = Glyph> + '_ {
    text.graphemes(true).map(|g| Glyph {
        text: g.into(),
        width: UnicodeWidthStr::width(g) as u16,
        ..Glyph::default()
    })
}

impl Block {
    fn wrap(&self, range: Range<usize>, width: usize) -> Vec<Range<usize>> {
        let mut lines = vec![];
        let mut start = range.start;
        while start < range.end {
            let (mut end, mut used, mut space) = (start, 0usize, None);
            while end < range.end {
                let g = &self.glyphs[end];
                if g.text == "\n" {
                    break;
                }
                if g.text == " " {
                    space = Some(end);
                }
                if used + usize::from(g.width) > width && end > start {
                    break;
                }
                used += usize::from(g.width);
                end += 1;
            }
            let hard_break = end < range.end && self.glyphs[end].text == "\n";
            if !self.literal
                && !hard_break
                && end < range.end
                && let Some(last) = space.filter(|i| *i > start)
            {
                end = last;
            }
            lines.push(start..end);
            start = if hard_break {
                end + 1
            } else {
                end.max(start + 1)
            };
            if !self.literal {
                while start < range.end && self.glyphs[start].text == " " {
                    start += 1;
                }
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn markdown_links_styles_and_unique_anchors() {
        let d = Document::parse(
            "# Hello world\n\n**bold** and [a *link*](two.md#part).\n\n# Hello world\n\n```\na\n\n b\n```",
            "fallback",
        );
        assert_eq!(d.title, "Hello world");
        assert_eq!(d.links, [Link::Url("two.md#part".into())]);
        assert_eq!(d.headings[1].slug, "hello-world-1");
        assert!(
            d.blocks[1]
                .glyphs
                .iter()
                .any(|g| g.link == Some(0) && g.italic)
        );
        assert!(d.blocks[1].glyphs[0].bold);
        let last = d.blocks.last().unwrap();
        assert!(last.literal);
        assert_eq!(
            last.glyphs
                .iter()
                .map(|g| g.text.as_str())
                .collect::<String>(),
            "a\n\n b\n"
        );
    }
    #[test]
    fn generated_and_explicit_ids_share_suffixes_in_source_order() {
        let doc = Document::parse(
            "# Été 界\n# Été 界-1\n# Alias {#été-界-3}\n# Été 界\n# Été 界\n\
             # Collision {#été-界-2}\n# Été 界-2\n# Exact {#e\u{301}}",
            "test",
        );
        for (block, id) in [
            "été-界",
            "été-界-1",
            "été-界-3",
            "été-界-2",
            "été-界-4",
            "été-界-2-1",
            "été-界-2-2",
            "e\u{301}",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(doc.headings[block].slug, id);
            assert_eq!(doc.anchor(id).unwrap(), Position { block, glyph: 0 });
        }
    }
    #[test]
    fn reflow_keeps_the_reading_position_and_wraps_unicode() {
        let d = Document::parse(
            &"words 界 e\u{301} another sentence with a [link](#top). ".repeat(40),
            "test",
        );
        let wide = Pagination::new(&d, 40, 9);
        let anchor = wide.page_start(2);
        let narrow = Pagination::new(&d, 17, 5);
        let page = &narrow.pages[narrow.page_at(anchor)];
        assert!(
            page.iter()
                .any(|l| l.block == anchor.block && l.ranges().any(|r| r.contains(&anchor.glyph)))
        );
        for page in &narrow.pages {
            assert!(page.len() <= 5);
            for l in page {
                assert!(l.glyphs(&d).map(|g| g.width).sum::<u16>() <= 17);
            }
        }
    }
    #[test]
    fn reflow_preserves_every_table_cell_even_when_a_row_outgrows_the_page() {
        let doc = Document::parse(
            &format!(
                "# Values\n\nName | City | Note\n---|:---:|---:\nOne | 東京 | {}\n\
                 Two | | [short](a)\nThree | only\n\nOnly | headings\n--- | ---\n",
                "long cell ".repeat(30)
            ),
            "test",
        );
        for width in [14, 20, 25, 37, 48, 92, 240] {
            for height in [1, 3, 5, 18, 60] {
                let layout = Pagination::new(&doc, width, height);
                let mut seen = doc
                    .blocks
                    .iter()
                    .map(|b| vec![0; b.glyphs.len()])
                    .collect::<Vec<_>>();
                for page in &layout.pages {
                    assert!(!page.is_empty() && page.len() <= usize::from(height));
                    for line in page {
                        assert!(line.glyphs(&doc).map(|g| g.width).sum::<u16>() <= width);
                        if !line.repeated {
                            for index in line.ranges().flatten() {
                                seen[line.block][index] += 1;
                            }
                        }
                    }
                }
                for (block, counts) in doc.blocks.iter().zip(seen) {
                    for (glyph, count) in block.glyphs.iter().zip(counts) {
                        if glyph.text != " " {
                            assert_eq!(count, 1, "{width} × {height}: {glyph:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn heading_stays_with_following_text_and_tiny_pages_progress() {
        let d = Document::parse("a\n\nb\n\n## Next\n\ncontent", "test");
        let p = Pagination::new(&d, 20, 5);
        assert_eq!(p.pages[1][0].block, 2);
        assert!(p.pages[1].iter().any(|l| l.block == 3));
        assert!(Pagination::new(&d, 0, 0).pages.len() > 1);
        assert!(d.anchor("missing").is_err());
    }
}

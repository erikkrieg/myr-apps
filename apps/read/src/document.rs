use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::Path,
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
#[derive(Debug, PartialEq, Eq)]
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
    pub source_text: String,
    pub format: Format,
    pub title: String,
    pub blocks: Vec<Block>,
    pub links: Vec<Link>,
    sections: BTreeMap<usize, details::Section>,
    page_starts: BTreeSet<usize>,
    pub headings: Vec<Heading>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub block: usize,
    pub glyph: usize,
}
impl Document {
    pub fn from_file(path: &Path, text: String) -> Self {
        let mut document = Self::parse(&text, &path.to_string_lossy());
        document.source_text = text;
        document
    }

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
        let mut key_depth = 0usize;
        let mut quote = 0usize;
        let mut lists: Vec<Option<u64>> = vec![];
        let mut explicit_slug = None;
        let mut next_suffix = BTreeMap::new();
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_GFM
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
                    ink = if quote > 0 { Ink::Muted } else { Ink::Text };
                }
                Event::Start(Tag::BlockQuote(kind)) => {
                    quote += 1;
                    ink = Ink::Muted;
                    if let Some(kind) = kind {
                        text.push_str(match kind {
                            BlockQuoteKind::Note => "Note — ",
                            BlockQuoteKind::Tip => "Tip — ",
                            BlockQuoteKind::Important => "Important — ",
                            BlockQuoteKind::Warning => "Warning — ",
                            BlockQuoteKind::Caution => "Caution — ",
                        });
                    }
                }
                Event::End(TagEnd::BlockQuote(_)) => {
                    quote = quote.saturating_sub(1);
                    ink = if quote > 0 { Ink::Muted } else { Ink::Text };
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
                Event::End(TagEnd::Item | TagEnd::Paragraph | TagEnd::HtmlBlock) => flush = true,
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
                Event::InlineHtml(tag) if tag.eq_ignore_ascii_case("<kbd>") => {
                    key_depth += 1;
                }
                Event::InlineHtml(tag) if key_depth > 0 && tag.eq_ignore_ascii_case("</kbd>") => {
                    key_depth -= 1;
                }
                Event::Text(value) => {
                    if key_depth > 0 {
                        local_ink = Ink::Code;
                    }
                    text.push_str(&value);
                }
                Event::Code(value) => {
                    text.push_str(&value);
                    local_ink = Ink::Code;
                }
                Event::SoftBreak => text.push(' '),
                Event::HardBreak => text.push('\n'),
                Event::TaskListMarker(done) => text.push_str(if done { "[x] " } else { "[ ] " }),
                Event::Rule => {
                    push_block(&mut doc.blocks, &mut block);
                    if quote == 0
                        && lists.is_empty()
                        && sections.is_empty()
                        && markdown[span].trim() == "---"
                    {
                        // Mark the next block so repeated or trailing breaks leave no blank pages.
                        doc.page_starts.insert(doc.blocks.len());
                        continue;
                    }
                    text.push_str("────────");
                    flush = true;
                }
                Event::Html(tag) if is_div_wrapper(&tag) => continue,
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
                key_depth = 0;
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
    pub hanging_indent: u16,
    block: usize,
    runs: Vec<Run>,
    repeated: bool,
    half_gap: bool,
}

impl Line {
    #[cfg(feature = "kitty")]
    pub fn heading_length_at_start(&self, doc: &Document) -> Option<usize> {
        let block = &doc.blocks[self.block];
        (block.heading && self.ranges().next()?.start == 0).then_some(block.glyphs.len())
    }

    pub fn height(&self) -> f32 {
        f32::from(self.rows) * if self.half_gap { 0.5 } else { 1. }
    }

    fn new(block: usize) -> Self {
        Self {
            block,
            rows: 1,
            hanging_indent: 0,
            runs: Vec::new(),
            repeated: false,
            half_gap: false,
            band: None,
        }
    }

    fn gap(block: usize, half_gap: bool) -> Self {
        Self {
            half_gap,
            ..Self::new(block)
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
        self.text_parts(doc, include_alt).flatten()
    }

    #[cfg(feature = "kitty")]
    pub fn positioned_text<'a>(
        &'a self,
        doc: &'a Document,
        advance: fn(&Glyph) -> f32,
    ) -> impl Iterator<Item = (usize, &'a [Glyph])> {
        self.text_parts(doc, false).scan(0, move |x, part| {
            let start = *x;
            *x += table::measure(part, advance);
            Some((start, part))
        })
    }

    fn text_parts<'a>(
        &'a self,
        doc: &'a Document,
        include_alt: bool,
    ) -> impl Iterator<Item = &'a [Glyph]> {
        self.runs.iter().map(move |run| match run {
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
    used: f32,
    book_measure: Option<fn(&Glyph) -> f32>,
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
        Self::typeset(doc, width, height, pictures, expanded, None)
    }

    pub fn typeset(
        doc: &Document,
        width: u16,
        height: u16,
        pictures: &crate::pictures::Pictures,
        expanded: &BTreeSet<usize>,
        book_measure: Option<fn(&Glyph) -> f32>,
    ) -> Self {
        let mut layout = Self {
            pages: vec![vec![]],
            width: width.max(1),
            height: height.max(1),
            used: 0.,
            book_measure,
        };
        let mut skip_until = 0;
        let mut page_start = 0;
        for (b, block) in doc.blocks.iter().enumerate() {
            if b < skip_until {
                continue;
            }
            if layout.used > 0. && doc.page_starts.contains(&b) {
                layout.finish_page(page_start, doc, pictures);
                layout.new_page();
                page_start = layout.pages.len() - 1;
            }
            let mut gap = Line::gap(b, book_measure.is_some() && !(b == 0 && block.heading));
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
                let start = block.paginate_figures(&mut layout, doc, b, pictures);
                layout.wrap(doc, b, start..block.glyphs.len());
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
        if !doc.page_starts.is_empty() {
            layout.finish_page(page_start, doc, pictures);
        }
        layout
    }

    fn finish_page(&mut self, start: usize, doc: &Document, pictures: &crate::pictures::Pictures) {
        if self.book_measure.is_none() {
            return;
        }
        let [.., page, tail] = &mut self.pages[start..] else {
            return;
        };
        if page
            .iter()
            .chain(tail.iter())
            .any(|l| l.band.is_some() || l.repeated)
        {
            return;
        }
        // A page boundary can stand in for a paragraph gap. Restore it if the break moves.
        let gap = page
            .last()
            .zip(tail.first())
            .filter(|(a, b)| !a.runs.is_empty() && a.block != b.block)
            .map(|(a, _)| Line::gap(a.block, true));
        let last_text = tail.iter().rposition(|l| !l.runs.is_empty());
        let Some(end) = last_text else { return };
        let tail_rows = tail[..=end].iter().map(Line::height).sum::<f32>();
        let page_rows = page.iter().chain(&gap).map(Line::height).sum::<f32>();
        let excess = (page_rows + tail_rows - f32::from(self.height)).ceil() as u16;
        if page
            .iter_mut()
            .any(|line| line.shrink_picture(doc, pictures, self.width, excess))
        {
            page.extend(gap);
            tail.truncate(end + 1);
            page.append(tail);
            self.pages.pop();
        } else if tail_rows <= 3. && self.height >= 8 {
            // When the text really needs another leaf, move whole paragraphs with it.
            let mut moved = tail_rows + gap.as_ref().map_or(0., Line::height);
            let mut cut = page.len();
            while moved < f32::from(self.height) / 3. && cut > 0 {
                let block = page[cut - 1].block;
                let from = page[..cut].partition_point(|line| line.block < block);
                let paragraph = &page[from..cut];
                let rows = paragraph.iter().map(Line::height).sum::<f32>();
                if from == 0
                    || doc.blocks[page[from - 1].block].heading
                    || !doc.blocks[block].figures.is_empty()
                    || moved + rows > f32::from(self.height) / 2.
                {
                    break;
                }
                cut = from;
                moved += rows;
            }
            if cut < page.len() {
                tail.splice(..0, page.drain(cut..).chain(gap));
            }
        }
        self.used = self.pages.last().unwrap().iter().map(Line::height).sum();
    }

    fn wrap(&mut self, doc: &Document, index: usize, span: Range<usize>) {
        let block = &doc.blocks[index];
        let start = span.start;
        let mut lines = Vec::new();
        let advance = if block.literal {
            cell_width
        } else {
            self.book_measure.unwrap_or(cell_width)
        };
        block.wrap_lines(
            span,
            usize::from(self.width),
            advance,
            block.literal && self.book_measure.is_some(),
            |range, indent| {
                let mut line = Line::text(index, range);
                line.band = block.literal.then_some(Band::CodeBlock);
                line.hanging_indent = indent as u16;
                lines.push(line);
            },
        );
        let count = lines.len();
        let book_text = self.book_measure.is_some() && !block.heading && self.height >= 4;
        if book_text {
            // Keep short examples intact. For longer blocks avoid orphaned first and last lines.
            let first = if block.literal && count <= usize::from(self.height / 2) {
                count
            } else {
                count.min(3)
            };
            if start == 0 {
                self.begin_block(doc, index, first);
            } else {
                self.keep_together(first);
            }
        }
        for (i, line) in lines.into_iter().enumerate() {
            if book_text && i + 2 == count {
                self.keep_together(2);
            }
            self.push(line);
        }
    }

    fn remaining(&self) -> usize {
        (f32::from(self.height) - self.used) as usize
    }

    fn new_page(&mut self) {
        self.pages.push(vec![]);
        self.used = 0.;
    }

    fn keep_together(&mut self, lines: usize) {
        if self.remaining() < lines.min(usize::from(self.height)) {
            self.new_page();
        }
    }

    fn begin_block(&mut self, doc: &Document, index: usize, lines: usize) {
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
            self.used = heading.iter().map(Line::height).sum();
            self.pages.push(heading);
        } else {
            self.keep_together(lines);
        }
    }

    fn push(&mut self, line: Line) {
        let rows = usize::from(line.rows);
        self.keep_together(rows);
        self.used += line.height();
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

fn is_div_wrapper(tag: &str) -> bool {
    let Some(inner) = tag
        .trim()
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    else {
        return false;
    };
    !inner.contains(['<', '>'])
        && inner.split_ascii_whitespace().next().is_some_and(|name| {
            name.eq_ignore_ascii_case("div") || name.eq_ignore_ascii_case("/div")
        })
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

fn cell_width(glyph: &Glyph) -> f32 {
    f32::from(glyph.width)
}

impl Block {
    fn wrap_by(
        &self,
        range: Range<usize>,
        width: usize,
        measure: fn(&Glyph) -> f32,
    ) -> Vec<Range<usize>> {
        let mut lines = vec![];
        self.wrap_lines(range, width, measure, false, |range, _| lines.push(range));
        lines
    }

    fn wrap_lines(
        &self,
        range: Range<usize>,
        width: usize,
        measure: fn(&Glyph) -> f32,
        book_code: bool,
        mut push: impl FnMut(Range<usize>, usize),
    ) {
        let mut start = range.start;
        let mut indent = 0;
        while start < range.end {
            let (mut end, mut used, mut space) = (start, indent as f32, None);
            while end < range.end {
                let g = &self.glyphs[end];
                if g.text == "\n" {
                    break;
                }
                if g.text == " " {
                    space = Some(end);
                }
                let advance = measure(g);
                if used + advance > width as f32 && end > start {
                    break;
                }
                used += advance;
                end += 1;
            }
            let hard_break = end < range.end && self.glyphs[end].text == "\n";
            if book_code && !hard_break && end < range.end {
                // Prefer a token boundary without leaving most of the line empty.
                let middle = start + (end - start) / 2;
                if let Some(split) = (middle..end)
                    .rev()
                    .find(|&i| matches!(self.glyphs[i].text.as_str(), " " | "," | "/" | "(" | "{"))
                {
                    end = split + 1;
                }
            } else if !self.literal
                && !hard_break
                && end < range.end
                && let Some(last) = space.filter(|i| *i > start)
            {
                end = last;
            }
            push(start..end, indent);
            if book_code {
                if hard_break {
                    indent = 0;
                } else if indent == 0 && end < range.end {
                    let spaces = self.glyphs[start..end]
                        .iter()
                        .take_while(|g| g.text == " ")
                        .count();
                    indent = (spaces + 2).min(width / 3);
                }
            }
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_labels_and_key_names_read_as_text() {
        let doc = Document::parse("> [!TIP]\n> Press <kbd>Esc</kbd>.\n\nContinue.", "Guide");
        assert_eq!(doc.blocks.len(), 2);
        let tip = &doc.blocks[0].glyphs;
        assert_eq!(
            tip.iter().map(|g| g.text.as_str()).collect::<String>(),
            "Tip — Press Esc."
        );
        assert!(tip.iter().any(|g| g.ink == Ink::Muted));
        assert!(doc.blocks[1].glyphs.iter().all(|g| g.ink == Ink::Text));
    }

    #[test]
    fn layout_wrappers_leave_their_contents_and_html_examples_visible() {
        let doc = Document::parse(
            "<div align=\"center\">\n\n[Guide](guide.md)\n\n</div>\n\n<div>Example</div>\n\n`<div>`",
            "Links",
        );
        let rendered = doc
            .blocks
            .iter()
            .map(|b| b.glyphs.iter().map(|g| g.text.as_str()).collect::<String>())
            .collect::<Vec<_>>();
        assert_eq!(rendered, ["Guide", "<div>Example</div>\n", "<div>"]);
        assert_eq!(doc.links, [Link::Url("guide.md".into())]);
    }

    #[test]
    fn keyboard_markup_uses_inline_code_and_leaves_literal_examples_alone() {
        let doc = Document::parse(
            "Press <kbd>Ctrl-c</kbd> or <KBD>Esc</KBD>.\n\n`<kbd>j</kbd>`\n\n```html\n<kbd>k</kbd>\n```",
            "Keys",
        );
        let text = |i: usize| {
            doc.blocks[i]
                .glyphs
                .iter()
                .map(|g| g.text.as_str())
                .collect::<String>()
        };
        assert_eq!(text(0), "Press Ctrl-c or Esc.");
        let glyphs = &doc.blocks[0].glyphs;
        assert!(glyphs[6..12].iter().all(|g| g.ink == Ink::Code));
        assert!(glyphs[12..16].iter().all(|g| g.ink == Ink::Text));
        assert_eq!(text(1), "<kbd>j</kbd>");
        assert_eq!(text(2).trim_end(), "<kbd>k</kbd>");
    }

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
    fn only_standalone_three_dash_rules_break_pages() {
        let doc = Document::parse(
            "Heading\n---\n\n```\n---\n```\n\n> ---\n\n***\n\n----\n\nA | B\n--- | ---\n1 | 2\n\n---\r\n\r\nEnd",
            "test",
        );
        assert_eq!(doc.headings[0].title, "Heading");
        let plain_rules = doc.blocks.iter().filter(|block| {
            block
                .glyphs
                .iter()
                .map(|g| g.text.as_str())
                .collect::<String>()
                == "────────"
        });
        assert_eq!(plain_rules.count(), 3);
        for measure in [None, Some(cell_width as fn(&Glyph) -> f32)] {
            let layout = Pagination::typeset(
                &doc,
                80,
                40,
                &Default::default(),
                &Default::default(),
                measure,
            );
            assert_eq!(layout.pages.len(), 2);
            let text = |page: usize| {
                layout.pages[page]
                    .iter()
                    .flat_map(|line| line.glyphs(&doc))
                    .map(|glyph| glyph.text.as_str())
                    .collect::<String>()
            };
            assert!(text(0).contains("---"));
            assert_eq!(text(1), "End");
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

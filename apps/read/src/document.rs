use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Text,
    Heading,
    Code,
    Quote,
}
#[derive(Clone, Debug)]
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
}
#[derive(Debug)]
pub struct Heading {
    pub title: String,
    pub slug: String,
    pub block: usize,
}
#[derive(Debug)]
pub struct Document {
    pub title: String,
    pub blocks: Vec<Block>,
    pub links: Vec<String>,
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
            blocks: vec![],
            links: vec![],
            headings: vec![],
        };
        let mut block = Block::default();
        let mut ink = Ink::Text;
        let (mut bold, mut italic, mut strike) = (0usize, 0usize, 0usize);
        let mut link = None;
        let mut quote = 0usize;
        let mut lists: Vec<Option<u64>> = vec![];
        let mut explicit_slug = None;
        let mut next_suffix = BTreeMap::new();
        let options = Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_HEADING_ATTRIBUTES;
        for event in Parser::new_ext(source, options) {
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
                    ink = if quote > 0 { Ink::Quote } else { Ink::Text };
                }
                Event::Start(Tag::CodeBlock(_)) => {
                    push_block(&mut doc.blocks, &mut block);
                    block.literal = true;
                    ink = Ink::Code;
                }
                Event::End(TagEnd::CodeBlock) => {
                    flush = true;
                    ink = Ink::Text;
                }
                Event::Start(Tag::BlockQuote(_)) => {
                    quote += 1;
                    ink = Ink::Quote;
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
                    text.push_str(&"  ".repeat(lists.len().saturating_sub(1)));
                    match lists.last_mut() {
                        Some(Some(n)) => {
                            text.push_str(&format!("{n}. "));
                            *n += 1;
                        }
                        _ => text.push_str("• "),
                    }
                }
                Event::End(TagEnd::Item | TagEnd::Paragraph) => flush = true,
                Event::Start(Tag::Strong) => bold += 1,
                Event::End(TagEnd::Strong) => bold = bold.saturating_sub(1),
                Event::Start(Tag::Emphasis) => italic += 1,
                Event::End(TagEnd::Emphasis) => italic = italic.saturating_sub(1),
                Event::Start(Tag::Strikethrough) => strike += 1,
                Event::End(TagEnd::Strikethrough) => strike = strike.saturating_sub(1),
                Event::Start(Tag::Link { dest_url, .. }) => {
                    link = Some(doc.links.len());
                    doc.links.push(dest_url.into_string());
                }
                Event::End(TagEnd::Link) => link = None,
                Event::Start(Tag::Image { .. }) => text.push_str("[image: "),
                Event::End(TagEnd::Image) => text.push(']'),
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
                    text.push_str(&value);
                    local_ink = Ink::Code;
                }
                _ => (),
            }
            let text: String = text
                .chars()
                .flat_map(|c| {
                    if c == '\t' {
                        "    ".chars().collect::<Vec<_>>()
                    } else if c == '\n' || !c.is_control() {
                        vec![c]
                    } else {
                        vec!['�']
                    }
                })
                .collect();
            for g in text.graphemes(true) {
                block.glyphs.push(Glyph {
                    text: g.into(),
                    width: UnicodeWidthStr::width(g) as u16,
                    ink: local_ink,
                    bold: bold > 0,
                    italic: italic > 0,
                    strike: strike > 0,
                    link,
                });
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
    pub fn anchor(&self, fragment: &str) -> Result<Position, String> {
        if fragment.is_empty() {
            return Ok(Position::default());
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
    if !block.glyphs.is_empty() {
        blocks.push(std::mem::take(block));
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
pub struct Line {
    pub block: usize,
    pub start: usize,
    pub end: usize,
}
impl Line {
    pub fn position(&self) -> Position {
        Position {
            block: self.block,
            glyph: self.start,
        }
    }
}
#[derive(Debug)]
pub struct Pagination {
    pub pages: Vec<Vec<Line>>,
    pub width: u16,
    pub height: u16,
}
impl Pagination {
    pub fn new(doc: &Document, width: u16, height: u16) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let mut pages = vec![vec![]];
        for (b, block) in doc.blocks.iter().enumerate() {
            let lines = wrap(block, b, width);
            let remaining = height as usize - pages.last().unwrap().len();
            if block.heading
                && remaining < 3usize.min(height as usize)
                && !pages.last().unwrap().is_empty()
            {
                pages.push(vec![]);
            }
            for line in lines {
                if pages.last().unwrap().len() == height as usize {
                    pages.push(vec![]);
                }
                pages.last_mut().unwrap().push(line);
            }
            if pages.last().unwrap().len() < height as usize {
                pages.last_mut().unwrap().push(Line {
                    block: b,
                    start: block.glyphs.len(),
                    end: block.glyphs.len(),
                });
            }
        }
        Self {
            pages,
            width,
            height,
        }
    }
    pub fn page_at(&self, position: Position) -> usize {
        self.pages
            .iter()
            .position(|page| {
                page.iter().any(|l| {
                    l.block == position.block && l.start <= position.glyph && position.glyph < l.end
                })
            })
            .unwrap_or_else(|| {
                self.pages
                    .iter()
                    .rposition(|p| p.first().is_some_and(|l| l.position() <= position))
                    .unwrap_or(0)
            })
    }
}
fn wrap(block: &Block, b: usize, width: u16) -> Vec<Line> {
    let mut lines = vec![];
    let mut start = 0;
    while start < block.glyphs.len() {
        let (mut end, mut used, mut space) = (start, 0usize, None);
        while end < block.glyphs.len() {
            let g = &block.glyphs[end];
            if g.text == "\n" {
                break;
            }
            if used + usize::from(g.width) > usize::from(width) && end > start {
                break;
            }
            used += usize::from(g.width);
            if g.text == " " {
                space = Some(end);
            }
            end += 1;
        }
        let hard_break = block.glyphs.get(end).is_some_and(|g| g.text == "\n");
        if !block.literal
            && !hard_break
            && end < block.glyphs.len()
            && let Some(last) = space.filter(|i| *i > start)
        {
            end = last;
        }
        lines.push(Line {
            block: b,
            start,
            end,
        });
        start = if hard_break {
            end + 1
        } else {
            end.max(start + 1)
        };
        if !block.literal {
            while block.glyphs.get(start).is_some_and(|g| g.text == " ") {
                start += 1;
            }
        }
    }
    lines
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
        assert_eq!(d.links, ["two.md#part"]);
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
        let anchor = wide.pages[2][0].position();
        let narrow = Pagination::new(&d, 17, 5);
        let page = &narrow.pages[narrow.page_at(anchor)];
        assert!(
            page.iter().any(|l| l.block == anchor.block
                && l.start <= anchor.glyph
                && anchor.glyph < l.end)
        );
        for page in &narrow.pages {
            assert!(page.len() <= 5);
            for l in page {
                assert!(
                    d.blocks[l.block].glyphs[l.start..l.end]
                        .iter()
                        .map(|g| g.width)
                        .sum::<u16>()
                        <= 17
                );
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

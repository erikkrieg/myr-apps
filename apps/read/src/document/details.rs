use super::{Block, Document, Glyph, Line, Link, Pagination, Run, clean_text, glyphs};
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

#[derive(Debug)]
pub(super) struct Section {
    pub end: usize,
    pub open: bool,
    label: String,
}

pub(super) enum Boundary<'a> {
    Start { open: bool, label: &'a str },
    End,
}

// Markdown treats a block of HTML as opaque until the next blank line. Give
// paired delimiters their own blocks so compact bodies share the document's
// Markdown parser, reference definitions and heading IDs.
pub(super) fn prepare(
    source: &str,
    options: Options,
) -> (Cow<'_, str>, BTreeMap<usize, Boundary<'_>>) {
    let mut boundaries = BTreeMap::new();
    let tags = tags(source, options);
    let mut stack = Vec::new();
    let mut edits = Vec::new();
    for (i, (span, name)) in tags.iter().enumerate() {
        if *name == "details" {
            let open = has_open(&source[span.start + "<details".len()..span.end - 1]);
            let mut start = span.clone();
            let label = match &tags[i + 1..] {
                [(left, "summary"), (right, "/summary"), ..]
                    if source[span.end..left.start].trim().is_empty() =>
                {
                    start.end = right.end;
                    &source[left.end..right.start]
                }
                _ => "",
            };
            stack.push((start, Boundary::Start { open, label }));
        } else if *name == "/details"
            && let Some(start) = stack.pop()
        {
            edits.push(start);
            edits.push((span.clone(), Boundary::End));
        }
    }
    if edits.is_empty() {
        return (source.into(), boundaries);
    }
    edits.sort_unstable_by_key(|(span, _)| span.start);
    let mut markdown = String::with_capacity(source.len());
    let mut previous = 0;
    for (span, edge) in edits {
        markdown.push_str(&source[previous..span.start]);
        markdown.push_str("\n\n");
        let offset = markdown.len();
        markdown.push_str(match edge {
            Boundary::Start { .. } => "<details>\n\n",
            Boundary::End => "</details>\n\n",
        });
        boundaries.insert(offset, edge);
        previous = span.end;
    }
    markdown.push_str(&source[previous..]);
    (markdown.into(), boundaries)
}

// A nonbreaking space starts a paragraph without adding visible caption text.
// Keeping line breaks one byte wide preserves offsets within raw HTML blocks.
const INLINE_PREFIX: &str = "\u{a0}";

fn inline_context(source: &str) -> String {
    format!("{INLINE_PREFIX}{}", source.replace(['\n', '\r'], " "))
}

fn begins_with(text: &str, name: &str) -> bool {
    text.get(..name.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(name))
}

fn tags(source: &str, options: Options) -> Vec<(Range<usize>, &'static str)> {
    let mut tags = Vec::new();
    if !source.split('<').any(|s| begins_with(s, "details")) {
        return tags;
    }
    let mut record = |span: Range<usize>| {
        let raw = &source[span.start + 1..span.end - 1];
        let name = raw.split_ascii_whitespace().next().unwrap_or_default();
        if !raw.ends_with('/')
            && let Some(kind) = ["details", "/details", "summary", "/summary"]
                .into_iter()
                .find(|tag| name.eq_ignore_ascii_case(tag))
        {
            tags.push((span, kind));
        }
    };
    for (event, span) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
            Event::InlineHtml(_) => record(span),
            Event::Start(Tag::HtmlBlock) => {
                let raw = &source[span.clone()];
                let first = raw.trim_start_matches(['<', '/']);
                if !begins_with(first, "details") && !begins_with(first, "summary") {
                    continue;
                }
                let inline = inline_context(raw);
                for (token, range) in Parser::new(&inline).into_offset_iter() {
                    if matches!(token, Event::InlineHtml(_)) {
                        record(
                            span.start + range.start - INLINE_PREFIX.len()
                                ..span.start + range.end - INLINE_PREFIX.len(),
                        );
                    }
                }
            }
            _ => (),
        }
    }
    tags
}

fn has_open(mut attrs: &str) -> bool {
    while !attrs.trim_start().is_empty() {
        attrs = attrs.trim_start();
        let end = attrs
            .find([' ', '\t', '\n', '\r', '='])
            .unwrap_or(attrs.len());
        if attrs[..end].eq_ignore_ascii_case("open") {
            return true;
        }
        attrs = attrs[end..].trim_start();
        if let Some(value) = attrs.strip_prefix('=') {
            let value = value.trim_start();
            attrs = match value.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    value[1..].split_once(quote).map_or("", |(_, tail)| tail)
                }
                _ => value
                    .split_once(char::is_whitespace)
                    .map_or("", |(_, tail)| tail),
            };
        }
    }
    false
}

fn caption(label: &str) -> String {
    let mut text = String::new();
    for event in Parser::new(&inline_context(label)) {
        match event {
            Event::Text(s) | Event::Code(s) => text.push_str(&s),
            Event::InlineHtml(tag)
                if tag
                    .trim_end_matches(['>', '/', ' '])
                    .eq_ignore_ascii_case("<br") =>
            {
                text.push(' ')
            }
            _ => (),
        }
    }
    if text.trim().is_empty() {
        return "Details".into();
    }
    clean_text(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

impl Document {
    pub fn restore_sections(&self, old: &Self, expanded: &BTreeSet<usize>) -> BTreeSet<usize> {
        // Match repeated summaries in reading order. A changed open attribute takes precedence.
        let mut choices = BTreeMap::<_, Vec<bool>>::new();
        for (&index, section) in old.sections.iter().rev() {
            choices
                .entry((&section.label, section.open))
                .or_default()
                .push(expanded.contains(&index));
        }
        self.sections
            .iter()
            .filter_map(|(&index, section)| {
                choices
                    .get_mut(&(&section.label, section.open))
                    .and_then(Vec::pop)
                    .unwrap_or(section.open)
                    .then_some(index)
            })
            .collect()
    }

    pub(super) fn boundary(&mut self, edge: Boundary<'_>, stack: &mut Vec<usize>) {
        let block = self.blocks.len();
        match edge {
            Boundary::Start { label, open } => {
                let id = self.links.len();
                self.links.push(Link::Summary(block));
                let label = caption(label);
                let glyphs = glyphs(&label)
                    .map(|g| Glyph {
                        link: Some(id),
                        bold: true,
                        ..g
                    })
                    .collect();
                self.sections.insert(
                    block,
                    Section {
                        end: block + 1,
                        open,
                        label,
                    },
                );
                stack.push(block);
                self.blocks.push(Block {
                    glyphs,
                    ..Block::default()
                });
            }
            Boundary::End => {
                if let Some(start) = stack.pop() {
                    self.sections.get_mut(&start).unwrap().end = block;
                }
            }
        }
    }
}

impl Pagination {
    pub(super) fn summary(&mut self, index: usize, block: &Block, open: bool) {
        let indent = if self.width > 2 { 2 } else { 0 };
        let width = usize::from(self.width - indent);
        for range in block.wrap_by(
            0..block.glyphs.len(),
            width,
            self.book_measure.unwrap_or(super::cell_width),
        ) {
            let mut line = Line::text(index, range.clone());
            if indent > 0 {
                let prefix = if range.start != 0 {
                    "  "
                } else if open {
                    "▾ "
                } else {
                    "▸ "
                };
                line.runs.insert(
                    0,
                    Run::Decoration(Glyph {
                        text: prefix.into(),
                        width: indent,
                        link: block.glyphs[0].link,
                        ..Glyph::default()
                    }),
                );
            }
            self.push(line);
        }
    }
}

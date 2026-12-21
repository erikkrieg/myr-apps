use super::{Block, Document, Format, Glyph, Line, Position, clean_text, glyphs};
use myr::{render::Line as StyledLine, text::SemanticLine, theme::Theme};
use myr_app_syntax::Highlighter;
use std::{path::Path, sync::LazyLock};

static SYNTAX: LazyLock<Highlighter> = LazyLock::new(Highlighter::default);
const MAX_HIGHLIGHT_BYTES: usize = 64 * 1024;

#[derive(Debug, Default)]
pub(super) struct Highlight {
    lines: Vec<(usize, SemanticLine)>,
}

impl Highlight {
    pub(super) fn fence(glyphs: &[Glyph], info: &str) -> Self {
        Self::new(glyphs, |text| SYNTAX.fence(info, text))
    }

    fn new(glyphs: &[Glyph], highlight: impl FnOnce(&str) -> Option<Vec<SemanticLine>>) -> Self {
        if glyphs.iter().map(|g| g.text.len()).sum::<usize>() > MAX_HIGHLIGHT_BYTES {
            return Self::default();
        }
        let text: String = glyphs.iter().map(|g| g.text.as_str()).collect();
        let Some(lines) = highlight(&text) else {
            return Self::default();
        };
        Self {
            lines: line_starts(glyphs).zip(lines).collect(),
        }
    }
}

fn line_starts(glyphs: &[Glyph]) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(0).chain(
        glyphs
            .iter()
            .enumerate()
            .filter_map(|(i, g)| (g.text == "\n" && i + 1 < glyphs.len()).then_some(i + 1)),
    )
}

impl Line {
    pub fn code(&self, doc: &Document, theme: Theme) -> Option<StyledLine<'static>> {
        let block = &doc.blocks[self.block];
        let lines = &block.highlight.lines;
        let range = self.ranges().next()?;
        let index = lines.partition_point(|(start, _)| *start <= range.start);
        let (start, source) = lines.get(index.checked_sub(1)?)?;
        let mut line = source.resolve(theme);
        if *start == range.start && block.glyphs.get(range.end).is_none_or(|g| g.text == "\n") {
            return Some(line);
        }
        // Pagination splits at grapheme boundaries. Keep the original token
        // colors across those splits without parsing on resize or theme changes.
        let bytes = |glyphs: &[Glyph]| glyphs.iter().map(|g| g.text.len()).sum::<usize>();
        let from = bytes(&block.glyphs[*start..range.start]);
        let to = from + bytes(&block.glyphs[range]);
        let mut pos = 0;
        line.spans.retain_mut(|span| {
            let len = span.content.len();
            let left = from.saturating_sub(pos);
            let right = to.saturating_sub(pos).min(len);
            pos += len;
            if left >= right {
                return false;
            }
            if left > 0 || right < len {
                span.content = span.content[left..right].to_owned().into();
            }
            true
        });
        Some(line)
    }
}

impl Document {
    pub fn source(path: &Path, text: &str) -> Self {
        let mut block = Block {
            literal: true,
            glyphs: glyphs(&clean_text(&text.replace("\r\n", "\n"))).collect(),
            ..Block::default()
        };
        block.highlight = Highlight::new(&block.glyphs, |text| Some(SYNTAX.lines(path, text)));
        Self {
            format: Format::Source,
            title: file_name(path),
            blocks: vec![block],
            ..Self::default()
        }
    }

    pub fn details(path: &Path, size: u64, reason: &str) -> Self {
        let message = format!("{reason}\n\n{size} bytes\n{}", path.display());
        let block = Block {
            glyphs: glyphs(&clean_text(&message)).collect(),
            ..Block::default()
        };
        Self {
            format: Format::Details(path.display().to_string()),
            title: file_name(path),
            blocks: vec![block],
            ..Self::default()
        }
    }

    pub(super) fn line_anchor(&self, fragment: &str) -> Result<Position, String> {
        let start = fragment
            .split_once('-')
            .map_or(fragment, |(first, _)| first);
        let line = start
            .strip_prefix('L')
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .ok_or("Source links use line numbers such as #L12")?;
        let glyph = line_starts(&self.blocks[0].glyphs)
            .nth(line)
            .ok_or_else(|| format!("No line {} in {}", line + 1, self.title))?;
        Ok(Position { block: 0, glyph })
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(char::is_control, "�")
}

use super::{Block, Document, Line, Pagination, Run};
use crate::pictures::{Pictures, Target};
use myr::render::Rect;
use std::ops::Range;

#[derive(Debug)]
pub(super) struct Figure {
    range: Range<usize>,
    target: Target,
}

impl Block {
    pub(super) fn start_figure(&mut self, url: String) {
        self.figures.push(Figure {
            range: self.glyphs.len()..self.glyphs.len(),
            target: Target::Inline(url),
        });
    }

    pub(super) fn end_figure(&mut self) {
        if let Some(figure) = self.figures.last_mut() {
            // The closing bracket is appended after this event.
            figure.range.end = self.glyphs.len() + 1;
        }
    }

    pub(super) fn paginate_figures(
        &self,
        layout: &mut Pagination,
        doc: &Document,
        block: usize,
        pictures: &Pictures,
    ) -> usize {
        let mut start = 0;
        for figure in &self.figures {
            let full_page = layout.book_measure.is_some()
                && figure.range == (0..self.glyphs.len())
                && (doc.page_starts.contains(&(block + 1)) || block + 1 == doc.blocks.len())
                && layout
                    .pages
                    .last()
                    .unwrap()
                    .iter()
                    .all(|l| doc.blocks[l.block].heading);
            let preferred = match figure.target {
                Target::Inline(_) if !full_page => (layout.height - layout.height / 3)
                    .saturating_add(2 * figure.target.border())
                    .min(layout.height),
                _ => layout.height,
            };
            let Some(mut fit) = pictures.fit(&figure.target, layout.width, preferred) else {
                continue;
            };
            let mut end = figure.range.start;
            while end > start && self.glyphs[end - 1].text.trim().is_empty() {
                end -= 1;
            }
            layout.wrap(doc, block, start..end);
            if end == 0
                && !full_page
                && let Some(gap) = layout.pages.last_mut().and_then(|page| page.last_mut())
                && gap.runs.is_empty()
                && gap.band.is_none()
            {
                // The top edge can use the previous paragraph's blank row.
                layout.used -= gap.height();
                gap.rows = 0;
            }
            let room = layout.remaining() as u16;
            if fit.height > room && room >= fit.height.div_ceil(2) {
                fit = pictures
                    .fit(&figure.target, layout.width, room)
                    .unwrap_or(fit);
            }
            let mut line = Line::new(block);
            if matches!(figure.target, Target::Inline(_)) {
                fit.y = 0;
            }
            line.rows = fit.y + fit.height;
            line.runs.push(Run::Picture {
                range: figure.range.clone(),
                area: fit,
            });
            layout.push(line);
            start = figure.range.end;
            while self
                .glyphs
                .get(start)
                .is_some_and(|g| g.text == " " || g.text == "\n")
            {
                start += 1;
            }
        }
        start
    }

    pub(super) fn figure_at(&self, range: &Range<usize>) -> Option<&Target> {
        let i = self
            .figures
            .partition_point(|f| f.range.start < range.start);
        self.figures
            .get(i)
            .filter(|figure| figure.range == *range)
            .map(|figure| &figure.target)
    }

    #[cfg(feature = "kitty")]
    pub fn figure_for_link(&self, id: usize) -> Option<&Target> {
        self.figures
            .iter()
            .find(|figure| self.glyphs[figure.range.start].link == Some(id))
            .map(|figure| &figure.target)
    }

    pub(super) fn cell_picture(
        &self,
        range: &Range<usize>,
        pictures: &Pictures,
        width: usize,
        height: usize,
    ) -> Option<Rect> {
        if height < 2 || width == 0 {
            return None;
        }
        let mut fit = pictures.fit(self.figure_at(range)?, width as u16, height as u16)?;
        fit.y = 0;
        Some(fit)
    }
}

pub struct Placement<'a> {
    pub area: Rect,
    pub target: &'a Target,
    pub link: Option<usize>,
    pub alt: String,
}

impl Line {
    pub(super) fn shrink_picture(
        &mut self,
        doc: &Document,
        pictures: &Pictures,
        width: u16,
        extra_rows: u16,
    ) -> bool {
        let [Run::Picture { range, area }] = self.runs.as_mut_slice() else {
            return false;
        };
        let Some(target @ Target::Inline(_)) = doc.blocks[self.block].figure_at(range) else {
            return false;
        };
        // Preserve at least half of the illustration when keeping a short passage together.
        if extra_rows > self.rows / 2 {
            return false;
        }
        let Some(fit) = pictures.fit(target, width, self.rows - extra_rows) else {
            return false;
        };
        *area = Rect { y: 0, ..fit };
        self.rows = fit.height;
        true
    }

    pub fn placements<'a>(&'a self, doc: &'a Document) -> impl Iterator<Item = Placement<'a>> {
        let block = &doc.blocks[self.block];
        self.runs.iter().filter_map(move |run| {
            let Run::Picture { range, area } = run else {
                return None;
            };
            let text = &block.glyphs[range.clone()];
            Some(Placement {
                area: *area,
                target: block.figure_at(range)?,
                link: text.first().and_then(|glyph| glyph.link),
                alt: text.iter().map(|g| g.text.as_str()).collect(),
            })
        })
    }

    pub fn targets<'a>(&'a self, doc: &'a Document) -> impl Iterator<Item = &'a Target> {
        let figures = &doc.blocks[self.block].figures;
        self.ranges().flat_map(move |line| {
            let first = figures.partition_point(|f| f.range.end <= line.start);
            figures[first..]
                .iter()
                .take_while(move |f| f.range.start < line.end)
                .map(|f| &f.target)
        })
    }
}

impl Document {
    #[cfg(feature = "kitty")]
    pub fn picture(path: &std::path::Path, bytes: u64) -> Self {
        let mut doc = Self::details(path, bytes, "Image preview");
        let block = &mut doc.blocks[0];
        block.figures.push(Figure {
            range: 0..block.glyphs.len(),
            target: Target::Linked,
        });
        doc
    }
}

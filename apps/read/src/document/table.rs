use super::{Band, Block, Document, Glyph, Ink, Line, Pagination, Run};
use pulldown_cmark::Alignment;
use std::ops::Range;

#[derive(Debug)]
pub(super) struct Table {
    alignments: Vec<Alignment>,
    cells: Vec<Range<usize>>,
}

const GUTTER: usize = 3;
const MIN_TEXT_WIDTH: usize = 10;

fn row_band(number: usize) -> Option<Band> {
    number.is_multiple_of(2).then_some(Band::TableRow)
}

impl Table {
    pub(super) fn new(alignments: Vec<Alignment>) -> Self {
        Self {
            alignments,
            cells: Vec::new(),
        }
    }

    pub(super) fn end_cell(&mut self, end: usize) {
        let start = self.cells.last().map_or(0, |cell| cell.end);
        self.cells.push(start..end);
    }

    pub(super) fn paginate(&self, pages: &mut Pagination, doc: &Document, index: usize) {
        let block = &doc.blocks[index];
        let width = usize::from(pages.width);
        let height = usize::from(pages.height);
        let mut rows = self.cells.chunks(self.alignments.len());
        let Some(titles) = rows.next() else { return };
        let Some(widths) = self.widths(block, width) else {
            self.stack(pages, doc, index);
            return;
        };
        let grid_row = |row, band| self.row(index, block, row, &widths, band);
        let mut header = grid_row(titles, Some(Band::TableHeader));
        if header.len() + 1 < height {
            let mut rule = Line::new(index);
            rule.decoration(
                widths
                    .iter()
                    .map(|&w| "─".repeat(w))
                    .collect::<Vec<_>>()
                    .join("─┼─"),
            );
            header.push(rule);
        }

        let mut body = rows
            .enumerate()
            .map(|(number, row)| grid_row(row, row_band(number)))
            .peekable();
        pages.begin_table(doc, index, header.len() + body.peek().map_or(0, Vec::len));
        if header.len() > height / 2 || body.peek().is_none() {
            for line in header.drain(..) {
                pages.push(line);
            }
        } else {
            for line in &mut header {
                pages.push(line.clone());
                line.repeated = true;
            }
        }
        for row in body {
            if row.len() <= height - header.len() {
                pages.keep_together(row.len());
            }
            for line in row {
                pages.keep_together(1);
                if pages.remaining() == height {
                    for label in &header {
                        pages.push(label.clone());
                    }
                }
                pages.push(line);
            }
        }
    }

    fn stack(&self, pages: &mut Pagination, doc: &Document, index: usize) {
        let block = &doc.blocks[index];
        let width = usize::from(pages.width);
        let indent = 2.min(width.saturating_sub(2));
        let columns = self.alignments.len();
        let (titles, rows) = self.cells.split_at(columns);
        let header_only = rows.is_empty();
        let records = if header_only { titles } else { rows };
        let labels: Vec<_> = titles
            .iter()
            .map(|cell| block.wrap(cell.clone(), width))
            .collect();
        for (number, row) in records.chunks(columns).enumerate() {
            let mut lines = Vec::new();
            for (label, cell) in labels.iter().zip(row) {
                if number > 0 && cell.is_empty() {
                    continue;
                }
                // A long heading is printed in full once, even on a very narrow screen.
                let repeated = number > 0;
                for range in label.iter().take(if repeated { 2 } else { label.len() }) {
                    let mut line = Line::text(index, range.clone());
                    line.repeated = repeated;
                    lines.push(line);
                }
                if !header_only {
                    for text in block.wrap(cell.clone(), width - indent) {
                        let mut line = Line::new(index);
                        line.decoration(" ".repeat(indent));
                        line.runs.push(Run::Source(text));
                        lines.push(line);
                    }
                }
            }
            if number == 0 {
                pages.begin_table(doc, index, lines.len());
            } else {
                pages.keep_together(lines.len() + 1);
                if pages.remaining() < usize::from(pages.height) {
                    pages.push(Line::new(index));
                }
            }
            for mut line in lines {
                line.band = row_band(number);
                pages.push(line);
            }
        }
    }

    fn widths(&self, block: &Block, width: usize) -> Option<Vec<usize>> {
        let columns = self.alignments.len();
        let available = width.checked_sub((columns - 1) * GUTTER)?;
        if available < columns {
            return None;
        }
        let mut natural = vec![1; columns];
        for (cell, column) in self.cells.iter().zip((0..columns).cycle()) {
            natural[column] =
                natural[column].max(measure(&block.glyphs[cell.clone()]).min(available));
        }
        let total = natural.iter().sum::<usize>();
        if let Some(spare) = available.checked_sub(total) {
            for (index, width) in natural.iter_mut().enumerate() {
                *width += spare / columns + usize::from(index < spare % columns);
            }
            return Some(natural);
        }
        // Share the remaining width in proportion to how much each column would wrap.
        let title_limit = (available / columns).max(MIN_TEXT_WIDTH);
        let mut widths: Vec<_> = natural
            .iter()
            .zip(&self.cells)
            .map(|(&w, title)| {
                w.min(measure(&block.glyphs[title.clone()]).clamp(MIN_TEXT_WIDTH, title_limit))
            })
            .collect();
        let minimum = widths.iter().sum::<usize>();
        let mut spare = available.checked_sub(minimum)?;
        let mut demand = total - minimum;
        for (current, desired) in widths.iter_mut().zip(natural) {
            if demand == 0 {
                break;
            }
            let needed = desired - *current;
            let extra = spare * needed / demand;
            *current += extra;
            spare -= extra;
            demand -= needed;
        }
        Some(widths)
    }

    fn row(
        &self,
        index: usize,
        block: &Block,
        row: &[Range<usize>],
        widths: &[usize],
        band: Option<Band>,
    ) -> Vec<Line> {
        let cells: Vec<_> = row
            .iter()
            .zip(widths)
            .map(|(cell, &width)| block.wrap(cell.clone(), width))
            .collect();
        let height = cells.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let mut lines = Vec::with_capacity(height);
        for y in 0..height {
            let mut line = Line::new(index);
            line.band = band;
            let mut gap = String::new();
            for (column, cell) in cells.iter().enumerate() {
                if column > 0 {
                    gap.push_str(" │ ");
                }
                let range = cell.get(y).cloned().unwrap_or_default();
                let pad = widths[column].saturating_sub(measure(&block.glyphs[range.clone()]));
                let left = match self.alignments[column] {
                    _ if range.is_empty() => 0,
                    Alignment::Right => pad,
                    Alignment::Center => pad / 2,
                    _ => 0,
                };
                if !range.is_empty() {
                    gap.extend(std::iter::repeat_n(' ', left));
                    line.decoration(std::mem::take(&mut gap));
                    line.runs.push(Run::Source(range));
                }
                if column + 1 < cells.len() {
                    gap.extend(std::iter::repeat_n(' ', pad - left));
                }
            }
            gap.truncate(gap.trim_end().len());
            line.decoration(gap);
            lines.push(line);
        }
        lines
    }
}

fn measure(glyphs: &[Glyph]) -> usize {
    glyphs.iter().map(|g| usize::from(g.width)).sum()
}

impl Line {
    fn decoration(&mut self, text: String) {
        if !text.is_empty() {
            self.runs.push(Run::Decoration(Glyph {
                width: text.chars().count() as u16,
                text,
                ink: Ink::Rule,
                bold: false,
                italic: false,
                strike: false,
                link: None,
            }));
        }
    }
}

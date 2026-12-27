use super::{Band, Block, Document, Glyph, Ink, Line, Pagination, Run};
use crate::pictures::Pictures;
use myr::render::Rect;
use pulldown_cmark::Alignment;
use std::ops::Range;

#[derive(Debug)]
pub(super) struct Table {
    alignments: Vec<Alignment>,
    cells: Vec<Range<usize>>,
}

struct Cell {
    text: Vec<Range<usize>>,
    picture: Option<Rect>,
}

struct Columns {
    widths: Vec<usize>,
    advance: fn(&Glyph) -> f32,
}

impl Cell {
    fn height(&self) -> usize {
        self.picture
            .map_or(self.text.len(), |area| usize::from(area.height))
    }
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

    pub(super) fn paginate(
        &self,
        pages: &mut Pagination,
        doc: &Document,
        index: usize,
        pictures: &Pictures,
    ) {
        let block = &doc.blocks[index];
        let width = usize::from(pages.width);
        let height = usize::from(pages.height);
        let mut rows = self.cells.chunks(self.alignments.len());
        let Some(titles) = rows.next() else { return };
        let advance = pages.book_measure.unwrap_or(super::cell_width);
        let Some(widths) = self.widths(block, width, pictures, advance) else {
            self.stack(pages, doc, index, pictures);
            return;
        };
        let columns = Columns { widths, advance };
        let mut header = self.row(
            index,
            block,
            titles,
            &columns,
            Some(Band::TableHeader),
            None,
        );
        if header.len() + 1 < height {
            let mut rule = Line::new(index);
            rule.decoration(
                columns
                    .widths
                    .iter()
                    .map(|&w| "─".repeat(w))
                    .collect::<Vec<_>>()
                    .join("─┼─"),
            );
            header.push(rule);
        }

        let room = height.saturating_sub(header.len());
        let mut body = rows
            .enumerate()
            .map(|(number, row)| {
                self.row(
                    index,
                    block,
                    row,
                    &columns,
                    row_band(number),
                    Some((pictures, room)),
                )
            })
            .peekable();
        pages.begin_block(doc, index, header.len() + body.peek().map_or(0, Vec::len));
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

    fn stack(&self, pages: &mut Pagination, doc: &Document, index: usize, pictures: &Pictures) {
        let block = &doc.blocks[index];
        let width = usize::from(pages.width);
        let indent = 2.min(width.saturating_sub(2));
        let advance = pages.book_measure.unwrap_or(super::cell_width);
        let columns = self.alignments.len();
        let (titles, rows) = self.cells.split_at(columns);
        let header_only = rows.is_empty();
        let records = if header_only { titles } else { rows };
        let labels: Vec<_> = titles
            .iter()
            .map(|cell| block.wrap_by(cell.clone(), width, advance))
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
                    if let Some(area) = block.cell_picture(
                        cell,
                        pictures,
                        width,
                        usize::from(pages.height).saturating_sub(2),
                    ) {
                        let mut line = Line::new(index);
                        line.runs.push(Run::Picture {
                            range: cell.clone(),
                            area,
                        });
                        line.rows = area.height;
                        lines.push(line);
                        continue;
                    }
                    for text in block.wrap_by(cell.clone(), width - indent, advance) {
                        let mut line = Line::new(index);
                        line.decoration(" ".repeat(indent));
                        line.runs.push(Run::Source(text));
                        lines.push(line);
                    }
                }
            }
            let rows = lines.iter().map(|l| usize::from(l.rows)).sum::<usize>();
            if number == 0 {
                pages.begin_block(doc, index, rows);
            } else {
                pages.keep_together(rows + 1);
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

    fn widths(
        &self,
        block: &Block,
        width: usize,
        pictures: &Pictures,
        advance: fn(&Glyph) -> f32,
    ) -> Option<Vec<usize>> {
        let columns = self.alignments.len();
        let available = width.checked_sub((columns - 1) * GUTTER)?;
        if available < columns {
            return None;
        }
        let mut natural = vec![1; columns];
        for (cell, column) in self.cells.iter().zip((0..columns).cycle()) {
            let width = if block
                .figure_at(cell)
                .is_some_and(|t| pictures.size(t).is_some())
            {
                available
            } else {
                measure(&block.glyphs[cell.clone()], advance).min(available)
            };
            natural[column] = natural[column].max(width);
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
                w.min(
                    measure(&block.glyphs[title.clone()], advance)
                        .clamp(MIN_TEXT_WIDTH, title_limit),
                )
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
        columns: &Columns,
        band: Option<Band>,
        images: Option<(&Pictures, usize)>,
    ) -> Vec<Line> {
        let mut cells = Vec::with_capacity(row.len());
        let mut x = 0;
        for (range, &width) in row.iter().zip(&columns.widths) {
            let picture = images.and_then(|(pictures, room)| {
                let mut area = block.cell_picture(range, pictures, width, room)?;
                area.x += x as u16;
                Some(area)
            });
            cells.push(Cell {
                text: block.wrap_by(range.clone(), width, columns.advance),
                picture,
            });
            x += width + GUTTER;
        }
        // A row split over multiple pages cannot contain one continuous picture.
        if let Some((_, room)) = images
            && cells.iter().any(|cell| cell.height() > room)
        {
            for cell in &mut cells {
                cell.picture = None;
            }
        }
        let height = cells.iter().map(Cell::height).max().unwrap_or(0).max(1);
        let mut lines = Vec::with_capacity(height);
        for y in 0..height {
            let mut line = Line::new(index);
            line.band = band;
            let mut gap = String::new();
            for (column, cell) in cells.iter().enumerate() {
                if column > 0 {
                    gap.push_str(" │ ");
                }
                if let Some(area) = cell.picture {
                    if y == 0 {
                        line.decoration(std::mem::take(&mut gap));
                        line.runs.push(Run::Picture {
                            range: row[column].clone(),
                            area,
                        });
                    }
                    gap.extend(std::iter::repeat_n(' ', columns.widths[column]));
                    continue;
                }
                let range = cell.text.get(y).cloned().unwrap_or_default();
                let pad = columns.widths[column]
                    .saturating_sub(measure(&block.glyphs[range.clone()], columns.advance));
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

pub(super) fn measure(glyphs: &[Glyph], advance: fn(&Glyph) -> f32) -> usize {
    glyphs.iter().map(advance).sum::<f32>().ceil() as usize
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

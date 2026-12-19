use myr::{
    graphics::Image,
    ratatui::{
        buffer::Buffer,
        layout::{Rect, Size},
        widgets::Widget,
    },
};

// Terminal placements must end on cell boundaries, even when the game
// tiles do not. Keep each upload close to the size of a cursor.
const PATCH: Size = Size::new(6, 3);

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scroll {
    pub inset: u16,
    pub distance: u16,
    pub steps: u16,
    pub window: u16,
}

impl Scroll {
    fn shift(self, skip: u16) -> u16 {
        (self.distance * skip + self.steps / 2) / self.steps
    }

    pub fn offset(self, skip: u16) -> u16 {
        if skip == 0 {
            0
        } else {
            self.inset + self.shift(skip)
        }
    }

    fn edges(self, cells: u16) -> Vec<u16> {
        let mut edges = vec![0, cells];
        for skip in 1..=self.steps {
            edges.push(self.offset(skip));
            edges.push(self.window + self.shift(skip - 1));
        }
        edges.sort_unstable();
        edges.dedup();
        edges
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Patch {
    cells: Rect,
    pixels: Rect,
    image: Image,
}

#[derive(Clone, PartialEq, Eq)]
pub struct BoardImage {
    pub cells: Size,
    patches: Vec<Patch>,
}

impl BoardImage {
    pub fn new(cells: Size, size: [u32; 2], paint: impl FnMut(Rect) -> Image) -> Self {
        Self::scrollable(cells, size, [Scroll::default(); 2], paint)
    }

    pub fn scrollable(
        cells: Size,
        [width, height]: [u32; 2],
        [across, down]: [Scroll; 2],
        mut paint: impl FnMut(Rect) -> Image,
    ) -> Self {
        let mut patches = Vec::new();
        let columns = segments(cells.width, width, PATCH.width, across);
        for (y, h, top, ph) in segments(cells.height, height, PATCH.height, down) {
            for &(x, w, left, pw) in &columns {
                let pixels = Rect::new(left, top, pw, ph);
                patches.push(Patch {
                    cells: Rect::new(x, y, w, h),
                    pixels,
                    image: paint(pixels),
                });
            }
        }
        Self { cells, patches }
    }

    #[cfg(feature = "voxel")]
    pub fn clip(&mut self, window: Rect) {
        if window.as_size() != self.cells {
            self.patches.retain_mut(|patch| {
                if !patch.cells.intersects(window) {
                    return false;
                }
                debug_assert_eq!(patch.cells.intersection(window), patch.cells);
                patch.cells.x -= window.x;
                patch.cells.y -= window.y;
                true
            });
            self.cells = window.as_size();
        }
    }

    #[cfg(feature = "voxel")]
    pub fn advance(&mut self, next: &Self, start: &mut usize, mut budget: i32) -> bool {
        // Budget by uncompressed pixels. After every batch the terminal loop
        // gets a chance to read input before compressing more scenery.
        while *start < self.patches.len() && budget > 0 {
            let current = &mut self.patches[*start];
            let replacement = &next.patches[*start];
            debug_assert_eq!(current.cells, replacement.cells);
            if current.image != replacement.image {
                current.image = replacement.image.clone();
                budget -= i32::from(current.pixels.width) * i32::from(current.pixels.height);
            }
            *start += 1;
        }
        *start == self.patches.len()
    }

    #[cfg(feature = "voxel")]
    pub fn regions(&self) -> impl Iterator<Item = Rect> + '_ {
        self.patches.iter().map(|patch| patch.pixels)
    }

    pub fn update(&mut self, mut change: impl FnMut(Rect) -> Option<Image>) {
        for patch in &mut self.patches {
            if let Some(image) = change(patch.pixels) {
                patch.image = image;
            }
        }
    }
}

fn segments(cells: u16, pixels: u32, step: u16, scroll: Scroll) -> Vec<(u16, u16, u16, u16)> {
    // Cut at every possible viewport edge so a pan only moves existing placements.
    let pixel = |c| ((u32::from(c) * pixels + u32::from(cells) / 2) / u32::from(cells)) as u16;
    let mut result = Vec::new();
    for pair in scroll.edges(cells).windows(2) {
        let span = pair[1] - pair[0];
        let count = ((span + step / 2) / step).max(1);
        for n in 0..count {
            let start = pair[0] + n * span / count;
            let end = pair[0] + (n + 1) * span / count;
            result.push((start, end - start, pixel(start), pixel(end) - pixel(start)));
        }
    }
    result
}

impl Widget for &BoardImage {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        for patch in &self.patches {
            let mut target = patch.cells;
            target.x += area.x;
            target.y += area.y;
            patch.image.render(target, buffer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_partition_both_axes_without_gaps_or_upscaling() {
        for (cols, rows, width, height) in [
            (156, 38, 3744, 2085),
            (163, 48, 3925, 2530),
            (157, 34, 3780, 1792),
            (238, 66, 6426, 3696),
        ] {
            let mut area = 0;
            let board = BoardImage::new(Size::new(cols, rows), [width, height], |rect| {
                let pixels = u32::from(rect.width) * u32::from(rect.height);
                assert!(pixels <= 2560 * 1600);
                area += pixels;
                Image::rgb(1, 1, vec![0; 3]).unwrap()
            });
            assert_eq!(area, width * height);
            let mut cell = (0, 0);
            let mut pixel = (0, 0);
            for patch in &board.patches {
                let c = patch.cells;
                let p = patch.pixels;
                assert_eq!((c.x, c.y), cell);
                assert_eq!((p.x, p.y), pixel);
                assert!(u32::from(p.width) >= u32::from(c.width) * (width / u32::from(cols)));
                assert!(u32::from(p.height) >= u32::from(c.height) * (height / u32::from(rows)));
                cell.0 = c.right();
                pixel.0 = p.right();
                if c.right() == cols {
                    assert_eq!(u32::from(p.right()), width);
                    cell = (0, c.bottom());
                    pixel = (0, p.bottom());
                }
            }
            assert_eq!(cell, (0, rows));
            assert_eq!(pixel, (0, height as u16));
        }
    }
}

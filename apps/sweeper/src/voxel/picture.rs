use super::{BoardImage, Canvas, Duration, Face, Options, Projection, Rgb, Tile, cursor};
use myr::ratatui::layout::Rect;

pub(super) struct Picture {
    pub elapsed: Duration,
    pub dimmed: bool,
    canvas: Canvas,
    plain: BoardImage,
    transition: Option<(BoardImage, usize)>,
}

impl Picture {
    pub fn new(
        mut canvas: Canvas,
        p: Projection,
        elapsed: Duration,
        dimmed: bool,
        background: Rgb,
    ) -> Self {
        let plain = if dimmed {
            let mut dark = canvas.clone();
            cursor::spotlight(&mut dark, [0; 4], background);
            p.image(&mut dark)
        } else {
            p.image(&mut canvas)
        };
        Self {
            elapsed,
            dimmed,
            canvas,
            plain,
            transition: None,
        }
    }

    pub fn damage(&self, p: Projection, before: &[Tile], after: &[Tile]) -> Option<Rect> {
        let change = before
            .iter()
            .zip(after)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| p.cell_bounds(before, i).union(p.cell_bounds(after, i)))
            .reduce(Rect::union)?;
        self.covering(p, change)
    }

    pub fn covering(&self, p: Projection, change: Rect) -> Option<Rect> {
        self.plain
            .regions()
            .map(|rect| p.source(rect))
            .filter(|rect| rect.intersects(change))
            .reduce(Rect::union)
    }

    pub fn apply(&mut self, p: Projection, area: Rect, mut patch: Canvas, background: Rgb) {
        let stride = self.canvas.size()[0] as usize;
        let pixels = self.canvas.pixels_mut();
        for (y, row) in
            (area.y..area.bottom()).zip(patch.pixels_mut().chunks_exact(usize::from(area.width)))
        {
            let start = usize::from(y) * stride + usize::from(area.x);
            pixels[start..start + row.len()].copy_from_slice(row);
        }
        if self.dimmed {
            cursor::spotlight(&mut patch, [0; 4], background);
        }
        let mut update = |image: &mut BoardImage| {
            image.update(|rect| {
                let source = p.source(rect);
                (source.intersection(area) == source)
                    .then(|| p.patch(&mut patch, rect, area.as_position()))
            })
        };
        update(&mut self.plain);
        if let Some((previous, _)) = &mut self.transition {
            update(previous);
        }
    }

    pub fn replace(&mut self, next: Self) {
        let previous = std::mem::replace(self, next);
        let displayed = previous.transition.map_or(previous.plain, |(last, _)| last);
        self.transition = Some((displayed, 0));
    }

    pub fn step(&mut self, moving: bool) -> bool {
        let pixels = if moving { 65_000 } else { 380_000 };
        if let Some((last, count)) = &mut self.transition {
            if !last.advance(&self.plain, count, pixels) {
                return false;
            }
            self.transition = None;
        }
        true
    }

    pub fn completed_time(&self) -> Option<Duration> {
        self.transition.is_none().then_some(self.elapsed)
    }

    pub fn finish(&mut self) {
        self.transition = None;
    }

    pub fn draw(
        &mut self,
        p: Projection,
        tiles: &[Tile],
        selected: Option<usize>,
        options: Options,
        background: Rgb,
    ) -> BoardImage {
        let mut result = self
            .transition
            .as_ref()
            .map_or(&self.plain, |(image, _)| image)
            .clone();
        let Some(i) = selected else {
            return result;
        };
        let [left, top, right, bottom] = p.surface(tiles, i).map(|v| v.round() as i32);
        // Include the longest compass needle and the glove beyond the tile edge.
        let pad = (right - left) / 5 + 2;
        let x = (left - pad).max(0);
        let y = (top - pad).max(0);
        let cursor_area = Rect::new(
            x as u16,
            y as u16,
            (right + pad - x) as u16,
            (bottom + pad - y) as u16,
        );
        let region = self
            .plain
            .regions()
            .map(|rect| p.source(rect))
            .filter(|rect| rect.intersects(cursor_area))
            .reduce(Rect::union);
        let Some(region) = region else {
            return result;
        };
        let Some(mut local) = Canvas::new(
            u32::from(region.width),
            u32::from(region.height),
            background,
        ) else {
            return result;
        };
        let stride = self.canvas.size()[0] as usize;
        let x = usize::from(region.x);
        let source = self.canvas.pixels_mut();
        for (y, row) in (region.y..region.bottom()).zip(
            local
                .pixels_mut()
                .chunks_exact_mut(usize::from(region.width)),
        ) {
            let start = usize::from(y) * stride + x;
            row.copy_from_slice(&source[start..start + row.len()]);
        }
        let x = i32::from(region.x);
        let y = i32::from(region.y);
        let surface = [left - x, top - y, right - x, bottom - y].map(|v| v as f32);
        if options.cursor == cursor::Cursor::Halo && tiles[i].face == Face::Covered {
            cursor::illuminate(&mut local, surface, tiles[i].channel);
        }
        options
            .cursor
            .draw(&mut local, surface, self.elapsed.as_secs_f32(), background);
        result.update(|rect| {
            p.source(rect)
                .intersects(cursor_area)
                .then(|| p.patch(&mut local, rect, region.as_position()))
        });
        result
    }
}

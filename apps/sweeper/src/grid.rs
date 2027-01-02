use crate::board::Style;
use myr::{
    render::{Line, Position, Rect, Size},
    theme::{Role, Theme},
};
use myrsweeper::Game;

const STEPS: [Size; 7] = [
    Size::new(1, 1),
    Size::new(2, 1),
    Size::new(3, 1),
    Size::new(4, 2),
    Size::new(5, 2),
    Size::new(6, 3),
    Size::new(7, 3),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Fixed(usize),
    Fit,
}

// Manual zoom is kept in quarter columns, even while a text view is
// rounding it to the nearest of the seven whole-cell sizes.
const QUARTERS: usize = 4;

impl Default for Scale {
    fn default() -> Self {
        Self::Fixed(2 * QUARTERS)
    }
}

impl Scale {
    pub fn level(self, grid: Grid, pixels: CellPixels) -> usize {
        let width = match self {
            Self::Fixed(width) => width,
            Self::Fit => grid.zoom,
        };
        ((width + pixels.stride() / 2) / pixels.stride()).min(pixels.limit())
    }

    pub fn at(level: usize, pixels: CellPixels) -> Self {
        Self::Fixed(level.min(pixels.limit()) * pixels.stride())
    }

    pub fn change(&mut self, action: &str, grid: Grid, pixels: CellPixels) -> bool {
        match action {
            "zoomIn" => self.nudge(1, grid, pixels),
            "zoomOut" => self.nudge(-1, grid, pixels),
            "zoomReset" => *self = Self::Fit,
            _ => return false,
        };
        true
    }

    pub fn nudge(&mut self, direction: isize, grid: Grid, pixels: CellPixels) {
        let current = self.level(grid, pixels);
        let next = current.saturating_add_signed(direction).min(pixels.limit());
        if current != next {
            *self = Self::at(next, pixels);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CellPixels {
    size: Size,
    fine: bool,
}

impl Default for CellPixels {
    fn default() -> Self {
        Self {
            size: Size::new(20, 40),
            fine: false,
        }
    }
}

const MAX_UNIT: u16 = 21;

// Tile pitch in eighths of a terminal cell. Only the outer board and
// fallback glyphs need integer coordinates, the artwork itself is uniform.
const EIGHTHS: u16 = 8;

impl CellPixels {
    #[cfg(feature = "kitty")]
    pub fn terminal() -> Self {
        myr::terminal::cell_size()
            .map(Self::raster)
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn measure(width: u16, height: u16, columns: u16, rows: u16) -> Option<Self> {
        myr::terminal::CellSize::from_window(myr::terminal::WindowSize {
            width,
            height,
            columns,
            rows,
        })
        .map(Self::raster)
    }

    #[cfg(any(feature = "kitty", test))]
    fn raster(cell: myr::terminal::CellSize) -> Self {
        let w = cell.width as f32;
        let h = cell.height as f32;
        // Retina terminals can report logical pixels. Keep enough detail for
        // the backing store, rounding fractional cell bounds outwards.
        let density = (24. / w).max(1.);
        Self {
            size: Size::new((w * density).ceil() as u16, (h * density).ceil() as u16),
            fine: false,
        }
    }

    #[cfg(feature = "kitty")]
    pub fn graphics(mut self) -> Self {
        self.fine = self.unit(self.pitch(0)) <= MAX_UNIT;
        self
    }

    fn stride(self) -> usize {
        if self.fine { 1 } else { QUARTERS }
    }

    fn pitch(self, level: usize) -> Size {
        if !self.fine {
            let step = STEPS[level];
            return Size::new(step.width * EIGHTHS, step.height * EIGHTHS);
        }
        let w = EIGHTHS + 2 * level as u16;
        Size::new(w, ((w - EIGHTHS) / 2).max(EIGHTHS))
    }

    fn unit(self, pitch: Size) -> u16 {
        let w = u32::from(self.size.width) * u32::from(pitch.width);
        let h = u32::from(self.size.height) * u32::from(pitch.height);
        w.div_ceil(9 * u32::from(EIGHTHS))
            .max(h.div_ceil(8 * u32::from(EIGHTHS))) as u16
    }

    pub fn limit(self) -> usize {
        let end = (STEPS.len() - 1) * QUARTERS / self.stride();
        (0..=end)
            .rev()
            .find(|&level| self.unit(self.pitch(level)) <= MAX_UNIT)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    pub area: Rect,
    pub left: usize,
    pub top: usize,
    pub raster: Size,
    visible: Size,
    pitch: Size,
    zoom: usize,
    percent: Option<usize>,
}

impl Grid {
    pub fn layout(
        self,
        pane: Rect,
        game: &Game,
        cursor: usize,
        scale: Scale,
        pixels: CellPixels,
        style: Style,
    ) -> Self {
        // The island needs space above and below the playable tiles for relief.
        let reserved = match style {
            Style::Text | Style::Tiles => 3,
            Style::Voxel => 4,
        };
        let layout = |level| self.at_level(pane, game, cursor, level, pixels, reserved);
        match scale {
            Scale::Fixed(_) => layout(scale.level(self, pixels)),
            Scale::Fit => (0..=pixels.limit())
                .map(layout)
                .max_by_key(|grid| grid.columns() * grid.rows())
                .unwrap(),
        }
    }

    fn at_level(
        self,
        pane: Rect,
        game: &Game,
        cursor: usize,
        level: usize,
        pixels: CellPixels,
        reserved: u16,
    ) -> Self {
        let pitch = pixels.pitch(level);
        let unit = pixels.unit(pitch);
        let raster = if unit <= MAX_UNIT {
            Size::new(9 * unit, 8 * unit)
        } else {
            Size::ZERO
        };
        let visible = |room: u16, span: u16| room.saturating_mul(EIGHTHS) / span;
        let cols = visible(pane.width.saturating_sub(3), pitch.width).min(game.width() as u16);
        let rows =
            visible(pane.height.saturating_sub(reserved), pitch.height).min(game.height() as u16);
        if cols == 0 || rows == 0 {
            return Self::default();
        }
        // Round the span down so the terminal never enlarges the source image.
        let width = cols * pitch.width / EIGHTHS;
        let height = rows * pitch.height / EIGHTHS;
        let spare = pane.height - height;
        let above = (spare / 2 + pitch.height.div_ceil(EIGHTHS))
            .min(spare - 2)
            .max(2);
        let area = Rect::new(
            pane.x + ((pane.width - width) / 2).max(3),
            pane.y + above,
            width,
            height,
        );
        let follow = |start: usize, index: usize, visible: u16, total: usize| {
            let count = usize::from(visible);
            start
                .min(index)
                .max(index.saturating_sub(count - 1))
                .min(total - count)
        };
        Self {
            area,
            visible: Size::new(cols, rows),
            pitch,
            zoom: level * pixels.stride(),
            percent: pixels.fine.then(|| {
                let maximum = QUARTERS + pixels.limit();
                ((QUARTERS + level) * 100 + maximum / 2) / maximum
            }),
            raster,
            left: follow(self.left, cursor % game.width(), cols, game.width()),
            top: follow(self.top, cursor / game.width(), rows, game.height()),
        }
    }

    pub fn position(self, cursor: usize, game: &Game, theme: Theme, width: u16) -> Line<'static> {
        let row = cursor / game.width() + 1;
        let column = cursor % game.width() + 1;
        let mut line = theme.line(format!("row {row} · col {column}"), Role::Muted);
        let size = if let Some(percent) = self.percent {
            format!("  {percent}%")
        } else {
            let step = self.rect(0, 0);
            format!("  {}×{}", step.width, step.height)
        };
        if line.width() + size.chars().count() <= usize::from(width) {
            line.spans.push(theme.span(size, Role::Muted));
        }
        line
    }

    #[cfg(feature = "kitty")]
    pub fn fractional(self) -> bool {
        !self.area.width.is_multiple_of(self.columns())
            || !self.area.height.is_multiple_of(self.rows())
    }

    #[cfg(feature = "voxel")]
    pub fn entire(mut self, game: &Game) -> Self {
        self.left = 0;
        self.top = 0;
        self.visible = Size::new(game.width() as u16, game.height() as u16);
        self.area.width = self.columns() * self.pitch.width / EIGHTHS;
        self.area.height = self.rows() * self.pitch.height / EIGHTHS;
        self
    }

    pub fn columns(self) -> u16 {
        self.visible.width
    }

    pub fn rows(self) -> u16 {
        self.visible.height
    }

    pub fn rect(self, col: u16, row: u16) -> Rect {
        let edge = |i: u16, span: u16, count: u16| (i * span + count / 2) / count;
        let x = |i| edge(i, self.area.width, self.columns());
        let y = |i| edge(i, self.area.height, self.rows());
        Rect::new(
            self.area.x + x(col),
            self.area.y + y(row),
            x(col + 1) - x(col),
            y(row + 1) - y(row),
        )
    }

    pub fn cells(self, width: usize) -> impl Iterator<Item = (usize, Rect)> {
        (0..self.rows()).flat_map(move |row| {
            let start = (self.top + usize::from(row)) * width + self.left;
            (0..self.columns()).map(move |col| (start + usize::from(col), self.rect(col, row)))
        })
    }

    pub fn cell_at(self, pos: Position, width: usize) -> Option<usize> {
        self.area.contains(pos).then(|| {
            // Invert the rounded edges in rect, including exact half-cell ties.
            let tile = |p: u16, span: u16, count: u16| ((2 * p + 1) * count - 1) / (2 * span);
            let row = tile(pos.y - self.area.y, self.area.height, self.rows());
            let col = tile(pos.x - self.area.x, self.area.width, self.columns());
            (self.top + usize::from(row)) * width + self.left + usize::from(col)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myrsweeper::Difficulty;

    #[test]
    fn fit_uses_the_largest_whole_board_and_follows_the_cursor_only_if_needed() {
        let mut grid = Grid::default();
        for (difficulty, pane, step) in [
            (Difficulty::Expert, (76, 19), (2, 1)),
            (Difficulty::Expert, (49, 20), (1, 1)),
            (Difficulty::Expert, (80, 36), (2, 1)),
            (Difficulty::Intermediate, (76, 36), (4, 2)),
            (Difficulty::Beginner, (68, 29), (5, 2)),
            (Difficulty::Beginner, (68, 35), (7, 3)),
        ] {
            let game = Game::new(difficulty, 77);
            let last = game.cells().len() - 1;
            let tiny = Rect::new(9, 4, 20, 10);
            let pixels = CellPixels::default();
            grid = grid.layout(tiny, &game, last, Scale::Fit, pixels, Style::Text);
            assert!(grid.cells(game.width()).count() < game.cells().len());
            assert_eq!(grid.cells(game.width()).last().unwrap().0, last);
            let pane = Rect::new(9, 4, pane.0, pane.1);
            grid = grid.layout(pane, &game, last, Scale::Fit, pixels, Style::Text);
            assert_eq!(grid.cells(game.width()).count(), game.cells().len());
            assert_eq!((grid.top, grid.left), (0, 0));
            assert_eq!(grid.rect(0, 0).as_size(), Size::new(step.0, step.1));
            assert_eq!(pane.intersection(grid.area), grid.area);
            assert!(grid.area.y >= pane.y + 2);
            assert!(grid.area.bottom() < pane.bottom());
        }
        let game = Game::new(Difficulty::Expert, 80);
        let grid = grid.layout(
            Rect::new(0, 0, 300, 100),
            &game,
            0,
            Scale::Fit,
            CellPixels::default(),
            Style::Text,
        );
        assert_eq!(grid.rect(0, 0).as_size(), Size::new(7, 3));
        assert_eq!(grid.cells(game.width()).count(), game.cells().len());
    }

    #[cfg(feature = "kitty")]
    #[test]
    fn fine_zoom_uses_uniform_pixels_and_keeps_every_terminal_cell_clickable() {
        let pane = Rect::new(5, 4, 95, 39);
        let text = CellPixels::default();
        let pixels = text.graphics();
        assert_eq!(pixels.limit(), 24);
        for difficulty in Difficulty::ALL {
            let game = Game::new(difficulty, 42);
            let last = game.cells().len() - 1;
            let mut grid = Grid::default();
            for level in 0..=24 {
                let scale = Scale::at(level, pixels);
                grid = grid.layout(pane, &game, last, scale, pixels, Style::Tiles);
                assert!(grid.area.width * 20 <= grid.columns() * grid.raster.width);
                assert!(grid.area.height * 40 <= grid.rows() * grid.raster.height);
                assert_eq!(grid.cells(game.width()).last().unwrap().0, last);
                let mut covered = 0;
                for (index, tile) in grid.cells(game.width()) {
                    assert!(!tile.is_empty());
                    for y in tile.y..tile.bottom() {
                        for x in tile.x..tile.right() {
                            assert_eq!(
                                grid.cell_at(Position::new(x, y), game.width()),
                                Some(index)
                            );
                            covered += 1;
                        }
                    }
                }
                assert_eq!(covered, grid.area.area());
                let rounded = grid.layout(pane, &game, last, scale, text, Style::Text);
                assert!(!rounded.fractional());
                let restored = rounded.layout(pane, &game, last, scale, pixels, Style::Tiles);
                assert_eq!(restored, grid);
            }
        }
    }

    #[cfg(feature = "kitty")]
    #[test]
    fn a_wheel_step_moves_a_quarter_column_and_the_maximum_is_one_hundred_percent() {
        let game = Game::new(Difficulty::Beginner, 42);
        let pane = Rect::new(1, 2, 78, 36);
        let pixels = CellPixels::default().graphics();
        let mut scale = Scale::default();
        let mut grid = Grid::default();
        for (width, height, percent) in [
            (27, 9, 43),
            (29, 10, 46),
            (31, 11, 50),
            (33, 12, 54),
            (36, 13, 57),
        ] {
            grid = grid.layout(pane, &game, 0, scale, pixels, Style::Tiles);
            assert_eq!(grid.area.as_size(), Size::new(width, height));
            assert_eq!(grid.percent, Some(percent));
            scale.nudge(1, grid, pixels);
        }
        for pixels in [
            pixels,
            CellPixels::measure(4000, 4000, 100, 50).unwrap().graphics(),
        ] {
            let maximum = Scale::at(usize::MAX, pixels);
            let zoomed = grid.layout(pane, &game, 0, maximum, pixels, Style::Tiles);
            assert_eq!(zoomed.percent, Some(100));
        }
    }

    #[test]
    fn shared_cells_zoom_to_a_native_ceiling_then_pan_instead_of_stretching() {
        let board = Game::new(Difficulty::Beginner, 16);
        let pane = Rect::new(12, 3, 120, 44);
        let pixels = CellPixels::measure(960, 640, 120, 40).unwrap();
        let mut scale = Scale::default();
        let mut grid = Grid::default();
        for (action, step, native) in [
            ("zoomOut", (2, 1), (54, 48)),
            ("zoomOut", (1, 1), (54, 48)),
            ("zoomOut", (1, 1), (54, 48)),
            ("zoomIn", (2, 1), (54, 48)),
            ("zoomIn", (3, 1), (72, 64)),
            ("zoomIn", (4, 2), (108, 96)),
            ("zoomIn", (5, 2), (126, 112)),
            ("zoomIn", (6, 3), (162, 144)),
            ("zoomReset", (7, 3), (171, 152)),
            ("zoomIn", (7, 3), (171, 152)),
        ] {
            assert!(scale.change(action, grid, pixels));
            grid = grid.layout(pane, &board, 40, scale, pixels, Style::Tiles);
            assert_eq!(grid.rect(0, 0).as_size(), Size::new(step.0, step.1));
            assert_eq!(grid.raster, Size::new(native.0, native.1));
            assert_eq!(grid.cells(9).count(), 81);
            for (i, r) in grid.cells(9) {
                for x in r.x..r.right() {
                    for y in r.y..r.bottom() {
                        assert_eq!(grid.cell_at(Position::new(x, y), 9), Some(i));
                    }
                }
            }
            assert_eq!(
                grid.cell_at(Position::new(grid.area.right(), grid.area.y), 9),
                None
            );
        }
        let huge = CellPixels::measure(4000, 4000, 100, 50).unwrap();
        let grid = grid.layout(pane, &board, 40, scale, huge, Style::Tiles);
        assert_eq!(grid.rect(0, 0).as_size(), Size::new(4, 2));
        assert_eq!(grid.raster, Size::new(180, 160));
        let extreme = CellPixels::measure(12000, 12000, 100, 50).unwrap();
        assert_eq!(
            grid.layout(pane, &board, 40, scale, extreme, Style::Tiles)
                .raster,
            Size::ZERO
        );
        assert!(CellPixels::measure(0, 0, 80, 24).is_none());
        assert!(CellPixels::measure(640, 384, 0, 0).is_none());
    }
}

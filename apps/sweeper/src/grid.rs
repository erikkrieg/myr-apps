use myr::{
    ratatui::{
        layout::{Position, Rect, Size},
        text::Line,
    },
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

impl Default for Scale {
    fn default() -> Self {
        Self::Fixed(2)
    }
}

impl Scale {
    pub fn level(self, grid: Grid, pixels: CellPixels) -> usize {
        match self {
            Self::Fixed(level) => level.min(pixels.limit()),
            Self::Fit => STEPS
                .iter()
                .position(|step| *step == grid.step)
                .unwrap_or(0),
        }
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
            *self = Self::Fixed(next);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CellPixels(Size);

impl Default for CellPixels {
    fn default() -> Self {
        Self(Size::new(20, 40))
    }
}

// An island tile projects to 9 × 8 units. Stop at the largest authored
// tile and pan the shared viewport before the frame exceeds the RGB budget.
const MAX_UNIT: u16 = 21;
pub const FRAME: Size = Size::new(2560, 1600);

impl CellPixels {
    #[cfg(feature = "kitty")]
    pub fn terminal() -> Self {
        myr::crossterm::terminal::window_size()
            .ok()
            .and_then(|s| Self::measure(s.width, s.height, s.columns, s.rows))
            .unwrap_or_default()
    }

    #[cfg(any(feature = "kitty", test))]
    pub fn measure(width: u16, height: u16, columns: u16, rows: u16) -> Option<Self> {
        if width == 0 || height == 0 || columns == 0 || rows == 0 {
            return None;
        }
        let w = f32::from(width) / f32::from(columns);
        let h = f32::from(height) / f32::from(rows);
        // Retina terminals can report logical pixels. Keep enough detail for
        // the backing store, rounding fractional cell bounds outwards.
        let density = (24. / w).max(1.);
        Some(Self(Size::new(
            (w * density).ceil() as u16,
            (h * density).ceil() as u16,
        )))
    }

    fn unit(self, step: Size) -> u16 {
        let w = self.0.width.saturating_mul(step.width);
        let h = self.0.height.saturating_mul(step.height);
        w.div_ceil(9).max(h.div_ceil(8))
    }

    pub fn limit(self) -> usize {
        STEPS
            .iter()
            .rposition(|&step| self.unit(step) <= MAX_UNIT)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    pub area: Rect,
    pub step: Size,
    pub left: usize,
    pub top: usize,
    pub raster: Size,
}

impl Grid {
    pub fn layout(
        self,
        pane: Rect,
        game: &Game,
        cursor: usize,
        scale: Scale,
        pixels: CellPixels,
    ) -> Self {
        let limit = pixels.limit();
        match scale {
            Scale::Fixed(level) => {
                self.at_step(pane, game, cursor, STEPS[level.min(limit)], pixels)
            }
            Scale::Fit => STEPS[..=limit]
                .iter()
                .map(|&step| self.at_step(pane, game, cursor, step, pixels))
                // Ties go to the larger scale, including when even one cell per tile needs panning.
                .max_by_key(|grid| grid.columns() * grid.rows())
                .unwrap(),
        }
    }

    fn at_step(
        self,
        pane: Rect,
        game: &Game,
        cursor: usize,
        step: Size,
        pixels: CellPixels,
    ) -> Self {
        let unit = pixels.unit(step);
        let raster = if unit <= MAX_UNIT {
            Size::new(9 * unit, 8 * unit)
        } else {
            Size::ZERO
        };
        let cols = (pane.width.saturating_sub(3) / step.width)
            .min(FRAME.width / raster.width.max(1))
            .min(game.width() as u16);
        let rows = (pane.height.saturating_sub(4) / step.height)
            .min((FRAME.height / raster.height.max(1)).saturating_sub(1))
            .min(game.height() as u16);
        if cols == 0 || rows == 0 {
            return Self::default();
        }
        let width = cols * step.width;
        let height = rows * step.height;
        let area = Rect::new(
            pane.x + ((pane.width - width) / 2).max(3),
            pane.y + ((pane.height - height) / 2 + step.height).min(pane.height - height - 2),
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
            step,
            raster,
            left: follow(self.left, cursor % game.width(), cols, game.width()),
            top: follow(self.top, cursor / game.width(), rows, game.height()),
        }
    }

    pub fn position(self, cursor: usize, game: &Game, theme: Theme, width: u16) -> Line<'static> {
        let row = cursor / game.width() + 1;
        let column = cursor % game.width() + 1;
        let mut line = theme.line(format!("row {row} · col {column}"), Role::Muted);
        let size = format!("  {}×{}", self.step.width, self.step.height);
        if line.width() + size.chars().count() <= usize::from(width) {
            line.spans.push(theme.span(size, Role::Muted));
        }
        line
    }

    pub fn columns(self) -> u16 {
        self.area.width.checked_div(self.step.width).unwrap_or(0)
    }

    pub fn rows(self) -> u16 {
        self.area.height.checked_div(self.step.height).unwrap_or(0)
    }

    pub fn rect(self, col: u16, row: u16) -> Rect {
        Rect::new(
            self.area.x + col * self.step.width,
            self.area.y + row * self.step.height,
            self.step.width,
            self.step.height,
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
            let row = (pos.y - self.area.y) / self.step.height;
            let col = (pos.x - self.area.x) / self.step.width;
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
            grid = grid.layout(tiny, &game, last, Scale::Fit, pixels);
            assert!(grid.cells(game.width()).count() < game.cells().len());
            assert_eq!(grid.cells(game.width()).last().unwrap().0, last);
            let pane = Rect::new(9, 4, pane.0, pane.1);
            grid = grid.layout(pane, &game, last, Scale::Fit, pixels);
            assert_eq!(grid.cells(game.width()).count(), game.cells().len());
            assert_eq!((grid.top, grid.left), (0, 0));
            assert_eq!(grid.step, Size::new(step.0, step.1));
            assert_eq!(pane.intersection(grid.area), grid.area);
        }
        let game = Game::new(Difficulty::Expert, 80);
        // A 4×2 board would need 30 × 90 pixels across, beyond the frame budget.
        let grid = grid.layout(
            Rect::new(0, 0, 300, 100),
            &game,
            0,
            Scale::Fit,
            CellPixels::default(),
        );
        assert_eq!(grid.step, Size::new(3, 1));
        assert_eq!(grid.cells(game.width()).count(), game.cells().len());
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
            grid = grid.layout(pane, &board, 40, scale, pixels);
            assert_eq!(grid.step, Size::new(step.0, step.1));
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
        let grid = grid.layout(pane, &board, 40, scale, huge);
        assert_eq!(grid.step, Size::new(4, 2));
        assert_eq!(grid.raster, Size::new(180, 160));
        let extreme = CellPixels::measure(12000, 12000, 100, 50).unwrap();
        assert_eq!(
            grid.layout(pane, &board, 40, scale, extreme).raster,
            Size::ZERO
        );
        assert!(CellPixels::measure(0, 0, 80, 24).is_none());
        assert!(CellPixels::measure(640, 384, 0, 0).is_none());
    }
}

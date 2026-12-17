use super::tiles::Tile;
use crate::grid::{FRAME, Grid};
use myr::{graphics::Camera, ratatui::layout::Rect};
use myrsweeper::Game;

const SURFACE: f32 = 0.79;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Projection {
    pub area: Rect,
    pub size: [u32; 2],
    pub unit: f32,
    origin: [f32; 2],
    cols: usize,
}

impl Projection {
    pub fn fit(game: &Game, pane: Rect, grid: Grid) -> Self {
        let play = grid.area;
        let step = grid.step;
        let raster = grid.raster;
        let pitch = |span: u16, tile: u16, cells: u16| {
            (u32::from(span) * u32::from(tile)).div_ceil(u32::from(cells))
        };
        // Decoration only uses the pixels left after fitting the playable cells.
        let spare = |budget: u16, tile: u16, cells: u16, used: u16| {
            ((u32::from(budget) * u32::from(cells) / u32::from(tile)) as u16).saturating_sub(used)
        };
        let spare_x = spare(FRAME.width, raster.width, step.width, play.width);
        let spare_y = spare(FRAME.height, raster.height, step.height, play.height);
        let mut left = (play.x - pane.x).min(2 * step.width);
        let mut right = (pane.right() - play.right()).min(2 * step.width);
        if grid.left != 0 {
            left = 0;
        }
        if grid.left + usize::from(grid.columns()) < game.width() {
            right = 0;
        }
        left = left.min(spare_x.saturating_sub(right.min(spare_x / 2)));
        right = right.min(spare_x - left);
        let bottom_edge = grid.top + usize::from(grid.rows()) == game.height();
        let sky = if grid.top == 0 {
            4 * step.height
        } else {
            step.height.div_ceil(2)
        };
        let base = if bottom_edge {
            2 * step.height
        } else {
            step.height.div_ceil(2)
        };
        let top = (play.y - pane.y - 1)
            .min(sky)
            .min(spare_y - step.height.div_ceil(2));
        let bottom = (pane.bottom() - play.bottom() - 1)
            .min(base)
            .min(spare_y - top);
        let area = Rect::new(
            play.x - left,
            play.y - top,
            play.width + left + right,
            play.height + top + bottom,
        );
        let size = [
            pitch(area.width, raster.width, step.width),
            pitch(area.height, raster.height, step.height),
        ];
        let unit = f32::from(raster.width);
        let tile_y = f32::from(raster.height);
        let origin = [
            (f32::from(left) / f32::from(step.width) - grid.left as f32) * unit,
            (f32::from(top) / f32::from(step.height) - grid.top as f32) * tile_y
                + SURFACE * unit * tilt().sin(),
        ];
        Self {
            area,
            size,
            unit,
            origin,
            cols: game.width(),
        }
    }

    pub fn camera(self) -> Camera {
        Camera::new(self.origin, self.unit, tilt())
    }

    fn top(self, tiles: &[Tile], i: usize) -> f32 {
        self.camera()
            .project([0., (i / self.cols) as f32, tiles[i].level()])[1]
    }

    pub fn surface(self, tiles: &[Tile], i: usize) -> [f32; 4] {
        let left = self.origin[0] + self.unit * (i % self.cols) as f32;
        let top = self.top(tiles, i);
        let mut bottom = top + self.unit * tilt().cos();
        if i + self.cols < tiles.len() {
            bottom = bottom.min(self.top(tiles, i + self.cols));
        }
        [left, top, left + self.unit, bottom]
    }
}

fn tilt() -> f32 {
    (8.0f32 / 9.).acos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        grid::{CellPixels, Scale},
        voxel::Island,
    };
    use myr::ratatui::layout::Position;
    use myrsweeper::Difficulty;
    use std::time::Duration;

    #[test]
    fn all_cursors_survive_resize_scroll_and_view_switches_without_magnification() {
        for difficulty in Difficulty::ALL {
            let game = Game::new(difficulty, 22);
            let mut island = Island::default();
            let tiles = island.tiles(&game);
            let mut grid = Grid::default();
            for (w, h, cw, ch) in [
                (116, 46, 8, 16),
                (45, 13, 20, 40),
                (16, 8, 24, 39),
                (191, 76, 29, 67),
                (110, 42, 42, 84),
            ] {
                let pane = Rect::new(3, 4, w, h);
                let pixels = CellPixels::measure(cw * 100, ch * 50, 100, 50).unwrap();
                let mut scale = Scale::default();
                for action in ["zoomOut", "zoomReset", "zoomIn", "zoomIn"] {
                    scale.change(action, pixels);
                    for i in (0..game.cells().len()).chain((0..game.cells().len()).rev()) {
                        grid = grid.layout(pane, &game, i, scale, pixels);
                        let p = Projection::fit(&game, pane, grid);
                        assert!(p.size[0] <= 2560 && p.size[1] <= 1600);
                        assert!(p.size[0] >= u32::from(p.area.width * cw));
                        assert!(p.size[1] >= u32::from(p.area.height * ch));
                        assert_eq!(pane.intersection(p.area), p.area);
                        assert_eq!(grid.area.intersection(p.area), grid.area);
                        let [l, t, r, b] = p.surface(&tiles, i);
                        let x = p.area.x
                            + ((l + r) * 0.5 * f32::from(p.area.width) / p.size[0] as f32) as u16;
                        let y = p.area.y
                            + ((t + b) * 0.5 * f32::from(p.area.height) / p.size[1] as f32) as u16;
                        assert_eq!(
                            grid.cell_at(Position::new(x, y), game.width()),
                            Some(i),
                            "{i} {grid:?} {p:?}"
                        );
                        assert_eq!(grid.layout(pane, &game, i, scale, pixels), grid);
                    }
                }
            }
        }
    }

    #[test]
    fn visible_surface_centers_share_their_logical_tile_before_and_after_reveals() {
        for seed in 0..48 {
            let mut game = Game::new(Difficulty::Beginner, seed);
            let mut island = Island::default();
            let pixels = CellPixels::measure(640, 384, 80, 24).unwrap();
            for open in [false, true] {
                if open {
                    game.reveal(40, Duration::ZERO);
                }
                let tiles = island.tiles(&game);
                for (w, h) in [(120, 34), (53, 17), (33, 11)] {
                    let pane = Rect::new(3, 5, w, h);
                    let mut grid = Grid::default();
                    for i in 0..tiles.len() {
                        grid = grid.layout(pane, &game, i, Scale::default(), pixels);
                        let p = Projection::fit(&game, pane, grid);
                        let [l, t, r, b] = p.surface(&tiles, i);
                        assert!(
                            l >= 0. && t >= 0. && r <= p.size[0] as f32 && b <= p.size[1] as f32
                        );
                        let x = p.area.x
                            + ((l + r) * 0.5 * f32::from(p.area.width) / p.size[0] as f32) as u16;
                        let y = p.area.y
                            + ((t + b) * 0.5 * f32::from(p.area.height) / p.size[1] as f32) as u16;
                        assert_eq!(
                            grid.cell_at(Position::new(x, y), 9),
                            Some(i),
                            "seed {seed}, open {open}, grid {grid:?}, tile {i}"
                        );
                    }
                }
            }
        }
    }
}

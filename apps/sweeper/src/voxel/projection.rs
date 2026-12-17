use super::{relief, tiles::Tile};
use myr::{crossterm::terminal, graphics::Camera, ratatui::layout::Rect};
use myrsweeper::Game;

const TILT: f32 = 0.506;
const EDGE: f32 = 1.92;
const SKY: f32 = 3.74;
const BASE: f32 = 1.04;
const TILE_COLUMNS: f32 = 3.;

#[derive(Debug, Clone, Copy)]
pub(super) struct CellPixels {
    width: f32,
    height: f32,
}

impl CellPixels {
    pub fn terminal() -> Self {
        let size = terminal::window_size().ok();
        size.and_then(|s| Self::measure(s.width, s.height, s.columns, s.rows))
            .unwrap_or(Self {
                width: 20.,
                height: 40.,
            })
    }

    pub(super) fn measure(width: u16, height: u16, columns: u16, rows: u16) -> Option<Self> {
        let w = f32::from(width) / f32::from(columns);
        let h = f32::from(height) / f32::from(rows);
        if !(1.0..=3.0).contains(&(h / w)) || !(1.0..=128.0).contains(&w) {
            return None;
        }
        // Some terminals report logical pixels on high-density displays.
        let scale = (24. / w).max(1.);
        Some(Self {
            width: w * scale,
            height: h * scale,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Projection {
    pub area: Rect,
    pub size: [u32; 2],
    pub unit: f32,
    origin: [f32; 2],
    cols: usize,
    rows: usize,
}

impl Projection {
    pub fn fit(
        game: &Game,
        mut area: Rect,
        cell: CellPixels,
        cursor: usize,
        previous: Option<Self>,
    ) -> Option<Self> {
        // The shortest exposed top is a revealed tile one step behind a covered tile.
        // Even there the terminal must be able to report a distinct mouse row.
        let rise = relief::STEP + Tile::OPEN_DEPTH;
        let min_unit = cell.height / (TILT.cos() - rise * TILT.sin());
        // Tall fonts need extra horizontal samples to keep the same column count.
        let cell_width = cell.width.max(min_unit / TILE_COLUMNS);
        let max_w = area.width.min((2560. / cell_width) as u16);
        let max_h = area.height.min((1600. / cell.height) as u16);
        if max_w < 4 || max_h < 2 {
            return None;
        }
        let (cols, rows) = (game.width(), game.height());
        let (width, height) = (cols as f32, rows as f32 * TILT.cos());
        let (land_w, land_h) = (width + 2. * EDGE, height + SKY + BASE);
        let unit = (TILE_COLUMNS * cell_width)
            .min(f32::from(max_w) * cell_width / land_w)
            .min(f32::from(max_h) * cell.height / land_h)
            .max(min_unit);
        let w = max_w.min((land_w * unit / cell_width).ceil() as u16);
        let h = max_h.min((land_h * unit / cell.height).ceil() as u16);
        area.x += (area.width - w) / 2;
        area.y += (area.height - h) / 2;
        area.width = w;
        area.height = h;
        let size = [
            (f32::from(w) * cell_width).ceil() as u32,
            (f32::from(h) * cell.height).ceil() as u32,
        ];
        let previous = previous
            .filter(|p| p.area == area && p.unit == unit && p.cols == cols && p.rows == rows);
        let offset = |axis: usize, world: f32, padding: f32, n: usize, tile: f32, index: usize| {
            let screen = size[axis] as f32;
            let margin = screen - n as f32 * tile;
            let inset = if axis == 0 {
                0.
            } else {
                (unit * 0.69).min((screen - tile) * 0.5)
            };
            if margin >= inset * 2. {
                return ((screen - world * unit) * 0.5 + padding * unit)
                    .clamp(inset, margin - inset);
            }
            let start = previous.map_or(inset, |p| p.origin[axis]);
            let high = screen - (index as f32 + 1.) * tile - inset;
            let low = inset - index as f32 * tile;
            start
                .clamp(low.min(high), high)
                .clamp(margin - inset, inset)
        };
        let origin = [
            offset(0, land_w, EDGE, cols, unit, cursor % cols),
            offset(1, land_h, SKY, rows, unit * TILT.cos(), cursor / cols),
        ];
        Some(Self {
            area,
            size,
            unit,
            origin,
            cols,
            rows,
        })
    }

    pub fn camera(self) -> Camera {
        Camera::new(self.origin, self.unit, TILT)
    }

    fn top(self, tiles: &[Tile], i: usize) -> f32 {
        self.origin[1]
            + self.unit * ((i / self.cols) as f32 * TILT.cos() - tiles[i].level() * TILT.sin())
    }

    pub fn surface(self, tiles: &[Tile], i: usize) -> [f32; 4] {
        let left = self.origin[0] + self.unit * (i % self.cols) as f32;
        let top = self.top(tiles, i);
        let mut bottom = top + self.unit * TILT.cos();
        if i + self.cols < tiles.len() {
            bottom = bottom.min(self.top(tiles, i + self.cols));
        }
        [left, top, left + self.unit, bottom]
    }

    pub fn hit_boxes(self, tiles: &[Tile]) -> Vec<Rect> {
        let sx = f32::from(self.area.width) / self.size[0] as f32;
        let sy = f32::from(self.area.height) / self.size[1] as f32;
        let mut boxes = vec![Rect::default(); tiles.len()];
        for col in 0..self.cols {
            let [left, top, right, _] = self.surface(tiles, col);
            let screen_x = |p: f32| self.area.x + ((p * sx).round() as u16).min(self.area.width);
            let x = screen_x(left);
            let width = screen_x(right) - x;
            let last = self.surface(tiles, tiles.len() - self.cols + col)[3];
            let end = (last * sy).round() as i32;
            let mut from = ((top * sy).round() as i32).min(end - self.rows as i32);
            for row in 0..self.rows {
                let i = row * self.cols + col;
                // A downhill face belongs to the tile above it. Reserve one pointer row
                // per tile even where the next terrace obscures part of its surface.
                let rest = (self.rows - row - 1) as i32;
                let to = if rest == 0 {
                    end
                } else {
                    ((self.top(tiles, i + self.cols) * sy).round() as i32)
                        .clamp(from + 1, end - rest)
                };
                let screen_y =
                    |p: i32| self.area.y + p.clamp(0, i32::from(self.area.height)) as u16;
                let y = screen_y(from);
                boxes[i] = Rect::new(x, y, width, screen_y(to) - y);
                from = to;
            }
        }
        boxes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::Island;
    use myr::ratatui::layout::Position;
    use myrsweeper::Difficulty;

    #[test]
    fn every_difficulty_maps_the_cursor_to_its_own_cell_on_resize_and_scroll() {
        for difficulty in Difficulty::ALL {
            let game = Game::new(difficulty, 22);
            let mut island = Island::default();
            let tiles = island.tiles(&game);
            let mut last = None;
            for (w, h, aspect) in [(116, 46, 2.1), (45, 13, 2.), (16, 5, 1.64), (191, 76, 2.3)] {
                let area = Rect::new(3, 4, w, h);
                let cell = CellPixels {
                    width: 24.,
                    height: 24. * aspect,
                };
                for i in (0..game.cells().len()).chain((0..game.cells().len()).rev()) {
                    let p = Projection::fit(&game, area, cell, i, last).unwrap();
                    assert!(p.size[0] <= 2560 && p.size[1] <= 1600);
                    assert!(p.size[0] as f32 >= f32::from(p.area.width) * cell.width);
                    assert!(p.size[1] as f32 >= f32::from(p.area.height) * cell.height);
                    island.targets = p.hit_boxes(&tiles);
                    let rect = island.targets[i];
                    assert!(!rect.is_empty(), "{difficulty:?} {area:?} index {i}");
                    let center = Position::new(rect.x + rect.width / 2, rect.y + rect.height / 2);
                    assert_eq!(island.cell_at(center), Some(i));
                    assert_eq!(island.cell_at(Position::new(2, 2)), None);
                    assert_eq!(Projection::fit(&game, area, cell, i, Some(p)), Some(p));
                    last = Some(p);
                }
            }
        }
    }

    #[test]
    fn traversing_a_visible_board_does_not_change_projection_or_select_its_rim() {
        let game = Game::new(Difficulty::Beginner, 42);
        let area = Rect::new(6, 5, 120, 34);
        let cell = CellPixels::measure(640, 384, 80, 24).unwrap();
        let p = Projection::fit(&game, area, cell, 0, None).unwrap();
        let mut island = Island::default();
        let tiles = island.tiles(&game);
        island.targets = p.hit_boxes(&tiles);
        for i in 0..81 {
            assert_eq!(Projection::fit(&game, area, cell, i, Some(p)), Some(p));
            let [l, t, r, b] = p.surface(&tiles, i);
            let x = p.area.x + ((l + r) / (2. * cell.width)) as u16;
            let y = p.area.y + ((t + b) / (2. * cell.height)) as u16;
            assert_eq!(island.cell_at(Position::new(x, y)), Some(i));
        }
        assert_eq!(island.cell_at(Position::new(p.area.x, p.area.y)), None);
        assert_eq!(
            island.cell_at(Position::new(p.area.right() - 1, p.area.bottom() - 1)),
            None
        );
    }

    #[test]
    fn a_click_on_a_visible_tile_center_survives_elevation_changes() {
        use std::time::Duration;
        let cell = CellPixels::measure(640, 384, 80, 24).unwrap();
        for seed in 0..16 {
            let mut game = Game::new(Difficulty::Beginner, seed);
            let mut island = Island::default();
            for open in [false, true] {
                if open {
                    game.reveal(40, Duration::ZERO);
                }
                let tiles = island.tiles(&game);
                for (w, h) in [(120, 34), (53, 17), (33, 11)] {
                    let area = Rect::new(3, 5, w, h);
                    let mut previous = None;
                    for i in 0..tiles.len() {
                        let p = Projection::fit(&game, area, cell, i, previous).unwrap();
                        previous = Some(p);
                        island.targets = p.hit_boxes(&tiles);
                        let [l, t, r, b] = p.surface(&tiles, i);
                        assert!(
                            l >= 0. && t >= 0. && r <= p.size[0] as f32 && b <= p.size[1] as f32
                        );
                        let x = p.area.x
                            + ((l + r) * 0.5 * f32::from(p.area.width) / p.size[0] as f32) as u16;
                        let y = p.area.y
                            + ((t + b) * 0.5 * f32::from(p.area.height) / p.size[1] as f32) as u16;
                        assert_eq!(
                            island.cell_at(Position::new(x, y)),
                            Some(i),
                            "seed {seed}, open {open}, area {area:?}, tile {i}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn larger_windows_center_the_same_three_column_tiles_and_keep_enough_pixels() {
        let game = Game::new(Difficulty::Beginner, 42);
        for (width, height) in [(8, 16), (20, 40), (27, 54), (40, 80)] {
            let cell = CellPixels::measure(width * 100, height * 50, 100, 50).unwrap();
            for area in [Rect::new(1, 2, 74, 28), Rect::new(3, 7, 200, 84)] {
                let p = Projection::fit(&game, area, cell, 0, None).unwrap();
                assert_eq!(p.unit / cell.width, 3.);
                assert_eq!((p.area.width, p.area.height), (39, 19));
                assert_eq!(p.area.x, area.x + (area.width - 39) / 2);
                assert_eq!(p.area.y, area.y + (area.height - 19) / 2);
                assert!(p.size[0] >= u32::from(39 * width));
                assert!(p.size[1] >= u32::from(19 * height));
            }
        }
        assert!(CellPixels::measure(0, 0, 100, 50).is_none());
        assert!(CellPixels::measure(640, 384, 0, 0).is_none());
    }
}

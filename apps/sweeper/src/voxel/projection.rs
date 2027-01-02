use super::{IslandLayout, tiles::Tile};
use crate::{
    board::Style,
    graphics::{BoardImage, Scroll},
    grid::{CellPixels, Grid, Scale},
};
use myr::{
    graphics::{Camera, Canvas, Image},
    render::{Position, Rect},
};
use myrsweeper::Game;

const SURFACE: f32 = 0.79;

pub(super) fn height_above_grid(y: f32, z: f32) -> f32 {
    (z - SURFACE) * tilt().tan() - y
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Projection {
    pub area: Rect,
    pub size: [u32; 2],
    pub unit: f32,
    origin: [f32; 2],
    cols: usize,
    compact: Option<[EdgeMap; 2]>,
    scroll: [Scroll; 2],
}

// Only compress the outer scenery if a one-cell-per-tile board would
// otherwise lose playable rows or columns to the island's margins.
#[derive(Debug, Clone, Copy, PartialEq)]
struct EdgeMap {
    output: u32,
    start: u32,
    end: u32,
    source_start: u32,
    source_end: u32,
    source: u32,
}

impl EdgeMap {
    fn new(source: u32, output: u32, source_start: u32, start: u32, span: u32) -> Self {
        Self {
            source,
            output,
            start,
            end: start + span,
            source_start,
            source_end: source_start + span,
        }
    }

    fn sample(self, position: u32) -> u32 {
        if position < self.start {
            position * self.source_start / self.start
        } else if position < self.end {
            self.source_start + (position - self.start)
        } else {
            self.source_end
                + (position - self.end) * (self.source - self.source_end) / (self.output - self.end)
        }
    }
}

impl Projection {
    pub fn overview(
        game: &Game,
        pane: Rect,
        board: Grid,
        pixels: CellPixels,
        margins: [f32; 4],
    ) -> Option<IslandLayout> {
        let [l, r, t, b] = margins;
        let mut best = None;
        let mut least_trim = u16::MAX;
        for level in (0..=Scale::Fit.level(board, pixels)).rev() {
            let mut grid = board.layout(
                pane,
                game,
                0,
                Scale::at(level, pixels),
                pixels,
                Style::Voxel,
            );
            let play = grid.area;
            let tile_w = f32::from(play.width) / f32::from(grid.columns());
            let tile_h = f32::from(play.height) / f32::from(grid.rows());
            let left = (l * tile_w).ceil() as u16;
            let right = (r * tile_w).ceil() as u16;
            let top = (t * tile_h).ceil() as u16;
            let bottom = (b * tile_h).ceil() as u16;
            let width = play.width + left + right;
            let height = play.height + top + bottom;
            let [w, h] = Self::size(grid, width, height);
            let used_w = width.min(pane.width);
            let used_h = height.min(pane.height - 2);
            let trim = (width - used_w) + (height - used_h);
            if trim >= least_trim {
                continue;
            }
            let area = Rect::new(
                pane.x + (pane.width - used_w) / 2,
                pane.y + (pane.height - used_h) / 2,
                used_w,
                used_h,
            );
            let inset = |a: u16, b: u16, space: u16| {
                ((a * space + (a + b) / 2) / (a + b)).clamp(1, space - 1)
            };
            grid.area.x = area.x + inset(left, right, used_w - play.width);
            grid.area.y = area.y + inset(top, bottom, used_h - play.height);
            let mut projection = Self::place(game, grid, area, left, top, [w, h]);
            if trim > 0 {
                let [out_w, out_h] = Self::size(grid, used_w, used_h);
                let [offset_x, offset_y] = Self::size(grid, left, top);
                let [dx, dy] = Self::size(grid, grid.area.x - area.x, grid.area.y - area.y);
                let [board_w, board_h] = Self::size(grid, play.width, play.height);
                projection.compact = Some([
                    EdgeMap::new(w, out_w, offset_x, dx, board_w),
                    EdgeMap::new(h, out_h, offset_y, dy, board_h),
                ]);
            }
            best = Some(IslandLayout { grid, projection });
            least_trim = trim;
            if trim == 0 {
                break;
            }
        }
        best
    }

    pub fn image(self, canvas: &Canvas) -> BoardImage {
        let size = self
            .compact
            .map_or(self.size, |axes| axes.map(|axis| axis.output));
        BoardImage::scrollable(self.area.as_size(), size, self.scroll, |region| {
            self.patch(canvas, region, Position::ORIGIN)
        })
    }

    pub fn source(self, region: Rect) -> Rect {
        let Some([x, y]) = self.compact else {
            return region;
        };
        let left = x.sample(u32::from(region.x)) as u16;
        let top = y.sample(u32::from(region.y)) as u16;
        let right = x.sample(u32::from(region.right() - 1)) as u16 + 1;
        let bottom = y.sample(u32::from(region.bottom() - 1)) as u16 + 1;
        Rect::new(left, top, right - left, bottom - top)
    }

    pub fn patch(self, canvas: &Canvas, region: Rect, origin: Position) -> Image {
        let width = u32::from(region.width);
        let height = u32::from(region.height);
        let stride = canvas.size()[0];
        let pixels = canvas.pixels();
        let image = if let Some([xs, ys]) = self.compact {
            Image::from_fn(width, height, |x, y| {
                let x = xs.sample(u32::from(region.x) + x) - u32::from(origin.x);
                let y = ys.sample(u32::from(region.y) + y) - u32::from(origin.y);
                pixels[(y * stride + x) as usize]
            })
        } else {
            let mut bytes = Vec::with_capacity((width * height * 3) as usize);
            for y in region.y..region.bottom() {
                let start =
                    (u32::from(y - origin.y) * stride + u32::from(region.x - origin.x)) as usize;
                bytes.extend_from_slice(pixels[start..start + width as usize].as_flattened());
            }
            Image::rgb(width, height, bytes)
        };
        image.expect("complete projected region")
    }

    fn size(grid: Grid, width: u16, height: u16) -> [u32; 2] {
        let pitch = |span: u16, tiles: u16, tile: u16, cells: u16| {
            (u32::from(span) * u32::from(tiles) * u32::from(tile)).div_ceil(u32::from(cells))
        };
        [
            pitch(width, grid.columns(), grid.raster.width, grid.area.width),
            pitch(height, grid.rows(), grid.raster.height, grid.area.height),
        ]
    }

    fn surroundings(game: &Game, pane: Rect, grid: Grid) -> Rect {
        let play = grid.area;
        let sides = (2 * play.width).div_ceil(grid.columns());
        let mut left = (play.x - pane.x).min(sides);
        let mut right = (pane.right() - play.right()).min(sides);
        if grid.left != 0 {
            left = 0;
        }
        if grid.left + usize::from(grid.columns()) < game.width() {
            right = 0;
        }
        let half = play.height.div_ceil(2 * grid.rows());
        let sky = if grid.top == 0 {
            (4 * play.height).div_ceil(grid.rows())
        } else {
            half
        };
        let base = if grid.top + usize::from(grid.rows()) == game.height() {
            (2 * play.height).div_ceil(grid.rows())
        } else {
            half
        };
        let top = (play.y - pane.y - 1).min(sky);
        let bottom = (pane.bottom() - play.bottom() - 1).min(base);
        Rect::new(
            play.x - left,
            play.y - top,
            play.width + left + right,
            play.height + top + bottom,
        )
    }

    pub fn fit(game: &Game, pane: Rect, grid: Grid) -> Self {
        let play = grid.area;
        let area = Self::surroundings(game, pane, grid);
        let size = Self::size(grid, area.width, area.height);
        Self::place(game, grid, area, play.x - area.x, play.y - area.y, size)
    }

    pub fn backing(self, game: &Game, pane: Rect, grid: Grid) -> (Self, Rect) {
        let full = grid.entire(game);
        if full.columns() == grid.columns() && full.rows() == grid.rows() {
            let area = Rect::new(0, 0, self.area.width, self.area.height);
            return (Self { area, ..self }, area);
        }

        let mut edge = grid;
        edge.left = 0;
        edge.top = 0;
        let first = Self::surroundings(game, pane, edge);
        edge.left = game.width() - usize::from(grid.columns());
        edge.top = game.height() - usize::from(grid.rows());
        let last = Self::surroundings(game, pane, edge);
        let horizontal = Scroll {
            inset: last.x - first.x,
            distance: full.area.width - grid.area.width,
            steps: edge.left as u16,
            window: first.width,
        };
        let vertical = Scroll {
            inset: last.y - first.y,
            distance: full.area.height - grid.area.height,
            steps: edge.top as u16,
            window: first.height,
        };
        let area = Rect::new(
            0,
            0,
            last.right() - first.x + horizontal.distance,
            last.bottom() - first.y + vertical.distance,
        );
        let size = Self::size(full, area.width, area.height);
        let mut world = Self::place(
            game,
            full,
            area,
            grid.area.x - first.x,
            grid.area.y - first.y,
            size,
        );
        world.scroll = [horizontal, vertical];
        let window = Rect::new(
            horizontal.offset(grid.left as u16),
            vertical.offset(grid.top as u16),
            self.area.width,
            self.area.height,
        );
        (world, window)
    }

    pub fn view(self, area: Rect, window: Rect) -> Self {
        if self.area.as_size() == area.as_size() {
            return Self { area, ..self };
        }
        let edge = |cell, axis: usize, span| {
            (u32::from(cell) * self.size[axis] + u32::from(span) / 2) / u32::from(span)
        };
        let left = edge(window.x, 0, self.area.width);
        let top = edge(window.y, 1, self.area.height);
        let right = edge(window.right(), 0, self.area.width);
        let bottom = edge(window.bottom(), 1, self.area.height);
        Self {
            area,
            size: [right - left, bottom - top],
            origin: [self.origin[0] - left as f32, self.origin[1] - top as f32],
            ..self
        }
    }

    fn place(game: &Game, grid: Grid, area: Rect, left: u16, top: u16, size: [u32; 2]) -> Self {
        let play = grid.area;
        let unit = f32::from(grid.raster.width);
        let tile_y = f32::from(grid.raster.height);
        let origin = [
            (f32::from(left) * f32::from(grid.columns()) / f32::from(play.width)
                - grid.left as f32)
                * unit,
            (f32::from(top) * f32::from(grid.rows()) / f32::from(play.height) - grid.top as f32)
                * tile_y
                + SURFACE * unit * tilt().sin(),
        ];
        Self {
            area,
            size,
            unit,
            origin,
            cols: game.width(),
            compact: None,
            scroll: [Scroll::default(); 2],
        }
    }

    pub fn cell_bounds(self, tiles: &[Tile], index: usize) -> Rect {
        // Include the vegetation, visible cliff, neighboring shadows and
        // the clue on the tile above, which may move as the rim recedes.
        let [left, top, right, _] = self.surface(tiles, index);
        let u = self.unit;
        let x = (left - u * 0.3).floor() as u16;
        let y = (top - u).floor() as u16;
        let end = (right + u * 0.3).ceil() as u16;
        let bottom = (top + u * 2.7).ceil() as u16;
        Rect::new(x, y, end.saturating_sub(x), bottom.saturating_sub(y))
    }

    pub fn camera(self) -> Camera {
        Camera::new(self.origin, self.unit, tilt())
    }

    fn top(self, tiles: &[Tile], i: usize) -> f32 {
        self.camera()
            .project([0., (i / self.cols) as f32, tiles[i].level()])[1]
    }

    pub fn cell_at(self, grid: Grid, tiles: &[Tile], pos: Position) -> Option<usize> {
        if !self.area.contains(pos) {
            return None;
        }
        let first = grid.cell_at(Position::new(pos.x, grid.area.y), self.cols)?;
        let mut index = if self.scroll[0].steps > 0 {
            let pixel = (f32::from(pos.x - self.area.x) + 0.5) * self.size[0] as f32
                / f32::from(self.area.width);
            let col = ((pixel - self.origin[0]) / self.unit) as usize;
            grid.top * self.cols + col.clamp(grid.left, grid.left + usize::from(grid.columns()) - 1)
        } else {
            first
        };
        let rows_per_pixel = f32::from(self.area.height) / self.size[1] as f32;
        let mut start = grid.area.y;
        let mut bottom = grid.area.bottom();
        if self.scroll[1].steps > 0 {
            // A fractional pan can move the outermost tile into the scenery margin.
            let row = |y: f32| self.area.y + (y * rows_per_pixel).round() as u16;
            let last = index + usize::from(grid.rows() - 1) * self.cols;
            start = start.min(row(self.top(tiles, index)));
            bottom = bottom.max(row(self.surface(tiles, last)[3]));
        }
        if !(start..bottom).contains(&pos.y) {
            return None;
        }
        for row in 1..grid.rows() {
            let top = self.top(tiles, index + self.cols) * rows_per_pixel;
            // Follow the visible hillside, reserving one terminal line for every tile.
            let end =
                (self.area.y + top.round() as u16).clamp(start + 1, bottom - (grid.rows() - row));
            if pos.y < end {
                break;
            }
            start = end;
            index += self.cols;
        }
        Some(index)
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
    use myrsweeper::Difficulty;
    use std::time::Duration;

    fn surface_center(p: Projection, [l, t, r, b]: [f32; 4]) -> Position {
        let x = p.area.x + ((l + r) * 0.5 * f32::from(p.area.width) / p.size[0] as f32) as u16;
        let y = p.area.y + ((t + b) * 0.5 * f32::from(p.area.height) / p.size[1] as f32) as u16;
        Position::new(x, y)
    }

    #[test]
    fn large_expert_viewport_uses_the_pane_at_fit_and_manual_zoom() {
        let game = Game::new(Difficulty::Expert, 42);
        let pane = Rect::new(2, 2, 163, 56);
        let pixels = CellPixels::measure(1670, 1200, 167, 60).unwrap().graphics();
        let mut island = Island::default();
        let tiles = island.tiles(&game);
        for scale in [Scale::at(17, pixels), Scale::Fit] {
            let initial = Grid::default().layout(pane, &game, 0, scale, pixels, Style::Voxel);
            let IslandLayout {
                grid,
                projection: p,
            } = island.layout(&game, pane, initial, scale, pixels);
            assert_eq!((grid.columns(), grid.rows()), (30, 16));
            if scale == Scale::Fit {
                assert!(p.area.width >= 155);
                assert!(p.compact.is_none());
            } else {
                assert_eq!((grid.area.width, grid.area.height), (157, 34));
            }
            assert!(p.area.y > pane.y && p.area.bottom() < pane.bottom());
            assert!(p.size[0] >= u32::from(p.area.width) * 24);
            assert!(p.size[1] >= u32::from(p.area.height) * 48);
            for (index, _) in grid.cells(game.width()) {
                let [l, t, r, b] = p.surface(&tiles, index);
                assert!(l >= 0. && t >= 0. && r <= p.size[0] as f32 && b <= p.size[1] as f32);
                let center = surface_center(p, [l, t, r, b]);
                assert_eq!(
                    p.cell_at(grid, &tiles, center),
                    Some(index),
                    "{scale:?} {center:?}"
                );
            }
        }
    }

    #[test]
    fn fit_frames_the_island_without_cutting_the_first_row_or_shrinking_the_click_targets() {
        let pixels = CellPixels::default().graphics();
        for difficulty in Difficulty::ALL {
            for seed in [3, 14, 27, 42, 159, 999] {
                let game = Game::new(difficulty, seed);
                let mut island = Island::default();
                for (width, height) in [(51, 20), (78, 36), (103, 46), (146, 52)] {
                    let pane = Rect::new(1, 2, width, height);
                    let initial =
                        Grid::default().layout(pane, &game, 0, Scale::Fit, pixels, Style::Voxel);
                    let IslandLayout {
                        grid,
                        projection: p,
                    } = island.layout(&game, pane, initial, Scale::Fit, pixels);
                    assert_eq!(grid.cells(game.width()).count(), game.cells().len());
                    assert!(p.area.y > pane.y && p.area.bottom() < pane.bottom());
                    assert!(grid.area.x > p.area.x && grid.area.right() < p.area.right());
                    assert!(grid.area.y > p.area.y && grid.area.bottom() < p.area.bottom());
                    assert!(p.size[0] >= u32::from(grid.columns()) * u32::from(grid.raster.width));
                    assert!(p.size[1] >= u32::from(grid.rows()) * u32::from(grid.raster.height));
                    let mut output = p.size;
                    if let Some(axes) = p.compact {
                        for (axis, length) in axes.into_iter().zip(&mut output) {
                            *length = axis.output;
                            assert_eq!(axis.sample(axis.start), axis.source_start);
                            assert_eq!(axis.sample(axis.end - 1), axis.source_end - 1);
                            assert!(axis.sample(axis.output - 1) < axis.source);
                            assert!((1..axis.output).all(|x| axis.sample(x - 1) < axis.sample(x)));
                        }
                    }
                    assert!(output[0] >= u32::from(p.area.width) * 20);
                    assert!(output[1] >= u32::from(p.area.height) * 40);
                }
            }
        }
    }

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
                let levels = (0..=pixels.limit()).map(|level| Scale::at(level, pixels));
                for scale in levels.chain([Scale::Fit]) {
                    for i in (0..game.cells().len()).chain((0..game.cells().len()).rev()) {
                        grid = grid.layout(pane, &game, i, scale, pixels, Style::Voxel);
                        let p = Projection::fit(&game, pane, grid);
                        assert!(p.size[0] <= 34 * 189 && p.size[1] <= 22 * 168);
                        assert!(p.size[0] >= u32::from(p.area.width * cw));
                        assert!(p.size[1] >= u32::from(p.area.height * ch));
                        assert_eq!(pane.intersection(p.area), p.area);
                        assert_eq!(grid.area.intersection(p.area), grid.area);
                        let [l, t, r, b] = p.surface(&tiles, i);
                        let center = surface_center(p, [l, t, r, b]);
                        assert_eq!(
                            grid.cell_at(center, game.width()),
                            Some(i),
                            "{i} {grid:?} {p:?}"
                        );
                        assert_eq!(
                            grid.layout(pane, &game, i, scale, pixels, Style::Voxel),
                            grid
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn panning_preserves_one_backing_and_exposes_complete_patches() {
        let game = Game::new(Difficulty::Expert, 6);
        let mut island = Island::default();
        let tiles = island.tiles(&game);
        let pixels = CellPixels::measure(1700, 1200, 170, 60).unwrap().graphics();
        for (width, height) in [(164, 56), (74, 20), (48, 17), (29, 12)] {
            let pane = Rect::new(2, 2, width, height);
            for level in 0..=pixels.limit() {
                let scale = Scale::at(level, pixels);
                let grid = Grid::default().layout(pane, &game, 0, scale, pixels, Style::Voxel);
                let first = Projection::fit(&game, pane, grid)
                    .backing(&game, pane, grid)
                    .0;
                let patches =
                    BoardImage::scrollable(first.area.as_size(), first.size, first.scroll, |_| {
                        Image::rgb(1, 1, vec![0; 3]).unwrap()
                    });
                for i in (0..30).chain((29..480).step_by(30)) {
                    let grid = grid.layout(pane, &game, i, scale, pixels, Style::Voxel);
                    let screen = Projection::fit(&game, pane, grid);
                    let (world, window) = screen.backing(&game, pane, grid);
                    assert_eq!(first, world);
                    assert_eq!(window.intersection(world.area), window);
                    let mut slice = patches.clone();
                    slice.clip(window);
                    assert_eq!(slice.cells, screen.area.as_size());
                    let center = surface_center(world, world.surface(&tiles, i));
                    assert!(window.contains(center), "{level} {i} {center:?} {window:?}");
                    let position = Position::new(
                        screen.area.x + center.x - window.x,
                        screen.area.y + center.y - window.y,
                    );
                    let hit = world.view(screen.area, window);
                    assert_eq!(
                        hit.cell_at(grid, &tiles, position),
                        Some(i),
                        "{level} {i} {grid:?} {position:?} {window:?}"
                    );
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
                        grid = grid.layout(pane, &game, i, Scale::default(), pixels, Style::Voxel);
                        let p = Projection::fit(&game, pane, grid);
                        let [l, t, r, b] = p.surface(&tiles, i);
                        assert!(
                            l >= 0. && t >= 0. && r <= p.size[0] as f32 && b <= p.size[1] as f32
                        );
                        let center = surface_center(p, [l, t, r, b]);
                        assert_eq!(
                            grid.cell_at(center, 9),
                            Some(i),
                            "seed {seed}, open {open}, grid {grid:?}, tile {i}"
                        );
                    }
                }
            }
        }
    }
}

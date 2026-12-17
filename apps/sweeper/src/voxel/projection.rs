use myr::{
    graphics::Camera,
    ratatui::layout::{Position, Rect},
};
use myrsweeper::Game;

const TILT: f32 = 0.506;
const EDGE: f32 = 2.03;
const SKY: f32 = 2.96;
const BASE: f32 = 1.08;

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
        aspect: f32,
        cursor: usize,
        previous: Option<Self>,
    ) -> Option<Self> {
        if area.width < 4 || area.height < 2 {
            return None;
        }
        let (cols, rows) = (game.width(), game.height());
        let (width, height) = (cols as f32, rows as f32 * TILT.cos());
        let (land_w, land_h) = (width + 2. * EDGE, height + SKY + BASE);

        // Keep the smallest playable tile at least one pointer row high.
        let tile = (f32::from(area.width) / aspect / land_w)
            .min(f32::from(area.height) / land_h)
            .max(1.08 / TILT.cos());
        let w = area.width.min((land_w * tile * aspect).ceil() as u16);
        let h = area.height.min((land_h * tile).ceil() as u16);
        area.x += (area.width - w) / 2;
        area.y += (area.height - h) / 2;
        area.width = w;
        area.height = h;

        let pixel_width = f32::from(w) / aspect;
        let pixel_height = f32::from(h);
        let resolution = (640. / pixel_width).min(584. / pixel_height).min(22.);
        let size = [
            (pixel_width * resolution).round() as u32,
            (pixel_height * resolution).round() as u32,
        ];
        let unit = tile * resolution;
        let previous = previous
            .filter(|p| p.area == area && p.unit == unit && p.cols == cols && p.rows == rows);
        let offset = |axis: usize, world: f32, padding: f32, n: usize, tile: f32, index: usize| {
            let screen = size[axis] as f32;
            let margin = screen - n as f32 * tile;
            if margin >= 0. {
                return ((screen - world * unit) * 0.5 + padding * unit).clamp(0., margin);
            }
            let start = previous.map_or(0., |p| p.origin[axis]);
            start
                .clamp(-(index as f32) * tile, screen - (index as f32 + 1.) * tile)
                .clamp(margin, 0.)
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

    pub fn cell_at(self, pos: Position) -> Option<usize> {
        if !self.area.contains(pos) {
            return None;
        }
        let [width, height] = self.size;
        let x = (f32::from(pos.x - self.area.x) + 0.5) * width as f32 / f32::from(self.area.width);
        let y =
            (f32::from(pos.y - self.area.y) + 0.5) * height as f32 / f32::from(self.area.height);
        let col = ((x - self.origin[0]) / self.unit).floor() as i32;
        let row = ((y - self.origin[1]) / (self.unit * TILT.cos())).floor() as i32;
        (col >= 0 && row >= 0 && col < self.cols as i32 && row < self.rows as i32)
            .then(|| row as usize * self.cols + col as usize)
    }

    pub fn text_center(self, index: usize) -> Option<Position> {
        let [x, y, _] = self.camera().project([
            (index % self.cols) as f32 + 0.5,
            (index / self.cols) as f32 + 0.5,
            0.,
        ]);
        let (col, row) = (
            (x * f32::from(self.area.width) / self.size[0] as f32).floor() as i32,
            (y * f32::from(self.area.height) / self.size[1] as f32).floor() as i32,
        );
        if col < 0
            || row < 0
            || col >= i32::from(self.area.width)
            || row >= i32::from(self.area.height)
        {
            return None;
        }
        let pos = Position::new(self.area.x + col as u16, self.area.y + row as u16);
        (self.cell_at(pos) == Some(index)).then_some(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myrsweeper::Difficulty;

    #[test]
    fn every_difficulty_maps_the_cursor_to_its_own_cell_on_resize_and_scroll() {
        for difficulty in Difficulty::ALL {
            let game = Game::new(difficulty, 22);
            let mut last = None;
            for (w, h, aspect) in [(116, 46, 2.1), (45, 13, 2.), (16, 5, 1.64), (191, 76, 2.3)] {
                let area = Rect::new(3, 4, w, h);
                for i in (0..game.cells().len()).chain((0..game.cells().len()).rev()) {
                    let p = Projection::fit(&game, area, aspect, i, last).unwrap();
                    assert!(p.size[0] <= 640 && p.size[1] <= 584);
                    assert_eq!(p.cell_at(p.text_center(i).unwrap()), Some(i));
                    assert_eq!(p.cell_at(Position::new(2, 2)), None);
                    assert_eq!(Projection::fit(&game, area, aspect, i, Some(p)), Some(p));
                    last = Some(p);
                }
            }
        }
    }

    #[test]
    fn traversing_a_visible_board_does_not_change_projection_or_select_its_rim() {
        let game = Game::new(Difficulty::Beginner, 42);
        let area = Rect::new(6, 5, 120, 34);
        let p = Projection::fit(&game, area, 2., 0, None).unwrap();
        for i in 0..81 {
            assert_eq!(Projection::fit(&game, area, 2., i, Some(p)), Some(p));
            assert_eq!(p.cell_at(p.text_center(i).unwrap()), Some(i));
        }
        assert_eq!(p.cell_at(Position::new(p.area.x, p.area.y)), None);
        assert_eq!(
            p.cell_at(Position::new(p.area.right() - 1, p.area.bottom() - 1)),
            None
        );
    }
}

use crate::views::Face;
use myr::{graphics::Image, theme::Palette};
use std::collections::HashMap;

#[derive(Default)]
pub struct BoardArt {
    palette: Option<Palette>,
    tiles: HashMap<(Face, bool), Image>,
}

impl BoardArt {
    pub fn image(&mut self, palette: Palette, face: Face, selected: bool) -> Image {
        if self.palette != Some(palette) {
            self.tiles.clear();
            self.palette = Some(palette);
        }
        self.tiles
            .entry((face, selected))
            .or_insert_with(|| tile(palette, face, selected))
            .clone()
    }
}

// One tile spans three terminal columns by one row. Draw at twice the
// resolution of an 8 × 16 cell so the marks also stay crisp on larger fonts.
const WIDTH: i32 = 48;
const HEIGHT: i32 = 32;
type Rgb = [u8; 3];

fn mix(a: Rgb, b: Rgb, percent: i32) -> Rgb {
    std::array::from_fn(|i| {
        ((i32::from(a[i]) * (100 - percent) + i32::from(b[i]) * percent + 50) / 100) as u8
    })
}

fn tile(palette: Palette, face: Face, selected: bool) -> Image {
    let bg = palette.background.rgb_or([24, 26, 39]);
    let ink = palette.text.rgb_or([219, 225, 243]);
    let accent = palette.accent.rgb_or([178, 153, 250]);
    let flag = palette.warning.rgb_or([255, 197, 83]);
    let danger = palette.negative.rgb_or([253, 112, 133]);
    let highlight = mix(bg, ink, 58);
    let key = mix(mix(bg, accent, 23), ink, 9);
    let flat = mix(bg, ink, 6);
    Image::from_fn(WIDTH as u32, HEIGHT as u32, |x, y| {
        let (x, y) = (x as i32, y as i32);
        let dx = x.min(WIDTH - 1 - x);
        let dy = y.min(HEIGHT - 1 - y);
        let edge = dx.min(dy);
        let mut fill = match face {
            Face::Covered | Face::Flag if y >= HEIGHT - 5 => mix(key, bg, 50),
            Face::Covered | Face::Flag if y < 3 => mix(key, highlight, 68),
            Face::Covered | Face::Flag => mix(key, bg, y / 2),
            Face::Mine | Face::WrongFlag => mix(bg, danger, 26),
            Face::Open(_) => flat,
        };
        if selected {
            fill = mix(fill, accent, 16);
        }
        if edge < 1 || dx + dy < 5 {
            bg
        } else if selected && (edge <= 3 || dx + dy < 9) {
            accent
        } else {
            match face {
                Face::Open(0) if dx >= 22 && dy >= 14 => mix(fill, ink, 18),
                Face::Open(n @ 1..=8) if digit(n, x, y) => number_color(palette, n),
                Face::Flag => pennant(x, y, fill, ink, flag),
                Face::WrongFlag if cross(x - 24, y - 16) => danger,
                Face::Mine => mine(x - 24, y - 16, fill, danger, bg),
                _ => fill,
            }
        }
    })
    .expect("fixed tile dimensions fit in an RGB image")
}

fn number_color(palette: Palette, n: u8) -> Rgb {
    match n {
        1 => palette.accent2.rgb_or([116, 189, 255]),
        2 => palette.positive.rgb_or([134, 232, 163]),
        3 => palette.negative.rgb_or([251, 135, 149]),
        4 => palette.accent.rgb_or([198, 159, 255]),
        5 => palette.accent4.rgb_or([254, 169, 102]),
        6 => palette.accent3.rgb_or([84, 226, 213]),
        7 => palette.warning.rgb_or([255, 197, 83]),
        _ => palette.text.rgb_or([231, 225, 248]),
    }
}

fn digit(n: u8, x: i32, y: i32) -> bool {
    const ROWS: [[u8; 7]; 8] = [
        [4, 12, 4, 4, 4, 4, 14],
        [14, 17, 1, 2, 4, 8, 31],
        [30, 1, 1, 14, 1, 1, 30],
        [2, 6, 10, 18, 31, 2, 2],
        [31, 16, 16, 30, 1, 1, 30],
        [6, 8, 16, 30, 17, 17, 14],
        [31, 1, 2, 4, 8, 8, 8],
        [14, 17, 17, 14, 17, 17, 14],
    ];
    if !(16..32).contains(&x) || !(5..26).contains(&y) {
        return false;
    }
    let row = ROWS[n as usize - 1][((y - 5) / 3) as usize];
    // Overlap strokes by a pixel so diagonals stay connected at small cell sizes.
    (0..5).any(|column| row & (16 >> column) != 0 && (0..4).contains(&(x - 16 - 3 * column)))
}

fn pennant(x: i32, y: i32, fill: Rgb, ink: Rgb, flag: Rgb) -> Rgb {
    if (17..=19).contains(&x) && (5..=24).contains(&y)
        || (12..=25).contains(&x) && (23..=25).contains(&y)
    {
        ink
    } else if (20..=36).contains(&x) && (y - 11).abs() * 3 <= 36 - x {
        flag
    } else {
        fill
    }
}

fn cross(x: i32, y: i32) -> bool {
    x.abs().max(y.abs()) < 9 && (x.abs() - y.abs()).abs() <= 2
}

fn mine(x: i32, y: i32, fill: Rgb, danger: Rgb, bg: Rgb) -> Rgb {
    if (-4..=-2).contains(&x) && (-4..=-2).contains(&y) {
        bg
    } else if x * x + y * y <= 56
        || cross(x, y)
        || (x.abs().min(y.abs()) < 2 && x.abs().max(y.abs()) < 11)
    {
        danger
    } else {
        fill
    }
}

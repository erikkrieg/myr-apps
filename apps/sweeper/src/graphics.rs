use crate::{grid::Grid, views::Face};
use myr::{graphics::Image, ratatui::layout::Size, theme::Palette};
use myrsweeper::Game;
use std::collections::HashMap;

#[derive(Default)]
pub struct BoardArt {
    style: Option<(Palette, Size)>,
    tiles: HashMap<(Face, bool), Image>,
    mosaic: Option<Mosaic>,
}

struct Mosaic {
    columns: u16,
    faces: Vec<(Face, bool)>,
    image: Image,
}

impl BoardArt {
    fn prepare(&mut self, palette: Palette, size: Size) {
        if self.style != Some((palette, size)) {
            self.tiles.clear();
            self.mosaic = None;
            self.style = Some((palette, size));
        }
    }

    // A Kitty placement ends on a terminal-cell boundary. Combine the tiles
    // when placing them individually would alternate wide and narrow cells.
    pub fn board(
        &mut self,
        palette: Palette,
        grid: Grid,
        game: &Game,
        selected: Option<usize>,
    ) -> &Image {
        let size = grid.raster;
        self.prepare(palette, size);
        let faces: Vec<_> = grid
            .cells(game.width())
            .map(|(i, _)| {
                (
                    Face::visible(game.cells()[i], game.phase()),
                    Some(i) == selected,
                )
            })
            .collect();
        let columns = grid.columns();
        if self
            .mosaic
            .as_ref()
            .is_none_or(|m| m.columns != columns || m.faces != faces)
        {
            let w = u32::from(size.width);
            let h = u32::from(size.height);
            let mut sprites = HashMap::new();
            for &(face, cursor) in &faces {
                sprites.entry((face, cursor)).or_insert_with(|| {
                    let paint = tile(palette, size, face, cursor);
                    let mut pixels = Vec::with_capacity((w * h) as usize);
                    for y in 0..h {
                        for x in 0..w {
                            pixels.push(paint(x, y));
                        }
                    }
                    pixels
                });
            }
            let mut pixels = Vec::with_capacity(faces.len() * (w * h * 3) as usize);
            for row in faces.chunks_exact(usize::from(columns)) {
                for y in 0..h as usize {
                    for face in row {
                        let start = y * w as usize;
                        pixels.extend_from_slice(
                            sprites[face][start..start + w as usize].as_flattened(),
                        );
                    }
                }
            }
            let image = Image::rgb(u32::from(columns) * w, u32::from(grid.rows()) * h, pixels)
                .expect("bounded tile grid");
            self.mosaic = Some(Mosaic {
                columns,
                faces,
                image,
            });
        }
        &self.mosaic.as_ref().unwrap().image
    }

    pub fn image(&mut self, palette: Palette, size: Size, face: Face, selected: bool) -> Image {
        self.prepare(palette, size);
        self.tiles
            .entry((face, selected))
            .or_insert_with(|| {
                Image::from_fn(
                    u32::from(size.width),
                    u32::from(size.height),
                    tile(palette, size, face, selected),
                )
                .expect("bounded tile dimensions fit in an RGB image")
            })
            .clone()
    }
}

type Rgb = [u8; 3];

pub(super) fn mix(a: Rgb, b: Rgb, percent: i32) -> Rgb {
    std::array::from_fn(|i| {
        ((i32::from(a[i]) * (100 - percent) + i32::from(b[i]) * percent + 50) / 100) as u8
    })
}

fn tile(palette: Palette, size: Size, face: Face, selected: bool) -> impl Fn(u32, u32) -> Rgb {
    let bg = palette.background.rgb_or([24, 26, 39]);
    let ink = palette.text.rgb_or([219, 225, 243]);
    let accent = palette.accent.rgb_or([178, 153, 250]);
    let flag = palette.warning.rgb_or([255, 197, 83]);
    let danger = palette.negative.rgb_or([253, 112, 133]);
    let highlight = mix(bg, ink, 58);
    let key = mix(mix(bg, accent, 23), ink, 9);
    let flat = mix(bg, ink, 6);
    let (w, h) = (u32::from(size.width), u32::from(size.height));
    let unit = (w / 9) as i32;
    move |x, y| {
        let dx = x.min(w - 1 - x) as i32;
        let dy = y.min(h - 1 - y) as i32;
        let edge = dx.min(dy);
        let u = x as i32 - w as i32 / 2;
        let v = y as i32 - h as i32 / 2;
        let mut fill = match face {
            Face::Covered | Face::Flag if v >= 3 * unit => mix(key, bg, 50),
            Face::Covered | Face::Flag if 2 * v < -7 * unit => mix(key, highlight, 68),
            Face::Covered | Face::Flag => mix(key, bg, (v + 4 * unit) * 2 / unit),
            Face::Mine | Face::WrongFlag => mix(bg, danger, 26),
            Face::Open(_) => flat,
        };
        if selected {
            fill = mix(fill, accent, 16);
        }
        if edge < (unit / 5).max(1) || dx + dy < unit {
            bg
        } else if selected && (edge * 4 < unit * 3 || dx + dy < 2 * unit) {
            accent
        } else {
            match face {
                Face::Open(0) if u.abs() * 2 < unit && v.abs() * 2 < unit => mix(fill, ink, 18),
                Face::Open(n @ 1..=8) if digit(n, u, v, unit) => number_color(palette, n),
                Face::Flag => pennant(u, v, unit, fill, ink, flag),
                Face::WrongFlag if cross(u, v, unit) => danger,
                Face::Mine => mine(u, v, unit, fill, danger, bg),
                _ => fill,
            }
        }
    }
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

pub(super) const DIGITS: [[u8; 7]; 8] = [
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [30, 1, 1, 14, 1, 1, 30],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 16, 30, 1, 1, 30],
    [6, 8, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
];
fn digit(n: u8, x: i32, y: i32, unit: i32) -> bool {
    let size = (unit * 3 + 2) / 4;
    let (x, y) = (x + 5 * size / 2, y + 7 * size / 2);
    if !(0..7 * size).contains(&y) {
        return false;
    }
    let row = DIGITS[n as usize - 1][(y / size) as usize];
    let stroke = size + (unit / 6).max(1);
    (0..5).any(|col| row & (16 >> col) != 0 && (0..stroke).contains(&(x - col * size)))
}

fn pennant(x: i32, y: i32, u: i32, fill: Rgb, ink: Rgb, flag: Rgb) -> Rgb {
    if (-3 * u..=-2 * u).contains(&(x * 2)) && (-5 * u..=4 * u).contains(&(y * 2))
        || (-5 * u..=u).contains(&(x * 2)) && (3 * u..=5 * u).contains(&(y * 2))
    {
        ink
    } else if x > -u && (y + u).abs() * 3 <= 3 * u - x {
        flag
    } else {
        fill
    }
}

fn cross(x: i32, y: i32, u: i32) -> bool {
    x.abs().max(y.abs()) < 2 * u && (x.abs() - y.abs()).abs() * 2 <= u
}

fn mine(x: i32, y: i32, u: i32, fill: Rgb, danger: Rgb, bg: Rgb) -> Rgb {
    if (-u..=-u / 2).contains(&x) && (-u..=-u / 2).contains(&y) {
        bg
    } else if x * x + y * y <= 3 * u * u
        || cross(x, y, u)
        || (x.abs().min(y.abs()) * 3 < u && x.abs().max(y.abs()) * 2 < 5 * u)
    {
        danger
    } else {
        fill
    }
}

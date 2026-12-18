use crate::graphics::mix;
use myr::graphics::{Canvas, Rgb};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Cursor {
    #[default]
    Corners,
    Amber,
    Compass,
    Spotlight,
    Glove,
    Tracer,
}

impl Cursor {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Corners => Self::Amber,
            Self::Amber => Self::Compass,
            Self::Compass => Self::Spotlight,
            Self::Spotlight => Self::Glove,
            Self::Glove => Self::Tracer,
            Self::Tracer => Self::Corners,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Corners => "Mint",
            Self::Amber => "Amber",
            Self::Compass => "Compass",
            Self::Spotlight => "Spotlight",
            Self::Glove => "Glove",
            Self::Tracer => "Tracer",
        }
    }

    pub(super) fn draw(self, canvas: &mut Canvas, surface: [f32; 4], time: f32, background: Rgb) {
        let bounds = surface.map(|v| v.round() as i32);
        match self {
            Self::Corners => corners(canvas, surface),
            Self::Amber => amber(canvas, bounds),
            Self::Compass => compass(canvas, bounds),
            Self::Spotlight => spotlight(canvas, bounds, background),
            Self::Glove => glove(canvas, bounds),
            Self::Tracer => tracer(canvas, bounds, time),
        }
    }
}

fn corners(canvas: &mut Canvas, [l, t, r, b]: [f32; 4]) {
    let unit = r - l;
    let (left, right) = (l + 0.049 * unit, r - 0.049 * unit);
    let (top, bottom) = (t + (b - t) * 0.061, b - (b - t) * 0.061);
    let x1 = left.round() as i32;
    let y1 = top.round() as i32;
    let x2 = right.round() as i32;
    let y2 = bottom.round() as i32;
    let len = (unit * 0.226).min((b - t) * 0.39).round().max(3.) as i32;
    let weight = (unit * 0.044).round().max(1.) as i32;
    for x in [x1, x2] {
        for y in [y1, y2] {
            for (border, color) in [(1, [12, 56, 67]), (0, [162, 255, 240])] {
                let h = if x == x1 { x } else { x - len };
                let v = if y == y1 { y } else { y - len };
                let u = if x == x1 { x } else { x - weight };
                let w = if y == y1 { y } else { y - weight };
                let thickness = (weight + 2 * border) as u32;
                canvas.fill_rect(
                    h - border,
                    w - border,
                    (len + 2 * border) as u32,
                    thickness,
                    color,
                );
                canvas.fill_rect(
                    u - border,
                    v - border,
                    thickness,
                    (len + 2 * border) as u32,
                    color,
                );
            }
        }
    }
}

fn amber(canvas: &mut Canvas, [l, t, r, b]: [i32; 4]) {
    let unit = ((r - l).min(b - t) / 42).max(1);
    for y in t..b {
        for x in l..r {
            let dx = (x - l).min(r - 1 - x);
            let dy = (y - t).min(b - 1 - y);
            let distance = dx.min(dy).min((dx + dy - 3 * unit) * 7 / 10);
            let band = if b - t < 40 {
                distance * 2
            } else {
                distance.div_euclid(unit)
            };
            let color = match band {
                0 | 4 => [81, 42, 27],
                1 if y - t == dy || x - l == dx => [255, 252, 183],
                1 | 2 => [255, 191, 42],
                3 => [206, 91, 20],
                _ => continue,
            };
            canvas.set(x, y, color);
        }
    }
}

fn compass(canvas: &mut Canvas, [l, t, r, b]: [i32; 4]) {
    let (cx, cy) = ((l + r - 1) / 2, (t + b - 1) / 2);
    let depth = ((r - l).min(b - t) / 7).max(3);
    let outline = ((depth + 2) / 5).max(1);
    for d in 0..depth {
        let half = depth - d;
        for i in -half..=half {
            let color = if d < outline || half - i.abs() < outline * 3 / 2 {
                [16, 44, 68]
            } else if d < 2 * outline {
                [20, 206, 229]
            } else {
                [242, 255, 252]
            };
            for [x, y] in [
                [cx + i, t + d],
                [cx + i, b - 1 - d],
                [l + d, cy + i],
                [r - 1 - d, cy + i],
            ] {
                canvas.set(x, y, color);
            }
        }
    }
}

fn spotlight(canvas: &mut Canvas, [l, t, r, b]: [i32; 4], background: Rgb) {
    let width = canvas.size()[0] as usize;
    for (y, row) in canvas.pixels_mut().chunks_exact_mut(width).enumerate() {
        let selected = (t..b).contains(&(y as i32));
        for (x, pixel) in row.iter_mut().enumerate() {
            if *pixel != background && !(selected && (l..r).contains(&(x as i32))) {
                *pixel = mix(*pixel, [22, 21, 61], 55);
            }
        }
    }
}

fn glove(canvas: &mut Canvas, [l, t, r, b]: [i32; 4]) {
    const HAND: [&[u8; 10]; 16] = [
        b"...##.....",
        b"..#ww#....",
        b"..#ww#....",
        b"..#ww#....",
        b"..#ww##...",
        b"..#ww#w##.",
        b"..#ww#w#w#",
        b"###wwwwws#",
        b"#ww#wwwws#",
        b"#wwwwwwws#",
        b".#swwwwss#",
        b"..#ssss##.",
        b"..######..",
        b"..#gggy#..",
        b"..#yyyy#..",
        b"..######..",
    ];
    let scale = ((r - l) as f32 / 45.).min((b - t) as f32 / 22.).max(1.);
    let edge = |n: usize| (n as f32 * scale).round() as i32;
    let x = r - edge(HAND[0].len());
    let y = b - edge(HAND.len()) - 1;
    for (row, line) in HAND.iter().enumerate() {
        for (col, mark) in line.iter().enumerate() {
            let color = match mark {
                b'#' => [26, 22, 44],
                b'w' => [255, 255, 247],
                b's' => [173, 197, 219],
                b'g' => [255, 217, 76],
                b'y' => [232, 137, 42],
                _ => continue,
            };
            canvas.fill_rect(
                x + edge(col),
                y + edge(row),
                (edge(col + 1) - edge(col)) as u32,
                (edge(row + 1) - edge(row)) as u32,
                color,
            );
        }
    }
}

fn tracer(canvas: &mut Canvas, [l, t, r, b]: [i32; 4], time: f32) {
    let unit = ((r - l).min(b - t) / 17).max(1);
    let (x, y) = (l + unit, t + unit);
    let (w, h) = (r - l - 3 * unit, b - t - 3 * unit);
    let perimeter = (w + h) * 2;
    let phase = (time * 1.25).fract();
    for d in 0..perimeter {
        let [px, py] = if d < w {
            [x + d, y]
        } else if d < w + h {
            [x + w, y + d - w]
        } else if d < 2 * w + h {
            [x + 2 * w + h - d, y + h]
        } else {
            [x, y + perimeter - d]
        };
        let color = if (d as f32 * 10. / perimeter as f32 - phase).rem_euclid(1.) < 0.55 {
            [255, 244, 255]
        } else {
            [81, 30, 132]
        };
        canvas.fill_rect(px, py, unit as u32, unit as u32, color);
    }
}

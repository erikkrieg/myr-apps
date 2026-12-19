use crate::graphics::mix;
use myr::graphics::{Canvas, Rgb};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Cursor {
    #[default]
    Halo,
    Amber,
    Compass,
    Spotlight,
    Glove,
    Tracer,
}

impl Cursor {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Halo => Self::Amber,
            Self::Amber => Self::Compass,
            Self::Compass => Self::Spotlight,
            Self::Spotlight => Self::Glove,
            Self::Glove => Self::Tracer,
            Self::Tracer => Self::Halo,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Halo => "Halo",
            Self::Amber => "Amber",
            Self::Compass => "Compass",
            Self::Spotlight => "Spotlight",
            Self::Glove => "Glove",
            Self::Tracer => "Tracer",
        }
    }

    pub(super) fn draw(self, canvas: &mut Canvas, surface: [f32; 4], time: f32, background: Rgb) {
        let bounds = surface.map(|v| v.round() as i32);
        if self == Self::Spotlight {
            spotlight(canvas, bounds, background);
        }
        self.frame(canvas, bounds, time);
        match self {
            Self::Compass => compass(canvas, bounds),
            Self::Glove => glove(canvas, bounds),
            _ => (),
        }
    }

    fn accent(self) -> Rgb {
        match self {
            Self::Halo => [255, 252, 219],
            Self::Amber => [255, 196, 9],
            Self::Compass => [0, 224, 255],
            Self::Spotlight => [174, 252, 56],
            Self::Glove => [56, 124, 255],
            Self::Tracer => [125, 39, 236],
        }
    }

    fn frame(self, canvas: &mut Canvas, [l, t, r, b]: [i32; 4], time: f32) {
        let accent = self.accent();
        // Straddle the tile boundary. On a steep slope the face gets shorter
        // but the clue still needs its full height.
        let margin = (r - l) / 11;
        let inset = margin.min((b - t) / 9);
        let outline = (margin + 1) / 3;
        let left = l.max(margin);
        let right = r.min(canvas.size()[0] as i32 - margin);
        for y in t - margin..b + margin {
            for x in left - margin..right + margin {
                let dx = (x - left).min(right - 1 - x);
                let dy = (y - t).min(b - 1 - y);
                // Signed distance to the edge, with a 45° cut at each corner.
                let edge = dx.min(dy).min(((dx + dy - margin / 2) * 7).div_euclid(10));
                if !(-margin..inset).contains(&edge) {
                    continue;
                }
                let color = if self == Self::Halo {
                    let corner = dx.max(dy) < (b - t).min(r - l) / 4;
                    let thickness = if corner { margin / 2 } else { outline };
                    if edge < -thickness - outline || edge >= thickness + outline {
                        let surface = canvas.pixel(x, y).unwrap_or(INK);
                        mix(surface, [20, 29, 33], 36)
                    } else if edge < -thickness || edge >= thickness {
                        [24, 32, 39]
                    } else if corner && edge >= 0 {
                        [255, 191, 63]
                    } else {
                        accent
                    }
                } else if edge < -margin + outline || edge >= inset - (inset / 3).max(1) {
                    INK
                } else if self == Self::Tracer {
                    dash([left, t, right, b], x, y, time, accent)
                } else if edge >= inset / 3 {
                    WHITE
                } else {
                    accent
                };
                canvas.set(x, y, color);
            }
        }
    }
}

pub(super) fn illuminate(canvas: &mut Canvas, surface: [f32; 4], water: bool) {
    let light = if water {
        [130, 244, 255]
    } else {
        [255, 233, 113]
    };
    let [l, t, r, b] = surface.map(|v| v.round() as i32);
    for y in t..b {
        let glow = 34 - 14 * (y - t) / (b - t);
        for x in l..r {
            if let Some(color) = canvas.pixel(x, y) {
                canvas.set(x, y, mix(color, light, glow));
            }
        }
    }
}

const INK: Rgb = [24, 13, 43];
const WHITE: Rgb = [255, 255, 250];

fn dash([l, t, r, b]: [i32; 4], x: i32, y: i32, time: f32, accent: Rgb) -> Rgb {
    let w = r - l;
    let h = b - t;
    let dx = (x - l).min(r - 1 - x);
    let dy = (y - t).min(b - 1 - y);
    let along = if dx < dy {
        if x < l + w / 2 {
            2 * w + h + b - y
        } else {
            w + y - t
        }
    } else if y < t + h / 2 {
        x - l
    } else {
        w + h + r - x
    };
    let phase = along as f32 * 4. / (w + h) as f32 - time * 1.25;
    if phase.rem_euclid(1.) < 0.5 {
        WHITE
    } else {
        accent
    }
}

fn compass(canvas: &mut Canvas, [l, t, r, b]: [i32; 4]) {
    let (cx, cy) = ((l + r - 1) / 2, (t + b - 1) / 2);
    let reach = (r - l) / 6;
    let vertical = ((r - l) / 11).min((b - t) / 9);
    let outline = (reach / 5).max(1);
    for (depth, side) in [(reach, true), (vertical, false)] {
        for d in -depth..depth {
            let half = if side { (depth - d) / 2 } else { depth - d };
            for a in -half..=half {
                let ink = if a.abs() >= half - outline || d < -depth + outline {
                    INK
                } else {
                    WHITE
                };
                if side {
                    canvas.set(l + d, cy + a, ink);
                    canvas.set(r - 1 - d, cy + a, ink);
                } else {
                    canvas.set(cx + a, t + d, ink);
                    canvas.set(cx + a, b - 1 - d, ink);
                }
            }
        }
    }
}

pub(super) fn spotlight(canvas: &mut Canvas, [l, t, r, b]: [i32; 4], background: Rgb) {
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
    let [width, height] = canvas.size().map(|v| v as i32);
    let room = (r - l) / 5 + (width - r);
    let scale = ((r - l) as f32 / 30.)
        .min((b - t) as f32 / 19.)
        .min(room as f32 / HAND[0].len() as f32)
        .max(1.);
    let edge = |n: usize| (n as f32 * scale).round() as i32;
    let x = (r - edge(6)).min(width - edge(HAND[0].len()));
    let y = (b + edge(2)).min(height) - edge(HAND.len());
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

use super::{
    foliage::{Growth, Plant, flag},
    landscape::Landscape,
    paint::{block, patch, square, tint},
    projection::Projection,
};
use crate::{graphics::DIGITS, views::Face};
use fastrand::Rng;
use myr::graphics::{Canvas, Rgb, Scene};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tile {
    pub face: Face,
    pub depth: u8,
}

impl Tile {
    pub fn level(self) -> f32 {
        match self.depth {
            0 if matches!(self.face, Face::Open(_)) => -0.19,
            0 => 0.,
            _ => -0.51 * f32::from(self.depth),
        }
    }
}

pub(super) enum Motion {
    Plant(Growth),
    Flag([f32; 3]),
    Ember([f32; 3], f32),
}
impl Motion {
    pub fn draw(&self, scene: &mut Scene, t: f32) {
        match *self {
            Self::Plant(plant) => plant.draw(scene, t),
            Self::Flag(pos) => flag(scene, pos, t),
            Self::Ember(pos, phase) => {
                let flicker = (t * 4.7 + phase).sin();
                square(
                    scene,
                    pos,
                    0.077,
                    0.023,
                    tint([240, 80, 31], (flicker * 33.) as i32),
                );
            }
        }
    }
}

fn column(scene: &mut Scene, [x, y, z]: [f32; 3], cap: Rgb, front: bool, rng: &mut Rng) {
    let floor = -1.73;
    block(
        scene,
        [x, y, floor],
        [1., 1., z - floor - 0.05],
        [122, 85, 55],
    );
    if front {
        for k in 0..9 {
            let bottom = floor + 0.185 * k as f32;
            if bottom >= z - 0.066 {
                break;
            }
            let h = 0.187_f32.min(z - 0.064 - bottom);
            for n in 0..4 {
                let shade = match k {
                    0..=3 => [87, 83, 95],
                    4 => [99, 79, 76],
                    _ => [149, 91, 59],
                };
                let x = x + 0.25 * n as f32;
                block(
                    scene,
                    [x, y + 0.95, bottom],
                    [0.25, 0.056, h],
                    tint(shade, rng.i32(-17..19)),
                );
                if rng.f32() < 0.23 {
                    patch(
                        scene,
                        [x + 0.034, y + 0.955, bottom + h + 0.002],
                        0.11,
                        0.041,
                        tint(shade, 16),
                    );
                }
            }
        }
    }
    block(scene, [x, y, z - 0.14], [1., 1., 0.083], tint(cap, -40));
    block(
        scene,
        [x + 0.022, y + 0.022, z - 0.135],
        [0.956, 0.956, 0.135],
        cap,
    );
    patch(
        scene,
        [x + 0.025, y + 0.025, z + 0.001],
        0.95,
        0.042,
        tint(cap, 23),
    );
    patch(
        scene,
        [x + 0.025, y + 0.055, z + 0.001],
        0.039,
        0.85,
        tint(cap, 11),
    );
    patch(
        scene,
        [x + 0.06, y + 0.914, z + 0.001],
        0.915,
        0.057,
        tint(cap, -17),
    );
    patch(
        scene,
        [x + 0.92, y + 0.059, z + 0.001],
        0.052,
        0.88,
        tint(cap, -8),
    );
}

fn meadow(
    scene: &mut Scene,
    land: &Landscape,
    [x, y]: [f32; 2],
    turf: Rgb,
    rng: &mut Rng,
    motion: &mut Vec<Motion>,
) {
    let tree = rng.f32() < 0.084;
    if tree {
        patch(
            scene,
            [x + 0.289, y + 0.55, 0.007],
            0.541,
            0.211,
            tint(turf, -21),
        );
        patch(
            scene,
            [x + 0.362, y + 0.599, 0.008],
            0.335,
            0.149,
            tint(turf, -32),
        );
        motion.push(Motion::Plant(Growth {
            point: [x + 0.492, y + 0.67, 0.012],
            size: 0.395 + rng.f32() * 0.088,
            kind: land.tree(rng),
        }));
    }
    let tall = land.tall_grass(x, y);
    let count = if tree {
        1
    } else if tall {
        rng.usize(2..=3)
    } else {
        rng.usize(1..=2)
    };
    for i in 0..count {
        let u = if tree {
            0.781
        } else {
            0.182 + (i as f32 * 0.248 + rng.f32() * 0.23).min(0.61)
        };
        let v = 0.394 + rng.f32() * 0.39;
        let height = if tall && !tree {
            0.385 + rng.f32() * 0.217
        } else {
            0.214 + rng.f32() * 0.162
        };
        let kind = Plant::Grass(if rng.f32() < 0.18 {
            [199, 160, 58]
        } else {
            tint(turf, -30)
        });
        let h = height.min(v * 0.94);
        patch(
            scene,
            [x + u - h * 0.241, y + v - 0.029, 0.007],
            h * 0.625,
            h * 0.191,
            tint(turf, -19),
        );
        motion.push(Motion::Plant(Growth {
            point: [x + u, y + v, 0.009],
            size: h,
            kind,
        }));
    }
    if tree {
        return;
    }
    if rng.f32() < 0.24 {
        let blossom = [
            [255, 248, 207],
            [250, 211, 86],
            [248, 169, 152],
            [218, 196, 255],
        ][rng.usize(0..4)];
        for _ in 0..rng.usize(2..=4) {
            let cx = x + 0.44 + rng.f32() * 0.368;
            let cy = y + 0.51 + rng.f32() * 0.287;
            let h = 0.14 + rng.f32() * 0.187;
            square(scene, [cx, cy, 0.01], 0.035, h, tint(turf, -37));
            square(scene, [cx, cy, 0.01 + h], 0.079, 0.05, blossom);
            square(
                scene,
                [cx - 0.024, cy - 0.014, 0.06 + h],
                0.035,
                0.018,
                [255, 251, 195],
            );
        }
    } else if rng.f32() < 0.095 {
        patch(
            scene,
            [x + 0.205, y + 0.531, 0.011],
            0.373,
            0.176,
            tint(turf, -19),
        );
        square(
            scene,
            [x + 0.314, y + 0.58, 0.013],
            0.194,
            0.133,
            [147, 153, 138],
        );
        square(
            scene,
            [x + 0.441, y + 0.637, 0.013],
            0.126,
            0.068,
            [175, 178, 150],
        );
    }
}

pub(super) fn terrain(
    scene: &mut Scene,
    land: &Landscape,
    tiles: &[Tile],
    width: usize,
) -> Vec<Motion> {
    let mut motion = Vec::new();
    for (i, tile) in tiles.iter().copied().enumerate() {
        let mut rng = Rng::with_seed(land.seed ^ (i as u64).wrapping_mul(0xa512_d243_c931_f219));
        let x = (i % width) as f32;
        let y = (i / width) as f32;
        let z = tile.level();
        let turf = land.turf(x, y, rng.f32());
        let color = match tile.depth {
            0 if matches!(tile.face, Face::Open(_)) => tint([227, 195, 140], rng.i32(-4..7)),
            0 => turf,
            1 => tint([127, 73, 48], rng.i32(-8..13)),
            _ => [58, 39, 41],
        };
        column(scene, [x, y, z], color, i + width >= tiles.len(), &mut rng);
        for _ in 0..8 {
            let (u, v) = (rng.f32() * 0.696 + 0.087, rng.f32() * 0.72 + 0.094);
            let shade = tint(color, rng.i32(-13..15));
            patch(
                scene,
                [x + u, y + v, z + 0.004],
                rng.f32() * 0.089 + 0.032,
                0.037 + rng.f32() * 0.038,
                shade,
            );
        }
        if tile.depth > 0 {
            for j in 0..8 {
                let u = rng.f32() * 0.76 + 0.11;
                let v = rng.f32() * 0.65 + 0.11;
                if j < 3 {
                    motion.push(Motion::Ember(
                        [x + u, y + v, z + 0.01],
                        rng.f32() * std::f32::consts::TAU,
                    ));
                } else {
                    square(
                        scene,
                        [x + u, y + v, z + 0.01],
                        0.062 + rng.f32() * 0.09,
                        0.043,
                        tint(color, rng.i32(-21..22)),
                    );
                }
            }
            if tile.depth == 2 {
                square(
                    scene,
                    [x + 0.5, y + 0.4, z + 0.01],
                    0.45,
                    0.018,
                    [36, 29, 35],
                );
                motion.push(Motion::Ember([x + 0.52, y + 0.365, z + 0.032], 0.));
            }
            continue;
        }
        match tile.face {
            Face::Covered => meadow(scene, land, [x, y], turf, &mut rng, &mut motion),
            Face::Flag => motion.push(Motion::Flag([x, y, z])),
            Face::WrongFlag | Face::Open(_) => {}
            Face::Mine => {
                patch(
                    scene,
                    [x + 0.29, y + 0.4, z + 0.012],
                    0.54,
                    0.35,
                    tint(turf, -52),
                );
                for n in 0..3 {
                    let w = [0.34, 0.48, 0.32][n];
                    square(
                        scene,
                        [x + 0.5, y + 0.557, z + 0.01 + n as f32 * 0.13],
                        w,
                        0.132,
                        [[69, 58, 62], [44, 38, 53], [72, 70, 88]][n],
                    );
                }
                block(
                    scene,
                    [x + 0.175, y + 0.51, 0.162],
                    [0.65, 0.093, 0.124],
                    [47, 27, 39],
                );
                block(
                    scene,
                    [x + 0.455, y + 0.205, 0.162],
                    [0.09, 0.69, 0.124],
                    [47, 27, 39],
                );
                square(
                    scene,
                    [x + 0.5, y + 0.58, 0.40],
                    0.158,
                    0.105,
                    [243, 72, 63],
                );
                square(
                    scene,
                    [x + 0.431, y + 0.482, 0.4],
                    0.055,
                    0.037,
                    [244, 238, 199],
                );
            }
        }
    }
    motion
}

const PIPS: [&[i32]; 8] = [
    &[4],
    &[2, 6],
    &[2, 4, 6],
    &[0, 2, 6, 8],
    &[0, 2, 4, 6, 8],
    &[0, 2, 3, 5, 6, 8],
    &[0, 2, 3, 4, 5, 6, 8],
    &[0, 1, 2, 3, 5, 6, 7, 8],
];
const INKS: [Rgb; 8] = [
    [33, 78, 154],
    [18, 103, 68],
    [169, 41, 36],
    [94, 48, 141],
    [125, 47, 44],
    [8, 90, 98],
    [58, 38, 57],
    [66, 70, 82],
];

fn clue(canvas: &mut Canvas, point: [i32; 2], unit: f32, n: u8, dots: bool) {
    let i = n as usize - 1;
    let [cx, cy] = point;
    let color = INKS[i];
    if dots {
        let span = (unit * 0.19).round().max(3.) as i32;
        let w = (unit * 0.124).round().max(2.) as i32;
        for spot in PIPS[i] {
            let x = cx + (spot % 3 - 1) * span - w / 2;
            let y = cy + (spot / 3 - 1) * span - w / 2;
            canvas.fill_rect(x, y, w as u32, w as u32, color);
        }
    } else {
        let size = (unit * 0.073).round().max(1.) as i32;
        let stroke = (size / 3).max(1) as u32;
        let x0 = cx - size * 5 / 2;
        let y0 = cy - size * 7 / 2;
        for (row, mask) in DIGITS[i].iter().enumerate() {
            for col in 0..5 {
                if mask & (16 >> col) != 0 {
                    let (x, y) = (x0 + col * size, y0 + row as i32 * size);
                    canvas.fill_rect(x, y, size as u32 + stroke, size as u32 + stroke, color);
                }
            }
        }
    }
}

pub(super) fn labels(canvas: &mut Canvas, p: Projection, tiles: &[Tile], width: usize, dots: bool) {
    for (i, &tile) in tiles.iter().enumerate() {
        if tile.depth > 0 {
            continue;
        }
        let (x, y) = ((i % width) as f32, (i / width) as f32);
        let [sx, sy, _] = p.camera().project([x + 0.5, y + 0.44, tile.level()]);
        let (cx, cy) = (sx.round() as i32, sy.round() as i32);
        match tile.face {
            Face::Open(n @ 1..=8) => clue(canvas, [cx, cy], p.unit, n, dots),
            Face::WrongFlag => {
                let length = (p.unit * 0.22).round() as i32;
                for dx in -1..=1 {
                    for direction in [-1, 1] {
                        canvas.line(
                            [cx + dx - length, cy - direction * length],
                            [cx + dx + length, cy + direction * length],
                            [153, 30, 25],
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn cursor(canvas: &mut Canvas, p: Projection, cell: usize, width: usize) {
    let (x, y) = ((cell % width) as f32, (cell / width) as f32);
    let camera = p.camera();
    let [left, top, _] = camera.project([x + 0.048, y + 0.074, 0.]);
    let [right, bottom, _] = camera.project([x + 0.952, y + 0.951, 0.]);
    let x1 = left.round() as i32;
    let y1 = top.round() as i32;
    let x2 = right.round() as i32;
    let y2 = bottom.round() as i32;
    let len = (p.unit * 0.226).round().max(4.) as i32;
    let weight = (p.unit * 0.044).round().max(1.) as i32;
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

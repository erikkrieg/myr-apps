use super::{
    flags,
    foliage::{Growth, Plant},
    landscape::Landscape,
    paint::{block, cliff, patch, shadow, square, tint},
    projection::Projection,
};
use crate::{graphics::DIGITS, views::Face};
use fastrand::Rng;
use myr::graphics::{Canvas, Rgb, Scene};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tile {
    pub face: Face,
    pub depth: u8,
    pub elevation: u8,
    pub channel: bool,
}

impl Tile {
    pub const OPEN_DEPTH: f32 = 0.115;

    pub fn height(self) -> f32 {
        f32::from(self.elevation) * super::relief::STEP
    }

    pub fn level(self) -> f32 {
        self.height()
            + match self.depth {
                0 if !self.channel && matches!(self.face, Face::Open(_)) => -Self::OPEN_DEPTH,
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
            Self::Flag(pos) => flags::standing(scene, pos, t),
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

fn column(
    scene: &mut Scene,
    [x, y, z]: [f32; 3],
    cap: Rgb,
    tile: Tile,
    neighbor: Option<&Tile>,
    rng: &mut Rng,
) {
    let meadow = tile.depth == 0 && !matches!(tile.face, Face::Open(_));
    const SOIL_DEPTH: f32 = 0.14;
    let floor = neighbor.map_or_else(
        || -0.97 - rng.f32() * 0.32,
        |tile| tile.level() - SOIL_DEPTH,
    );
    if floor < z - SOIL_DEPTH {
        // Exposing more of the cliff must not change the vegetation on top.
        cliff(
            scene,
            [x, y + 1., z - 0.03],
            1.,
            floor,
            meadow.then_some(cap),
            &mut rng.clone(),
        );
    }
    let bevel = if meadow { 0.027 } else { 0.014 };
    let soil = if tile.depth > 0 {
        [66, 38, 36]
    } else {
        tint(cap, if meadow { -37 } else { -21 })
    };
    block(
        scene,
        [x, y, z - SOIL_DEPTH],
        [1., 1., SOIL_DEPTH - 0.019],
        soil,
    );
    block(
        scene,
        [x + bevel, y + bevel, z - 0.086],
        [1. - 2. * bevel, 1. - 2. * bevel, 0.086],
        cap,
    );
    let span = 1. - 2. * bevel;
    for j in 0..12 {
        let t = j as f32 / 12.;
        let light = (18. - 31. * t) as i32;
        patch(
            scene,
            [x + bevel, y + bevel + t * span, z + 0.001],
            span,
            span / 12. + 0.0001,
            tint(cap, light),
        );
    }
    patch(
        scene,
        [x + 0.017, y + 0.012, z + 0.002],
        0.961,
        bevel,
        tint(cap, if meadow { 49 } else { 32 }),
    );
    patch(
        scene,
        [x + 0.012, y + 0.017, z + 0.002],
        0.018,
        0.948,
        tint(cap, 30),
    );
    if meadow {
        for i in 0..9 {
            let h = 0.031 + rng.f32() * 0.11;
            block(
                scene,
                [x + 0.017 + i as f32 * 0.108, y + 1.009, z - h - 0.022],
                [0.058, 0.004, h],
                tint(cap, rng.i32(-33..3)),
            );
        }
    }
}

fn texture(scene: &mut Scene, [x, y, z]: [f32; 3], tile: Tile, color: Rgb, rng: &mut Rng) {
    let grass = tile.depth == 0 && !matches!(tile.face, Face::Open(_));
    let count = if grass {
        21
    } else if matches!(tile.face, Face::Open(1..)) {
        5
    } else {
        12
    };
    for _ in 0..count {
        let (u, v) = (0.065 + 0.74 * rng.f32(), 0.07 + 0.735 * rng.f32());
        if matches!(tile.face, Face::Open(1..))
            && (u - 0.46).abs() < 0.205
            && (v - 0.46).abs() < 0.32
        {
            continue;
        }
        let shade = if rng.bool() {
            rng.i32(-19..-7)
        } else {
            rng.i32(14..31)
        };
        let w = 0.033 + rng.f32() * 0.078;
        patch(
            scene,
            [x + u, y + v, z + 0.004],
            w,
            w * (0.56 + 0.42 * rng.f32()),
            tint(color, shade),
        );
    }
    if grass {
        for _ in 0..7 {
            let (u, v) = (x + 0.09 + 0.75 * rng.f32(), y + 0.09 + 0.72 * rng.f32());
            patch(scene, [u, v, z + 0.005], 0.039, 0.056, tint(color, 41));
            patch(
                scene,
                [u + 0.037, v + 0.031, z + 0.005],
                0.044,
                0.024,
                tint(color, -29),
            );
        }
    }
}

fn meadow(
    scene: &mut Scene,
    land: &Landscape,
    [x, y, z]: [f32; 3],
    turf: Rgb,
    rng: &mut Rng,
    motion: &mut Vec<Motion>,
) {
    let tree = land.has_tree(x as usize, y as usize);
    if tree {
        shadow(
            scene,
            [x + 0.556, y + 0.698, z + 0.007],
            0.355,
            0.207,
            turf,
            52,
        );
        motion.push(Motion::Plant(Growth {
            point: [x + 0.48, y + 0.661, z + 0.013],
            size: 0.428 + rng.f32() * 0.184,
            kind: land.tree(rng),
        }));
    }
    let tall = land.tall_grass(x, y);
    let golden = land.grain(rng);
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
        let v = 0.521 + rng.f32() * 0.248;
        let height = if tall && !tree {
            0.554 + rng.f32() * 0.209
        } else {
            0.28 + rng.f32() * 0.178
        };
        let kind = Plant::Grass(golden && i % 2 == 0);
        let h = height.min(v * 1.15);
        shadow(
            scene,
            [x + u + 0.024, y + v + 0.022, z + 0.008],
            h * 0.464,
            h * 0.244,
            turf,
            39,
        );
        motion.push(Motion::Plant(Growth {
            point: [x + u, y + v, z + 0.013],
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
        for k in 0..3 {
            let cx = x + 0.545 + 0.118 * k as f32;
            let cy = y + 0.62 + 0.156 * rng.f32();
            let h = 0.19 + 0.185 * rng.f32();
            let top = z + 0.015 + h;
            square(scene, [cx, cy, z + 0.012], 0.022, h, tint(turf, -40));
            patch(scene, [cx - 0.056, cy - 0.026, top], 0.112, 0.052, blossom);
            patch(scene, [cx - 0.023, cy - 0.058, top], 0.046, 0.116, blossom);
            patch(
                scene,
                [cx - 0.018, cy - 0.020, top + 0.001],
                0.036,
                0.04,
                [245, 180, 59],
            );
        }
    } else if rng.f32() < 0.1 {
        shadow(
            scene,
            [x + 0.382, y + 0.51, z + 0.009],
            0.224,
            0.12,
            turf,
            38,
        );
        square(
            scene,
            [x + 0.34, y + 0.45, z + 0.013],
            0.207,
            0.133,
            [126, 139, 136],
        );
        square(
            scene,
            [x + 0.453, y + 0.528, z + 0.013],
            0.118,
            0.07,
            [171, 178, 154],
        );
    }
}

fn bridge(scene: &mut Scene, [x, y, z]: [f32; 3], wood: Rgb) {
    for k in 0..4 {
        let y = y + 0.149 + k as f32 * 0.177;
        block(
            scene,
            [x + 0.047, y, z + 0.022],
            [0.906, 0.17, 0.044],
            tint(wood, k * 3 - 6),
        );
        for x in [x + 0.101, x + 0.871] {
            square(
                scene,
                [x, y + 0.084, z + 0.067],
                0.051,
                0.009,
                [113, 78, 61],
            );
        }
    }
}

pub(super) fn terrain(
    scene: &mut Scene,
    land: &Landscape,
    tiles: &[Tile],
    width: usize,
    visible: impl Fn(usize) -> bool,
) -> Vec<Motion> {
    let mut motion = Vec::new();
    for (i, tile) in tiles.iter().copied().enumerate() {
        if !visible(i) {
            continue;
        }
        let mut rng = Rng::with_seed(land.seed ^ (i as u64).wrapping_mul(0xa512_d243_c931_f219));
        let x = (i % width) as f32;
        let y = (i / width) as f32;
        let z = tile.level();
        let turf = land.turf([x, y, z], rng.f32());
        let shade = |neighbor: Tile| i32::from(neighbor.elevation.saturating_sub(tile.elevation));
        let west = if i % width != 0 {
            shade(tiles[i - 1])
        } else {
            0
        };
        let north = if i >= width {
            shade(tiles[i - width])
        } else {
            0
        };
        let turf = tint(turf, -(west * 4 + north * 3).min(29));
        let color = match tile.depth {
            0 if matches!(tile.face, Face::Open(_)) => {
                crate::graphics::mix([221, 186, 131], [242, 220, 169], rng.i32(29..75))
            }
            0 => turf,
            1 => tint([127, 73, 48], rng.i32(-8..13)),
            _ => [58, 39, 41],
        };
        column(
            scene,
            [x, y, z],
            color,
            tile,
            tiles.get(i + width),
            &mut rng,
        );
        texture(scene, [x, y, z], tile, color, &mut rng);
        if matches!(tile.face, Face::Open(_)) || tile.depth > 0 {
            let north = i < width || tiles[i - width].level() > z + 0.07;
            let west = i % width == 0 || tiles[i - 1].level() > z + 0.07;
            for j in 0..6 {
                let f = j as f32 * 0.028;
                let ink = tint(color, -(31 - j * 5));
                if north {
                    patch(
                        scene,
                        [x + 0.014, y + 0.016 + f, z + 0.006],
                        0.964,
                        0.029,
                        ink,
                    )
                }
                if west {
                    patch(
                        scene,
                        [x + 0.014 + f, y + 0.015, z + 0.006],
                        0.029,
                        0.961,
                        ink,
                    )
                }
            }
        }
        if tile.channel
            && tile.depth == 0
            && matches!(tile.face, Face::Open(1..))
            && land.stream.crosses_center(x, y)
        {
            bridge(scene, [x, y, z], color);
        }
        if tile.face == Face::WrongFlag {
            flags::fallen(scene, [x, y, z]);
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
            Face::Covered if !tile.channel => {
                meadow(scene, land, [x, y, z], turf, &mut rng, &mut motion)
            }
            Face::Covered => {
                for u in [0.19, 0.81] {
                    let v = 0.51 + rng.f32() * 0.25;
                    if land
                        .stream
                        .shore(((y + v) * 4.) as i32, x + u)
                        .is_some_and(|(d, _)| d > 0.13)
                    {
                        motion.push(Motion::Plant(Growth {
                            point: [x + u, y + v, z + 0.017],
                            size: 0.334 + rng.f32() * 0.14,
                            kind: Plant::Grass(false),
                        }));
                    }
                }
            }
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
                    [x + 0.175, y + 0.51, z + 0.162],
                    [0.65, 0.093, 0.124],
                    [47, 27, 39],
                );
                block(
                    scene,
                    [x + 0.455, y + 0.205, z + 0.162],
                    [0.09, 0.69, 0.124],
                    [47, 27, 39],
                );
                square(
                    scene,
                    [x + 0.5, y + 0.58, z + 0.40],
                    0.158,
                    0.105,
                    [243, 72, 63],
                );
                square(
                    scene,
                    [x + 0.431, y + 0.482, z + 0.4],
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
    [36, 87, 125],
    [40, 97, 67],
    [152, 62, 44],
    [94, 48, 141],
    [125, 47, 44],
    [8, 90, 98],
    [58, 38, 57],
    [66, 70, 82],
];

fn clue(canvas: &mut Canvas, [l, t, r, b]: [f32; 4], n: u8, dots: bool, origin: [u32; 2]) {
    let i = n as usize - 1;
    let (cx, cy) = (
        ((l + r) * 0.5).round() as i32 - origin[0] as i32,
        ((t + b) * 0.5).round() as i32 - origin[1] as i32,
    );
    // Steep slopes leave a shorter face. Reserve the perimeter for the cursor.
    let unit = (r - l).min((b - t) * 1.18);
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
        let size = (unit * 0.065).round().max(1.) as i32;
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

pub(super) fn labels(
    canvas: &mut Canvas,
    p: Projection,
    tiles: &[Tile],
    dots: bool,
    origin: [u32; 2],
) {
    for (i, &tile) in tiles.iter().enumerate() {
        if tile.depth == 0
            && let Face::Open(n @ 1..=8) = tile.face
        {
            clue(canvas, p.surface(tiles, i), n, dots, origin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::cursor::Cursor;

    #[test]
    fn cursors_clear_digits_and_dots_on_the_current_cell_and_its_neighbors() {
        let mut collisions = Vec::new();
        for scale in 5..=21 {
            let w = 9 * scale;
            for h in (6 * scale - 1)..=8 * scale {
                let pad = w / 5;
                let mut clues = Canvas::new(w + 2 * pad, h + 2 * pad, [0; 3]).unwrap();
                let [x, y] = [pad as f32, pad as f32];
                let tile = |x: f32, y: f32| [x, y, x + w as f32, y + h as f32];
                let surface = tile(x, y);
                for face in [
                    surface,
                    tile(x, y - h as f32),
                    tile(x, y + h as f32),
                    tile(x - w as f32, y),
                    tile(x + w as f32, y),
                ] {
                    clue(&mut clues, face, 8, false, [0; 2]);
                    clue(&mut clues, face, 8, true, [0; 2]);
                    clue(&mut clues, face, 7, true, [0; 2]);
                }
                let painted: Vec<_> = clues
                    .pixels_mut()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &pixel)| (pixel != [0; 3]).then_some(i))
                    .collect();
                let mut cursor = Cursor::default();
                for _ in 0..6 {
                    let mut selection = Canvas::new(w + 2 * pad, h + 2 * pad, [0; 3]).unwrap();
                    cursor.draw(&mut selection, surface, 0., [0; 3]);
                    let pixels = selection.pixels_mut();
                    if painted.iter().any(|&i| pixels[i] != [0; 3]) {
                        collisions.push((cursor, w, h));
                    }
                    cursor = cursor.next();
                }
            }
        }
        assert!(collisions.is_empty(), "{collisions:?}");
    }
}

use super::{
    foliage::{Growth, Plant, cluster},
    paint::{block, cliff, patch, shadow, square, tint},
    relief::Relief,
};
use crate::graphics::mix;
use fastrand::Rng;
use myr::graphics::{Rgb, Scene};
use myrsweeper::Game;
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
struct Biome {
    name: &'static str,
    meadow: [Rgb; 2],
    bank: [Rgb; 2],
    canopy: [Rgb; 3],
    pines: f32,
    grain: f32,
}

const BIOMES: [Biome; 4] = [
    Biome {
        name: "Fernwood",
        meadow: [[93, 156, 68], [183, 217, 82]],
        bank: [[48, 94, 69], [148, 189, 81]],
        canopy: [[113, 157, 59], [141, 167, 57], [214, 139, 55]],
        pines: 0.74,
        grain: 0.24,
    },
    Biome {
        name: "Honey Ridge",
        meadow: [[115, 148, 68], [223, 207, 98]],
        bank: [[66, 93, 66], [189, 183, 70]],
        canopy: [[206, 109, 50], [184, 136, 46], [226, 155, 54]],
        pines: 0.36,
        grain: 0.59,
    },
    Biome {
        name: "Spruce Falls",
        meadow: [[73, 140, 87], [155, 205, 100]],
        bank: [[40, 85, 87], [119, 183, 102]],
        canopy: [[95, 150, 62], [108, 173, 97], [214, 138, 62]],
        pines: 0.90,
        grain: 0.17,
    },
    Biome {
        name: "Clover Hills",
        meadow: [[96, 158, 68], [179, 221, 103]],
        bank: [[49, 100, 69], [136, 185, 87]],
        canopy: [[148, 174, 68], [124, 167, 72], [217, 154, 136]],
        pines: 0.34,
        grain: 0.14,
    },
];

struct Column {
    point: [f32; 3],
    color: Rgb,
    rock: Option<Rgb>,
}

struct Reach {
    point: [f32; 3],
    width: f32,
    drop: f32,
}

pub(super) struct Landscape {
    biome: Biome,
    pub seed: u64,
    width: usize,
    height: usize,
    heights: Vec<u8>,
    groves: Vec<bool>,
    bank: Vec<Column>,
    trees: Vec<Growth>,
    water: Vec<Reach>,
}

const STEP: f32 = 0.25;
const FLOOR: f32 = -1.64;

impl Landscape {
    pub fn new(game: &Game) -> Self {
        let seed = game.seed() ^ 0x5a79_0ea2_83bd_f775;
        let mut rng = Rng::with_seed(seed);
        let biome = BIOMES[rng.usize(..BIOMES.len())];
        let relief = Relief::new(seed, game.width(), game.height());
        let mut land = Self {
            biome,
            seed,
            width: game.width(),
            height: game.height(),
            heights: relief.field(game.width(), game.height()),
            groves: vec![false; game.cells().len()],
            bank: vec![],
            trees: vec![],
            water: vec![],
        };
        land.grow_trees();
        land.river(&mut rng);
        land.hills(&mut rng, &relief);
        land
    }

    pub fn name(&self) -> &'static str {
        self.biome.name
    }

    pub fn elevation(&self, i: usize) -> u8 {
        self.heights[i]
    }

    pub fn turf(&self, [x, y, z]: [f32; 3], grain: f32) -> Rgb {
        let phase = (self.seed % 207) as f32;
        let warm = 0.16 + 0.23 * grain + 0.34 * z + 0.096 * (x * 0.94 + y * 0.68 + phase).cos();
        mix(
            self.biome.meadow[0],
            self.biome.meadow[1],
            (warm.clamp(0., 1.) * 100.) as i32,
        )
    }

    fn grow_trees(&mut self) {
        let mut rng = Rng::with_seed(self.seed ^ 0x3b88_5193);
        let mut locations: Vec<usize> = (0..self.groves.len()).collect();
        rng.shuffle(&mut locations);
        let mut remaining =
            (self.groves.len() as f32 * (0.115 + 0.057 * rng.f32())).round() as usize;
        for i in locations {
            let (x, y) = (i % self.width, i / self.width);
            let adjacent = (y.saturating_sub(1)..=(y + 1).min(self.height - 1)).any(|j| {
                (x.saturating_sub(1)..=(x + 1).min(self.width - 1)).any(|k| self.has_tree(k, j))
            });
            if adjacent && rng.f32() < 0.94 {
                continue;
            }
            self.groves[i] = true;
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
    }

    pub fn has_tree(&self, x: usize, y: usize) -> bool {
        self.groves[y * self.width + x]
    }

    pub fn tree(&self, rng: &mut Rng) -> Plant {
        if rng.f32() < self.biome.pines {
            Plant::Pine(rng.usize(0..3))
        } else {
            Plant::Oak(self.biome.canopy[rng.usize(..self.biome.canopy.len())])
        }
    }

    pub fn grain(&self, rng: &mut Rng) -> bool {
        rng.f32() < self.biome.grain
    }

    pub fn tall_grass(&self, x: f32, y: f32) -> bool {
        let offset = (self.seed % 121) as f32;
        (x * 1.55 + y * 0.72 + offset).cos() + (y * 1.77 - offset).sin() > 0.19
    }

    fn river(&mut self, rng: &mut Rng) {
        let side = rng.bool();
        let phase = rng.f32() * TAU;
        let period = 1.05 + rng.f32() * 0.64;
        let rows = self.height * 4 + 3;
        let mut level = 0.54;
        let mut bank = 2;
        let drops: Vec<_> = (0..4)
            .map(|i| (rows * (i * 2 + 1) / 8) + rng.usize(0..4))
            .collect();
        for row in 0..rows {
            let y = (row as f32 - 3.) * STEP;
            let next = (2. + 1.24 * (y * period + phase).sin() + 0.52 * (y * 2.44 + phase).cos())
                .round() as i32;
            bank = next.clamp(bank - 1, bank + 1).clamp(1, 3);
            let width = if (y * 0.91 + phase).cos() > 0.5 {
                0.75
            } else {
                0.5
            };
            let x = if side {
                self.width as f32 + bank as f32 * STEP
            } else {
                -(bank as f32) * STEP - width
            };
            let drop = if row == rows - 1 {
                level - FLOOR
            } else if drops.contains(&row) {
                0.14
            } else {
                0.
            };
            self.water.push(Reach {
                point: [x, y, level],
                width,
                drop,
            });
            level -= drop;
        }
    }

    fn hills(&mut self, rng: &mut Rng, relief: &Relief) {
        let w = self.width as f32;
        let phase = rng.f32() * TAU;
        for j in -7..(self.height as i32) * 4 {
            let y = j as f32 * STEP;
            let river = self.water.get((j + 3) as usize);
            for i in -7..(self.width as i32) * 4 + 7 {
                let x = i as f32 * STEP;
                let dx = x + 0.125;
                if y >= 0. && (0. ..w).contains(&x) {
                    continue;
                }
                if -y - STEP * 0.5 > relief.coast(dx) {
                    continue;
                }
                let mut reach =
                    0.93 + 0.23 * (y * 1.87 + phase).cos() + 0.19 * (y * 2.69 + dx + phase).sin();
                let mut stream_level = None;
                if let Some(r) = river {
                    let [left, _, z] = r.point;
                    let right = left + r.width;
                    if (left..right).contains(&x) {
                        continue;
                    }
                    let distance = (x - right).max(left - x - STEP);
                    if distance < 0.26 {
                        reach = 1.75;
                        stream_level = Some(z);
                    }
                }
                let dist = (-dx).max(dx - w);
                if dist > reach {
                    continue;
                }
                let cy = y + STEP * 0.5;
                let level = relief.bank(dx, cy, w);
                let z =
                    stream_level.map_or(level, |water| level.min(water + 0.29).max(water + 0.06));
                let steep = z - relief.bank(dx, cy + STEP, w) > 0.27;
                let rock = (steep && rng.f32() < 0.25)
                    || rng.f32() < if stream_level.is_some() { 0.23 } else { 0.054 };
                let bank = self.biome.bank;
                let green = mix(
                    bank[0],
                    bank[1],
                    ((z * 32. + 7. + rng.f32() * 19.) as i32).min(92),
                );
                let stone = rock.then(|| mix([80, 91, 108], [162, 172, 146], rng.i32(15..94)));
                let color = if stream_level.is_some() {
                    mix(green, [73, 136, 121], 27)
                } else {
                    green
                };
                self.bank.push(Column {
                    point: [x, y, z],
                    color,
                    rock: stone,
                });
                if stream_level.is_some() && rng.f32() < 0.41 {
                    continue;
                }
                let (cx, cy) = (x + 0.125, y + 0.125);
                let eligible = (cy < -0.36 || dist > 0.57)
                    && dist < 1.38
                    && !rock
                    && self
                        .trees
                        .iter()
                        .filter(|g| !matches!(g.kind, Plant::Grass(_)))
                        .all(|g| (g.point[0] - cx).powi(2) + (g.point[1] - cy).powi(2) > 0.53);
                let (kind, size) = if eligible && rng.f32() < 0.255 {
                    let kind = self.tree(rng);
                    (
                        kind,
                        (0.59 + rng.f32() * 0.49)
                            .min(if stream_level.is_some() { 0.57 } else { 1.08 })
                            .min((3.65 + cy * 0.87 - z * 0.485) / 1.20)
                            .min((1.87 - dist) / 0.77),
                    )
                } else if !rock && rng.f32() < 0.35 {
                    (Plant::Grass(self.grain(rng)), 0.29 + rng.f32() * 0.44)
                } else {
                    continue;
                };
                self.trees.push(Growth {
                    point: [cx, cy, z],
                    size,
                    kind,
                });
            }
        }
    }

    pub fn draw(&self, scene: &mut Scene) {
        let mut rng = Rng::with_seed(self.seed ^ 474_739);
        for &Column {
            point: [x, y, z],
            color,
            rock,
        } in &self.bank
        {
            let shaded = self.trees.iter().any(|tree| {
                if matches!(tree.kind, Plant::Grass(_)) {
                    return false;
                }
                let [tx, ty, tz] = tree.point;
                let dx = x + 0.125 - tx - 0.135;
                let dy = y + 0.125 - ty;
                z <= tz + 0.15 && dx * dx + dy * dy * 2. < (tree.size * 0.53).powi(2)
            });
            let color = if shaded { tint(color, -38) } else { color };
            let floor = -1.06 - rng.f32() * 0.225;
            cliff(scene, [x, y + STEP, z], STEP, floor, Some(color), &mut rng);
            patch(scene, [x, y, z], STEP, STEP, color);
            if let Some(stone) = rock {
                let diameter = 0.13 + rng.f32() * 0.174;
                let angle = rng.f32() * 0.85 - 0.425;
                let center = [x + 0.118, y + 0.115, z];
                shadow(
                    scene,
                    [x + 0.141, y + 0.136, z + 0.002],
                    0.144,
                    0.108,
                    color,
                    52,
                );
                cluster(
                    scene,
                    center,
                    [diameter, 0.86 * diameter, diameter * 0.55],
                    if shaded { tint(stone, -28) } else { stone },
                    angle,
                );
                if diameter < 0.229 {
                    cluster(
                        scene,
                        [x + 0.202, y + 0.183, z],
                        [0.114, 0.082, 0.065],
                        tint(stone, 26),
                        -angle,
                    );
                }
            } else if rng.f32() < 0.48 {
                patch(
                    scene,
                    [x + 0.034, y + 0.085, z + 0.002],
                    0.119,
                    0.052,
                    tint(color, 12),
                );
            }
        }
        for r in &self.water {
            let [x, y, z] = r.point;
            block(
                scene,
                [x, y, FLOOR],
                [r.width, STEP, z - FLOOR],
                [63, 176, 193],
            );
            let lanes = (r.width * 16.) as i32;
            for k in 0..lanes {
                let edge = k.min(lanes - k - 1);
                let color = match edge {
                    0 => [25, 110, 139],
                    1 => [33, 148, 166],
                    2 => [46, 171, 181],
                    _ => [66, 191, 195],
                };
                block(
                    scene,
                    [x + k as f32 / 16., y, z - r.drop - 0.005],
                    [0.0625, STEP + 0.003, r.drop + 0.01],
                    tint(color, rng.i32(-5..6)),
                );
            }
        }
    }

    pub fn animate(&self, scene: &mut Scene, t: f32) {
        for tree in &self.trees {
            tree.draw(scene, t);
        }
        let mut rng = Rng::with_seed(self.seed ^ 3743);
        let span = self.water.len() as f32;
        for n in 0..self.water.len() * 3 / 2 {
            let f = ((n as f32 + rng.f32()) * (2. / 3.) + t * (3.65 + 1.6 * rng.f32())) % span;
            let r = &self.water[f as usize];
            let [x, y, z] = r.point;
            let lane = 0.16 + rng.f32() * 0.68 + 0.055 * (1.21 * f + n as f32).sin();
            let next = &self.water[((f + 0.5) as usize).min(self.water.len() - 1)];
            let prev = &self.water[(f.max(0.5) - 0.5) as usize];
            let drift = |reach: &Reach| reach.point[0] + lane * reach.width;
            let glint = 0.063 + rng.f32() * 0.116;
            let center = drift(prev) + (drift(next) - drift(prev)) * (f + 0.5).fract();
            let left = (center - glint * 0.5).clamp(x, x + r.width - glint);
            let y = y + 0.207 * f.fract();
            let color = match n % 5 {
                0 => [22, 108, 147],
                1 | 2 => [195, 255, 239],
                _ => [119, 229, 224],
            };
            patch(scene, [left, y, z + 0.014], glint, 0.042, color);
            if n % 3 == 1 {
                patch(
                    scene,
                    [left + glint * 0.54, y + 0.04, z + 0.015],
                    glint * 0.36,
                    0.035,
                    color,
                );
            }
        }
        for r in self.water.iter().filter(|r| r.drop > 0.) {
            let [x, y, z] = r.point;
            let waterfall = r.drop > 0.3;
            let speed = if waterfall { 1.78 } else { 3.7 };
            patch(
                scene,
                [x, y + STEP - 0.037, z + 0.015],
                r.width,
                0.041,
                [177, 251, 241],
            );
            for i in 0..11 {
                let f = (rng.f32() + t * speed).fract();
                let dx = (i as f32 + 0.5) * r.width / 11.;
                let dz = r.drop * f * (0.28 + 0.72 * f);
                let streak = if waterfall && i % 3 == 0 {
                    [26, 107, 153]
                } else {
                    [154, 248, 246]
                };
                block(
                    scene,
                    [x + dx - 0.021, y + STEP + 0.009, z - dz],
                    [0.042, 0.035, (r.drop * (0.08 + f * 0.21)).min(dz) + 0.012],
                    streak,
                );
                let foam = 4. * f * (1. - f) * if waterfall { 0.21 } else { 0.072 };
                square(
                    scene,
                    [
                        x + dx + (dx - r.width * 0.5) * f * 0.35,
                        y + STEP + 0.06 * f,
                        z - r.drop + foam,
                    ],
                    0.09 - 0.04 * f,
                    0.043,
                    [203, 255, 243],
                );
            }
        }
    }
}

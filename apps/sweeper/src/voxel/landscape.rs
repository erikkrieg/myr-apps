use super::{
    foliage::{Growth, Plant},
    paint::{block, patch, square, tint},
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
    hill: Rgb,
    canopy: [Rgb; 2],
    pines: f32,
}

const BIOMES: [Biome; 4] = [
    Biome {
        name: "Fernwood",
        meadow: [[89, 152, 67], [182, 215, 83]],
        hill: [86, 144, 62],
        canopy: [[119, 164, 54], [213, 128, 48]],
        pines: 0.73,
    },
    Biome {
        name: "Honey Ridge",
        meadow: [[124, 151, 62], [220, 202, 92]],
        hill: [137, 151, 54],
        canopy: [[201, 91, 44], [229, 153, 49]],
        pines: 0.29,
    },
    Biome {
        name: "Spruce Falls",
        meadow: [[64, 137, 90], [152, 201, 104]],
        hill: [66, 129, 79],
        canopy: [[90, 156, 78], [224, 156, 66]],
        pines: 0.88,
    },
    Biome {
        name: "Clover Hills",
        meadow: [[88, 156, 71], [181, 219, 106]],
        hill: [109, 161, 74],
        canopy: [[123, 161, 65], [226, 144, 136]],
        pines: 0.32,
    },
];

struct Column {
    point: [f32; 3],
    color: Rgb,
    rock: bool,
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
        let mut land = Self {
            biome,
            seed,
            width: game.width(),
            height: game.height(),
            bank: vec![],
            trees: vec![],
            water: vec![],
        };
        land.river(&mut rng);
        land.hills(&mut rng);
        land
    }

    pub fn name(&self) -> &'static str {
        self.biome.name
    }

    pub fn turf(&self, x: f32, y: f32, grain: f32) -> Rgb {
        let phase = (self.seed % 207) as f32;
        let warm = 46.
            + 13. * (x * 0.74 + y * 0.86 + phase).sin()
            + 10. * (x * 1.46 - y * 0.52).cos()
            + grain * 13.;
        mix(self.biome.meadow[0], self.biome.meadow[1], warm as i32)
    }

    pub fn tree(&self, rng: &mut Rng) -> Plant {
        if rng.f32() < self.biome.pines {
            Plant::Pine
        } else {
            Plant::Oak(self.biome.canopy[usize::from(rng.f32() < 0.32)])
        }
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

    fn hills(&mut self, rng: &mut Rng) {
        let w = self.width as f32;
        let phase = rng.f32() * TAU;
        let count = self.width / 4 + 1;
        let peaks: Vec<_> = (0..count)
            .map(|i| {
                (
                    (i as f32 + 0.2 + 0.6 * rng.f32()) * w / count as f32,
                    0.71 + rng.f32() * 0.85,
                    0.83 + rng.f32() * 0.85,
                )
            })
            .collect();
        for j in -7..(self.height as i32) * 4 {
            let y = j as f32 * STEP;
            let river = self.water.get((j + 3) as usize);
            for i in -7..(self.width as i32) * 4 + 7 {
                let x = i as f32 * STEP;
                let dx = x + 0.125;
                if y >= 0. && (0. ..w).contains(&x) {
                    continue;
                }
                let ridge = peaks
                    .iter()
                    .map(|&(cx, h, spread)| h * (-((dx - cx) / spread).powi(2)).exp())
                    .fold(0., f32::max);
                let back = 0.74 + ridge * 0.61 + 0.18 * (dx * 3. + phase).sin();
                if -y > back.max(0.75) {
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
                let height = if y < 0. {
                    let u = ((-y - 0.14) / back).clamp(0., 1.);
                    ridge * u + 0.17 * u
                } else {
                    let t = (0.5 + 0.5 * (y * 1.18 + phase + dx).sin()).powi(2);
                    (0.11 + 0.55 * t) * (0.18 + dist * 0.94)
                };
                let z = if let Some(level) = stream_level {
                    level + 0.046 + (0.09 * rng.f32())
                } else {
                    ((height + rng.f32() * 0.13) / 0.16).round() * 0.16
                };
                let rock = rng.f32() < 0.08 + z * 0.055;
                let top = if rock {
                    [137, 139, 120]
                } else {
                    self.biome.hill
                };
                let color = tint(top, rng.i32(-13..13) + (z * 12.) as i32);
                self.bank.push(Column {
                    point: [x, y, z],
                    color,
                    rock,
                });
                if stream_level.is_some() && rng.f32() < 0.62 {
                    continue;
                }
                let (cx, cy) = (x + 0.125, y + 0.125);
                let eligible = (cy < -0.36 || dist > 0.57)
                    && dist < 1.38
                    && stream_level.is_none()
                    && !rock
                    && self
                        .trees
                        .iter()
                        .filter(|g| !matches!(g.kind, Plant::Grass(_)))
                        .all(|g| (g.point[0] - cx).powi(2) + (g.point[1] - cy).powi(2) > 0.59);
                let (kind, size) = if eligible && rng.f32() < 0.143 {
                    let kind = self.tree(rng);
                    (
                        kind,
                        (0.59 + rng.f32() * 0.39)
                            .min(0.61 + (cy + 1.5).max(0.) * 0.72)
                            .min((1.77 - dist) / 0.78),
                    )
                } else if !rock && rng.f32() < 0.35 {
                    (Plant::Grass(tint(color, 3)), 0.18 + rng.f32() * 0.37)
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
            let shadow = self.trees.iter().any(|tree| {
                if matches!(tree.kind, Plant::Grass(_)) {
                    return false;
                }
                let [tx, ty, tz] = tree.point;
                let dx = x + 0.125 - tx - 0.135;
                let dy = y + 0.125 - ty;
                z <= tz + 0.15 && dx * dx + dy * dy * 2. < (tree.size * 0.53).powi(2)
            });
            let color = if shadow { tint(color, -31) } else { color };
            block(
                scene,
                [x, y, FLOOR],
                [STEP, STEP, z - FLOOR],
                tint([119, 89, 62], rng.i32(-12..12)),
            );
            if y >= self.height as f32 - 0.51 {
                for k in 0..8 {
                    let base = if k < 5 { [83, 82, 93] } else { [140, 84, 51] };
                    block(
                        scene,
                        [x, y, FLOOR + k as f32 * 0.19],
                        [STEP, STEP + 0.001, 0.191],
                        tint(base, rng.i32(-17..13)),
                    );
                }
            }
            block(scene, [x, y, z - 0.19], [STEP, STEP, 0.19], color);
            if rock {
                square(
                    scene,
                    [x + 0.126, y + 0.126, z],
                    0.175,
                    0.063,
                    tint(color, 10),
                );
            } else if rng.f32() < 0.33 {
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
            for k in 0..(r.width * 8.) as i32 {
                let edge = k == 0 || k + 1 == (r.width * 8.) as i32;
                let color = if edge { [31, 119, 152] } else { [64, 188, 192] };
                block(
                    scene,
                    [x + k as f32 * 0.125, y, z - r.drop - 0.005],
                    [0.125, STEP + 0.003, r.drop + 0.01],
                    tint(color, rng.i32(-7..7)),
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

use super::{
    foliage::{Growth, Plant, cluster},
    paint::{cliff, patch, shadow, tint},
    relief::Relief,
    stream::{STEP, Stream},
};
use crate::graphics::mix;
use fastrand::Rng;
use myr::graphics::{Rgb, Scene};
use myrsweeper::Game;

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

pub(super) struct Landscape {
    biome: Biome,
    pub seed: u64,
    width: usize,
    height: usize,
    heights: Vec<u8>,
    groves: Vec<bool>,
    bank: Vec<Column>,
    trees: Vec<Growth>,
    pub stream: Stream,
}

impl Landscape {
    pub fn new(game: &Game) -> Self {
        let seed = game.seed() ^ 0x5a79_0ea2_83bd_f775;
        let mut rng = Rng::with_seed(seed);
        let biome = BIOMES[rng.usize(..BIOMES.len())];
        let relief = Relief::new(seed, game.width(), game.height());
        let stream = Stream::new(seed, game.width(), game.height());
        let mut land = Self {
            biome,
            seed,
            width: game.width(),
            height: game.height(),
            heights: relief.field(game.width(), game.height(), &stream.bed),
            groves: vec![false; game.cells().len()],
            bank: vec![],
            trees: vec![],
            stream,
        };
        land.grow_trees();
        land.hills(&mut rng, &relief);
        land
    }

    // Project the outer bank and each canopy's full wind envelope into
    // tile units. Motion must never make a fitted camera zoom in and out.
    pub fn margins(&self) -> [f32; 4] {
        let width = self.width as f32;
        let mut left: f32 = 1.62;
        let mut right: f32 = 1.62;
        let mut top: f32 = 1.5;
        let mut include = |[x, y, z]: [f32; 3], radius: f32, rise: f32| {
            left = left.max(radius - x);
            right = right.max(x + radius - width);
            top = top.max(super::projection::height_above_grid(y, z) + rise);
        };
        for column in &self.bank {
            let [x, y, z] = column.point;
            include([x + STEP * 0.5, y, z], 0.22, 0.2);
        }
        for plant in &self.trees {
            let (reach, rise) = match plant.kind {
                Plant::Pine(_) => (0.59, 1.19),
                Plant::Oak(_) => (0.82, 1.23),
                Plant::Grass(_) => (0.93, 0.71),
            };
            include(plant.point, plant.size * reach, plant.size * rise);
        }
        [left + 0.06, right + 0.06, top + 0.08, 1.48]
    }

    pub fn name(&self) -> &'static str {
        self.biome.name
    }

    pub fn elevation(&self, i: usize) -> u8 {
        self.heights[i]
    }

    pub fn turf(&self, [x, y, z]: [f32; 3], grain: f32) -> Rgb {
        let phase = (self.seed % 207) as f32;
        let warm = 0.13 + 0.21 * grain + 0.32 * z + 0.096 * (x * 0.94 + y * 0.68 + phase).cos();
        mix(
            self.biome.meadow[0],
            self.biome.meadow[1],
            (warm.clamp(0., 1.) * 100.) as i32,
        )
    }

    fn grow_trees(&mut self) {
        let mut rng = Rng::with_seed(self.seed ^ 0x3b88_5193);
        let mut sites: Vec<_> = (0..self.groves.len())
            .filter(|&i| self.stream.bed[i].is_none())
            .collect();
        rng.shuffle(&mut sites);
        let mut remaining = (sites.len() as f32 * (0.154 + 0.073 * rng.f32())).round() as usize;
        // Start a few independent stands, growing most trees from a neighbor
        // of the last stand. Keep some isolated trees along the clearings.
        for &start in &sites {
            if remaining == 0 {
                break;
            }
            if self.groves[start] {
                continue;
            }
            let count = if rng.f32() < 0.18 {
                1
            } else {
                rng.usize(4..=9)
            };
            let mut frontier = vec![start];
            for _ in 0..count.min(remaining) {
                if frontier.is_empty() {
                    break;
                }
                let i = frontier.swap_remove(rng.usize(..frontier.len()));
                self.groves[i] = true;
                remaining -= 1;
                let (x, y) = (i % self.width, i / self.width);
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let (u, v) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    if u >= self.width || v >= self.height {
                        continue;
                    }
                    let next = v * self.width + u;
                    if !self.groves[next]
                        && self.stream.bed[next].is_none()
                        && !frontier.contains(&next)
                    {
                        frontier.push(next);
                    }
                }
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

    fn hills(&mut self, rng: &mut Rng, relief: &Relief) {
        let w = self.width as f32;
        for j in -7..(self.height as i32) * 4 {
            let y = j as f32 * STEP;
            for i in -7..(self.width as i32) * 4 + 7 {
                let x = i as f32 * STEP;
                let dx = x + 0.125;
                if y >= 0. && (0. ..w).contains(&x) {
                    continue;
                }
                if -y - STEP * 0.5 > relief.coast(dx) {
                    continue;
                }
                let mut reach = relief.reach(dx, y, w);
                let mut stream_level = None;
                if let Some((distance, z)) = self.stream.shore(j, dx) {
                    if distance < 0. {
                        continue;
                    }
                    if distance < 0.29 {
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
                let (kind, size) =
                    if eligible && rng.f32() < if self.tall_grass(cx, cy) { 0.45 } else { 0.075 } {
                        let kind = self.tree(rng);
                        (
                            kind,
                            (0.59 + rng.f32() * 0.49)
                                .min(if stream_level.is_some() { 0.57 } else { 1.08 })
                                .min((3.77 + cy * 0.89 - z * 0.46) / 1.20)
                                .min((1.87 - dist) / 0.77),
                        )
                    } else if !rock && rng.f32() < 0.35 {
                        (Plant::Grass(self.grain(rng)), 0.29 + rng.f32() * 0.44)
                    } else {
                        continue;
                    };
                if size < 0.24 {
                    continue;
                }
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
    }

    pub fn animate(&self, scene: &mut Scene, t: f32) {
        for tree in &self.trees {
            tree.draw(scene, t);
        }
    }
}

use super::{
    paint::{block, patch, square, tint},
    relief,
    tiles::Tile,
};
use crate::views::Face;
use fastrand::Rng;
use myr::graphics::Scene;
use std::f32::consts::TAU;

pub(super) const STEP: f32 = 0.25;
const FLOOR: f32 = -1.64;
const START: i32 = -3;

struct Reach {
    point: [f32; 3],
    width: f32,
    drop: f32,
}

impl Reach {
    fn columns(&self, width: usize) -> std::ops::Range<usize> {
        let x = self.point[0];
        (x.floor() as usize).min(width)..(((x + self.width).ceil() as usize).min(width))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Course {
    Dry,
    Pond,
    Border,
    Inlet,
    Crossing,
}

pub(super) struct Stream {
    seed: u64,
    reaches: Vec<Reach>,
    pub bed: Vec<Option<u8>>,
    width: usize,
}

impl Stream {
    pub fn new(seed: u64, width: usize, height: usize) -> Self {
        let mut rng = Rng::with_seed(seed ^ 0x3104_65bc);
        let mut stream = Self {
            seed,
            reaches: vec![],
            bed: vec![None; width * height],
            width,
        };
        let course = match rng.usize(0..10) {
            0 | 1 => Course::Dry,
            2 => Course::Pond,
            3 => Course::Border,
            4 => Course::Inlet,
            _ => Course::Crossing,
        };
        if course == Course::Dry {
            return stream;
        }
        let pool = course == Course::Pond;
        let rows = if pool {
            rng.usize(height / 2..height - 1)
        } else {
            height
        };
        let end = rows as i32 * 4;
        let left = rng.bool();
        let phase = rng.f32() * TAU;
        let bend = 0.74 + rng.f32() * 0.79;
        let w = width as f32;
        let start = match course {
            Course::Border => -0.85,
            Course::Inlet => -0.28,
            _ => (0.14 + 0.53 * rng.f32()) * w,
        };
        let run = match course {
            Course::Border => 0.,
            Course::Inlet => 0.54 * height as f32,
            _ => (w * 0.84 - start).min(height as f32 * 0.46),
        };
        let source = rng.u8(4..=7);
        let descent = source - rng.u8(0..=1);
        let mut middle = start;
        for j in START..end {
            let y = j as f32 * STEP;
            let t = (j.max(0) as f32 / end as f32).clamp(0., 1.);
            let turn = (y * bend + phase).sin() + 0.32 * (y * 1.94 - phase).sin();
            let x = if course == Course::Border {
                -0.85 + turn * 0.26
            } else {
                start + run * t + turn * 0.86
            };
            // Overlap adjacent slices, including through tight turns.
            middle = ((x * 8.).round() / 8.)
                .clamp(middle - 0.25, middle + 0.25)
                .clamp(-1.125, w + 1.125);
            let span = if (y * 1.9 + phase).cos() > 0.11 {
                0.5
            } else {
                0.375
            };
            let breadth = if pool {
                [0.50, 1.0, 1.375, 1.375, 1.0, 0.625]
                    .get((end - 1 - j) as usize)
                    .copied()
                    .unwrap_or(span)
            } else if j >= end - 2 {
                span + 0.125
            } else {
                span
            };
            let x = ((middle - breadth / 2.) * 8.).round() / 8.;
            let x = if left { x } else { w - x - breadth };
            let x = if let Some(previous) = stream.reaches.last() {
                let from = previous.point[0];
                x.clamp(from - breadth + STEP, from + previous.width - STEP)
            } else {
                x
            };
            let row = j.max(0) as usize / 4;
            let slope = if pool { rows - 2 } else { rows - 1 };
            let level = source - (usize::from(descent) * row.min(slope) / slope) as u8;
            let z = f32::from(level) * relief::STEP
                + 0.014
                + if j < 0 { (-j) as f32 * 0.14 } else { 0. };
            let section = Reach {
                point: [x, y, z],
                width: breadth,
                drop: 0.,
            };
            if j >= 0 {
                for col in section.columns(width) {
                    stream.bed[row * width + col] = Some(level);
                }
            }
            if let Some(last) = stream.reaches.last_mut() {
                last.drop = last.point[2] - z;
            }
            stream.reaches.push(section);
        }
        if !pool && let Some(last) = stream.reaches.last_mut() {
            last.drop = last.point[2] - FLOOR;
        }
        stream
    }

    pub fn shore(&self, step: i32, x: f32) -> Option<(f32, f32)> {
        let section = self.reaches.get((step - START) as usize)?;
        let [left, _, z] = section.point;
        Some(((x - left - section.width).max(left - x), z))
    }

    pub fn crosses_center(&self, x: f32, y: f32) -> bool {
        (1..=2).any(|offset| {
            self.shore(y as i32 * 4 + offset, x + 0.5)
                .is_some_and(|(distance, _)| distance < 0.29)
        })
    }

    // Water drains into the first excavated cell. It must never span a crater.
    fn active(&self, tiles: &[Tile]) -> &[Reach] {
        let n = self
            .reaches
            .iter()
            .position(|r| {
                let row = r.point[1];
                row >= 0.
                    && r.columns(self.width)
                        .any(|col| tiles[row as usize * self.width + col].depth > 0)
            })
            .unwrap_or(self.reaches.len());
        &self.reaches[..n]
    }

    pub fn changed_course(&self, before: &[Tile], after: &[Tile]) -> bool {
        self.active(before).len() != self.active(after).len()
    }

    pub fn draw(&self, scene: &mut Scene, tiles: &[Tile]) {
        let flow = self.active(tiles);
        let mut rng = Rng::with_seed(self.seed ^ 318_749);
        for r in flow {
            let [x, y, z] = r.point;
            block(
                scene,
                [x, y, z - r.drop - 0.09],
                [r.width, STEP, r.drop + 0.09],
                [63, 176, 193],
            );
            if y >= 0. {
                for (left, sign) in [(x, -1.), (x + r.width, 1.)] {
                    let center = left + sign * 0.0625;
                    if center < 0. || center >= self.width as f32 {
                        continue;
                    }
                    let tile = tiles[y as usize * self.width + center as usize];
                    if !tile.channel || tile.depth > 0 {
                        continue;
                    }
                    let shore = tint([78, 132, 82], rng.i32(-9..10));
                    // Consume the same samples when a flag hides a stone so
                    // changing one cell cannot recolor the stream downstream.
                    let stone =
                        (rng.usize(0..3) == 0).then(|| tint([135, 160, 147], rng.i32(-22..22)));
                    if tile.face != Face::Covered {
                        continue;
                    }
                    patch(scene, [center - 0.0625, y, z - 0.006], 0.125, STEP, shore);
                    if let Some(color) = stone {
                        square(scene, [center, y + 0.081, z], 0.116, 0.055, color);
                        square(
                            scene,
                            [center + 0.034 * sign, y + 0.16, z],
                            0.074,
                            0.032,
                            tint(color, 25),
                        );
                    }
                }
            }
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

    pub fn animate(&self, scene: &mut Scene, tiles: &[Tile], t: f32) {
        let flow = self.active(tiles);
        let mut rng = Rng::with_seed(self.seed ^ 3743);
        let span = flow.len() as f32;
        for n in 0..flow.len() * 3 / 2 {
            let f = ((n as f32 + rng.f32()) * (2. / 3.) + t * (3.65 + 1.6 * rng.f32())) % span;
            let r = &flow[f as usize];
            let [x, y, z] = r.point;
            let lane = 0.16 + rng.f32() * 0.68 + 0.055 * (1.21 * f + n as f32).sin();
            let next = &flow[((f + 0.5) as usize).min(flow.len() - 1)];
            let prev = &flow[(f.max(0.5) - 0.5) as usize];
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
        for r in flow.iter().filter(|r| r.drop > 0.) {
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

#[cfg(test)]
mod tests {
    use crate::voxel::landscape::Landscape;
    use myrsweeper::{Difficulty, Game};

    #[test]
    fn seeded_channels_descend_continuously_and_only_spill_at_the_shore() {
        let mut dry = false;
        let mut pond = false;
        let mut spill = false;
        let mut edge = false;
        for difficulty in Difficulty::ALL {
            for seed in 0..128 {
                let game = Game::new(difficulty, seed);
                let land = Landscape::new(&game);
                let flow = &land.stream.reaches;
                let Some(last) = flow.last() else {
                    dry = true;
                    continue;
                };
                for pair in flow.windows(2) {
                    let [ax, ay, az] = pair[0].point;
                    let [bx, by, bz] = pair[1].point;
                    assert_eq!(by - ay, 0.25);
                    assert!(
                        ax + 0.25 <= bx + pair[1].width && bx + 0.25 <= ax + pair[0].width,
                        "stream gap on {seed}"
                    );
                    assert!(bz <= az);
                    assert_eq!(pair[0].drop, az - bz);
                }
                let mut touches_grid = false;
                for r in flow.iter().filter(|r| r.point[1] >= 0.) {
                    for x in r.columns(game.width()) {
                        let i = r.point[1] as usize * game.width() + x;
                        assert_eq!(land.stream.bed[i], Some(land.elevation(i)));
                        assert!(!land.has_tree(x, i / game.width()));
                        touches_grid = true;
                    }
                }
                let reaches_edge = last.point[1] + 0.25 == game.height() as f32;
                if reaches_edge {
                    assert!(last.drop > 1.5);
                    spill |= touches_grid;
                    edge |= !touches_grid;
                } else {
                    assert_eq!(last.drop, 0.);
                    pond |= touches_grid;
                }
            }
        }
        assert!(dry && pond && spill && edge);
    }

    #[test]
    fn the_live_channel_drains_at_a_blast_instead_of_bridging_it() {
        let game = Game::new(Difficulty::Beginner, 42);
        let mut island = crate::voxel::Island::default();
        let mut tiles = island.tiles(&game);
        let stream = &island.land.as_ref().unwrap().stream;
        assert!(tiles.iter().any(|t| t.channel));
        let i = tiles.iter().position(|t| t.channel).unwrap();
        let full = stream.active(&tiles).len();
        let initial = tiles.clone();
        tiles[i].depth = 1;
        assert!(stream.changed_course(&initial, &tiles));
        let cut = stream.active(&tiles).len();
        assert!(cut >= 3 && cut < full);
        tiles[i].depth = 0;
        assert_eq!(stream.active(&tiles).len(), full);
    }
}

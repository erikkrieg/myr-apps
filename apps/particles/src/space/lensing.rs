use super::{Vec3, cloud};
use fastrand::Rng;
use std::f32::consts::TAU;

const MAX_LENSES: usize = 6;

#[derive(Clone)]
pub struct Star {
    pub position: Vec3,
    pub spectrum: f32,
    pub magnitude: f32,
}

#[derive(Clone, Copy)]
pub struct Lens {
    pub center: Vec3,
    // Mass is measured in squared Einstein radii on a single lens plane.
    pub mass: f32,
}

impl Lens {
    pub fn shadow(self) -> f32 {
        0.27 * self.mass.sqrt()
    }
}

#[derive(Clone)]
pub struct Sky {
    pub stars: Vec<Star>,
    pub lenses: Vec<Lens>,
    pub phase: f32,
    pub time: u64,
    light: Option<Vec3>,
    selected: Option<usize>,
}

impl Sky {
    pub fn new(count: usize, seed: u64, pair: bool) -> Self {
        let mut rng = Rng::with_seed(seed);
        let phase = rng.f32() * TAU;
        let clusters: [Vec3; 12] = std::array::from_fn(|_| cloud(&mut rng) * 5.);
        let stars = (0..count)
            .map(|i| {
                let mut p = cloud(&mut rng);
                match i % 5 {
                    0 | 1 => p = p * 8.,
                    2 => p = clusters[i / 5 % clusters.len()] + p * rng.f32(),
                    _ => {
                        p.x *= 8.;
                        p.y = p.y * (0.36 + 1.3 * rng.f32())
                            + 0.26 * p.x
                            + (p.x + phase).sin() * 0.42;
                        p.z *= 0.95;
                    }
                }
                Star {
                    position: p,
                    spectrum: rng.f32(),
                    magnitude: 0.18 + 0.6 * rng.f32().powi(2) + 4. * rng.f32().powi(18),
                }
            })
            .collect();
        let lenses = if pair {
            vec![
                Lens {
                    center: Vec3::xy(-1.12, -0.32),
                    mass: 1.38,
                },
                Lens {
                    center: Vec3::xy(0.96, 0.3),
                    mass: 0.85,
                },
            ]
        } else {
            vec![Lens {
                center: Vec3::ZERO,
                mass: 1.58,
            }]
        };
        Self {
            stars,
            lenses,
            phase,
            time: 0,
            light: None,
            selected: None,
        }
    }

    pub fn source(&self) -> Vec3 {
        self.light.unwrap_or_else(|| {
            let t = self.time as f32 * 0.011;
            Vec3::xy(t.sin() * 1.62, (t * 2.).sin() * 0.39)
        })
    }

    pub fn set_source(&mut self, position: Vec3) {
        self.light = Some(position);
    }

    fn nearest(&self, at: Vec3) -> Option<usize> {
        self.lenses
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.center - at).norm2().total_cmp(&(b.center - at).norm2()))
            .map(|(i, _)| i)
    }

    fn hit(&self, at: Vec3) -> Option<usize> {
        self.nearest(at).filter(|&i| {
            let lens = self.lenses[i];
            (lens.center - at).length() < lens.shadow() + 0.24
        })
    }

    pub fn place(&mut self, at: Vec3) {
        self.selected = self.hit(at).or_else(|| {
            if self.lenses.len() == MAX_LENSES {
                self.lenses.remove(0);
            }
            self.lenses.push(Lens {
                center: at,
                mass: 0.72,
            });
            Some(self.lenses.len() - 1)
        });
    }

    pub fn drag(&mut self, at: Vec3) {
        if let Some(index) = self.selected {
            self.lenses[index].center = at;
        }
    }

    pub fn remove(&mut self, at: Vec3) {
        self.selected = None;
        if let Some(index) = self.hit(at) {
            self.lenses.remove(index);
        }
    }

    pub fn resize(&mut self, at: Vec3, grow: bool) {
        if let Some(index) = self.nearest(at) {
            let mass = &mut self.lenses[index].mass;
            *mass = (*mass * if grow { 1.22 } else { 1. / 1.22 }).clamp(0.12, 5.5);
        }
    }
}

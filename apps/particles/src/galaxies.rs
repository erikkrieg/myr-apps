use fastrand::Rng;
use std::{array, f32::consts::TAU};

type Vector = [f32; 3];
const MASS: [f32; 2] = [1., 0.8];
const DT: f32 = 0.032;
const SOFTENING: f32 = 0.16;
pub const REPLAY_AT: u64 = 560;

#[derive(Clone, Copy)]
struct Body {
    position: Vector,
    velocity: Vector,
}

fn add(a: Vector, b: Vector, scale: f32) -> Vector {
    array::from_fn(|i| a[i] + scale * b[i])
}

fn frequency_squared(r2: f32, mass: f32) -> f32 {
    let d2 = r2 + SOFTENING * SOFTENING;
    mass / (d2 * d2.sqrt())
}

impl Body {
    fn pull(&mut self, center: Vector, mass: f32, dt: f32) {
        let delta = add(center, self.position, -1.);
        let [x, y, z] = delta;
        self.velocity = add(
            self.velocity,
            delta,
            dt * frequency_squared(x * x + y * y + z * z, mass),
        );
    }

    fn drift(&mut self) {
        self.position = add(self.position, self.velocity, DT);
    }
}

pub struct Encounter {
    cores: [Body; 2],
    stars: Vec<Body>,
}

impl Encounter {
    pub fn new(count: usize, seed: u64, head_on: bool) -> Self {
        let mut rng = Rng::with_seed(seed);
        let distance = 3.9;
        let mass = MASS[0] + MASS[1];
        let closest = if head_on { 0.05 } else { 0.92 };
        let speed = (2. * mass * closest / (distance * (distance + closest))).sqrt();
        let cores = array::from_fn(|i| {
            let offset = if i == 0 {
                -MASS[1] / mass
            } else {
                MASS[0] / mass
            };
            Body {
                position: [distance * offset, 0., 0.],
                velocity: [0., speed * offset, 0.],
            }
        });
        let stars = (0..count)
            .map(|i| {
                let disc = i % 2;
                let core = cores[disc];
                let tilt = if disc == 0 { 0.41_f32 } else { -0.66 };
                let (s, c) = tilt.sin_cos();
                let r = 0.035 + 1.42 * rng.f32().powf(1.25);
                let phase = if rng.f32() < 0.62 {
                    (i % 4 / 2) as f32 * TAU / 2. + r * 3.6 + (rng.f32() + rng.f32() - 1.) * 1.45
                } else {
                    rng.f32() * TAU
                };
                let (y, x) = phase.sin_cos();
                let h = 0.12 * (rng.f32() + rng.f32() - 1.);
                let orbit = frequency_squared(r * r, MASS[disc]).sqrt() * r;
                Body {
                    position: add(
                        core.position,
                        [x * r, c * y * r - s * h, s * y * r + c * h],
                        1.,
                    ),
                    velocity: add(core.velocity, [-y, c * x, s * x], orbit),
                }
            })
            .collect();
        let mut encounter = Self { cores, stars };
        // Leapfrog integration keeps velocity half a step ahead of position.
        encounter.kick(DT * 0.5);
        encounter
    }

    pub fn centers(&self) -> [Vector; 2] {
        self.cores.map(|c| c.position)
    }

    pub fn positions(&self) -> impl ExactSizeIterator<Item = Vector> + '_ {
        self.stars.iter().map(|s| s.position)
    }

    fn kick(&mut self, dt: f32) {
        let [a, b] = self.centers();
        self.cores[0].pull(b, MASS[1], dt);
        self.cores[1].pull(a, MASS[0], dt);
        // Stars are tracers. Only the two massive cores source gravity.
        for star in &mut self.stars {
            star.pull(a, MASS[0], dt);
            star.pull(b, MASS[1], dt);
        }
    }

    pub fn step(&mut self) {
        for body in self.cores.iter_mut().chain(&mut self.stars) {
            body.drift();
        }
        self.kick(DT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cores_pass_then_separate_and_strip_stars_from_the_discs() {
        for head_on in [false, true] {
            let mut sim = Encounter::new(2000, 42, head_on);
            let mut close = false;
            let mut receded = false;
            let mut tails = false;
            for _ in 0..REPLAY_AT {
                sim.step();
                let [a, b] = sim.centers();
                let [x, y, _] = add(a, b, -1.);
                close |= x.hypot(y) < 1.1;
                receded |= close && x.hypot(y) > 3.;
                assert!((a[0] * MASS[0] + b[0] * MASS[1]).abs() < 0.001);
                for p in sim.positions() {
                    assert!(p.into_iter().all(f32::is_finite));
                    tails |= p[0].hypot(p[1]) > 4.;
                }
            }
            assert!(close && receded && tails);
        }
    }
}

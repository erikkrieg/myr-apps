use fastrand::Rng;
use std::{array, f32::consts::TAU};

type Vector = [f32; 3];
const MASS: [f32; 2] = [1., 0.8];
const TOTAL_MASS: f32 = MASS[0] + MASS[1];
const DT: f32 = 0.032;
const SOFTENING: f32 = 0.16;

#[derive(Clone)]
struct Body {
    position: Vector,
    velocity: Vector,
}

struct Disk {
    x: Vector,
    y: Vector,
    normal: Vector,
}

impl Disk {
    fn random(rng: &mut Rng) -> Self {
        // A uniform height on the unit sphere gives every spin direction equal weight.
        let z = 2. * rng.f32() - 1.;
        let radius = (1. - z * z).sqrt();
        let (sin, cos) = (TAU * rng.f32()).sin_cos();
        Self {
            x: [cos, sin, 0.],
            y: [-sin * z, cos * z, radius],
            normal: [sin * radius, -cos * radius, z],
        }
    }

    fn rotate(&self, [x, y, z]: Vector) -> Vector {
        array::from_fn(|i| x * self.x[i] + y * self.y[i] + z * self.normal[i])
    }
}

fn add(a: Vector, b: Vector, scale: f32) -> Vector {
    array::from_fn(|i| a[i] + scale * b[i])
}

// Use one relative orbit so rounding errors cannot move the center of mass.
fn barycentric(relative: Vector) -> [Vector; 2] {
    [-MASS[1] / TOTAL_MASS, MASS[0] / TOTAL_MASS].map(|scale| relative.map(|v| v * scale))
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

#[derive(Clone)]
pub struct Encounter {
    relative: Body,
    stars: Vec<Body>,
}

impl Encounter {
    pub fn new(count: usize, seed: u64, head_on: bool) -> Self {
        let mut rng = Rng::with_seed(seed);
        let distance = 3.9;
        let closest = if head_on { 0.05 } else { 0.92 };
        let speed = (2. * TOTAL_MASS * closest / (distance * (distance + closest))).sqrt();
        let relative = Body {
            position: [distance, 0., 0.],
            velocity: [0., speed, 0.],
        };
        let centers = barycentric(relative.position);
        let velocities = barycentric(relative.velocity);
        let disks = [Disk::random(&mut rng), Disk::random(&mut rng)];
        let stars = (0..count)
            .map(|i| {
                let index = i % 2;
                let disk = &disks[index];
                let r = 0.035 + 1.42 * rng.f32().powf(1.25);
                let phase = if rng.f32() < 0.62 {
                    (i % 4 / 2) as f32 * TAU / 2. + r * 3.6 + (rng.f32() + rng.f32() - 1.) * 1.45
                } else {
                    rng.f32() * TAU
                };
                let (y, x) = phase.sin_cos();
                let h = 0.12 * (rng.f32() + rng.f32() - 1.);
                let orbit = frequency_squared(r * r, MASS[index]).sqrt() * r;
                Body {
                    position: add(centers[index], disk.rotate([x * r, y * r, h]), 1.),
                    velocity: add(velocities[index], disk.rotate([-y, x, 0.]), orbit),
                }
            })
            .collect();
        let mut encounter = Self { relative, stars };
        // Leapfrog integration keeps velocity half a step ahead of position.
        encounter.kick(DT * 0.5);
        encounter
    }

    pub fn centers(&self) -> [Vector; 2] {
        barycentric(self.relative.position)
    }

    pub fn positions(&self) -> impl ExactSizeIterator<Item = Vector> + '_ {
        self.stars.iter().map(|s| s.position)
    }

    fn kick(&mut self, dt: f32) {
        let [a, b] = self.centers();
        self.relative.pull([0.; 3], TOTAL_MASS, dt);
        // Stars are tracers. Only the two massive cores source gravity.
        for star in &mut self.stars {
            star.pull(a, MASS[0], dt);
            star.pull(b, MASS[1], dt);
        }
    }

    pub fn step(&mut self) {
        self.relative.drift();
        for star in &mut self.stars {
            star.drift();
        }
        self.kick(DT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_changes_both_spin_axes_and_keeps_the_orbits_tangential() {
        let spins = |seed| {
            let mut sim = Encounter::new(512, seed, false);
            sim.kick(-DT * 0.5);
            let centers = sim.centers();
            let velocities = barycentric(sim.relative.velocity);
            let mut axes = [[0.; 3]; 2];
            for (i, star) in sim.stars.iter().enumerate() {
                let disk = i % 2;
                let [x, y, z] = add(star.position, centers[disk], -1.);
                let [u, v, w] = add(star.velocity, velocities[disk], -1.);
                assert!((x * u + y * v + z * w).abs() < 1e-5);
                let spin = [y * w - z * v, z * u - x * w, x * v - y * u];
                axes[disk] = add(axes[disk], spin, 1.);
            }
            axes.map(|[x, y, z]| {
                let length = x.hypot(y).hypot(z);
                [x, y, z].map(|v| v / length)
            })
        };
        let directions = (0..32).map(spins).collect::<Vec<_>>();
        assert!(directions.iter().any(|[a, b]| a[2] * b[2] < 0.));
        for disk in 0..2 {
            for axis in 0..3 {
                assert!(directions.iter().any(|pair| pair[disk][axis] < -0.5));
                assert!(directions.iter().any(|pair| pair[disk][axis] > 0.5));
            }
        }
    }

    #[test]
    fn flyby_stays_centered_over_many_passes() {
        let mut sim = Encounter::new(0, 42, false);
        for _ in 0..100_000 {
            sim.step();
            let [a, b] = sim.centers();
            let [x, y, _] = add(a, b, -1.);
            assert!((0.9..4.).contains(&x.hypot(y)));
            for i in 0..3 {
                assert!((a[i] * MASS[0] + b[i] * MASS[1]).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn cores_pass_then_separate_and_strip_stars_from_the_discs() {
        for head_on in [false, true] {
            let mut sim = Encounter::new(2000, 42, head_on);
            let mut close = false;
            let mut receded = false;
            let mut tails = false;
            for _ in 0..560 {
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

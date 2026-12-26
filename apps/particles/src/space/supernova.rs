use super::{Vec3, cloud};
use fastrand::Rng;

const LAUNCH: u64 = 24;
pub const STAR: f32 = 0.62;

#[derive(Clone)]
pub struct Ejecta {
    pub direction: Vec3,
    pub speed: f32,
    pub density: f32,
    pub outer: bool,
}

#[derive(Clone)]
pub struct Supernova {
    pub debris: Vec<Ejecta>,
    pub age: u64,
}

impl Supernova {
    pub fn new(count: usize, seed: u64, bipolar: bool) -> Self {
        let mut rng = Rng::with_seed(seed);
        let phase = cloud(&mut rng) * 9.;
        let axis = (Vec3::xy(0.9, -0.4) + cloud(&mut rng) * 0.45).unit();
        let mut debris = Vec::with_capacity(count);
        let polar = bipolar.then_some(axis);
        while debris.len() < count / 2 {
            let ray = cloud(&mut rng).unit();
            let outer = rng.f32() < 0.46;
            debris.push(ejecta(&mut rng, phase, polar, ray, outer, false));
        }
        // Thin folds in the ejecta, sampled in 3D so they stay together when orbiting.
        let samples = (count / 300).clamp(4, 400);
        while debris.len() < count {
            let center = cloud(&mut rng).unit();
            let along = cloud(&mut rng) * 0.58;
            let bend = cloud(&mut rng) * 0.29;
            let outer = rng.f32() < 0.58;
            for _ in 0..samples.min(count - debris.len()) {
                let t = 2. * rng.f32() - 1.;
                let spread = cloud(&mut rng) * (0.012 + 0.06 * t.powi(4));
                let ray = (center + along * t + bend * (t * t) + spread).unit();
                debris.push(ejecta(&mut rng, phase, polar, ray, outer, true));
            }
        }
        Self { debris, age: 0 }
    }

    pub fn step(&mut self) {
        self.age += 1;
    }

    pub fn ignition(&self) -> f32 {
        let t = (self.age.saturating_sub(LAUNCH) as f32 / 42.).min(1.);
        t * t * (3. - 2. * t)
    }

    pub fn radius(&self) -> f32 {
        let elapsed = self.age.saturating_sub(LAUNCH) as f32;
        // A decelerating shell in illustration units. Its folds expand together.
        STAR + 1.3 * ((1. + elapsed / 57.).sqrt() - 1.)
    }
}

fn ejecta(
    rng: &mut Rng,
    phase: Vec3,
    axis: Option<Vec3>,
    direction: Vec3,
    outer: bool,
    filament: bool,
) -> Ejecta {
    // Correlated launch speeds give neighboring rays the same filaments in every view.
    let Vec3 { x, y, z } = direction * 6. + phase;
    let folds = (x + 0.7 * (y - z).sin()).sin() * (y + 0.6 * z).cos();
    let knots = (3.3 * y + x + 2.8 * folds).cos() * (2.7 * z - 1.9 * x).sin();
    let edge = (4.8 * x - 2.3 * y + z + 4.1 * knots).sin();
    let polar = axis.map_or(1., |a| {
        let d = a.x * direction.x + a.y * direction.y + a.z * direction.z;
        0.68 + 0.86 * d.powi(2)
    });
    let layer = if outer {
        1.06
    } else {
        0.84 + 0.12 * (x - z).sin()
    };
    let scatter = (rng.f32() - 0.5)
        * if filament {
            0.018
        } else {
            0.13 + 0.48 * rng.f32().powi(6)
        };
    let speed = polar * (layer + 0.17 * folds + 0.065 * knots + 0.021 * edge + scatter);
    let ridge = 1. / (1. + (6. * (knots + 0.32 * folds)).powi(2));
    let density = (0.22 + 2.2 * ridge + 0.32 * edge.abs())
        * (0.82 + 0.64 * (z + x + 1.3 * folds).sin())
        * if filament { 1.5 } else { 0.49 };
    Ejecta {
        direction,
        speed,
        density,
        outer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_launch_expands_and_slows_without_repeating() {
        for bipolar in [false, true] {
            let mut sim = Supernova::new(8000, 15, bipolar);
            assert!(sim.debris.iter().all(|grain| {
                (grain.direction.norm2() - 1.).abs() < 0.001
                    && grain.speed > 0.
                    && grain.density > 0.
            }));
            let mut last_speed = f32::INFINITY;
            for _ in 0..1000 {
                let (radius, light) = (sim.radius(), sim.ignition());
                sim.step();
                assert!(sim.ignition() >= light && sim.ignition() - light < 0.04);
                if sim.age <= LAUNCH {
                    assert_eq!(sim.radius(), STAR);
                } else {
                    let speed = sim.radius() - radius;
                    assert!(speed > 0. && speed <= last_speed + 0.000002);
                    last_speed = speed;
                }
            }
            assert_eq!(sim.ignition(), 1.);
        }
    }
}

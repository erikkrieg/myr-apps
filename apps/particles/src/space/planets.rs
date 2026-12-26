use super::Vec3;
use fastrand::Rng;
use std::f32::consts::TAU;

const INNER: f32 = 0.76;
const OUTER: f32 = 4.64;

#[derive(Clone)]
pub struct Grain {
    pub p: Vec3,
    pub orbit: f32,
    pub density: f32,
    rotation: Vec3,
    encounter: f32,
}

#[derive(Clone)]
pub struct Planet {
    pub p: Vec3,
    pub orbit: f32,
    pub captured: usize,
    rotation: Vec3,
    age: u64,
}

#[derive(Clone)]
pub struct Nursery {
    pub dust: Vec<Grain>,
    pub planets: Vec<Planet>,
    pub budget: usize,
    pub age: u64,
}

fn rotation(radius: f32) -> Vec3 {
    Vec3::radial(0.074 / (radius * radius.sqrt()))
}

fn advance(p: &mut Vec3, turn: Vec3, orbit: f32, normalize: bool) {
    (p.x, p.y) = (p.x * turn.x - p.y * turn.y, p.x * turn.y + p.y * turn.x);
    if normalize {
        let ratio = orbit / Vec3::xy(p.x, p.y).length();
        p.x *= ratio;
        p.y *= ratio;
    }
}

impl Planet {
    fn new(p: Vec3) -> Self {
        let orbit = p.length();
        Self {
            p,
            orbit,
            rotation: rotation(orbit),
            captured: 0,
            age: 0,
        }
    }

    pub fn radius(&self, budget: usize) -> f32 {
        // Exaggerated for visibility. The volume gained tracks the collected mass.
        (0.00022 + 0.143 * self.captured as f32 / budget as f32).cbrt()
    }

    fn collects(&self, grain: &Grain) -> bool {
        // Average encounters over many orbits so the gap can open within a short run.
        let width = 0.19 + 0.037 * self.orbit;
        let offset = (grain.orbit - self.orbit).abs();
        if offset >= width {
            return false;
        }
        let crossing = 196. * (offset / width).powi(2);
        self.age as f32 >= crossing + grain.encounter || (grain.p - self.p).norm2() < 0.11 * 0.11
    }
}

impl Nursery {
    pub fn new(count: usize, seed: u64, single: bool) -> Self {
        let mut rng = Rng::with_seed(seed);
        let phase = rng.f32() * TAU;
        let dust = (0..count)
            .map(|_| {
                let orbit = INNER + (OUTER - INNER) * rng.f32().powf(0.76);
                let angle = rng.f32() * TAU;
                let mut p = Vec3::radial(angle) * orbit;
                p.z = (rng.f32() + rng.f32() - 1.) * (0.049 + 0.021 * orbit);
                let spiral = (angle * 2. + orbit * 3.6 + phase).cos();
                let lane = (orbit * 11. + angle.sin() * 0.9).sin();
                let density = (1.16 + 0.63 * spiral + 0.27 * lane) * (0.46 + rng.f32().powi(3));
                let encounter = 144. * rng.f32();
                Grain {
                    p,
                    orbit,
                    rotation: rotation(orbit),
                    density,
                    encounter,
                }
            })
            .collect();
        let mut planets = vec![Planet::new(Vec3::radial(phase + 2.) * 2.64)];
        if !single {
            planets.push(Planet::new(Vec3::radial(phase + 4.1) * 1.39));
            planets.push(Planet::new(Vec3::radial(phase) * 3.89));
        }
        Self {
            dust,
            planets,
            budget: count,
            age: 0,
        }
    }

    pub fn plant(&mut self, at: Vec3) {
        let radius = at.length();
        if (INNER..=OUTER).contains(&radius)
            && self
                .planets
                .iter()
                .all(|p| (p.orbit - radius).abs() >= 0.45)
        {
            self.planets.push(Planet::new(at));
        }
    }

    pub fn step(&mut self) {
        self.age += 1;
        // Limit rounding drift over long interactive runs.
        let normalize = self.age.is_multiple_of(512);
        for planet in &mut self.planets {
            planet.age += 1;
            advance(&mut planet.p, planet.rotation, planet.orbit, normalize);
        }
        self.dust.retain_mut(|grain| {
            advance(&mut grain.p, grain.rotation, grain.orbit, normalize);
            if let Some(planet) = self.planets.iter_mut().find(|p| p.collects(grain)) {
                planet.captured += 1;
                return false;
            }
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grains_feed_their_own_lane_once_and_clear_a_gap() {
        let mut sim = Nursery::new(6000, 7, true);
        let planet = &sim.planets[0];
        let original = (planet.radius(sim.budget), planet.p);
        let nearby = |s: &Nursery| {
            s.dust
                .iter()
                .filter(|grain| (grain.orbit - s.planets[0].orbit).abs() < 0.22)
                .count()
        };
        assert!(nearby(&sim) > 300);
        sim.plant(Vec3::ZERO);
        sim.plant(Vec3::xy(-2.6, 0.));
        sim.plant(Vec3::xy(3.8, 0.));
        assert_eq!(sim.planets.len(), 2);
        for _ in 0..540 {
            sim.step();
            let collected: usize = sim.planets.iter().map(|p| p.captured).sum();
            assert_eq!(sim.dust.len() + collected, sim.budget);
        }
        assert_eq!(nearby(&sim), 0);
        assert!(
            sim.planets
                .iter()
                .all(|p| p.radius(sim.budget) > original.0 * 3.)
        );
        assert_ne!(sim.planets[0].p, original.1);
        assert!(
            sim.planets
                .iter()
                .all(|p| (p.orbit - p.p.length()).abs() < 0.001)
        );
        for grain in &sim.dust {
            assert!((grain.orbit - Vec3::xy(grain.p.x, grain.p.y).length()).abs() < 0.001);
        }
    }
}

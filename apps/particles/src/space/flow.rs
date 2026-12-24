use super::{Body, Vec3, cloud, stir};
use fastrand::Rng;
use std::f32::consts::TAU;

const MASS: f32 = 6.4;
const DT: f32 = 0.043;
const INSPIRAL: u32 = 215;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinaryOrbit {
    pub ratio: u8,
    pub separation: u8,
}

impl BinaryOrbit {
    pub fn distance(self) -> f32 {
        self.separation as f32 / 10.
    }
}

#[derive(Clone, Copy)]
pub struct Hole {
    pub body: Body,
    pub mass: f32,
    pub shadow: f32,
}

const SINGLE: Hole = Hole {
    body: Body {
        p: Vec3::ZERO,
        v: Vec3::ZERO,
    },
    mass: MASS,
    shadow: 0.72,
};

#[derive(Clone)]
struct Pair {
    initial: BinaryOrbit,
    angle: f32,
    remaining: Option<u32>,
}

impl Pair {
    fn separation(&self) -> f32 {
        let target = self.initial.distance();
        match self.remaining {
            None => target,
            Some(n) => 0.46 + (target - 0.46) * (n as f32 / INSPIRAL as f32).sqrt(),
        }
    }

    fn omega(&self) -> f32 {
        (MASS / self.separation().powi(3)).sqrt()
    }

    fn holes(&self) -> [Hole; 2] {
        let minor = 1. / (self.initial.ratio as f32 + 1.);
        let axis = Vec3::radial(self.angle) * self.separation();
        [-minor, 1. - minor].map(|distance| {
            let p = axis * distance;
            let fraction = 1. - distance.abs();
            Hole {
                body: Body {
                    p,
                    v: p.tangent() * self.omega(),
                },
                mass: MASS * fraction,
                shadow: 0.33 * fraction.sqrt(),
            }
        })
    }
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub body: Body,
    pub heat: f32,
    pub cluster: bool,
}

impl Particle {
    fn new(rng: &mut Rng, holes: &[Hole]) -> Self {
        let mut center = SINGLE;
        let (inner, outer, arms) = if holes.len() == 1 {
            (0.9, 4.2, 4.)
        } else {
            let separation = (holes[1].body.p - holes[0].body.p).length();
            if rng.f32() < 0.52 && separation > 0.85 {
                center = holes[usize::from(rng.f32() * MASS > holes[0].mass)];
                let roche = separation * 0.42 * (2. * center.mass / MASS).cbrt();
                (1.19 * center.shadow, roche, 2.)
            } else {
                (separation * 1.2, 5.28, 3.)
            }
        };
        let f = rng.f32();
        let r = inner + (outer - inner) * (f + 0.012 * (TAU * 11. * f).sin());
        let angle = if rng.bool() {
            TAU * (rng.f32() * arms).floor() / arms + 4.6 * f + (rng.f32() - rng.f32()) * 0.95
        } else {
            rng.f32() * TAU
        };
        let radial = Vec3::radial(angle);
        let mut p = radial * r;
        p.z = r * (rng.f32() - rng.f32()) * 0.09;
        let speed = (center.mass / r).sqrt();
        let mut v = (radial.tangent() * (0.94 + rng.f32() * 0.1) - radial * 0.036) * speed;
        v.z = (rng.f32() - rng.f32()) * speed * 0.075;
        Self {
            body: Body {
                p: center.body.p + p,
                v: center.body.v + v,
            },
            heat: 0.,
            cluster: false,
        }
    }

    fn drift(&mut self, holes: &[Hole], dt: f32) -> bool {
        for hole in holes {
            if (self.body.p - hole.body.p).norm2() < hole.shadow.powi(2) {
                return false;
            }
            self.body.pull(hole.body.p, hole.mass, dt);
        }
        if !self.cluster {
            // A weak drag removes angular momentum and damps motion across the disk.
            self.body.v = self.body.v * (1. - 0.012 * dt);
            self.body.v.z *= 1. - 0.16 * dt;
        }
        self.body.p += self.body.v * dt;
        self.heat *= 1. - 0.28 * dt;
        self.body.p.norm2() < 81.
    }
}

#[derive(Clone)]
pub struct Flow {
    pub particles: Vec<Particle>,
    pub holes: Vec<Hole>,
    pub donor: Option<Body>,
    pub since_merger: Option<u64>,
    pair: Option<Pair>,
    rng: Rng,
    cursor: usize,
}

impl Flow {
    pub fn new(count: usize, seed: u64, binary: Option<BinaryOrbit>) -> Self {
        let mut rng = Rng::with_seed(seed);
        let pair = binary.map(|initial| Pair {
            initial,
            angle: rng.f32() * TAU,
            remaining: None,
        });
        let holes = match &pair {
            Some(pair) => pair.holes().to_vec(),
            None => vec![SINGLE],
        };
        let particles = (0..count)
            .map(|_| Particle::new(&mut rng, &holes))
            .collect();
        Self {
            particles,
            holes,
            donor: None,
            since_merger: None,
            pair,
            rng,
            cursor: 0,
        }
    }

    pub fn binary_scene(&self) -> bool {
        self.pair.is_some() || self.since_merger.is_some()
    }

    pub fn merging(&self) -> bool {
        self.pair
            .as_ref()
            .is_some_and(|pair| pair.remaining.is_some())
    }

    pub fn merge(&mut self) {
        if let Some(pair) = &mut self.pair {
            pair.remaining.get_or_insert(INSPIRAL);
        }
    }

    pub fn change_orbit(&mut self, orbit: BinaryOrbit) {
        let pair = self.pair.get_or_insert(Pair {
            initial: orbit,
            angle: 0.,
            remaining: None,
        });
        pair.initial = orbit;
        self.since_merger = None;
        let next = pair.holes();
        if self.holes.len() == 2 {
            let bound = 0.4 * (self.holes[0].body.p - self.holes[1].body.p).length();
            for particle in &mut self.particles {
                for (before, after) in self.holes.iter().zip(next) {
                    if (particle.body.p - before.body.p).norm2() < bound * bound {
                        particle.body.p += after.body.p - before.body.p;
                        particle.body.v += after.body.v - before.body.v;
                        break;
                    }
                }
            }
        }
        self.holes.clear();
        self.holes.extend(next);
    }

    pub fn companion(&mut self, at: Vec3) {
        let r = at.length().clamp(1.45, 4.45);
        self.donor = Some(Body {
            p: at.unit() * r,
            v: at.unit().tangent() * (MASS / r).sqrt(),
        });
    }

    fn seed(&mut self, source: Body, size: f32, n: usize, cluster: bool) {
        for _ in 0..n {
            let offset = cloud(&mut self.rng) * size;
            self.particles[self.cursor] = Particle {
                body: Body {
                    p: source.p + offset,
                    v: source.v + cloud(&mut self.rng) * (0.95 * size),
                },
                heat: 1.,
                cluster,
            };
            self.cursor = (self.cursor + 1) % self.particles.len();
        }
    }

    pub fn inject(&mut self, at: Vec3, cluster: bool) {
        let p = at.limit(7.5);
        let dir = p.unit();
        let v = (dir.tangent() * 0.81 - dir * 0.35) * (MASS / p.length().max(0.5)).sqrt();
        self.seed(Body { p, v }, 0.26, self.particles.len() / 12, cluster);
    }

    pub fn disturb(&mut self, at: Vec3, sweep: Vec3) {
        for particle in &mut self.particles {
            let velocity = particle.body.v;
            stir(&mut particle.body, at, sweep);
            if particle.body.v != velocity {
                particle.heat = 1.;
            }
        }
    }

    fn feed(&mut self) {
        if let Some(star) = &mut self.donor {
            let radius = star.p.length();
            let angle = star.p.y.atan2(star.p.x) + DT * (MASS / radius.powi(3)).sqrt();
            let dir = Vec3::radial(angle);
            star.p = dir * radius;
            star.v = dir.tangent() * (MASS / radius).sqrt();
            let gas = Body {
                p: star.p * 0.97,
                v: star.v * 0.72 - dir * 0.68,
            };
            self.seed(gas, 0.065, (self.particles.len() / 740).max(1), false);
        }
    }

    pub fn step(&mut self) {
        self.feed();
        if let Some(age) = &mut self.since_merger {
            *age += 1;
        }
        if let Some(pair) = &mut self.pair
            && let Some(n) = &mut pair.remaining
        {
            *n -= 1;
            if *n == 0 {
                self.pair = None;
                self.holes.clear();
                self.holes.push(SINGLE);
                self.since_merger = Some(0);
            }
        }
        let substeps = if self.pair.is_some() { 3 } else { 2 };
        let dt = DT / substeps as f32;
        for _ in 0..substeps {
            if let Some(pair) = &mut self.pair {
                pair.angle = (pair.angle + pair.omega() * dt) % TAU;
                self.holes.copy_from_slice(&pair.holes());
            }
            for particle in &mut self.particles {
                if !particle.drift(&self.holes, dt) {
                    *particle = Particle::new(&mut self.rng, &self.holes);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_keeps_its_barycenter_and_coalesces_without_restarting() {
        let mut flow = Flow::new(
            381,
            u64::MAX,
            Some(BinaryOrbit {
                ratio: 1,
                separation: 24,
            }),
        );
        flow.change_orbit(BinaryOrbit {
            ratio: 8,
            separation: 36,
        });
        for _ in 0..350 {
            flow.step();
            let [a, b] = [flow.holes[0], flow.holes[1]];
            assert!((a.body.p * a.mass + b.body.p * b.mass).length() < 1e-5);
            assert!(((a.body.p - b.body.p).length() - 3.6).abs() < 1e-5);
            assert!((a.mass / b.mass - 8.).abs() < 1e-5);
        }
        flow.merge();
        let mut last = 4.;
        for _ in 1..INSPIRAL {
            flow.step();
            let distance = (flow.holes[0].body.p - flow.holes[1].body.p).length();
            assert!(distance < last);
            last = distance;
            flow.merge();
        }
        flow.step();
        assert_eq!(flow.since_merger, Some(0));
        for _ in 0..800 {
            flow.step();
        }
        assert_eq!(flow.since_merger, Some(800));
        assert_eq!(flow.holes.len(), 1);
        assert_eq!(flow.holes[0].mass, MASS);
        assert!(flow.particles.iter().all(|p| p.body.p.norm2().is_finite()));
        assert_eq!(flow.particles.len(), 381);
    }

    #[test]
    fn a_donor_star_feeds_the_disk_continuously() {
        let mut disk = Flow::new(500, 7, None);
        disk.companion(Vec3::xy(3., 0.));
        for _ in 0..500 {
            disk.step();
        }
        let donor = disk.donor.unwrap().p;
        assert!((donor.length() - 3.).abs() < 1e-3);
        assert!(
            disk.particles
                .iter()
                .any(|p| p.heat > 0.9 && (p.body.p - donor).length() < 0.25)
        );
        assert!(
            disk.particles
                .iter()
                .any(|p| p.heat > 0.25 && p.body.p.length() < 2.)
        );
    }
}

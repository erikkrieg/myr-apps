use super::{Body, Vec3, cloud, stir};
use fastrand::Rng;
use std::f32::consts::TAU;

pub const SHADOW: f32 = 0.31;
pub const STAR_RADIUS: f32 = 0.3;
const TIDAL_RADIUS: f32 = 1.72;
const MASS: f32 = 3.6;
const DT: f32 = 0.032;
const STREAMS: usize = 8;

pub struct Stream {
    pub particles: Vec<Body>,
    pub star: Option<Body>,
    pub color: usize,
}

impl Stream {
    fn launch(&mut self, rng: &mut Rng, at: Vec3, aim: Vec3, color: usize) {
        let radius = at.length().max(SHADOW + 0.06);
        let radial = at.unit();
        let velocity = if aim.norm2() < 0.0001 {
            // Start just below escape speed, on a grazing orbit with a spread in binding energy.
            let target = (0.52 + 0.38 * rng.f32()).min(radius * 0.8);
            let tangent = (2. * MASS * target).sqrt() / radius;
            let inward = (2. * MASS / radius - tangent * tangent - 0.13)
                .max(0.)
                .sqrt();
            radial.tangent() * tangent - radial * inward
        } else {
            (aim * 0.83).limit(4.5)
        };
        let center = Body {
            p: radial * radius,
            v: velocity,
        };
        self.star = Some(center);
        self.color = color;
        for grain in &mut self.particles {
            let mut offset = cloud(rng);
            offset.z = 0.;
            offset = offset * (STAR_RADIUS * rng.f32().sqrt());
            grain.p = center.p + offset;
            grain.v = center.v + offset.tangent() * 0.32;
        }
    }

    fn advance(&mut self, rng: &mut Rng) {
        // Treat self-gravity as a rigid core until the star reaches the disruption radius.
        if let Some(center) = &mut self.star {
            if center.p.norm2() > TIDAL_RADIUS * TIDAL_RADIUS && center.p.norm2() < 81. {
                let old = *center;
                orbit(center);
                for grain in &mut self.particles {
                    grain.p += center.p - old.p;
                    grain.v += center.v - old.v;
                }
                return;
            }
            self.star = None;
        }
        for grain in &mut self.particles {
            let r2 = grain.p.norm2();
            if !(SHADOW * SHADOW..81.).contains(&r2) {
                // Replace captured and escaped samples in the diffuse inner disk.
                let radial = Vec3::radial(TAU * rng.f32());
                let r = 0.52 + 0.85 * rng.f32().powi(2);
                grain.p = radial * r;
                grain.v = radial.tangent() * (MASS / r).sqrt();
            } else if r2 < 1.9 {
                // Damp radial motion smoothly near periapsis, leaving escaping debris ballistic.
                let radial = (grain.v.x * grain.p.x + grain.v.y * grain.p.y) / r2;
                let binding = (2. - grain.v.norm2() * r2.sqrt() / MASS).clamp(0., 0.4);
                grain.v += grain.p * (-0.055 * binding * (1.9 - r2) * radial);
            }
            orbit(grain);
        }
    }
}

fn orbit(body: &mut Body) {
    body.pull(Vec3::ZERO, MASS, 0.5 * DT);
    body.p += body.v * DT;
    body.pull(Vec3::ZERO, MASS, 0.5 * DT);
}

pub struct Disruption {
    pub streams: Vec<Stream>,
    rng: Rng,
    next: usize,
    shower: bool,
}

impl Disruption {
    pub fn new(count: usize, seed: u64, shower: bool) -> Self {
        let mut sim = Self {
            streams: (0..STREAMS)
                .map(|i| Stream {
                    particles: vec![
                        Body::default();
                        count / STREAMS + usize::from(i < count % STREAMS)
                    ],
                    star: None,
                    color: 0,
                })
                .collect(),
            rng: Rng::with_seed(seed),
            next: 0,
            shower,
        };
        for stream in &mut sim.streams {
            stream.advance(&mut sim.rng);
        }
        if shower {
            for (position, age) in [(Vec3::xy(3.3, 0.65), 109), (Vec3::xy(-2.7, 0.9), 67)] {
                let i = sim.next;
                sim.launch(position, Vec3::ZERO);
                for _ in 0..age {
                    sim.streams[i].advance(&mut sim.rng);
                }
            }
        }
        sim.launch(Vec3::xy(-3.45, -1.45), Vec3::ZERO);
        sim
    }

    pub fn launch(&mut self, at: Vec3, aim: Vec3) {
        let stream = &mut self.streams[self.next % STREAMS];
        stream.launch(&mut self.rng, at.limit(8.), aim, 1 + self.next % 6);
        self.next += 1;
    }

    pub fn disturb(&mut self, at: Vec3, sweep: Vec3) {
        for stream in &mut self.streams {
            if stream.star.is_some_and(|star| (star.p - at).norm2() < 1.) {
                stream.star = None;
            }
            for grain in &mut stream.particles {
                stir(grain, at, sweep);
            }
        }
    }

    pub fn step(&mut self, step: u64) {
        if self.shower && step.is_multiple_of(96) {
            let side = if self.rng.bool() { 1. } else { -1. };
            let at = Vec3::xy(side * (2.8 + self.rng.f32()), 3.8 * (self.rng.f32() - 0.5));
            self.launch(at, Vec3::ZERO);
        }
        for stream in &mut self.streams {
            stream.advance(&mut self.rng);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grazing_pass_releases_a_stream_with_bound_and_unbound_debris() {
        let mut sim = Disruption::new(4097, 42, false);
        assert!(sim.streams[0].star.is_some());
        for step in 1..=145 {
            sim.step(step);
        }
        let stream = &sim.streams[0];
        assert!(stream.star.is_none());
        let radii = stream.particles.iter().map(|grain| grain.p.length());
        assert!(radii.clone().fold(0., f32::max) - radii.fold(f32::INFINITY, f32::min) > 2.);
        let escaping = stream
            .particles
            .iter()
            .filter(|grain| grain.v.norm2() * grain.p.length() > 2. * MASS)
            .count();
        assert!(
            (1..stream.particles.len()).contains(&escaping),
            "{escaping}"
        );
        for _ in 0..20 {
            sim.launch(Vec3::ZERO, Vec3::xy(0., 10.));
            sim.step(1);
        }
        assert_eq!(
            sim.streams.iter().map(|s| s.particles.len()).sum::<usize>(),
            4097
        );
        assert!(
            sim.streams
                .iter()
                .all(|s| s.particles.iter().all(|p| p.v.norm2().is_finite()))
        );
    }
}

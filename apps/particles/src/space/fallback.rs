mod orbit;

use super::{Body, Vec3};
use fastrand::Rng;
use orbit::{DAY, Orbit};

const DAYS_PER_STEP: f64 = 0.5;
const APPROACH_DAYS: f64 = 10.;
// Both radii use the tidal radius of a solar star at a million solar masses.
const STAR_RADIUS: f32 = 0.01;
const CAPTURE: f64 = 0.042;
const MAX_STREAMS: usize = 8;
const BRUSH: f32 = 7.;

struct Parcel {
    orbit: Orbit,
    position: Vec3,
    weight: f32,
    loss: f32,
    scatter: f32,
}

impl Parcel {
    fn advance(&mut self, dt: f64) -> bool {
        if self.orbit.pericenter() < CAPTURE
            && self.orbit.until_pericenter().is_some_and(|time| time <= dt)
        {
            return false;
        }
        self.orbit.advance(dt);
        if self.loss > 0.
            && let Some(elapsed) = self.orbit.since_return()
        {
            // Approximate shocks once, on the first return. Deflect part of
            // the remaining velocity radially without adding kinetic energy.
            let mut body = self.orbit.closest();
            let speed = body.v.length() * (1. - self.loss).sqrt();
            let (s, c) = self.scatter.sin_cos();
            body.v = (body.v.unit() * c + body.p.unit() * s) * speed;
            self.orbit = Orbit::new(body);
            self.orbit.advance(elapsed);
            self.loss = 0.;
        }
        self.position = self.orbit.state().p;
        self.orbit.bound() || self.position.norm2() < 2_000. * 2_000.
    }
}

struct Stream {
    incoming: Option<Orbit>,
    days_until_release: Option<f64>,
    gas: Vec<Parcel>,
    samples: usize,
    rng: Rng,
}

impl Stream {
    fn release(&mut self) {
        let Some(star) = self.incoming.take() else {
            return;
        };
        let body = star.state();
        let radial = body.p.unit();
        let velocity = body.v.unit();
        let speed = body.v.length();
        let sample_mass = 1. / self.samples as f32;
        self.gas.reserve(self.samples);
        for i in 0..self.samples {
            // A low-discrepancy sequence keeps the full star sampled even
            // when a new launch takes some of this stream's particle slots.
            let x = (2. * ((i as f64 + 0.5) * 0.618033988749895).fract() - 1.) as f32;
            let chord = (1. - x * x).sqrt();
            let y = (2. * self.rng.f32() - 1.) * chord;
            let position = body.p + (radial * x - radial.tangent() * y) * STAR_RADIUS;
            let weight = chord * (1. - x * x - y * y).max(0.).sqrt();

            // Give the dilute outer layers a wider range of directions
            // than the dense center, keeping the original escape speed.
            let spread = 0.4 + 0.9 * self.rng.f32();
            let deflection = (0.041 * y.powi(3) * spread - 0.0065 * y) / 2_f32.sqrt();
            let (sin, cos) = deflection.sin_cos();
            let v = (velocity * cos + velocity.tangent() * sin) * speed;
            let scatter = self.rng.f32() + self.rng.f32() + self.rng.f32() - 1.5;
            self.gas.push(Parcel {
                orbit: Orbit::new(Body { p: position, v }),
                position,
                weight: weight * sample_mass,
                loss: 0.001 + 0.054 * self.rng.f32().powf(1.55),
                scatter: scatter * 0.073,
            });
        }
    }

    fn resize(&mut self, samples: usize) {
        self.samples = samples;
        if self.gas.len() <= samples {
            return;
        }

        // Launching another star changes the sampling budget, but the
        // mass of debris left after capture and escape must stay the same.
        let mass = |gas: &[Parcel]| gas.iter().map(|p| f64::from(p.weight)).sum::<f64>();
        let previous = mass(&self.gas);
        self.gas.truncate(samples);
        self.gas.shrink_to_fit();
        let remaining = mass(&self.gas);
        if remaining > 0. {
            let ratio = (previous / remaining) as f32;
            for p in &mut self.gas {
                p.weight *= ratio;
            }
        }
    }

    fn step(&mut self) {
        let mut dt = DAYS_PER_STEP * DAY;
        if let Some(star) = &mut self.incoming {
            let Some(days) = &mut self.days_until_release else {
                star.advance(dt);
                return;
            };
            if *days > DAYS_PER_STEP {
                star.advance(dt);
                *days -= DAYS_PER_STEP;
                return;
            }
            star.advance(*days * DAY);
            dt -= *days * DAY;
            self.release();
        }
        self.gas.retain_mut(|parcel| parcel.advance(dt));
    }
}

pub struct Fallback {
    streams: Vec<Stream>,
    budget: usize,
    rng: Rng,
    axis: Vec3,
    inclination: f32,
}

impl Fallback {
    pub fn new(budget: usize, seed: u64) -> Self {
        let mut rng = Rng::with_seed(seed);
        let mut path = Orbit::new(Body {
            p: Vec3::xy(-1., 0.),
            v: Vec3::xy(0., 2_f32.sqrt()),
        });
        path.advance(-APPROACH_DAYS * DAY);
        let mut sim = Self {
            streams: Vec::new(),
            budget,
            axis: Vec3::radial(0.30 + 0.12 * rng.f32()),
            inclination: 0.25 + 0.07 * rng.f32(),
            rng,
        };
        sim.add(path, Some(APPROACH_DAYS));
        sim
    }

    pub fn days(step: u64) -> f64 {
        step as f64 * DAYS_PER_STEP - APPROACH_DAYS
    }

    fn project(&self, p: Vec3) -> Vec3 {
        self.axis * (p.x * self.inclination) + self.axis.tangent() * p.y
    }

    fn unproject(&self, p: Vec3) -> Vec3 {
        Vec3::xy(
            (p.x * self.axis.x + p.y * self.axis.y) / self.inclination,
            p.y * self.axis.x - p.x * self.axis.y,
        )
    }

    pub fn stars(&self) -> impl Iterator<Item = Vec3> {
        self.streams
            .iter()
            .filter_map(|s| Some(self.project(s.incoming?.state().p)))
    }

    pub fn gas(&self) -> impl Iterator<Item = (Vec3, f32)> {
        self.streams
            .iter()
            .flat_map(|s| &s.gas)
            .map(|p| (self.project(p.position), p.weight))
    }

    pub fn count(&self) -> usize {
        self.streams.iter().map(|s| s.gas.len()).sum()
    }

    fn add(&mut self, path: Orbit, days_until_release: Option<f64>) {
        if self.streams.len() == MAX_STREAMS {
            self.streams.remove(0);
        }
        let samples = self.budget / (self.streams.len() + 1);
        for stream in &mut self.streams {
            stream.resize(samples);
        }
        self.streams.push(Stream {
            incoming: Some(path),
            days_until_release,
            gas: Vec::new(),
            samples,
            rng: self.rng.fork(),
        });
    }

    pub fn launch(&mut self, at: Vec3, aim: Vec3) {
        let point = self.unproject(at);
        let radius = point.length().max(1.);
        let radial = point.unit();
        let escape = (2. / radius).sqrt();
        let v = if aim.norm2() < 0.0001 {
            let tangent = 2_f32.sqrt() / radius;
            radial * -(escape * escape - tangent * tangent).max(0.).sqrt()
                - radial.tangent() * tangent
        } else {
            self.unproject(aim).limit(2. * radius) * (escape / radius)
        };
        let path = Orbit::new(Body {
            p: radial * radius,
            v,
        });
        let days_until_release = if radius <= 1. {
            Some(0.)
        } else {
            path.until_tidal_radius().map(|time| time / DAY)
        };
        self.add(path, days_until_release);
    }

    pub fn disturb(&mut self, at: Vec3, sweep: Vec3) {
        let inclination = self.inclination;
        let kick = self.unproject(sweep).limit(BRUSH) * 0.005;
        let point = self.unproject(at);
        let distance = |p| {
            let rel: Vec3 = p - point;
            Vec3::xy(rel.x * inclination, rel.y).length()
        };
        for stream in &mut self.streams {
            if stream
                .incoming
                .is_some_and(|star| distance(star.state().p) < BRUSH)
            {
                stream.release();
            }
            for parcel in &mut stream.gas {
                let strength = 1. - distance(parcel.position) / BRUSH;
                if strength > 0. {
                    let mut body = parcel.orbit.state();
                    let impulse = kick + (body.p - point).unit() * 0.016;
                    body.v += impulse * strength;
                    parcel.orbit = Orbit::new(body);
                }
            }
        }
    }

    pub fn step(&mut self) {
        for stream in &mut self.streams {
            stream.step();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_star_spreads_into_escaping_and_returning_debris() {
        let mut sim = Fallback::new(2048, 42);
        let mut released_weight = 0.;
        for step in 0..=172 {
            let day = Fallback::days(step);
            let gas = &sim.streams[0].gas;
            assert_eq!(sim.streams.len(), 1);
            if step < 20 {
                assert!(day < 0.);
                assert_eq!(sim.stars().count(), 1);
                assert!(gas.is_empty());
            } else if step == 20 {
                assert_eq!(day, 0.);
                assert_eq!(sim.stars().count(), 0);
                assert_eq!(gas.len(), sim.budget);
                assert!(
                    gas.iter()
                        .all(|p| (p.position.length() - 1.).abs() <= 0.0101)
                );
                let bound = gas.iter().filter(|p| p.orbit.bound()).count();
                assert!((990..1060).contains(&bound));
                released_weight = sim.gas().map(|(_, w)| w).sum::<f32>();
            } else if step == 54 {
                assert_eq!(day, 17.);
                assert!(gas.iter().all(|p| p.position.length() > 20.));
            } else if step == 172 {
                assert_eq!(day, 76.);
                assert_eq!(sim.gas().map(|(_, w)| w).sum::<f32>(), released_weight);
                assert!(gas.iter().any(|p| p.position.length() < 10.));
                assert!(gas.iter().any(|p| p.position.length() > 400.));
            }
            if (20..100).contains(&step) {
                assert!(gas.iter().all(|p| p.loss > 0.));
            }
            if step == 102 {
                assert!(gas.iter().any(|p| p.loss == 0.));
            }
            sim.step();
        }
    }

    #[test]
    fn clicks_start_at_the_pointer_and_the_budget_is_shared() {
        let mut sim = Fallback::new(1001, u64::MAX);
        for i in 0..12 {
            let at = Vec3::radial(i as f32) * 12.;
            sim.launch(at, Vec3::ZERO);
            let star = sim.stars().last().unwrap();
            assert!((star - at).length() < 0.01);
            for _ in 0..20 {
                sim.step();
            }
            assert_eq!(sim.stars().count(), 0);
            assert!(sim.count() <= sim.budget);
            assert!(!sim.streams.last().unwrap().gas.is_empty());
        }
        assert_eq!(sim.streams.len(), MAX_STREAMS);
        sim.launch(Vec3::ZERO, Vec3::ZERO);
        sim.step();
        for i in 0..500 {
            if i < 12 {
                sim.disturb(Vec3::ZERO, Vec3::xy(1., 1.));
            }
            sim.step();
        }
        assert!(sim.count() > 0 && sim.count() <= sim.budget);
        assert!(
            sim.gas()
                .all(|(p, w)| p.norm2().is_finite() && w.is_finite())
        );
    }

    #[test]
    fn reallocating_slots_preserves_the_mass_that_has_not_escaped() {
        let mut sim = Fallback::new(2048, 42);
        for _ in 0..20 {
            sim.step();
        }
        let mass = |sim: &Fallback| sim.gas().map(|(_, w)| f64::from(w)).sum::<f64>();
        let released = mass(&sim);
        sim.launch(Vec3::xy(25., 2.), Vec3::ZERO);
        assert_eq!(sim.count(), 1024);
        assert!((mass(&sim) - released).abs() < 1e-6);

        sim.streams[0].gas.retain(|p| p.orbit.bound());
        let retained = mass(&sim);
        assert!(retained < released);
        sim.launch(Vec3::xy(5., 1.), Vec3::ZERO);
        assert_eq!(mass(&sim), retained);
    }

    #[test]
    fn dragging_can_miss_and_disturb_can_strip_an_intact_star() {
        let mut sim = Fallback::new(100, 10);
        let at = Vec3::xy(10., 0.);
        sim.launch(at, at * 2.);
        sim.step();
        let outgoing = sim.stars().last().unwrap();
        assert!(outgoing.x > at.x);
        assert_eq!(sim.count(), 0);
        sim.disturb(outgoing, Vec3::ZERO);
        assert_eq!(sim.count(), 50);
        assert_eq!(sim.stars().count(), 1);
    }
}

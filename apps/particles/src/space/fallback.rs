mod orbit;

use super::{Body, Vec3};
use fastrand::Rng;
use orbit::{DAY, Orbit};

const START_DAY: i64 = -10;
const MINUTES_PER_DAY: i64 = 1440;
const HALF_DAY: i64 = MINUTES_PER_DAY / 2;
// The default orbit crosses the tidal radius on the way in.
const PERICENTER: f32 = 0.5;
const APPROACH_STEPS: usize = 80;

// Minutes from closest approach. A quartic ramp resolves the encounter
// at one minute per step and meets the half-day clock at ten days.
const PASS_MINUTES: [i64; APPROACH_STEPS + 1] = {
    let mut times = [0; APPROACH_STEPS + 1];
    let steps = APPROACH_STEPS as i64;
    let duration = -START_DAY * MINUTES_PER_DAY;
    let mut n = 0;
    while n <= steps {
        times[n as usize] = n + (duration - steps) * n.pow(4) / steps.pow(4);
        n += 1;
    }
    times
};

// Mean total weight of the sampled spherical profile in Stream::release.
pub const STAR_WEIGHT: f32 = std::f32::consts::PI / 6.;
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

#[derive(PartialEq, Eq)]
enum Phase {
    Intact,
    Debris,
    Disturbed,
}

struct Stream {
    path: Orbit,
    phase: Phase,
    release_day: Option<f64>,
    pass_day: Option<f64>,
    gas: Vec<Parcel>,
    samples: usize,
    rng: Rng,
}

impl Stream {
    fn release(&mut self) {
        self.phase = Phase::Debris;
        let body = self.path.state();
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

    fn step_minutes(&self, day: f64) -> i64 {
        let Some(pass) = self.pass_day else {
            return HALF_DAY;
        };
        let distance = ((day - pass).abs() * MINUTES_PER_DAY as f64).round() as i64;
        let n = PASS_MINUTES
            .partition_point(|&t| t < distance || (day >= pass && t == distance))
            .max(1);
        if n >= PASS_MINUTES.len() {
            return HALF_DAY;
        }
        PASS_MINUTES[n] - PASS_MINUTES[n - 1]
    }

    fn step(&mut self, from: f64, to: f64) {
        let mut dt = (to - from) * DAY;
        if self.phase == Phase::Intact {
            let Some(crossing) = self.release_day.filter(|&day| day <= to) else {
                self.path.advance(dt);
                return;
            };
            self.path.advance((crossing - from) * DAY);
            self.release();
            dt = (to - crossing) * DAY;
        }
        self.path.advance(dt);
        self.gas.retain_mut(|parcel| parcel.advance(dt));
    }
}

pub struct Passage<'a> {
    sim: &'a Fallback,
    stream: &'a Stream,
}

impl Passage<'_> {
    pub fn intact(&self) -> bool {
        self.stream.phase == Phase::Intact
    }

    pub fn hours_since_pass(&self) -> Option<f32> {
        // A kick invalidates the reference path for drawing, but the
        // clock still needs its original time of closest approach.
        if self.stream.phase == Phase::Disturbed {
            return None;
        }
        self.stream
            .pass_day
            .map(|d| ((self.sim.day() - d) * 24.) as f32)
    }

    pub fn pericenter(&self) -> f32 {
        self.stream.path.pericenter() as f32
    }

    pub fn radius(&self) -> f32 {
        self.stream.path.state().p.length()
    }

    pub fn position(&self, hours_ahead: f32) -> Vec3 {
        let mut path = self.stream.path;
        path.advance(f64::from(hours_ahead) * DAY / 24.);
        self.sim.project(path.state().p)
    }

    pub fn gas(&self) -> impl Iterator<Item = (Vec3, f32)> + Clone + '_ {
        self.stream
            .gas
            .iter()
            .map(|p| (self.sim.project(p.position), p.weight))
    }
}

pub struct Fallback {
    streams: Vec<Stream>,
    minutes: i64,
    budget: usize,
    rng: Rng,
    axis: Vec3,
    inclination: f32,
}

impl Fallback {
    pub fn new(budget: usize, seed: u64) -> Self {
        let mut rng = Rng::with_seed(seed);
        let mut path = Orbit::new(Body {
            p: Vec3::xy(-PERICENTER, 0.),
            v: Vec3::xy(0., (2. / PERICENTER).sqrt()),
        });
        path.advance(START_DAY as f64 * DAY);
        let mut sim = Self {
            streams: Vec::new(),
            minutes: START_DAY * MINUTES_PER_DAY,
            budget,
            axis: Vec3::radial(0.30 + 0.12 * rng.f32()),
            inclination: 0.25 + 0.07 * rng.f32(),
            rng,
        };
        sim.add(path);
        sim
    }

    pub fn minutes(&self) -> i64 {
        self.minutes
    }

    pub fn day(&self) -> f64 {
        self.minutes as f64 / MINUTES_PER_DAY as f64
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

    pub fn passages(&self) -> impl Iterator<Item = Passage<'_>> {
        self.streams
            .iter()
            .filter(|s| s.phase == Phase::Intact || !s.gas.is_empty())
            .map(|stream| Passage { sim: self, stream })
    }

    pub fn count(&self) -> usize {
        self.streams.iter().map(|s| s.gas.len()).sum()
    }

    fn add(&mut self, path: Orbit) {
        let release_day = if path.state().p.length() <= 1.00001 {
            Some(self.day())
        } else {
            path.until_tidal_radius()
                .map(|time| self.day() + time / DAY)
        };
        let pass_day = release_day
            .and_then(|_| path.until_pericenter())
            .map(|time| self.day() + time / DAY);

        if self.streams.len() == MAX_STREAMS {
            self.streams.remove(0);
        }
        let samples = self.budget / (self.streams.len() + 1);
        for stream in &mut self.streams {
            stream.resize(samples);
        }
        self.streams.push(Stream {
            path,
            phase: Phase::Intact,
            release_day,
            pass_day,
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
            let tangent = (2. * PERICENTER).sqrt() / radius;
            radial * -(escape * escape - tangent * tangent).max(0.).sqrt()
                - radial.tangent() * tangent
        } else {
            self.unproject(aim).limit(2. * radius) * (escape / radius)
        };
        let path = Orbit::new(Body {
            p: radial * radius,
            v,
        });
        self.add(path);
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
            if stream.phase == Phase::Intact && distance(stream.path.state().p) < BRUSH {
                stream.release();
            }
            for parcel in &mut stream.gas {
                let strength = 1. - distance(parcel.position) / BRUSH;
                if strength > 0. {
                    stream.phase = Phase::Disturbed;
                    let mut body = parcel.orbit.state();
                    let impulse = kick + (body.p - point).unit() * 0.016;
                    body.v += impulse * strength;
                    parcel.orbit = Orbit::new(body);
                }
            }
        }
    }

    pub fn step(&mut self) {
        let from = self.day();
        self.minutes += self
            .streams
            .iter()
            .map(|stream| stream.step_minutes(from))
            .min()
            .unwrap_or(HALF_DAY);
        let to = self.day();
        for stream in &mut self.streams {
            stream.step(from, to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stars(sim: &Fallback) -> impl Iterator<Item = Passage<'_>> {
        sim.passages().filter(Passage::intact)
    }

    fn gas_mass(sim: &Fallback) -> f64 {
        sim.streams
            .iter()
            .flat_map(|s| &s.gas)
            .map(|p| f64::from(p.weight))
            .sum()
    }

    #[test]
    fn one_star_spreads_into_escaping_and_returning_debris() {
        let mut sim = Fallback::new(2048, 42);
        let mut released_weight = 0.;
        for step in 0..=292 {
            let day = sim.day();
            let gas = &sim.streams[0].gas;
            assert_eq!(sim.streams.len(), 1);
            if step < 69 {
                assert!(day < 0.);
                assert_eq!(stars(&sim).count(), 1);
                assert!(gas.is_empty());
            } else if step == 69 {
                assert_eq!(sim.minutes(), -16);
                assert_eq!(stars(&sim).count(), 0);
                assert_eq!(gas.len(), sim.budget);
                assert!(
                    gas.iter()
                        .all(|p| (PERICENTER..1.).contains(&p.position.length()))
                );
                let bound = gas.iter().filter(|p| p.orbit.bound()).count();
                assert!((990..1060).contains(&bound));
                released_weight = gas_mass(&sim);
            } else if step == 80 {
                assert_eq!(day, 0.);
                assert!(
                    gas.iter()
                        .all(|p| (p.position.length() - PERICENTER).abs() < 0.06)
                );
            } else if step == 174 {
                assert_eq!(day, 17.);
                assert!(gas.iter().all(|p| p.position.length() > 20.));
            } else if step == 292 {
                assert_eq!(day, 76.);
                assert_eq!(gas_mass(&sim), released_weight);
                assert!(gas.iter().any(|p| p.position.length() < 10.));
                assert!(gas.iter().any(|p| p.position.length() > 400.));
            }
            if (0.0..40.).contains(&day) {
                assert!(gas.iter().all(|p| p.loss > 0.));
            }
            if day == 41. {
                assert!(gas.iter().any(|p| p.loss == 0.));
            }
            sim.step();
        }
    }

    #[test]
    fn incoming_gas_stretches_before_closest_approach() {
        let mut sim = Fallback::new(2048, 13);
        let stream = &sim.streams[0];
        let lead =
            (stream.pass_day.unwrap() - stream.release_day.unwrap()) * MINUTES_PER_DAY as f64;
        assert!((17. ..18.).contains(&lead));
        let variance = |stream: &Stream| {
            let center = stream.path.state().p;
            stream
                .gas
                .iter()
                .map(|p| p.weight * (p.position - center).norm2())
                .sum::<f32>()
        };
        for _ in 0..69 {
            sim.step();
        }
        let released = variance(&sim.streams[0]);
        assert!(released > 0.);
        for _ in 69..79 {
            sim.step();
        }
        assert_eq!(sim.minutes(), -1);
        let incoming = variance(&sim.streams[0]);
        assert!(incoming > released * 1.5, "{incoming} vs {released}");
    }

    #[test]
    fn stirring_gas_keeps_the_clock_slow_through_the_pass() {
        let mut sim = Fallback::new(256, 13);
        for _ in 0..79 {
            sim.step();
        }
        assert_eq!(sim.minutes(), -1);
        sim.disturb(Vec3::ZERO, Vec3::xy(0.5, -1.));
        let passage = sim.passages().next().unwrap();
        assert!(!passage.intact());
        assert_eq!(passage.hours_since_pass(), None);
        sim.step();
        assert_eq!(sim.minutes(), 0);
        sim.step();
        assert_eq!(sim.minutes(), 1);
    }

    #[test]
    fn later_launches_slow_the_shared_clock_at_their_own_close_pass() {
        let mut sim = Fallback::new(256, 13);
        for _ in 0..160 {
            sim.step();
        }
        assert_eq!(sim.day(), 10.);
        sim.step();
        assert_eq!(sim.day(), 10.5);

        sim.launch(Vec3::xy(20., -3.), Vec3::ZERO);
        let launched = sim.streams.last().unwrap();
        let crossing = launched.release_day.unwrap();
        let pass = launched.pass_day.unwrap();
        assert!(crossing < pass);
        assert!(pass > sim.day() + 1.);
        for _ in 0..200 {
            let before = sim.minutes;
            sim.step();
            if sim.day() >= pass {
                assert_eq!(sim.minutes - before, 1);
                assert_eq!(stars(&sim).count(), 0);
                assert_eq!(sim.passages().count(), 2);
                return;
            }
            assert_eq!(stars(&sim).count(), usize::from(sim.day() < crossing));
        }
        panic!("missed the second pass at day {pass}");
    }

    #[test]
    fn clicks_start_at_the_pointer_and_the_budget_is_shared() {
        let mut sim = Fallback::new(1001, u64::MAX);
        for i in 0..12 {
            let at = Vec3::radial(i as f32) * 12.;
            sim.launch(at, Vec3::ZERO);
            let star = stars(&sim).last().unwrap().position(0.);
            assert!((star - at).length() < 0.01);
            for _ in 0..200 {
                sim.step();
                if stars(&sim).next().is_none() {
                    break;
                }
            }
            assert_eq!(stars(&sim).count(), 0);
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
            sim.passages()
                .all(|s| s.gas().all(|(p, w)| p.norm2().is_finite() && w.is_finite()))
        );
    }

    #[test]
    fn reallocating_slots_preserves_the_mass_that_has_not_escaped() {
        let mut sim = Fallback::new(2048, 42);
        for _ in 0..80 {
            sim.step();
        }
        let released = gas_mass(&sim);
        sim.launch(Vec3::xy(25., 2.), Vec3::ZERO);
        assert_eq!(sim.count(), 1024);
        assert!((gas_mass(&sim) - released).abs() < 1e-6);

        sim.streams[0].gas.retain(|p| p.orbit.bound());
        let retained = gas_mass(&sim);
        assert!(retained < released);
        sim.launch(Vec3::xy(5., 1.), Vec3::ZERO);
        assert_eq!(gas_mass(&sim), retained);
    }

    #[test]
    fn dragging_can_miss_and_disturb_can_strip_an_intact_star() {
        let mut sim = Fallback::new(100, 10);
        let at = Vec3::xy(10., 0.);
        sim.launch(at, at * 2.);
        sim.step();
        let star = stars(&sim).last().unwrap();
        assert_eq!(star.hours_since_pass(), None);
        let outgoing = star.position(0.);
        assert!(outgoing.x > at.x);
        assert_eq!(sim.count(), 0);
        sim.disturb(outgoing, Vec3::ZERO);
        assert_eq!(sim.count(), 50);
        assert_eq!(stars(&sim).count(), 1);
    }
}

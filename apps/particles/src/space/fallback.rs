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
// In units of the tidal radius. The near edge sets the most bound
// orbit, tuned to return about eight days after the first pass.
const HALF_LENGTH: f32 = 0.212;
const HALF_WIDTH: f32 = 0.01;
const CAPTURE: f64 = 0.042;
const MAX_STREAMS: usize = 8;
const BRUSH: f32 = 3.5;

#[derive(Clone, Copy)]
struct Shock {
    binding_ratio: f32,
    scatter: f32,
}

impl Shock {
    fn redirect(self, mut body: Body) -> Orbit {
        // Model a single stream collision by redistributing binding
        // energy among returning parcels while keeping them bound.
        let escape2 = 2. / body.p.length();
        let binding = escape2 - body.v.norm2();
        let speed = (escape2 - binding * self.binding_ratio).max(0.).sqrt();
        let (s, c) = self.scatter.sin_cos();
        body.v = (body.v.unit() * c + body.p.unit() * s) * speed;
        Orbit::new(body)
    }
}

struct Parcel {
    orbit: Orbit,
    position: Vec3,
    weight: f32,
    shock: Option<Shock>,
    width: f32,
}

impl Parcel {
    fn advance(&mut self, dt: f64) -> bool {
        if self.orbit.pericenter() < CAPTURE
            && self.orbit.until_pericenter().is_some_and(|time| time <= dt)
        {
            return false;
        }
        self.orbit.advance(dt);
        if let Some(shock) = self.shock {
            if let Some(elapsed) = self.orbit.since_return() {
                self.orbit = shock.redirect(self.orbit.closest());
                self.orbit.advance(elapsed);
                self.shock = None;
                self.expand(elapsed);
            }
        } else {
            self.expand(dt);
        }
        self.position = self.orbit.sample().p;
        self.orbit.bound() || self.position.norm2() < 2_000. * 2_000.
    }

    fn expand(&mut self, dt: f64) {
        let days = (dt / DAY) as f32;
        self.width = (self.width + 0.05 * days).min(2.5);
    }
}

struct Stream {
    incoming: Option<Orbit>,
    release_day: Option<f64>,
    pass_day: Option<f64>,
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
        let orientation = (body.p.y * body.v.x - body.p.x * body.v.y).signum();
        let sample_mass = 1. / self.samples as f32;
        self.gas.reserve(self.samples);
        for i in 0..self.samples {
            // A low-discrepancy sequence keeps the full star sampled even
            // when a new launch takes some of this stream's particle slots.
            let x = (2. * ((i as f64 + 0.5) * 0.618033988749895).fract() - 1.) as f32;
            let chord = (1. - x * x).sqrt();
            let edge = 2. * self.rng.f32() - 1.;
            let y = edge * chord;
            let position = body.p + radial * (x * HALF_LENGTH)
                - radial.tangent() * (y * HALF_WIDTH * orientation);
            let weight = chord * (1. - x * x - y * y).max(0.).sqrt();

            // Near-side gas starts deeper in the potential. Shear bends
            // the outer layers away from the narrow, nearly parabolic core.
            let shear = 0.03 * x - 0.12 * x.powi(3);
            let surface = 0.11 * y.powi(3) - 0.005 * y;
            let fan = x.max(0.).powi(2);
            let spread = self.rng.f32() + self.rng.f32() - 1.;
            let angle = shear + surface + 0.08 * spread * fan;
            let (sin, cos) = (angle * orientation).sin_cos();
            let v =
                (velocity * cos + velocity.tangent() * sin) * (speed * (1. + 0.02 * fan * edge));
            let scatter = self.rng.f32() + self.rng.f32() + self.rng.f32() - 1.5;
            self.gas.push(Parcel {
                orbit: Orbit::new(Body { p: position, v }),
                position,
                weight: weight * sample_mass,
                shock: Some(Shock {
                    binding_ratio: 1. + 0.92 * (2. * self.rng.f32() - 1.),
                    scatter: 0.10 + scatter * 0.28,
                }),
                width: 0.,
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
        if let Some(star) = &mut self.incoming {
            let Some(crossing) = self.release_day.filter(|&day| day <= to) else {
                star.advance(dt);
                return;
            };
            star.advance((crossing - from) * DAY);
            self.release();
            dt = (to - crossing) * DAY;
        }
        self.gas.retain_mut(|parcel| parcel.advance(dt));
    }
}

pub struct Star {
    pub position: Vec3,
    pub extent: Vec3,
    pub stretch: f32,
}

pub struct Gas {
    pub position: Vec3,
    pub weight: f32,
    pub width: f32,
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
            axis: Vec3::radial(0.034 * (rng.f32() - 0.5)),
            inclination: 0.98 + 0.02 * rng.f32(),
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

    pub fn stars(&self) -> impl Iterator<Item = Star> {
        self.streams.iter().filter_map(|stream| {
            let p = stream.incoming?.state().p;
            let stretch = if stream.release_day.is_some() {
                p.length().max(1.).powi(-3)
            } else {
                0.
            };
            Some(Star {
                position: self.project(p),
                extent: self.project(p.unit() * (HALF_LENGTH * stretch)),
                stretch,
            })
        })
    }

    pub fn gas_streams(&self) -> impl Iterator<Item = impl Iterator<Item = Gas> + Clone> {
        self.streams.iter().filter(|s| !s.gas.is_empty()).map(|s| {
            s.gas.iter().map(|p| Gas {
                position: self.project(p.position),
                weight: p.weight,
                width: p.width,
            })
        })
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
            incoming: Some(path),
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
            let gas = &sim.streams[0].gas;
            assert_eq!(sim.streams.len(), 1);
            match step {
                0..=46 => {
                    assert_eq!(sim.stars().count(), 1);
                    assert!(gas.is_empty());
                }
                47 => {
                    assert!(sim.day() < 0.);
                    assert_eq!(sim.stars().count(), 0);
                    assert_eq!(gas.len(), sim.budget);
                    let bound = gas.iter().filter(|p| p.orbit.bound()).count();
                    assert!((990..1060).contains(&bound));
                    released_weight = gas_mass(&sim);
                }
                80 => {
                    assert_eq!(sim.minutes(), 0);
                    assert!(gas.iter().all(|p| p.position.length() < 1.));
                }
                147 => {
                    assert!((4.8..5.).contains(&sim.day()));
                    assert!(gas.iter().all(|p| p.position.length() > 2.));
                }
                157 => {
                    assert!((8. ..9.).contains(&sim.day()));
                    assert!(gas.iter().any(|p| p.width > 0.));
                    assert!(gas.iter().any(|p| p.position.length() < 1.));
                }
                292 => {
                    assert_eq!(sim.day(), 76.);
                    assert_eq!(gas_mass(&sim), released_weight);
                    assert!(gas.iter().any(|p| p.position.length() < 10.));
                    assert!(gas.iter().any(|p| p.position.length() > 80.));
                    assert!(gas.iter().all(|p| p.width == 0. || p.orbit.bound()));
                }
                _ => {}
            }
            if sim.day() < 8. {
                assert!(gas.iter().all(|p| p.width == 0.));
            }
            sim.step();
        }
    }

    #[test]
    fn the_clock_resolves_pericenter_and_resumes_half_day_steps() {
        let mut sim = Fallback::new(256, 13);
        let mut previous = HALF_DAY;
        for step in 1..=161 {
            let before = sim.minutes();
            sim.step();
            let interval = sim.minutes() - before;
            assert!((1..=HALF_DAY).contains(&interval));
            assert!(interval.abs_diff(previous) <= 30);
            previous = interval;
            match step {
                79..=81 => assert_eq!(sim.minutes(), step - 80),
                160 => assert_eq!(sim.day(), 10.),
                161 => assert_eq!(interval, HALF_DAY),
                _ => {}
            }
        }
    }

    #[test]
    fn stirring_gas_keeps_the_clock_slow_through_the_pass() {
        let mut sim = Fallback::new(256, 13);
        for _ in 0..79 {
            sim.step();
        }
        assert_eq!(sim.minutes(), -1);
        sim.disturb(Vec3::ZERO, Vec3::xy(0.5, -1.));
        assert_eq!(sim.gas_streams().count(), 1);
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
                assert_eq!(sim.stars().count(), 0);
                assert_eq!(sim.gas_streams().count(), 2);
                return;
            }
            assert_eq!(sim.stars().count(), usize::from(sim.day() < crossing));
        }
        panic!("missed the second pass at day {pass}");
    }

    #[test]
    fn clicks_start_at_the_pointer_and_the_budget_is_shared() {
        let mut sim = Fallback::new(1001, u64::MAX);
        for i in 0..12 {
            let at = Vec3::radial(i as f32) * 12.;
            sim.launch(at, Vec3::ZERO);
            let star = sim.stars().last().unwrap().position;
            assert!((star - at).length() < 0.01);
            for _ in 0..200 {
                sim.step();
                if sim.stars().next().is_none() {
                    break;
                }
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
        assert!(sim.gas_streams().flatten().all(|p| {
            p.position.norm2().is_finite() && p.weight.is_finite() && p.width.is_finite()
        }));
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
        let star = sim.stars().last().unwrap();
        assert!(sim.streams.last().unwrap().pass_day.is_none());
        let outgoing = star.position;
        assert!(outgoing.x > at.x);
        assert_eq!(sim.count(), 0);
        sim.disturb(outgoing, Vec3::ZERO);
        assert_eq!(sim.count(), 50);
        assert_eq!(sim.stars().count(), 1);
    }
}

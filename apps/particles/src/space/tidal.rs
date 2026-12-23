use super::{Body, Vec3, stir};
use fastrand::Rng;

pub const SHADOW: f32 = 0.31;
pub const STAR_RADIUS: f32 = 0.36;
const STRIP_ENVELOPE: f32 = 2.96;
const STRIP_CORE: f32 = 0.94;
const OUTER_BOUNDARY: f32 = 9.;
const MASS: f32 = 3.6;
const DT: f32 = 0.032;
const STREAMS: usize = 8;

pub struct Stream {
    pub star: Option<Body>,
    pub age: u64,
    pub debris: Vec<Body>,
    pub core_fraction: f32,
    budget: usize,
    rng: Rng,
}

impl Stream {
    fn new(budget: usize) -> Self {
        Self {
            star: None,
            age: 0,
            debris: Vec::with_capacity(budget),
            core_fraction: 0.,
            budget,
            rng: Rng::with_seed(0),
        }
    }

    fn samples(&self, fraction: f32) -> usize {
        (fraction * self.budget as f32).round() as usize
    }

    fn launch(&mut self, mut rng: Rng, at: Vec3, aim: Vec3) {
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
        self.star = Some(Body {
            p: radial * radius,
            v: velocity,
        });
        self.rng = rng;
        self.age = 0;
        self.core_fraction = 1.;
        self.debris.clear();
    }

    fn strip(&mut self, star: Body, remaining: f32) {
        if remaining >= self.core_fraction {
            return;
        }
        let inward = star.p.unit() * -1.;
        // Tides pull on both sides. Outer shells leave first, with a small transverse spread.
        for i in (self.samples(remaining)..self.samples(self.core_fraction)).rev() {
            let shell = (i as f32 + self.rng.f32()) / self.budget as f32;
            let side = if i.is_multiple_of(2) { 1. } else { -1. };
            let along = side * STAR_RADIUS * shell.powf(1.35);
            let width = 0.1 + self.rng.f32().powi(3) * 0.85;
            let across = STAR_RADIUS * width * (self.rng.f32() + self.rng.f32() - 1.);
            let offset = inward * along + inward.tangent() * across;
            self.debris.push(Body {
                p: star.p + offset,
                v: star.v + inward * (0.12 * along),
            });
        }
        self.core_fraction = remaining;
        if remaining == 0. {
            self.star = None;
        }
    }

    fn advance(&mut self) {
        if let Some(star) = self.star {
            let r = star.p.length();
            if escaping(star, r) {
                self.core_fraction = 0.;
                self.star = None;
            } else {
                let t = ((r - STRIP_CORE) / (STRIP_ENVELOPE - STRIP_CORE)).clamp(0., 1.);
                let fraction = t * t * (3. - 2. * t);
                self.strip(star, fraction);
            }
        }
        if let Some(center) = &mut self.star {
            orbit(center);
            self.age += 1;
        }
        self.debris.retain_mut(advance_gas);
    }
}

fn escaping(body: Body, r: f32) -> bool {
    r >= OUTER_BOUNDARY
        && body.v.norm2() * r >= 2. * MASS
        && body.p.x * body.v.x + body.p.y * body.v.y > 0.
}

fn advance_gas(grain: &mut Body) -> bool {
    let r = grain.p.length();
    if r < SHADOW || escaping(*grain, r) {
        return false;
    }
    if r < 1.65 {
        // Approximate dissipation in bound gas. Escaping streams remain ballistic.
        let bound = ((2. - grain.v.norm2() * r / MASS) / 0.5).clamp(0., 1.);
        let drag = bound * (1.65 - r).min(1.);
        let radial = grain.p * ((grain.v.x * grain.p.x + grain.v.y * grain.p.y) / (r * r));
        grain.v += radial * (-0.04 * drag);
        grain.v = grain.v * (1. - 0.003 * drag);
    }
    orbit(grain);
    grain.p.norm2() >= SHADOW * SHADOW
}

fn orbit(body: &mut Body) {
    body.pull(Vec3::ZERO, MASS, 0.5 * DT);
    body.p += body.v * DT;
    body.pull(Vec3::ZERO, MASS, 0.5 * DT);
}

pub struct Disruption {
    pub streams: Vec<Stream>,
    pub budget: usize,
    rng: Rng,
    next: usize,
    shower: bool,
}

impl Disruption {
    pub fn new(count: usize, seed: u64, shower: bool) -> Self {
        let mut sim = Self {
            streams: (0..STREAMS)
                .map(|i| Stream::new(count / STREAMS + usize::from(i < count % STREAMS)))
                .collect(),
            budget: count,
            rng: Rng::with_seed(seed),
            next: 0,
            shower,
        };
        sim.launch(Vec3::xy(-3.45, -1.45), Vec3::ZERO);
        sim
    }

    pub fn launch(&mut self, at: Vec3, aim: Vec3) {
        let stream = &mut self.streams[self.next];
        stream.launch(self.rng.fork(), at.limit(8.), aim);
        self.next = (self.next + 1) % STREAMS;
    }

    pub fn disturb(&mut self, at: Vec3, sweep: Vec3) {
        for stream in &mut self.streams {
            if let Some(star) = stream.star
                && (star.p - at).norm2() < 1.
            {
                stream.strip(star, 0.);
            }
            for grain in &mut stream.debris {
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
            stream.advance();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_start_strips_one_star_in_stages_then_returns_a_stream() {
        for shower in [false, true] {
            let mut sim = Disruption::new(4097, 42, shower);
            assert_eq!(sim.streams.iter().filter(|s| s.star.is_some()).count(), 1);
            assert!(sim.streams.iter().all(|s| s.debris.is_empty()));
            let mut partial = false;
            let mut held = sim.streams[0].core_fraction;
            for step in 1..=145 {
                sim.step(step);
                let stream = &sim.streams[0];
                assert!(stream.core_fraction <= held);
                held = stream.core_fraction;
                if stream.star.is_some() && !stream.debris.is_empty() {
                    assert_eq!(
                        stream.samples(stream.core_fraction) + stream.debris.len(),
                        stream.budget
                    );
                    partial = true;
                }
            }
            let stream = &sim.streams[0];
            assert!(partial && stream.star.is_none());
            let radii = stream.debris.iter().map(|grain| grain.p.length());
            assert!(radii.clone().fold(0., f32::max) - radii.fold(f32::INFINITY, f32::min) > 2.);
            let escaping = stream
                .debris
                .iter()
                .filter(|grain| grain.v.norm2() * grain.p.length() > 2. * MASS)
                .count();
            assert!((1..stream.debris.len()).contains(&escaping), "{escaping}");
            assert!(stream.debris.iter().any(|grain| grain.p.length() < 1.3));
            assert_eq!(
                sim.streams[1].star.is_some() || !sim.streams[1].debris.is_empty(),
                shower
            );
        }
    }

    #[test]
    fn each_star_ages_from_launch_even_when_a_stream_is_reused() {
        let mut sim = Disruption::new(100, 10, false);
        for step in 1..=8 {
            sim.step(step);
        }
        assert_eq!(sim.streams[0].age, 8);
        for _ in 0..STREAMS {
            sim.launch(Vec3::xy(3., 0.), Vec3::ZERO);
        }
        assert_eq!(sim.streams[0].age, 0);
        sim.step(9);
        assert_eq!(sim.streams[0].age, 1);
    }

    #[test]
    fn captured_or_escaping_gas_cannot_reappear_and_bound_gas_can_return() {
        let mut stream = Stream::new(4);
        for (r, speed) in [(SHADOW + 0.01, -1.), (10., 2.), (11., 0.)] {
            stream.debris.push(Body {
                p: Vec3::xy(r, 0.),
                v: Vec3::xy(speed, 0.),
            });
        }
        stream.advance();
        assert_eq!(stream.debris.len(), 1);
        assert!(stream.debris[0].p.x > 10.);
        for _ in 0..1_000 {
            stream.advance();
        }
        assert!(stream.debris.is_empty());
    }

    #[test]
    fn an_outward_launch_leaves_no_gas_at_the_hole() {
        let mut sim = Disruption::new(20_000, 10, false);
        sim.launch(Vec3::xy(7.9, 0.), Vec3::xy(5., 0.));
        for step in 1..=250 {
            sim.step(step);
            assert!(sim.streams[1].debris.is_empty());
        }
        assert!(sim.streams[1].star.is_none());
    }

    #[test]
    fn increasing_particle_load_keeps_the_same_encounters() {
        let mut low = Disruption::new(100, 10, true);
        let mut high = Disruption::new(20_000, 10, true);
        for step in 1..=200 {
            for (a, b) in low.streams.iter().zip(&high.streams) {
                assert_eq!(a.star.map(|star| star.p), b.star.map(|star| star.p));
                assert_eq!(a.core_fraction, b.core_fraction);
            }
            low.step(step);
            high.step(step);
        }
    }

    #[test]
    fn repeated_launches_and_stirring_stay_in_budget() {
        let mut sim = Disruption::new(4097, 42, false);
        for _ in 0..20 {
            sim.launch(Vec3::ZERO, Vec3::xy(0., 10.));
            sim.disturb(Vec3::ZERO, Vec3::ZERO);
            sim.step(1);
        }
        assert_eq!(
            sim.streams.iter().map(|s| s.budget).sum::<usize>(),
            sim.budget
        );
        for stream in &sim.streams {
            assert!(stream.star.is_none() && !stream.debris.is_empty());
            assert!(stream.samples(stream.core_fraction) + stream.debris.len() <= stream.budget);
            assert!(stream.debris.iter().all(|p| p.v.norm2().is_finite()));
        }
    }
}

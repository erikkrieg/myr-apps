use super::Vec3;
use fastrand::Rng;
use std::{collections::VecDeque, f32::consts::TAU};

pub const SHADOW: f32 = 0.31;
pub const TRAIL: u64 = 84;
const SPEED: f32 = 0.088;
const MAX_EMITTERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Sweep,
    Crossfire,
    Manual,
}

#[derive(Clone)]
struct Ray {
    p: Vec3,
    v: Vec3,
    bending: f32,
    hue: f32,
    age: u16,
}

impl Ray {
    fn new(p: Vec3, direction: Vec3, hue: f32) -> Self {
        let v = direction.unit();
        let angular_momentum = p.x * v.y - p.y * v.x;
        Self {
            p,
            v,
            bending: 1.5 * SHADOW * angular_momentum.powi(2),
            hue,
            age: 0,
        }
    }

    fn acceleration(&self) -> Vec3 {
        // Planar Schwarzschild null geodesic in affine time, with fixed angular momentum.
        let d2 = self.p.norm2();
        self.p * (-self.bending / (d2 * d2 * d2.sqrt()))
    }

    fn advance(&mut self) -> bool {
        let substeps = if self.p.norm2() < 1. { 8 } else { 2 };
        let dt = SPEED / substeps as f32;
        for _ in 0..substeps {
            self.v += self.acceleration() * (0.5 * dt);
            self.p += self.v * dt;
            if self.p.norm2() <= SHADOW * SHADOW {
                return false;
            }
            self.v += self.acceleration() * (0.5 * dt);
        }
        self.age += 1;
        self.p.norm2() < 64. && self.age < 240
    }
}

#[derive(Clone)]
pub struct Trace {
    pub from: Vec3,
    pub to: Vec3,
    pub hue: f32,
    pub born: u64,
}

#[derive(Clone, Copy)]
pub struct Emitter {
    pub at: Vec3,
    direction: Vec3,
    pub hue: f32,
}

#[derive(Clone)]
pub struct PhotonLab {
    rays: VecDeque<Ray>,
    pub history: VecDeque<Trace>,
    pub emitters: VecDeque<Emitter>,
    pub time: u64,
    budget: usize,
    phase: f32,
    pattern: Pattern,
    color: f32,
}

impl PhotonLab {
    pub fn new(count: usize, seed: u64, pattern: Pattern) -> Self {
        let mut lab = Self {
            rays: VecDeque::new(),
            history: VecDeque::with_capacity(count),
            emitters: VecDeque::new(),
            time: 0,
            budget: count,
            phase: TAU * Rng::with_seed(seed).f32(),
            pattern,
            color: 0.12,
        };
        for _ in 0..145 {
            lab.step();
        }
        lab
    }

    fn emit(&mut self, at: Vec3, direction: Vec3, hue: f32) {
        if self.rays.len() >= self.budget {
            self.rays.pop_front();
        }
        self.rays.push_back(Ray::new(at, direction, hue));
    }

    fn beam(&mut self, source: Emitter) {
        let amount = (self.budget / 2400).clamp(3, 50);
        for i in 0..amount {
            let offset = i as f32 / (amount - 1) as f32 - 0.5;
            let dir = source.direction + source.direction.tangent() * (offset * 0.14);
            self.emit(source.at, dir, source.hue + offset * 0.06);
        }
    }

    pub fn next_color(&mut self) {
        self.color = (self.color + 0.382).fract();
    }

    pub fn fire(&mut self, position: Vec3, aim: Vec3, steady: bool) {
        let radial = position.unit();
        let at = radial * position.length().clamp(SHADOW + 0.04, 7.8);
        let direction = if aim.norm2() < 0.0001 {
            let sine = (0.87 / at.length()).min(0.99);
            radial.tangent() * sine - radial * (1. - sine * sine).sqrt()
        } else {
            aim.unit()
        };
        let source = Emitter {
            at,
            direction,
            hue: self.color,
        };
        if steady {
            if self.emitters.len() == MAX_EMITTERS {
                self.emitters.pop_front();
            }
            self.emitters.push_back(source);
        }
        self.beam(source);
    }

    pub fn heads(&self) -> impl Iterator<Item = (Vec3, f32)> + '_ {
        self.rays.iter().map(|ray| (ray.p, ray.hue))
    }

    fn sweep(&mut self, angle: f32, hue: f32) {
        let n = (self.budget / 1400).clamp(3, 240);
        let radial = Vec3::radial(angle);
        let wave = 0.27 * (self.time as f32 * 0.027 + self.phase).sin();
        for i in 0..n {
            let f = i as f32 / (n - 1) as f32 - 0.5;
            let offset = 3.36 * f + wave;
            self.emit(
                radial * -4.38 + radial.tangent() * offset,
                radial,
                hue + f * 0.34,
            );
        }
    }

    pub fn step(&mut self) {
        self.time += 1;
        if self.time.is_multiple_of(5) {
            let angle = 0.18 * (self.time as f32 * 0.009 + self.phase).sin();
            if self.pattern != Pattern::Manual {
                self.sweep(angle, 0.59);
            }
            if self.pattern == Pattern::Crossfire {
                self.sweep(angle + 2.36, 0.06);
            }
            for i in 0..self.emitters.len() {
                self.beam(self.emitters[i]);
            }
        }
        while self
            .history
            .front()
            .is_some_and(|line| self.time - line.born >= TRAIL)
        {
            self.history.pop_front();
        }
        self.rays.retain_mut(|ray| {
            let from = ray.p;
            let alive = ray.advance();
            if self.history.len() == self.budget {
                self.history.pop_front();
            }
            self.history.push_back(Trace {
                from,
                to: ray.p,
                hue: ray.hue,
                born: self.time,
            });
            alive
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_rays_split_between_capture_strong_bending_and_escape() {
        let trace = |height| {
            let mut ray = Ray::new(Vec3::xy(-5., height), Vec3::xy(1., 0.), 0.);
            let mut closest = 5.;
            while ray.advance() {
                closest = ray.p.length().min(closest);
            }
            (ray.p, ray.v, closest)
        };
        assert!(trace(0.).0.length() <= SHADOW);
        assert!(trace(0.78).0.length() <= SHADOW);
        let (p, v, r) = trace(0.85);
        assert!(r > SHADOW && r < 0.65);
        assert!(p.length() >= 8. && v.x < 0.);
        let (p, v, _) = trace(1.9);
        assert!(p.x > 0. && v.y < 0.);
    }

    #[test]
    fn manual_beams_fade_while_steady_sources_keep_firing_with_bounded_history() {
        let mut lab = PhotonLab::new(101, 56, Pattern::Manual);
        assert!(lab.history.is_empty() && lab.rays.is_empty());
        lab.fire(Vec3::xy(-3., 0.), Vec3::xy(1., 0.), false);
        lab.step();
        assert!(!lab.history.is_empty());
        for _ in 0..200 {
            lab.step();
        }
        assert!(lab.rays.is_empty() && lab.history.is_empty());
        for _ in 0..12 {
            lab.next_color();
            lab.fire(Vec3::xy(0., 1.9), Vec3::xy(1., 0.), true);
        }
        for _ in 0..350 {
            lab.step();
        }
        assert_eq!(lab.emitters.len(), MAX_EMITTERS);
        assert!(lab.rays.len() <= 101 && !lab.rays.is_empty());
        assert_eq!(lab.history.len(), 101);
        assert!(lab.history.iter().all(|trace| trace.to.norm2().is_finite()));
    }
}

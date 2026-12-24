pub mod fallback;
pub mod flow;
pub mod lensing;
pub mod photons;
pub mod planets;
pub mod supernova;
pub mod tidal;

use std::ops::{Add, AddAssign, Mul, Sub};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::xy(0., 0.);

    pub const fn xy(x: f32, y: f32) -> Self {
        Self { x, y, z: 0. }
    }

    pub fn radial(angle: f32) -> Self {
        let (y, x) = angle.sin_cos();
        Self::xy(x, y)
    }

    pub fn tangent(self) -> Self {
        Self::xy(-self.y, self.x)
    }

    pub fn norm2(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn length(self) -> f32 {
        self.norm2().sqrt()
    }

    pub fn unit(self) -> Self {
        if self.norm2() < 1e-10 {
            Self::xy(1., 0.)
        } else {
            self * self.length().recip()
        }
    }

    pub fn limit(self, max: f32) -> Self {
        if self.norm2() > max * max {
            self.unit() * max
        } else {
            self
        }
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
            z: self.z + rhs.z,
        }
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        self + rhs * -1.
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self {
            x: self.x * k,
            y: self.y * k,
            z: self.z * k,
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Body {
    pub p: Vec3,
    pub v: Vec3,
}

impl Body {
    pub fn pull(&mut self, center: Vec3, mass: f32, dt: f32) {
        let d = center - self.p;
        let r2 = d.norm2().max(0.0001);
        self.v += d * (dt * mass / (r2 * r2.sqrt()));
    }
}

// Uniform points in a ball keep injected clouds compact in every projection.
fn cloud(rng: &mut fastrand::Rng) -> Vec3 {
    loop {
        let p = Vec3 {
            x: rng.f32() * 2. - 1.,
            y: rng.f32() * 2. - 1.,
            z: rng.f32() * 2. - 1.,
        };
        if p.norm2() < 1. {
            return p;
        }
    }
}

pub fn stir(body: &mut Body, at: Vec3, sweep: Vec3) {
    let offset = body.p - at;
    let t = (1. - offset.norm2() / 0.64).max(0.);
    if t > 0. {
        let impulse = sweep.limit(0.65) * 1.7 + offset.unit() * 0.48;
        body.v = (body.v + impulse * (t * t)).limit(5.);
    }
}

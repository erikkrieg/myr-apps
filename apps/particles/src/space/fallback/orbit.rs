use crate::space::{Body, Vec3};
use std::f64::consts::{PI, TAU};

// With GM = 1 the parabolic time scale sqrt(2 * pericenter^3) is 0.5.
// Fitting the approach in the GALEX animation gives about 0.26 days.
pub(super) const DAY: f64 = 0.5 / 0.26;

#[derive(Clone, Copy)]
pub(super) struct Orbit {
    axis: Vec3,
    momentum: f64,
    eccentricity: f64,
    semimajor: f64,
    root: f64,
    mean: f64,
    last_anomaly: Option<f64>,
}

impl Orbit {
    pub(super) fn new(body: Body) -> Self {
        let [x, y, vx, vy] = [body.p.x, body.p.y, body.v.x, body.v.y].map(f64::from);
        let radius = x.hypot(y).max(1e-8);
        let momentum = x * vy - y * vx;
        let direction = Vec3::xy(
            (momentum * vy - x / radius) as f32,
            (-momentum * vx - y / radius) as f32,
        );
        // Use the near-parabolic limit for escape-speed launches.
        let semimajor = (2. / radius - vx * vx - vy * vy).recip().clamp(-1e9, 1e9);
        let root = semimajor.abs().sqrt();
        let eccentricity = (1. - momentum * momentum / semimajor).max(0.).sqrt();
        let radial = (x * vx + y * vy) / root;
        let (axis, mean) = if eccentricity < 1e-5 {
            (body.p.unit(), 0.)
        } else if semimajor > 0. {
            (
                direction.unit(),
                radial.atan2(1. - radius / semimajor) - radial,
            )
        } else {
            (direction.unit(), radial - (radial / eccentricity).asinh())
        };
        Self {
            axis,
            momentum,
            eccentricity,
            semimajor,
            root,
            mean,
            last_anomaly: None,
        }
    }

    pub(super) fn bound(&self) -> bool {
        self.semimajor > 0.
    }

    pub(super) fn pericenter(&self) -> f64 {
        self.momentum.powi(2) / (1. + self.eccentricity)
    }

    pub(super) fn closest(&self) -> Body {
        let r = self.pericenter();
        Body {
            p: self.axis * r as f32,
            v: self.axis.tangent() * (self.momentum / r) as f32,
        }
    }

    fn time_scale(&self) -> f64 {
        self.semimajor.abs() * self.root
    }

    pub(super) fn until_pericenter(&self) -> Option<f64> {
        if self.mean <= 0. {
            Some(-self.mean * self.time_scale())
        } else {
            self.bound().then(|| (TAU - self.mean) * self.time_scale())
        }
    }

    pub(super) fn until_tidal_radius(&self) -> Option<f64> {
        if self.pericenter() > 1.00001 {
            return None;
        }
        let before_closest = self.until_pericenter()?;
        let radial = (2. - 1. / self.semimajor - self.momentum.powi(2))
            .max(0.)
            .sqrt()
            / self.root;
        let mean = if self.bound() {
            radial.atan2(1. - 1. / self.semimajor) - radial
        } else {
            radial - (radial / self.eccentricity).asinh()
        };
        Some((before_closest - mean * self.time_scale()).max(0.))
    }

    pub(super) fn advance(&mut self, time: f64) {
        self.mean += time / self.time_scale();
    }

    pub(super) fn return_progress(&self) -> f32 {
        if self.bound() {
            ((2. * self.mean / PI - 1.) as f32).clamp(0., 1.)
        } else {
            0.
        }
    }

    pub(super) fn redirect(&mut self, body: Body) {
        let mut next = Self::new(body);
        // A newly fitted orbit puts the inbound leg at a negative
        // anomaly. Keep its winding so we still detect the next return.
        if next.bound() && next.mean < 0. && self.mean - next.mean > PI {
            next.mean += TAU;
        }
        *self = next;
    }

    pub(super) fn since_return(&self) -> Option<f64> {
        (self.bound() && self.mean >= TAU).then(|| (self.mean - TAU) * self.time_scale())
    }

    // Solving Kepler's equation lets one step cover the fast pericenter
    // passage without integrating a half-day drift across the black hole.
    fn anomaly(&mut self) -> (f64, f64) {
        let e = self.eccentricity;
        let bound = self.bound();
        let m = if bound && self.mean.abs() > PI {
            (self.mean + PI).rem_euclid(TAU) - PI
        } else {
            self.mean
        };
        if m == 0. {
            self.last_anomaly = None;
            return (0., 1.);
        }
        // Most steps cover a short arc. Reuse the previous root as a
        // starting point, except across the ±π wrap on bound orbits.
        let previous = self
            .last_anomaly
            .take()
            .filter(|z| !bound || (z - m).abs() < PI);
        let mut z = if let Some(z) = previous {
            z
        } else if e < 0.8 {
            m
        } else if !bound && m.abs() > 1. {
            (m / e).asinh()
        } else {
            (6. * m).cbrt()
        };
        // Both forms of Kepler's equation have second derivative e*s.
        // Halley's method converges quickly even on near-parabolic paths.
        for _ in 0..12 {
            let (s, c, f, slope) = if bound {
                let (s, c) = z.sin_cos();
                (s, c, z - e * s - m, 1. - e * c)
            } else {
                let s = z.sinh();
                let c = (1. + s * s).sqrt();
                (s, c, e * s - z - m, e * c - 1.)
            };
            let delta = f * slope / (slope * slope - 0.5 * f * e * s);
            if delta.abs() < 1e-12 {
                self.last_anomaly = Some(z);
                return (s, c);
            }
            z -= delta;
        }
        // A half-day step can jump across pericenter. Retry from the
        // original Kepler estimate if the previous root failed.
        if previous.is_some() {
            return self.anomaly();
        }
        if bound {
            z.sin_cos()
        } else {
            (z.sinh(), z.cosh())
        }
    }

    pub(super) fn state(mut self) -> Body {
        self.sample()
    }

    pub(super) fn sample(&mut self) -> Body {
        let (s, c) = self.anomaly();
        let x = self.semimajor * (c - self.eccentricity);
        let y = self.momentum * self.root * s;
        let radius = (self.semimajor * (1. - self.eccentricity * c)).max(1e-8);
        let plane = |a: f64, b: f64| self.axis * a as f32 + self.axis.tangent() * b as f32;
        Body {
            p: plane(x, y),
            v: plane(-self.root * s / radius, self.momentum * c / radius),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conic_orbits_recover_the_launch_and_conserve_energy() {
        for speed in [0.5, 1.0, 2_f32.sqrt(), 2.] {
            let body = Body {
                p: Vec3::xy(-1., 0.),
                v: Vec3::xy(0., speed),
            };
            let energy = |b: Body| 0.5 * b.v.norm2() - 1. / b.p.length();
            let mut orbit = Orbit::new(body);
            orbit.advance(-10. * DAY);
            let start = orbit.state();
            assert!((energy(start) - energy(body)).abs() < 1e-5);
            let recovered = Orbit::new(start).state();
            assert!((start.p - recovered.p).length() < 1e-4);
            assert!((start.v - recovered.v).length() < 1e-5);
            orbit.advance(10. * DAY);
            let end = orbit.state();
            assert!((body.p - end.p).length() < 1e-4);
            assert!((body.v - end.v).length() < 1e-4);
        }
    }

    #[test]
    fn reusing_the_anomaly_matches_independent_solves_across_close_passes() {
        for speed in [0.5, 1., 1.41, 2_f32.sqrt(), 1.42, 2.] {
            let mut orbit = Orbit::new(Body {
                p: Vec3::xy(-0.5, 0.),
                v: Vec3::xy(0., speed * 2_f32.sqrt()),
            });
            orbit.advance(-2. * DAY - 2. * DAY / 1440.);
            for i in 0..180 {
                let dt = if (4..=7).contains(&i) {
                    DAY / 1440.
                } else {
                    DAY / 2.
                };
                orbit.advance(dt);
                let independent = Orbit {
                    last_anomaly: None,
                    ..orbit
                }
                .state();
                let cached = orbit.sample();
                assert!((cached.p - independent.p).length() < 2e-5);
                assert!((cached.v - independent.v).length() < 2e-5);
            }
        }
    }

    #[test]
    fn crossing_time_distinguishes_a_plunge_from_a_flyby() {
        let path = |v| {
            Orbit::new(Body {
                p: Vec3::xy(10., 0.),
                v,
            })
        };
        assert!(path(Vec3::xy(0., 0.32)).until_tidal_radius().is_none());
        assert!(path(Vec3::xy(0.7, 0.)).until_tidal_radius().is_none());
        for speed in [0.2, 0.6] {
            let mut orbit = path(Vec3::xy(-speed, 0.05));
            let crossing = orbit.until_tidal_radius().unwrap();
            assert!(crossing > 0. && crossing < orbit.until_pericenter().unwrap());
            orbit.advance(crossing);
            assert!((orbit.state().p.length() - 1.).abs() < 1e-4);
        }
    }

    #[test]
    fn fitting_a_velocity_change_keeps_the_inbound_leg_of_a_return() {
        let mut orbit = Orbit::new(Body {
            p: Vec3::xy(1., 0.),
            v: Vec3::xy(0., 1.2),
        });
        orbit.advance(TAU * orbit.time_scale() - 0.25);
        let mut body = orbit.state();
        body.v.x += 0.001;
        orbit.redirect(body);
        assert_eq!(orbit.return_progress(), 1.);
        assert!(orbit.since_return().is_none());
        let remaining = orbit.until_pericenter().unwrap();
        assert!((0.2..0.3).contains(&remaining));
        orbit.advance(remaining + 0.1);
        assert!((orbit.since_return().unwrap() - 0.1).abs() < 1e-6);

        let mut approaching = Orbit::new(body);
        approaching.redirect(body);
        approaching.advance(remaining + 0.1);
        assert_eq!(approaching.return_progress(), 0.);
        assert!(approaching.since_return().is_none());
    }
}

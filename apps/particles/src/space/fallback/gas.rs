use super::{Parcel, Stream, Vec3};

// Only the inner flow needs to exchange momentum. Units are tidal radii,
// with GM = 1. Resolution and cost are independent of the display.
const SIDE: usize = 48;
const SPACING: f32 = 0.75;
const MASS_FLOOR: f32 = 5e-6;

#[derive(Clone, Copy, Default)]
struct Moments {
    mass: f32,
    momentum: Vec3,
    speed_squared_sum: f32,
}

#[derive(Clone, Copy, Default)]
struct Flow {
    velocity: Vec3,
    variance: f32,
    filling: f32,
    exchange: f32,
}

impl Moments {
    fn flow(self, dt: f32) -> Flow {
        if self.mass == 0. {
            return Flow::default();
        }
        let scale = self.mass.recip();
        let velocity = self.momentum * scale;
        let variance = (self.speed_squared_sum * scale - velocity.norm2()).max(0.);
        let filling = self.mass / (self.mass + MASS_FLOOR);
        let rate = 0.01 * dt * variance.sqrt();
        Flow {
            velocity,
            variance,
            filling,
            exchange: filling * rate / (1. + rate),
        }
    }
}

fn footprint(p: Vec3) -> Option<[(usize, f32); 4]> {
    let x = p.x / SPACING + (SIDE / 2) as f32;
    let y = p.y / SPACING + (SIDE / 2) as f32;
    let inside = 0. ..(SIDE - 1) as f32;
    if !inside.contains(&x) || !inside.contains(&y) {
        return None;
    }
    let i = y as usize * SIDE + x as usize;
    let (u, v) = (x.fract(), y.fract());
    Some([
        (i, (1. - u) * (1. - v)),
        (i + 1, u * (1. - v)),
        (i + SIDE, (1. - u) * v),
        (i + SIDE + 1, u * v),
    ])
}

#[derive(Clone, Default)]
pub(super) struct Grid {
    moments: Vec<Moments>,
    flow: Vec<Flow>,
}

impl Grid {
    pub(super) fn mix(&mut self, streams: &mut [Stream], dt: f32) {
        let mut gas = streams
            .iter()
            .flat_map(|s| &s.gas)
            .filter(|p| p.returns > 0)
            .peekable();
        if gas.peek().is_none() {
            return;
        }

        self.moments.clear();
        self.moments.resize(SIDE * SIDE, Moments::default());
        for parcel in gas {
            if let Some(points) = footprint(parcel.body.p) {
                for (i, w) in points {
                    let mass = w * parcel.weight * parcel.active_fraction;
                    let cell = &mut self.moments[i];
                    cell.mass += mass;
                    cell.momentum += parcel.body.v * mass;
                    cell.speed_squared_sum += mass * parcel.body.v.norm2();
                }
            }
        }
        self.flow.clear();
        self.flow
            .extend(self.moments.iter().map(|cell| cell.flow(dt)));
        for parcel in streams
            .iter_mut()
            .flat_map(|s| &mut s.gas)
            .filter(|p| p.returns > 0)
        {
            self.exchange(parcel, dt);
        }
    }

    fn exchange(&self, parcel: &mut Parcel, dt: f32) {
        let mut variance = 0.;
        let mut impulse = Vec3::ZERO;
        if let Some(points) = footprint(parcel.body.p) {
            // The same weights on deposit and pickup make the impulses
            // sum to zero in each cell, even for unequal parcel masses.
            for (i, w) in points {
                let cell = self.flow[i];
                let relative = cell.velocity - parcel.body.v;
                variance += w * cell.filling * (relative.norm2() + cell.variance).min(0.36);
                impulse += relative * (w * cell.exchange * parcel.active_fraction);
            }
        }
        if impulse.norm2() > 0. {
            parcel.body.v += impulse;
            parcel.orbit.redirect(parcel.body);
        }
        // Inside one cell a fast bend can look like two opposed streams.
        // Reduce the inferred heating there and let the hot gas cool away
        // from crossings.
        let r2 = parcel.body.p.norm2();
        let shear = variance.sqrt() * r2 / (r2 + SPACING * SPACING);
        let elapsed = dt * parcel.active_fraction;
        let rate = 0.25 * elapsed;
        parcel.dispersion = (parcel.dispersion + rate * shear) / (1. + rate);
        let expansion = 0.006 + parcel.dispersion * (0.095 + 0.09 * parcel.layer.abs());
        parcel.width = ((parcel.width + elapsed * expansion) / (1. + elapsed * 0.0045)).min(2.4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::fallback::{Body, Orbit};
    use fastrand::Rng;

    fn stream(count: usize, speed: f32, weight: f32, active_fraction: f32) -> Stream {
        let body = Body {
            p: Vec3::xy(3.2, 0.1),
            v: Vec3::xy(0., speed),
        };
        let gas = (0..count)
            .map(|_| Parcel {
                orbit: Orbit::new(body),
                body,
                weight: weight / count as f32,
                layer: 0.,
                depth: 0.,
                returns: 1,
                active_fraction,
                dispersion: 0.,
                width: 0.,
            })
            .collect();
        Stream {
            incoming: None,
            release_day: None,
            pass_day: None,
            gas,
            samples: count,
            rng: Rng::with_seed(13),
        }
    }

    #[test]
    fn counterflow_heats_gas_and_exchanges_momentum_across_streams() {
        let mut grid = Grid::default();
        let mut streams = [stream(1, 0.5, 0.25, 0.5), stream(1, -0.5, 0.75, 1.)];
        grid.mix(&mut streams, 1.);
        let a = &streams[0].gas[0];
        let b = &streams[1].gas[0];
        let momentum = a.body.v * a.weight + b.body.v * b.weight;
        assert!((momentum - Vec3::xy(0., -0.25)).length() < 1e-6);
        assert!(a.body.v.y < 0.5 && b.body.v.y > -0.5);
        assert!(a.dispersion > 0. && b.dispersion > 0.);

        let mut parallel = [stream(1, 0.5, 0.25, 0.5), stream(1, 0.5, 0.75, 1.)];
        grid.mix(&mut parallel, 1.);
        assert!(a.width > parallel[0].gas[0].width);
        assert!(b.width > parallel[1].gas[0].width);
        assert_eq!(parallel[1].gas[0].body.v, Vec3::xy(0., 0.5));
    }

    #[test]
    fn exchange_depends_on_mass_instead_of_sample_count() {
        let mut grid = Grid::default();
        let mix = |grid: &mut Grid, count| {
            let mut streams = [stream(1, 0.5, 0.2, 1.), stream(count, -0.25, 0.5, 1.)];
            grid.mix(&mut streams, 1.);
            let parcel = &streams[0].gas[0];
            (parcel.body.v, parcel.width)
        };
        let (a, width) = mix(&mut grid, 1);
        let (b, split) = mix(&mut grid, 64);
        assert!((a - b).length() < 1e-6);
        assert!((width - split).abs() < 1e-6);
    }

    #[test]
    fn outgoing_and_distant_debris_do_not_heat_the_inner_flow() {
        let mut streams = [stream(1, 0.5, 0.3, 1.), stream(2, -0.5, 0.5, 1.)];
        streams[1].gas[0].returns = 0;
        streams[1].gas[1].body.p = Vec3::xy(24., 1.);
        Grid::default().mix(&mut streams, 1.);
        assert_eq!(streams[0].gas[0].dispersion, 0.);
        assert_eq!(streams[1].gas[0].width, 0.);
        assert_eq!(streams[1].gas[1].dispersion, 0.);
    }
}

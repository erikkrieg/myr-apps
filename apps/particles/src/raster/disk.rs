use super::{
    Projection,
    light::{Color, Light, mix},
    space::{GOLD, ICE, exposure},
};
use crate::space::{
    Vec3,
    flow::{Flow, Particle},
};

fn nearest(flow: &Flow, point: Vec3) -> usize {
    usize::from(
        flow.holes.len() == 2
            && (point - flow.holes[1].body.p).norm2() < (point - flow.holes[0].body.p).norm2(),
    )
}

// On the disk plane the lens strength grows linearly with depth. That makes
// the primary image invertible along the line from the hole to the click.
pub(super) fn source_position(view: Projection, flow: &Flow, point: Vec3) -> Vec3 {
    let hole = flow.holes[nearest(flow, point)];
    let offset = point - hole.body.p;
    let delta = view.screen(offset) - view.origin;
    if delta.z >= 0. {
        return point;
    }
    let r2 = delta.x * delta.x + delta.y * delta.y;
    let strength = einstein_squared(view, hole.shadow * view.scale, delta.z);
    hole.body.p + offset * (r2 / (r2 + strength))
}

fn einstein_squared(view: Projection, radius: f32, depth: f32) -> f32 {
    -depth * view.scale * radius * 1.12
}

#[derive(Clone, Copy)]
struct Shadow {
    center: Vec3,
    radius: f32,
    color: Color,
}

struct ImagePair {
    primary: Vec3,
    secondary: Option<Vec3>,
    trail: Vec3,
}

impl Shadow {
    fn bend(self, view: Projection, p: Vec3, trail: Vec3) -> ImagePair {
        let delta = p - self.center;
        if delta.z >= 0. {
            return ImagePair {
                primary: p,
                secondary: None,
                trail,
            };
        }
        let r = (delta.x * delta.x + delta.y * delta.y).sqrt().max(0.01);
        let strength = einstein_squared(view, self.radius, delta.z);
        let shift = ((r * r + 4. * strength).sqrt() - r) * 0.5;
        let dir = Vec3::xy(delta.x, delta.y) * (1. / r);
        let radial = trail.x * dir.x + trail.y * dir.y;
        let tangent = trail.y * dir.x - trail.x * dir.y;
        ImagePair {
            primary: p + dir * shift,
            secondary: (shift > self.radius).then_some(self.center - dir * shift),
            trail: dir * (radial * (r + shift) / (r + 2. * shift))
                + dir.tangent() * (tangent * (1. + shift / r).min(3.)),
        }
    }
}

fn emission(grain: &Particle, hot: f32, disk: Option<Color>) -> (Color, f32) {
    let (base, intensity) = if let Some(color) = disk {
        let p = grain.body.p;
        let outer = mix(
            [0.84, 0.28, 0.52],
            [0.23, 0.34, 1.],
            0.5 + 0.5 * (p.x * 0.65 + p.y * 0.9).sin(),
        );
        let disk = mix(color, [1., 0.95, 0.81], 0.4 * hot);
        (
            mix(outer, disk, ((hot - 0.06) * 6.).clamp(0., 1.)),
            0.18 - 0.084 * hot,
        )
    } else {
        (
            mix([1., 0.062, 0.008], [1., 0.81, 0.46], hot.powf(1.28)),
            0.24 + 0.11 * hot,
        )
    };
    let flare = if grain.cluster {
        [0.51, 0.86, 1.]
    } else {
        [0.21, 0.65, 1.]
    };
    (
        mix(base, flare, grain.heat),
        intensity * (1. + grain.heat * 2.),
    )
}

pub(super) fn draw(image: &mut Light, view: Projection, sim: &Flow) {
    let strength = exposure(view.scale, sim.particles.len());
    let shadows: Vec<_> = sim
        .holes
        .iter()
        .enumerate()
        .map(|(i, hole)| Shadow {
            center: view.screen(hole.body.p),
            radius: view.scale * hole.shadow,
            color: if i == 0 { GOLD } else { ICE },
        })
        .collect();
    let mut foreground = Vec::new();
    for grain in &sim.particles {
        let body = grain.body;
        let p = view.screen(body.p);
        let velocity = view.screen(body.v) - view.origin;
        let shadow = shadows[nearest(sim, body.p)];
        let delta = p - shadow.center;
        let distance = (delta.x * delta.x + delta.y * delta.y).sqrt();
        let hot =
            (shadow.radius * 1.32 / (distance + delta.z.abs() * view.scale).max(0.01)).min(1.);
        let beaming = (1. + 0.18 * velocity.z).clamp(0.4, 1.85);
        let (color, intensity) = emission(grain, hot, (shadows.len() == 2).then_some(shadow.color));
        let power = strength * intensity * beaming.powi(2);
        let trail = velocity * (0.155 - 0.114 * hot);
        if delta.z > 0. && distance < shadow.radius + trail.x.abs() + trail.y.abs() {
            foreground.push((p, trail, color, power));
        } else {
            let rays = shadow.bend(view, p, trail);
            image.streak(rays.primary, rays.primary - rays.trail, color, power);
            if let Some(second) = rays.secondary {
                image.streak(second, second + rays.trail * 0.55, color, power * 0.58);
            }
        }
    }
    for shadow in &shadows {
        image.hole(shadow.center, shadow.radius, shadow.color);
    }
    for (p, tail, tint, power) in foreground {
        image.streak(p, p - tail, tint, power);
    }
    if let Some(star) = sim.donor {
        let rays = shadows[0].bend(view, view.screen(star.p), Vec3::ZERO);
        image.glow(rays.primary, view.scale * 0.27, ICE, 3.4);
        image.glow(rays.primary, view.scale * 0.14, [1.; 3], 6.);
        if let Some(second) = rays.secondary {
            image.glow(second, view.scale * 0.087, ICE, 2.);
        }
    }
    if let Some(age) = sim.since_merger
        && age < 68
    {
        let radius = (0.62 + age as f32 * 0.105) * view.scale;
        let strength = (1. - age as f32 / 68.).powi(2);
        image.region(view.origin, radius * 1.6, |pixel, x, y| {
            let d = ((x * x + y * y).sqrt() - radius) / (view.scale * 0.17);
            let flash = strength * 3. / (1. + d * d);
            for c in 0..3 {
                pixel[c] += [0.48, 0.92, 1.][c] * flash;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{World, raster::Orbit};

    #[test]
    fn a_click_maps_back_to_the_primary_image_on_both_sides_of_the_disk() {
        let world = World::Flow(Flow::new(100, 10, None));
        for tilt in [0.25, 1.36, -1.3, 2.6] {
            let view = Projection::new(
                &world,
                [640, 360],
                Orbit {
                    yaw: 1.,
                    tilt,
                    zoom: 1.4,
                },
            );
            let World::Flow(flow) = &world else {
                unreachable!()
            };
            let shadow = Shadow {
                center: view.origin,
                radius: flow.holes[0].shadow * view.scale,
                color: GOLD,
            };
            for point in [Vec3::xy(-2., 1.), Vec3::xy(1.6, 1.5)] {
                let px = shadow.bend(view, view.screen(point), Vec3::ZERO).primary;
                assert!((view.pick(&world, px.x, px.y) - point).length() < 1e-4);
            }
        }
    }
}

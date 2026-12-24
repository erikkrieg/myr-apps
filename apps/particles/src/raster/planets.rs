use super::{
    Projection,
    light::{Color, Light, mix},
    space::exposure,
    star,
};
use crate::space::{
    Vec3,
    planets::{Nursery, Planet},
};

pub(super) fn draw(image: &mut Light, view: Projection, sim: &Nursery) {
    let strength = exposure(view.scale, sim.budget);
    let soft = (view.scale * 0.1 * (30_000. / sim.budget as f32).sqrt()).clamp(2., 8.);
    for grain in &sim.dust {
        let p = view.screen(grain.p);
        let hot = ((4.5 - grain.orbit) / 3.6).clamp(0., 1.);
        let color = mix([0.10, 0.38, 0.84], [1., 0.36, 0.055], hot);
        let power = strength * grain.density * (0.4 + 0.51 * hot);
        let trail = view.screen(grain.p - grain.p.tangent() * 0.043);
        image.gas(p, soft, color, power * 2.25);
        image.streak(p, trail, color, power * 0.19);
    }

    let mut planets: Vec<_> = sim
        .planets
        .iter()
        .map(|body| (view.screen(body.p), body))
        .collect();
    planets.sort_by(|a, b| a.0.z.total_cmp(&b.0.z));
    for (p, planet) in &planets {
        if p.z < 0. {
            sphere(image, view, *p, planet, sim.budget);
        }
    }
    star::photosphere(image, view.origin, view.scale * 0.32, sim.age);
    for (p, planet) in planets {
        if p.z >= 0. {
            sphere(image, view, p, planet, sim.budget);
        }
    }
}

fn sphere(image: &mut Light, view: Projection, p: Vec3, body: &Planet, budget: usize) {
    let radius = (view.scale * body.radius(budget)).max(1.);
    let mut sun = view.origin - p;
    sun.z *= view.scale;
    let sun = sun.unit();
    let tint: Color = if body.orbit < 2. {
        [1., 0.25, 0.092]
    } else if body.orbit < 3.4 {
        [1., 0.61, 0.23]
    } else {
        [0.15, 0.64, 0.97]
    };
    image.glow(p, radius * 1.5, tint, 0.84);
    image.region(p, radius + 1., |pixel, x, y| {
        let (u, v) = (x / radius, y / radius);
        let d = u * u + v * v;
        let coverage = (0.5 + radius * (1. - d.sqrt())).clamp(0., 1.);
        if coverage <= 0. {
            return;
        }
        let z = (1. - d).max(0.).sqrt();
        let direct = (u * sun.x + v * sun.y + z * sun.z + 0.09).max(0.);
        let rim = (1. - z).powi(2);
        let latitude = v + 0.22 * u - 0.14 * z;
        let bands = 0.5 + (latitude * 17. + (latitude * 9.).cos()).sin() * 0.5;
        let albedo = mix(tint, [1., 0.90, 0.77], 0.31 * bands);
        let color = std::array::from_fn(|c| {
            albedo[c] * (0.38 - 0.12 * v + 3.4 * direct) + (0.35 + 1.09 * direct) * rim
        });
        *pixel = mix(*pixel, color, coverage);
    });
}

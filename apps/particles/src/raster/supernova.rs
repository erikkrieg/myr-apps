use super::{
    Projection,
    light::{Light, mix},
    star,
};
use crate::space::supernova::{STAR, Supernova};

pub(super) fn draw(image: &mut Light, view: Projection, sim: &Supernova) {
    let ignition = sim.ignition();
    let star = view.scale * STAR;
    let radius = sim.radius();
    let shell = view.scale * radius;
    let center = view.origin;
    let heat = (STAR / radius).powi(2);

    if ignition < 1. {
        star::photosphere(image, center, star * (1. - ignition), sim.age);
    }
    if ignition == 0. {
        return;
    }

    let hot = [1., 0.65, 0.23];
    let core = mix(hot, [0.38, 0.78, 1.], ignition);
    image.glow(center, star * 1.15, hot, 6. * ignition * heat.powi(2));
    image.glow(center, (star * 0.13).max(1.2), core, 6. * ignition);
    image.glow(center, (star * 0.04).max(0.7), [1.; 3], 48. * ignition);

    let weight = shell * shell / sim.debris.len() as f32;
    let spread = (weight.sqrt() * 4.3).clamp(2.2, 9.);
    let power = ignition * (1. + heat) * (weight * 2.2).min(8.);
    for grain in &sim.debris {
        let distance = STAR + (radius - STAR) * grain.speed;
        let p = view.screen(grain.direction * distance);
        let cool = if grain.outer {
            mix(
                [1., 0.048, 0.022],
                [1., 0.46, 0.035],
                (grain.density * 0.38).min(1.),
            )
        } else {
            mix(
                [0.025, 0.19, 1.],
                [0.032, 0.95, 0.85],
                (grain.density * 0.64).min(1.),
            )
        };
        let color = mix(cool, hot, heat.powi(2));
        let flux = power * grain.density * (0.83 + 0.38 * p.z / radius);
        image.gas(p, spread, color, flux * 1.55);
        image.streak(p, p + (center - p) * 0.045, color, 0.065 * flux);
    }
}

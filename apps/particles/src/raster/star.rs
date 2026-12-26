use super::{
    Projection,
    light::{Light, add},
};
use crate::space::{Body, Vec3, tidal::STAR_RADIUS};

fn lattice(x: i32, y: i32) -> f32 {
    let h = (x as u32).wrapping_mul(50_758_911) ^ (y as u32).wrapping_mul(3_415_038_911);
    let h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    let h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn noise(x: f32, y: f32) -> f32 {
    let i = x.floor() as i32;
    let j = y.floor() as i32;
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let u = smooth(x - i as f32);
    let v = smooth(y - j as f32);
    let row = |y| lattice(i, y) * (1. - u) + lattice(i + 1, y) * u;
    row(j) * (1. - v) + row(j + 1) * v
}

fn granulation(p: Vec3, time: f32, radius: f32) -> f32 {
    let x = p.x - time + 0.08 * (6. * p.y + time).sin();
    let flow = noise(6. * x, 6. * p.y);
    let cells = noise(19. * x + 2.3 * flow, 19. * p.y - time);
    let grain = noise(42. * x - 2. * cells, 42. * p.y + flow);
    // Fade subpixel detail as the core shrinks to keep the surface from sparkling.
    let detail = (grain - 0.5) * (radius / 32.).min(1.);
    0.36 * flow + 0.32 * cells + 0.32 * (0.5 + detail)
}

pub(super) fn draw(image: &mut Light, view: Projection, star: Body, fraction: f32, age: u64) {
    let center = view.screen(star.p);
    let radius = (view.scale * STAR_RADIUS * fraction.sqrt()).max(0.8);
    let stretch = 1. - fraction;
    let axis = ((view.origin - center).unit() + star.v.unit() * (1.6 * stretch)).unit();
    surface(image, center, radius, age, axis, stretch);
}

pub(super) fn photosphere(image: &mut Light, center: Vec3, radius: f32, age: u64) {
    surface(image, center, radius.max(0.8), age, Vec3::xy(1., 0.), 0.);
}

fn surface(image: &mut Light, center: Vec3, radius: f32, age: u64, axis: Vec3, stretch: f32) {
    let time = age as f32 * 0.0075;
    image.glow(center, radius * 1.36, [1., 0.46, 0.17], 2.8);

    let near = 1. + 1.6 * stretch;
    let far = 1. + 0.35 * stretch;
    image.region(center, radius * near * 1.5, |pixel, x, y| {
        // Undo the tidal stretch so the texture travels with the surface.
        let along = (x * axis.x + y * axis.y) / radius;
        let cross = (y * axis.x - x * axis.y) / radius;
        let u = along / if along > 0. { near } else { far };
        let v = cross * (1. + stretch * (0.7 + u.max(0.)));
        let r = (u * u + v * v).sqrt();
        if r > 1.5 {
            return;
        }
        let p = axis * u + axis.tangent() * v;
        let plasma = granulation(p, time, radius);
        let edge = 1. + (plasma - 0.5) * 0.049;
        let coverage = ((edge - r) * radius + 0.5).clamp(0., 1.);
        let limb = (1. - r * r).max(0.).sqrt();
        let heat = (0.30 + 0.70 * limb) * (0.14 + plasma.powi(2) * 4.4);
        let color = [1., 0.18 + 0.14 * heat, 0.008 + 0.07 * heat * heat];
        add(pixel, color, 7.2 * heat * coverage);

        let radial = p * (8. / r.max(0.03));
        let flare = noise(radial.x + time, radial.y);
        let haze = (-(r - edge).abs() * (38. - 23. * flare)).exp();
        let wisps = ((1.47 - r) * 2.2).clamp(0., 1.) * flare.powi(4);
        add(
            pixel,
            [1., 0.27, 0.032],
            haze * (1.1 + 22. * plasma.powi(3)),
        );
        add(pixel, [1., 0.19, 0.012], wisps * plasma.powi(3) * 5.8);
    });
}

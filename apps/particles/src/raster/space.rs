use super::{
    Orbit, Projection,
    light::{Color, Light, mix},
};
use crate::{
    World,
    space::{
        Vec3,
        lensing::Sky,
        photons::{self, PhotonLab},
        tidal::{self, Disruption, Stream},
    },
};
use fastrand::Rng;
use myr::graphics::{Camera, Canvas};

pub(super) const GOLD: Color = [1., 0.45, 0.11];
pub(super) const ICE: Color = [0.09, 0.55, 1.];

pub fn draw(canvas: &mut Canvas, world: &World, orbit: Orbit) {
    let view = Projection::new(world, canvas.size(), orbit);
    let mut image = Light::new(canvas.size());
    if !matches!(world, World::Lensing(_)) {
        let mut rng = Rng::with_seed(139);
        for _ in 0..image.width * image.height / 420 {
            let p = Vec3::xy(
                rng.f32() * image.width as f32,
                rng.f32() * image.height as f32,
            );
            let color = mix([0.34, 0.51, 1.], [1., 0.74, 0.46], rng.f32());
            image.point(p, color, 0.18 + rng.f32().powi(5) * 1.8);
        }
    }
    let bloom = match world {
        World::Tidal(sim) => {
            tidal(&mut image, view, sim);
            0.83
        }
        World::Photons(sim) => {
            photons(&mut image, view, sim);
            1.45
        }
        World::Lensing(sky) => {
            lensing(&mut image, view, sky, orbit);
            0.77
        }
        World::Flow(sim) => {
            super::disk::draw(&mut image, view, sim);
            0.85
        }
        _ => unreachable!(),
    };
    image.finish(canvas, bloom);
}

pub fn guide(canvas: &mut Canvas, view: Projection, origin: Vec3, target: Vec3) {
    let p = view.screen(origin);
    let end = view.screen(target);
    let points = |v: Vec3| [v.x.round() as i32, v.y.round() as i32];
    let color = [252, 243, 192];
    let length = (end - p).length();
    let unit = (end - p).unit();
    let scale = (view.scale * 0.1).clamp(3., 12.);
    for axis in [Vec3::xy(scale, 0.), Vec3::xy(0., scale)] {
        canvas.line(points(p - axis), points(p + axis), color);
    }
    if length > scale {
        for i in 0..(length / scale) as usize {
            let a = p + unit * (i as f32 * scale);
            canvas.line(points(a), points(a + unit * (scale * 0.55)), color);
        }
        for sign in [-1., 1.] {
            let wing = end - unit * scale + unit.tangent() * (scale * sign * 0.55);
            canvas.line(points(wing), points(end), color);
        }
    }
}

pub(super) fn exposure(scale: f32, count: usize) -> f32 {
    ((scale / 65.).powf(1.32) * (20000. / count as f32).powf(0.76)).clamp(0.015, 8.)
}

fn stellar_core(stream: &Stream) -> Option<(Vec3, f32)> {
    if let Some(star) = stream.star {
        return Some((star.p, 1.));
    }
    if stream.color == 0 {
        return None;
    }
    // Use the same sample each frame so the light doesn't flicker as the cloud stretches.
    let grains = &stream.particles[..stream.particles.len().min(256)];
    let origin = grains.first()?.p;
    let mut sum = Vec3::ZERO;
    let mut squared = 0.;
    for grain in grains {
        let offset = grain.p - origin;
        sum += offset;
        squared += offset.norm2();
    }
    let weight = 1. / grains.len() as f32;
    let mean = sum * weight;
    let rms_radius = (squared * weight - mean.norm2()).max(0.).sqrt();
    let spread = (2. * rms_radius / tidal::STAR_RADIUS - 1.).clamp(0., 1.);
    let light = 1. - spread * spread * (3. - 2. * spread);
    (light > 0.).then_some((origin + mean, light))
}

fn tidal(image: &mut Light, view: Projection, sim: &Disruption) {
    let colors = [
        [0.83, 0.41, 0.15],
        [0.21, 0.74, 1.],
        [1., 0.18, 0.22],
        [1., 0.65, 0.14],
        [0.3, 1., 0.66],
        [0.62, 0.29, 1.],
        [1., 0.28, 0.6],
    ];
    let strength = exposure(
        view.scale,
        sim.streams.iter().map(|s| s.particles.len()).sum(),
    );
    for stream in &sim.streams {
        let color = colors[stream.color];
        let debris_fraction = if let Some((center, core)) = stellar_core(stream) {
            image.star(
                view.screen(center),
                view.scale * tidal::STAR_RADIUS,
                color,
                core,
            );
            if core == 1. {
                continue;
            }
            1. - core
        } else {
            1.
        };
        let light = if stream.color == 0 {
            0.062
        } else {
            0.59 * debris_fraction
        };
        for grain in &stream.particles {
            let from = view.screen(grain.p);
            let to = view.screen(grain.p - grain.v * 0.035);
            image.streak(from, to, color, light * strength * 0.76);
        }
    }
    image.hole(view.origin, tidal::SHADOW * view.scale, GOLD);
}

fn spectrum(hue: f32) -> Color {
    let channel = |offset: f32| {
        let wave = ((hue * 6. + offset).rem_euclid(6.) - 3.).abs() - 1.;
        0.03 + wave.clamp(0., 1.).powi(2)
    };
    [channel(0.), channel(4.), channel(2.)]
}

fn photons(image: &mut Light, view: Projection, sim: &PhotonLab) {
    // More overlapping samples would otherwise wash the spectrum out to white.
    let reference = 20_000. * (view.scale / 50.).max(1.);
    let gain = (reference / (sim.history.len() as f32).max(reference)).powf(0.78);
    for line in &sim.history {
        let power = 1. - (sim.time - line.born) as f32 / photons::TRAIL as f32;
        image.streak(
            view.screen(line.from),
            view.screen(line.to),
            spectrum(line.hue),
            power * power * 1.35 * gain,
        );
    }
    for (point, hue) in sim.heads() {
        image.point(view.screen(point), spectrum(hue), 4. * gain.sqrt());
    }
    for source in &sim.emitters {
        image.glow(
            view.screen(source.at),
            0.057 * view.scale,
            spectrum(source.hue),
            8.,
        );
    }
    image.hole(view.origin, photons::SHADOW * view.scale, [0.87, 0.58, 1.]);
}

fn lensing(image: &mut Light, view: Projection, sky: &Sky, orbit: Orbit) {
    let pad = (1.5 * view.scale).min(240.) as u32;
    let mut field = Light::new([image.width as u32 + 2 * pad, image.height as u32 + 2 * pad]);
    let dust_step = 1. / (view.scale * 0.13).clamp(2., 20.);
    let mut dust = Light::new([
        (field.width as f32 * dust_step) as u32 + 2,
        (field.height as f32 * dust_step) as u32 + 2,
    ]);
    let offset = Vec3::xy(pad as f32, pad as f32);
    let center = view.origin + offset;
    let time = sky.time as f32;
    let camera = Camera::new([center.x, center.y], view.scale, orbit.tilt)
        .with_yaw(orbit.yaw + time * 0.002);
    let power = exposure(view.scale, sky.stars.len());
    for (i, star) in sky.stars.iter().enumerate() {
        let p = star.position;
        let [x, y, z] = camera.project([p.x, p.y, p.z]);
        let distance = 16. / (16. - z);
        let screen = center + (Vec3::xy(x, y) - center) * distance;
        let color = if star.spectrum < 0.68 {
            mix([0.21, 0.36, 1.], [0.48, 0.92, 1.], star.spectrum * 1.47)
        } else {
            mix(
                [1., 0.23, 0.26],
                [1., 0.88, 0.49],
                (star.spectrum - 0.68) * 3.125,
            )
        };
        let intensity = power * star.magnitude * distance;
        field.point(screen, color, intensity * 2.2);
        if star.magnitude > 2.4 {
            field.glow(
                screen,
                (view.scale * 0.019).min(3.),
                color,
                intensity * 0.58,
            );
        }
        if i % 9 == 0 {
            let cloud = mix(
                [0.18, 0.13, 0.8],
                [0.88, 0.19, 0.08],
                (sky.phase + p.x * 0.69).sin() * 0.5 + 0.5,
            );
            dust.point(screen * dust_step, cloud, 0.061 * power);
        }
    }
    dust.soften();
    let source = view.screen(sky.source()) + offset;
    field.glow(source, view.scale * 0.235, [1., 0.32, 0.04], 1.6);
    field.glow(source, view.scale * 0.072, [1., 0.76, 0.42], 12.);
    let lenses: Vec<_> = sky
        .lenses
        .iter()
        .map(|lens| (view.screen(lens.center), lens.mass * view.scale.powi(2)))
        .collect();
    // Trace each output pixel back to the same source plane through all point lenses.
    for (y, row) in image.pixels.chunks_exact_mut(image.width).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let theta = Vec3::xy(x as f32, y as f32);
            let mut source = theta + offset;
            for &(center, mass) in &lenses {
                let d = theta - center;
                source = source - d * (mass / d.norm2().max(0.01));
            }
            let stars = field.sample(source.x, source.y);
            let haze = dust.sample(source.x * dust_step, source.y * dust_step);
            *pixel = std::array::from_fn(|i| stars[i] + haze[i]);
        }
    }
    for &lens in &sky.lenses {
        image.hole(view.screen(lens.center), view.scale * lens.shadow(), ICE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::render;

    #[test]
    fn tidal_star_has_a_white_center_and_colored_rays_at_different_loads() {
        for count in [100, 20_000] {
            let sim = Disruption::new(count, 10, false);
            let p = sim.streams[0].star.unwrap().p;
            let world = World::Tidal(sim);
            let orbit = Orbit::default();
            let size = [376, 232];
            let center = Projection::new(&world, size, orbit).screen(p);
            let frame = render(&world, orbit, size);
            let pixel = |x: i32, y: i32| {
                let a = (center.x.round() as i32 + x) as usize;
                let b = (center.y.round() as i32 + y) as usize;
                frame.pixels()[b * size[0] as usize + a]
            };
            assert!(pixel(0, 0).iter().all(|&c| c > 235));
            for (x, y) in [(-20, 0), (20, 0), (0, -20), (0, 20)] {
                let [red, _, blue] = pixel(x, y);
                assert!(blue > red && blue > pixel(18, 9)[2] + 60);
            }
        }
    }

    #[test]
    fn light_fades_as_the_star_stretches_and_stays_off_for_recycled_particles() {
        let mut sim = Disruption::new(20_000, 10, false);
        assert_eq!(stellar_core(&sim.streams[0]).unwrap().1, 1.);
        sim.launch(Vec3::xy(7.9, 0.), Vec3::xy(5., 0.));
        let mut fading = false;
        for step in 1..=145 {
            sim.step(step);
            if let Some((_, power)) = stellar_core(&sim.streams[0]) {
                fading |= power > 0. && power < 1.;
            }
            let escaping = &sim.streams[1];
            if escaping.star.is_none() {
                assert!(
                    stellar_core(escaping).is_none(),
                    "escaped star reappeared at step {step}"
                );
            }
        }
        assert!(fading);
        assert!(sim.streams.iter().all(|s| stellar_core(s).is_none()));
    }
}

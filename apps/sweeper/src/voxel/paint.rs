use crate::graphics::mix;
use fastrand::Rng;
use myr::graphics::{Rgb, Scene};

pub(super) fn tint(color: Rgb, amount: i32) -> Rgb {
    if amount >= 0 {
        mix(color, [255, 241, 164], amount)
    } else {
        mix(color, [24, 40, 51], -amount)
    }
}

pub(super) fn block(scene: &mut Scene, corner: [f32; 3], size: [f32; 3], top: Rgb) {
    let [x, y, z] = corner;
    let [w, d, h] = size;
    scene.cuboid(
        [x, y, z],
        [x + w, y + d, z + h],
        [tint(top, -38), tint(top, -28), top],
    );
}

pub(super) fn square(scene: &mut Scene, center: [f32; 3], w: f32, h: f32, color: Rgb) {
    let [x, y, z] = center;
    block(scene, [x - w * 0.5, y - w * 0.5, z], [w, w, h], color);
}

pub(super) fn patch(scene: &mut Scene, [x, y, z]: [f32; 3], width: f32, height: f32, color: Rgb) {
    scene.quad(
        [
            [x, y, z],
            [x + width, y, z],
            [x + width, y + height, z],
            [x, y + height, z],
        ],
        color,
    );
}

pub(super) fn shadow(
    scene: &mut Scene,
    [x, y, z]: [f32; 3],
    rx: f32,
    ry: f32,
    turf: Rgb,
    strength: i32,
) {
    for layer in 0..4 {
        let scale = 1. - layer as f32 * 0.207;
        let ink = tint(turf, -strength * (layer + 1) / 4);
        for (width, depth) in [(1., 0.52), (0.83, 0.81), (0.52, 1.)] {
            let (dx, dy) = (width * scale * rx, depth * scale * ry);
            patch(
                scene,
                [x - dx, y - dy, z + layer as f32 * 0.0005],
                dx * 2.,
                dy * 2.,
                ink,
            );
        }
    }
}

pub(super) fn wind(x: f32, y: f32, time: f32) -> f32 {
    ((time * 2.7 - x * 1.64 - y * 0.38).sin() * 0.72
        + (time * 4.3 - x * 0.55 + y * 1.7).sin() * 0.28)
        * (0.68 + 0.32 * (time * 0.94 - x * 0.31).sin())
}

pub(super) fn cliff(
    scene: &mut Scene,
    [x, y, z]: [f32; 3],
    width: f32,
    floor: f32,
    grass: Option<Rgb>,
    rng: &mut Rng,
) {
    let mut top = z;
    let mut level = 0;
    let clay = tint([157, 95, 62], rng.i32(-12..12));
    let shale = [64, 68, 88];
    while top > floor {
        let height = (top - floor).min(0.18);
        let base = match level {
            0..=2 => tint(clay, -level * 5),
            3 => crate::graphics::mix(clay, shale, 70),
            _ => shale,
        };
        let mut dx = 0.;
        while dx < width {
            let w = (0.12 + rng.f32() * 0.297).min(width - dx);
            let color = tint(base, rng.i32(-26..14));
            let ledge = if top - floor < 0.21 {
                rng.f32() * 0.13
            } else {
                0.
            };
            let face = |a, b, z0, z1, y| {
                [
                    [x + a, y, z0],
                    [x + b, y, z0],
                    [x + b, y, z1],
                    [x + a, y, z1],
                ]
            };
            scene.quad(face(dx, dx + w, top - height - ledge, top, y), color);
            if w > 0.04 && height > 0.07 && rng.f32() < 0.32 {
                scene.quad(
                    face(
                        dx + 0.011,
                        dx + w * 0.71,
                        top - 0.061,
                        top - 0.021,
                        y + 0.002,
                    ),
                    tint(color, 19),
                );
            }
            dx += w;
        }
        top -= height;
        level += 1;
    }
    if let Some(grass) = grass {
        let n = (width * 11.).round();
        for i in 0..n as i32 {
            let offset = x + width * i as f32 / n;
            let h = 0.147 + rng.f32() * 0.126;
            block(
                scene,
                [offset, y, z - h],
                [width / n, 0.008, h],
                tint(grass, rng.i32(-42..-14)),
            );
        }
    }
}

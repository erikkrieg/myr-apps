use crate::graphics::mix;
use myr::graphics::{Rgb, Scene};

pub(super) fn tint(color: Rgb, amount: i32) -> Rgb {
    if amount >= 0 {
        mix(color, [255, 246, 168], amount)
    } else {
        mix(color, [20, 33, 48], -amount)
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

pub(super) fn wind(x: f32, y: f32, time: f32) -> f32 {
    ((time * 2.7 - x * 1.64 - y * 0.38).sin() * 0.72
        + (time * 4.3 - x * 0.55 + y * 1.7).sin() * 0.28)
        * (0.68 + 0.32 * (time * 0.94 - x * 0.31).sin())
}

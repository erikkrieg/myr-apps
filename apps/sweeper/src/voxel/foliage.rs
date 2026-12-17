use super::paint::{block, patch, square, tint, wind};
use myr::graphics::{Rgb, Scene};

#[derive(Clone, Copy)]
pub(super) enum Plant {
    Pine,
    Oak(Rgb),
    Grass(Rgb),
}

#[derive(Clone, Copy)]
pub(super) struct Growth {
    pub point: [f32; 3],
    pub size: f32,
    pub kind: Plant,
}

impl Growth {
    pub fn draw(&self, scene: &mut Scene, t: f32) {
        let [x, y, z] = self.point;
        let w = self.size;
        let air = wind(x, y, t);
        match self.kind {
            Plant::Grass(color) => grass(scene, self.point, w, color, air),
            Plant::Pine => {
                square(scene, self.point, w * 0.182, w * 0.93, [161, 96, 50]);
                let layers = [
                    (0.96, [26, 78, 64]),
                    (0.78, [34, 105, 73]),
                    (0.59, [47, 132, 81]),
                    (0.395, [76, 157, 85]),
                    (0.186, [146, 192, 82]),
                ];
                for (level, (diameter, color)) in layers.into_iter().enumerate() {
                    let h = level as f32;
                    let center = [
                        x + air * w * (0.021 + 0.028 * h),
                        y,
                        z + w * (0.706 + 0.263 * h),
                    ];
                    let radius = diameter * w;
                    crown(scene, center, [radius, 0.56 * radius, 0.25 * w], color);
                }
            }
            Plant::Oak(color) => {
                square(scene, self.point, w * 0.215, w * 0.88, [158, 96, 54]);
                for (ox, oy, oz, width, shade) in [
                    (0., -0.1, 0.53, 1.04, -19),
                    (-0.31, 0.05, 0.66, 0.70, 0),
                    (0.3, 0.1, 0.59, 0.668, -10),
                    (0.033, 0.21, 0.71, 0.74, 6),
                    (-0.043, -0.04, 1.04, 0.86, 16),
                    (-0.21, -0.12, 1.36, 0.42, 32),
                ] {
                    let p = [x + w * (ox + air * oz * 0.087), y + oy * w, z + oz * w];
                    crown(
                        scene,
                        p,
                        [width * w, 0.79 * width * w, width * 0.50 * w],
                        tint(color, shade),
                    );
                }
            }
        }
    }
}

fn crown(scene: &mut Scene, [x, y, z]: [f32; 3], [w, d, h]: [f32; 3], leaf: Rgb) {
    for (k, offset) in [-0.4, -0.2, 0., 0.2, 0.4].into_iter().enumerate() {
        let span = d * [0.45, 0.79, 1., 0.79, 0.45][k];
        let tone = tint(leaf, [9, 4, 0, -5, -9][k]);
        let x = x + (offset - 0.10) * w;
        block(scene, [x, y - span * 0.5, z], [w * 0.204, span, h], tone);
        if k != 4 {
            patch(
                scene,
                [x + 0.028 * w, y + span * 0.27, z + h + 0.002],
                w * 0.117,
                d * 0.09,
                tint(tone, 19),
            );
        }
    }
}

fn grass(scene: &mut Scene, [x, y, z]: [f32; 3], length: f32, color: Rgb, air: f32) {
    for (i, lean) in [-0.95, -0.49, -0.05, 0.47, 0.94].into_iter().enumerate() {
        let h = length * [0.58, 0.88, 1., 0.75, 0.52][i];
        let w = length * 0.107;
        let x = x + lean * length * 0.207;
        let y = y + (i % 2) as f32 * w;
        let middle = x + length * (air * 0.105 + lean * 0.071);
        let tip = x + length * (air * 0.39 + lean * 0.188);
        let bright = tint(color, [8, 36, 15, 30, 3][i]);
        scene.quad(
            [
                [x, y, z],
                [x + w, y, z],
                [middle + w, y, z + h * 0.52],
                [middle, y, z + h * 0.52],
            ],
            tint(color, -16),
        );
        scene.quad(
            [
                [middle, y, z + h * 0.52],
                [middle + w, y, z + h * 0.52],
                [tip + w * 0.74, y, z + h],
                [tip, y, z + h],
            ],
            bright,
        );
    }
}
pub(super) fn flag(scene: &mut Scene, [x, y, z]: [f32; 3], time: f32) {
    let [x, y] = [x + 0.36, y + 0.75];
    patch(
        scene,
        [x - 0.15, y - 0.042, z + 0.002],
        0.44,
        0.16,
        [57, 91, 51],
    );
    block(
        scene,
        [x - 0.15, y - 0.085, z + 0.005],
        [0.32, 0.165, 0.095],
        [56, 52, 62],
    );
    block(
        scene,
        [x - 0.087, y - 0.056, z + 0.09],
        [0.19, 0.118, 0.09],
        [234, 179, 86],
    );
    block(
        scene,
        [x - 0.036, y - 0.03, z + 0.17],
        [0.078, 0.064, 1.05],
        [66, 37, 47],
    );
    block(
        scene,
        [x - 0.016, y + 0.037, z + 0.17],
        [0.025, 0.01, 1.04],
        [255, 235, 172],
    );
    square(scene, [x, y, z + 1.21], 0.108, 0.111, [255, 208, 74]);
    let air = wind(x, y, time);
    let pulse = time * 6.1 + x * 1.88 - y * 1.04 + air * 0.56;
    let extent = 0.47 + 0.024 * air;
    for i in 0..12 {
        let u = i as f32 / 12.;
        let phase = pulse - u * 5.9;
        let wave = phase.sin();
        let top = z + 1.185 + wave * u * (0.119 + 0.04 * air) - 0.07 * u;
        let height = 0.51 - u * 0.11;
        let left = x + 0.036 + u * extent;
        let front = y - phase.cos() * u * 0.044;
        let red = tint([235, 44, 59], (21. * phase.cos()) as i32);
        let width = extent / 12. + 0.004;
        let notch = ((u - 0.68) * 0.63).max(0.);
        for bottom in [top - height, top - height * 0.5 + notch] {
            block(
                scene,
                [left, front, bottom],
                [width, 0.064, height * 0.5 - notch],
                red,
            );
        }
        block(
            scene,
            [left, front, top],
            [width, 0.064, 0.043],
            tint(red, 26),
        );
    }
}

use super::paint::{block, patch, square, tint, wind};
use myr::graphics::{Rgb, Scene};

#[derive(Clone, Copy)]
pub(super) enum Plant {
    Pine(usize),
    Oak(Rgb),
    Grass(bool),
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
            Plant::Pine(species) => {
                square(scene, self.point, w * 0.182, w * 0.93, [161, 96, 50]);
                let colors = [
                    [
                        [32, 89, 73],
                        [38, 115, 89],
                        [44, 138, 94],
                        [86, 162, 98],
                        [155, 201, 97],
                    ],
                    [
                        [35, 87, 91],
                        [39, 114, 106],
                        [51, 136, 117],
                        [73, 163, 129],
                        [134, 199, 135],
                    ],
                    [
                        [54, 98, 54],
                        [71, 117, 56],
                        [102, 147, 67],
                        [138, 182, 64],
                        [188, 204, 85],
                    ],
                ][species];
                for (level, color) in colors.into_iter().enumerate() {
                    let diameter = [0.96, 0.78, 0.59, 0.395, 0.186][level];
                    let h = level as f32;
                    let center = [
                        x + air * w * (0.021 + 0.028 * h),
                        y,
                        z + w * (0.706 + 0.263 * h),
                    ];
                    let radius = diameter * w;
                    cluster(
                        scene,
                        center,
                        [radius, 0.56 * radius, 0.25 * w],
                        color,
                        0.16 * (x * 1.3 - y).sin(),
                    );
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
                    cluster(
                        scene,
                        p,
                        [width * w, 0.93 * width * w, width * 0.50 * w],
                        tint(color, shade),
                        0.29 + 0.095 * (y + x).cos(),
                    );
                }
            }
        }
    }
}

pub(super) fn cluster(
    scene: &mut Scene,
    [x, y, z]: [f32; 3],
    [w, d, h]: [f32; 3],
    leaf: Rgb,
    yaw: f32,
) {
    let (s, c) = yaw.sin_cos();
    let at = |u: f32, v: f32, h: f32| [x + u * w * c - v * d * s, y + u * w * s + v * d * c, z + h];
    let steps = [-0.50, -0.38, -0.215, 0.215, 0.38, 0.50];
    for (i, span) in [0.215, 0.38, 0.5, 0.38, 0.215].into_iter().enumerate() {
        let (u, v) = (steps[i], steps[i + 1]);
        let tone = tint(leaf, [13, 7, 0, -6, -11][i]);
        let side = [
            at(u, span, h),
            at(v, span, h),
            at(v, span, 0.),
            at(u, span, 0.),
        ];
        scene.quad(
            [
                at(u, span, h * 0.23),
                at(v, span, h * 0.23),
                side[2],
                side[3],
            ],
            tint(tone, -45),
        );
        scene.quad(
            [
                side[0],
                side[1],
                at(v, span, h * 0.23),
                at(u, span, h * 0.23),
            ],
            tint(tone, -33),
        );
        let (a, b) = if s >= 0. { (v, 1.) } else { (u, -1.) };
        scene.quad(
            [
                at(a, -span, h),
                at(a, span, h),
                at(a, span, 0.),
                at(a, -span, 0.),
            ],
            tint(tone, if b > 0. { -55 } else { -20 }),
        );
        scene.quad([at(u, -span, h), at(v, -span, h), side[1], side[0]], tone);
        let t = 0.52 * span;
        let u0 = u + 0.10 * (v - u);
        let u1 = u + 0.75 * (v - u);
        scene.quad(
            [
                at(u0, t, h + 0.002),
                at(u1, t, h + 0.002),
                at(u1, t + 0.08, h + 0.002),
                at(u0, t + 0.08, h + 0.002),
            ],
            tint(tone, if i % 3 == 0 { -14 } else { 18 }),
        );
    }
}

fn grass(scene: &mut Scene, [x, y, z]: [f32; 3], length: f32, golden: bool, air: f32) {
    let [root, leaf, tip] = if golden {
        [[134, 97, 36], [225, 168, 58], [255, 233, 150]]
    } else {
        [[68, 122, 44], [131, 178, 44], [207, 229, 90]]
    };
    let phase = (x * 12.53 + y * 4.38).sin();
    for (i, rise) in [0.66, 0.89, 0.61, 1., 0.69, 0.93, 0.54]
        .into_iter()
        .enumerate()
    {
        let lean = i as f32 / 6. - 0.5;
        let h = length * (rise + phase * lean * 0.36);
        let w = length * (0.083 + 0.046 * rise);
        let dx = x + lean * length * 0.491;
        let y = y + ((i % 3) as f32 - 1.) * w * 0.53;
        let drift = h * (lean * 0.47 + 0.12 + phase * 0.075 + air * 0.287);
        let tip_z = z + h + 0.049 - 0.21 * drift.abs();
        let points = |f: f32| {
            let mid = dx + drift * (0.24 * f + 0.76 * f * f);
            let v = z + (tip_z - z) * f;
            let width = w * (0.55 - 0.27 * f * f);
            [[mid - width, y, v], [mid + width, y, v]]
        };
        let [a, b] = points(0.);
        let [c, d] = points(0.36);
        let [e, f] = points(0.72);
        let [g, k] = points(1.);
        let light = if i % 2 == 0 { -8 } else { 8 };
        scene.quad([a, b, d, c], tint(root, light));
        scene.quad([c, d, f, e], tint(leaf, light));
        scene.quad(
            [e, f, k, g],
            crate::graphics::mix(leaf, tip, [68, 50, 74, 96, 43, 92, 69][i]),
        );
        if golden && i % 3 == 1 {
            square(
                scene,
                [dx + drift, y, tip_z],
                w,
                0.093 * length,
                [255, 232, 162],
            );
        }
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

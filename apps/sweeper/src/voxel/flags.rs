use super::paint::{block, patch, square, tint, wind};
use myr::graphics::Scene;

pub(super) fn standing(scene: &mut Scene, [x, y, z]: [f32; 3], time: f32) {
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

pub(super) fn fallen(scene: &mut Scene, [x, y, z]: [f32; 3]) {
    let post = [69, 37, 43];
    let gold = [252, 190, 60];
    let splinter = [255, 222, 150];
    let cloth = [225, 40, 55];
    let ground = z + 0.041;
    block(
        scene,
        [x + 0.075, y + 0.584, ground],
        [0.259, 0.19, 0.089],
        [64, 57, 60],
    );
    block(
        scene,
        [x + 0.132, y + 0.602, ground + 0.088],
        [0.139, 0.13, 0.07],
        gold,
    );
    for (u, v, h) in [(0.158, 0.646, 0.243), (0.200, 0.632, 0.115)] {
        block(
            scene,
            [x + u, y + v, ground + 0.154],
            [0.048, 0.08, h],
            post,
        );
        block(
            scene,
            [x + u, y + v, ground + 0.154 + h],
            [0.048, 0.08, 0.034],
            splinter,
        );
    }
    // The two tails lie on the ground alongside the sheared staff.
    for k in 0..10 {
        let t = k as f32 / 9.;
        let u = x + 0.694 - 0.225 * t;
        let v = y + 0.294 + 0.247 * t;
        let length = match k {
            0 | 1 => 0.305,
            2 | 3 => 0.24,
            4 | 5 => 0.12,
            6..=8 => 0.33,
            _ => 0.24,
        };
        for j in 0..6 {
            let s = j as f32 / 6.;
            let color = tint(cloth, [29, 11, 0, -18, -14, 4][j]);
            let h = [0.068, 0.049, 0.037, 0.024, 0.027, 0.035][j];
            let a = u + length * s * 0.63;
            let b = v + length * s * 0.86;
            block(scene, [a, b, ground], [0.064, 0.077, h], color);
        }
    }
    for i in 0..14 {
        let u = x + 0.343 + i as f32 * 0.028;
        let v = y + 0.714 - i as f32 * 0.034;
        block(scene, [u, v, ground + 0.015], [0.077, 0.073, 0.054], post);
        block(
            scene,
            [u, v, ground + 0.068],
            [0.042, 0.047, 0.018],
            if i == 0 { splinter } else { tint(post, 38) },
        );
    }
    square(
        scene,
        [x + 0.764, y + 0.259, ground + 0.038],
        0.12,
        0.105,
        gold,
    );
    square(
        scene,
        [x + 0.742, y + 0.238, ground + 0.143],
        0.06,
        0.008,
        [255, 246, 188],
    );
    for (u, v) in [(0.283, 0.424), (0.378, 0.402), (0.426, 0.486)] {
        square(scene, [x + u, y + v, ground], 0.048, 0.035, splinter);
    }
}

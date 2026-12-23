use super::Projection;
use crate::space::{
    Vec3,
    fallback::{Fallback, Gas, STAR_WEIGHT, Star},
};
use myr::graphics::{Canvas, Rgb};

const MARGIN: usize = 4;
const MIN_LEVEL: f32 = 0.02;
const CONTRAST: f32 = 1.685;
// At this intensity both the first ramp interval (46 × 7) and the star's
// quadratic halo still truncate to zero in all three 8-bit channels.
const BLACK_CUTOFF: f32 = 0.003;

// Keep the diffuse fan visible while raising the white point for compact stars.
fn exposure(peak: f32) -> f32 {
    46_000. / (1. + peak * peak * 18.)
}

struct Density {
    width: usize,
    height: usize,
    cells: Vec<f32>,
    step: f32,
}

impl Density {
    fn new([w, h]: [u32; 2], spacing: f32) -> Self {
        let width = (w as f32 / spacing).ceil() as usize + 2 * MARGIN;
        let height = (h as f32 / spacing).ceil() as usize + 2 * MARGIN;
        Self {
            width,
            height,
            cells: vec![0.; width * height],
            step: spacing.recip(),
        }
    }

    fn weights(&self, p: Vec3) -> Option<[(usize, f32); 4]> {
        let x = p.x * self.step + MARGIN as f32;
        let y = p.y * self.step + MARGIN as f32;
        if !(1. ..(self.width - 2) as f32).contains(&x)
            || !(1. ..(self.height - 2) as f32).contains(&y)
        {
            return None;
        }
        let i = y as usize * self.width + x as usize;
        let (u, v) = (x.fract(), y.fract());
        Some([
            (i, (1. - u) * (1. - v)),
            (i + 1, u * (1. - v)),
            (i + self.width, (1. - u) * v),
            (i + self.width + 1, u * v),
        ])
    }

    fn deposit(&mut self, p: Vec3, mass: f32) {
        if let Some(weights) = self.weights(p) {
            let density = mass * self.step * self.step;
            for (i, w) in weights {
                self.cells[i] += density * w;
            }
        }
    }

    fn sample(&self, p: Vec3) -> f32 {
        let Some(weights) = self.weights(p) else {
            return 0.;
        };
        weights.into_iter().map(|(i, w)| self.cells[i] * w).sum()
    }

    fn add_coarse(&mut self, coarse: &Self) {
        // Each grid has a four-cell margin. Adjacent levels share
        // every other sample, including the origin.
        for (y, row) in self.cells.chunks_exact_mut(self.width).enumerate() {
            let start = (MARGIN / 2 + y / 2) * coarse.width + MARGIN / 2;
            let a = &coarse.cells[start..];
            let b = &coarse.cells[start + coarse.width..];
            let sample = |i: usize| {
                if y.is_multiple_of(2) {
                    a[i]
                } else {
                    (a[i] + b[i]) * 0.5
                }
            };
            let mut left = sample(0);
            for (i, pair) in row.chunks_mut(2).enumerate() {
                let right = sample(i + 1);
                pair[0] += left;
                if let Some(value) = pair.get_mut(1) {
                    *value += (left + right) * 0.5;
                }
                left = right;
            }
        }
    }

    fn smooth(&mut self) {
        for row in self.cells.chunks_exact_mut(self.width) {
            let mut left = row[0];
            for x in 1..self.width - 1 {
                let center = row[x];
                row[x] = (left + 2. * center + row[x + 1]) * 0.25;
                left = center;
            }
        }
        let mut above = self.cells[..self.width].to_vec();
        for y in 1..self.height - 1 {
            let (upper, lower) = self.cells.split_at_mut((y + 1) * self.width);
            let row = &mut upper[y * self.width..];
            for ((center, prev), below) in row.iter_mut().zip(&mut above).zip(lower.iter()) {
                let value = *center;
                *center = (*prev + 2. * value + below) * 0.25;
                *prev = value;
            }
        }
    }

    fn expose(&mut self) {
        // Finite, nonnegative densities have the same ordering as their
        // unsigned bits. This lets the maximum scan run in parallel lanes.
        let peak = f32::from_bits(self.cells.iter().map(|v| v.to_bits()).max().unwrap_or(0));
        if peak == 0. {
            return;
        }
        let stretch = exposure(peak);
        let range = (peak * stretch).ln_1p().max(1.0);
        // Quadratic spacing resolves the faintest gas and keeps log
        // and power evaluations independent of the canvas size.
        const BINS: usize = 1024;
        let curve: [f32; BINS + 1] = std::array::from_fn(|i| {
            let density = peak * (i as f32 / BINS as f32).powi(2);
            ((density * stretch).ln_1p() / range).min(1.).powf(CONTRAST)
        });
        let scale = BINS as f32 / peak.sqrt();
        for value in &mut self.cells {
            if *value > 0. {
                let x = value.sqrt() * scale;
                let i = (x as usize).min(BINS - 1);
                *value = curve[i] + (curve[i + 1] - curve[i]) * (x - i as f32);
            }
        }
    }

    fn shade(
        &mut self,
        canvas: &mut Canvas,
        left: usize,
        top: usize,
        palette: impl Fn(f32) -> Rgb,
    ) {
        self.expose();
        self.smooth();
        let width = canvas.size()[0] as usize;
        for (row, values) in canvas
            .pixels_mut()
            .chunks_exact_mut(width)
            .skip(top)
            .zip(self.cells.chunks_exact(self.width).skip(MARGIN))
            .take(self.height - 2 * MARGIN)
        {
            for (pixel, &value) in row[left..]
                .iter_mut()
                .zip(&values[MARGIN..self.width - MARGIN])
            {
                if value > BLACK_CUTOFF {
                    for (c, light) in pixel.iter_mut().zip(palette(value)) {
                        *c = c.saturating_add(light);
                    }
                }
            }
        }
    }
}

fn color(value: f32) -> Rgb {
    const RAMP: [Rgb; 8] = [
        [0, 0, 0],
        [46, 5, 0],
        [118, 21, 2],
        [211, 47, 0],
        [255, 98, 0],
        [255, 161, 21],
        [255, 226, 133],
        [255, 252, 231],
    ];
    let t = value * 7.;
    let i = (t as usize).min(6);
    std::array::from_fn(|c| {
        let a = RAMP[i][c] as f32;
        (a + (RAMP[i + 1][c] as f32 - a) * (t - i as f32)) as u8
    })
}

fn draw_stream(canvas: &mut Canvas, view: Projection, gas: impl Iterator<Item = Gas>, scale: f32) {
    let size = canvas.size();
    let levels = (scale * 20.).log2().ceil() as usize;
    let spacing = 1 << levels;
    let [w, h] = size.map(|s| s as f32);
    // Include off-screen neighbors in the estimate so a dense stream
    // crossing the viewport edge keeps its width.
    let pad = 3. * spacing as f32;
    let offset = Vec3::xy(pad, pad);
    let mut neighbors = Density::new(size.map(|s| s + 2 * pad as u32), scale * 4.5);
    let mut visible = Vec::with_capacity(gas.size_hint().0);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0_f32, 0_f32);
    for parcel in gas {
        let p = view.screen(parcel.position);
        if !(-pad..w + pad).contains(&p.x) || !(-pad..h + pad).contains(&p.y) {
            continue;
        }
        visible.push((
            p,
            parcel.density_weight * view.scale * view.scale,
            parcel.width * view.scale,
        ));
        neighbors.deposit(p + offset, 1.);
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    if visible.is_empty() {
        return;
    }
    // Bound each stream's work to its footprint. Align with the coarsest
    // grid so moving a crop by one pixel can't move the sampling pattern.
    let margin = 4 * spacing;
    let first = |v: f32| (v as u32).saturating_sub(margin) / spacing * spacing;
    let last = |v: f32, limit| (v.ceil() as u32 + margin).min(limit);
    let x = first(x0);
    let y = first(y0);
    let extent = [last(x1, size[0]) - x, last(y1, size[1]) - y];
    let origin = Vec3::xy(x as f32, y as f32);
    let mut grids: Vec<_> = (0..=levels)
        .map(|n| Density::new(extent, (1 << n) as f32))
        .collect();
    neighbors.smooth();
    neighbors.smooth();
    // Combine the area needed to sample a few neighbors with the
    // physical width of the gas. Blend adjacent grid levels.
    for (p, mass, width) in visible {
        let local = neighbors.sample(p + offset);
        let level = (0.5 * (4. / local + width * width).log2()).clamp(MIN_LEVEL, levels as f32);
        let p = p - origin;
        let i = (level as usize).min(levels - 1);
        let mix = level - i as f32;
        grids[i].deposit(p, mass * (1. - mix));
        grids[i + 1].deposit(p, mass * mix);
    }
    resolve(grids).shade(canvas, x as usize, y as usize, color);
}

fn resolve(mut grids: Vec<Density>) -> Density {
    let mut field = grids.pop().unwrap();
    while let Some(mut finer) = grids.pop() {
        field.smooth();
        field.smooth();
        finer.add_coarse(&field);
        field = finer;
    }
    field.smooth();
    field.smooth();
    field
}

pub(super) fn draw(canvas: &mut Canvas, view: Projection, sim: &Fallback) {
    let scale = (view.scale / 8.).clamp(0.7, 1.8);
    canvas.pixels_mut().fill([0; 3]);
    // A fresh disruption shouldn't lower the exposure of older debris.
    for gas in sim.gas_streams() {
        draw_stream(canvas, view, gas, scale);
    }
    for star in sim.stars() {
        draw_star(canvas, view, star);
    }
    let [w, h] = canvas.size();
    let radius = (w.min(h) as f32 / 250.).clamp(1.25, 3.);
    mark_hole(canvas, view.origin, radius);
}

fn draw_star(canvas: &mut Canvas, view: Projection, star: Star) {
    let center = view.screen(star.position);
    const SIZE: u32 = 48;
    let left = (center.x as u32 & !1).saturating_sub(SIZE / 2);
    let top = (center.y as u32 & !1).saturating_sub(SIZE / 2);
    let [w, h] = canvas.size();
    if left >= w || top >= h {
        return;
    }
    let point = center - Vec3::xy(left as f32, top as f32);
    let mut fine = Density::new([SIZE; 2], 1.);
    let mut coarse = Density::new([SIZE; 2], 2.);
    // Match the column density along the long axis just before release.
    const SAMPLES: i32 = 16;
    let mass = STAR_WEIGHT * view.scale * view.scale;
    let extent = star.extent * view.scale;
    for i in 0..SAMPLES {
        let x = (2 * i + 1 - SAMPLES) as f32 / SAMPLES as f32;
        let weight = mass * 1.5 * (1. - x * x) / SAMPLES as f32;
        let p = point + extent * x;
        fine.deposit(p, weight * (1. - MIN_LEVEL));
        coarse.deposit(p, weight * MIN_LEVEL);
    }
    let intact = 1. - star.stretch;
    resolve(vec![fine, coarse]).shade(canvas, left as usize, top as usize, |value| {
        let gas = color(value);
        let core = ((value - 0.60) * 5.).clamp(0., 1.);
        let halo = 0.4 * value * value;
        std::array::from_fn(|c| {
            let starlight = [255., 253., 218.][c] * core + [255., 143., 47.][c] * halo;
            (starlight.min(255.) * intact + gas[c] as f32 * (1. - intact)) as u8
        })
    });
}

fn mark_hole(canvas: &mut Canvas, center: Vec3, radius: f32) {
    let [width, height] = canvas.size().map(|n| n as usize);
    let extent = radius + 1.;
    let left = (center.x - extent) as usize;
    let right = ((center.x + extent).ceil() as usize).min(width);
    for y in (center.y - extent) as usize..((center.y + extent).ceil() as usize).min(height) {
        for x in left..right {
            let distance = (x as f32 - center.x).hypot(y as f32 - center.y);
            let pixel = &mut canvas.pixels_mut()[y * width + x];
            let coverage = (radius + 0.5 - distance).clamp(0., 1.);
            for (c, blue) in pixel.iter_mut().zip([48., 98., 255.]) {
                *c = (*c as f32 + (blue - *c as f32) * coverage) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        World,
        raster::{Orbit, render},
    };

    #[test]
    fn discarded_light_is_below_the_first_visible_color() {
        assert_eq!(color(BLACK_CUTOFF), [0; 3]);
    }

    #[test]
    fn interpolated_exposure_tracks_the_logarithmic_curve() {
        let mut grid = Density::new([64, 64], 1.);
        for peak in [0., 1e-5, 0.003, 0.12, 0.24, 1., 10., 100.] {
            let last = (grid.cells.len() - 1) as f32;
            let density = |i: usize| peak * (i as f32 / last).powi(4);
            for (i, value) in grid.cells.iter_mut().enumerate() {
                *value = density(i);
            }
            grid.expose();
            let stretch = exposure(peak);
            let range = (peak * stretch).ln_1p().max(1.);
            for (i, &actual) in grid.cells.iter().enumerate() {
                let expected = ((density(i) * stretch).ln_1p() / range).powf(CONTRAST);
                assert!((actual - expected).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn subpixel_deposits_conserve_mass_at_every_resolution_and_never_clamp_to_the_edge() {
        for spacing in [1., 2., 8.] {
            let mut grid = Density::new([65, 32], spacing);
            grid.deposit(Vec3::xy(6.2, 8.9), 1.);
            grid.deposit(Vec3::xy(32., 300.), 100.);
            grid.smooth();
            let mass = grid.cells.iter().sum::<f32>() * spacing * spacing;
            assert!((mass - 1.).abs() < 1e-5);
            assert_eq!(grid.sample(Vec3::xy(32., 300.)), 0.);
        }
    }

    #[test]
    fn a_bright_core_moves_continuously_through_the_first_pass() {
        let mut world = World::Fallback(Fallback::new(2048, 13));
        let mut previous = None;
        for step in 0..=113 {
            let frame = render(&world, Orbit::default(), [480, 270]);
            let mut sum = Vec3::ZERO;
            let mut count = 0;
            for (i, pixel) in frame.pixels().iter().enumerate() {
                if pixel[1] >= 200 {
                    sum += Vec3::xy((i % 480) as f32, (i / 480) as f32);
                    count += 1;
                }
            }
            assert!(count >= 2, "core disappeared at step {step}");
            let center = sum * (1. / count as f32);
            if let Some(last) = previous {
                assert!((center - last).length() < 4.5, "jump at step {step}");
            }
            previous = Some(center);
            let World::Fallback(sim) = &mut world else {
                unreachable!()
            };
            sim.step();
        }
    }

    #[test]
    fn the_star_rounds_the_hole_then_opens_into_a_crescent() {
        let mut world = World::Fallback(Fallback::new(4096, 13));
        let size = [640, 360];
        let orbit = Orbit::default();
        let origin = Projection::new(&world, size, orbit).origin;
        for step in 0..=147 {
            if matches!(step, 37 | 46 | 47 | 80 | 115 | 126 | 147) {
                let frame = render(&world, orbit, size);
                let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
                let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
                for (i, &[r, _, b]) in frame.pixels().iter().enumerate() {
                    if r < 100 || r <= b {
                        continue;
                    }
                    let x = (i % 640) as f32 - origin.x;
                    let y = (i / 640) as f32 - origin.y;
                    left = x.min(left);
                    right = x.max(right);
                    top = y.min(top);
                    bottom = y.max(bottom);
                }
                let w = right - left + 1.;
                let h = bottom - top + 1.;
                assert!(w > 0. && h > 0.);
                match step {
                    37 => assert!(left > 0. && bottom < 0. && w.max(h) < 8.),
                    46 | 47 => assert!(bottom < 0. && (5. ..11.).contains(&h)),
                    80 => assert!(right < 0. && top < 0. && bottom > 0.),
                    115 => assert!(top > 0. && left < 0. && right > 0. && w > 1.5 * h),
                    126 => assert!(left > 0. && top > 0. && w > 14. && h > 14.),
                    147 => {
                        assert!(left > 30. && top < 0. && bottom > 75. && h > 1.6 * w);
                        let ridge = |fraction: f32| {
                            let y = (origin.y + top + fraction * h) as usize;
                            frame.pixels()[y * 640..(y + 1) * 640]
                                .iter()
                                .enumerate()
                                .max_by_key(|(_, p)| p[1])
                                .unwrap()
                                .0
                        };
                        assert!(ridge(0.5) > ridge(0.1) + 5);
                        assert!(ridge(0.5) > ridge(0.9) + 5);
                    }
                    _ => unreachable!(),
                }
            }
            let World::Fallback(sim) = &mut world else {
                unreachable!()
            };
            sim.step();
        }
    }

    #[test]
    fn a_new_disruption_does_not_dim_a_distant_stream() {
        let mut sim = Fallback::new(4096, 13);
        for _ in 0..174 {
            sim.step();
        }
        let at = Vec3::xy(2., 2.);
        sim.launch(at, Vec3::ZERO);
        let mut world = World::Fallback(sim);
        let before = render(&world, Orbit::default(), [480, 320]);
        let World::Fallback(sim) = &mut world else {
            unreachable!()
        };
        sim.disturb(at, Vec3::ZERO);
        assert_eq!(sim.gas_streams().count(), 2);
        let after = render(&world, Orbit::default(), [480, 320]);
        let lower_half = &before.pixels()[480 * 160..];
        assert!(lower_half.iter().any(|p| p[1] >= 200));
        assert!(lower_half == &after.pixels()[480 * 160..]);
    }

    #[test]
    fn a_detached_stream_returns_to_the_blue_marker() {
        let mut world = World::Fallback(Fallback::new(4096, 42));
        let orbit = Orbit::default();
        for step in 0..=292 {
            if matches!(step, 0 | 147 | 160 | 174 | 292) {
                let size = [320, 180];
                let view = Projection::new(&world, size, orbit);
                let frame = render(&world, orbit, size);
                let origin = view.origin;
                let i = origin.y.round() as usize * 320 + origin.x.round() as usize;
                assert_eq!(frame.pixels()[i], [48, 98, 255]);
                let mut near = 0;
                let mut far = 0;
                for (i, &[r, g, b]) in frame.pixels().iter().enumerate() {
                    if r < 95 || g < b {
                        continue;
                    }
                    let offset = Vec3::xy((i % 320) as f32, (i / 320) as f32) - origin;
                    if offset.length() < 18. {
                        near += 1;
                    }
                    if offset.y > 32. {
                        far += 1;
                    }
                }
                assert_eq!(near > 25, step >= 160, "near {near} at step {step}");
                assert_eq!(far > 25, step != 0, "far {far} at step {step}");
                assert_eq!(frame.pixels()[0], [0; 3]);
            }
            let World::Fallback(sim) = &mut world else {
                unreachable!()
            };
            sim.step();
        }
        for size in [[1, 5], [9, 1], [32, 240], [601, 223]] {
            assert_eq!(render(&world, orbit, size).size(), size);
        }
    }
}

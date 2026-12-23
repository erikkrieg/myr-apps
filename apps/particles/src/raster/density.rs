use super::Projection;
use crate::space::{Vec3, fallback::Fallback};
use myr::graphics::{Canvas, Rgb};

const MARGIN: usize = 4;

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

    fn shade(&mut self, canvas: &mut Canvas) {
        // A logarithmic scale keeps the diffuse fan visible. Raise the
        // white point while the star is still concentrated in a few pixels.
        const EXPOSURE: f32 = 545_000.;
        let peak = self.cells.iter().copied().fold(0., f32::max);
        let range = (0.93 * (peak * EXPOSURE).ln_1p()).max(6.25);
        for density in &mut self.cells {
            if *density > 0. {
                let light = (*density * EXPOSURE).ln_1p() / range;
                *density = light.min(1.).powf(1.23);
            }
        }
        self.smooth();
        let width = canvas.size()[0] as usize;
        for (row, values) in canvas
            .pixels_mut()
            .chunks_exact_mut(width)
            .zip(self.cells.chunks_exact(self.width).skip(MARGIN))
        {
            for (pixel, &value) in row.iter_mut().zip(&values[MARGIN..]) {
                *pixel = color(value);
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
    if value == 0. {
        return [0; 3];
    }
    let t = value * 7.;
    let i = (t as usize).min(6);
    std::array::from_fn(|c| {
        let a = RAMP[i][c] as f32;
        (a + (RAMP[i + 1][c] as f32 - a) * (t - i as f32)) as u8
    })
}

fn gas_field(view: Projection, size: [u32; 2], sim: &Fallback, scale: f32) -> Density {
    let levels = (scale * 20.).log2().ceil() as usize;
    let mut grids: Vec<_> = (0..=levels)
        .map(|n| Density::new(size, (1 << n) as f32))
        .collect();
    let [w, h] = size.map(|s| s as f32);
    // Include off-screen neighbors in the estimate so a dense stream
    // crossing the viewport edge keeps its width.
    let pad = 3. * (1 << levels) as f32;
    let offset = Vec3::xy(pad, pad);
    let mut neighbors = Density::new(size.map(|s| s + 2 * pad as u32), scale * 4.5);
    let visible = || {
        sim.gas().filter_map(|(point, mass)| {
            let p = view.screen(point);
            (p.x >= -pad && p.y >= -pad && p.x < w + pad && p.y < h + pad)
                .then_some((p, mass * view.scale * view.scale))
        })
    };
    for (p, _) in visible() {
        neighbors.deposit(p + offset, 1.);
    }
    neighbors.smooth();
    neighbors.smooth();
    // Keep roughly the same number of neighbors inside each kernel.
    // Blend levels continuously. Even unresolved points need a small
    // contribution from the wider kernel to hide the square pixel grid.
    for (p, mass) in visible() {
        let local = neighbors.sample(p + offset);
        let level = (0.5 * (2. / local).log2()).clamp(0.02, levels as f32);
        let i = (level as usize).min(levels - 1);
        let mix = level - i as f32;
        grids[i].deposit(p, mass * (1. - mix));
        grids[i + 1].deposit(p, mass * mix);
    }
    let mut field = grids.pop().unwrap();
    while let Some(mut finer) = grids.pop() {
        field.smooth();
        field.smooth();
        finer.add_coarse(&field);
        field = finer;
    }
    for _ in 0..3 {
        field.smooth();
    }
    field
}

pub(super) fn draw(canvas: &mut Canvas, view: Projection, sim: &Fallback) {
    let scale = (view.scale / 4.).max(0.7);
    if sim.count() == 0 {
        canvas.pixels_mut().fill([0; 3]);
    } else {
        gas_field(view, canvas.size(), sim, scale).shade(canvas);
    }
    for star in sim.stars() {
        let center = view.screen(star);
        marker(canvas, center, (scale * 2.6).max(1.6), true);
    }
    marker(canvas, view.origin, (scale * 2.65).max(1.6), false);
}

fn marker(canvas: &mut Canvas, center: Vec3, radius: f32, star: bool) {
    let [width, height] = canvas.size().map(|n| n as usize);
    let extent = if star { radius * 6. } else { radius + 1. };
    let left = (center.x - extent) as usize;
    let right = ((center.x + extent).ceil() as usize).min(width);
    for y in (center.y - extent) as usize..((center.y + extent).ceil() as usize).min(height) {
        for x in left..right {
            let distance = (x as f32 - center.x).hypot(y as f32 - center.y);
            let coverage = (radius + 0.5 - distance).clamp(0., 1.);
            let pixel = &mut canvas.pixels_mut()[y * width + x];
            let halo = if star {
                1. / (1. + (distance / radius).powi(3))
            } else {
                0.
            };
            let color = if star {
                [255., 253., 218.]
            } else {
                [48., 98., 255.]
            };
            for c in 0..3 {
                let sky = pixel[c] as f32 + [255., 143., 47.][c] * halo;
                pixel[c] = (sky + (color[c] - sky) * coverage) as u8;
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
    fn a_detached_stream_returns_to_the_blue_marker() {
        let mut world = World::Fallback(Fallback::new(4096, 42));
        let orbit = Orbit::default();
        for step in 0..=172 {
            if matches!(step, 0 | 54 | 172) {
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
                    if offset.y > 70. {
                        far += 1;
                    }
                }
                assert_eq!(near > 25, step == 172, "near {near} at step {step}");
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

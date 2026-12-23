use super::Projection;
use crate::space::{
    Vec3,
    fallback::{Fallback, Passage, STAR_WEIGHT},
};
use myr::graphics::{Canvas, Rgb};

const MARGIN: usize = 4;
const MIN_LEVEL: f32 = 0.02;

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

    fn shade(
        &mut self,
        canvas: &mut Canvas,
        left: usize,
        top: usize,
        palette: impl Fn(f32) -> Rgb,
    ) {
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
            .skip(top)
            .zip(self.cells.chunks_exact(self.width).skip(MARGIN))
            .take(self.height - 2 * MARGIN)
        {
            for (pixel, &value) in row[left..]
                .iter_mut()
                .zip(&values[MARGIN..self.width - MARGIN])
            {
                if value > 0. {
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

fn draw_stream(
    canvas: &mut Canvas,
    view: Projection,
    gas: impl Iterator<Item = (Vec3, f32)> + Clone,
    scale: f32,
    opacity: f32,
) {
    let size = canvas.size();
    let levels = (scale * 20.).log2().ceil() as usize;
    let spacing = 1 << levels;
    let [w, h] = size.map(|s| s as f32);
    // Include off-screen neighbors in the estimate so a dense stream
    // crossing the viewport edge keeps its width.
    let pad = 3. * spacing as f32;
    let offset = Vec3::xy(pad, pad);
    let mut neighbors = Density::new(size.map(|s| s + 2 * pad as u32), scale * 4.5);
    let visible = || {
        gas.clone().filter_map(|(point, mass)| {
            let p = view.screen(point);
            (p.x >= -pad && p.y >= -pad && p.x < w + pad && p.y < h + pad)
                .then_some((p, mass * view.scale * view.scale))
        })
    };
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0_f32, 0_f32);
    for (p, _) in visible() {
        neighbors.deposit(p + offset, 1.);
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    if x0 > x1 || y0 > y1 {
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
    // Keep roughly the same number of neighbors inside each kernel.
    // Blend levels continuously. Even unresolved points need a small
    // contribution from the wider kernel to hide the square pixel grid.
    for (p, mass) in visible() {
        let local = neighbors.sample(p + offset);
        let level = (0.5 * (2. / local).log2()).clamp(MIN_LEVEL, levels as f32);
        let p = p - origin;
        let i = (level as usize).min(levels - 1);
        let mix = level - i as f32;
        grids[i].deposit(p, mass * (1. - mix));
        grids[i + 1].deposit(p, mass * mix);
    }
    resolve(grids).shade(canvas, x as usize, y as usize, |value| {
        color(value).map(|c| (c as f32 * opacity) as u8)
    });
}

fn resolve(mut grids: Vec<Density>) -> Density {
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
    canvas.pixels_mut().fill([0; 3]);
    // A fresh disruption shouldn't lower the exposure of older debris.
    for passage in sim.passages() {
        let opacity = draw_unresolved(canvas, view, &passage);
        if opacity < 1. {
            draw_stream(canvas, view, passage.gas(), scale, 1. - opacity);
        }
    }
    mark_hole(canvas, view.origin, (scale * 2.25).max(1.5));
}

struct Footprint {
    center: Vec3,
    axis: Vec3,
    spread: f32,
}

impl Footprint {
    fn measure(gas: impl Iterator<Item = (Vec3, f32)>) -> Option<Self> {
        // The initial variance is tiny relative to the projected position.
        let (mut mass, mut x, mut y, mut xx, mut xy, mut yy) = (0., 0., 0., 0., 0., 0.);
        for (p, weight) in gas {
            let (a, b, w) = (f64::from(p.x), f64::from(p.y), f64::from(weight));
            mass += w;
            x += a * w;
            y += b * w;
            xx += a * a * w;
            xy += a * b * w;
            yy += b * b * w;
        }
        if mass <= 0. {
            return None;
        }
        let dx = xx - x * x / mass;
        let dy = yy - y * y / mass;
        let cov = xy - x * y / mass;
        Some(Self {
            center: Vec3::xy((x / mass) as f32, (y / mass) as f32),
            axis: Vec3::radial((0.5 * (2. * cov).atan2(dx - dy)) as f32),
            spread: (((dx + dy) / mass).max(0.) as f32).sqrt(),
        })
    }
}

// In the wide field the original star is a fraction of one pixel.
// Stretch its marker along the orbit, then align it with the debris
// and fade to the measured density without moving any gas parcels.
fn draw_unresolved(canvas: &mut Canvas, view: Projection, passage: &Passage<'_>) -> f32 {
    const MAX_HOURS: f32 = 10. * 24.;
    let hours = passage.hours_since_pass();
    if !passage.intact() && hours.is_none_or(|h| h >= MAX_HOURS) {
        return 0.;
    }
    let limit = (5.2 * view.scale).clamp(15., 36.);
    let star = passage.position(0.);
    let age = hours.unwrap_or_default().max(0.);
    let (center, mut axis, opacity) = if passage.intact() {
        (star, Vec3::ZERO, 1.)
    } else {
        let Some(gas) = Footprint::measure(passage.gas()) else {
            return 0.;
        };
        let spread = gas.spread * view.scale / limit;
        // Even on a tiny canvas, finish the fade before the debris returns.
        let opacity = ((0.45 - spread) / 0.26)
            .min((MAX_HOURS - age) / 96.)
            .clamp(0., 1.);
        if opacity == 0. {
            return 0.;
        }
        (gas.center, gas.axis, opacity)
    };
    let tide = match hours {
        None => 0.,
        Some(h) if h < 0. => {
            let strength = |r: f32| 1. / (1. + r.powi(3));
            (strength(passage.radius()) / strength(passage.pericenter()))
                .sqrt()
                .min(1.)
        }
        _ => 1.,
    };
    let span = 2. + age * 0.75;
    let blend = ((age - 0.5) / 3.).clamp(0., 1.);
    let forward = passage.position(span) - star;
    if axis.x * forward.x + axis.y * forward.y < 0. {
        axis = axis * -1.;
    }
    let offset = |u: f32| {
        let arc = if blend < 1. && tide > 0. {
            (passage.position(span * u) - star).unit() * u.abs()
        } else {
            Vec3::ZERO
        };
        (arc * (1. - blend) + axis * (u * blend)) * (limit * tide)
    };
    let mass = STAR_WEIGHT * view.scale * view.scale;
    draw_marker(canvas, view.screen(center), mass, tide, opacity, offset);
    opacity
}

fn draw_marker(
    canvas: &mut Canvas,
    center: Vec3,
    mass: f32,
    tide: f32,
    opacity: f32,
    offset: impl Fn(f32) -> Vec3,
) {
    const SIZE: u32 = 96;
    let left = (center.x as u32 & !1).saturating_sub(SIZE / 2);
    let top = (center.y as u32 & !1).saturating_sub(SIZE / 2);
    let [w, h] = canvas.size();
    if left >= w || top >= h {
        return;
    }
    let point = center - Vec3::xy(left as f32, top as f32);
    let mut fine = Density::new([SIZE; 2], 1.);
    let mut coarse = Density::new([SIZE; 2], 2.);
    let samples: [(Vec3, f32); 65] = std::array::from_fn(|i| {
        let u = i as f32 / 32. - 1.;
        let weight = (1. - u.abs()) * (-7. * u * u).exp();
        (point + offset(u), weight)
    });
    let unit_mass = mass / samples.iter().map(|&(_, w)| w).sum::<f32>();
    for (pos, weight) in samples {
        fine.deposit(pos, unit_mass * weight * (1. - MIN_LEVEL));
        coarse.deposit(pos, unit_mass * weight * MIN_LEVEL);
    }
    let intact = 1. - (tide * 1.4).min(1.);
    resolve(vec![fine, coarse]).shade(canvas, left as usize, top as usize, |value| {
        let gas = color(value);
        let core = ((value - 0.60) * 5.).clamp(0., 1.);
        let halo = 0.4 * value * value;
        std::array::from_fn(|c| {
            let starlight = [255., 253., 218.][c] * core + [255., 143., 47.][c] * halo;
            ((starlight.min(255.) * intact + gas[c] as f32 * (1. - intact)) * opacity) as u8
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
            let frame = render(&world, Orbit::default(), [480, 320]);
            let mut sum = Vec3::ZERO;
            let mut count = 0;
            for (i, pixel) in frame.pixels().iter().enumerate() {
                if pixel[1] >= 200 {
                    sum += Vec3::xy((i % 480) as f32, (i / 480) as f32);
                    count += 1;
                }
            }
            assert!(count >= 16, "core disappeared at step {step}");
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
    fn the_star_is_visibly_stretched_before_the_pass_and_stays_stretched() {
        let mut world = World::Fallback(Fallback::new(2048, 13));
        let mut initial = 0;
        for step in 0..=126 {
            if matches!(step, 0 | 69 | 79 | 80 | 95 | 110 | 126) {
                let frame = render(&world, Orbit::default(), [480, 320]);
                let mut bright = frame
                    .pixels()
                    .chunks_exact(480)
                    .enumerate()
                    .filter(|(_, row)| row.iter().any(|&[r, _, b]| r > 110 && r > b))
                    .map(|(y, _)| y);
                let first = bright.next().expect("visible star or stream");
                let height = bright.next_back().unwrap() - first + 1;
                if step == 0 {
                    initial = height;
                } else {
                    assert!(
                        height >= initial * 2,
                        "height {height} vs {initial} at step {step}"
                    );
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
        assert_eq!(sim.passages().filter(|s| !s.intact()).count(), 2);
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
            if matches!(step, 0 | 174 | 292) {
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
                assert_eq!(near > 25, step == 292, "near {near} at step {step}");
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

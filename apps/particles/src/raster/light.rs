use crate::space::Vec3;
use myr::graphics::Canvas;

pub type Color = [f32; 3];

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}

fn add(pixel: &mut Color, color: Color, intensity: f32) {
    for c in 0..3 {
        pixel[c] += color[c] * intensity;
    }
}

// Accumulate light before tone mapping so overlapping wisps keep their color.
pub struct Light {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color>,
}

impl Light {
    pub fn new([w, h]: [u32; 2]) -> Self {
        Self {
            width: w as usize,
            height: h as usize,
            pixels: vec![[0.; 3]; (w * h) as usize],
        }
    }

    pub fn point(&mut self, p: Vec3, color: Color, power: f32) {
        if p.x < 0. || p.y < 0. || p.x >= (self.width - 1) as f32 || p.y >= (self.height - 1) as f32
        {
            return;
        }
        let index = p.y as usize * self.width + p.x as usize;
        let dx = p.x.fract();
        let dy = p.y.fract();
        for (base, strength) in [(index, (1. - dy) * power), (index + self.width, dy * power)] {
            add(&mut self.pixels[base], color, (1. - dx) * strength);
            add(&mut self.pixels[base + 1], color, dx * strength);
        }
    }

    pub fn streak(&mut self, from: Vec3, to: Vec3, color: Color, power: f32) {
        let d = to - from;
        let n = (d.x.abs().max(d.y.abs()).ceil() as usize).clamp(1, 64);
        let step = d * (1. / n as f32);
        for i in 0..n {
            self.point(from + step * i as f32, color, power);
        }
    }

    pub fn region(&mut self, p: Vec3, radius: f32, paint: impl Fn(&mut Color, f32, f32)) {
        let left = (p.x - radius) as usize;
        let right = ((p.x + radius).ceil() as usize).min(self.width);
        let top = (p.y - radius) as usize;
        let bottom = ((p.y + radius).ceil() as usize).min(self.height);
        if left >= right {
            return;
        }
        for y in top..bottom {
            for x in left..right {
                paint(
                    &mut self.pixels[y * self.width + x],
                    x as f32 - p.x,
                    y as f32 - p.y,
                );
            }
        }
    }

    pub fn glow(&mut self, p: Vec3, size: f32, color: Color, power: f32) {
        let radius = size.max(0.65);
        self.region(p, radius * 5., |pixel, x, y| {
            let r2 = (x * x + y * y) / (radius * radius);
            let falloff = (1. - r2 * 0.04).max(0.) / (1. + r2);
            add(pixel, color, power * falloff * falloff);
        });
    }

    pub fn star(&mut self, p: Vec3, radius: f32, color: Color, power: f32) {
        self.glow(p, radius * 0.86, color, 3.2 * power);
        self.glow(
            p,
            (radius * 0.28).max(1.),
            [1., 0.98, 0.93],
            26. * power * power,
        );

        // Diffraction spikes stay aligned with the viewer as the star moves.
        let length = (radius * 3.5).max(6.);
        let width = (radius * 0.04).max(0.65);
        let glare = mix(color, [1.; 3], 0.48);
        self.region(p, length, |pixel, x, y| {
            let r2 = (x * x + y * y) / (length * length);
            if r2 >= 1. {
                return;
            }
            let axes = x.abs().min(y.abs()) / width;
            let diagonals = (x.abs() - y.abs()) / width;
            let main = 11. * (1. - r2).powi(3) / (1. + axes * axes);
            let secondary = 3.6 * (1. - 3. * r2).max(0.).powi(3) / (1. + diagonals * diagonals);
            add(pixel, glare, power * (main + secondary) / (1. + 14. * r2));
        });
    }

    pub fn hole(&mut self, center: Vec3, radius: f32, color: Color) {
        let radius = radius.max(1.);
        self.region(center, radius * 3.2, |pixel, x, y| {
            let edge = (x * x + y * y).sqrt() - radius;
            if edge < 0. {
                *pixel = [0.; 3];
            } else {
                let u = edge / radius;
                let rim = 1.8 / (1. + (edge / (radius * 0.025 + 0.5)).powi(2));
                let glow = 0.32 * (1. - u * 0.46).max(0.).powi(2) / (1. + u * 6.);
                let side = 1. + 0.48 * x / (edge + radius);
                add(pixel, color, (rim + glow) * side);
            }
        });
    }

    pub fn sample(&self, x: f32, y: f32) -> Color {
        if x < 0. || y < 0. || x >= (self.width - 1) as f32 || y >= (self.height - 1) as f32 {
            return [0.; 3];
        }
        let p = y as usize * self.width + x as usize;
        let a = mix(self.pixels[p], self.pixels[p + 1], x.fract());
        let b = mix(
            self.pixels[p + self.width],
            self.pixels[p + self.width + 1],
            x.fract(),
        );
        mix(a, b, y.fract())
    }

    pub fn soften(&mut self) {
        self.blur(true);
        self.blur(false);
    }

    fn blur(&mut self, horizontal: bool) {
        let extent = if horizontal { self.width } else { self.height };
        let stride = if horizontal { 1 } else { self.width };
        let mut line = vec![[0.; 3]; extent];
        for i in 0..self.pixels.len() / extent {
            let base = if horizontal { i * self.width } else { i };
            for (j, out) in line.iter_mut().enumerate() {
                *out = self.pixels[base + j * stride];
            }
            for j in 0..extent {
                let mut sum = [0.; 3];
                for (k, weight) in [1., 4., 6., 4., 1.].into_iter().enumerate() {
                    add(
                        &mut sum,
                        line[(j + k).saturating_sub(2).min(extent - 1)],
                        weight / 16.,
                    );
                }
                self.pixels[base + j * stride] = sum;
            }
        }
    }

    pub fn finish(self, canvas: &mut Canvas, bloom: f32) {
        let scale = (self.width.min(self.height) / 92).clamp(2, 12);
        let mut glow = Self::new([
            (self.width / scale + 3) as u32,
            (self.height / scale + 3) as u32,
        ]);
        let gain = bloom / (scale * scale) as f32;
        for (y, row) in self.pixels.chunks_exact(self.width).enumerate() {
            for (x, &pixel) in row.iter().enumerate() {
                let slot = (1 + y / scale) * glow.width + 1 + x / scale;
                add(&mut glow.pixels[slot], pixel.map(|v| v.min(3.)), gain);
            }
        }
        glow.soften();
        let step = 1. / scale as f32;
        for (y, row) in canvas.pixels_mut().chunks_exact_mut(self.width).enumerate() {
            for (x, color) in row.iter_mut().enumerate() {
                let halo = glow.sample(0.5 + x as f32 * step, 0.5 + y as f32 * step);
                let pixel = self.pixels[y * self.width + x];
                for c in 0..3 {
                    let light = pixel[c] + halo[c];
                    let sky = [3., 5., 13.][c];
                    color[c] = (sky + (255. - sky) * light / (1. + light)) as u8;
                }
            }
        }
    }
}

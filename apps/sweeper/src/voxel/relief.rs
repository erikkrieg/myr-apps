use fastrand::Rng;

pub(super) const STEP: f32 = 0.17;

struct Hill {
    x: f32,
    y: f32,
    height: f32,
    radius: [f32; 2],
}

impl Hill {
    fn sample(&self, x: f32, y: f32) -> f32 {
        let dx = (x - self.x) / self.radius[0];
        let dy = (y - self.y) / self.radius[1];
        self.height * (-(dx * dx + dy * dy)).exp()
    }
}

pub(super) struct Relief {
    ridges: Vec<Hill>,
    knolls: Vec<Hill>,
    phase: f32,
}

impl Relief {
    pub fn new(seed: u64, width: usize, height: usize) -> Self {
        let mut rng = Rng::with_seed(seed ^ 0x6549_f019);
        let peaks = width.div_ceil(5);
        let ridges = (0..peaks)
            .map(|i| Hill {
                x: (i as f32 + 0.24 + 0.49 * rng.f32()) * width as f32 / peaks as f32,
                y: -0.87 - rng.f32() * 0.39,
                height: if i == 0 { 1.1 } else { 0.78 + rng.f32() * 0.36 },
                radius: [1.54 + rng.f32() * 0.76, 1.06],
            })
            .collect();
        let mut knolls = Vec::new();
        for i in 0..width.div_ceil(5) {
            for j in 0..height.div_ceil(6) {
                knolls.push(Hill {
                    x: (i as f32 + 0.12 + rng.f32() * 0.76) * width as f32
                        / width.div_ceil(5) as f32,
                    y: (j as f32 + 0.26 + rng.f32() * 0.54) * height as f32
                        / height.div_ceil(6) as f32,
                    height: 0.69 + rng.f32() * 0.31,
                    radius: [1.56 + rng.f32() * 0.7, 1.9 + rng.f32() * 0.78],
                });
            }
        }
        Self {
            ridges,
            knolls,
            phase: rng.f32() * std::f32::consts::TAU,
        }
    }

    fn ridge(&self, x: f32, y: f32) -> f32 {
        self.ridges
            .iter()
            .map(|p| p.sample(x, y))
            .fold(0., f32::max)
    }

    pub fn coast(&self, x: f32) -> f32 {
        (0.76 + 0.86 * self.ridge(x, -1.1) + 0.14 * (x * 2.94 + self.phase).cos()).clamp(0.59, 1.76)
    }

    pub fn bank(&self, x: f32, y: f32, width: f32) -> f32 {
        let ridge = self.ridge(x, y);
        let edge = if x < width * 0.5 { -0.64 } else { width + 0.64 };
        let mounds = (-(x - edge).powi(2)).exp()
            * (0.5 + 0.46 * (y * 1.38 + self.phase + x * 0.34).cos()).powi(2);
        let ripple = 0.093 * (x * 3.16 + y * 1.18 + self.phase).sin()
            + 0.081 * (y * 3.43 + x * 2.21 - self.phase).cos();
        let z = 0.24 + ridge * 1.2 + (ridge * 3.9).floor() * 0.35 + mounds + ripple;
        ((z / 0.175).round() * 0.175).clamp(0.045, 2.43)
    }

    pub fn field(&self, width: usize, height: usize) -> Vec<u8> {
        let mut steps = vec![0; width * height];
        for (i, level) in steps.iter_mut().enumerate() {
            let x = (i % width) as f32 + 0.5;
            let y = (i / width) as f32 + 0.5;
            let slope = (0.35 + 1.02 * self.ridge(x, -1.04)) * (-(y / 1.83).powi(2)).exp();
            let mound = self
                .knolls
                .iter()
                .map(|p| p.sample(x, y))
                .fold(0., f32::max);
            let edge = x.min(width as f32 - x);
            let shoulder = 0.38
                * (-(edge / 1.28).powi(2)).exp()
                * (0.64 + 0.36 * (y * 1.25 + self.phase).sin());
            let z = slope.max(mound) + shoulder + 0.126 * (0.93 * x + 0.78 * y + self.phase).cos();
            *level = (z / STEP).round().clamp(0., 8.) as u8;
        }
        // Build up the far slope instead of lowering peaks. A single step toward
        // the camera leaves a whole pointer row even when the tile behind is open.
        for i in (0..steps.len() - width).rev() {
            let near = steps[i + width];
            steps[i] = steps[i].clamp(near.saturating_sub(1), near + 3);
        }
        steps
    }
}

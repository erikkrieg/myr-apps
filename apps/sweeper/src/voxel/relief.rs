use fastrand::Rng;

pub(super) const STEP: f32 = 0.19;
const PEAK: u8 = 9;
const RISE: u8 = 2;
const DROP: u8 = 5;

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

struct Shore {
    extent: f32,
    height: f32,
    phase: f32,
    pace: f32,
}

impl Shore {
    fn new(rng: &mut Rng) -> Self {
        Self {
            extent: 0.54 + rng.f32() * 0.78,
            height: 0.21 + rng.f32() * 1.53,
            phase: rng.f32() * std::f32::consts::TAU,
            pace: 0.64 + rng.f32() * 1.08,
        }
    }

    fn cape(&self, y: f32) -> f32 {
        (y * self.pace + self.phase).sin() * 0.61 + (y * 2.13 + self.phase * 0.55).cos() * 0.39
    }
}

pub(super) struct Relief {
    ridges: Vec<Hill>,
    knolls: Vec<Hill>,
    phase: f32,
    rim: [Shore; 2],
    summit: f32,
}

impl Relief {
    pub fn new(seed: u64, width: usize, height: usize) -> Self {
        let mut rng = Rng::with_seed(seed ^ 0x6549_f019);
        let peaks = width.div_ceil(4 + rng.usize(..4));
        let ridges = (0..peaks)
            .map(|i| Hill {
                x: (i as f32 + 0.24 + 0.49 * rng.f32()) * width as f32 / peaks as f32,
                y: -0.87 - rng.f32() * 0.39,
                height: if i == 0 {
                    1.22
                } else {
                    0.57 + rng.f32() * 0.75
                },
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
                    height: 1.11 + rng.f32() * 0.96,
                    radius: [1.28 + rng.f32() * 1.04, 1.24 + rng.f32() * 1.14],
                });
            }
        }
        Self {
            ridges,
            knolls,
            rim: [Shore::new(&mut rng), Shore::new(&mut rng)],
            summit: 0.86 + rng.f32() * 0.43,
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

    pub fn reach(&self, x: f32, y: f32, width: f32) -> f32 {
        let shore = &self.rim[usize::from(x > width * 0.5)];
        (shore.extent + 0.55 * shore.cape(y) + 0.105 * (3.78 * y + shore.phase).cos())
            .clamp(0.22, 1.73)
    }

    pub fn bank(&self, x: f32, y: f32, width: f32) -> f32 {
        let ridge = self.ridge(x, y);
        let edge = if x < width * 0.5 { -0.64 } else { width + 0.64 };
        let shore = &self.rim[usize::from(x > width * 0.5)];
        let mounds =
            (-(x - edge).powi(2)).exp() * (0.5 + 0.48 * shore.cape(y)).powi(2) * shore.height;
        let ripple = 0.093 * (x * 3.16 + y * 1.18 + self.phase).sin()
            + 0.081 * (y * 3.43 + x * 2.21 - self.phase).cos();
        let z =
            0.18 + self.summit * (ridge * 1.13 + (ridge * 3.91).floor() * 0.48) + mounds + ripple;
        ((z / 0.175).round() * 0.175).clamp(0.045, 3.19)
    }

    pub fn field(&self, width: usize, height: usize, bed: &[Option<u8>]) -> Vec<u8> {
        let mut steps = vec![0; width * height];
        for (i, level) in steps.iter_mut().enumerate() {
            let x = (i % width) as f32 + 0.5;
            let y = (i / width) as f32 + 0.5;
            let slope = (0.37 + 1.56 * self.ridge(x, -1.04)) * (-(y / 1.78).powi(2)).exp();
            let mound = self
                .knolls
                .iter()
                .map(|p| p.sample(x, y))
                .fold(0., f32::max);
            let edge = x.min(width as f32 - x);
            let shoulder = 0.38
                * (-(edge / 1.28).powi(2)).exp()
                * (0.64 + 0.36 * (y * 1.25 + self.phase).sin());
            let z = slope.max(mound) + shoulder + 0.17 * (0.93 * x + 0.78 * y + self.phase).cos();
            *level = (z / STEP).round().clamp(0., f32::from(PEAK)) as u8;
        }
        // Keep the channel fixed. Propagate its slope limits forward, then fit
        // each terrace against the one in front without hiding the playable top.
        let mut bounds = vec![(0, PEAK); steps.len()];
        for (i, &level) in bed.iter().enumerate() {
            if let Some(z) = level {
                bounds[i] = (z, z);
            } else if i >= width {
                let (low, high) = bounds[i - width];
                bounds[i] = (low.saturating_sub(DROP), (high + RISE).min(PEAK));
            }
        }
        for i in (0..steps.len()).rev() {
            let (mut low, mut high) = bounds[i];
            if let Some(&front) = steps.get(i + width) {
                low = low.max(front.saturating_sub(RISE));
                high = high.min(front + DROP);
            }
            steps[i] = steps[i].clamp(low, high);
        }
        steps
    }
}

use fastrand::Rng;
use std::f32::consts::TAU;

pub const WIDTH: usize = 448;
pub const HEIGHT: usize = 252;

#[derive(Clone, Copy)]
struct Agent {
    x: f32,
    y: f32,
    heading: u8,
}

#[derive(Clone, Copy)]
struct Rule {
    preferred: f32,
    reach: f32,
    // Headings and angles use 256 units per revolution.
    spread: u8,
    turn: u8,
    speed: f32,
    retention: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Veins,
    Bloom,
    Foam,
    Currents,
}

impl Pattern {
    pub fn next(self) -> Self {
        match self {
            Self::Veins => Self::Bloom,
            Self::Bloom => Self::Foam,
            Self::Foam => Self::Currents,
            Self::Currents => Self::Veins,
        }
    }

    fn rule(self) -> Rule {
        match self {
            Self::Veins => Rule {
                preferred: 8.,
                reach: 9.,
                spread: 24,
                turn: 9,
                speed: 2.,
                retention: 0.90,
            },
            Self::Bloom => Rule {
                preferred: 5.,
                reach: 13.,
                spread: 50,
                turn: 8,
                speed: 2.1,
                retention: 0.914,
            },
            Self::Foam => Rule {
                preferred: 3.,
                reach: 6.,
                spread: 28,
                turn: 21,
                speed: 1.6,
                retention: 0.91,
            },
            Self::Currents => Rule {
                preferred: 8.,
                reach: 11.,
                spread: 42,
                turn: 7,
                speed: 1.8,
                retention: 0.945,
            },
        }
    }
}

pub struct Colony {
    agents: Vec<Agent>,
    directions: Vec<[f32; 2]>,
    trail: Vec<f32>,
    next: Vec<f32>,
    rng: Rng,
    rule: Rule,
}

fn wrap(x: f32, length: usize) -> f32 {
    let end = length as f32;
    if x < 0. {
        x + end
    } else if x >= end {
        x - end
    } else {
        x
    }
}

fn cell(x: f32, y: f32) -> usize {
    y as usize % HEIGHT * WIDTH + x as usize % WIDTH
}

impl Colony {
    pub fn new(count: usize, seed: u64, pattern: Pattern) -> Self {
        let mut rng = Rng::with_seed(seed);
        let directions = (0..256)
            .map(|i| {
                let (y, x) = (i as f32 * TAU / 256.).sin_cos();
                [x, y]
            })
            .collect::<Vec<_>>();
        let mut trail = vec![0.; WIDTH * HEIGHT];
        let agents = (0..count)
            .map(|_| {
                let x = rng.f32() * WIDTH as f32;
                let y = rng.f32() * HEIGHT as f32;
                let heading = rng.u8(..);
                let (x, y) = if pattern == Pattern::Bloom {
                    let [dx, dy] = directions[heading as usize];
                    let radius = rng.f32().sqrt() * 45.;
                    (
                        (if x < WIDTH as f32 / 2. { 0.25 } else { 0.75 }) * WIDTH as f32
                            + dx * radius,
                        HEIGHT as f32 * 0.5 + dy * radius,
                    )
                } else {
                    (x, y)
                };
                trail[cell(x, y)] += 1.;
                Agent { x, y, heading }
            })
            .collect();
        Self {
            agents,
            directions,
            trail,
            next: vec![0.; WIDTH * HEIGHT],
            rng,
            rule: pattern.rule(),
        }
    }

    pub fn trail(&self) -> &[f32] {
        &self.trail
    }

    pub fn paint(&mut self, x: f32, y: f32) {
        let x = x * WIDTH as f32;
        let y = y * HEIGHT as f32;
        for _ in 0..(self.agents.len() / 50).clamp(16, 512) {
            let i = self.rng.usize(..self.agents.len());
            let a = &mut self.agents[i];
            a.x = wrap(x + 12. * self.rng.f32() - 6., WIDTH);
            a.y = wrap(y + 12. * self.rng.f32() - 6., HEIGHT);
            a.heading = self.rng.u8(..);
            self.trail[cell(a.x, a.y)] = 10.;
        }
    }

    pub fn step(&mut self) {
        let rule = self.rule;
        for a in &mut self.agents {
            let sense = |heading: u8| {
                let [dx, dy] = self.directions[heading as usize];
                let x = wrap(a.x + rule.reach * dx, WIDTH);
                let y = wrap(a.y + rule.reach * dy, HEIGHT);
                // A saturated trail repels scouts, keeping the network from
                // collapsing into a handful of permanently overloaded paths.
                -(self.trail[cell(x, y)] - rule.preferred).abs()
            };
            let front = sense(a.heading);
            let left = sense(a.heading.wrapping_sub(rule.spread));
            let right = sense(a.heading.wrapping_add(rule.spread));
            if front < left || front < right {
                let clockwise = if front < left.min(right) {
                    self.rng.bool()
                } else {
                    right > left
                };
                a.heading = if clockwise {
                    a.heading.wrapping_add(rule.turn)
                } else {
                    a.heading.wrapping_sub(rule.turn)
                };
            }
            a.heading = a.heading.wrapping_add_signed(self.rng.i8(-3..=3));
            let [dx, dy] = self.directions[a.heading as usize];
            a.x = wrap(a.x + rule.speed * dx, WIDTH);
            a.y = wrap(a.y + rule.speed * dy, HEIGHT);
        }
        // Deposit after sensing so no agent sees a trail from a later time step.
        let deposit = (20_000. / self.agents.len() as f32).min(3.);
        for a in &self.agents {
            let v = &mut self.trail[cell(a.x, a.y)];
            *v = (*v + deposit).min(30.);
        }
        for y in 0..HEIGHT {
            let row = y * WIDTH;
            let up = (y + HEIGHT - 1) % HEIGHT * WIDTH;
            let down = (y + 1) % HEIGHT * WIDTH;
            for x in 0..WIDTH {
                let left = (x + WIDTH - 1) % WIDTH;
                let right = (x + 1) % WIDTH;
                self.next[row + x] = rule.retention
                    * 0.125
                    * (4. * self.trail[row + x]
                        + self.trail[row + left]
                        + self.trail[row + right]
                        + self.trail[up + x]
                        + self.trail[down + x]);
            }
        }
        std::mem::swap(&mut self.next, &mut self.trail);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trails_diffuse_across_edges_and_remain_finite() {
        let mut world = Colony::new(2500, 42, Pattern::Bloom);
        world.paint(0., 0.);
        world.step();
        assert!(world.trail[WIDTH - 1] > 0.);
        for _ in 0..90 {
            world.step();
        }
        assert!(world.trail.iter().all(|v| (0.0..=30.).contains(v)));
        assert!(
            world
                .agents
                .iter()
                .all(|a| (0.0..WIDTH as f32).contains(&a.x) && (0.0..HEIGHT as f32).contains(&a.y))
        );
        assert!(world.trail.iter().any(|v| *v > 2.));
    }
}

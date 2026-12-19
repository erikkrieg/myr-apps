use super::{
    Projection,
    landscape::Landscape,
    paint::{square, tint},
    relief,
    tiles::Tile,
};
use myr::{graphics::Scene, ratatui::layout::Rect};
use myrsweeper::Game;
use std::{f32::consts::TAU, time::Duration};

const WAVE: f32 = 0.35;
const LIFETIME: f32 = 1.28;
const CRATER_CENTER: u8 = 2;

#[derive(Clone)]
pub(super) struct Blast {
    waves: Vec<Vec<usize>>,
    start: Option<Duration>,
    width: usize,
    depth: Vec<u8>,
    fired: usize,
}

impl Blast {
    pub fn new(game: &Game, start: Option<Duration>) -> Self {
        Self {
            waves: game.blast_waves(),
            start,
            width: game.width(),
            depth: vec![0; game.cells().len()],
            fired: 0,
        }
    }

    pub fn restart(&mut self, clock: Duration) {
        self.start = Some(clock);
        self.fired = 0;
        self.depth.fill(0);
    }

    pub fn depth(&self) -> &[u8] {
        &self.depth
    }

    fn age(&self, clock: Duration) -> f32 {
        self.start.map_or(f32::INFINITY, |start| {
            clock.saturating_sub(start).as_secs_f32()
        })
    }

    pub fn advance(&mut self, clock: Duration) {
        let elapsed = self.age(clock);
        while self.fired < self.waves.len() && elapsed >= WAVE * self.fired as f32 {
            for &mine in &self.waves[self.fired] {
                excavate(&mut self.depth, self.width, mine);
            }
            self.fired += 1;
        }
    }

    pub fn active(&self, clock: Duration) -> bool {
        self.age(clock) < WAVE * self.waves.len().saturating_sub(1) as f32 + LIFETIME
    }

    // On rewind the displayed island can still have craters and debris
    // from waves that haven't fired yet in the new playback.
    pub fn damage(
        &self,
        since: Duration,
        previous: &[Tile],
        p: Projection,
        land: &Landscape,
    ) -> Option<Rect> {
        let age = self.age(since);
        self.waves
            .iter()
            .enumerate()
            .take_while(|(i, wave)| {
                *i < self.fired
                    || wave
                        .iter()
                        .any(|&mine| previous[mine].depth == CRATER_CENTER)
            })
            .filter(|(i, _)| age < *i as f32 * WAVE + LIFETIME)
            .flat_map(|(_, wave)| wave)
            .map(|&mine| {
                let [x, y, _] = p.camera().project(self.center(land, mine));
                // Debris travels up to 2.38 cells outward and rises above the rim.
                let left = (x - 2.6 * p.unit).floor() as u16;
                let top = (y - 3.7 * p.unit).floor() as u16;
                let right = (x + 2.6 * p.unit).ceil() as u16;
                let bottom = (y + 2.7 * p.unit).ceil() as u16;
                Rect::new(left, top, right - left, bottom - top)
            })
            .reduce(Rect::union)
    }

    fn center(&self, land: &Landscape, mine: usize) -> [f32; 3] {
        [
            (mine % self.width) as f32 + 0.5,
            (mine / self.width) as f32 + 0.5,
            f32::from(land.elevation(mine)) * relief::STEP,
        ]
    }

    pub fn draw(&self, scene: &mut Scene, land: &Landscape, clock: Duration) {
        if !self.active(clock) {
            return;
        }
        let elapsed = self.age(clock);
        for (i, wave) in self.waves.iter().take(self.fired).enumerate() {
            let age = elapsed - i as f32 * WAVE;
            if age >= LIFETIME {
                continue;
            }
            for &mine in wave {
                eruption(scene, self.center(land, mine), age, mine as u64);
            }
        }
    }
}

fn excavate(depth: &mut [u8], width: usize, mine: usize) {
    let (cx, cy) = (mine % width, mine / width);
    for y in cy.saturating_sub(1)..=(cy + 1).min(depth.len() / width - 1) {
        for x in cx.saturating_sub(1)..=(cx + 1).min(width - 1) {
            let i = y * width + x;
            depth[i] = depth[i].max(if i == mine { CRATER_CENTER } else { 1 });
        }
    }
}

fn eruption(scene: &mut Scene, [x, y, surface]: [f32; 3], age: f32, seed: u64) {
    let mut random = fastrand::Rng::with_seed(899_823 ^ seed);
    let mut unit = || random.f32();
    if age < 0.31 {
        let t = age / 0.31;
        let size = (1. - t) * (1.15 + 1.6 * t);
        for (i, c) in [
            [241, 79, 22],
            [255, 150, 26],
            [255, 223, 72],
            [255, 255, 213],
        ]
        .into_iter()
        .enumerate()
        {
            let z = surface + (i as f32) * 0.225 - 0.28 + t * 0.56;
            square(scene, [x, y, z], size * (1. - i as f32 * 0.2), 0.32, c);
        }
    }
    for i in 0..44 {
        let a = (i as f32 + unit()) * TAU / 44.;
        let life = 0.42 + unit() * 0.46;
        let t = age / life;
        let reach = 0.7 + unit() * 1.68;
        let peak = 0.45 + unit() * 1.7;
        let size = 0.065 + unit() * 0.165;
        if t >= 1. {
            continue;
        }
        let r = reach * t;
        let pos = [
            x + r * a.cos(),
            y + r * a.sin(),
            surface + (4. * peak * t * (1. - t) - 0.07).max(0.02),
        ];
        let c = match i % 6 {
            0 | 1 if t < 0.55 => [255, 238, 103],
            0..=2 => [254, 108, 28],
            3 => [141, 87, 53],
            4 => [73, 55, 54],
            _ => [96, 119, 51],
        };
        let w = size * (1. - t * t);
        square(scene, pos, w, w * 1.2, c);
    }
    for i in 0..14 {
        let t = (age - 0.085 - i as f32 * 0.029) / 0.81;
        let angle = unit() * TAU;
        let radius = (0.3 + unit() * 0.63) * t;
        let stride = unit() * 0.72;
        let height = 1.35 + unit() * 1.2;
        if !(0. ..1.).contains(&t) {
            continue;
        }
        let size = (t * std::f32::consts::PI).sin() * (0.22 + 0.33 * stride);
        let pos = [
            x + radius * angle.cos() + stride * t,
            y + radius * angle.sin(),
            surface + t * height,
        ];
        square(scene, pos, size, size, tint([72, 63, 67], (t * 41.) as i32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crater_is_a_clipped_tile_aligned_neighborhood_with_one_deeper_center() {
        let mut depth = [0; 20];
        excavate(&mut depth, 5, 6);
        assert_eq!(
            depth,
            [1, 1, 1, 0, 0, 1, 2, 1, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0]
        );
        excavate(&mut depth, 5, 0);
        excavate(&mut depth, 5, 19);
        assert_eq!(
            depth,
            [2, 1, 1, 0, 0, 1, 2, 1, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 1, 2]
        );
    }
    #[test]
    fn each_wave_changes_the_grid_once_and_leaves_it_excavated() {
        let mut blast = Blast {
            waves: vec![vec![5], vec![6, 10]],
            start: Some(Duration::ZERO),
            width: 4,
            depth: vec![0; 16],
            fired: 0,
        };
        blast.advance(Duration::from_millis(345));
        assert_eq!(
            blast.depth(),
            [1, 1, 1, 0, 1, 2, 1, 0, 1, 1, 1, 0, 0, 0, 0, 0]
        );
        blast.advance(Duration::from_millis(350));
        let settled = [1, 1, 1, 1, 1, 2, 2, 1, 1, 1, 2, 1, 0, 1, 1, 1];
        assert_eq!(blast.depth(), settled);
        blast.advance(Duration::from_secs(300));
        assert_eq!(blast.depth(), settled);
        assert!(!blast.active(Duration::from_secs(300)));
    }
}

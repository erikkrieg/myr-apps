use super::{
    Canvas, Image, Print, Rect, Rgb, Spread,
    art::{mix, tint},
};
use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Kind {
    Turn,
    Leap,
    Fade,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Surface {
    Previous,
    Moving,
    Current,
}

impl Surface {
    pub fn reversed(self) -> Self {
        match self {
            Self::Previous => Self::Current,
            Self::Current => Self::Previous,
            Self::Moving => Self::Moving,
        }
    }
}

pub(super) struct Transition {
    kind: Kind,
    old: Print,
    last: Option<Instant>,
    progress: f32,
    pub(super) next_frame: Instant,
}

impl Transition {
    pub fn new(kind: Kind, old: Print) -> Self {
        Self {
            kind,
            old,
            last: None,
            progress: 0.,
            next_frame: Instant::now(),
        }
    }

    pub fn turn_origin(&self) -> Option<usize> {
        (self.kind != Kind::Fade).then_some(self.old.page)
    }

    pub fn reverse(&mut self, current: &mut Print) {
        // Swap the prints and mirror time to leave the curled edge in place.
        std::mem::swap(&mut self.old, current);
        self.progress = 1. - self.progress;
        self.next_frame = Instant::now();
    }

    pub fn frame<'a>(
        &'a mut self,
        new: &'a Print,
        g: Spread,
        paper: &'a Canvas,
        now: Instant,
    ) -> Option<Frame<'a>> {
        if self.old.page == new.page && self.kind != Kind::Fade {
            return None;
        }
        let delta = self
            .last
            .replace(now)
            .map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
        self.next_frame = now + Duration::from_secs_f64(1.0 / 60.0);
        let duration = match self.kind {
            Kind::Turn => 0.31,
            Kind::Leap => 0.215,
            Kind::Fade => 0.38,
        };
        self.progress += delta / duration;
        let t = self.progress;
        if t >= 1. {
            return None;
        }
        let effect = if self.kind == Kind::Fade {
            Effect::Fade(t * t * (3. - 2. * t))
        } else {
            let back = new.page < self.old.page;
            let leaves = if self.kind == Kind::Leap {
                (self.old.page.abs_diff(new.page) / g.leaves).clamp(1, 4)
            } else {
                1
            };
            Effect::Turn(Curl::new(g, t, back, leaves))
        };
        Some(Frame {
            old: &self.old.image,
            new: &new.image,
            paper,
            effect,
        })
    }
}

enum Effect {
    Turn(Curl),
    Fade(f32),
}

pub(super) struct Frame<'a> {
    pub old: &'a Image,
    pub new: &'a Image,
    paper: &'a Canvas,
    effect: Effect,
}

impl Frame<'_> {
    pub fn surface(&self, rect: Rect) -> Surface {
        match &self.effect {
            Effect::Turn(curl) => curl.surface(rect),
            Effect::Fade(_) => {
                let stride = self.old.size()[0] as usize;
                for y in rect.y..rect.bottom() {
                    let start = usize::from(y) * stride + usize::from(rect.x);
                    let row = start..start + usize::from(rect.width);
                    if self.old.pixels()[row.clone()] != self.new.pixels()[row] {
                        return Surface::Moving;
                    }
                }
                Surface::Current
            }
        }
    }

    pub fn paint(&self, rect: Rect) -> Canvas {
        let width = self.old.size()[0] as usize;
        let mut canvas = Canvas::new(rect.width.into(), rect.height.into(), [0; 3]).unwrap();
        for (y, row) in
            (rect.y..rect.bottom()).zip(canvas.pixels_mut().chunks_exact_mut(rect.width.into()))
        {
            let start = usize::from(y) * width;
            let line = start..start + width;
            let old = &self.old.pixels()[line.clone()];
            let new = &self.new.pixels()[line.clone()];
            match &self.effect {
                Effect::Fade(opacity) => {
                    for (pixel, x) in row.iter_mut().zip(usize::from(rect.x)..) {
                        *pixel = mix(old[x], new[x], *opacity);
                    }
                }
                Effect::Turn(curl) => {
                    let (left, right) = if curl.back { (new, old) } else { (old, new) };
                    curl.paint(row, rect.x, y, left, right, self.paper.pixels());
                }
            }
        }
        canvas
    }
}

// The turning sheet rolls over the gutter. Ink on both sides stays at
// its typeset scale. Only the rolled edge, its underside and shadow move.
struct Curl {
    edges: Vec<f32>,
    back: bool,
    side: f32,
    lift: f32,
    lip: f32,
    shadow: f32,
    leaves: usize,
    stock: [f32; 2],
}

const TOP: f32 = 0.021;
const BOTTOM: f32 = 0.928;
const OVERHANG: f32 = 0.035;

impl Curl {
    fn new(g: Spread, t: f32, back: bool, leaves: usize) -> Self {
        let phase = if back { t } else { 1. - t };
        let lift = (phase * PI).sin();
        let leaf = g.leaf_width() as f32;
        let side = if g.leaves == 1 || phase > 0.5 {
            1.
        } else {
            -1.
        };
        let progress = phase * phase * (3. - 2. * phase);
        let [left, right] = g.turn_edges();
        let center = left + progress * (right - left);
        let facing = if g.leaves == 2 {
            ((phase - 0.5).abs() * 9.).clamp(0.18, 1.)
        } else {
            1.
        };
        let lip = (leaf * (0.011 + 0.061 * lift) * facing).max(3.);
        let shadow = (leaf * (0.006 + 0.033 * lift)).max(2.);
        let edges = (0..g.height)
            .map(|y| {
                let v = y as f32 / g.height as f32 - 0.5;
                center + leaf * lift * (0.13 * v + 0.21 * (v * v - 0.08))
            })
            .collect();
        Self {
            edges,
            back,
            side,
            lift,
            lip,
            shadow,
            leaves,
            stock: [g.center(0) as f32, g.text_width()],
        }
    }

    fn surface(&self, rect: Rect) -> Surface {
        if f32::from(rect.y) >= (BOTTOM + OVERHANG) * self.edges.len() as f32 {
            return Surface::Current;
        }
        let rows = &self.edges[usize::from(rect.y)..usize::from(rect.bottom())];
        let (left, right) = rows
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &x| (x.min(lo), x.max(hi)));
        let (before, after) = if self.side > 0. {
            (self.lip, self.shadow)
        } else {
            (self.shadow, self.lip)
        };
        if f32::from(rect.right()) <= left - before {
            if self.back {
                Surface::Current
            } else {
                Surface::Previous
            }
        } else if f32::from(rect.x) >= right + after {
            if self.back {
                Surface::Previous
            } else {
                Surface::Current
            }
        } else {
            Surface::Moving
        }
    }

    fn paint(&self, row: &mut [Rgb], x0: u16, y: u16, left: &[Rgb], right: &[Rgb], paper: &[Rgb]) {
        let edge = self.edges[usize::from(y)];
        let v = f32::from(y) / self.edges.len() as f32;
        for (x, out) in (usize::from(x0)..).zip(row) {
            let delta = x as f32 - edge;
            let base = if delta < 0. { left[x] } else { right[x] };
            let d = delta * self.side;
            *out = if d >= self.shadow || d < -self.lip {
                base
            } else if d >= 0. {
                let strength = (1. - d / self.shadow).powi(2);
                let floor = ((v - TOP).min(BOTTOM - v) * 90.).clamp(0., 1.);
                mix(base, [46, 20, 7], strength * floor * 0.62)
            } else {
                self.fold(paper, left.len(), base, -d / self.lip, v)
            };
        }
    }

    // Bend just the margin over the rising edge. Sampling the blank
    // stock here keeps the writing on the two flat surfaces undistorted.
    fn fold(&self, paper: &[Rgb], width: usize, base: Rgb, u: f32, v: f32) -> Rgb {
        let height = self.edges.len();
        let elevation = self.lift * (1. - u) * (1. + 0.34 * u);
        let top = TOP - 0.016 * elevation;
        let bottom = BOTTOM + OVERHANG * elevation;
        if v < top || v > bottom {
            return base;
        }
        let layer = (u * self.leaves as f32).fract();
        let [center, span] = self.stock;
        let sx = (center + (layer - 0.5) * span * 0.5) as usize;
        let sy = ((v - top) / (bottom - top) * 0.82 + 0.05) * height as f32;
        let stock = paper[sy as usize * width + sx];
        let distance = layer * self.lip / self.leaves as f32;
        let color = if distance < 1.2 {
            [120, 66, 29]
        } else if distance < 2.6 {
            [255, 226, 148]
        } else {
            let light = 38. * (PI * layer).sin() - 30. * (1. - layer).powi(4);
            tint(stock, light)
        };
        mix(base, color, ((1. - u) * 3.).min(1.))
    }
}

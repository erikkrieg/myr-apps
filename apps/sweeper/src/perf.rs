use myr::{
    ratatui::text::Line,
    terminal::FrameStats,
    theme::{Role, Theme},
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(1);
const REFRESH: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Burst {
    last: Option<Instant>,
    pending: Option<(Instant, usize, usize)>,
    accepted: usize,
    shown: usize,
    slowest: Duration,
}

impl Burst {
    fn moved(&mut self, now: Instant, previous: usize) {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) >= WINDOW)
        {
            *self = Self::default();
        }
        self.last = Some(now);
        let (_, _, count) = self.pending.get_or_insert((now, previous, 0));
        *count += 1;
    }

    fn presented(&mut self, now: Instant, cursor: usize) {
        if let Some((start, previous, moves)) = self.pending.take() {
            self.accepted += moves;
            self.shown += usize::from(cursor != previous);
            self.slowest = self.slowest.max(now.saturating_duration_since(start));
        }
    }
}

#[derive(Default)]
struct Summary {
    fps: usize,
    mean: Duration,
    peak: Duration,
    bytes: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Hidden,
    Text,
    #[cfg(feature = "kitty")]
    Tiles,
    #[cfg(feature = "voxel")]
    Voxel,
}

#[derive(Default)]
pub struct Meter {
    view: Display,
    frames: VecDeque<FrameStats>,
    #[cfg(feature = "voxel")]
    scenes: VecDeque<Instant>,
    #[cfg(feature = "voxel")]
    last_scene: Option<Duration>,
    summary: Summary,
    burst: Burst,
    refresh: Option<Instant>,
    input: bool,
    meter_only: bool,
}

impl Meter {
    pub fn view(&mut self, view: Display) {
        if self.view != view {
            *self = Self {
                view,
                ..Self::default()
            };
        }
    }

    pub fn input(&mut self, when: Instant, before: usize, after: usize) {
        self.input = true;
        if before != after {
            self.burst.moved(when, before);
        }
    }

    #[cfg(feature = "voxel")]
    pub fn scene(&mut self, elapsed: Option<Duration>, now: Instant) {
        if self.view == Display::Voxel && elapsed.is_some() && elapsed != self.last_scene {
            self.last_scene = elapsed;
            self.scenes.push_back(now);
        }
    }

    pub fn presented(&mut self, frame: FrameStats, cursor: usize) {
        self.input = false;
        // A redraw requested solely to update this line must not sustain its own FPS.
        if (std::mem::take(&mut self.meter_only) && frame.graphics_bytes == 0)
            || self.view == Display::Hidden
        {
            return;
        }
        self.burst.presented(frame.finished, cursor);
        self.refresh.get_or_insert(frame.finished + REFRESH);
        self.frames.push_back(frame);
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.refresh
    }

    pub fn tick(&mut self, now: Instant, game_changed: bool) -> bool {
        if self.refresh.is_none_or(|due| now < due) {
            return false;
        }
        self.meter_only = !game_changed && !self.input;
        while self
            .frames
            .front()
            .is_some_and(|f| now.saturating_duration_since(f.finished) >= WINDOW)
        {
            self.frames.pop_front();
        }
        #[cfg(feature = "voxel")]
        self.scenes
            .retain(|&time| now.saturating_duration_since(time) < WINDOW);
        self.refresh = (!self.frames.is_empty()).then_some(now + REFRESH);
        let mut total = Duration::ZERO;
        let mut peak = Duration::ZERO;
        let mut bytes = 0;
        for frame in &self.frames {
            let time = frame.finished.saturating_duration_since(frame.started);
            total += time;
            peak = peak.max(time);
            bytes += frame.graphics_bytes;
        }
        let fps = self.frames.len();
        self.summary = Summary {
            fps,
            mean: total.checked_div(fps as u32).unwrap_or_default(),
            peak,
            bytes,
        };
        true
    }

    pub fn line(&self, theme: Theme, width: u16) -> Line<'static> {
        let s = &self.summary;
        let b = &self.burst;
        let ms = |time: Duration| time.as_secs_f64() * 1000.;
        let width = usize::from(width);
        let wide = width >= 108;
        let mut line = theme.line(format!("{} fps", s.fps), Role::Accent);
        let mut add = |label: &str, value: String, role| {
            if line.width() + 3 + label.len() + value.len() <= width {
                line.spans.push(theme.span(" · ", Role::Muted));
                line.spans.push(theme.span(label.to_owned(), Role::Text));
                line.spans.push(theme.span(value, role));
            }
        };
        let (ratio, role) = match b.accepted {
            0 => ("--".to_owned(), Role::Muted),
            n if n == b.shown => (format!("{n}/{n}"), Role::Positive),
            n => (format!("{}/{n}", b.shown), Role::Warning),
        };
        add("cursor ", ratio, role);
        let latency = if b.accepted == 0 {
            "--".to_owned()
        } else {
            format!("{:.1} ms", ms(b.slowest))
        };
        add(
            if wide { "move max " } else { "move " },
            latency,
            Role::Strong,
        );
        if wide {
            add(
                "frame ",
                format!("{:.1} ms avg / {:.1} ms max", ms(s.mean), ms(s.peak)),
                Role::Text,
            );
        } else {
            add("avg ", format!("{:.1} ms", ms(s.mean)), Role::Text);
        }
        if self.view != Display::Text {
            let bytes = s.bytes as f64 / 1024.;
            let rate = if bytes >= 1024. {
                format!("{:.1} MiB/s", bytes / 1024.)
            } else {
                format!("{bytes:.0} KiB/s")
            };
            add(if wide { "Kitty " } else { "" }, rate, Role::Accent2);
        }
        #[cfg(feature = "voxel")]
        if self.view == Display::Voxel {
            add("scene ", format!("{} Hz", self.scenes.len()), Role::Text);
        }
        let hint = theme.hint_line(&[(":perf", "hide")]);
        if line.width() + 2 + hint.width() <= width {
            line.spans
                .push(theme.span(" ".repeat(width - line.width() - hint.width()), Role::Muted));
            line.spans.extend(hint.spans);
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_completed_moves_and_excludes_idle_refreshes() {
        let mut meter = Meter::default();
        meter.view(Display::Text);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let frame = |begin, end, bytes| FrameStats {
            started: at(begin),
            finished: at(end),
            graphics_bytes: bytes,
        };
        for i in 0..8 {
            meter.input(at(i as u64), i, i + 1);
        }
        meter.presented(frame(8, 11, 120), 8);
        meter.input(at(30), 8, 7);
        meter.presented(frame(31, 32, 280), 7);
        assert!(!meter.tick(at(200), false));
        assert!(meter.tick(at(270), true));
        assert_eq!((meter.burst.shown, meter.burst.accepted), (2, 9));
        assert_eq!(meter.burst.slowest, Duration::from_millis(11));
        assert_eq!(meter.summary.fps, 2);
        assert_eq!(meter.summary.mean, Duration::from_millis(2));
        assert_eq!(meter.summary.peak, Duration::from_millis(3));
        assert_eq!(meter.summary.bytes, 400);
        meter.presented(frame(270, 275, 20), 7);
        assert!(meter.tick(at(600), false));
        meter.presented(frame(600, 608, 0), 7);
        assert_eq!(meter.frames.len(), 3);
        assert!(meter.tick(at(1300), false));
        meter.presented(frame(1300, 1302, 0), 7);
        assert_eq!(meter.summary.fps, 0);
        assert!(meter.deadline().is_none());
        meter.input(at(1400), 7, 6);
        meter.presented(frame(1401, 1404, 0), 6);
        assert_eq!((meter.burst.shown, meter.burst.accepted), (1, 1));
        assert_eq!(meter.burst.slowest, Duration::from_millis(4));
    }

    #[cfg(feature = "voxel")]
    #[test]
    fn only_completed_island_updates_count_as_scenes() {
        let mut meter = Meter::default();
        meter.view(Display::Voxel);
        let now = Instant::now();
        let later = now + Duration::from_millis(500);
        for time in [
            Some(Duration::ZERO),
            None,
            Some(Duration::ZERO),
            Some(REFRESH),
        ] {
            meter.scene(time, now);
            meter.presented(
                FrameStats {
                    started: now,
                    finished: now,
                    graphics_bytes: 1024,
                },
                0,
            );
        }
        assert!(meter.tick(later, false));
        let wide = meter.line(Theme::new(false), 140).to_string();
        assert!(wide.contains("4 fps") && wide.contains("scene 2 Hz") && wide.contains("4 KiB/s"));
        meter.view(Display::Tiles);
        assert!(meter.scenes.is_empty());
        assert!(meter.frames.is_empty());
    }

    #[test]
    fn compact_readings_keep_the_cursor_count_and_never_wrap() {
        let mut meter = Meter::default();
        meter.view(Display::Text);
        let now = Instant::now();
        meter.input(now, 0, 1);
        meter.input(now, 1, 0);
        meter.presented(
            FrameStats {
                started: now,
                finished: now + Duration::from_millis(38),
                graphics_bytes: 0,
            },
            0,
        );
        assert_eq!((meter.burst.shown, meter.burst.accepted), (0, 2));
        let theme = Theme::new(false);
        for width in [20, 30, 42, 60, 80, 120, 170] {
            let line = meter.line(theme, width);
            assert!(line.width() <= usize::from(width));
            assert!(line.to_string().contains("cursor 0/2"));
        }
        meter.view(Display::Hidden);
        assert!(meter.deadline().is_none());
    }
}

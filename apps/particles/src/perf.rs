use myr::{
    pane::{Placement, clear_overlay},
    render::{Frame, Readout, Rect},
    terminal::FrameStats,
    theme::{Role, Theme},
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Sample {
    output: FrameStats,
    step: Duration,
    raster: Duration,
}

#[derive(Default)]
struct Summary {
    fps: f64,
    mib: f64,
    kib_per_frame: f64,
    step: f64,
    raster: f64,
    frame: f64,
    p95: f64,
}

fn ms(t: Duration) -> f64 {
    t.as_secs_f64() * 1000.
}

impl Summary {
    fn from_samples<'a>(samples: impl Iterator<Item = &'a Sample>, elapsed: Duration) -> Self {
        let mut frames = Vec::new();
        let mut bytes = 0;
        let mut step = 0.;
        let mut raster = 0.;
        let mut total = 0.;
        for sample in samples {
            let frame = sample.output;
            let dt = frame.finished.duration_since(frame.started);
            frames.push(dt);
            total += ms(dt);
            bytes += frame.graphics_bytes;
            step += ms(sample.step);
            raster += ms(sample.raster);
        }
        if frames.is_empty() || elapsed.is_zero() {
            return Self::default();
        }
        let n = frames.len();
        let percentile = (n * 95).div_ceil(100) - 1;
        let p95 = ms(*frames.select_nth_unstable(percentile).1);
        Self {
            fps: n as f64 / elapsed.as_secs_f64(),
            mib: bytes as f64 / (1024. * 1024.) / elapsed.as_secs_f64(),
            kib_per_frame: bytes as f64 / 1024. / n as f64,
            step: step / n as f64,
            raster: raster / n as f64,
            frame: total / n as f64,
            p95,
        }
    }
}

struct Submission {
    step: Option<Duration>,
    raster: Duration,
    input: Option<Instant>,
    current: bool,
}

#[derive(Default)]
pub struct Meter {
    submitted: Option<Submission>,
    samples: VecDeque<Sample>,
    window_start: Option<Instant>,
    refreshed: Option<Instant>,
    summary: Summary,
    input: Option<Instant>,
    latency: Option<Duration>,
    run: Vec<Sample>,
    start: Option<Instant>,
    limit: Option<usize>,
}

impl Meter {
    pub fn new(limit: Option<usize>) -> Self {
        Self {
            limit,
            ..Default::default()
        }
    }

    pub fn reset_window(&mut self) {
        if let Some(frame) = &mut self.submitted {
            frame.current = false;
        }
        self.samples.clear();
        self.window_start = None;
        self.refreshed = None;
        self.summary = Summary::default();
        self.latency = None;
    }

    pub fn input(&mut self, when: Instant) {
        self.input.get_or_insert(when);
    }

    pub fn can_step(&self) -> bool {
        let in_flight = self.submitted.as_ref().is_some_and(|s| s.step.is_some());
        self.limit
            .is_none_or(|n| self.run.len() + usize::from(in_flight) < n)
    }

    pub fn submit(&mut self, step: Option<Duration>, raster: Duration) {
        // Input can arrive for the next frame while this one is being encoded.
        self.submitted = Some(Submission {
            step,
            raster,
            input: self.input.take(),
            current: true,
        });
    }

    pub fn presented(&mut self, output: FrameStats) -> bool {
        let Some(sent) = self.submitted.take() else {
            return false;
        };
        self.start.get_or_insert(output.finished);
        if sent.current {
            self.window_start.get_or_insert(output.finished);
            if let Some(input) = sent.input {
                self.latency = Some(output.finished.saturating_duration_since(input));
            }
        }
        let Some(step) = sent.step else { return false };
        let sample = Sample {
            output,
            step,
            raster: sent.raster,
        };
        if sent.current {
            self.record(sample);
        }
        if let Some(n) = self.limit {
            self.run.push(sample);
            return self.run.len() >= n;
        }
        false
    }

    fn record(&mut self, sample: Sample) {
        let now = sample.output.finished;
        self.samples.push_back(sample);
        if self
            .refreshed
            .is_none_or(|time| now.duration_since(time) >= Duration::from_millis(250))
        {
            self.refreshed = Some(now);
            self.samples
                .retain(|s| now.duration_since(s.output.finished) < Duration::from_secs(1));
            let elapsed = now
                .duration_since(*self.window_start.get_or_insert(now))
                .min(Duration::from_secs(1));
            self.summary = Summary::from_samples(self.samples.iter(), elapsed);
        }
    }

    pub fn report(&self) -> Option<String> {
        let elapsed = self.run.last()?.output.finished.duration_since(self.start?);
        let s = Summary::from_samples(self.run.iter(), elapsed);
        let unit = if self.run.len() == 1 {
            "frame"
        } else {
            "frames"
        };
        Some(format!(
            "{} {unit} in {:.2} s | {:.1} fps | step {:.2} ms | raster {:.2} ms | frame {:.2} ms (p95 {:.2} ms) | Kitty {:.2} MiB/s ({:.1} KiB/frame)",
            self.run.len(),
            elapsed.as_secs_f64(),
            s.fps,
            s.step,
            s.raster,
            s.frame,
            s.p95,
            s.mib,
            s.kib_per_frame
        ))
    }

    pub fn draw(
        &self,
        frame: &mut Frame,
        area: Rect,
        theme: Theme,
        kitty: bool,
        paused: bool,
        fps: u32,
    ) {
        let s = &self.summary;
        let title = if paused {
            "Paused".to_owned()
        } else if s.fps == 0. {
            "Measuring".to_owned()
        } else {
            format!("{:.0} fps", s.fps)
        };
        let mut panel = Readout::new(title).hint("p", "hide");
        if kitty {
            panel = panel.row("Kitty", format!("{:.2} MiB/s", s.mib), Role::Accent2);
        }
        let (p95, role) = if s.p95 > 1000. / f64::from(fps) {
            ("p95 frame !", Role::Warning)
        } else {
            ("p95 frame", Role::Strong)
        };
        panel = panel
            .row("step", format!("{:.2} ms", s.step), Role::Text)
            .row("raster", format!("{:.2} ms", s.raster), Role::Text)
            .row("frame", format!("{:.2} ms", s.frame), Role::Strong)
            .row(p95, format!("{:.2} ms", s.p95), role);
        if kitty {
            panel = panel.row(
                "per frame",
                format!("{:.1} KiB", s.kib_per_frame),
                Role::Accent2,
            );
        }
        panel = panel.row(
            "last input",
            self.latency
                .map_or_else(|| "—".to_owned(), |d| format!("{:.1} ms", ms(d))),
            Role::Text,
        );
        if area.width >= 70 && area.height >= 18 {
            let rect = Rect::new(area.right() - 25, area.y, 25, panel.height());
            clear_overlay(frame, rect, Placement::Fill);
            panel.draw(frame, rect, theme);
        } else {
            let rect = Rect::new(area.x, area.y, area.width, 1);
            clear_overlay(frame, rect, Placement::Fill);
            frame.render_widget(panel.compact(theme, rect.width), rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measures_flushed_steps_and_matches_input_to_the_submitted_frame() {
        let t = Instant::now();
        let at = |n| t + Duration::from_millis(n);
        let frame = |n| FrameStats {
            started: at(n - 3),
            finished: at(n),
            graphics_bytes: 524288,
        };
        let mut meter = Meter::new(Some(2));
        meter.submit(None, Duration::ZERO);
        assert!(!meter.presented(frame(10)));
        meter.submit(Some(Duration::from_millis(1)), Duration::from_millis(2));
        meter.input(at(505));
        assert!(!meter.presented(frame(510)));
        assert!(meter.latency.is_none());
        assert!(meter.can_step());
        meter.submit(Some(Duration::from_millis(1)), Duration::from_millis(2));
        assert!(!meter.can_step());
        assert!(meter.presented(frame(1010)));
        assert_eq!(meter.latency, Some(Duration::from_millis(505)));
        assert_eq!(meter.summary.mib, 1.);
        assert_eq!(meter.summary.kib_per_frame, 512.);
        assert_eq!(meter.summary.fps, 2.);
        assert_eq!(meter.summary.step, 1.);
        assert_eq!(meter.summary.raster, 2.);
        assert_eq!(meter.summary.p95, 3.);
        assert!(meter.report().unwrap().contains("2.0 fps"));
    }

    #[test]
    fn changing_workload_excludes_unfinished_output_from_the_live_window() {
        let mut meter = Meter::new(Some(1));
        meter.submit(Some(Duration::from_millis(5)), Duration::ZERO);
        meter.reset_window();
        let now = Instant::now();
        assert!(meter.presented(FrameStats {
            started: now,
            finished: now + Duration::from_millis(4),
            graphics_bytes: 256,
        }));
        assert!(meter.samples.is_empty());
        assert_eq!(meter.run.len(), 1);
    }

    #[test]
    fn percentile_uses_the_nearest_rank_and_the_window_expires() {
        let mut meter = Meter::new(None);
        let start = Instant::now();
        let flush = |meter: &mut Meter, at, duration| {
            let finished = start + Duration::from_millis(at);
            meter.submit(Some(Duration::ZERO), Duration::ZERO);
            meter.presented(FrameStats {
                started: finished - Duration::from_millis(duration),
                finished,
                graphics_bytes: 0,
            });
        };
        for i in 1..=21 {
            flush(&mut meter, 25 * i, i);
        }
        assert_eq!(meter.summary.p95, 20.);
        flush(&mut meter, 2000, 3);
        assert_eq!(meter.summary.p95, 3.);
        assert_eq!(meter.summary.fps, 1.);
        assert!(meter.report().is_none());
    }
}

use myr::{
    chart::Sparkline,
    render::{Frame, Line, Readout},
    terminal::FrameStats,
    theme::{Role, Theme},
    widget::View,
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
    sent: bool,
    gap: Duration,
}

#[derive(Default)]
struct Summary {
    sent_per_sec: f64,
    max_gap: Duration,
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
        let mut sent = 0;
        let mut max_gap = Duration::ZERO;
        let mut step = 0.;
        let mut raster = 0.;
        let mut total = 0.;
        for sample in samples {
            let frame = sample.output;
            let dt = frame.finished.duration_since(frame.started);
            frames.push(dt);
            total += ms(dt);
            bytes += frame.graphics_bytes;
            sent += usize::from(sample.sent);
            max_gap = max_gap.max(sample.gap);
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
            sent_per_sec: sent as f64 / elapsed.as_secs_f64(),
            max_gap,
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
    kitty: bool,
    input: Option<Instant>,
    current: bool,
}

#[derive(Default)]
pub struct Meter {
    submitted: Option<Submission>,
    samples: VecDeque<Sample>,
    window_start: Option<Instant>,
    last_update: Option<Instant>,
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
        self.last_update = None;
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

    pub fn submit(&mut self, step: Option<Duration>, raster: Duration, kitty: bool) {
        // Input can arrive for the next frame while this one is being encoded.
        self.submitted = Some(Submission {
            step,
            raster,
            kitty,
            input: self.input.take(),
            current: true,
        });
    }

    pub fn presented(&mut self, output: FrameStats) -> bool {
        let Some(submission) = self.submitted.take() else {
            return false;
        };
        let start = if submission.step.is_some() {
            output.started
        } else {
            output.finished
        };
        self.start.get_or_insert(start);
        if submission.current {
            self.window_start.get_or_insert(start);
            self.last_update.get_or_insert(start);
            if let Some(input) = submission.input {
                self.latency = Some(output.finished.saturating_duration_since(input));
            }
        }
        let Some(step) = submission.step else {
            return false;
        };
        // A text-only flush (e.g. a changed step counter) can leave the Kitty image untouched.
        let sent = !submission.kitty || output.graphics_bytes > 0;
        let previous = self.last_update.unwrap_or(output.started);
        let sample = Sample {
            output,
            step,
            raster: submission.raster,
            sent,
            gap: output.finished.saturating_duration_since(previous),
        };
        if submission.current {
            if sent {
                self.last_update = Some(output.finished);
            }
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
        let mut start = self.window_start.unwrap_or(sample.output.started);
        if now.duration_since(self.refreshed.unwrap_or(start)) >= Duration::from_millis(250) {
            self.refreshed = Some(now);
            // Include the full interval before the oldest counted frame. Clipping
            // the denominator to one second biases the rate upward under jitter.
            while let Some(first) = self.samples.front()
                && now.duration_since(first.output.finished) >= Duration::from_secs(1)
            {
                start = first.output.finished;
                self.samples.pop_front();
            }
            self.window_start = Some(start);
            self.summary = Summary::from_samples(self.samples.iter(), now.duration_since(start));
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
            "{} {unit} in {:.2} s | {:.1} steps/s | {:.1} sent/s | max gap {:.1} ms | step {:.2} ms | raster {:.2} ms | frame {:.2} ms (p95 {:.2} ms) | Kitty {:.2} MiB/s ({:.1} KiB/frame)",
            self.run.len(),
            elapsed.as_secs_f64(),
            self.run.len() as f64 / elapsed.as_secs_f64(),
            s.sent_per_sec,
            ms(s.max_gap),
            s.step,
            s.raster,
            s.frame,
            s.p95,
            s.mib,
            s.kib_per_frame
        ))
    }

    fn rate(&self) -> String {
        if self.refreshed.is_none() {
            "Measuring".to_owned()
        } else {
            format!("{:.0} sent/s", self.summary.sent_per_sec)
        }
    }

    pub fn compact(&self, t: Theme, width: u16, kitty: bool, running: bool) -> Line<'static> {
        if !running {
            return Line::default();
        }
        let mut panel = Readout::new(self.rate()).row(
            "gap",
            format!("{:.1} ms", ms(self.summary.max_gap)),
            Role::Text,
        );
        if kitty {
            panel = panel.row(
                "Kitty",
                format!("{:.1} MiB/s", self.summary.mib),
                Role::Accent2,
            );
        }
        panel.compact(t, width)
    }

    pub fn draw(&self, frame: &mut Frame, view: View, kitty: bool, paused: bool, fps: u32) {
        use crate::view::{entry, inset, row};
        let t = view.theme;
        let a = inset(view.area);
        let s = &self.summary;
        let budget = 1000. / f64::from(fps);
        let mut y = 0;
        let mut show = |label: &str, value: String, role: Role| {
            entry(frame, t, row(a, y), label, &value, role, false);
            y += 1;
        };
        if paused {
            show("Output", "Paused".into(), Role::Warning);
        } else {
            show(
                "Output",
                self.rate(),
                if self.refreshed.is_some() && s.sent_per_sec == 0. {
                    Role::Warning
                } else {
                    Role::Positive
                },
            );
        }
        show(
            if s.p95 > budget {
                "p95 frame !"
            } else {
                "p95 frame"
            },
            format!("{:.2} ms", s.p95),
            if s.p95 > budget {
                Role::Warning
            } else {
                Role::Strong
            },
        );
        show(
            "Max gap",
            format!("{:.1} ms", ms(s.max_gap)),
            if ms(s.max_gap) > 2. * budget {
                Role::Warning
            } else {
                Role::Text
            },
        );
        if kitty {
            show("Kitty", format!("{:.1} MiB/s", s.mib), Role::Accent2);
        }
        if a.height >= 13 {
            show("", String::new(), Role::Muted);
        }
        show("Step", format!("{:.2} ms", s.step), Role::Text);
        show("Raster", format!("{:.2} ms", s.raster), Role::Text);
        show(
            if a.width >= 22 {
                "Draw + flush"
            } else {
                "Frame"
            },
            format!("{:.2} ms", s.frame),
            Role::Strong,
        );
        if kitty {
            show(
                "Per frame",
                format!("{:.1} KiB", s.kib_per_frame),
                Role::Accent2,
            );
        }
        show(
            "Last input",
            self.latency
                .map_or_else(|| "—".to_owned(), |d| format!("{:.1} ms", ms(d))),
            Role::Text,
        );
        for (label, role, traffic) in [
            ("Frame time", Role::Accent, false),
            ("Kitty traffic", Role::Accent2, true),
        ] {
            if a.height < y + 3 || traffic && !kitty {
                break;
            }
            let mut samples = vec![0u64; usize::from(a.width)];
            for (point, sample) in samples.iter_mut().rev().zip(self.samples.iter().rev()) {
                let out = sample.output;
                *point = if traffic {
                    out.graphics_bytes as u64
                } else {
                    out.finished.duration_since(out.started).as_micros() as u64
                };
            }
            let peak = samples.iter().copied().max().unwrap_or(0) as f64;
            let value = if traffic {
                format!("{:.0} KiB", peak / 1024.)
            } else {
                format!("{:.1} ms", peak / 1000.)
            };
            let value = if a.width >= 28 {
                format!("peak {value}")
            } else {
                value
            };
            entry(frame, t, row(a, y + 1), label, &value, Role::Muted, false);
            frame.render_widget(
                Sparkline::default().data(samples).style(t.style(role)),
                row(a, y + 2),
            );
            y += 3;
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
        meter.submit(None, Duration::ZERO, true);
        assert!(!meter.presented(frame(10)));
        meter.submit(
            Some(Duration::from_millis(1)),
            Duration::from_millis(2),
            true,
        );
        meter.input(at(505));
        assert!(!meter.presented(frame(510)));
        assert!(meter.latency.is_none());
        assert!(meter.can_step());
        meter.submit(
            Some(Duration::from_millis(1)),
            Duration::from_millis(2),
            true,
        );
        assert!(!meter.can_step());
        assert!(meter.presented(frame(1010)));
        assert_eq!(meter.latency, Some(Duration::from_millis(505)));
        assert_eq!(meter.summary.mib, 1.);
        assert_eq!(meter.summary.kib_per_frame, 512.);
        assert_eq!(meter.summary.sent_per_sec, 2.);
        assert_eq!(meter.summary.step, 1.);
        assert_eq!(meter.summary.raster, 2.);
        assert_eq!(meter.summary.p95, 3.);
        assert!(meter.report().unwrap().contains("2.0 sent/s"));
    }

    #[test]
    fn unchanged_kitty_frames_count_toward_the_run_but_not_the_send_rate() {
        let mut meter = Meter::new(Some(120));
        let start = Instant::now();
        for i in 0..=120 {
            let finished = start + Duration::from_secs_f64(i as f64 / 120.);
            meter.submit((i != 0).then_some(Duration::ZERO), Duration::ZERO, true);
            let done = meter.presented(FrameStats {
                started: finished - Duration::from_millis(1),
                finished,
                graphics_bytes: if i == 0 || i == 30 { 1024 } else { 0 },
            });
            assert_eq!(done, i == 120);
        }
        assert_eq!(meter.summary.sent_per_sec, 1.);
        assert_eq!(meter.summary.max_gap, Duration::from_millis(750));
        assert!(
            meter
                .report()
                .unwrap()
                .contains("120.0 steps/s | 1.0 sent/s")
        );
        meter.reset_window();
        assert!(meter.last_update.is_none());
        assert_eq!(meter.summary.sent_per_sec, 0.);
    }

    #[test]
    fn changing_workload_excludes_unfinished_output_from_the_live_window() {
        let mut meter = Meter::new(Some(1));
        meter.submit(Some(Duration::from_millis(5)), Duration::ZERO, true);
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
    fn rolling_rate_uses_complete_intervals_and_idle_gaps_survive_eviction() {
        let start = Instant::now();
        let mut meter = Meter::new(None);
        for i in 0..=120 {
            let elapsed = Duration::from_secs_f64(i as f64 / 30.) + Duration::from_micros(120 - i);
            let finished = start + elapsed;
            meter.submit((i != 0).then_some(Duration::ZERO), Duration::ZERO, true);
            meter.presented(FrameStats {
                started: finished - Duration::from_micros(50),
                finished,
                graphics_bytes: 64,
            });
        }
        assert!((meter.summary.sent_per_sec - 30.).abs() < 0.01);

        meter.reset_window();
        for i in 0..=10 {
            let finished = start + Duration::from_millis(250 * i);
            meter.submit((i != 0).then_some(Duration::ZERO), Duration::ZERO, true);
            meter.presented(FrameStats {
                started: finished,
                finished,
                graphics_bytes: 0,
            });
        }
        assert_eq!(meter.summary.sent_per_sec, 0.);
        assert_eq!(meter.summary.max_gap, Duration::from_millis(2500));
    }

    #[test]
    fn percentile_uses_the_nearest_rank_and_the_window_expires() {
        let mut meter = Meter::new(None);
        let start = Instant::now();
        let flush = |meter: &mut Meter, at, duration| {
            let finished = start + Duration::from_millis(at);
            meter.submit(Some(Duration::ZERO), Duration::ZERO, false);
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
        assert_eq!(meter.summary.sent_per_sec, 1. / 1.475);
        assert_eq!(meter.summary.max_gap, Duration::from_millis(1475));
        assert!(meter.report().is_none());
    }
}

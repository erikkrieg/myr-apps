use crate::board::Style;
use myr::{
    ratatui::{
        Frame,
        layout::Rect,
        text::Line,
        widgets::{Block, Borders, Padding, Paragraph},
    },
    terminal::FrameStats,
    theme::{Role, Theme},
    widget::View,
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

    fn presented(&mut self, now: Instant, frame: &Submission) {
        if let Some((start, previous, moves)) = frame.moves {
            self.accepted += moves;
            self.shown += usize::from(frame.cursor != previous);
            self.slowest = self.slowest.max(now.saturating_duration_since(start));
        }
    }
}

struct Submission {
    cursor: usize,
    moves: Option<(Instant, usize, usize)>,
    edit: Option<Instant>,
    meter_only: bool,
    scene: Option<Duration>,
}

struct Sample {
    stats: FrameStats,
    scene_changed: bool,
}

#[derive(Default)]
struct Summary {
    fps: usize,
    scenes: usize,
    mean: Duration,
    peak: Duration,
    bytes: usize,
}

impl Summary {
    fn frame_times(&self) -> String {
        // The narrowest panel leaves ten columns after the frame label.
        let compact = |time: Duration| {
            let ms = time.as_secs_f64() * 1000.;
            if ms < 9.95 {
                format!("{ms:.1}")
            } else {
                format!("{ms:.0}")
            }
        };
        if self.peak.as_millis() >= 999 {
            format!(
                "{:.1}/{:.1} s",
                self.mean.as_secs_f64(),
                self.peak.as_secs_f64()
            )
        } else {
            format!("{}/{} ms", compact(self.mean), compact(self.peak))
        }
    }
}

#[derive(Default)]
pub struct Meter {
    view: Option<Style>,
    frames: VecDeque<Sample>,
    last_scene: Option<Duration>,
    summary: Summary,
    burst: Burst,
    submitted: Option<Submission>,
    edit_started: Option<Instant>,
    last_edit: Option<Duration>,
    refresh: Option<Instant>,
    input: bool,
    meter_only: bool,
}

impl Meter {
    pub fn view(&mut self, view: Option<Style>) {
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

    pub fn edit(&mut self, when: Instant) {
        self.edit_started.get_or_insert(when);
    }

    // More input can arrive while the terminal is flushing this frame.
    pub fn drawn(&mut self, cursor: usize, cells_ready: bool, scene: Option<Duration>) {
        self.submitted = Some(Submission {
            cursor,
            moves: self.burst.pending.take(),
            edit: if cells_ready {
                self.edit_started.take()
            } else {
                None
            },
            meter_only: std::mem::take(&mut self.meter_only) && !self.input,
            scene,
        });
        self.input = false;
    }

    pub fn presented(&mut self, frame: FrameStats) {
        let Some(sent) = self.submitted.take() else {
            return;
        };
        let Some(view) = self.view else { return };
        // Polling a worker can submit the previous image. Only a frame with
        // graphics traffic can change the board in an image view.
        if frame.graphics_bytes == 0 && (sent.meter_only || view != Style::Text) {
            return;
        }
        self.burst.presented(frame.finished, &sent);
        if let Some(start) = sent.edit {
            self.last_edit = Some(frame.finished.saturating_duration_since(start));
        }

        let scene_changed =
            view == Style::Voxel && sent.scene.is_some() && sent.scene != self.last_scene;
        if scene_changed {
            self.last_scene = sent.scene;
        }
        self.refresh.get_or_insert(frame.finished + REFRESH);
        self.frames.push_back(Sample {
            stats: frame,
            scene_changed,
        });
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
            .is_some_and(|f| now.saturating_duration_since(f.stats.finished) >= WINDOW)
        {
            self.frames.pop_front();
        }

        self.refresh = (!self.frames.is_empty()).then_some(now + REFRESH);
        let mut total = Duration::ZERO;
        let mut peak = Duration::ZERO;
        let mut bytes = 0;
        let mut scenes = 0;
        for sample in &self.frames {
            let frame = &sample.stats;
            scenes += usize::from(sample.scene_changed);
            let time = frame.finished.saturating_duration_since(frame.started);
            total += time;
            peak = peak.max(time);
            bytes += frame.graphics_bytes;
        }
        let fps = self.frames.len();
        self.summary = Summary {
            fps,
            scenes,
            mean: total.checked_div(fps as u32).unwrap_or_default(),
            peak,
            bytes,
        };
        true
    }

    fn readings(&self) -> Vec<(&'static str, String, Role)> {
        let s = &self.summary;
        let b = &self.burst;
        let ms = |time: Duration| format!("{:.1} ms", time.as_secs_f64() * 1000.);
        let (ratio, role) = match b.accepted {
            0 => ("--".to_owned(), Role::Muted),
            n if n == b.shown => (format!("{n}/{n}"), Role::Positive),
            n => (format!("{}/{n}", b.shown), Role::Warning),
        };
        let latency = if b.accepted == 0 {
            "--".to_owned()
        } else {
            ms(b.slowest)
        };
        let mut rows = vec![
            ("cursor", ratio, role),
            ("move max", latency, Role::Strong),
            (
                "last edit",
                self.last_edit.map_or_else(|| "--".to_owned(), ms),
                Role::Strong,
            ),
            ("frame", s.frame_times(), Role::Text),
        ];
        if self.view != Some(Style::Text) {
            let bytes = s.bytes as f64 / 1024.;
            let rate = if bytes >= 1024. {
                format!("{:.1} MiB/s", bytes / 1024.)
            } else {
                format!("{bytes:.0} KiB/s")
            };
            rows.push(("Kitty", rate, Role::Accent2));
        }

        if self.view == Some(Style::Voxel) {
            rows.push(("scene", format!("{} Hz", s.scenes), Role::Text));
        }
        rows
    }

    fn fps(&self, theme: Theme) -> Line<'static> {
        theme.line(format!("{} fps", self.summary.fps), Role::Accent)
    }

    fn compact(&self, theme: Theme, width: u16) -> Line<'static> {
        let mut line = self.fps(theme);
        for (label, value, role) in self.readings() {
            if line.width() + 4 + label.len() + value.len() <= usize::from(width) {
                line.spans.push(theme.span(" · ", Role::Muted));
                line.spans.push(theme.span(format!("{label} "), Role::Text));
                line.spans.push(theme.span(value, role));
            }
        }
        line
    }

    pub fn render(&self, frame: &mut Frame, view: View, occupied: Rect, heading: &mut Rect) {
        let theme = view.theme;
        let palette = theme.palette();
        let surface = theme
            .base_style()
            .bg(theme.gradient(palette.background, palette.focus).at(0.65));
        let rows = self.readings();
        let height = rows.len() as u16 + 1;
        if let Some(panel) = panel_area(view.area, occupied, height) {
            let width = usize::from(panel.width) - 3;
            let mut head = self.fps(theme);
            let hide = theme.hint_line(&[(":perf", "hide")]);
            if head.width() + hide.width() < width {
                head.spans
                    .push(" ".repeat(width - head.width() - hide.width()).into());
                head.spans.extend(hide.spans);
            }
            let mut lines = vec![head];
            for (label, value, role) in rows {
                let space = width.saturating_sub(value.len() + 1);
                let label = if label.len() <= space {
                    label
                } else {
                    label.split_once(' ').map_or("", |(_, short)| short)
                };
                let mut line = theme.line(format!("{label:<space$} "), Role::Text);
                line.spans.push(theme.span(value, role));
                lines.push(line);
            }
            frame.render_widget(
                Paragraph::new(lines)
                    .style(surface)
                    .block(panel_border(theme)),
                panel,
            );
        } else {
            // A zoomed board can fill every row below the heading. Keep the
            // zoom targets fixed and reserve part of the title for a badge.
            let available = heading.width.saturating_sub(15).max(10).min(heading.width);
            let line = self.compact(theme, available.saturating_sub(3));
            let width = (line.width() as u16 + 3).min(available);
            let badge = Rect::new(heading.right() - width, heading.y, width, 1);
            heading.width = heading.width.saturating_sub(width + 1);
            frame.render_widget(
                Paragraph::new(line)
                    .style(surface)
                    .block(panel_border(theme)),
                badge,
            );
        }
    }
}

fn panel_border(theme: Theme) -> Block<'static> {
    Block::new()
        .borders(Borders::LEFT)
        .border_style(theme.style(Role::Accent))
        .padding(Padding::horizontal(1))
}

fn panel_area(pane: Rect, occupied: Rect, height: u16) -> Option<Rect> {
    let top = pane.y + 1;
    let bottom = pane.bottom().saturating_sub(1);
    if bottom < top + height {
        return None;
    }
    let above = occupied.y.saturating_sub(top);
    let below = bottom.saturating_sub(occupied.bottom());
    let right = pane.right().saturating_sub(occupied.right());
    let left = occupied.x.saturating_sub(pane.x);
    let (edge, y, room) = if above >= height || right >= 19 {
        (
            pane.right(),
            top,
            if above >= height { pane.width } else { right },
        )
    } else if left >= 19 {
        (occupied.x, top, left)
    } else if below >= height {
        (pane.right(), bottom - height, pane.width)
    } else {
        return None;
    };
    let width = room.min(25);
    (width >= 19).then(|| Rect::new(edge - width, y, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_panels_avoid_play_and_the_control_rows() {
        let pane = Rect::new(10, 3, 90, 25);
        for area in [
            Rect::new(12, 13, 86, 12),
            Rect::new(12, 4, 86, 12),
            Rect::new(33, 4, 67, 23),
            Rect::new(10, 4, 70, 23),
        ] {
            let panel = panel_area(pane, area, 7).unwrap();
            assert_eq!(panel.intersection(pane), panel);
            assert!(panel.top() > pane.top() && panel.bottom() < pane.bottom());
            assert!(!panel.intersects(area));
        }
        assert!(panel_area(pane, Rect::new(10, 4, 90, 23), 7).is_none());
    }

    #[test]
    fn measures_completed_moves_and_excludes_idle_refreshes() {
        let mut meter = Meter::default();
        meter.view(Some(Style::Text));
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
        meter.drawn(8, true, None);
        meter.presented(frame(8, 11, 120));
        meter.input(at(30), 8, 7);
        meter.drawn(7, true, None);
        meter.presented(frame(31, 32, 280));
        assert!(!meter.tick(at(200), false));
        assert!(meter.tick(at(270), true));
        assert_eq!((meter.burst.shown, meter.burst.accepted), (2, 9));
        assert_eq!(meter.burst.slowest, Duration::from_millis(11));
        assert_eq!(meter.summary.fps, 2);
        assert_eq!(meter.summary.mean, Duration::from_millis(2));
        assert_eq!(meter.summary.peak, Duration::from_millis(3));
        assert_eq!(meter.summary.bytes, 400);
        meter.drawn(7, true, None);
        meter.presented(frame(270, 275, 20));
        assert!(meter.tick(at(600), false));
        meter.drawn(7, true, None);
        meter.presented(frame(600, 608, 0));
        assert_eq!(meter.frames.len(), 3);
        assert!(meter.tick(at(1300), false));
        meter.drawn(7, true, None);
        meter.presented(frame(1300, 1302, 0));
        assert_eq!(meter.summary.fps, 0);
        assert!(meter.deadline().is_none());
        meter.input(at(1400), 7, 6);
        meter.drawn(6, true, None);
        meter.presented(frame(1401, 1404, 0));
        assert_eq!((meter.burst.shown, meter.burst.accepted), (1, 1));
        assert_eq!(meter.burst.slowest, Duration::from_millis(4));
    }

    #[test]
    fn graphics_fps_skips_worker_polls_and_counts_presented_patches() {
        let mut meter = Meter::default();
        meter.view(Some(Style::Tiles));
        let start = Instant::now();
        for (i, graphics_bytes) in [200, 0, 0, 120, 0].into_iter().enumerate() {
            let started = start + Duration::from_millis(i as u64 * 10);
            meter.drawn(0, true, None);
            meter.presented(FrameStats {
                started,
                finished: started + Duration::from_millis(2),
                graphics_bytes,
            });
        }
        assert!(meter.tick(start + REFRESH * 2, false));
        assert_eq!(meter.summary.fps, 2);
        assert_eq!(meter.summary.bytes, 320);
        assert_eq!(meter.summary.mean, Duration::from_millis(2));
    }

    #[test]
    fn only_completed_island_updates_count_as_scenes() {
        let mut meter = Meter::default();
        meter.view(Some(Style::Voxel));
        let now = Instant::now();
        let later = now + Duration::from_millis(500);
        for time in [
            Some(Duration::ZERO),
            None,
            Some(Duration::ZERO),
            Some(REFRESH),
        ] {
            meter.drawn(0, true, time);
            meter.presented(FrameStats {
                started: now,
                finished: now,
                graphics_bytes: 1024,
            });
        }
        assert!(meter.tick(later, false));
        let wide = meter.compact(Theme::new(false), 140).to_string();
        assert!(wide.contains("4 fps") && wide.contains("scene 2 Hz") && wide.contains("4 KiB/s"));

        meter.drawn(0, true, Some(REFRESH * 2));
        meter.presented(FrameStats {
            started: later,
            finished: later,
            graphics_bytes: 1024,
        });
        let between = meter.compact(Theme::new(false), 140).to_string();
        assert_eq!(between, wide, "rates must use the same sample window");
        assert!(meter.tick(later + REFRESH, false));
        let next = meter.compact(Theme::new(false), 140).to_string();
        assert!(next.contains("5 fps") && next.contains("scene 3 Hz") && next.contains("5 KiB/s"));
        meter.view(Some(Style::Tiles));
        assert_eq!(meter.summary.scenes, 0);
        assert!(meter.frames.is_empty());
    }

    #[test]
    fn a_late_flush_never_gets_credit_for_newer_moves_or_unpainted_cells() {
        let mut meter = Meter::default();
        meter.view(Some(Style::Text));
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let frame = |begin, end| FrameStats {
            started: at(begin),
            finished: at(end),
            graphics_bytes: 10,
        };
        meter.input(at(0), 0, 1);
        meter.drawn(1, true, None);
        meter.input(at(3), 1, 2);
        meter.edit(at(4));
        meter.presented(frame(1, 6));
        assert_eq!((meter.burst.shown, meter.burst.accepted), (1, 1));
        assert_eq!(meter.last_edit, None);
        meter.drawn(2, false, None);
        meter.presented(frame(7, 12));
        assert_eq!((meter.burst.shown, meter.burst.accepted), (2, 2));
        assert_eq!(meter.burst.slowest, Duration::from_millis(9));
        assert_eq!(meter.last_edit, None);
        meter.drawn(2, true, None);
        meter.edit(at(16));
        meter.presented(frame(14, 19));
        assert_eq!(meter.last_edit, Some(Duration::from_millis(15)));
        meter.drawn(2, true, None);
        meter.presented(frame(20, 24));
        assert_eq!(meter.last_edit, Some(Duration::from_millis(8)));
    }

    #[test]
    fn frame_times_leave_room_for_the_label_in_a_narrow_panel() {
        for (mean, peak, expected) in [
            (400, 2_100, "0.4/2.1 ms"),
            (9_990, 18_200, "10/18 ms"),
            (16_200, 280_000, "16/280 ms"),
            (305_000, 1_500_000, "0.3/1.5 s"),
        ] {
            let summary = Summary {
                mean: Duration::from_micros(mean),
                peak: Duration::from_micros(peak),
                ..Summary::default()
            };
            assert_eq!(summary.frame_times(), expected);
            assert!("frame ".len() + expected.len() <= 16);
        }
    }

    #[test]
    fn compact_readings_keep_the_cursor_count_and_never_wrap() {
        let mut meter = Meter::default();
        meter.view(Some(Style::Text));
        let now = Instant::now();
        meter.input(now, 0, 1);
        meter.input(now, 1, 0);
        meter.drawn(0, true, None);
        meter.presented(FrameStats {
            started: now,
            finished: now + Duration::from_millis(38),
            graphics_bytes: 0,
        });
        assert_eq!((meter.burst.shown, meter.burst.accepted), (0, 2));
        let theme = Theme::new(false);
        for width in [20, 30, 42, 60, 80, 120, 170] {
            let line = meter.compact(theme, width);
            assert!(line.width() <= usize::from(width));
            assert!(line.to_string().contains("cursor 0/2"));
        }
        meter.view(None);
        assert!(meter.deadline().is_none());
    }
}

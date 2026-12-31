use crate::{
    cli::{MAX_WIDTH, MIN_WIDTH},
    export::{FIT_PIXELS, GifSettings},
    forms,
    view::{Message, row},
};
use myr::{
    Widget,
    commands::Command,
    focus::{Context, Mode, PaneId},
    form::{self, Field, Step},
    keys::{Action, Binding, CommandScope, Key},
    render::Frame,
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::{ops::RangeInclusive, time::Instant};

const DURATION: PaneId = PaneId("duration");
const RATE: PaneId = PaneId("rate");
const RESOLUTION: PaneId = PaneId("resolution");
const RESET: Action = Action::Custom("gifReset");
const SIZES: [[u32; 2]; 7] = [
    [320, 180],
    [480, 270],
    [640, 360],
    [800, 450],
    [960, 540],
    [1280, 720],
    [1920, 1080],
];

fn number(text: &str, range: RangeInclusive<u32>) -> Option<u32> {
    text.trim().parse().ok().filter(|n| range.contains(n))
}

fn rate(text: &str) -> Result<Option<u32>, &'static str> {
    if text.trim().eq_ignore_ascii_case("auto") {
        Ok(None)
    } else {
        number(text, 1..=100)
            .map(Some)
            .ok_or("Frame rate must be Auto or 1–100 fps")
    }
}

fn resolution(text: &str) -> Result<Option<[u32; 2]>, &'static str> {
    if text.trim().eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    let (w, h) = text
        .split_once(['x', 'X', '×'])
        .ok_or("Use Auto or WIDTHxHEIGHT")?;
    Ok(Some([
        number(w, MIN_WIDTH..=MAX_WIDTH).ok_or("Width must be 160–1920 px")?,
        number(h, 1..=1080).ok_or("Height must be 1–1080 px")?,
    ]))
}

fn size_label(value: Option<[u32; 2]>) -> String {
    value.map_or_else(|| "Auto".into(), |[w, h]| format!("{w}×{h}"))
}

fn step_size(text: &str, step: Step) -> Option<String> {
    let next = match (resolution(text).ok()?, step) {
        (None, Step::Next) => SIZES.first().copied(),
        (None, Step::Previous) => SIZES.last().copied(),
        (Some(size), Step::Next) => SIZES.into_iter().find(|&s| s > size),
        (Some(size), Step::Previous) => SIZES.into_iter().rev().find(|&s| s < size),
    };
    Some(size_label(next))
}

pub struct GifDialog {
    pub fields: forms::SettingsForm,
    pub canvas: [u32; 2],
    cap: u32,
}

impl GifDialog {
    pub fn new(s: GifSettings, cap: u32) -> Self {
        let duration =
            Field::new(DURATION, "Duration (s)", s.seconds.to_string()).on_adjust(|text, step| {
                let n = number(text, 1..=60)?;
                Some(
                    n.saturating_add_signed(step.delta())
                        .clamp(1, 60)
                        .to_string(),
                )
            });
        let fps = s.fps.map_or_else(|| "Auto".into(), |v| v.to_string());
        let rate = Field::new(RATE, "Frame rate (fps)", fps).on_adjust(move |text, step| {
            let n = rate(text).ok()?.unwrap_or(cap.min(15));
            Some(
                n.saturating_add_signed(step.delta())
                    .clamp(1, 100)
                    .to_string(),
            )
        });
        let size = Field::new(RESOLUTION, "Resolution (px)", size_label(s.resolution))
            .on_adjust(step_size);
        Self {
            fields: forms::SettingsForm::new(vec![duration, rate, size], "start preview"),
            canvas: [0; 2],
            cap,
        }
    }

    fn settings(&self) -> Result<GifSettings, forms::InvalidField> {
        Ok(GifSettings {
            seconds: number(self.fields.value(DURATION)?, 1..=60)
                .ok_or((DURATION, "Duration must be 1–60 seconds"))?,
            fps: rate(self.fields.value(RATE)?).map_err(|e| (RATE, e))?,
            resolution: resolution(self.fields.value(RESOLUTION)?).map_err(|e| (RESOLUTION, e))?,
        })
    }

    fn summary(&self, frame: &mut Frame, view: &View, s: GifSettings, rows: u16) {
        if rows == 0 {
            return;
        }
        let fps = s.rate(self.cap);
        let [w, h] = s.size(self.canvas, self.cap);
        let frames = s.frames(self.cap);
        let pixels = u64::from(w) * u64::from(h) * frames as u64;
        let unit = if frames == 1 { "frame" } else { "frames" };
        let summary = format!("{} s · {fps} fps · {w}×{h} · {frames} {unit}", s.seconds);
        let (budget, role) = if s.resolution.is_none() {
            ("Auto fits 16 MiB and 45 MP", Role::Muted)
        } else if pixels > FIT_PIXELS {
            ("Exact size · over the 45 MP reader limit", Role::Warning)
        } else {
            ("Exact size · 16 MiB cap off", Role::Muted)
        };
        let detail = if fps > self.cap {
            "Above live rate · some frames repeat".to_owned()
        } else if pixels < 100_000 {
            format!("{pixels} pixels")
        } else {
            format!("{:.1} MP total", pixels as f64 / 1_000_000.)
        };
        let start = view.area.height - rows;
        let theme = view.theme;
        frame.render_widget(theme.line(summary, Role::Text), row(view.area, start));
        if rows >= 2 {
            frame.render_widget(theme.line(budget, role), row(view.area, start + 1));
        }
        if rows >= 3 {
            let color = if fps > self.cap {
                Role::Warning
            } else {
                Role::Muted
            };
            frame.render_widget(theme.line(detail, color), row(view.area, start + 2));
        }
    }
}

impl Widget for GifDialog {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}

    fn context(&self, pane: PaneId) -> Option<Context> {
        self.fields.session.context(pane)
    }

    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut keys = Widget::bindings(&self.fields.session, pane);
        if self.fields.session.mode() == Mode::Normal {
            keys.push(
                Binding::new(vec![Key::char('r')], RESET, "Restore GIF defaults")
                    .pane(pane)
                    .command_scope(CommandScope::Pane),
            );
        }
        keys
    }

    fn commands(&self) -> Vec<Command> {
        self.fields.session.commands()
    }

    fn event(&mut self, event: Event, now: Instant) -> Outcome<Message> {
        if matches!(event, Event::Action(RESET, _)) {
            let defaults = GifSettings::default();
            self.fields.reset(&[
                (DURATION, &defaults.seconds.to_string()),
                (RATE, "Auto"),
                (RESOLUTION, "Auto"),
            ]);
            return Outcome::Handled;
        }
        let id = self.fields.session.focus.context().pane;
        match self
            .fields
            .event(event, now, matches!(id, RATE | RESOLUTION))
        {
            Outcome::Message(Action::Escape) => Outcome::Message(Message::Cancel),
            Outcome::Message(form::SUBMIT | Action::Save | Action::SaveClose) => {
                self.fields.submit(self.settings()).map(Message::PreviewGif)
            }
            Outcome::Ignored => Outcome::Ignored,
            _ => Outcome::Handled,
        }
    }

    fn render(&mut self, frame: &mut Frame, mut view: View) {
        // Keep the preview button still while the resolution is half-typed.
        let height = view.area.height;
        let preferred = self.fields.session.form.height();
        let rows = if height < preferred {
            u16::from(height >= 5)
        } else {
            (height - preferred).min(3)
        };
        let error = match self.settings() {
            Ok(settings) => {
                self.summary(frame, &view, settings, rows);
                None
            }
            Err(err) => self.fields.feedback(err),
        };
        view.area.height -= rows.saturating_sub(u16::from(error.is_some()));
        self.fields
            .session
            .render_with_feedback(frame, view, "", error);
    }
}

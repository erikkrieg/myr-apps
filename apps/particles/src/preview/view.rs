use super::{PATH, Phase, Preview};
use crate::{
    raster,
    view::{self, Stage, row, split},
};
use myr::{
    focus::Mode,
    render::{Frame, Rect},
    theme::{Role, Theme},
};

impl Preview {
    pub fn render(&mut self, frame: &mut Frame, stage: &mut Stage, theme: Theme, focused: bool) {
        let area = frame.area();
        if area.is_empty() {
            return;
        }
        let [w, h] = self.image.size();
        let ratio = *stage.ratio.get_or_insert_with(view::cell_ratio);
        let form_rows = if matches!(self.phase, Phase::SaveAs { .. }) {
            area.height.saturating_sub(2).min(5)
        } else {
            0
        };
        let body = Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(form_rows + 2),
        );
        let canvas = fit(body, w as f32 / h as f32 * ratio);
        if !canvas.is_empty() {
            if stage.kitty {
                frame.render_widget(&self.image, canvas);
            } else {
                raster::text_pixels(frame, canvas, [w, h], self.image.pixels(), theme.color);
            }
        }
        let [width, height] = match &self.phase {
            Phase::Preparing { size, .. } => *size,
            _ => [w, h],
        };
        let info = format!(
            "{width}×{height} · {} fps · {} s",
            self.fps,
            self.frames / self.fps
        );
        let details = theme.line(info, Role::Muted);
        let (heading, hints) = match &mut self.phase {
            Phase::Preparing { percent, size, .. } => (
                theme.line(
                    if *size == [w, h] {
                        format!("Creating GIF · {percent}%")
                    } else {
                        format!("Fitting GIF to 16 MiB · {percent}%")
                    },
                    Role::Strong,
                ),
                theme.hint_line(&[("Esc", "cancel")]),
            ),
            Phase::Playing(player) => {
                let playing = focused && !canvas.is_empty();
                player.displayed(playing);
                let status = if playing { "Playing" } else { "Paused" };
                let title = format!(
                    "{status} GIF · {}/{} · read-only",
                    player.number, self.frames
                );
                (
                    theme.line(title, Role::Strong),
                    theme.hint_line(&[("Esc", "return to simulation")]),
                )
            }
            Phase::Ready => {
                let title = if let Some(name) = &self.saved {
                    format!("Saved {name}")
                } else if self.recording.len() < 1024 * 1024 {
                    format!("GIF ready · {} KiB", self.recording.len().div_ceil(1024))
                } else {
                    format!(
                        "GIF ready · {:.1} MiB",
                        self.recording.len() as f64 / 1048576.
                    )
                };
                let hints = if area.width < 42 {
                    theme.hint_line(&[("Enter", "save"), ("Esc", "back"), ("Space", "replay")])
                } else {
                    theme.hint_line(&[("Enter", "save as"), ("Space", "replay"), ("Esc", "return")])
                };
                (theme.line(title, Role::Positive), hints)
            }
            Phase::SaveAs { form, error } => {
                let title = match error {
                    Some(message) => theme.line(message.as_str(), Role::Negative),
                    None => theme.line("Save GIF as", Role::Strong),
                };
                let width = area.width.min(80);
                let bounds = Rect::new(
                    area.x + (area.width - width) / 2,
                    body.bottom(),
                    width,
                    form_rows,
                );
                form.render(frame, bounds, focused, theme);
                let hints = match form.mode() {
                    Mode::Command => theme.hint_line(&[("Enter", "run"), ("Esc", "back")]),
                    Mode::Insert if form.focus.is_focused(PATH) => theme.hint_line(&[
                        ("Tab", "save button"),
                        ("Ctrl+U", "clear"),
                        ("Esc", "normal"),
                    ]),
                    Mode::Insert => theme.hint_line(&[
                        ("Enter", "activate"),
                        ("Tab", "next"),
                        ("Esc", "normal"),
                    ]),
                    _ if form.focus.is_focused(PATH) => {
                        theme.hint_line(&[("s", "save button"), ("i", "edit"), ("Esc", "back")])
                    }
                    _ => {
                        theme.hint_line(&[("Enter", "activate"), ("Tab", "next"), ("Esc", "back")])
                    }
                };
                (title, hints)
            }
        };
        frame.render_widget(split(heading, details, area.width), row(area, 0));
        if area.height > 1 {
            frame.render_widget(hints, row(area, area.height - 1));
        }
    }
}

fn fit(area: Rect, aspect: f32) -> Rect {
    let width = ((area.height as f32 * aspect).round() as u16)
        .max(1)
        .min(area.width);
    let height = ((area.width as f32 / aspect).round() as u16)
        .max(1)
        .min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

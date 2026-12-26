use crate::{
    cli::{MAX_WIDTH, MIN_WIDTH},
    export::{FIT_PIXELS, GifSettings},
    view::{Message, entry, inset, row},
};
use myr::{
    Widget,
    event::{KeyCode, MouseButton, MouseEventKind},
    focus::{Context, Kind, Mode, PaneId},
    input::TextInput,
    keys::{Action, Binding, CommandScope, Key},
    pane,
    render::{Frame, Rect},
    theme::Role,
    widget::{Event, Outcome, View},
};
use std::time::Instant;

const SIZES: [[u32; 2]; 7] = [
    [320, 180],
    [480, 270],
    [640, 360],
    [800, 450],
    [960, 540],
    [1280, 720],
    [1920, 1080],
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Field {
    #[default]
    Duration,
    Rate,
    Resolution,
}

impl Field {
    const ALL: [Self; 3] = [Self::Duration, Self::Rate, Self::Resolution];

    fn label(self) -> &'static str {
        match self {
            Self::Duration => "Duration",
            Self::Rate => "Frame rate",
            Self::Resolution => "Resolution",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Duration => "1–60 seconds",
            Self::Rate => "Auto or 1–100 fps",
            Self::Resolution => "Auto or WIDTHxHEIGHT",
        }
    }
}

#[derive(Default)]
pub struct GifDialog {
    pub canvas: [u32; 2],
    pub cap: u32,
    draft: GifSettings,
    selected: Field,
    input: Option<TextInput>,
    error: Option<&'static str>,
    rows: [Rect; 3],
    arrows: Rect,
    accept: Rect,
    cancel: Rect,
}

impl GifDialog {
    pub fn open(&mut self, draft: GifSettings) {
        *self = Self {
            draft,
            ..Self::default()
        };
    }

    fn select(&mut self, delta: isize) {
        let index = (self.selected as usize)
            .saturating_add_signed(delta)
            .min(Field::ALL.len() - 1);
        self.selected = Field::ALL[index];
    }

    fn adjust(&mut self, forward: bool) {
        let step = |value: u32, max| {
            value
                .saturating_add_signed(if forward { 1 } else { -1 })
                .clamp(1, max)
        };
        match self.selected {
            Field::Duration => self.draft.seconds = step(self.draft.seconds, 60),
            Field::Rate => self.draft.fps = Some(step(self.draft.rate(self.cap), 100)),
            Field::Resolution => {
                self.draft.resolution = match self.draft.resolution {
                    None if forward => SIZES.first().copied(),
                    None => SIZES.last().copied(),
                    Some(size) if forward => SIZES.into_iter().find(|&s| s > size),
                    Some(size) => SIZES.into_iter().rev().find(|&s| s < size),
                };
            }
        }
    }

    fn set_value(&mut self, text: &str) -> Result<(), &'static str> {
        let number = |s: &str, min, max| {
            s.trim()
                .parse::<u32>()
                .ok()
                .filter(|n| (min..=max).contains(n))
        };
        let invalid = self.selected.hint();
        let auto = text.eq_ignore_ascii_case("auto");
        match self.selected {
            Field::Duration => self.draft.seconds = number(text, 1, 60).ok_or(invalid)?,
            Field::Rate if auto => self.draft.fps = None,
            Field::Rate => self.draft.fps = Some(number(text, 1, 100).ok_or(invalid)?),
            Field::Resolution if auto => self.draft.resolution = None,
            Field::Resolution => {
                let (w, h) = text.split_once(['x', 'X', '×']).ok_or(invalid)?;
                self.draft.resolution = Some([
                    number(w, MIN_WIDTH, MAX_WIDTH).ok_or("Width must be 160–1920 px")?,
                    number(h, 1, 1080).ok_or("Height must be 1–1080 px")?,
                ]);
            }
        }
        Ok(())
    }

    fn confirm(&mut self) -> Outcome<Message> {
        let Some(input) = self.input.take() else {
            return Outcome::Message(Message::PreviewGif(self.draft));
        };
        self.error = None;
        if let Err(error) = self.set_value(input.value().trim()) {
            self.error = Some(error);
            self.input = Some(input);
        }
        Outcome::Handled
    }

    fn back(&mut self) -> Outcome<Message> {
        self.error = None;
        if self.input.take().is_some() {
            Outcome::Handled
        } else {
            Outcome::Message(Message::Cancel)
        }
    }

    fn click(&mut self, col: u16, row: u16) -> Outcome<Message> {
        let pos = (col, row).into();
        if self.accept.contains(pos) {
            return self.confirm();
        }
        if self.cancel.contains(pos) {
            return self.back();
        }
        if self.input.is_none() {
            if self.arrows.contains(pos) && (col == self.arrows.x || col + 1 == self.arrows.right())
            {
                self.adjust(col != self.arrows.x);
                return Outcome::Handled;
            }
            for field in Field::ALL {
                if self.rows[field as usize].contains(pos) {
                    self.selected = field;
                    self.input = Some(TextInput::default());
                    break;
                }
            }
        }
        Outcome::Handled
    }
}

impl Widget for GifDialog {
    type Settings = ();
    type Message = Message;
    fn configure(&mut self, _: &()) {}

    fn context(&self, pane: PaneId) -> Option<Context> {
        self.input.as_ref().map(|_| Context {
            pane,
            kind: Kind::Input,
            mode: Mode::Insert,
        })
    }

    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        if self.input.is_some() {
            return Vec::new();
        }
        let mut keys = Vec::new();
        crate::view::field_keys(
            pane,
            &mut keys,
            Some("Type or paste a value"),
            "Preview this GIF",
            "Discard changes",
        );
        keys.push(
            Binding::new(
                vec![Key::char('r')],
                Action::Custom("gifReset"),
                "Restore GIF defaults",
            )
            .pane(pane)
            .command_scope(CommandScope::Pane),
        );
        keys
    }

    fn event(&mut self, event: Event, _: Instant) -> Outcome<Message> {
        match event {
            Event::Action(Action::Accept, _) => return self.confirm(),
            Event::Action(Action::Escape, _) => return self.back(),
            Event::Action(Action::Insert, _) => self.input = Some(TextInput::default()),
            Event::Key(key)
                if self.input.is_some()
                    || matches!(key.code, KeyCode::Char('0'..='9'))
                    || (self.selected != Field::Duration
                        && matches!(key.code, KeyCode::Char('a' | 'A'))) =>
            {
                self.error = None;
                self.input.get_or_insert_default().edit(key);
            }
            Event::Paste(text) => {
                let text = text.trim();
                let input = self.input.get_or_insert_default();
                if text.chars().any(char::is_control) {
                    self.error = Some(self.selected.hint());
                } else {
                    self.error = None;
                    input.insert(text);
                }
            }
            Event::Action(Action::Down, _) => self.select(1),
            Event::Action(Action::Up, _) => self.select(-1),
            Event::Action(action @ (Action::Left | Action::Right), _) => {
                self.adjust(action == Action::Right)
            }
            Event::Action(Action::Custom("gifReset"), _) => self.draft = GifSettings::default(),
            Event::Mouse(m) => match m.kind {
                MouseEventKind::Down(MouseButton::Left) => return self.click(m.column, m.row),
                MouseEventKind::ScrollUp if self.input.is_none() => self.select(-1),
                MouseEventKind::ScrollDown if self.input.is_none() => self.select(1),
                _ => return Outcome::Ignored,
            },
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }

    fn render(&mut self, frame: &mut Frame, view: View) {
        let t = view.theme;
        let area = inset(view.area);
        let s = self.draft;
        let fps = s.rate(self.cap);
        let [width, height] = s.size(self.canvas, self.cap);
        let frames = s.frames(self.cap);
        let pixels = width as u64 * height as u64 * frames as u64;
        let offset = u16::from(area.height >= 10);
        let editing = self.input.is_some();
        let only_selected = area.height < 3 || (editing && area.height < 5);
        self.arrows = Rect::default();
        self.rows = [Rect::default(); 3];
        self.accept = Rect::default();
        self.cancel = Rect::default();
        for (i, field) in Field::ALL.into_iter().enumerate() {
            if only_selected && field != self.selected {
                continue;
            }
            let line = row(area, if only_selected { 0 } else { i as u16 + offset });
            if line.is_empty() {
                continue;
            }
            self.rows[i] = line;
            let label = match field {
                Field::Resolution if area.width < 27 => "Size",
                Field::Rate if area.width < 27 => "Rate",
                _ => field.label(),
            };
            let active = field == self.selected && view.focused;
            if field == self.selected
                && let Some(input) = &self.input
            {
                let label = t.line(format!("{label} › "), Role::Accent);
                let n = (label.width() as u16).min(line.width);
                frame.render_widget(label, line);
                let area = Rect::new(line.x + n, line.y, line.width - n, 1);
                pane::input(frame, area, input, active, t);
                continue;
            }
            let auto = match field {
                Field::Duration => false,
                Field::Rate => s.fps.is_none(),
                Field::Resolution => s.resolution.is_none(),
            };
            let mut value = match field {
                Field::Duration => format!("{} s", s.seconds),
                Field::Rate => format!("{fps} fps"),
                Field::Resolution => format!("{width}×{height}"),
            };
            if auto {
                value.insert_str(0, if line.width < 27 { "Auto " } else { "Auto · " });
            }
            let w = value.chars().count() + 4;
            if active && label.len() + w < usize::from(area.width) {
                value = format!("‹ {value} ›");
                self.arrows = Rect::new(line.right() - w as u16, line.y, w as u16, 1);
            }
            entry(
                frame,
                t,
                line,
                label,
                &value,
                if active { Role::Accent } else { Role::Accent2 },
                active,
            );
        }

        let rows = if only_selected { 1 } else { offset + 3 };
        if area.height <= rows {
            return;
        }
        let unit = if frames == 1 { "frame" } else { "frames" };
        let summary = if pixels < 100_000 {
            format!("{frames} {unit} · {pixels} pixels")
        } else {
            format!(
                "{frames} {unit} · {:.1} MP total",
                pixels as f64 / 1_000_000.
            )
        };
        let detail = if s.resolution.is_none() {
            t.line("Auto fits 16 MiB and 45 MP", Role::Muted)
        } else if pixels > FIT_PIXELS {
            t.line("Exact size · over the 45 MP reader limit", Role::Warning)
        } else {
            t.line("Exact size · 16 MiB cap off", Role::Muted)
        };
        let info_y = rows + u16::from(area.height >= 8);
        if area.height > info_y + 2 {
            frame.render_widget(t.line(summary, Role::Text), row(area, info_y));
        }
        if area.height > info_y + 3 {
            frame.render_widget(detail, row(area, info_y + 1));
        }
        if area.height >= rows + 2 {
            let hint = match self.error {
                Some(error) => t.line(format!("Invalid · {error}"), Role::Negative),
                None if fps > self.cap && !editing => {
                    t.line("Above live rate · some frames repeat", Role::Warning)
                }
                None => t.line(self.selected.hint(), Role::Muted),
            };
            frame.render_widget(hint, row(area, area.height.saturating_sub(2)));
        }
        let buttons = row(area, area.height.saturating_sub(1));
        let primary = if editing {
            "[ Enter set ]"
        } else {
            "[ Enter preview ]"
        };
        let secondary = "[ Esc cancel ]";
        self.accept =
            Rect::new(buttons.x, buttons.y, primary.len() as u16, 1).intersection(buttons);
        frame.render_widget(t.line(primary, Role::Strong), self.accept);
        if usize::from(buttons.width) > primary.len() + secondary.len() {
            self.cancel = Rect::new(
                buttons.right() - secondary.len() as u16,
                buttons.y,
                secondary.len() as u16,
                1,
            );
            frame.render_widget(t.line(secondary, Role::Text), self.cancel);
        }
    }
}

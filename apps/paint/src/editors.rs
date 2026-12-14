use myr::{
    Widget,
    button::Button,
    crossterm::event::{MouseButton, MouseEventKind},
    focus::{Context, Mode, PaneId},
    form::{Field, Form, FormSession, FormSettings, SelectInput, SelectOption, SubmissionMode},
    keys::{Action, Binding},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        style::{Color, Style},
        widgets::{Paragraph, Wrap},
    },
    theme::Role,
    widget::{Event, Outcome, View},
};
use myr_paint::{
    Brush, Rgb, Shape,
    color::{self, Hsv},
};
use std::time::Instant;

fn foreground(rgb: Rgb) -> Color {
    let linear = rgb.map(|value| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    let luminance = linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722;
    if luminance > 0.179 {
        Color::Black
    } else {
        Color::White
    }
}

pub const SIZE: PaneId = PaneId("size");
pub const SHAPE: PaneId = PaneId("shape");
pub const WIDTH: PaneId = PaneId("width");
pub const HEIGHT: PaneId = PaneId("height");
pub const COLOR: PaneId = PaneId("color");
const APPLY: PaneId = PaneId("apply");

pub struct Editor {
    pub session: FormSession,
    pub error: Option<String>,
    hint: &'static str,
}
impl Editor {
    pub fn new(fields: Vec<Field>, button: &str, hint: &'static str) -> Self {
        let form = Form::new(fields)
            .unwrap()
            .with_submit(Button::new(APPLY, button, 's').unwrap())
            .unwrap();
        Self {
            session: FormSession::new(form, APPLY, 's')
                .unwrap()
                .with_host_commands(),
            error: None,
            hint,
        }
    }
    pub fn brush(brush: Brush) -> Self {
        Self::new(
            vec![
                Field::new(SIZE, "size (1–64 cells)", brush.size().to_string()),
                Field::select(
                    SHAPE,
                    "shape",
                    SelectInput::new(
                        vec![
                            SelectOption::new("square", "Square"),
                            SelectOption::new("circle", "Circle"),
                        ],
                        if brush.shape() == Shape::Square {
                            "square"
                        } else {
                            "circle"
                        },
                    )
                    .unwrap(),
                ),
            ],
            "set brush",
            "s apply · :w / :wq · Esc cancel",
        )
    }
    pub fn resize(width: usize, height: usize) -> Self {
        Self::new(
            vec![
                Field::new(WIDTH, "width (1–512 cells)", width.to_string()),
                Field::new(HEIGHT, "height (1–512 cells)", height.to_string()),
            ],
            "resize canvas",
            "Keeps upper-left pixels. Cropping is undoable.",
        )
    }
    pub fn brush_value(&self) -> Result<Brush, String> {
        let size = self.number(SIZE)?;
        let shape = if self.value(SHAPE) == "circle" {
            Shape::Circle
        } else {
            Shape::Square
        };
        Brush::new(size, shape).map_err(str::to_string)
    }
    pub fn prepare_submission(&mut self) -> bool {
        self.error = self
            .session
            .prepare_submission(SubmissionMode::All)
            .err()
            .map(|error| error.to_string());
        self.error.is_none()
    }
    pub fn number(&self, id: PaneId) -> Result<usize, String> {
        self.value(id)
            .trim()
            .parse()
            .map_err(|_| format!("{} must be a whole number", id.0))
    }
    pub fn value(&self, id: PaneId) -> &str {
        self.session.form.value(id).unwrap_or("")
    }
    pub fn set(&mut self, id: PaneId, value: impl Into<String>) {
        self.session.form.input_mut(id).unwrap().set(value);
    }
}
impl Widget for Editor {
    type Settings = FormSettings;
    type Message = Action;
    fn configure(&mut self, settings: &FormSettings) {
        self.session.configure(settings);
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.session.take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<Action> {
        self.error = None;
        self.session.editor_finished(result)
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.session.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        Widget::bindings(&self.session, pane)
    }
    fn commands(&self) -> Vec<myr::commands::Command> {
        self.session.commands()
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let mut body = view.area;
        body.height = body.height.saturating_sub(3);
        let bottom = Rect::new(
            view.area.x,
            body.bottom(),
            view.area.width,
            view.area.height - body.height,
        );
        let (text, role) = self
            .error
            .as_deref()
            .map_or((self.hint, Role::Muted), |e| (e, Role::Negative));
        frame.render_widget(
            Paragraph::new(view.theme.line(text, role)).wrap(Wrap { trim: false }),
            bottom,
        );
        Widget::render(&mut self.session, frame, View { area: body, ..view });
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Action> {
        self.session.event(event, now)
    }
}
#[derive(Clone, Copy)]
enum Drag {
    Hue,
    Field,
}
pub struct ColorEditor {
    pub editor: Editor,
    pub hsv: Hsv,
    pub hue_area: Rect,
    pub field_area: Rect,
    drag: Option<Drag>,
}
impl ColorEditor {
    pub fn new(rgb: Rgb) -> Self {
        Self {
            editor: Editor::new(
                vec![Field::new(COLOR, "hex or rgb", color::hex(rgb))],
                "save color",
                "#RRGGBB · #RGB · rgb(0, 128, 255)",
            ),
            hsv: Hsv::from_rgb(rgb),
            hue_area: Rect::default(),
            field_area: Rect::default(),
            drag: None,
        }
    }
    pub fn value(&self) -> Result<Rgb, String> {
        color::parse(self.editor.value(COLOR)).map_err(str::to_string)
    }
    fn choose(&mut self, pos: Position, kind: Drag) {
        let fraction = |v: u16, start: u16, length: u16| {
            f64::from(v.saturating_sub(start).min(length.saturating_sub(1)))
                / f64::from(length.saturating_sub(1).max(1))
        };
        match kind {
            Drag::Hue => {
                self.hsv.hue = fraction(pos.x, self.hue_area.x, self.hue_area.width) * 359.0
            }
            Drag::Field => {
                self.hsv.saturation = fraction(pos.x, self.field_area.x, self.field_area.width);
                self.hsv.value = 1.0 - fraction(pos.y, self.field_area.y, self.field_area.height);
            }
        }
        self.editor.set(COLOR, color::hex(self.hsv.rgb()));
        self.editor.error = None;
    }
}
impl Widget for ColorEditor {
    type Settings = FormSettings;
    type Message = Action;
    fn configure(&mut self, settings: &FormSettings) {
        self.editor.configure(settings);
    }
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.editor.take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<Action> {
        let outcome = self.editor.editor_finished(result);
        match self.value() {
            Ok(rgb) => {
                self.hsv = Hsv::from_rgb(rgb);
                self.editor.error = None;
            }
            Err(error) => self.editor.error = Some(error),
        }
        outcome
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.editor.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.editor.bindings(pane)
    }
    fn commands(&self) -> Vec<myr::commands::Command> {
        self.editor.commands()
    }
    fn captures_pointer(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Action> {
        match &event {
            Event::PointerCancelled(_) => {
                self.drag = None;
                return Outcome::Handled;
            }
            Event::Mouse(mouse) => {
                let pos = Position::new(mouse.column, mouse.row);
                match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        self.drag = if self.hue_area.contains(pos) {
                            Some(Drag::Hue)
                        } else if self.field_area.contains(pos) {
                            Some(Drag::Field)
                        } else {
                            None
                        };
                        if let Some(kind) = self.drag {
                            self.editor
                                .session
                                .form
                                .cancel_edit(self.editor.session.focus.context().pane);
                            self.editor.session.focus.set_mode(Mode::Normal);
                            self.choose(pos, kind);
                            return Outcome::Handled;
                        }
                    }
                    MouseEventKind::Drag(MouseButton::Left)
                    | MouseEventKind::Up(MouseButton::Left) => {
                        if let Some(kind) = self.drag {
                            self.choose(pos, kind);
                        }
                        if matches!(mouse.kind, MouseEventKind::Up(_)) {
                            self.drag = None;
                        }
                        return Outcome::Handled;
                    }
                    _ => (),
                }
            }
            _ => (),
        }
        let before = self.editor.value(COLOR).to_string();
        let result = self.editor.event(event, now);
        if before != self.editor.value(COLOR) {
            match self.value() {
                Ok(rgb) => {
                    self.hsv = Hsv::from_rgb(rgb);
                    self.editor.error = None;
                }
                Err(e) => self.editor.error = Some(e),
            }
        }
        result
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let area = view.area;
        self.field_area = Rect::default();
        self.hue_area = Rect::default();
        if area.height < 15 || area.width < 18 {
            self.editor.render(frame, view);
            return;
        }
        let (picker, form) = if area.width >= 64 {
            let width = area.width * 3 / 5;
            (
                Rect::new(area.x, area.y, width, area.height),
                Rect::new(
                    area.x + width + 2,
                    area.y,
                    area.width - width - 2,
                    area.height,
                ),
            )
        } else {
            let height = area.height.saturating_sub(8);
            (
                Rect::new(area.x, area.y, area.width, height),
                Rect::new(area.x, area.y + height, area.width, area.height - height),
            )
        };
        self.field_area = Rect::new(
            picker.x,
            picker.y + 1,
            picker.width,
            picker.height.saturating_sub(6),
        );
        self.hue_area = Rect::new(picker.x, self.field_area.bottom() + 2, picker.width, 1);
        frame.render_widget(
            Paragraph::new(view.theme.line("saturation → / brightness ↑", Role::Muted)),
            Rect::new(picker.x, picker.y, picker.width, 1),
        );
        for y in 0..self.field_area.height {
            for x in 0..self.field_area.width {
                let s = f64::from(x) / f64::from(self.field_area.width.saturating_sub(1).max(1));
                let v =
                    1.0 - f64::from(y) / f64::from(self.field_area.height.saturating_sub(1).max(1));
                let rgb = Hsv {
                    hue: self.hsv.hue,
                    saturation: s,
                    value: v,
                }
                .rgb();
                let marker = x
                    == (self.hsv.saturation * f64::from(self.field_area.width.saturating_sub(1)))
                        .round() as u16
                    && y == ((1.0 - self.hsv.value)
                        * f64::from(self.field_area.height.saturating_sub(1)))
                    .round() as u16;
                let style = Style::default()
                    .bg(Color::Rgb(rgb[0], rgb[1], rgb[2]))
                    .fg(foreground(rgb));
                frame.render_widget(
                    Paragraph::new(if marker { "+" } else { " " }).style(style),
                    Rect::new(self.field_area.x + x, self.field_area.y + y, 1, 1),
                );
            }
        }
        frame.render_widget(
            Paragraph::new(view.theme.line("hue", Role::Muted)),
            Rect::new(picker.x, self.hue_area.y - 1, picker.width, 1),
        );
        for x in 0..self.hue_area.width {
            let rgb = Hsv {
                hue: f64::from(x) / f64::from(self.hue_area.width.saturating_sub(1).max(1)) * 359.,
                saturation: 1.,
                value: 1.,
            }
            .rgb();
            let marker = x
                == (self.hsv.hue / 359. * f64::from(self.hue_area.width.saturating_sub(1))).round()
                    as u16;
            frame.render_widget(
                Paragraph::new(if marker { "│" } else { " " }).style(
                    Style::default()
                        .bg(Color::Rgb(rgb[0], rgb[1], rgb[2]))
                        .fg(foreground(rgb)),
                ),
                Rect::new(self.hue_area.x + x, self.hue_area.y, 1, 1),
            );
        }
        let [r, g, b] = self.hsv.rgb();
        frame.render_widget(
            Paragraph::new(format!("  {}  rgb({r}, {g}, {b})", color::hex([r, g, b]))).style(
                Style::default()
                    .bg(Color::Rgb(r, g, b))
                    .fg(foreground([r, g, b])),
            ),
            Rect::new(picker.x, self.hue_area.bottom() + 1, picker.width, 1),
        );
        self.editor.render(frame, View { area: form, ..view });
    }
}

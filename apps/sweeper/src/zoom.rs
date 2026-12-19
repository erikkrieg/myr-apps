use crate::grid::{CellPixels, Grid, Scale};
use myr::{
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    ratatui::{
        Frame,
        layout::{Position, Rect},
        style::Modifier,
        text::Span,
    },
    scroll::wheel_delta,
    theme::Role,
    widget::View,
};

#[derive(Default)]
pub struct ZoomBar {
    pane: Rect,
    slider: Rect,
    track: Rect,
    fit: Rect,
    dragging: bool,
}

impl ZoomBar {
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        view: View,
        grid: Grid,
        scale: Scale,
        pixels: CellPixels,
    ) -> Rect {
        self.pane = view.area;
        let theme = view.theme;
        let width = self.pane.width;
        let length = match width {
            88.. if pixels.limit() > 18 => 25,
            72.. => 19,
            56.. => 13,
            42.. => 7,
            _ => 0,
        };
        let mut title = Rect::new(self.pane.x, self.pane.y, width, 1);
        self.fit = Rect::default();
        self.track = Rect::default();
        self.slider = Rect::default();
        if length == 0 {
            self.cancel();
        }
        if width < 18 {
            return title;
        }
        self.fit = Rect::new(self.pane.right() - 3, self.pane.y, 3, 1);
        let fit = if scale == Scale::Fit {
            Span::styled(
                "Fit",
                theme
                    .style(Role::Accent)
                    .add_modifier(Modifier::UNDERLINED | Modifier::BOLD),
            )
        } else {
            theme.span("Fit", Role::Strong)
        };
        frame.render_widget(fit, self.fit);
        title.width -= 4;
        if length == 0 {
            return title;
        }

        let gap = u16::from(length > 7);
        let end = self.fit.x - gap - 2;
        let start = end - 2 * gap - length - 1;
        title.width = start - title.x - 1;
        self.slider = Rect::new(start, self.pane.y, end - start + 1, 1);
        self.track = Rect::new(start + gap + 1, self.pane.y, length, 1);
        let level = scale.level(grid, pixels);
        let limit = pixels.limit();
        let thumb = (level as u16 * (length - 1) + limit as u16 / 2) / limit.max(1) as u16;
        let control = |enabled| if enabled { Role::Strong } else { Role::Muted };
        let slot = |x| Rect::new(x, self.pane.y, 1, 1);
        frame.render_widget(theme.span("−", control(level > 0)), slot(start));
        frame.render_widget(theme.span("+", control(level < limit)), slot(end));
        for i in 0..length {
            let segment = match i.cmp(&thumb) {
                std::cmp::Ordering::Less => theme.span("━", Role::Accent),
                std::cmp::Ordering::Equal => theme.span("●", Role::Strong),
                std::cmp::Ordering::Greater => theme.span("─", Role::Muted),
            };
            frame.render_widget(segment, slot(self.track.x + i));
        }
        title
    }

    pub fn cancel(&mut self) {
        self.dragging = false;
    }

    fn set_slider(&self, x: u16, scale: &mut Scale, pixels: CellPixels) {
        let span = usize::from(self.track.width - 1);
        let offset = usize::from(x.saturating_sub(self.track.x)).min(span);
        *scale = Scale::at((offset * pixels.limit() + span / 2) / span, pixels);
    }

    pub fn mouse(
        &mut self,
        mouse: MouseEvent,
        scale: &mut Scale,
        grid: Grid,
        pixels: CellPixels,
    ) -> bool {
        let pos = Position::new(mouse.column, mouse.row);
        if self.pane.contains(pos)
            && let Some(delta) = wheel_delta(mouse)
        {
            scale.nudge(if delta < 0 { 1 } else { -1 }, grid, pixels);
            return true;
        }
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.fit.contains(pos) {
                    *scale = Scale::Fit;
                } else if self.track.contains(pos) {
                    self.dragging = true;
                    self.set_slider(pos.x, scale, pixels);
                } else if self.slider.contains(pos) {
                    scale.nudge(if pos.x < self.track.x { -1 } else { 1 }, grid, pixels);
                } else {
                    return false;
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.dragging => {
                self.set_slider(pos.x, scale, pixels);
            }
            MouseEventKind::Up(MouseButton::Left) if self.dragging => self.cancel(),
            _ => return false,
        }
        true
    }
}

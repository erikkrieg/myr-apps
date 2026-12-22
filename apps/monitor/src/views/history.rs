use super::{line, speed};
use myr::{
    chart::{Axis, Chart, Dataset, GraphType, Marker},
    render::{Buffer, Drawable, Frame, Rect},
    theme::{Palette, Role, Theme, ThemeColor},
};

#[cfg(feature = "kitty")]
mod pixels;

#[derive(Default)]
pub(super) struct Histories {
    #[cfg(feature = "kitty")]
    images: [pixels::Cache; 4],
}

#[derive(Clone, Copy)]
pub(super) enum Series {
    Cpu,
    Memory,
    Down,
    Up,
}

impl Series {
    fn colors(self, palette: Palette) -> [ThemeColor; 2] {
        match self {
            Self::Cpu => [palette.accent; 2],
            Self::Memory => [palette.accent2; 2],
            Self::Down => [palette.accent, palette.warning],
            Self::Up => [palette.accent2, palette.positive],
        }
    }
}

#[derive(Clone, Copy)]
struct Trace<'a> {
    series: Series,
    samples: &'a [(f64, f64)],
    bounds: [f64; 2],
    ceiling: f64,
    theme: Theme,
}

impl Histories {
    pub(super) fn percent(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        series: Series,
        samples: &[(f64, f64)],
        (now, seconds): (f64, f64),
        theme: Theme,
    ) {
        if area.width < 12 || area.height < 3 {
            return;
        }
        let plot = percent_axes(frame.buffer_mut(), area, seconds, theme);
        self.draw(
            frame,
            plot,
            Trace {
                series,
                samples,
                bounds: [now - seconds, now],
                ceiling: 100.0,
                theme,
            },
        );
    }

    pub(super) fn network(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        [down, up]: [&[(f64, f64)]; 2],
        (now, seconds): (f64, f64),
        ceiling: f64,
        theme: Theme,
    ) {
        if area.width < 12 || area.height < 5 {
            return;
        }
        let height = (area.height - 1) / 2;
        let lanes = [
            ("Down", down, Series::Down, Role::Accent),
            ("Up", up, Series::Up, Role::Accent2),
        ];
        for (index, (label, samples, series, role)) in lanes.into_iter().enumerate() {
            let y = area.y + index as u16 * height;
            line(frame, Rect::new(area.x, y, 4, 1), theme.line(label, role));
            let plot = Rect::new(area.x + 5, y, area.width - 5, height);
            self.draw(
                frame,
                plot,
                Trace {
                    series,
                    samples,
                    bounds: [now - seconds, now],
                    ceiling: ceiling.max(1.0),
                    theme,
                },
            );
        }
        line(
            frame,
            Rect::new(area.x, area.bottom() - 1, area.width, 1),
            theme.line(
                format!("−{seconds:.0}s → now · {}", speed(Some(ceiling))),
                Role::Muted,
            ),
        );
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect, trace: Trace<'_>) {
        #[cfg(feature = "kitty")]
        let trace = myr::graphics::Graphic::new(trace)
            .image(|| self.images[trace.series as usize].image(trace, area.as_size()));
        frame.render_widget(trace, area);
    }
}

// Keep axes in terminal cells so the same labels frame both renderings.
fn percent_axes(buffer: &mut Buffer, area: Rect, seconds: f64, theme: Theme) -> Rect {
    let plot = Rect::new(area.x + 5, area.y, area.width - 5, area.height - 2);
    let axis = theme.style(Role::Muted);
    buffer.set_string(area.x, area.y, "100%", axis);
    buffer.set_string(area.x, plot.bottom() - 1, "0", axis);
    for y in plot.top()..plot.bottom() {
        buffer[(plot.x - 1, y)].set_symbol("│").set_style(axis);
    }
    buffer.set_string(
        plot.x - 1,
        plot.bottom(),
        format!("└{}", "─".repeat(plot.width.into())),
        axis,
    );
    let start = format!("−{seconds:.0}s");
    buffer.set_string(area.x, area.bottom() - 1, format!("{start:>5}"), axis);
    buffer.set_string(area.right() - 3, area.bottom() - 1, "now", axis);
    plot
}

impl Drawable for Trace<'_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        let [low, high] = self.series.colors(self.theme.palette());
        let ramp = self.theme.gradient(low, high);
        let dataset = Dataset::default()
            .data(self.samples)
            .graph_type(GraphType::Line)
            .marker(Marker::Braille)
            .style(self.theme.base_style().fg(ramp.at(0.0)));
        Chart::new(vec![dataset])
            .style(self.theme.base_style())
            .x_axis(Axis::default().bounds(self.bounds))
            .y_axis(Axis::default().bounds([0.0, self.ceiling]))
            .render(area, buffer);
        if low != high {
            for y in area.top()..area.bottom() {
                let color = ramp.step(usize::from(area.bottom() - 1 - y), usize::from(area.height));
                for x in area.left()..area.right() {
                    let cell = &mut buffer[(x, y)];
                    if cell
                        .symbol()
                        .chars()
                        .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
                    {
                        cell.set_fg(color);
                    }
                }
            }
        }
    }
}

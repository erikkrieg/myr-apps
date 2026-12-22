use super::{bytes, line, speed};
use crate::metrics::RateHistory;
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
    images: [pixels::Cache; 6],
}

#[derive(Clone, Copy)]
pub(super) enum Series {
    Cpu,
    Memory,
    Down,
    Up,
    ProcessCpu,
    Resident,
}

impl Series {
    fn colors(self, palette: Palette) -> [ThemeColor; 2] {
        match self {
            Self::Cpu | Self::ProcessCpu => [palette.accent; 2],
            Self::Memory | Self::Resident => [palette.accent2; 2],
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
    pub(super) fn level(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        series: Series,
        samples: &[(f64, f64)],
        (now, seconds): (f64, f64),
        theme: Theme,
    ) {
        let peak = || samples.iter().map(|p| p.1).fold(0.0_f64, f64::max);
        let ceiling = match series {
            Series::Resident => (peak() * 1.1).max(1.0),
            Series::ProcessCpu => {
                let value = peak();
                let step = if value <= 10.0 {
                    1.0
                } else if value <= 100.0 {
                    10.0
                } else {
                    100.0
                };
                (value / step).ceil().max(1.0) * step
            }
            _ => 100.0,
        };
        let label = if matches!(series, Series::Resident) {
            bytes(ceiling)
        } else {
            format!("{ceiling:.0}%")
        };
        if usize::from(area.width) < label.len().max(4) + 8 || area.height < 3 {
            return;
        }
        let plot = axes(frame.buffer_mut(), area, seconds, &label, theme);
        self.draw(
            frame,
            plot,
            Trace {
                series,
                samples,
                bounds: [now - seconds, now],
                ceiling,
                theme,
            },
        );
    }

    pub(super) fn throughput(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        labels: [&str; 2],
        points: &RateHistory,
        time: (f64, f64),
        theme: Theme,
    ) {
        let down: Vec<_> = points.iter().map(|p| (p.0, p.1)).collect();
        let up: Vec<_> = points.iter().map(|p| (p.0, p.2)).collect();
        let ceiling = points
            .iter()
            .map(|p| p.1.max(p.2))
            .fold(1024.0_f64, f64::max)
            * 1.1;
        self.rates(
            frame,
            area,
            [(labels[0], &down), (labels[1], &up)],
            time,
            ceiling,
            theme,
        );
    }

    pub(super) fn rates(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        [(first, down), (second, up)]: [(&str, &[(f64, f64)]); 2],
        (now, seconds): (f64, f64),
        ceiling: f64,
        theme: Theme,
    ) {
        if area.width < 12 || area.height < 5 {
            return;
        }
        let height = (area.height - 1) / 2;
        let lanes = [
            (first, down, Series::Down, Role::Accent),
            (second, up, Series::Up, Role::Accent2),
        ];
        let margin = first.len().max(second.len()) as u16 + 1;
        for (index, (label, samples, series, role)) in lanes.into_iter().enumerate() {
            let y = area.y + index as u16 * height;
            line(
                frame,
                Rect::new(area.x, y, margin - 1, 1),
                theme.line(label.to_owned(), role),
            );
            let plot = Rect::new(area.x + margin, y, area.width - margin, height);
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
fn axes(buffer: &mut Buffer, area: Rect, seconds: f64, label: &str, theme: Theme) -> Rect {
    let margin = label.len().max(4) as u16 + 1;
    let plot = Rect::new(
        area.x + margin,
        area.y,
        area.width - margin,
        area.height - 2,
    );
    let axis = theme.style(Role::Muted);
    buffer.set_string(area.x, area.y, label, axis);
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

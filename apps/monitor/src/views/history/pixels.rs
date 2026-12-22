use super::Trace;
use myr::{
    graphics::{Canvas, Image, Rgb},
    render::Size,
    terminal,
    theme::BuiltinTheme,
};

#[derive(Default)]
pub(super) struct Cache(Option<Cached>);

struct Cached {
    plot: Plot,
    samples: Vec<(f64, f64)>,
    image: Image,
}

impl Cache {
    pub(super) fn image(&mut self, trace: Trace<'_>, cells: Size) -> Option<Image> {
        let plot = Plot::new(trace, cells)?;
        if let Some(cached) = &self.0
            && cached.plot == plot
            && cached.samples == trace.samples
        {
            return Some(cached.image.clone());
        }
        let image = plot.paint(trace.samples)?;
        self.0 = Some(Cached {
            plot,
            samples: trace.samples.to_vec(),
            image: image.clone(),
        });
        Some(image)
    }
}

#[derive(PartialEq)]
struct Plot {
    size: [u32; 2],
    stroke: f32,
    bounds: [f64; 2],
    ceiling: f64,
    background: Rgb,
    low: Rgb,
    high: Rgb,
}

impl Plot {
    fn new(trace: Trace<'_>, cells: Size) -> Option<Self> {
        let [cw, ch] = match terminal::window_size() {
            Ok(s) if s.width > 0 && s.height > 0 && s.columns > 0 && s.rows > 0 => [
                f32::from(s.width) / f32::from(s.columns),
                f32::from(s.height) / f32::from(s.rows),
            ],
            _ => [12.0, 24.0],
        };
        // Bound each live image even in very tall single-pane layouts.
        let width = (cw * f32::from(cells.width)).round().clamp(16.0, 2048.0) as u32;
        let height = (ch * f32::from(cells.height)).round().clamp(12.0, 512.0) as u32;
        let palette = trace.theme.palette();
        let [low, high] = trace.series.colors(palette);
        // Terminal-owned ANSI slots have no known RGB values.
        let fallback = BuiltinTheme::Lavender.palette();
        let [base, tip] = trace.series.colors(fallback);
        Some(Self {
            size: [width, height],
            stroke: (ch / 10.0).clamp(1.5, 4.0),
            bounds: trace.bounds,
            ceiling: trace.ceiling,
            background: palette.background.rgb_or(fallback.background.rgb()?),
            low: low.rgb_or(base.rgb()?),
            high: high.rgb_or(tip.rgb()?),
        })
    }

    fn paint(&self, samples: &[(f64, f64)]) -> Option<Image> {
        let [w, h] = self.size;
        let pad = self.stroke * 1.4;
        let [start, end] = self.bounds;
        let points = samples
            .iter()
            .filter_map(|&(time, value)| {
                if !(start..=end).contains(&time) || !value.is_finite() {
                    return None;
                }
                let t = ((time - start) / (end - start)) as f32;
                let level = (value / self.ceiling).clamp(0.0, 1.0) as f32;
                Some([
                    (w as f32 - 1.0 - pad) * t,
                    pad + (h as f32 - 1.0 - 2.0 * pad) * (1.0 - level),
                ])
            })
            .collect::<Vec<_>>();

        let &last = points.last()?;
        let mut top = vec![h; w as usize];
        let mut coverage = vec![0u8; (w * h) as usize];
        for pair in points.windows(2) {
            stroke(
                &mut coverage,
                self.size,
                pair[0],
                pair[1],
                self.stroke * 0.5,
            );
            let [x, y] = pair[0];
            let [right, next_y] = pair[1];
            for col in x.ceil() as u32..=right as u32 {
                let t = (col as f32 - x) / (right - x).max(f32::EPSILON);
                top[col as usize] = (y + (next_y - y) * t).round() as u32;
            }
        }
        stroke(&mut coverage, self.size, last, last, pad);

        let mut canvas = Canvas::new(w, h, self.background)?;
        for (y, row) in canvas.pixels_mut().chunks_exact_mut(w as usize).enumerate() {
            let level = 1.0 - y as f32 / (h - 1) as f32;
            let color = mix(self.low, self.high, level);
            let grid = if y == h as usize / 2 { 0.12 } else { 0.0 };
            let empty = mix(self.background, color, grid);
            let filled = mix(self.background, color, grid + 0.05 + 0.28 * level);
            for (x, pixel) in row.iter_mut().enumerate() {
                let surface = if y as u32 >= top[x] { filled } else { empty };
                *pixel = match coverage[y * w as usize + x] {
                    0 => surface,
                    255 => color,
                    alpha => mix(surface, color, f32::from(alpha) / 255.0),
                };
            }
        }
        Some(canvas.into_image())
    }
}

fn mix(a: Rgb, b: Rgb, weight: f32) -> Rgb {
    std::array::from_fn(|i| {
        let start = f32::from(a[i]);
        (start + (f32::from(b[i]) - start) * weight).round() as u8
    })
}

// Take the maximum coverage at joins so overlapping segments never brighten a sample.
fn stroke(coverage: &mut [u8], [w, h]: [u32; 2], a: [f32; 2], b: [f32; 2], radius: f32) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length_squared = (dx * dx + dy * dy).max(f32::EPSILON);
    let reach = radius + 0.5;
    let left = (a[0] - reach) as u32;
    let right = ((b[0] + reach) as u32).min(w - 1);
    let first = (a[1].min(b[1]) - reach) as u32;
    let last = ((a[1].max(b[1]) + reach) as u32).min(h - 1);
    for y in first..=last {
        for x in left..=right {
            let px = x as f32 - a[0];
            let py = y as f32 - a[1];
            let t = ((px * dx + py * dy) / length_squared).clamp(0.0, 1.0);
            let distance = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt();
            if distance < reach {
                let alpha = &mut coverage[(y * w + x) as usize];
                *alpha = (*alpha).max(((reach - distance) * 255.0).round() as u8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::history::Series;
    use myr::theme::Theme;

    #[test]
    fn flat_lines_have_even_edges_and_start_at_the_first_visible_sample() {
        let plot = Plot {
            size: [103, 51],
            stroke: 2.0,
            bounds: [0.0, 10.0],
            ceiling: 100.0,
            background: [16; 3],
            low: [240; 3],
            high: [240; 3],
        };
        let image = plot
            .paint(&[(-1.0, 100.0), (2.0, 50.0), (5.0, 50.0), (10.0, 50.0)])
            .unwrap();
        let rows = image.pixels().chunks_exact(103).collect::<Vec<_>>();
        assert_eq!(rows[25][10], rows[25][0]);
        assert_eq!(rows[25][50], plot.low);
        assert_ne!(rows[24][50], plot.background);
        for row in &rows[23..=27] {
            assert!(row[24..95].iter().all(|&pixel| pixel == row[24]));
        }
        assert!(plot.paint(&[]).is_none());
    }

    #[test]
    fn cached_graph_tracks_samples_scale_and_theme() {
        let mut cache = Cache::default();
        let area = Size::new(24, 4);
        let mut trace = Trace {
            series: Series::Up,
            samples: &[(1.0, 10.0), (2.0, 12.0)],
            bounds: [0.0, 2.0],
            ceiling: 20.0,
            theme: Theme::builtin(BuiltinTheme::Paper, true),
        };
        let first = cache.image(trace, area).unwrap();
        let redraw = cache.image(trace, area).unwrap();
        assert!(std::ptr::eq(first.pixels(), redraw.pixels()));
        trace.samples = &[(1.0, 5.0), (2.0, 2.0)];
        let changed = cache.image(trace, area).unwrap();
        assert!(changed != first);
        trace.ceiling = 40.0;
        let scaled = cache.image(trace, area).unwrap();
        assert!(scaled != changed);
        trace.theme = Theme::builtin(BuiltinTheme::Lavender, true);
        let themed = cache.image(trace, area).unwrap();
        assert_ne!(themed.pixels()[0], scaled.pixels()[0]);
    }
}

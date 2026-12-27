use super::{Canvas, Rgb, curve::Mesh, plate};
use image::{ImageFormat, RgbaImage, imageops};
use std::{f32::consts::TAU, sync::LazyLock};

pub(super) const SEPIA: Rgb = [119, 64, 30];
pub(super) const BRASS: Rgb = [182, 117, 43];
pub(super) const WINE: Rgb = [120, 39, 34];

#[inline]
pub(super) fn tint(c: Rgb, light: f32) -> Rgb {
    c.map(|a| (a as f32 + light) as u8)
}

#[inline]
pub(super) fn mix(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    let n = (amount.clamp(0., 1.) * 256.) as u32;
    std::array::from_fn(|i| ((u32::from(a[i]) * (256 - n) + u32::from(b[i]) * n) >> 8) as u8)
}

pub(super) fn blend(canvas: &mut Canvas, x: i32, y: i32, color: Rgb, alpha: f32) {
    if alpha > 0.
        && let Some(base) = canvas.pixel(x, y)
    {
        canvas.set(x, y, mix(base, color, alpha));
    }
}

// Only the bundled, generated backdrops are decoded here. Images in
// documents still go through the sandboxed picture helper.
fn stock(bytes: &'static [u8]) -> RgbaImage {
    image::load_from_memory_with_format(bytes, ImageFormat::WebP)
        .expect("embedded Arcane artwork")
        .into_rgba8()
}

fn unroll() -> RgbaImage {
    let book = stock(include_bytes!("spread.webp"));
    RgbaImage::from_fn(book.width(), book.height(), |x, y| {
        let u = plate::source_x(x as f32, y as f32).min((book.width() - 1) as f32);
        let v = plate::source_y(u, y as f32).min((book.height() - 1) as f32);
        imageops::interpolate_bilinear(&book, u, v).expect("Lunaris artwork coordinates")
    })
}

pub(super) fn paper(mesh: &Mesh) -> Canvas {
    let g = mesh.spread;
    static BOOK: LazyLock<RgbaImage> = LazyLock::new(unroll);
    let [w, h] = [g.width as u32, g.height as u32];
    let source = imageops::crop_imm(
        &*BOOK,
        g.crop.x.into(),
        0,
        g.crop.width.into(),
        g.crop.height.into(),
    );
    let flat = imageops::resize(&*source, w, h, imageops::FilterType::Triangle);
    let mut canvas = Canvas::new(w, h, g.background).unwrap();
    let lights = mesh.lighting();
    for ((pixel, rgba), light) in canvas
        .pixels_mut()
        .iter_mut()
        .zip(flat.pixels())
        .zip(lights.iter().cycle())
    {
        let [r, green, b, _] = rgba.0;
        *pixel = [r, green, b].map(|v| (v as f32 * light).round() as u8);
    }
    canvas
}

pub(super) fn stroke(
    canvas: &mut Canvas,
    a: [f32; 2],
    b: [f32; 2],
    width: f32,
    color: Rgb,
    opacity: f32,
) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let end = (dx.abs().max(dy.abs()).ceil() as i32).max(1);
    let radius = (width * 0.5 + 0.5).ceil() as i32;
    let steep = dy.abs() > dx.abs();
    for i in 0..=end {
        let t = i as f32 / end as f32;
        let (x, y) = (a[0] + t * dx, a[1] + t * dy);
        for d in -radius..=radius {
            let px = x.round() as i32 + if steep { d } else { 0 };
            let py = y.round() as i32 + if steep { 0 } else { d };
            let distance = if steep {
                (px as f32 - x).abs()
            } else {
                (py as f32 - y).abs()
            };
            blend(
                canvas,
                px,
                py,
                color,
                opacity * (0.55 + 0.5 * width - distance).clamp(0., 1.),
            );
        }
    }
}

pub(super) fn star(canvas: &mut Canvas, x: f32, y: f32, r: f32, color: Rgb, opacity: f32) {
    let extent = r.ceil() as i32;
    for dy in -extent..=extent {
        let width = (r - (dy as f32).abs()).max(0.).powi(3) / (r * r);
        for dx in -(width.ceil() as i32)..=width.ceil() as i32 {
            blend(
                canvas,
                x as i32 + dx,
                y as i32 + dy,
                color,
                (0.9 + width - dx.abs() as f32).min(1.) * opacity,
            );
        }
    }
}

fn polar(x: f32, y: f32, r: f32, t: f32) -> [f32; 2] {
    [x + r * t.cos(), y + r * t.sin()]
}

fn ring(canvas: &mut Canvas, x: f32, y: f32, radius: f32, color: Rgb, opacity: f32) {
    let count = (radius * TAU).ceil() as i32;
    for i in 0..count {
        let [u, v] = polar(x, y, radius, i as f32 * TAU / count as f32);
        let a = u.fract();
        let b = v.fract();
        for (dx, wx) in [(0, 1. - a), (1, a)] {
            for (dy, wy) in [(0, 1. - b), (1, b)] {
                blend(
                    canvas,
                    u as i32 + dx,
                    v as i32 + dy,
                    color,
                    wx * wy * opacity,
                );
            }
        }
    }
}

pub(super) fn astrolabe(canvas: &mut Canvas, x: f32, y: f32, r: f32, alpha: f32) {
    let pen = (r / 140.).max(0.7);
    for diameter in [0.26, 0.31, 0.63, 0.79, 0.88, 0.96, 1.] {
        ring(canvas, x, y, r * diameter, SEPIA, alpha);
    }
    for i in 0..96 {
        let t = i as f32 * TAU / 96.;
        let end = if i % 8 == 0 {
            1.05
        } else if i % 4 == 0 {
            0.953
        } else {
            0.915
        };
        stroke(
            canvas,
            polar(x, y, r * 0.88, t),
            polar(x, y, r * end, t),
            pen,
            BRASS,
            alpha,
        );
        if i % 8 == 0 {
            let [a, b] = polar(x, y, r * 1.05, t);
            star(canvas, a, b, r * 0.044, WINE, alpha);
            stroke(
                canvas,
                polar(x, y, r * 0.79, t),
                polar(x, y, r * 0.79, t + TAU * 5. / 12.),
                pen,
                SEPIA,
                alpha * 0.74,
            );
        }
    }
    for i in 0..8 {
        let angle = TAU * i as f32 / 8.;
        let tip = polar(x, y, r * if i % 2 == 0 { 0.83 } else { 0.54 }, angle);
        for side in [-1., 1.] {
            let root = polar(x, y, r * 0.24, angle + side * 0.42);
            stroke(canvas, root, tip, pen, SEPIA, alpha);
            stroke(canvas, root, [x, y], pen, SEPIA, alpha);
        }
    }
    star(canvas, x, y, r * 0.23, WINE, alpha);
}

use super::{
    Canvas, Rect, Rgb,
    art::{blend, mix},
};
use image::{GrayImage, imageops};
use std::f32::consts::TAU;

pub(super) struct Glow {
    pub bounds: Rect,
    pixels: Vec<(u16, u16, u8)>,
    selected: bool,
    halo: Vec<HaloPixel>,
}

struct HaloPixel {
    x: u16,
    y: u16,
    color: Rgb,
    alpha: f32,
}

impl Glow {
    pub fn print(canvas: &mut Canvas, selected: bool, ink: &[(i32, i32, f32)]) -> Self {
        let mut left = u16::MAX;
        let mut right = 0;
        let mut top = u16::MAX;
        let mut bottom = 0;
        let mut pixels = Vec::with_capacity(ink.len());
        for &(x, y, coverage) in ink {
            if canvas.pixel(x, y).is_none() {
                continue;
            }
            blend(canvas, x, y, [18, 55, 115], coverage);
            let (x, y) = (x as u16, y as u16);
            left = left.min(x);
            right = right.max(x + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
            pixels.push((x, y, (255. * coverage).round() as u8));
        }
        let bounds = Rect::new(
            left,
            top,
            right.saturating_sub(left),
            bottom.saturating_sub(top),
        );
        Self {
            bounds,
            pixels,
            selected,
            halo: Vec::new(),
        }
    }

    pub fn focused(&self) -> bool {
        self.selected
    }

    pub fn illuminate(&mut self, page: &Canvas, paper: &Canvas, em: f32) {
        if !self.selected || self.pixels.is_empty() {
            return;
        }
        let ink = self.bounds;
        let pad = (em * 0.32).ceil() as u16;
        let [w, h] = page.size();
        let left = ink.x.saturating_sub(pad);
        let top = ink.y.saturating_sub(pad);
        let right = (ink.right() + pad).min(w as u16);
        let bottom = (ink.bottom() + pad).min(h as u16);
        self.bounds = Rect::new(left, top, right - left, bottom - top);

        let mut mask = GrayImage::new((right - left).into(), (bottom - top).into());
        for &(x, y, coverage) in &self.pixels {
            let pixel = &mut mask.get_pixel_mut((x - left).into(), (y - top).into())[0];
            *pixel = (*pixel).max(coverage);
        }
        // Cache both radii from the glyphs. Only the intensity changes between frames.
        let rim = imageops::blur(&mask, em * 0.041);
        let bloom = imageops::blur(&mask, em * 0.099);
        for (x, y, glow) in bloom.enumerate_pixels() {
            if glow[0] == 0 {
                continue;
            }
            let near = f32::from(rim.get_pixel(x, y)[0]) / 255.;
            let far = f32::from(glow[0]) / 255.;
            let (x, y) = (left + x as u16, top + y as u16);
            // Leave nearby ink dark, including punctuation and table rules.
            let sample = |canvas: &Canvas| f32::from(canvas.pixel(x.into(), y.into()).unwrap()[0]);
            let paper_fraction = (sample(page) / sample(paper).max(1.) * 3. - 1.6).clamp(0., 1.);
            if paper_fraction == 0. {
                continue;
            }
            self.halo.push(HaloPixel {
                x,
                y,
                color: mix([132, 157, 255], [224, 240, 255], near * 3.5),
                alpha: paper_fraction * (1. - (-6.25 * far - 4.5 * near).exp()),
            });
        }
    }

    pub fn paint(&self, canvas: &mut Canvas, tile: Rect, time: f32) {
        let pulse = 0.5 + 0.5 * (TAU * time / 3.2).sin();
        let ink = if self.selected {
            mix([11, 32, 144], [26, 63, 198], pulse)
        } else {
            mix([18, 53, 112], [22, 61, 123], pulse)
        };
        for p in &self.halo {
            if tile.contains((p.x, p.y).into()) {
                blend(
                    canvas,
                    (p.x - tile.x).into(),
                    (p.y - tile.y).into(),
                    p.color,
                    p.alpha * (0.83 + 0.17 * pulse),
                );
            }
        }
        for &(x, y, coverage) in &self.pixels {
            if tile.contains((x, y).into()) {
                blend(
                    canvas,
                    (x - tile.x).into(),
                    (y - tile.y).into(),
                    ink,
                    f32::from(coverage) / 255.,
                );
            }
        }
    }
}

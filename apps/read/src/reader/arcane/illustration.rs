use super::{Canvas, Image, Rect};
use crate::pictures::{Pictures, Target};
use image::{ImageBuffer, Rgb, RgbImage, imageops};

pub(super) fn resize(image: &Image, width: u32, height: u32) -> RgbImage {
    let [sw, sh] = image.size();
    let source = ImageBuffer::<Rgb<u8>, _>::from_raw(sw, sh, image.pixels().as_flattened())
        .expect("RGB image dimensions");
    imageops::resize(&source, width, height, imageops::FilterType::Triangle)
}

// The poster stays printed on the page. Resize each new frame once, then
// project only the tiles it covers, using the same mesh as the surrounding ink.
pub(super) struct Illustration {
    target: Target,
    link: usize,
    area: Rect,
    frame: Option<(Image, RgbImage)>,
    changed: bool,
}

impl Illustration {
    pub(super) fn new(target: &Target, link: usize, area: Rect) -> Self {
        Self {
            target: target.clone(),
            link,
            area,
            frame: None,
            changed: false,
        }
    }

    pub(super) fn update(&mut self, pictures: &Pictures, redraw: bool) -> bool {
        let current = pictures.current(&self.target, Some(self.link));
        let new_frame = self.frame.as_ref().map(|(source, _)| source) != current;
        if new_frame {
            self.frame = current.map(|source| {
                let pixels = resize(source, self.area.width.into(), self.area.height.into());
                (source.clone(), pixels)
            });
        }
        self.changed = new_frame || (redraw && current.is_some());
        self.changed
    }

    pub(super) fn changed_in(&self, tile: Rect) -> bool {
        self.changed && self.area.intersects(tile)
    }

    pub(super) fn paint(&self, canvas: &mut Canvas, tile: Rect) {
        let Some((_, frame)) = &self.frame else {
            return;
        };
        let overlap = self.area.intersection(tile);
        if overlap.is_empty() {
            return;
        }
        let pixels = frame.as_raw().as_chunks::<3>().0;
        let span = usize::from(overlap.width);
        let offset = |rect: Rect, y: u16| {
            usize::from(y - rect.y) * usize::from(rect.width) + usize::from(overlap.x - rect.x)
        };
        for y in overlap.y..overlap.bottom() {
            let src = offset(self.area, y);
            let dest = offset(tile, y);
            canvas.pixels_mut()[dest..dest + span].copy_from_slice(&pixels[src..src + span]);
        }
    }
}

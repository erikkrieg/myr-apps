use super::{Image, Rect, Rgb, Spread, art::mix};
use std::sync::Arc;

const CAMERA_DEPTH: f32 = 6500.;
const CAMERA_Y: f32 = 3370.;

// Each leaf is a ruled surface. A strip runs parallel to the binding, so its
// depth and perspective scale are constant from the top of the page to the foot.
#[derive(Clone, Copy)]
struct Strip {
    u: f32,
    scale: f32,
    shift: f32,
    light: f32,
}

impl Strip {
    fn screen_y(self, v: f32) -> f32 {
        v * self.scale + self.shift
    }

    fn source_y(self, y: f32, height: f32) -> f32 {
        let head = height * (36. / 1024.);
        let foot = height * (937. / 1024.);
        let v = (y - self.shift) / self.scale;
        // Only the sheet is raised. Anchor the exposed binding at both edges.
        if v < head {
            y * head / self.screen_y(head)
        } else if v > foot {
            height - (height - y) * (height - foot) / (height - self.screen_y(foot))
        } else {
            v
        }
    }
}

pub(super) struct Mesh {
    pub spread: Spread,
    strips: Arc<[Strip]>,
}

impl Mesh {
    pub fn new(spread: Spread) -> Self {
        let width = spread.leaf_width() as usize;
        let mut leaf = Vec::with_capacity(width + 1);
        let mut previous: Option<(f32, f32)> = None;
        let mut length = 0.;
        for i in 0..=width {
            let distance = 768. * i as f32 / width as f32;
            // Unproject a camera ray onto the page profile. The tight roll
            // at the spine relaxes into a much shallower bow at the fore edge.
            let z = 85. * (-distance / 74.).exp() + 24. * ((distance - 362.) / 345.).powi(2);
            let scale = CAMERA_DEPTH / (CAMERA_DEPTH + z);
            let x = distance / scale;
            let (px, pz) = previous.unwrap_or((x, z));
            let ds = (x - px).hypot(z - pz);
            length += ds;
            let facing = if ds == 0. { 0.6 } else { (x - px) / ds };
            previous = Some((x, z));
            leaf.push(Strip {
                u: length,
                scale,
                shift: spread.y(CAMERA_Y * (1. - scale)),
                light: 0.72 + 0.28 * facing,
            });
        }

        // Unwrap by arc length to keep the ink attached to the paper.
        let strips = (0..spread.width as usize)
            .map(|x| {
                let mut strip = leaf[x.abs_diff(width)];
                let distance = strip.u * width as f32 / length;
                strip.u = if x < width {
                    width as f32 - distance
                } else {
                    width as f32 + distance
                };
                strip.u = strip.u.clamp(0., (spread.width - 1) as f32);
                strip
            })
            .collect();
        Self { spread, strips }
    }

    fn screen_x(&self, u: f32) -> usize {
        self.strips.partition_point(|s| s.u < u)
    }

    pub fn lighting(&self) -> Vec<f32> {
        (0..self.strips.len())
            .map(|u| {
                let x = self.screen_x(u as f32).min(self.strips.len() - 1);
                self.strips[x].light
            })
            .collect()
    }

    pub(super) fn hits(
        &self,
        link: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<(usize, Rect)>,
    ) {
        let g = self.spread;
        let left = self.screen_x(x).min(self.strips.len() - 1);
        let right = self.screen_x(x + w).max(left + 1);
        let columns = g.cells(left as f32, y, (right - left) as f32, h);
        let pitch = g.width as f32 / g.area.width as f32;
        for column in columns.left()..columns.right() {
            let px = (f32::from(column - g.area.left()) + 0.5) * pitch;
            let strip = self.strips[(px as usize).clamp(left, right - 1)];
            let row = g.cells(px, strip.screen_y(y), pitch, strip.scale * h);
            if let Some((id, last)) = hits.last_mut()
                && *id == link
                && last.right() == column
                && last.y == row.y
                && last.height == row.height
            {
                last.width += 1;
            } else {
                hits.push((link, Rect::new(column, row.y, 1, row.height)));
            }
        }
    }
}

// Tiles share a projection. Include a texel of overlap at the sampling
// boundaries so a re-lit link or moving curl cannot open a seam.
pub(super) struct Section {
    pub source: Rect,
    pixels: Rect,
    height: f32,
    strips: Arc<[Strip]>,
}

impl Section {
    pub fn new(mesh: &Mesh, pixels: Rect) -> Self {
        let height = mesh.spread.height as f32;
        let strips = &mesh.strips[usize::from(pixels.left())..usize::from(pixels.right())];
        let left = strips[0].u as u16;
        let right = (strips.last().unwrap().u as u16 + 2).min(mesh.spread.width as u16);
        let mut top = mesh.spread.height as u16 - 1;
        let mut end = 1;
        for strip in strips {
            top = top.min(strip.source_y(f32::from(pixels.top()), height) as u16);
            end = end.max(strip.source_y(f32::from(pixels.bottom() - 1), height) as u16 + 2);
        }
        let end = end.min(mesh.spread.height as u16);
        Self {
            source: Rect::new(left, top, right - left, end - top),
            pixels,
            height,
            strips: Arc::clone(&mesh.strips),
        }
    }

    pub fn project_image(&self, image: &Image) -> Image {
        let width = image.size()[0] as usize;
        let start = usize::from(self.source.y) * width + usize::from(self.source.x);
        self.project(&image.pixels()[start..], width)
    }

    pub(super) fn texel(&self, x: usize, y: usize) -> (f32, f32) {
        let strip = self.strips[usize::from(self.pixels.x) + x];
        (
            strip.u,
            strip.source_y(f32::from(self.pixels.y) + y as f32, self.height),
        )
    }

    pub fn project(&self, pixels: &[Rgb], stride: usize) -> Image {
        let last_x = usize::from(self.source.width) - 1;
        let last_y = usize::from(self.source.height) - 1;
        Image::from_fn(
            self.pixels.width.into(),
            self.pixels.height.into(),
            |x, y| {
                let (u, v) = self.texel(x as usize, y as usize);
                let ix = u as usize - usize::from(self.source.x);
                let iy = v as usize - usize::from(self.source.y);
                let row = |j: usize| {
                    let start = j * stride;
                    mix(
                        pixels[start + ix],
                        pixels[start + (ix + 1).min(last_x)],
                        u.fract(),
                    )
                };
                mix(row(iy), row((iy + 1).min(last_y)), v.fract())
            },
        )
        .unwrap()
    }
}

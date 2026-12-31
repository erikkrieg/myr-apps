mod density;
mod disk;
mod light;
mod planets;
mod space;
mod star;
mod supernova;
pub use space::guide;

use crate::{
    World,
    galaxies::Encounter,
    physarum::{self, Colony},
    scene::Scene,
    space::Vec3,
};
use myr::{
    graphics::{Camera, Canvas, Image, Rgb},
    render::{Color, Frame, Rect},
};

const NIGHT: Rgb = [5, 9, 21];

#[derive(Clone, Copy)]
pub struct Orbit {
    pub yaw: f32,
    pub tilt: f32,
    pub zoom: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: 0.08,
            tilt: 0.52,
            zoom: 1.,
        }
    }
}

impl Orbit {
    pub fn for_scene(scene: Scene) -> Self {
        let tilt = match scene {
            Scene::Disk { .. } => 1.36,
            Scene::Binary { .. } => 0.84,
            Scene::Planets { .. } => 1.03,
            Scene::Supernova { .. } => 0.2,
            _ => return Self::default(),
        };
        Self {
            tilt,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy)]
pub struct Projection {
    camera: Camera,
    origin: Vec3,
    scale: f32,
    orbit: Orbit,
}

impl Projection {
    pub fn new(world: &World, size: [u32; 2], orbit: Orbit) -> Self {
        let [w, h] = size.map(|n| n as f32);
        let origin = Vec3::xy(w * 0.5, h * 0.5);
        let (width, height) = match world {
            World::Fallback(_) => (112., 80.),
            World::Flow(flow) if flow.binary_scene() => (11.8, 8.2),
            World::Flow(_) => (9.8, 6.3),
            World::Planets(_) => (10.4, 5.95),
            World::Supernova(sim) => {
                let span = (sim.radius() * 2.7).max(6.);
                (span, span)
            }
            _ => (9.4, 5.8),
        };
        let orbit = if matches!(
            world,
            World::Flow(_) | World::Planets(_) | World::Supernova(_)
        ) {
            orbit
        } else {
            Orbit {
                tilt: 0.,
                yaw: 0.,
                zoom: orbit.zoom,
            }
        };
        let fit = (w / width).min(h / height);
        let (origin, fit) = if let World::Fallback(sim) = world {
            // Hold the black hole still as the view widens from the
            // encounter to the full returning stream.
            let anchor = origin - Vec3::xy((0.36 * w).min(50. * fit), (0.265 * h).min(26. * fit));
            let days = (sim.day() as f32 - 2.).max(0.);
            let field = 1. - 0.67 * (-(days / 36.).powi(2)).exp();
            (anchor, fit / field)
        } else {
            (origin, fit)
        };
        let scale = fit * orbit.zoom;
        let camera = Camera::new([origin.x, origin.y], scale, orbit.tilt).with_yaw(orbit.yaw);
        Self {
            camera,
            origin,
            scale,
            orbit,
        }
    }

    fn screen(self, p: Vec3) -> Vec3 {
        let [x, y, z] = self.camera.project([p.x, p.y, p.z]);
        Vec3 { x, y, z }
    }

    pub fn pick(self, world: &World, px: f32, py: f32) -> Vec3 {
        let point = self.plane(px, py);
        if let World::Flow(sim) = world {
            disk::source_position(self, sim, point)
        } else {
            point
        }
    }

    pub fn plane(self, px: f32, py: f32) -> Vec3 {
        let x = (px - self.origin.x) / self.scale;
        let tilt = self.orbit.tilt.cos();
        // Edge-on clicks have no unique depth. Limit their distance along the disk.
        let y = (py - self.origin.y) / (self.scale * tilt.abs().max(0.14).copysign(tilt));
        let (s, c) = self.orbit.yaw.sin_cos();
        Vec3::xy(x * c + y * s, y * c - x * s)
    }
}

pub fn size(area: Rect, width: u32, cell_ratio: f32, kitty: bool) -> [u32; 2] {
    if !kitty {
        return [2 * u32::from(area.width), 4 * u32::from(area.height)];
    }
    let h = (width as f32 * area.height as f32 * cell_ratio / area.width as f32).round();
    let scale = (1080. / h).min(1.);
    [
        ((width as f32 * scale).round() as u32).max(1),
        (h as u32).clamp(1, 1080),
    ]
}

pub fn render(world: &World, orbit: Orbit, [w, h]: [u32; 2]) -> Canvas {
    let mut canvas = Canvas::new(w, h, NIGHT).expect("bounded nonempty raster");
    match world {
        World::Colony(colony) => network(&mut canvas, colony),
        World::Encounter(encounter) => galaxies(&mut canvas, encounter, orbit),
        World::Fallback(sim) => {
            density::draw(&mut canvas, Projection::new(world, [w, h], orbit), sim)
        }
        _ => space::draw(&mut canvas, world, orbit),
    }
    canvas
}

fn network(canvas: &mut Canvas, colony: &Colony) {
    let [w, h] = canvas.size();
    let field = colony.trail();
    let colors: [Rgb; 1024] = std::array::from_fn(|i| {
        let stops = [
            NIGHT,
            [24, 50, 106],
            [10, 118, 158],
            [48, 221, 191],
            [215, 253, 199],
            [255, 177, 74],
        ];
        let value = (1. - (-0.0039 * i as f32).exp()) * 5.;
        let n = value as usize;
        std::array::from_fn(|c| {
            let a = stops[n][c] as f32;
            let b = stops[n + 1][c] as f32;
            (a + (b - a) * value.fract()) as u8
        })
    });
    let sample = |pos: u32, extent: u32, grid: usize| {
        let v = (pos as f32 + 0.5) * grid as f32 / extent as f32;
        let i = v as usize;
        (i, (i + 1) % grid, v.fract())
    };
    let cols: Vec<_> = (0..w).map(|x| sample(x, w, physarum::WIDTH)).collect();
    for (y, row) in canvas.pixels_mut().chunks_exact_mut(w as usize).enumerate() {
        let (a, b, fy) = sample(y as u32, h, physarum::HEIGHT);
        let upper = &field[a * physarum::WIDTH..];
        let lower = &field[b * physarum::WIDTH..];
        for (pixel, &(x, right, fx)) in row.iter_mut().zip(&cols) {
            let u = upper[x] + (upper[right] - upper[x]) * fx;
            let v = lower[x] + (lower[right] - lower[x]) * fx;
            let intensity = u + (v - u) * fy;
            *pixel = colors[((intensity * 34.) as usize).min(colors.len() - 1)];
        }
    }
}

fn add(pixel: &mut Rgb, color: Rgb, strength: f32) {
    for c in 0..3 {
        pixel[c] = pixel[c].saturating_add((strength * color[c] as f32) as u8);
    }
}

fn galaxies(canvas: &mut Canvas, encounter: &Encounter, orbit: Orbit) {
    let [w, h] = canvas.size();
    let scale = (w as f32 / 7.5).min(h as f32 / 4.45) * orbit.zoom;
    let camera = Camera::new([w as f32 / 2., h as f32 / 2.], scale, orbit.tilt).with_yaw(orbit.yaw);
    let stars = [[70, 163, 255], [255, 133, 57]];
    let pixels = canvas.pixels_mut();
    let stride = w as usize;
    let exposure = (20_000. / encounter.positions().len() as f32)
        .sqrt()
        .min(2.);
    let brightness = (scale / 92.).clamp(0.18, 2.) * exposure;
    for (i, point) in encounter.positions().enumerate() {
        let [x, y, depth] = camera.project(point);
        if x < 0. || y < 0. || x >= w as f32 - 1. || y >= h as f32 - 1. {
            continue;
        }
        let base = y as usize * stride + x as usize;
        let (dx, dy) = (x.fract(), y.fract());
        let luminosity = if i % 29 == 0 { 2.4 } else { 0.85 };
        let light = brightness * luminosity * (0.9 + 0.16 * depth).clamp(0.4, 1.5);
        let color = stars[i % 2];
        for (start, weight) in [(base, 1. - dy), (base + stride, dy)] {
            add(&mut pixels[start], color, light * weight * (1. - dx));
            add(&mut pixels[start + 1], color, light * weight * dx);
        }
    }
    for (center, color) in encounter.centers().into_iter().zip(stars) {
        let [cx, cy, _] = camera.project(center);
        let radius = 0.85 * scale;
        for y in (cy - radius) as usize..((cy + radius) as usize).min(h as usize) {
            for x in (cx - radius) as usize..((cx + radius) as usize).min(stride) {
                let d2 = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)) / (radius * radius);
                let halo = (1. - d2).max(0.).powi(3) / (1. + d2 * 14.);
                let core = 4. / (1. + d2 * 420.);
                add(&mut pixels[y * stride + x], color, halo * (0.75 + core));
            }
        }
    }
}

pub fn text(frame: &mut Frame, area: Rect, canvas: &Canvas, color: bool) {
    text_pixels(frame, area, canvas.size(), canvas.pixels(), color);
}

pub fn text_pixels(frame: &mut Frame, area: Rect, size: [u32; 2], pixels: &[Rgb], color: bool) {
    let [w, h] = size.map(|n| n as usize);
    let range = |index: usize, extent: usize, cells: u16| {
        let start = index * extent / usize::from(cells);
        start..((index + 1) * extent / usize::from(cells)).max(start + 1)
    };
    for (row, y) in (area.y..area.bottom()).enumerate() {
        for (col, x) in (area.x..area.right()).enumerate() {
            let mut light = [0; 3];
            let cols = range(col, w, area.width);
            for line in range(row, h, area.height) {
                for p in &pixels[line * w + cols.start..line * w + cols.end] {
                    for c in 0..3 {
                        light[c] = light[c].max(p[c]);
                    }
                }
            }
            let cell = &mut frame.buffer_mut()[(x, y)];
            let peak = *light.iter().max().unwrap();
            if color {
                cell.set_fg(Color::Rgb(light[0], light[1], light[2]))
                    .set_bg(Color::Rgb(NIGHT[0], NIGHT[1], NIGHT[2]));
            }
            cell.set_char(match peak {
                0..=22 => ' ',
                23..=35 => '.',
                36..=54 => ':',
                55..=76 => '-',
                77..=100 => '+',
                101..=138 => '*',
                139..=182 => 'o',
                183..=226 => 'O',
                227..=247 => '#',
                _ => '@',
            });
        }
    }
}

// Keep the ID inside the same image as the simulation. A terminal can
// refresh the text independently. The third byte checks the recording.
pub fn mark_frame(canvas: &mut Canvas, id: u16) {
    let [w, h] = canvas.size().map(|n| n as usize);
    let cell = (w / 128).max(2).min(w / 10).min(h / 5);
    if cell == 0 {
        return;
    }
    let [low, high] = id.to_le_bytes();
    let rows = [low, high, low ^ high ^ 0xa5];
    for (y, line) in canvas
        .pixels_mut()
        .chunks_exact_mut(w)
        .take(5 * cell)
        .enumerate()
    {
        for (x, pixel) in line.iter_mut().take(10 * cell).enumerate() {
            *pixel = match (x / cell, y / cell) {
                (col @ 1..=8, row @ 1..=3) => {
                    [if rows[row - 1] & (1 << (col - 1)) != 0 {
                        255
                    } else {
                        0
                    }; 3]
                }
                _ => [255, 20, 220],
            }
        }
    }
}

// Retain the existing RGB buffer. Only full-frame uploads consume the canvas.
pub enum Snapshot {
    Image(Image),
    Canvas(Canvas),
}

impl Snapshot {
    pub fn png(&self) -> Result<Vec<u8>, png::EncodingError> {
        let ([width, height], pixels) = match self {
            Self::Image(image) => (image.size(), image.pixels()),
            Self::Canvas(canvas) => (canvas.size(), canvas.pixels()),
        };
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(pixels.as_flattened())?;
        writer.finish()?;
        Ok(bytes)
    }
}

pub fn tiles(canvas: &Canvas, area: Rect) -> Vec<(Rect, Image)> {
    let [w, h] = canvas.size();
    let mut images = Vec::new();
    // Cut on cell boundaries, rounding shared edges identically for adjacent tiles.
    let edge = |cell: u16, total: u16, dimension: u32| {
        (u32::from(cell) * dimension + u32::from(total) / 2) / u32::from(total)
    };
    let cuts = |cells: u16, pixels: u32, step: u16| {
        let step = step.max(u32::from(cells).div_ceil(pixels) as u16);
        let mut prev = 0;
        (step..cells)
            .step_by(step as usize)
            .take_while(move |&i| edge(i, cells, pixels) < pixels)
            .chain([cells])
            .map(move |end| (std::mem::replace(&mut prev, end), end))
    };
    for (y, bottom) in cuts(area.height, h, 8) {
        let top = edge(y, area.height, h);
        let height = edge(bottom, area.height, h) - top;
        for (x, right) in cuts(area.width, w, 16) {
            let left = edge(x, area.width, w);
            let width = edge(right, area.width, w) - left;
            let rect = Rect::new(area.x + x, area.y + y, right - x, bottom - y);
            // Keep the same background as a full frame when Myr tints the scene.
            let mut tile = Canvas::new(width, height, NIGHT).expect("nonempty tile");
            let rows = tile.pixels_mut().chunks_exact_mut(width as usize);
            for (j, row) in rows.enumerate() {
                let start = (top as usize + j) * w as usize + left as usize;
                row.copy_from_slice(&canvas.pixels()[start..start + row.len()]);
            }
            images.push((rect, tile.into_image()));
        }
    }
    images
}

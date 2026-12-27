//! The illustrated edition shares the reader's visits, document and link IDs.
//! Only the current visit holds paper, typeset pixels and a turning leaf.

mod art;
mod curve;
mod glow;
mod illustration;
mod lettering;
mod motion;
mod plate;
mod print;
#[cfg(test)]
mod tests;

use super::Reader;
use crate::{document::Glyph, pictures::Target};
use myr::{
    graphics::{Canvas, Image, Rgb},
    pane::{Placement, clear_overlay},
    render::{Color, Frame, Paragraph, Rect, Wrap},
    widget::View,
};
use std::time::{Duration, Instant};

pub(super) fn measure(glyph: &Glyph) -> f32 {
    lettering::advance(glyph)
}

#[derive(Clone, Copy, PartialEq)]
struct Spread {
    area: Rect,
    crop: Rect,
    width: i32,
    height: i32,
    leaves: usize,
    columns: u16,
    capacity: u16,
    rows: u16,
    background: Rgb,
}

impl Spread {
    fn fit(mut area: Rect, cell: [f64; 2], limit: u16, background: Color) -> Self {
        let [cw, ch] = cell.map(|c| c.clamp(1., 128.));
        let aspect = (f64::from(area.width) * cw) / (f64::from(area.height) * ch);
        let full = area.width >= 106 && area.height >= 18 && aspect >= 1.10;
        let (crop, leaves) = if full {
            (Rect::new(0, 0, 1536, 1024), plate::CENTERS.len())
        } else {
            (Rect::new(plate::CROP_LEFT, 0, 768, 1024), 1)
        };
        let ratio = f64::from(crop.width) / f64::from(crop.height);
        let cols = (f64::from(area.height) * ch * ratio / cw).round() as u16;
        let rows = (f64::from(area.width) * cw / (ratio * ch)).round() as u16;
        let width = area.width.min(cols.max(1));
        let height = area.height.min(rows.max(1));
        area.x += (area.width - width) / 2;
        area.y += (area.height - height) / 2;
        area.width = width;
        area.height = height;
        let w = f64::from(area.width) * cw;
        let h = f64::from(area.height) * ch;
        let scale = (2400. / w).min(1650. / h).min(1.25);
        let width = ((w * scale).round() as i32).max(80) & !1;
        let height = ((h * scale).round() as i32).max(96);
        let background = match background {
            Color::Rgb(r, g, b) => [r, g, b],
            _ => [24, 21, 32],
        };
        let mut spread = Self {
            area,
            crop,
            width,
            height,
            leaves,
            columns: 1,
            capacity: 1,
            rows: 1,
            background,
        };
        let cell = spread.y(plate::CELL).max(5.);
        spread.capacity = ((spread.text_width() / cell).round() as u16).max(12);
        spread.columns = spread.capacity.min(limit);
        spread.rows = ((spread.text_height() / (spread.em() * plate::LEADING)) as u16).clamp(2, 80);
        spread
    }

    fn x(self, source: f32) -> f32 {
        (source - f32::from(self.crop.x)) * self.width as f32 / f32::from(self.crop.width)
    }

    fn y(self, source: f32) -> f32 {
        source * self.height as f32 / f32::from(self.crop.height)
    }

    fn leaf_width(self) -> i32 {
        (self.width * 768) / i32::from(self.crop.width)
    }

    fn turn_edges(self) -> [f32; 2] {
        plate::TURN.map(|x| self.x(x).clamp(0., self.width as f32))
    }

    fn text_width(self) -> f32 {
        plate::TEXT_WIDTH * self.width as f32 / f32::from(self.crop.width)
    }
    fn text_height(self) -> f32 {
        self.y(plate::END - plate::TOP)
    }
    fn measure(self) -> f32 {
        self.unit() * f32::from(self.columns)
    }
    fn unit(self) -> f32 {
        self.text_width() / f32::from(self.capacity)
    }
    fn em(self) -> f32 {
        (plate::EM / plate::CELL) * self.unit()
    }
    fn leading(self) -> f32 {
        self.text_height() / f32::from(self.rows)
    }
    fn top(self) -> f32 {
        self.y(plate::TOP)
    }
    fn foot(self) -> f32 {
        self.y(plate::FOOT)
    }
    fn center(self, leaf: usize) -> i32 {
        self.x(plate::CENTERS[leaf]).round() as i32
    }
    fn cells(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let col = |v: f32| {
            self.area.x
                + ((v / self.width as f32) * f32::from(self.area.width))
                    .round()
                    .max(0.) as u16
        };
        let row = |v: f32| {
            self.area.y
                + ((v / self.height as f32) * f32::from(self.area.height))
                    .round()
                    .max(0.) as u16
        };
        let (l, t) = (col(x), row(y));
        Rect::new(
            l,
            t,
            col(x + w).saturating_sub(l).max(1),
            row(y + h).saturating_sub(t).max(1),
        )
        .intersection(self.area)
    }
}

#[derive(Default)]
pub(crate) struct Book {
    paper: Option<(curve::Mesh, Canvas)>,
    printed: Option<Print>,
    motion: Option<motion::Transition>,
    tiles: Vec<Tile>,
    lit_since: Option<Instant>,
    light_frame: Option<Instant>,
}

struct Print {
    image: Image,
    page: usize,
    selected: Option<usize>,
    hits: Vec<(usize, Rect)>,
    lights: Vec<glow::Glow>,
    illustrations: Vec<illustration::Illustration>,
}

impl Print {
    fn pulse_interval(&self) -> Duration {
        // Keep a contents page full of links from delaying the focused link's pulse.
        let area: u64 = self.lights.iter().map(|g| u64::from(g.bounds.area())).sum();
        Duration::from_millis(if area > 500_000 { 250 } else { 125 })
    }
}

// Stable cell boundaries let Kitty retain every part of the spread the glow or curl missed.
struct Tile {
    area: Rect,
    section: curve::Section,
    image: Image,
    surface: motion::Surface,
    lights: Vec<usize>,
}

impl Tile {
    fn reveal(&mut self, image: &Image, surface: motion::Surface) {
        if self.surface == surface {
            return;
        }
        self.image = self.section.project_image(image);
        self.surface = surface;
    }

    fn settle(&mut self, print: &Print) {
        self.reveal(&print.image, motion::Surface::Current);
        self.lights.clear();
        for (index, light) in print.lights.iter().enumerate() {
            if self.section.source.intersects(light.bounds) {
                self.lights.push(index);
            }
        }
    }

    fn animate(&mut self, frame: &motion::Frame<'_>) {
        let rect = self.section.source;
        match frame.surface(rect) {
            motion::Surface::Previous => self.reveal(frame.old, motion::Surface::Previous),
            motion::Surface::Current => self.reveal(frame.new, motion::Surface::Current),
            motion::Surface::Moving => {
                let canvas = frame.paint(rect);
                self.image = self.section.project(canvas.pixels(), rect.width.into());
                self.surface = motion::Surface::Moving;
            }
        }
    }

    fn crop(image: &Image, pixels: Rect) -> Canvas {
        let mut canvas = Canvas::new(pixels.width.into(), pixels.height.into(), [0; 3]).unwrap();
        let stride = image.size()[0] as usize;
        let w = pixels.width as usize;
        for (y, row) in canvas.pixels_mut().chunks_exact_mut(w).enumerate() {
            let start = (pixels.y as usize + y) * stride + pixels.x as usize;
            row.copy_from_slice(&image.pixels()[start..start + w]);
        }
        canvas
    }

    fn refresh(
        &mut self,
        print: &Print,
        seconds: f32,
        pulse: f32,
        ambient: bool,
        lights_due: bool,
    ) {
        let source = self.section.source;
        let relight = lights_due
            && self
                .lights
                .iter()
                .any(|&i| ambient || print.lights[i].focused());
        if !relight && !print.illustrations.iter().any(|p| p.changed_in(source)) {
            return;
        }
        let mut canvas = Self::crop(&print.image, source);
        for picture in &print.illustrations {
            picture.paint(&mut canvas, source);
        }
        for &i in &self.lights {
            let light = &print.lights[i];
            let time = if light.focused() { seconds } else { pulse };
            light.paint(&mut canvas, source, time);
        }
        self.image = self.section.project(canvas.pixels(), source.width.into());
    }
}

fn tiles(image: &Image, mesh: &curve::Mesh) -> Vec<Tile> {
    let spread = mesh.spread;
    let area = spread.area;
    let [w, h] = image.size();
    let mut parts = Vec::new();
    let edge = |n: u16, cells: u16, px: u32| {
        ((u32::from(n) * px + u32::from(cells) / 2) / u32::from(cells)) as u16
    };
    // Keep the same grid throughout the turn. Thin vertical slices follow
    // the fold, with enough rows together for Myr to compress each upload.
    let spans = |cells: u16, count: u32| {
        let count = count.clamp(1, u32::from(cells));
        let at = move |i| (i * u32::from(cells) / count) as u16;
        (0..count).map(move |i| (at(i), at(i + 1)))
    };
    // Keep the densely textured stack below the moving sheet in its own
    // tile so that Kitty can retain it throughout the turn.
    let sheet = area.height - area.height / 32;
    let stack = (sheet < area.height).then_some((sheet, area.height));
    for (y, bottom) in spans(sheet, h / 200).chain(stack) {
        let (t, b) = (edge(y, area.height, h), edge(bottom, area.height, h));
        let strips = if y == sheet { 1 } else { w / 72 };
        for (x, right) in spans(area.width, strips) {
            let (l, r) = (edge(x, area.width, w), edge(right, area.width, w));
            let pixels = Rect::new(l, t, r - l, b - t);
            if pixels.is_empty() {
                continue;
            }
            let section = curve::Section::new(mesh, pixels);
            parts.push(Tile {
                area: Rect::new(area.x + x, area.y + y, right - x, bottom - y),
                image: section.project_image(image),
                section,
                lights: vec![],
                surface: motion::Surface::Current,
            });
        }
    }
    parts
}

impl Book {
    pub fn next_frame(&self) -> Option<Instant> {
        self.motion.as_ref().map(|m| m.next_frame).or_else(|| {
            let last = self.light_frame?;
            let print = self.printed.as_ref()?;
            let interval = if print.lights.iter().any(glow::Glow::focused) {
                Duration::from_secs_f64(1.0 / 24.0)
            } else {
                print.pulse_interval()
            };
            Some(last + interval)
        })
    }

    pub(super) fn invalidate(&mut self) {
        self.printed = None;
    }

    pub(super) fn try_turn(&mut self, current: usize, destination: usize) -> bool {
        if let Some(motion) = &mut self.motion
            && let Some(origin) = motion.turn_origin()
            && current != origin
        {
            // A curling leaf can reverse, but its two printed faces must stay fixed.
            if destination != origin {
                return false;
            }
            if let Some(print) = self.printed.as_mut() {
                motion.reverse(print);
                for tile in &mut self.tiles {
                    tile.surface = tile.surface.reversed();
                }
            }
        } else {
            self.begin(motion::Kind::Turn);
        }
        true
    }

    pub fn follow(&mut self, same_document: bool) {
        self.begin(if same_document {
            motion::Kind::Leap
        } else {
            motion::Kind::Fade
        });
    }

    fn begin(&mut self, kind: motion::Kind) {
        if let Some(old) = self.printed.take() {
            for tile in &mut self.tiles {
                tile.surface = if tile.surface == motion::Surface::Current {
                    motion::Surface::Previous
                } else {
                    motion::Surface::Moving
                };
            }
            self.motion = Some(motion::Transition::new(kind, old));
        }
    }

    fn paint(&mut self, reader: &Reader, spread: Spread, selected: Option<usize>, now: Instant) {
        if self
            .paper
            .as_ref()
            .is_none_or(|(mesh, _)| mesh.spread != spread)
        {
            let mesh = curve::Mesh::new(spread);
            let paper = art::paper(&mesh);
            self.paper = Some((mesh, paper));
            self.printed = None;
            self.motion = None;
        }
        let (mesh, paper) = self.paper.as_ref().unwrap();
        let cached = self
            .printed
            .as_ref()
            .is_some_and(|p| p.page == reader.page && p.selected == selected);
        let due = !cached || self.next_frame().is_some_and(|at| now >= at);
        if !due && self.motion.is_some() {
            return;
        }
        if !cached {
            self.printed = Some(print::compose(reader, mesh, paper, selected));
        }
        let print = self.printed.as_mut().unwrap();
        if !cached && self.motion.is_some() {
            for tile in &mut self.tiles {
                if tile.surface == motion::Surface::Current {
                    tile.surface = motion::Surface::Moving;
                }
            }
        } else if !cached {
            self.tiles = tiles(&print.image, mesh);
        }
        let frame = self
            .motion
            .as_mut()
            .and_then(|m| m.frame(print, spread, paper, now));
        if let Some(frame) = frame {
            for tile in &mut self.tiles {
                tile.animate(&frame);
            }
            self.light_frame = None;
        } else {
            let redraw = !cached || self.motion.is_some();
            self.motion = None;
            if redraw {
                for tile in &mut self.tiles {
                    tile.settle(print);
                }
            }
            let mut changed = false;
            for picture in &mut print.illustrations {
                changed |= picture.update(&reader.pictures, redraw);
            }
            if print.lights.is_empty() {
                self.light_frame = None;
            }
            let lights_due = due && !print.lights.is_empty();
            if !lights_due && !changed {
                return;
            }
            let start = *self.lit_since.get_or_insert(now);
            let elapsed = now.saturating_duration_since(start);
            let interval = print.pulse_interval();
            let tick = |time: Instant| {
                time.saturating_duration_since(start).as_millis() / interval.as_millis()
            };
            let current = tick(now);
            let pulse = current as f32 * interval.as_secs_f32();
            let ambient = redraw || self.light_frame.is_none_or(|last| tick(last) != current);
            for tile in &mut self.tiles {
                tile.refresh(print, elapsed.as_secs_f32(), pulse, ambient, lights_due);
            }
            if lights_due {
                self.light_frame = Some(now);
            }
        }
    }
}

impl Reader {
    pub fn enable_book(&mut self, requested: bool) -> bool {
        if !requested {
            self.font_coverage = None;
        }
        let enabled = requested
            && *self.font_coverage.get_or_insert_with(|| {
                self.document
                    .blocks
                    .iter()
                    .flat_map(|b| &b.glyphs)
                    .all(lettering::can_print)
            });
        if self.book.is_some() != enabled {
            self.layout = None;
            self.pictures.page_cell = None;
            self.spread = 1;
            self.book = enabled.then(Book::default);
        }
        enabled
    }

    pub(super) fn click_margin(&mut self, x: u16, y: u16) {
        let margin = (self.area.width / (11 * self.spread as u16)).max(1);
        if self.area.contains((x, y).into()) {
            if x < self.area.left() + margin {
                self.turn(false, 1);
            } else if x >= self.area.right() - margin {
                self.turn(true, 1);
            }
        }
    }

    pub(super) fn render_arcane(&mut self, frame: &mut Frame, view: View) {
        if view.area.is_empty() {
            return;
        }
        let mut bounds = view.area;
        bounds.height -= Self::status_rows(bounds);
        let spread = Spread::fit(
            bounds,
            self.pictures.cell_size(),
            self.settings.max_width,
            view.theme.base_style().bg.unwrap_or_default(),
        );
        let cell = [spread.unit(), spread.leading()].map(f64::from);
        if self.spread != spread.leaves || self.pictures.page_cell != Some(cell) {
            self.pictures.page_cell = Some(cell);
            self.spread = spread.leaves;
            self.layout = None;
        }
        self.reflow(spread.columns, spread.rows);
        if self.area != spread.area {
            self.link_cursor = None;
            self.area = spread.area;
        }
        if view.focused && self.link_anchor.is_none() && self.pictures.pending().is_none() {
            self.pin_link();
        }

        let mut book = self.book.take().unwrap();
        book.paint(
            self,
            spread,
            self.selected.filter(|_| view.focused),
            Instant::now(),
        );
        self.hits.clone_from(&book.printed.as_ref().unwrap().hits);
        let preview = self.pictures.frame(&Target::Linked, None);
        if preview.is_none() {
            self.spread_text(frame, spread);
        }
        for tile in &book.tiles {
            frame.render_widget(&tile.image, tile.area);
        }
        if let Some(image) = preview {
            // Keep the full-size preview in terminal coordinates, above the curved leaves.
            let area =
                myr_app_picture::fit_to_pane(bounds, image.size(), self.pictures.cell_size());
            clear_overlay(frame, area, Placement::Fill);
            frame.render_widget(
                Paragraph::new(self.page_text(self.page)).wrap(Wrap { trim: false }),
                area,
            );
            frame.render_widget(image, area);
        }
        self.book = Some(book);
    }

    fn spread_text(&self, frame: &mut Frame, spread: Spread) {
        // Proportional lines can contain more letters than the cells beneath them.
        // Use the whole leaf for the text captured by terminal tools.
        let width = spread.area.width / spread.leaves as u16;
        for (leaf, page) in self.visible_pages().enumerate() {
            let area = Rect {
                x: spread.area.x + leaf as u16 * width,
                width: width.saturating_sub(1),
                ..spread.area
            };
            frame.render_widget(
                Paragraph::new(self.page_text(page)).wrap(Wrap { trim: false }),
                area,
            );
        }
    }
}

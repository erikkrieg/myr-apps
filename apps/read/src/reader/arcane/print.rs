use super::{
    Canvas, Print, Reader, Rgb,
    art::{self, BRASS, SEPIA, blend, mix, star, stroke},
    curve::Mesh,
    glow::Glow,
    illustration::{self, Illustration},
    lettering::Face,
    measure,
    plate::{HEADING as WINE, INK},
};
use crate::document::{Band, Document, Glyph, Ink, Line};
use myr::{
    graphics::Image,
    render::{Color, Rect},
    theme::{BuiltinTheme, Theme},
};

struct Press<'a> {
    surface: Canvas,
    mesh: &'a Mesh,
    hits: Vec<(usize, Rect)>,
    selected: Option<usize>,
    lights: Vec<Glow>,
    illustrations: Vec<Illustration>,
}

pub(super) fn compose(
    reader: &Reader,
    mesh: &Mesh,
    paper: &Canvas,
    selected: Option<usize>,
) -> Print {
    let spread = mesh.spread;
    let mut press = Press {
        surface: paper.clone(),
        mesh,
        hits: Vec::new(),
        selected,
        lights: Vec::new(),
        illustrations: Vec::new(),
    };
    if !reader.pictures.viewing_image() {
        for leaf in 0..spread.leaves {
            press.page(reader, leaf);
        }
    }
    for light in &mut press.lights {
        light.illuminate(&press.surface, paper, spread.em());
    }
    Print {
        image: press.surface.into_image(),
        selected,
        page: reader.page,
        hits: press.hits,
        lights: press.lights,
        illustrations: press.illustrations,
    }
}

impl Press<'_> {
    fn page(&mut self, reader: &Reader, leaf: usize) {
        let g = self.mesh.spread;
        let page = reader.page + leaf;
        let center = g.center(leaf) as f32;
        let left = center - g.measure() / 2.;
        let Some(lines) = reader.layout.as_ref().unwrap().pages.get(page) else {
            art::astrolabe(
                &mut self.surface,
                center,
                g.height as f32 * 0.48,
                g.measure() * 0.287,
                0.88,
            );
            return;
        };
        let em = g.em();
        let foot = g.foot();
        let numeral = (page + 1).to_string();
        let size = em.min(g.height as f32 * 0.035);
        Face::Roman.center(
            &mut self.surface,
            &numeral,
            center,
            foot + size * 0.31,
            size * 0.92,
            SEPIA,
        );
        let mut y = g.top();
        for line in lines.iter().filter(|l| l.rows > 0) {
            let advance = line.height() * g.leading();
            if let Some(band) = line.band {
                let (color, amount) = match band {
                    Band::TableHeader => (WINE, 0.23),
                    Band::TableRow => (SEPIA, 0.11),
                    Band::CodeBlock => (SEPIA, 0.14),
                };
                for py in y.round() as i32..(y + advance).round() as i32 {
                    for x in (left - 0.33 * em) as i32..(left + g.measure() + 0.33 * em) as i32 {
                        blend(&mut self.surface, x, py, color, amount);
                    }
                }
            }
            for placement in line.placements(&reader.document) {
                let rect = placement.area;
                let x = left + f32::from(rect.x) * g.unit();
                let py = y + f32::from(rect.y) * g.leading();
                let w = f32::from(rect.width) * g.unit();
                let h = f32::from(rect.height) * g.leading();
                let chosen = placement.link.is_some() && placement.link == self.selected;
                if let Some(pixels) = reader.pictures.pixels(placement.target) {
                    let [ix, iy, iw, ih] = self.picture([x, py, w, h], pixels, chosen);
                    if let Some(link) = placement.link {
                        self.mesh.hits(link, ix, iy, iw, ih, &mut self.hits);
                        if reader.pictures.animated(placement.target) {
                            let area = Rect::new(ix as u16, iy as u16, iw as u16, ih as u16);
                            self.illustrations.push(Illustration::new(
                                placement.target,
                                link,
                                area,
                            ));
                        }
                    }
                } else {
                    if let Some(link) = placement.link {
                        self.mesh.hits(link, x, py, w, h, &mut self.hits);
                    }
                    let text = placement.alt;
                    let size = (em * w / Face::Italic.width(&text, em)).min(em);
                    Face::Italic.center(
                        &mut self.surface,
                        &text,
                        x + w / 2.,
                        py + h / 2.,
                        size,
                        SEPIA,
                    );
                }
            }
            self.text(line, &reader.document, center, y, page == 0 && y == g.top());
            y += advance;
        }
        let space = foot - y;
        if space > g.leading() * 5. {
            let radius = (space * 0.33).min(g.measure() * 0.228);
            art::astrolabe(&mut self.surface, center, y + 0.45 * space, radius, 0.75);
        }
    }

    fn text(&mut self, line: &Line, doc: &Document, center: f32, y: f32, first_line: bool) {
        let g = self.mesh.spread;
        let em = g.em();
        let left = center - g.measure() / 2.;
        let base = y + g.leading() * 0.5 + em * 0.25;
        if matches!(line.band, Some(Band::CodeBlock)) {
            self.code(line, doc, left, base);
            return;
        }

        let heading = line.heading_length_at_start(doc);
        for (column, glyphs) in line.positioned_text(doc, measure) {
            if glyphs.is_empty() {
                continue;
            }
            let title = first_line && heading == Some(glyphs.len());
            let mut x = left + column as f32 * g.unit();
            let mut scale = 1.;
            if heading.is_some() {
                let length = glyphs.iter().map(measure).sum::<f32>() * g.unit();
                if title {
                    scale = (g.measure() / length.max(1.)).min(1.22);
                    x = center - length * scale / 2.;
                } else {
                    x += (g.measure() - length).clamp(0., em * 0.77);
                    star(
                        &mut self.surface,
                        x - em * 0.53,
                        base - em * 0.36,
                        em * 0.25,
                        BRASS,
                        1.,
                    );
                }
            }
            self.text_part(glyphs, x, y, base, scale);
            if title {
                self.title_rule(center, base + em * 1.13);
            }
        }
    }

    fn code(&mut self, line: &Line, doc: &Document, left: f32, base: f32) {
        let unit = self.mesh.spread.unit();
        let size = Face::Mono.size(unit);
        let mut colors = line
            .code(doc, Theme::builtin(BuiltinTheme::CatppuccinLatte, true))
            .into_iter()
            .flat_map(|line| line.spans)
            .flat_map(|span| {
                let color = match span.style.fg {
                    Some(Color::Rgb(r, g, b)) => mix([r, g, b], INK, 0.30),
                    _ => INK,
                };
                std::iter::repeat_n(color, span.content.len())
            });

        // Syntax spans color source bytes. Only the original graphemes advance the pen.
        let mut column = usize::from(line.hanging_indent);
        for glyph in line.glyphs(doc) {
            let color = colors.nth(glyph.text.len() - 1).unwrap_or(INK);
            let x = left + column as f32 * unit;
            Face::Mono.write(&mut self.surface, &glyph.text, x, base, size, color);
            column += usize::from(glyph.width);
        }
    }

    fn text_part(&mut self, glyphs: &[Glyph], mut x: f32, y: f32, base: f32, scale: f32) {
        let g = self.mesh.spread;
        let em = g.em();
        let unit = g.unit() * scale;
        for run in glyphs.chunk_by(|a, b| a.link == b.link) {
            let link = run[0].link;
            let chosen = link.is_some() && link == self.selected;
            if let Some(id) = link {
                let w = run.iter().map(measure).sum::<f32>() * unit;
                self.mesh.hits(id, x, y, w, g.leading(), &mut self.hits);
            }
            let mut light = Vec::new();
            for glyph in run {
                let color = match (link, chosen, glyph.ink) {
                    (Some(_), true, _) => [12, 61, 131],
                    (Some(_), false, _) => [28, 60, 115],
                    (_, _, Ink::Heading) => WINE,
                    (_, _, Ink::Code) => [100, 43, 45],
                    (_, _, Ink::Muted | Ink::Rule) => SEPIA,
                    _ if glyph.bold => [57, 25, 14],
                    _ => INK,
                };
                let face = Face::for_glyph(glyph);
                let font_size = face.size(unit);
                let baseline = if face == Face::Script {
                    base + em * (0.12 + 0.24 * (scale - 1.))
                } else {
                    base
                };
                let w = measure(glyph) * unit;
                if matches!(glyph.text.as_str(), "▸ " | "▾ " | "▸" | "▾") {
                    self.chevron(x, base, glyph.text.starts_with('▾'), color);
                } else if glyph.ink == Ink::Rule || glyph.text == "─" {
                    self.rule(&glyph.text, x, y);
                } else if link.is_some() {
                    face.raster(&glyph.text, x, baseline, font_size, |px, py, a| {
                        light.push((px, py, a))
                    });
                } else if glyph.bold && face == Face::Roman {
                    face.raster(&glyph.text, x, baseline, font_size, |px, py, a| {
                        blend(&mut self.surface, px, py, color, a);
                        blend(
                            &mut self.surface,
                            px + 1,
                            py,
                            color,
                            a * (em * 0.024).min(1.),
                        );
                    });
                } else {
                    face.write(
                        &mut self.surface,
                        &glyph.text,
                        x,
                        baseline,
                        font_size,
                        color,
                    );
                }
                if glyph.strike {
                    stroke(
                        &mut self.surface,
                        [x, base - em * 0.25],
                        [x + w, base - em * 0.25],
                        1.,
                        color,
                        0.86,
                    );
                }
                x += w;
            }
            if !light.is_empty() {
                self.lights
                    .push(Glow::print(&mut self.surface, chosen, &light));
            }
        }
    }

    fn rule(&mut self, text: &str, x: f32, y: f32) {
        let g = self.mesh.spread;
        for (col, c) in text.chars().enumerate() {
            let x = x + col as f32 * g.unit();
            if matches!(c, '│' | '┼') {
                let center = x + g.unit() / 2.;
                stroke(
                    &mut self.surface,
                    [center, y],
                    [center, y + g.leading()],
                    1.,
                    SEPIA,
                    0.65,
                );
            }
            if matches!(c, '─' | '┼') {
                let center = y + g.leading() / 2.;
                stroke(
                    &mut self.surface,
                    [x, center],
                    [x + g.unit(), center],
                    1.,
                    SEPIA,
                    0.8,
                );
            }
        }
    }

    fn title_rule(&mut self, center: f32, y: f32) {
        let g = self.mesh.spread;
        let em = g.em();
        for sign in [-1., 1.] {
            stroke(
                &mut self.surface,
                [center + sign * em * 0.45, y],
                [center + sign * g.measure() * 0.27, y],
                1.,
                BRASS,
                0.8,
            );
        }
        star(&mut self.surface, center, y, em * 0.23, WINE, 1.);
    }

    fn chevron(&mut self, x: f32, base: f32, open: bool, color: Rgb) {
        let unit = self.mesh.spread.unit();
        let tip = [
            x + unit * if open { 0.43 } else { 0.77 },
            base - unit * if open { 0.09 } else { 0.58 },
        ];
        for sign in [-1., 1.] {
            let end = if open {
                [tip[0] + sign * unit * 0.45, tip[1] - unit * 0.46]
            } else {
                [tip[0] - unit * 0.46, tip[1] + sign * unit * 0.46]
            };
            stroke(&mut self.surface, tip, end, unit * 0.24, color, 1.);
        }
    }

    fn picture(&mut self, [x, y, w, h]: [f32; 4], image: &Image, selected: bool) -> [f32; 4] {
        let [sw, sh] = image.size();
        let scale = ((w - 4.) / sw as f32).min((h - 4.) / sh as f32).max(0.);
        let [width, height] = [sw, sh].map(|d| (scale * d as f32).floor().max(1.) as i32);
        let left = (x + (w - width as f32) * 0.5) as i32;
        let top = (y + (h - height as f32) * 0.5) as i32;
        let scaled = illustration::resize(image, width as u32, height as u32);
        for j in -2..height + 2 {
            for i in -2..width + 2 {
                if i >= 0 && j >= 0 && i < width && j < height {
                    self.surface
                        .set(left + i, top + j, scaled[(i as u32, j as u32)].0);
                } else if selected {
                    self.surface.set(left + i, top + j, [10, 127, 132]);
                }
            }
        }
        [left as f32, top as f32, width as f32, height as f32]
    }
}

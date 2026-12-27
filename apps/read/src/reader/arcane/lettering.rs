use super::{Canvas, Rgb, art::blend, plate};
use crate::document::{Glyph, Ink};
use std::{cell::RefCell, sync::LazyLock};
use swash::{
    Charmap, FontRef, GlyphId, NormalizedCoord,
    proxy::MetricsProxy,
    scale::{Render, ScaleContext, Source, image::Image},
    zeno::Vector,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Face {
    Roman,
    Script,
    Italic,
    Mono,
    Fallback,
}

struct Typeface {
    font: FontRef<'static>,
    chars: Charmap<'static>,
    metrics: MetricsProxy,
    coords: Vec<NormalizedCoord>,
}

impl Typeface {
    fn new(bytes: &'static [u8], settings: &[(&str, f32)]) -> Self {
        let font = FontRef::from_index(bytes, 0).expect("embedded typeface");
        Self {
            font,
            chars: font.charmap(),
            metrics: MetricsProxy::from_font(&font),
            coords: font.variations().normalized_coords(settings).collect(),
        }
    }

    fn advance(&self, glyph: GlyphId, em: f32) -> f32 {
        self.metrics
            .materialize_glyph_metrics(&self.font, &self.coords)
            .scale(em)
            .advance_width(glyph)
    }

    fn mask(&self, glyph: GlyphId, em: f32, x: f32, baseline: f32) -> Option<Image> {
        thread_local! {
            static SCALER: RefCell<ScaleContext> = RefCell::new(ScaleContext::new());
        }
        SCALER.with_borrow_mut(|context| {
            let mut scaler = context
                .builder(self.font)
                .size(em)
                .normalized_coords(&self.coords)
                .build();
            // Outlines use an upward Y axis, opposite the canvas.
            Render::new(&[Source::Outline])
                .offset(Vector::new(x.fract(), -baseline.fract()))
                .render(&mut scaler, glyph)
        })
    }
}

static FONTS: LazyLock<[Typeface; 5]> = LazyLock::new(|| {
    [
        Typeface::new(include_bytes!("fonts/IMFeENrm28P.ttf"), &[]),
        Typeface::new(include_bytes!("fonts/Italianno-Regular.ttf"), &[]),
        Typeface::new(include_bytes!("fonts/IMFeENit28P.ttf"), &[]),
        Typeface::new(include_bytes!("fonts/Inconsolata.ttf"), &[("wght", 550.)]),
        Typeface::new(include_bytes!("fonts/Charm-Regular.ttf"), &[]),
    ]
});

impl Face {
    pub fn for_glyph(g: &Glyph) -> Self {
        match g.ink {
            Ink::Heading => Self::Script,
            Ink::Code | Ink::Rule => Self::Mono,
            _ if g.italic || g.ink == Ink::Muted => Self::Italic,
            _ => Self::Roman,
        }
    }

    pub fn size(self, unit: f32) -> f32 {
        let em = unit * (plate::EM / plate::CELL);
        match self {
            Self::Mono => unit / self.width("0", 1.),
            Self::Script => em * 1.62,
            _ => em,
        }
    }

    fn resolve(self, c: char) -> Option<(&'static Typeface, GlyphId)> {
        [self, Self::Roman, Self::Fallback, Self::Mono]
            .into_iter()
            .find_map(|face| {
                let font = &FONTS[face as usize];
                let glyph = font.chars.map(c);
                (glyph != 0).then_some((font, glyph))
            })
    }

    fn glyph(self, c: char) -> (&'static Typeface, GlyphId) {
        self.resolve(c)
            .unwrap_or_else(|| Self::Mono.resolve('?').expect("missing fallback glyph"))
    }

    pub fn width(self, text: &str, em: f32) -> f32 {
        text.chars()
            .map(|c| {
                let (font, glyph) = self.glyph(c);
                font.advance(glyph, em)
            })
            .sum()
    }

    pub fn write(self, canvas: &mut Canvas, text: &str, x: f32, baseline: f32, em: f32, ink: Rgb) {
        self.raster(text, x, baseline, em, |px, py, a| {
            blend(canvas, px, py, ink, a)
        });
    }

    pub fn raster(
        self,
        text: &str,
        x: f32,
        baseline: f32,
        em: f32,
        mut paint: impl FnMut(i32, i32, f32),
    ) {
        let mut pen = x;
        for c in text.chars() {
            let (font, glyph) = self.glyph(c);
            if !c.is_whitespace()
                && let Some(mask) = font.mask(glyph, em, pen, baseline)
                && mask.placement.width > 0
            {
                let left = pen as i32 + mask.placement.left;
                let top = baseline as i32 - mask.placement.top;
                for (y, row) in mask
                    .data
                    .chunks_exact(mask.placement.width as usize)
                    .enumerate()
                {
                    for (x, &alpha) in row.iter().enumerate() {
                        if alpha != 0 {
                            paint(left + x as i32, top + y as i32, f32::from(alpha) / 255.);
                        }
                    }
                }
            }
            pen += font.advance(glyph, em);
        }
    }

    pub fn center(
        self,
        canvas: &mut Canvas,
        text: &str,
        center: f32,
        baseline: f32,
        em: f32,
        ink: Rgb,
    ) {
        self.write(
            canvas,
            text,
            center - self.width(text, em) / 2.,
            baseline,
            em,
            ink,
        );
    }
}

pub(super) fn can_print(g: &Glyph) -> bool {
    g.text.is_ascii()
        || g.text.chars().all(|c| {
            c.is_ascii() || matches!(c, '▸' | '▾' | '─') || Face::for_glyph(g).resolve(c).is_some()
        })
}

pub(super) fn advance(g: &Glyph) -> f32 {
    let face = Face::for_glyph(g);
    if face == Face::Mono || matches!(g.text.as_str(), "▸ " | "▾ " | "  " | "▸" | "▾" | "─")
    {
        return f32::from(g.width);
    }
    face.width(&g.text, face.size(1.))
}

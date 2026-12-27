use super::{Canvas, Rgb, art::blend, plate};
use crate::document::{Glyph, Ink};
use ab_glyph::{Font, FontRef, ScaleFont, VariableFont, point};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Face {
    Roman,
    Script,
    Italic,
    Mono,
    Fallback,
}

static FONTS: LazyLock<[FontRef<'static>; 5]> = LazyLock::new(|| {
    let load = |bytes| FontRef::try_from_slice(bytes).expect("embedded typeface");
    let mut mono = load(include_bytes!("fonts/Inconsolata.ttf"));
    mono.set_variation(b"wght", 550.);
    [
        load(include_bytes!("fonts/IMFeENrm28P.ttf")),
        load(include_bytes!("fonts/Italianno-Regular.ttf")),
        load(include_bytes!("fonts/IMFeENit28P.ttf")),
        mono,
        load(include_bytes!("fonts/Charm-Regular.ttf")),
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

    fn font(self) -> &'static FontRef<'static> {
        &FONTS[self as usize]
    }

    fn scale(self, em: f32) -> f32 {
        let font = self.font();
        em * font.height_unscaled() / font.units_per_em().unwrap()
    }

    fn resolve(self, c: char) -> (Self, char) {
        if self.font().glyph_id(c).0 != 0 {
            return (self, c);
        }
        for fallback in [Self::Roman, Self::Fallback, Self::Mono] {
            if fallback.font().glyph_id(c).0 != 0 {
                return (fallback, c);
            }
        }
        (Self::Mono, '?')
    }

    pub fn width(self, text: &str, em: f32) -> f32 {
        text.chars()
            .map(|c| {
                let (face, c) = self.resolve(c);
                let font = face.font();
                font.h_advance_unscaled(font.glyph_id(c)) * em / font.units_per_em().unwrap()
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
        let mut pen = point(x, baseline);
        for c in text.chars() {
            let (face, c) = self.resolve(c);
            let font = face.font().as_scaled(face.scale(em));
            let glyph = font.glyph_id(c);
            if !c.is_whitespace()
                && let Some(outline) =
                    font.outline_glyph(glyph.with_scale_and_position(font.scale(), pen))
            {
                let bounds = outline.px_bounds();
                outline.draw(|px, py, amount| {
                    if amount < 1. / 255. {
                        return;
                    }
                    paint(
                        bounds.min.x as i32 + px as i32,
                        bounds.min.y as i32 + py as i32,
                        amount,
                    )
                });
            }
            pen.x += font.h_advance(glyph);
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
            c.is_ascii() || matches!(c, '▸' | '▾' | '─') || Face::for_glyph(g).resolve(c).1 == c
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

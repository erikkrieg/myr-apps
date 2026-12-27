use super::{FILE_LIMIT, PreviewMode, sandbox};
use image::ImageFormat;
use myr::{
    graphics::{Graphic, Image},
    render::{Frame, Paragraph, Rect},
    terminal,
    theme::Role,
    widget::View,
};
use std::{
    fs::File,
    io::{self, Read},
};

pub(super) const SIDE: u32 = 16_384;
// Source and thumbnail dimensions (four little-endian u16s), then an animation flag.
pub(super) const HEADER_LEN: usize = 9;

pub struct Picture {
    pub label: String,
    pub pixels: Option<Image>,
    pub animated: bool,
}

pub(super) fn format(prefix: &[u8]) -> Option<(ImageFormat, &'static str)> {
    // Only compare signatures here. Even the dimensions and EXIF data need a sandbox.
    if prefix.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some((ImageFormat::Png, "PNG"))
    } else if prefix.starts_with(b"\xff\xd8\xff") {
        Some((ImageFormat::Jpeg, "JPEG"))
    } else if prefix.starts_with(b"GIF87a") || prefix.starts_with(b"GIF89a") {
        Some((ImageFormat::Gif, "GIF"))
    } else if prefix.starts_with(b"RIFF") && prefix.get(8..12) == Some(b"WEBP") {
        Some((ImageFormat::WebP, "WebP"))
    } else {
        None
    }
}

pub(super) fn read(
    decoder: crate::Decoder,
    file: File,
    mut bytes: Vec<u8>,
    name: &str,
    mode: PreviewMode,
) -> io::Result<Picture> {
    if mode != PreviewMode::Metadata {
        read_remaining(file, &mut bytes)?;
    }
    let reply = sandbox::request(decoder, &bytes, mode)?;
    from_reply(name, mode, reply)
}

pub(super) fn read_remaining(file: File, bytes: &mut Vec<u8>) -> io::Result<()> {
    if file.metadata()?.len() > FILE_LIMIT {
        return Err(too_large("16 MiB file"));
    }
    // The file can grow between the metadata check and this read.
    file.take(FILE_LIMIT + 1 - bytes.len() as u64)
        .read_to_end(bytes)?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(too_large("16 MiB file"));
    }
    Ok(())
}

pub(super) fn too_large(limit: &str) -> io::Error {
    io::Error::other(format!("Image exceeds preview limits ({limit})."))
}

pub(super) fn from_reply(name: &str, mode: PreviewMode, mut reply: Vec<u8>) -> io::Result<Picture> {
    let invalid = || io::Error::other("Invalid image preview response.");
    let Some(header) = reply.first_chunk::<HEADER_LEN>() else {
        return Err(invalid());
    };
    let [width, height, w, h] =
        [0, 2, 4, 6].map(|i| u32::from(u16::from_le_bytes([header[i], header[i + 1]])));
    let animated = match header[8] {
        0 => false,
        1 if name == "GIF" && mode != PreviewMode::Metadata => true,
        _ => return Err(invalid()),
    };
    if mode == PreviewMode::Metadata && reply.len() == HEADER_LEN && [width, height, w, h] == [0; 4]
    {
        return Ok(Picture {
            label: format!("{name} image"),
            pixels: None,
            animated: false,
        });
    }
    if !(1..=SIDE).contains(&width) || !(1..=SIDE).contains(&height) {
        return Err(invalid());
    }
    let pixels = if mode != PreviewMode::Metadata {
        if !(1..=width.min(mode.edge())).contains(&w) || !(1..=height.min(mode.edge())).contains(&h)
        {
            return Err(invalid());
        }
        reply.drain(..HEADER_LEN);
        Some(Image::rgb(w, h, reply).ok_or_else(invalid)?)
    } else if w == 0 && h == 0 && reply.len() == HEADER_LEN {
        None
    } else {
        return Err(invalid());
    };
    Ok(Picture {
        label: format!("{name} · {width} × {height}"),
        pixels,
        animated,
    })
}

pub struct PictureView<'a> {
    pub picture: &'a Picture,
    pub graphics: bool,
}

impl myr::Widget for PictureView<'_> {
    type Settings = myr::text::TextSettings;
    type Message = std::convert::Infallible;

    fn configure(&mut self, _: &Self::Settings) {}

    fn render(&mut self, frame: &mut Frame, view: View) {
        let pixels = self.picture.pixels.as_ref().filter(|_| self.graphics);
        let area = match pixels {
            Some(image) => fit(view.area, image.size(), cell_size()),
            None => Rect {
                y: view.area.y + view.area.height.saturating_sub(1) / 2,
                height: view.area.height.min(1),
                ..view.area
            },
        };
        let summary =
            Paragraph::new(view.theme.line(self.picture.label.clone(), Role::Muted)).centered();
        let picture = Graphic::new(summary).image(|| pixels.cloned());
        frame.render_widget(picture, area);
    }
}

pub fn cell_size() -> [f64; 2] {
    if let Ok(size) = terminal::window_size()
        && size.width > 0
        && size.height > 0
        && size.rows > 0
        && size.columns > 0
    {
        return [
            f64::from(size.width) / f64::from(size.columns),
            f64::from(size.height) / f64::from(size.rows),
        ];
    }
    [10., 20.]
}

/// Centre a preview at up to its native pixel size.
pub fn fit(area: Rect, size: [u32; 2], cell: [f64; 2]) -> Rect {
    fit_with_limit(area, size, cell, 1.)
}

/// Use the largest centred rectangle that preserves the image's aspect ratio.
pub fn fit_to_pane(area: Rect, size: [u32; 2], cell: [f64; 2]) -> Rect {
    fit_with_limit(area, size, cell, f64::INFINITY)
}

fn fit_with_limit(
    area: Rect,
    [width, height]: [u32; 2],
    [cw, ch]: [f64; 2],
    max_scale: f64,
) -> Rect {
    if area.is_empty() {
        return area;
    }
    let cols = f64::from(width) / cw;
    let rows = f64::from(height) / ch;
    let scale = (f64::from(area.width) / cols)
        .min(f64::from(area.height) / rows)
        .min(max_scale);
    let w = ((cols * scale).round() as u16).clamp(1, area.width);
    let h = ((rows * scale).round() as u16).clamp(1, area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage, metadata::Orientation,
};
use myr::{
    graphics::{Graphic, Image},
    render::{Frame, Paragraph, Rect},
    terminal,
    theme::Role,
    widget::View,
};
use std::{
    fs::File,
    io::{self, Cursor, Read},
};
use zune_jpeg::{JpegDecoder, JpegScale, zune_core::bytestream::ZCursor};

const FILE_LIMIT: u64 = 16 * 1024 * 1024;
const DECODE_LIMIT: u64 = 96 * 1024 * 1024;
const PIXEL_LIMIT: u64 = 24_000_000;
// Progressive JPEGs keep coefficients for the whole source even at reduced resolution.
const JPEG_SOURCE_LIMIT: u64 = 64_000_000;
const THUMBNAIL_EDGE: u32 = 1280;

pub struct Picture {
    pub label: String,
    pub pixels: Option<Image>,
}

pub(super) fn format(prefix: &[u8]) -> Option<(ImageFormat, &'static str)> {
    let format = image::guess_format(prefix).ok()?;
    let name = match format {
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::WebP => "WebP",
        ImageFormat::Png => "PNG",
        ImageFormat::Gif => "GIF",
        _ => return None,
    };
    Some((format, name))
}

pub(super) fn read(
    file: File,
    mut bytes: Vec<u8>,
    (format, name): (ImageFormat, &str),
    graphics: bool,
) -> io::Result<Picture> {
    if graphics {
        if file.metadata()?.len() > FILE_LIMIT {
            return Err(too_large("16 MiB file"));
        }
        // The file can grow between the metadata check and this read.
        file.take(FILE_LIMIT + 1 - bytes.len() as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > FILE_LIMIT {
            return Err(too_large("16 MiB file"));
        }
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(DECODE_LIMIT);
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    reader.limits(limits);
    let mut decoder = match reader.into_decoder() {
        Ok(decoder) => decoder,
        // Text mode only looks at the prefix. Some headers extend past it.
        Err(_) if !graphics => {
            return Ok(Picture {
                label: format!("{name} image"),
                pixels: None,
            });
        }
        Err(error) => return Err(decode_error(error)),
    };
    let (mut width, mut height) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    let label = format!("{name} · {width} × {height}");
    if !graphics {
        return Ok(Picture {
            label,
            pixels: None,
        });
    }
    let mut image = if let Some(scale) = preview_scale(format, width, height)? {
        // Release the image reader's copy of the compressed file before decoding.
        drop(decoder);
        reduced_jpeg(&bytes, scale)?
    } else {
        if decoder.total_bytes() > DECODE_LIMIT {
            return Err(too_large("96 MiB decoded pixels"));
        }
        DynamicImage::from_decoder(decoder).map_err(decode_error)?
    };
    drop(bytes);
    if image.width().max(image.height()) > THUMBNAIL_EDGE {
        image = image.thumbnail(THUMBNAIL_EDGE, THUMBNAIL_EDGE);
    }
    image.apply_orientation(orientation);
    let pixels = opaque(image).ok_or_else(|| io::Error::other("Empty image"))?;
    Ok(Picture {
        label,
        pixels: Some(pixels),
    })
}

pub(super) fn preview_scale(
    format: ImageFormat,
    width: u32,
    height: u32,
) -> io::Result<Option<JpegScale>> {
    let source_pixels = u64::from(width) * u64::from(height);
    if format != ImageFormat::Jpeg {
        if source_pixels > PIXEL_LIMIT {
            return Err(too_large("24 MP full-resolution image"));
        }
        return Ok(None);
    }
    if source_pixels > JPEG_SOURCE_LIMIT {
        return Err(too_large("64 MP JPEG source"));
    }
    let edge = width.max(height) as usize;
    Ok([JpegScale::Eighth, JpegScale::Quarter, JpegScale::Half]
        .into_iter()
        .find(|scale| edge / scale.denominator() >= THUMBNAIL_EDGE as usize))
}

fn reduced_jpeg(bytes: &[u8], scale: JpegScale) -> io::Result<DynamicImage> {
    let mut decoder = JpegDecoder::new(ZCursor::new(bytes));
    decoder.decode_headers().map_err(|_| invalid_image())?;
    let (width, height) = decoder.scaled_dimensions(scale).ok_or_else(invalid_image)?;
    let size = decoder
        .scaled_output_buffer_size(scale)
        .ok_or_else(invalid_image)?;
    if size as u64 > DECODE_LIMIT {
        return Err(too_large("96 MiB decoded pixels"));
    }
    let mut rgb = vec![0; size];
    decoder
        .decode_scaled_into(scale, &mut rgb)
        .map_err(|_| invalid_image())?;
    RgbImage::from_raw(width as u32, height as u32, rgb)
        .map(DynamicImage::ImageRgb8)
        .ok_or_else(invalid_image)
}

fn too_large(limit: &str) -> io::Error {
    io::Error::other(format!("Image exceeds preview limits ({limit})."))
}

fn invalid_image() -> io::Error {
    io::Error::other("Cannot decode this image. It may be incomplete or damaged.")
}

fn decode_error(error: image::ImageError) -> io::Error {
    match error {
        image::ImageError::Limits(error) => match error.kind() {
            image::error::LimitErrorKind::DimensionError => too_large("16,384 px per side"),
            _ => too_large("96 MiB decoded pixels"),
        },
        _ => invalid_image(),
    }
}

fn opaque(image: DynamicImage) -> Option<Image> {
    if !image.color().has_alpha() {
        return Image::rgb(image.width(), image.height(), image.into_rgb8().into_raw());
    }
    let rgba = image.into_rgba8();
    Image::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, alpha] = rgba.get_pixel(x, y).0;
        let alpha = u16::from(alpha);
        let tile = if (x / 12 + y / 12) % 2 == 0 { 212 } else { 240 };
        [r, g, b].map(|v| ((u16::from(v) * alpha + tile * (255 - alpha) + 127) / 255) as u8)
    })
}

impl Picture {
    pub fn render(&self, frame: &mut Frame, view: View, graphics: bool) {
        let pixels = self.pixels.as_ref().filter(|_| graphics);
        let area = match pixels {
            Some(image) => fit(view.area, image.size(), cell_size()),
            None => Rect {
                y: view.area.y + view.area.height.saturating_sub(1) / 2,
                height: view.area.height.min(1),
                ..view.area
            },
        };
        let summary = Paragraph::new(view.theme.line(self.label.clone(), Role::Muted)).centered();
        let picture = Graphic::new(summary).image(|| pixels.cloned());
        frame.render_widget(picture, area);
    }
}

fn cell_size() -> [f64; 2] {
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

pub(super) fn fit(area: Rect, [width, height]: [u32; 2], [cw, ch]: [f64; 2]) -> Rect {
    if area.is_empty() {
        return area;
    }
    let cols = f64::from(width) / cw;
    let rows = f64::from(height) / ch;
    let scale = (f64::from(area.width) / cols)
        .min(f64::from(area.height) / rows)
        .min(1.);
    let w = ((cols * scale).round() as u16).clamp(1, area.width);
    let h = ((rows * scale).round() as u16).clamp(1, area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

use super::{
    BUFFER, DAMAGED, DIMENSIONS, JPEG_PIXELS, OUT_OF_MEMORY, PIXELS, PreviewMode, picture,
};
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage, metadata::Orientation,
};
use picture::SIDE;
use std::io::{Cursor, ErrorKind};
use zune_jpeg::{JpegDecoder, JpegScale, zune_core::bytestream::ZCursor};

const DECODE_LIMIT: u64 = 96 * 1024 * 1024;
const PIXEL_LIMIT: u64 = 24_000_000;
// Progressive JPEGs keep coefficients for the whole source even at reduced resolution.
const JPEG_SOURCE_LIMIT: u64 = 64_000_000;

pub(super) fn decode(bytes: Vec<u8>, mode: PreviewMode) -> Result<Vec<u8>, i32> {
    let (format, _) = picture::format(&bytes).ok_or(DAMAGED)?;
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    reader.limits(limits());
    let mut decoder = match reader.into_decoder().map_err(decode_error) {
        Ok(decoder) => decoder,
        // Metadata requests only carry a prefix. Some headers extend past it.
        Err(code) if mode == PreviewMode::Metadata && code != OUT_OF_MEMORY => {
            return Ok(header(0, 0, 0, 0));
        }
        Err(code) => return Err(code),
    };
    let (mut width, mut height) = decoder.dimensions();
    if !(1..=SIDE).contains(&width) || !(1..=SIDE).contains(&height) {
        return Err(DIMENSIONS);
    }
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

    if mode == PreviewMode::Metadata {
        return Ok(header(width, height, 0, 0));
    }
    let edge = mode.edge();
    let mut animated = false;
    let mut image = if format == ImageFormat::Gif && super::animation::fits(width, height) {
        drop(decoder);
        let (poster, more) = super::animation::poster(&bytes)?;
        animated = more;
        poster
    } else if let Some(scale) = preview_scale(format, width, height, edge)? {
        drop(decoder);
        reduced_jpeg(&bytes, scale)?
    } else {
        if decoder.total_bytes() > DECODE_LIMIT {
            return Err(BUFFER);
        }
        DynamicImage::from_decoder(decoder).map_err(decode_error)?
    };
    drop(bytes);
    if image.width().max(image.height()) > edge {
        image = image.thumbnail(edge, edge);
    }
    image.apply_orientation(orientation);
    let rgb = opaque(image);
    let mut reply = header(width, height, rgb.width(), rgb.height());
    reply[8] = u8::from(animated);
    reply.extend_from_slice(rgb.as_raw());
    Ok(reply)
}

pub(super) fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    limits.max_alloc = Some(DECODE_LIMIT);
    limits
}

fn header(width: u32, height: u32, w: u32, h: u32) -> Vec<u8> {
    [width, height, w, h]
        .into_iter()
        .flat_map(|value| (value as u16).to_le_bytes())
        .chain([0])
        .collect()
}

pub(super) fn decode_error(error: image::ImageError) -> i32 {
    match error {
        image::ImageError::IoError(error) if error.kind() == ErrorKind::OutOfMemory => {
            OUT_OF_MEMORY
        }
        image::ImageError::Limits(error) => match error.kind() {
            image::error::LimitErrorKind::DimensionError => DIMENSIONS,
            _ => BUFFER,
        },
        _ => DAMAGED,
    }
}

pub(super) fn preview_scale(
    format: ImageFormat,
    width: u32,
    height: u32,
    target_edge: u32,
) -> Result<Option<JpegScale>, i32> {
    let source_pixels = u64::from(width) * u64::from(height);
    if format != ImageFormat::Jpeg {
        if source_pixels > PIXEL_LIMIT {
            return Err(PIXELS);
        }
        return Ok(None);
    }
    if source_pixels > JPEG_SOURCE_LIMIT {
        return Err(JPEG_PIXELS);
    }
    let edge = width.max(height) as usize;
    Ok([JpegScale::Eighth, JpegScale::Quarter, JpegScale::Half]
        .into_iter()
        .find(|scale| edge / scale.denominator() >= target_edge as usize)
        .or_else(|| (source_pixels > PIXEL_LIMIT).then_some(JpegScale::Half)))
}

fn reduced_jpeg(bytes: &[u8], scale: JpegScale) -> Result<DynamicImage, i32> {
    let mut decoder = JpegDecoder::new(ZCursor::new(bytes));
    decoder.decode_headers().map_err(|_| DAMAGED)?;
    let (width, height) = decoder.scaled_dimensions(scale).ok_or(DAMAGED)?;
    let size = decoder.scaled_output_buffer_size(scale).ok_or(DAMAGED)?;
    if size as u64 > DECODE_LIMIT {
        return Err(BUFFER);
    }
    let mut rgb = vec![0; size];
    decoder
        .decode_scaled_into(scale, &mut rgb)
        .map_err(|_| DAMAGED)?;
    RgbImage::from_raw(width as u32, height as u32, rgb)
        .map(DynamicImage::ImageRgb8)
        .ok_or(DAMAGED)
}

pub(super) fn opaque(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let rgba = image.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, alpha] = rgba.get_pixel(x, y).0;
        let alpha = u16::from(alpha);
        let tile = if (x / 12 + y / 12) % 2 == 0 { 212 } else { 240 };
        image::Rgb(
            [r, g, b].map(|v| ((u16::from(v) * alpha + tile * (255 - alpha) + 127) / 255) as u8),
        )
    })
}

use super::{DAMAGED, MOTION_LIMIT, decoder};
use crate::AnimationFrame;
use image::{AnimationDecoder, DynamicImage, Frames, ImageDecoder, codecs::gif::GifDecoder};
use myr::graphics::Image;
use std::{
    io::{self, Cursor, Read, Write},
    time::Duration,
};

// Enforce the same limits on both sides of the sandbox. Even if the reader
// pauses immediately it can never queue more than 135 MB of RGB data.
const MAX_PIXELS: usize = 45_000_000;
const MAX_FRAMES: usize = 240;
const MAX_MILLIS: u32 = 60_000;

pub(super) fn fits(w: u32, h: u32) -> bool {
    (1..=1920).contains(&w) && (1..=1920).contains(&h) && w * h <= 2_100_000
}

struct Budget {
    pixels: usize,
    count: usize,
    millis: u32,
}

impl Budget {
    fn new(w: u32, h: u32) -> Option<Self> {
        if !fits(w, h) {
            return None;
        }
        Some(Self {
            pixels: (w * h) as usize,
            count: 0,
            millis: 0,
        })
    }

    fn allow(&mut self, ms: u16) -> bool {
        self.count += 1;
        self.millis += u32::from(ms);
        ms >= 20
            && self.count <= MAX_FRAMES
            && self.count * self.pixels <= MAX_PIXELS
            && self.millis <= MAX_MILLIS
    }
}

fn frames(bytes: &[u8]) -> Result<((u32, u32), Frames<'_>), i32> {
    let mut gif = GifDecoder::new(Cursor::new(bytes)).map_err(decoder::decode_error)?;
    gif.set_limits(decoder::limits())
        .map_err(decoder::decode_error)?;
    Ok((gif.dimensions(), gif.into_frames()))
}

pub(super) fn poster(bytes: &[u8]) -> Result<(DynamicImage, bool), i32> {
    let (_, mut frames) = frames(bytes)?;
    let first = frames
        .next()
        .ok_or(DAMAGED)?
        .map_err(decoder::decode_error)?;
    let animated = matches!(frames.next(), Some(Ok(_)));
    Ok((DynamicImage::ImageRgba8(first.into_buffer()), animated))
}

// A fixed canvas, followed by (delay in ms, composited RGB) records. A zero
// delay terminates one pass regardless of the GIF's repeat extension.
pub(super) fn send(bytes: &[u8], mut output: impl Write) -> Result<(), i32> {
    let ((w, h), frames) = frames(bytes)?;
    let mut budget = Budget::new(w, h).ok_or(MOTION_LIMIT)?;
    let mut write = |bytes: &[u8]| output.write_all(bytes).map_err(|_| DAMAGED);
    write(&(w as u16).to_le_bytes())?;
    write(&(h as u16).to_le_bytes())?;
    for frame in frames {
        let frame = frame.map_err(decoder::decode_error)?;
        let (n, d) = frame.delay().numer_denom_ms();
        let ms = match n / d {
            0..=10 => 100,
            value => u16::try_from(value).map_err(|_| MOTION_LIMIT)?,
        };
        if !budget.allow(ms) {
            return Err(MOTION_LIMIT);
        }
        let image = decoder::opaque(DynamicImage::ImageRgba8(frame.into_buffer()));
        if image.dimensions() != (w, h) {
            return Err(DAMAGED);
        }
        write(&ms.to_le_bytes())?;
        write(image.as_raw())?;
    }
    write(&[0; 2])
}

fn number(input: &mut impl Read) -> io::Result<u16> {
    let mut bytes = [0; 2];
    input.read_exact(&mut bytes)?;
    Ok(u16::from_le_bytes(bytes))
}

pub(super) fn receive(
    mut input: impl Read,
    mut emit: impl FnMut(AnimationFrame) -> io::Result<()>,
) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid animation response.");
    let (w, h) = (
        u32::from(number(&mut input)?),
        u32::from(number(&mut input)?),
    );
    let mut budget = Budget::new(w, h).ok_or_else(invalid)?;
    loop {
        let ms = number(&mut input)?;
        if ms == 0 {
            if budget.count < 2 || input.read(&mut [0])? != 0 {
                return Err(invalid());
            }
            return Ok(());
        }
        if !budget.allow(ms) {
            return Err(invalid());
        }
        let mut pixels = vec![0; 3 * budget.pixels];
        input.read_exact(&mut pixels)?;
        emit(AnimationFrame {
            image: Image::rgb(w, h, pixels).ok_or_else(invalid)?,
            duration: Duration::from_millis(u64::from(ms)),
        })?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_incomplete_extra_and_unbounded_data_before_display() {
        let valid = [1, 0, 1, 0, 20, 0, 1, 2, 3, 30, 0, 4, 5, 6, 0, 0];
        for end in 0..valid.len() {
            assert!(receive(&valid[..end], |_| Ok(())).is_err());
        }
        let mut too_long = valid.to_vec();
        too_long.push(8);
        assert!(receive(&too_long[..], |_| Ok(())).is_err());
        for header in [
            [0, 0, 1, 0, 20, 0],
            [255, 255, 1, 0, 20, 0],
            [1, 0, 1, 0, 1, 0],
        ] {
            assert!(receive(&header[..], |_| panic!()).is_err());
        }
        let mut tiny = Budget::new(1, 1).unwrap();
        assert!((0..240).all(|_| tiny.allow(100)));
        assert!(!tiny.allow(100));
        let mut big = Budget::new(960, 540).unwrap();
        assert!((0..86).all(|_| big.allow(40)));
        assert!(!big.allow(40));
        let mut slow = Budget::new(1, 1).unwrap();
        assert!(slow.allow(59_900));
        assert!(!slow.allow(200));
    }
}

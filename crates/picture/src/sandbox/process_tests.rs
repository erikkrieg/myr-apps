use super::DEADLINE;
use crate::{DECODER, Preview, PreviewMode};
use image::{ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage, codecs::jpeg::JpegEncoder};
use std::{
    fs,
    io::{self, Write},
    net::TcpListener,
    path::Path,
    time::Duration,
};

fn read(path: &Path, graphics: bool) -> io::Result<Preview> {
    DECODER.preview(fs::File::open(path)?, graphics)
}

fn run(decoder: crate::Decoder, input: &[u8], mode: u8, timeout: Duration) -> io::Result<Vec<u8>> {
    super::run(decoder, input, mode, timeout, &|| Ok(()))
}

#[test]
fn cancelling_a_stalled_preview_releases_the_helper() {
    let cancelled = std::cell::Cell::new(false);
    let check = || {
        if cancelled.get() {
            Err(io::ErrorKind::Interrupted.into())
        } else {
            Ok(())
        }
    };
    let mut helper = super::start(DECODER, &[], b'S', DEADLINE, &check).unwrap();
    cancelled.set(true);
    assert_eq!(
        helper.receive(1).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    drop(helper);
    assert_eq!(run(DECODER, &[], b'P', DEADLINE).unwrap(), [1, 1, 1]);
}

#[test]
fn gif_posters_distinguish_motion_and_playback_ignores_the_repeat_extension() {
    use image::{
        Delay, Frame,
        codecs::gif::{GifEncoder, Repeat},
    };
    let file = tempfile::NamedTempFile::new().unwrap();
    for count in [1, 3] {
        let mut encoder = GifEncoder::new(fs::File::create(file.path()).unwrap());
        encoder.set_repeat(Repeat::Infinite).unwrap();
        for n in 1..=count {
            let buffer = RgbaImage::from_pixel(3, 2, Rgba([n, 0, 0, 255]));
            let delay = Delay::from_numer_denom_ms(40 * u32::from(n), 1);
            encoder
                .encode_frame(Frame::from_parts(buffer, 0, 0, delay))
                .unwrap();
        }
        drop(encoder);
        let Preview::Picture(poster) = read(file.path(), true).unwrap() else {
            panic!()
        };
        assert_eq!(poster.animated, count > 1);
        assert_eq!(poster.pixels.unwrap().pixels()[0], [1, 0, 0]);
    }
    let mut frames = Vec::new();
    DECODER
        .animation(file.reopen().unwrap(), |frame| {
            frames.push((frame.image.pixels()[0][0], frame.duration.as_millis()));
            Ok(())
        })
        .unwrap();
    assert_eq!(frames, [(1, 40), (2, 80), (3, 120)]);
}

#[test]
fn photo_contents_are_the_encoded_file_even_when_preview_is_scaled() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("photo");
    RgbImage::new(1600, 900)
        .save_with_format(&file, ImageFormat::Jpeg)
        .unwrap();
    let contents = || DECODER.contents(fs::read(&file).unwrap(), || Ok(()));
    let myr::clipboard::Content::Jpeg(bytes) = contents().unwrap() else {
        panic!("expected JPEG");
    };
    assert_eq!(bytes, fs::read(&file).unwrap());
    fs::write(&file, b"\xff\xd8\xffbroken").unwrap();
    let error = contents().err().unwrap();
    assert!(error.to_string().contains("Cannot decode"));
}

#[test]
fn preview_uses_the_signature_and_only_decodes_pixels_on_demand() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("picture");
    let mut source = RgbaImage::new(2, 1);
    source.put_pixel(0, 0, Rgba([12, 34, 56, 255]));
    source.put_pixel(1, 0, Rgba([12, 34, 56, 0]));
    source.save_with_format(&file, ImageFormat::Png).unwrap();

    let Preview::Picture(summary) = read(&file, false).unwrap() else {
        panic!("expected image metadata");
    };
    assert_eq!(summary.label, "PNG · 2 × 1");
    assert!(summary.pixels.is_none());
    let Preview::Picture(preview) = read(&file, true).unwrap() else {
        panic!("expected a picture");
    };
    assert_eq!(preview.label, summary.label);
    assert_eq!(preview.pixels.unwrap().pixels(), &[[12, 34, 56], [212; 3]]);

    let text = dir.path().join("notes.png");
    fs::write(&text, "read me").unwrap();
    assert!(matches!(read(&text, true).unwrap(), Preview::Other(_)));
}

#[test]
fn reduced_jpeg_keeps_the_original_label_and_rotates_the_thumbnail() {
    let source = RgbImage::from_fn(5120, 32, |x, _| {
        if x < 2560 {
            Rgb([255, 0, 0])
        } else {
            Rgb([0, 0, 255])
        }
    });
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new(&mut bytes);
    // Little-endian EXIF with a single orientation entry (90° clockwise).
    let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    encoder.set_exif_metadata(exif.to_vec()).unwrap();
    encoder.encode_image(&source).unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), &bytes).unwrap();
    let Preview::Picture(summary) = read(file.path(), false).unwrap() else {
        panic!("expected image metadata");
    };
    assert_eq!(summary.label, "JPEG · 32 × 5120");
    assert!(summary.pixels.is_none());
    let Preview::Picture(preview) = read(file.path(), true).unwrap() else {
        panic!("expected a picture");
    };
    assert_eq!(preview.label, summary.label);
    let image = preview.pixels.unwrap();
    assert_eq!(image.size(), [8, 1280]);
    assert!(image.pixels().first().unwrap()[0] > 240);
    assert!(image.pixels().last().unwrap()[2] > 240);

    let Preview::Picture(large) = DECODER
        .large_preview(fs::File::open(file.path()).unwrap())
        .unwrap()
    else {
        panic!("expected a larger picture");
    };
    assert_eq!(large.label, summary.label);
    assert_eq!(large.pixels.unwrap().size(), [15, 2400]);
}

#[test]
fn oversized_and_broken_pictures_have_bounded_error_states() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), b"\x89PNG\r\n\x1a\n").unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("Cannot decode"));
    file.as_file().set_len(16 * 1024 * 1024 + 1).unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("16 MiB file"));
}

fn reserve_address_space(bytes: usize) -> bool {
    // SAFETY: Leave the anonymous mapping untouched until this single-use helper exits.
    let mapping = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            bytes,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_ANON | libc::MAP_PRIVATE,
            -1,
            0,
        )
    };
    mapping != libc::MAP_FAILED
}

// Only the test executable understands these extra requests.
pub(super) fn probe(mode: u8, length: u64, mut socket: fs::File) -> Result<(), i32> {
    match mode {
        b'P' => {
            let file_denied = fs::File::open("/dev/null")
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
            let network_denied = TcpListener::bind(("127.0.0.1", 0))
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
            let denied = [
                file_denied,
                network_denied,
                !reserve_address_space(512 << 20),
            ];
            socket.write_all(&denied.map(u8::from)).map_err(|_| 1)
        }
        b'V' => {
            // Leave enough room for the JPEG but less than one 128 MiB allocator region.
            if !reserve_address_space(288 << 20) {
                return Err(super::OUT_OF_MEMORY);
            }
            let input = super::read_payload(&mut socket, PreviewMode::Thumbnail, length)?;
            super::decoder::decode(input, PreviewMode::Thumbnail).map(drop)
        }
        b'S' => loop {
            std::hint::spin_loop()
        },
        b'M' => Err(super::decoder::decode_error(image::ImageError::IoError(
            io::ErrorKind::OutOfMemory.into(),
        ))),
        b'L' => socket
            .write_all(&[0; crate::picture::HEADER_LEN + 1])
            .map_err(|_| 1),
        _ => Err(77),
    }
}

#[test]
fn sandbox_blocks_files_network_and_excess_memory() {
    assert_eq!(run(DECODER, &[], b'P', DEADLINE).unwrap(), [1, 1, 1]);
}

#[test]
#[cfg(target_os = "macos")]
fn macos_decodes_a_small_jpeg_without_reserving_a_medium_region() {
    let mut bytes = Vec::new();
    JpegEncoder::new(&mut bytes)
        .encode_image(&RgbImage::new(16, 16))
        .unwrap();
    // Cross the allocator's 32 KiB cutoff while keeping the pixel buffer tiny.
    bytes.resize(40 * 1024, 0);
    run(DECODER, &bytes, b'V', DEADLINE).unwrap();
}

#[test]
fn allocation_errors_survive_an_early_disconnect() {
    for input in [&[][..], &vec![0; 2 << 20]] {
        let error = run(DECODER, input, b'M', DEADLINE).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
    }
}

#[test]
fn stalled_failed_and_oversized_helpers_leave_the_next_preview_working() {
    for input in [&[][..], &vec![0; 2 << 20]] {
        let error = run(DECODER, input, b'S', Duration::from_millis(150)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
    assert!(run(DECODER, &[], b'X', DEADLINE).is_err());
    assert!(
        run(DECODER, &[], b'L', DEADLINE)
            .unwrap_err()
            .to_string()
            .contains("Oversized")
    );
    let mut image = io::Cursor::new(Vec::new());
    RgbImage::new(2, 2)
        .write_to(&mut image, ImageFormat::Png)
        .unwrap();
    assert!(
        super::request(DECODER, image.get_ref(), PreviewMode::Thumbnail, &|| Ok(()))
            .unwrap()
            .len()
            > 8
    );
}

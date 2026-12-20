use super::{DEADLINE, decoder::preview_scale, run};
use crate::preview::{
    Preview,
    picture::{fit, from_reply},
    reader,
};
use image::{ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage, codecs::jpeg::JpegEncoder};
use myr::render::Rect;
use std::{
    fs,
    io::{self, Write},
    net::TcpListener,
    time::Duration,
};
use zune_jpeg::JpegScale;

#[test]
fn photo_contents_are_the_encoded_file_even_when_preview_is_scaled() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("photo");
    RgbImage::new(1600, 900)
        .save_with_format(&file, ImageFormat::Jpeg)
        .unwrap();
    let contents =
        || crate::preview::contents(&file, crate::fs::list(dir.path()).unwrap().pop().unwrap());
    let myr::clipboard::Content::Jpeg(bytes) = contents().unwrap() else {
        panic!("expected JPEG");
    };
    assert_eq!(bytes, fs::read(&file).unwrap());
    fs::write(&file, b"\xff\xd8\xffbroken").unwrap();
    assert!(contents().is_err());
}

#[test]
fn preview_uses_the_signature_and_only_decodes_pixels_on_demand() {
    let read = reader(None);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("picture");
    let mut source = RgbaImage::new(2, 1);
    source.put_pixel(0, 0, Rgba([12, 34, 56, 255]));
    source.put_pixel(1, 0, Rgba([12, 34, 56, 0]));
    source.save_with_format(&file, ImageFormat::Png).unwrap();

    let Preview::Image(summary) = read(&file, false).unwrap() else {
        panic!("expected image metadata");
    };
    assert_eq!(summary.label, "PNG · 2 × 1");
    assert!(summary.pixels.is_none());
    let Preview::Image(preview) = read(&file, true).unwrap() else {
        panic!("expected a picture");
    };
    assert_eq!(preview.label, summary.label);
    assert_eq!(preview.pixels.unwrap().pixels(), &[[12, 34, 56], [212; 3]]);

    let text = dir.path().join("notes.png");
    fs::write(&text, "read me").unwrap();
    assert!(matches!(read(&text, true).unwrap(), Preview::Text { .. }));
}

#[test]
fn only_reduced_jpegs_can_exceed_the_full_decode_limit() {
    use ImageFormat::{Jpeg, Png};
    assert_eq!(preview_scale(Jpeg, 800, 1200).unwrap(), None);
    assert_eq!(
        preview_scale(Jpeg, 3000, 4000).unwrap(),
        Some(JpegScale::Half)
    );
    assert_eq!(
        preview_scale(Jpeg, 8000, 8000).unwrap(),
        Some(JpegScale::Quarter)
    );
    assert_eq!(
        preview_scale(Jpeg, 12000, 4000).unwrap(),
        Some(JpegScale::Eighth)
    );
    assert!(preview_scale(Jpeg, 8000, 8001).is_err());
    assert_eq!(preview_scale(Png, 6000, 4000).unwrap(), None);
    assert!(preview_scale(Png, 6000, 4001).is_err());
}

#[test]
fn reduced_jpeg_keeps_the_original_label_and_rotates_the_thumbnail() {
    let read = reader(None);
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
    let Preview::Image(summary) = read(file.path(), false).unwrap() else {
        panic!("expected image metadata");
    };
    assert_eq!(summary.label, "JPEG · 32 × 5120");
    assert!(summary.pixels.is_none());
    let Preview::Image(preview) = read(file.path(), true).unwrap() else {
        panic!("expected a picture");
    };
    assert_eq!(preview.label, summary.label);
    let image = preview.pixels.unwrap();
    assert_eq!(image.size(), [8, 1280]);
    assert!(image.pixels().first().unwrap()[0] > 240);
    assert!(image.pixels().last().unwrap()[2] > 240);
}

#[test]
fn oversized_and_broken_pictures_have_bounded_error_states() {
    let read = reader(None);
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), b"\x89PNG\r\n\x1a\n").unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("Cannot decode"));
    file.as_file().set_len(16 * 1024 * 1024 + 1).unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("16 MiB file"));
}

#[test]
fn thumbnails_fit_the_pane_in_physical_pixels() {
    let pane = Rect::new(5, 3, 48, 12);
    let cells = [10., 20.];
    assert_eq!(fit(pane, [1280, 800], cells), Rect::new(10, 3, 38, 12));
    assert_eq!(fit(pane, [400, 800], cells), Rect::new(23, 3, 12, 12));
    assert_eq!(fit(pane, [20, 20], cells), Rect::new(28, 8, 2, 1));
    assert_eq!(fit(pane, [960, 120], cells), Rect::new(5, 7, 48, 3));
}

// Only the test executable understands these extra requests.
pub(super) fn probe(mode: u8, mut socket: fs::File) -> Result<(), i32> {
    match mode {
        b'P' => {
            let file_denied = fs::File::open("/dev/null")
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
            let network_denied = TcpListener::bind(("127.0.0.1", 0))
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
            // Reserve address space without touching pages, even if the limit is broken.
            let mapping = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    512 << 20,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_ANON | libc::MAP_PRIVATE,
                    -1,
                    0,
                )
            };
            let denied = [file_denied, network_denied, mapping == libc::MAP_FAILED];
            socket.write_all(&denied.map(u8::from)).map_err(|_| 1)
        }
        b'S' => loop {
            std::hint::spin_loop()
        },
        b'L' => socket.write_all(&[0; 9]).map_err(|_| 1),
        _ => Err(77),
    }
}

#[test]
fn sandbox_blocks_files_network_and_excess_memory() {
    assert_eq!(run(&[], b'P', DEADLINE).unwrap(), [1, 1, 1]);
}

#[test]
fn stalled_failed_and_oversized_helpers_leave_the_next_preview_working() {
    for input in [&[][..], &vec![0; 2 << 20]] {
        let error = run(input, b'S', Duration::from_millis(150)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
    assert!(run(&[], b'X', DEADLINE).is_err());
    assert!(
        run(&[], b'L', DEADLINE)
            .unwrap_err()
            .to_string()
            .contains("Oversized")
    );
    let image = include_bytes!("../../demo/sunset.png");
    assert!(super::request(image, true).unwrap().len() > 8);
}

#[test]
fn invalid_or_unexpected_pixels_never_reach_the_renderer() {
    for bytes in [
        vec![0; 7],
        vec![0; 8],
        vec![255; 8],
        vec![1, 0, 1, 0, 1, 0, 1, 0, 0, 0],
        vec![1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 0, 0],
    ] {
        assert!(from_reply("PNG", true, bytes).is_err());
    }
    assert!(from_reply("PNG", false, vec![1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 3]).is_err());
}

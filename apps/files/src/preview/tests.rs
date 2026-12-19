use super::{Preview, picture::fit, read};
use image::{ImageFormat, Rgba, RgbaImage};
use myr::render::Rect;
use std::fs;

#[test]
fn preview_uses_the_signature_and_only_decodes_pixels_on_demand() {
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
    assert!(matches!(read(&text, true).unwrap(), Preview::Text(_)));
}

#[test]
fn oversized_and_broken_pictures_have_bounded_error_states() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), b"\x89PNG\r\n\x1a\n").unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("Cannot decode"));
    file.as_file().set_len(16 * 1024 * 1024 + 1).unwrap();
    let error = read(file.path(), true).err().unwrap();
    assert!(error.to_string().contains("exceeds preview limits"));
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

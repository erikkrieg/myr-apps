use super::decoder::preview_scale;
use crate::preview::picture::{fit, from_reply};
use image::ImageFormat;
use myr::render::Rect;
use zune_jpeg::JpegScale;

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
fn thumbnails_fit_the_pane_in_physical_pixels() {
    let pane = Rect::new(5, 3, 48, 12);
    let cells = [10., 20.];
    assert_eq!(fit(pane, [1280, 800], cells), Rect::new(10, 3, 38, 12));
    assert_eq!(fit(pane, [400, 800], cells), Rect::new(23, 3, 12, 12));
    assert_eq!(fit(pane, [20, 20], cells), Rect::new(28, 8, 2, 1));
    assert_eq!(fit(pane, [960, 120], cells), Rect::new(5, 7, 48, 3));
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

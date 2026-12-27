use super::{DAMAGED, decoder::preview_scale, read_payload};
use crate::{
    PreviewMode,
    picture::{fit, fit_to_pane, from_reply},
};
use image::ImageFormat;
use myr::render::Rect;
use zune_jpeg::JpegScale;

#[test]
fn preview_reads_exactly_the_declared_bytes_without_waiting_for_eof() {
    let mut input = b"image!".as_slice();
    let bytes = read_payload(&mut input, PreviewMode::Thumbnail, 5).unwrap();
    assert_eq!(bytes, b"image");
    assert_eq!(input, b"!");
    assert_eq!(
        read_payload(&mut input, PreviewMode::FullPane, 2),
        Err(DAMAGED)
    );
}

#[test]
fn preview_rejects_excess_lengths_before_reading_or_allocating_the_payload() {
    for (mode, length) in [
        (PreviewMode::Metadata, crate::PREVIEW_BYTES as u64 + 2),
        (PreviewMode::Thumbnail, crate::FILE_LIMIT + 1),
        (PreviewMode::FullPane, u64::MAX),
    ] {
        let mut input = b"x".as_slice();
        assert_eq!(read_payload(&mut input, mode, length), Err(DAMAGED));
        assert_eq!(input, b"x");
    }
}

#[test]
fn only_reduced_jpegs_can_exceed_the_full_decode_limit() {
    use ImageFormat::{Jpeg, Png};
    let thumbnail = PreviewMode::Thumbnail.edge();
    let full = PreviewMode::FullPane.edge();
    assert_eq!(
        preview_scale(Jpeg, 5120, 32, full).unwrap(),
        Some(JpegScale::Half)
    );
    assert_eq!(
        preview_scale(Jpeg, 4900, 4900, full).unwrap(),
        Some(JpegScale::Half)
    );
    assert_eq!(preview_scale(Jpeg, 800, 1200, thumbnail).unwrap(), None);
    assert_eq!(
        preview_scale(Jpeg, 3000, 4000, thumbnail).unwrap(),
        Some(JpegScale::Half)
    );
    assert_eq!(
        preview_scale(Jpeg, 8000, 8000, thumbnail).unwrap(),
        Some(JpegScale::Quarter)
    );
    assert_eq!(
        preview_scale(Jpeg, 12000, 4000, thumbnail).unwrap(),
        Some(JpegScale::Eighth)
    );
    assert!(preview_scale(Jpeg, 8000, 8001, thumbnail).is_err());
    assert_eq!(preview_scale(Png, 6000, 4000, thumbnail).unwrap(), None);
    assert!(preview_scale(Png, 6000, 4001, thumbnail).is_err());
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
fn opened_pictures_grow_to_the_limiting_edge_in_physical_pixels() {
    let pane = Rect::new(5, 3, 48, 12);
    let cells = [10., 20.];
    assert_eq!(fit_to_pane(pane, [20, 20], cells), Rect::new(17, 3, 24, 12));
    assert_eq!(fit_to_pane(pane, [80, 20], cells), Rect::new(5, 6, 48, 6));
    assert_eq!(
        fit_to_pane(pane, [400, 800], cells),
        fit(pane, [400, 800], cells)
    );
    let empty = Rect::new(1, 2, 0, 20);
    assert_eq!(fit_to_pane(empty, [20, 20], cells), empty);
}

#[test]
fn the_reply_limit_follows_the_requested_preview_size() {
    fn row(width: u16) -> Vec<u8> {
        let mut bytes: Vec<_> = [width, 1, width, 1]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        bytes.resize(crate::picture::HEADER_LEN + usize::from(width) * 3, 0);
        bytes
    }
    assert!(from_reply("PNG", PreviewMode::Thumbnail, row(1281)).is_err());
    assert!(from_reply("PNG", PreviewMode::FullPane, row(1281)).is_ok());
    assert!(from_reply("PNG", PreviewMode::FullPane, row(2401)).is_err());
}

#[test]
fn invalid_or_unexpected_pixels_never_reach_the_renderer() {
    for bytes in [
        vec![0; 7],
        vec![0; 8],
        vec![255; 8],
        vec![1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 0],
        vec![1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0],
        vec![1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 0, 0],
    ] {
        assert!(from_reply("PNG", PreviewMode::Thumbnail, bytes).is_err());
    }
    assert!(
        from_reply(
            "PNG",
            PreviewMode::Metadata,
            vec![1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 3]
        )
        .is_err()
    );
}

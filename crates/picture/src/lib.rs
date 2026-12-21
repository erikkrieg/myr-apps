//! Local image previews for the example apps. Decode untrusted data only in the helper.
use myr::clipboard::Content;
use std::{
    fs::File,
    io::{self, Read},
};

mod picture;
#[cfg_attr(
    not(any(
        target_os = "macos",
        all(
            target_os = "linux",
            target_pointer_width = "64",
            target_endian = "little",
            any(target_arch = "aarch64", target_arch = "x86_64")
        )
    )),
    path = "unavailable.rs"
)]
mod sandbox;

pub use picture::{Picture, PictureView, cell_size, fit};
pub use sandbox::{HELPER, run_helper};

pub const PREVIEW_BYTES: usize = 64 * 1024;
const FILE_LIMIT: u64 = 16 * 1024 * 1024;

pub enum Preview {
    Picture(Picture),
    Other(Vec<u8>),
}

pub fn is_picture(prefix: &[u8]) -> bool {
    picture::format(prefix).is_some()
}

#[derive(Clone, Copy)]
pub enum Decoder {
    Application,
    TestHarness,
}

/// Register at the executable's crate root. The Rust test harness replaces main,
/// so a decoder spawned by a unit test needs its own entry point.
#[macro_export]
macro_rules! register_decoder {
    ($name:ident) => {
        #[cfg(not(test))]
        const $name: $crate::Decoder = $crate::Decoder::Application;
        #[cfg(test)]
        const $name: $crate::Decoder = $crate::Decoder::TestHarness;

        #[test]
        #[ignore = "subprocess entry point"]
        fn image_preview_helper() {
            if std::env::args_os()
                .nth(2)
                .is_some_and(|arg| arg == "image_preview_helper")
            {
                $crate::run_helper();
            }
        }
    };
}

#[cfg(test)]
register_decoder!(DECODER);

impl Decoder {
    /// Return the original prefix for non-images so callers can continue with a text preview.
    pub fn preview(self, mut file: File, graphics: bool) -> io::Result<Preview> {
        let mut bytes = Vec::new();
        file.by_ref()
            .take(PREVIEW_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        match picture::format(&bytes) {
            Some((_, name)) => {
                picture::read(self, file, bytes, name, graphics).map(Preview::Picture)
            }
            None => Ok(Preview::Other(bytes)),
        }
    }

    pub fn contents(self, bytes: Vec<u8>) -> io::Result<Content> {
        let unsupported = || io::Error::other("Unsupported clipboard image format.");
        let (format, name) = picture::format(&bytes).ok_or_else(unsupported)?;
        if bytes.len() as u64 > FILE_LIMIT {
            return Err(picture::too_large("16 MiB file"));
        }
        // Validate the exact file in the sandbox before returning the original encoded bytes.
        picture::from_reply(name, true, sandbox::request(self, &bytes, true)?)?;
        Ok(match format {
            image::ImageFormat::Jpeg => Content::Jpeg(bytes),
            image::ImageFormat::Png => Content::Png(bytes),
            image::ImageFormat::Gif => Content::Gif(bytes),
            image::ImageFormat::WebP => Content::WebP(bytes),
            _ => return Err(unsupported()),
        })
    }
}

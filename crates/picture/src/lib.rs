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

pub use picture::{Picture, PictureView, cell_size, fit, fit_to_pane};
pub use sandbox::{HELPER, run_helper};

pub const PREVIEW_BYTES: usize = 64 * 1024;
const FILE_LIMIT: u64 = 16 * 1024 * 1024;
type Check<'a> = &'a dyn Fn() -> io::Result<()>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PreviewMode {
    Metadata = 0,
    Thumbnail = 1,
    FullPane = 2,
}

impl PreviewMode {
    fn edge(self) -> u32 {
        match self {
            Self::Metadata => 0,
            Self::Thumbnail => 1280,
            Self::FullPane => 2400,
        }
    }
}

pub enum Preview {
    Picture(Picture),
    Other(Vec<u8>),
}

pub struct AnimationFrame {
    pub image: myr::graphics::Image,
    pub duration: std::time::Duration,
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
    pub fn preview(self, file: File, graphics: bool) -> io::Result<Preview> {
        self.preview_cancellable(file, graphics, || Ok(()))
    }

    /// Check for cancellation before decoding and while waiting for the sandbox.
    /// Returning an error stops the helper and discards its output.
    pub fn preview_cancellable(
        self,
        file: File,
        graphics: bool,
        check: impl Fn() -> io::Result<()>,
    ) -> io::Result<Preview> {
        let mode = if graphics {
            PreviewMode::Thumbnail
        } else {
            PreviewMode::Metadata
        };
        self.read(file, mode, &check)
    }

    /// Request a higher resolution for a single picture occupying the whole pane.
    pub fn large_preview(self, file: File) -> io::Result<Preview> {
        self.read(file, PreviewMode::FullPane, &|| Ok(()))
    }

    /// Decode a single pass in the isolated helper. Returning an error cancels playback.
    pub fn animation(
        self,
        file: File,
        emit: impl FnMut(AnimationFrame) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut bytes = Vec::new();
        picture::read_remaining(file, &mut bytes)?;
        sandbox::animation(self, &bytes, emit)
    }

    fn read(self, mut file: File, mode: PreviewMode, check: Check<'_>) -> io::Result<Preview> {
        check()?;
        let mut bytes = Vec::new();
        file.by_ref()
            .take(PREVIEW_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        match picture::format(&bytes) {
            Some((_, name)) => {
                picture::read(self, file, bytes, name, mode, check).map(Preview::Picture)
            }
            None => Ok(Preview::Other(bytes)),
        }
    }

    pub fn contents(
        self,
        bytes: Vec<u8>,
        check: impl Fn() -> io::Result<()>,
    ) -> io::Result<Content> {
        let unsupported = || io::Error::other("Unsupported clipboard image format.");
        let (format, name) = picture::format(&bytes).ok_or_else(unsupported)?;
        if bytes.len() as u64 > FILE_LIMIT {
            return Err(picture::too_large("16 MiB file"));
        }
        // Validate the exact file in the sandbox before returning the original encoded bytes.
        let mode = PreviewMode::Thumbnail;
        picture::from_reply(name, mode, sandbox::request(self, &bytes, mode, &check)?)?;
        Ok(match format {
            image::ImageFormat::Jpeg => Content::Jpeg(bytes),
            image::ImageFormat::Png => Content::Png(bytes),
            image::ImageFormat::Gif => Content::Gif(bytes),
            image::ImageFormat::WebP => Content::WebP(bytes),
            _ => return Err(unsupported()),
        })
    }
}

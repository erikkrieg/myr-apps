use std::io;

pub const HELPER: &str = "--internal-image-preview";

pub(super) fn animation(
    _: crate::Decoder,
    _: &[u8],
    _: impl FnMut(crate::AnimationFrame) -> io::Result<()>,
) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Image preview sandbox unavailable on this platform.",
    ))
}

pub fn run_helper() -> ! {
    std::process::exit(1)
}

pub(super) fn request(
    _: crate::Decoder,
    _: &[u8],
    _: crate::PreviewMode,
    _: crate::Check<'_>,
) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Image preview sandbox unavailable on this platform.",
    ))
}

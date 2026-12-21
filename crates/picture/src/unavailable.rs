use std::io;

pub const HELPER: &str = "--internal-image-preview";

pub fn run_helper() -> ! {
    std::process::exit(1)
}

pub(super) fn request(_: crate::Decoder, _: &[u8], _: crate::PreviewMode) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Image preview sandbox unavailable on this platform.",
    ))
}

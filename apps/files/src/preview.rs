use crate::fs::{display, path_label};
use myr::{text::SemanticLine, theme::Role};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read},
    path::Path,
};

#[cfg(feature = "kitty")]
mod picture;
#[cfg(feature = "kitty")]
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
    path = "preview/unavailable.rs"
)]
mod sandbox;
#[cfg(feature = "kitty")]
pub use sandbox::{HELPER, run_helper};

pub const PREVIEW_BYTES: usize = 64 * 1024;

pub enum Preview {
    Text(Vec<SemanticLine>),
    #[cfg(feature = "kitty")]
    Image(picture::Picture),
}

impl Preview {
    fn plain(text: &str) -> Self {
        Self::Text(plain_lines(text))
    }

    pub fn is_picture(&self) -> bool {
        !matches!(self, Self::Text(_))
    }

    pub fn needs_pixels(&self) -> bool {
        match self {
            Self::Text(_) => false,
            #[cfg(feature = "kitty")]
            Self::Image(picture) => picture.pixels.is_none(),
        }
    }
}

pub fn plain_lines(text: &str) -> Vec<SemanticLine> {
    text.lines()
        .map(|line| SemanticLine::new(line.to_owned(), Role::Text))
        .collect()
}

pub fn read(path: &Path, _graphics: bool) -> io::Result<Preview> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_symlink() {
        return Ok(Preview::plain(&format!(
            "Symbolic link → {}\n\nLinks are not followed by the preview.",
            path_label(&fs::read_link(path)?)
        )));
    }
    if meta.is_dir() {
        return Ok(Preview::plain(
            "Directory\n\nPress l or Enter in Files to open it.",
        ));
    }
    if !meta.is_file() {
        return Ok(Preview::plain(
            "Special file\n\nOnly regular files are read for preview.",
        ));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A replaced path must not follow a symlink or block on a FIFO.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Ok(Preview::plain("Not a regular file."));
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take((PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    #[cfg(feature = "kitty")]
    if let Some((_, name)) = picture::format(&bytes) {
        return picture::read(file, bytes, name, _graphics).map(Preview::Image);
    }
    let text = text(bytes);
    if path
        .extension()
        .is_some_and(|e| e == "json" || e == "json5")
    {
        Ok(Preview::Text(myr::json5::semantic(&text)))
    } else {
        Ok(Preview::plain(&text))
    }
}

fn text(mut bytes: Vec<u8>) -> String {
    let truncated = bytes.len() > PREVIEW_BYTES;
    bytes.truncate(PREVIEW_BYTES);
    if bytes.contains(&0) {
        return "Binary file\n\nText preview is unavailable.".into();
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(error) if truncated && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap()
        }
        Err(_) => return "Non-UTF-8 file\n\nText preview is unavailable.".into(),
    };
    let mut result = text
        .lines()
        .map(|line| display(line.replace('\t', "    ")))
        .collect::<Vec<_>>()
        .join("\n");
    if result.is_empty() {
        result.push_str("Empty file");
    }
    if truncated {
        result.push_str("\n\n… Preview limited to 64 KiB. Open in $EDITOR to read more.");
    }
    result
}

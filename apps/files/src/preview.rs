use crate::fs::{Entry, Kind, display, open_regular, path_label};
use myr::{clipboard::Content, text::SemanticLine, theme::Role};
use std::{
    cell::OnceCell,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub mod search;
mod syntax;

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
const FILE_LIMIT: u64 = 16 * 1024 * 1024;

pub enum Preview {
    Text {
        lines: Vec<SemanticLine>,
        source: Option<String>,
    },
    #[cfg(feature = "kitty")]
    Image(picture::Picture),
}

impl Preview {
    fn plain(text: &str) -> Self {
        Self::Text {
            lines: plain_lines(text),
            source: None,
        }
    }

    pub fn source(&self) -> Option<&str> {
        match self {
            Self::Text { source, .. } => source.as_deref(),
            #[cfg(feature = "kitty")]
            Self::Image(_) => None,
        }
    }

    pub fn is_picture(&self) -> bool {
        !matches!(self, Self::Text { .. })
    }

    pub fn needs_pixels(&self) -> bool {
        match self {
            Self::Text { .. } => false,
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

pub fn reader(syntaxes: Option<PathBuf>) -> impl Fn(&Path, bool) -> io::Result<Preview> {
    let highlighter = OnceCell::new();
    move |path, graphics| {
        read(path, graphics, |text| {
            highlighter
                .get_or_init(|| syntax::Highlighter::new(syntaxes.as_deref()))
                .lines(path, text)
        })
    }
}

fn read(
    path: &Path,
    _graphics: bool,
    highlight: impl FnOnce(&str) -> Vec<SemanticLine>,
) -> io::Result<Preview> {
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
    let mut file = open_regular(path)?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take((PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    #[cfg(feature = "kitty")]
    if let Some((_, name)) = picture::format(&bytes) {
        return picture::read(file, bytes, name, _graphics).map(Preview::Image);
    }
    Ok(text(bytes, highlight))
}

pub fn contents(path: &Path, entry: Entry) -> io::Result<Content> {
    if entry.kind != Kind::File {
        return Err(io::Error::other(
            "Only regular files have copyable contents.",
        ));
    }
    entry.verify_file(&fs::symlink_metadata(path)?)?;
    let mut file = open_regular(path)?;
    let meta = file.metadata()?;
    entry.verify_file(&meta)?;
    let too_large = || io::Error::other("File exceeds the 16 MiB clipboard limit.");
    if meta.len() > FILE_LIMIT {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.by_ref().take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(too_large());
    }
    entry.verify_file(&file.metadata()?)?;
    if bytes.len() as u64 != meta.len() {
        return Err(io::Error::other("File changed while copying."));
    }
    #[cfg(feature = "kitty")]
    if let Some((format, name)) = picture::format(&bytes) {
        // Validate this exact file in the sandbox. Only the original encoded bytes leave Files.
        picture::from_reply(name, true, sandbox::request(&bytes, true)?)?;
        return Ok(match format {
            image::ImageFormat::Jpeg => Content::Jpeg(bytes),
            image::ImageFormat::Png => Content::Png(bytes),
            image::ImageFormat::Gif => Content::Gif(bytes),
            image::ImageFormat::WebP => Content::WebP(bytes),
            _ => return Err(io::Error::other("Unsupported clipboard image format.")),
        });
    }
    let binary = || io::Error::other("Cannot copy binary data or non-UTF-8 text.");
    if bytes.contains(&0) {
        return Err(binary());
    }
    String::from_utf8(bytes)
        .map(Content::Text)
        .map_err(|_| binary())
}

fn text(mut bytes: Vec<u8>, highlight: impl FnOnce(&str) -> Vec<SemanticLine>) -> Preview {
    let truncated = bytes.len() > PREVIEW_BYTES;
    bytes.truncate(PREVIEW_BYTES);
    if bytes.contains(&0) {
        return Preview::plain("Binary file\n\nText preview is unavailable.");
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(error) if truncated && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap()
        }
        Err(_) => return Preview::plain("Non-UTF-8 file\n\nText preview is unavailable."),
    };
    let source = text
        .lines()
        .map(|line| display(line.replace('\t', "    ")))
        .collect::<Vec<_>>()
        .join("\n");
    if source.is_empty() {
        return Preview::plain("Empty file");
    }
    let mut lines = highlight(&source);
    if truncated {
        lines.push(SemanticLine::default());
        lines.push(SemanticLine::new(
            "… Preview limited to 64 KiB. Open in $EDITOR to read more.",
            Role::Muted,
        ));
    }
    Preview::Text {
        lines,
        source: Some(source),
    }
}

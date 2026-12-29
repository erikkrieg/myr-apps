use crate::fs::{Entry, Kind, display, open_regular, path_label};
use myr::{clipboard::Content, text::SemanticLine, theme::Role};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::OnceLock,
};

mod syntax;

#[cfg(feature = "kitty")]
pub use myr_app_picture::{HELPER, PREVIEW_BYTES, PictureView, run_helper};
#[cfg(not(feature = "kitty"))]
pub const PREVIEW_BYTES: usize = 64 * 1024;
const FILE_LIMIT: u64 = 16 * 1024 * 1024;

pub enum Preview {
    Text {
        lines: Vec<SemanticLine>,
    },
    #[cfg(feature = "kitty")]
    Image(myr_app_picture::Picture),
}

impl Preview {
    fn plain(text: &str) -> Self {
        Self::Text {
            lines: notice_lines(text),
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

pub fn notice_lines(text: &str) -> Vec<SemanticLine> {
    myr_app_syntax::plain_lines(text)
        .into_iter()
        .map(SemanticLine::without_search)
        .collect()
}

pub struct Reader {
    syntaxes: Option<PathBuf>,
    highlighter: OnceLock<myr_app_syntax::Highlighter>,
}

impl Reader {
    pub fn new(syntaxes: Option<PathBuf>) -> Self {
        Self {
            syntaxes,
            highlighter: OnceLock::new(),
        }
    }

    pub fn read(
        &self,
        path: &Path,
        _graphics: bool,
        check: impl Fn() -> io::Result<()>,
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
        let file = open_regular(path)?;
        #[cfg(feature = "kitty")]
        let bytes = match crate::DECODER.preview_cancellable(file, _graphics, &check)? {
            myr_app_picture::Preview::Picture(picture) => return Ok(Preview::Image(picture)),
            myr_app_picture::Preview::Other(bytes) => bytes,
        };
        #[cfg(not(feature = "kitty"))]
        let bytes = {
            let mut bytes = Vec::new();
            file.take((PREVIEW_BYTES + 1) as u64)
                .read_to_end(&mut bytes)?;
            bytes
        };
        check()?;
        Ok(text(bytes, |text| {
            self.highlighter
                .get_or_init(|| syntax::load(self.syntaxes.as_deref()))
                .lines(path, text)
        }))
    }
}

pub fn contents(entry: &Entry, check: impl Fn() -> io::Result<()>) -> io::Result<Content> {
    if entry.kind != Kind::File {
        return Err(io::Error::other(
            "Only regular files have copyable contents.",
        ));
    }
    entry.verify_listed_file()?;
    let mut file = open_regular(&entry.path)?;
    let meta = file.metadata()?;
    entry.verify_file(&meta)?;
    let too_large = || io::Error::other("File exceeds the 16 MiB clipboard limit.");
    if meta.len() > FILE_LIMIT {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.by_ref().take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
    check()?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(too_large());
    }
    entry.verify_file(&file.metadata()?)?;
    if bytes.len() as u64 != meta.len() {
        return Err(io::Error::other("File changed while copying."));
    }
    #[cfg(feature = "kitty")]
    if myr_app_picture::is_picture(&bytes) {
        return crate::DECODER.contents(bytes, check);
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
        lines.push(SemanticLine::default().without_search());
        lines.push(
            SemanticLine::new(
                "… Preview limited to 64 KiB. Open in $EDITOR to read more.",
                Role::Muted,
            )
            .without_search(),
        );
    }
    Preview::Text { lines }
}

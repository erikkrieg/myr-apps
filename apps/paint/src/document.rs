use crate::{Canvas, Pixel, Rgb, color};
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::Path,
    sync::Arc,
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_CUSTOM_COLORS: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    bytes: Arc<[u8]>,
    #[cfg(unix)]
    identity: (u64, u64),
}
impl Revision {
    fn new(bytes: Vec<u8>, _metadata: Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            bytes: bytes.into(),
            #[cfg(unix)]
            identity: (_metadata.dev(), _metadata.ino()),
        }
    }
    fn read(file: File, cancelled: impl Fn() -> bool) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(invalid("Choose a regular file"));
        }
        if metadata.len() > MAX_BYTES {
            return Err(invalid("File exceeds 16 MiB"));
        }
        let mut file = file.take(MAX_BYTES + 1);
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        let mut chunk = [0; 64 * 1024];
        loop {
            if cancelled() {
                return Err(io::Error::other("Read cancelled"));
            }
            let count = match file.read(&mut chunk) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                result => result?,
            };
            if count == 0 {
                break;
            }
            if bytes.len() + count > MAX_BYTES as usize {
                return Err(invalid("File exceeds 16 MiB"));
            }
            bytes.extend_from_slice(&chunk[..count]);
        }
        Ok(Self::new(bytes, metadata))
    }
    pub fn destination(path: &Path) -> io::Result<Option<Self>> {
        match fs::symlink_metadata(path) {
            Ok(meta) if !meta.is_file() => Err(invalid("Choose a regular file for saving")),
            Ok(_) => Self::read(File::open(path)?, || false).map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    version: u32,
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
    #[serde(default)]
    custom_colors: Vec<Rgb>,
}
impl Document {
    pub fn capture(canvas: &Canvas, custom_colors: &[Rgb]) -> Self {
        Self {
            version: 1,
            width: canvas.width(),
            height: canvas.height(),
            pixels: canvas.pixels().to_vec(),
            custom_colors: custom_colors.to_vec(),
        }
    }
    pub fn matches(&self, canvas: &Canvas, custom_colors: &[Rgb]) -> bool {
        self.width == canvas.width()
            && self.height == canvas.height()
            && self.pixels == canvas.pixels()
            && self.custom_colors == custom_colors
    }
    fn validate(&self) -> io::Result<()> {
        if self.version != 1 {
            return Err(invalid("Unsupported Myr Paint document version"));
        }
        if !(1..=512).contains(&self.width) || !(1..=512).contains(&self.height) {
            return Err(invalid("Canvas dimensions must each be 1–512 cells"));
        }
        if self.pixels.len() != self.width * self.height {
            return Err(invalid("Pixel count does not match canvas dimensions"));
        }
        if self.custom_colors.len() > MAX_CUSTOM_COLORS {
            return Err(invalid(format!(
                "Too many custom colors (maximum {MAX_CUSTOM_COLORS})"
            )));
        }
        Ok(())
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        Self::load_with_revision(path).map(|(document, _)| document)
    }
    pub fn load_with_revision(path: &Path) -> io::Result<(Self, Revision)> {
        Self::read_cancellable(File::open(path)?, || false)
    }
    pub fn read_cancellable(
        file: File,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<(Self, Revision)> {
        let revision = Revision::read(file, &cancelled)?;
        if cancelled() {
            return Err(io::Error::other("Read cancelled"));
        }
        let document: Self = serde_json::from_slice(&revision.bytes).map_err(invalid)?;
        document.validate()?;
        Ok((document, revision))
    }
    pub fn save(&self, path: &Path, replace: bool) -> io::Result<()> {
        let expected = if replace {
            Revision::destination(path)?
        } else {
            None
        };
        self.save_checked(path, expected.as_ref()).map(drop)
    }
    pub fn save_checked(&self, path: &Path, expected: Option<&Revision>) -> io::Result<Revision> {
        self.validate()?;
        if extension(path) != "myrpaint" {
            return Err(invalid("Use .myrpaint for editable documents"));
        }
        let mut bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        bytes.push(b'\n');
        let metadata = atomic_write(path, expected, |file| file.write_all(&bytes))?;
        Ok(Revision::new(bytes, metadata))
    }
    pub fn restore(&self) -> (Canvas, Vec<Rgb>) {
        let mut canvas = Canvas::new(self.width, self.height);
        canvas.pixels.clone_from(&self.pixels);
        (canvas, self.custom_colors.clone())
    }
}
fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}
fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn atomic_write(
    path: &Path,
    expected: Option<&Revision>,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<Metadata> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    write(temporary.as_file_mut())?;
    temporary.as_file_mut().sync_all()?;
    let metadata = temporary.as_file().metadata()?;
    if let Some(expected) = expected {
        // Lock a stable directory across the check and rename. The file inode changes on save.
        #[cfg(unix)]
        let directory = File::open(parent)?;
        #[cfg(unix)]
        directory.lock()?;
        if Revision::destination(path)?.as_ref() != Some(expected) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        temporary.persist(path)
    } else {
        temporary.persist_noclobber(path)
    }
    .map_err(|error| error.error)?;
    Ok(metadata)
}
pub fn export(canvas: &Canvas, path: &Path, replace: bool) -> io::Result<()> {
    let expected = if replace {
        Revision::destination(path)?
    } else {
        None
    };
    export_checked(canvas, path, expected.as_ref())
}
pub fn export_checked(canvas: &Canvas, path: &Path, expected: Option<&Revision>) -> io::Result<()> {
    let format = extension(path);
    if !matches!(format.as_str(), "png" | "jpg" | "jpeg" | "svg") {
        return Err(invalid("Choose a .png, .jpg, .jpeg or .svg filename"));
    }
    atomic_write(path, expected, |file| {
        let width = canvas.width() as u32;
        let height = canvas.height() as u32;
        match format.as_str() {
            "png" => {
                let pixels: Vec<_> = canvas
                    .pixels()
                    .iter()
                    .flat_map(|pixel| pixel.map_or([0, 0, 0, 0], |[r, g, b]| [r, g, b, 255]))
                    .collect();
                PngEncoder::new(file)
                    .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
                    .map_err(io::Error::other)
            }
            "jpg" | "jpeg" => {
                let pixels: Vec<_> = canvas
                    .pixels()
                    .iter()
                    .flat_map(|pixel| pixel.unwrap_or([255, 255, 255]))
                    .collect();
                JpegEncoder::new_with_quality(file, 95)
                    .write_image(&pixels, width, height, ExtendedColorType::Rgb8)
                    .map_err(io::Error::other)
            }
            _ => {
                writeln!(
                    file,
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" shape-rendering="crispEdges">"#
                )?;
                for (index, pixel) in canvas.pixels().iter().enumerate() {
                    if let Some(rgb) = pixel {
                        writeln!(
                            file,
                            r#"<rect x="{}" y="{}" width="1" height="1" fill="{}"/>"#,
                            index % canvas.width(),
                            index / canvas.width(),
                            color::hex(*rgb)
                        )?;
                    }
                }
                writeln!(file, "</svg>")
            }
        }
    })
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obsolete_reads_stop_between_chunks_before_json_validation() {
        let file = tempfile::tempfile().unwrap();
        file.set_len(256 * 1024).unwrap();
        let checks = std::cell::Cell::new(0);
        let result = Document::read_cancellable(file, || {
            checks.set(checks.get() + 1);
            checks.get() == 2
        });
        assert_eq!(result.unwrap_err().to_string(), "Read cancelled");
        assert_eq!(checks.get(), 2);
    }

    #[test]
    fn editable_roundtrip_and_validation_do_not_lose_pixels_or_custom_colors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("work.myrpaint");
        let mut canvas = Canvas::new(3, 2);
        canvas.begin((2, 1), Some([12, 34, 56]));
        canvas.finish();
        let document = Document::capture(&canvas, &[[10, 20, 30]]);
        document.save(&path, false).unwrap();
        let loaded = Document::load(&path).unwrap();
        assert_eq!(loaded, document);
        let (canvas, colors) = loaded.restore();
        assert_eq!(
            canvas.pixels(),
            &[None, None, None, None, None, Some([12, 34, 56])]
        );
        assert_eq!(colors, [[10, 20, 30]]);
        assert_eq!(canvas.undo_count(), 0);
        for source in [
            r#"{"version":2,"width":1,"height":1,"pixels":[null]}"#,
            r#"{"version":1,"width":1,"height":1,"pixels":[]}"#,
            r#"{"version":1,"width":0,"height":1,"pixels":[]}"#,
            r#"{"version":1,"width":1,"height":1,"pixels":[[256,0,0]]}"#,
            "invalid",
        ] {
            std::fs::write(&path, source).unwrap();
            assert!(Document::load(&path).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
        }
    }
    #[test]
    fn atomic_save_preserves_existing_file_on_refusal_or_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("work.myrpaint");
        std::fs::write(&path, b"original").unwrap();
        let document = Document::capture(&Canvas::new(1, 1), &[]);
        assert_eq!(
            document.save(&path, false).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        let expected = Revision::destination(&path).unwrap();
        assert!(
            atomic_write(&path, expected.as_ref(), |file| {
                file.write_all(b"partial")?;
                Err(io::Error::other("disk failure"))
            })
            .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        document.save(&path, true).unwrap();
        assert_eq!(Document::load(&path).unwrap(), document);
    }
    #[test]
    fn intervening_writer_wins_during_both_creation_and_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("work.myrpaint");
        for existing in [false, true] {
            if existing {
                fs::write(&path, b"original").unwrap();
            }
            let expected = Revision::destination(&path).unwrap();
            let result = atomic_write(&path, expected.as_ref(), |file| {
                file.write_all(b"ours")?;
                fs::write(&path, b"theirs")
            });
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read(&path).unwrap(), b"theirs");
        }
    }
    #[cfg(unix)]
    #[test]
    fn identical_bytes_at_a_new_inode_still_require_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("work.myrpaint");
        let document = Document::capture(&Canvas::new(1, 1), &[]);
        let original = document.save_checked(&path, None).unwrap();
        document.save(&path, true).unwrap();
        let after = Revision::destination(&path).unwrap().unwrap();
        assert_eq!(after.bytes, original.bytes);
        assert_ne!(after.identity, original.identity);
        let error = document.save_checked(&path, Some(&original)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(Revision::destination(&path).unwrap(), Some(after));
    }
    #[cfg(unix)]
    #[test]
    fn replacement_preserves_symlink_and_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("work.myrpaint");
        let target = dir.path().join("other.myrpaint");
        let document = Document::capture(&Canvas::new(1, 1), &[]);
        document.save(&target, false).unwrap();
        let original = fs::read(&target).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        let (_, revision) = Document::load_with_revision(&path).unwrap();
        let edited = Document::capture(&Canvas::new(2, 1), &[]);
        assert!(edited.save_checked(&path, Some(&revision)).is_err());
        assert!(edited.save(&path, true).is_err());
        assert_eq!(fs::read_link(&path).unwrap(), target);
        assert_eq!(fs::read(&target).unwrap(), original);
    }
    #[test]
    fn exports_have_expected_dimensions_pixels_and_transparency() {
        let dir = tempfile::tempdir().unwrap();
        let mut canvas = Canvas::new(2, 1);
        canvas.begin((0, 0), Some([12, 34, 56]));
        canvas.finish();
        let png = dir.path().join("art.png");
        export(&canvas, &png, false).unwrap();
        let image = image::open(&png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (2, 1));
        assert_eq!(image.into_raw(), [12, 34, 56, 255, 0, 0, 0, 0]);
        let jpg = dir.path().join("art.jpg");
        export(&Canvas::new(8, 8), &jpg, false).unwrap();
        let image = image::open(&jpg).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), (8, 8));
        assert!(image.as_raw().iter().all(|channel| *channel >= 254));
        let svg = dir.path().join("art.svg");
        export(&canvas, &svg, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(svg).unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"2\" height=\"1\" viewBox=\"0 0 2 1\" shape-rendering=\"crispEdges\">\n<rect x=\"0\" y=\"0\" width=\"1\" height=\"1\" fill=\"#0c2238\"/>\n</svg>\n"
        );
        assert!(export(&canvas, &dir.path().join("art.bad"), false).is_err());
        assert!(!dir.path().join("art.bad").exists());
    }
}

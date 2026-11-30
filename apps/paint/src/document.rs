use crate::{Canvas, Pixel, Rgb, color};
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;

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
        if self.custom_colors.len() > 4096 {
            return Err(invalid("Too many custom colors (maximum 4096)"));
        }
        Ok(())
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("Document exceeds 16 MiB"));
        }
        let document: Self = serde_json::from_slice(&bytes).map_err(invalid)?;
        document.validate()?;
        Ok(document)
    }
    pub fn save(&self, path: &Path, replace: bool) -> io::Result<()> {
        self.validate()?;
        if extension(path) != "myrpaint" {
            return Err(invalid("Use .myrpaint for editable documents"));
        }
        atomic_write(path, replace, |file| {
            serde_json::to_writer(&mut *file, self).map_err(io::Error::other)?;
            file.write_all(b"\n")
        })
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
    replace: bool,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    write(temporary.as_file_mut())?;
    temporary.as_file_mut().sync_all()?;
    // A failed encode/write never truncates an existing document or export.
    if replace {
        temporary.persist(path)
    } else {
        temporary.persist_noclobber(path)
    }
    .map_err(|error| error.error)?;
    Ok(())
}
pub fn export(canvas: &Canvas, path: &Path, replace: bool) -> io::Result<()> {
    let format = extension(path);
    if !matches!(format.as_str(), "png" | "jpg" | "jpeg" | "svg") {
        return Err(invalid("Choose a .png, .jpg, .jpeg or .svg filename"));
    }
    atomic_write(path, replace, |file| {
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
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(
            atomic_write(&path, true, |file| {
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

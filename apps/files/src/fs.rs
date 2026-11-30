use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const PREVIEW_BYTES: usize = 64 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Directory,
    File,
    Link,
    Other,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Directory => "directory",
            Self::File => "file",
            Self::Link => "link",
            Self::Other => "special",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub kind: Kind,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
    pub readonly: bool,
    pub hidden: bool,
    pub link: Option<PathBuf>,
}
pub fn display(value: impl AsRef<str>) -> String {
    value
        .as_ref()
        .chars()
        .flat_map(|c| {
            if c.is_control() {
                c.escape_default().to_string().chars().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}
pub fn path_label(path: &Path) -> String {
    display(path.to_string_lossy())
}
pub fn list(path: &Path) -> io::Result<Vec<Entry>> {
    fs::read_dir(path)?
        .map(|item| {
            let item = item?;
            let path = item.path();
            let meta = fs::symlink_metadata(&path)?;
            let kind = if meta.is_symlink() {
                Kind::Link
            } else if meta.is_dir() {
                Kind::Directory
            } else if meta.is_file() {
                Kind::File
            } else {
                Kind::Other
            };
            let name = item.file_name();
            Ok(Entry {
                name: display(name.to_string_lossy()),
                hidden: name.as_encoded_bytes().starts_with(b"."),
                path: path.clone(),
                kind,
                bytes: meta.len(),
                modified: meta.modified().ok(),
                readonly: meta.permissions().readonly(),
                link: if kind == Kind::Link {
                    fs::read_link(path).ok()
                } else {
                    None
                },
            })
        })
        .collect()
}
pub fn preview(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_symlink() {
        return Ok(format!(
            "Symbolic link → {}\n\nLinks are not followed by the preview.",
            path_label(&fs::read_link(path)?)
        ));
    }
    if meta.is_dir() {
        return Ok("Directory\n\nPress Enter or l in files to open it.".into());
    }
    if !meta.is_file() {
        return Ok("Special file\n\nOnly regular files are read for preview.".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A replaced path must not follow a symlink or block on a FIFO.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Ok("Not a regular file.".into());
    }
    let mut bytes = Vec::new();
    file.take((PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    let truncated = bytes.len() > PREVIEW_BYTES;
    bytes.truncate(PREVIEW_BYTES);
    if bytes.contains(&0) {
        return Ok("Binary file\n\nText preview is unavailable.".into());
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(error) if truncated && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap()
        }
        Err(_) => return Ok("Non-UTF-8 file\n\nText preview is unavailable.".into()),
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
    Ok(result)
}
#[derive(Default, Serialize, Deserialize)]
pub struct Bookmarks {
    pub paths: Vec<PathBuf>,
}
impl Bookmarks {
    pub fn read(path: &Path) -> io::Result<Self> {
        match File::open(path) {
            Ok(file) => {
                let mut saved: Self = serde_json::from_reader(file).map_err(io::Error::other)?;
                saved.paths.sort();
                saved.paths.dedup();
                Ok(saved)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }
    pub fn toggled(&self, path: &Path) -> Self {
        let mut paths = self.paths.clone();
        if paths.contains(&path.to_path_buf()) {
            paths.retain(|p| p != path);
        } else {
            paths.push(path.to_owned());
        }
        paths.sort();
        paths.dedup();
        Self { paths }
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut temp, self).map_err(io::Error::other)?;
        temp.write_all(b"\n")?;
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}
pub fn demo() -> io::Result<tempfile::TempDir> {
    let root = tempfile::Builder::new()
        .prefix("myr-files-demo-")
        .tempdir()?;
    fs::create_dir(root.path().join("notes"))?;
    fs::create_dir(root.path().join("src"))?;
    fs::write(
        root.path().join("README.md"),
        "# Aster workspace\n\nA small collection for exploring Myr Files.\n\n- Browse with j/k; Enter opens a directory.\n- Press v for preview, d for details.\n- Filter with / and sort with s.\n- Press B to bookmark this directory.\n\nAll files in this demo are temporary.\n",
    )?;
    fs::write(
        root.path().join("notes/ideas.md"),
        "# Field notes\n\nMake the common interactions feel effortless.\nKeep domain data in the application.\n",
    )?;
    fs::write(
        root.path().join("src/main.rs"),
        "fn main() {\n    println!(\"Hello, Myr!\");\n}\n",
    )?;
    fs::write(
        root.path().join("palette.json5"),
        "{\n  // A sample palette\n  theme: 'lavender',\n  preview: true,\n  accents: 4,\n}\n",
    )?;
    fs::write(
        root.path().join(".hidden-note"),
        "Toggle hidden files with H.\n",
    )?;
    fs::write(root.path().join("image.bin"), [0, 1, 2, 3])?;
    Ok(root)
}

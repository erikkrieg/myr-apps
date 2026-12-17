use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileIdentity {
    #[cfg(unix)]
    device_inode: (u64, u64),
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(not(unix))]
    created: Option<SystemTime>,
}
impl FileIdentity {
    fn from_metadata(meta: &fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            #[cfg(unix)]
            device_inode: (meta.dev(), meta.ino()),
            #[cfg(unix)]
            changed: (meta.ctime(), meta.ctime_nsec()),
            #[cfg(not(unix))]
            created: meta.created().ok(),
        }
    }
}

// Entries share one directory. Native bytes distinguish its names without
// repeatedly parsing the shared directory into path components during sorting.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileId(Arc<OsStr>);

impl From<PathBuf> for FileId {
    fn from(path: PathBuf) -> Self {
        Self(path.into_os_string().into())
    }
}

impl AsRef<Path> for FileId {
    fn as_ref(&self) -> &Path {
        Path::new(self.0.as_ref())
    }
}

impl std::ops::Deref for FileId {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        self.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: FileId,
    pub name: String,
    pub kind: Kind,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
    pub readonly: bool,
    pub hidden: bool,
    pub link: Option<PathBuf>,
    identity: FileIdentity,
}
impl Entry {
    pub fn verify_edit_target(&self) -> io::Result<()> {
        let meta = fs::symlink_metadata(&self.path)?;
        if !meta.is_file() || self.identity != FileIdentity::from_metadata(&meta) {
            return Err(io::Error::other("File changed since listing"));
        }
        #[cfg(not(unix))]
        if self.identity.created.is_none()
            || self.modified != meta.modified().ok()
            || self.bytes != meta.len()
        {
            return Err(io::Error::other("Cannot verify the listed file"));
        }
        Ok(())
    }
}
pub fn display(value: impl AsRef<str>) -> String {
    let value = value.as_ref();
    let mut text = String::with_capacity(value.len());
    for c in value.chars() {
        if c.is_control() {
            text.extend(c.escape_default());
        } else {
            text.push(c);
        }
    }
    text
}
pub fn path_label(path: &Path) -> String {
    display(path.to_string_lossy())
}
pub fn list(path: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(path)?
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
                identity: FileIdentity::from_metadata(&meta),
                kind,
                bytes: meta.len(),
                modified: meta.modified().ok(),
                readonly: meta.permissions().readonly(),
                link: if kind == Kind::Link {
                    fs::read_link(&path).ok()
                } else {
                    None
                },
                path: path.into(),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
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
        return Ok("Directory\n\nPress Enter in files to open it.".into());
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
    #[serde(with = "bookmark_paths")]
    pub paths: Vec<PathBuf>,
}
mod bookmark_paths {
    use serde::{Deserialize, Deserializer, Serializer, ser::SerializeSeq};
    use std::{ffi::OsString, path::PathBuf};

    // Keep the existing JSON strings where possible. Serde tags other names by platform.
    pub fn serialize<S: Serializer>(paths: &[PathBuf], serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(paths.len()))?;
        for path in paths {
            match path.to_str() {
                Some(text) => seq.serialize_element(text)?,
                None => seq.serialize_element(path.as_os_str())?,
            }
        }
        seq.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<PathBuf>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Text(PathBuf),
            Native(OsString),
        }
        Ok(Vec::<Saved>::deserialize(deserializer)?
            .into_iter()
            .map(|path| match path {
                Saved::Text(path) => path,
                Saved::Native(name) => name.into(),
            })
            .collect())
    }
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
        "Press the period key to toggle hidden files.\n",
    )?;
    fs::write(root.path().join("image.bin"), [0, 1, 2, 3])?;
    Ok(root)
}

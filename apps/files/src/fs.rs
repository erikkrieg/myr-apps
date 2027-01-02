use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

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
    pub fn format_label(&self) -> String {
        if self.kind != Kind::File {
            return self.kind.label().to_owned();
        }
        match self.path.extension().and_then(OsStr::to_str) {
            Some("md" | "markdown") => "Markdown".to_owned(),
            Some("rs") => "Rust".to_owned(),
            Some("txt") => "Text".to_owned(),
            Some(extension)
                if extension.len() <= 8 && extension.chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                extension.to_ascii_uppercase()
            }
            _ => self.kind.label().to_owned(),
        }
    }

    pub fn verify_listed_file(&self) -> io::Result<()> {
        self.verify_file(&fs::symlink_metadata(&self.path)?)
    }

    pub fn verify_file(&self, meta: &fs::Metadata) -> io::Result<()> {
        if !meta.is_file() || self.identity != FileIdentity::from_metadata(meta) {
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
pub fn open_regular(path: &Path) -> io::Result<File> {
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
        return Err(io::Error::other("Not a regular file."));
    }
    Ok(file)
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
#[cfg(test)]
pub fn list(path: &Path) -> io::Result<Vec<Entry>> {
    list_checked(path, || Ok(()))
}

pub fn list_checked(path: &Path, check: impl Fn() -> io::Result<()>) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(path)?
        .map(|item| {
            check()?;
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
pub const DEMO_IMAGE: &str = "sunset.png";

pub struct Demo {
    _sandbox: tempfile::TempDir,
    workspace: PathBuf,
}

impl Demo {
    pub fn path(&self) -> &Path {
        &self.workspace
    }
}

pub fn demo() -> io::Result<Demo> {
    let sandbox = tempfile::Builder::new()
        .prefix("myr-files-demo-")
        .tempdir()?;
    let projects = sandbox.path().join("projects");
    let root = projects.join("aster");
    fs::create_dir_all(&root)?;
    fs::create_dir(projects.join("birch"))?;
    fs::write(
        projects.join("birch/README.md"),
        "# Birch workspace\n\nA sibling of the Aster workspace.\n",
    )?;
    fs::create_dir(root.join("notes"))?;
    fs::create_dir(root.join("src"))?;
    fs::write(
        root.join("README.md"),
        concat!(
            "# Aster workspace\n\n",
            "A small collection for exploring Myr Files.\n\n",
            "- Select sunset.png to preview a picture.\n",
            "- Move with j/k. Press h to go up a folder.\n",
            "- Press l or Enter to open a folder.\n",
            "- Press Enter on a file to open it in its default app.\n",
            "- Switch panes with Shift+H/J/K/L.\n",
            "- Press Esc to go back or o to browse history.\n",
            "- Press v for preview, d for details.\n",
            "- Filter with / and sort with s.\n",
            "- Press B to bookmark this directory.\n\n",
            "All files in this demo are temporary.\n",
        ),
    )?;
    fs::write(
        root.join("notes/ideas.md"),
        "# Field notes\n\nMake the common interactions feel effortless.\nKeep domain data in the application.\n",
    )?;
    fs::write(
        root.join("src/main.rs"),
        "fn main() {\n    println!(\"Hello, Myr!\");\n}\n",
    )?;
    fs::write(
        root.join("palette.json5"),
        "{\n  // A sample palette\n  theme: 'lavender',\n  preview: true,\n  accents: 4,\n}\n",
    )?;
    fs::write(
        root.join(".hidden-note"),
        "Press the period key to toggle hidden files.\n",
    )?;
    fs::write(root.join(DEMO_IMAGE), include_bytes!("../demo/sunset.png"))?;
    Ok(Demo {
        _sandbox: sandbox,
        workspace: root,
    })
}

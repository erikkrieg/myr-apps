use crate::document::Document;
use percent_encoding::percent_decode_str;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::{Arc, Weak},
};
const MAX_BYTES: u64 = 1_048_576;
const MAX_ENTRIES: usize = 4096;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Demo(String),
    File(PathBuf),
    Preview(PathBuf),
}
impl Source {
    pub fn label(&self) -> String {
        match self {
            Self::Demo(s) => s.clone(),
            Self::File(p) | Self::Preview(p) => p.to_string_lossy().replace(char::is_control, "�"),
        }
    }
}
#[derive(Clone)]
pub struct Entry {
    pub source: Source,
    pub label: String,
}
#[derive(Clone)]
pub struct BookRoot(Option<PathBuf>);

pub struct Library {
    pub entries: Vec<Entry>,
    pub root: BookRoot,
    cache: RefCell<BTreeMap<Source, Weak<Document>>>,
}
pub const DEMO: &[(&str, &str)] = &[
    ("welcome.md", include_str!("../demo/welcome.md")),
    ("field-guide.md", include_str!("../demo/field-guide.md")),
    ("observatory.md", include_str!("../demo/observatory.md")),
];
const ARCANE: &[(&str, &str)] = &[
    ("hollow-stars.md", include_str!("../demo/hollow-stars.md")),
    ("letter.md", include_str!("../demo/letter.md")),
];
impl Library {
    pub fn arcane() -> (Self, Option<Source>) {
        let library = Self::bundled(ARCANE);
        let first = library.entries[0].source.clone();
        (library, Some(first))
    }
    pub fn demo() -> Self {
        Self::bundled(DEMO)
    }
    fn bundled(documents: &[(&str, &str)]) -> Self {
        Self {
            root: BookRoot(None),
            entries: documents
                .iter()
                .map(|(name, _)| Entry {
                    source: Source::Demo(name.to_string()),
                    label: name.to_string(),
                })
                .collect(),
            cache: RefCell::default(),
        }
    }
    pub fn file(path: PathBuf) -> Self {
        let label = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        Self {
            root: BookRoot(path.parent().map(Path::to_owned)),
            entries: vec![Entry {
                source: Source::File(path),
                label,
            }],
            cache: RefCell::default(),
        }
    }
    pub fn directory(path: &Path) -> Result<Self, String> {
        let root = path.canonicalize().map_err(|e| e.to_string())?;
        let mut entries = vec![];
        let mut pending = vec![root.clone()];
        let mut inspected = 0;
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
                let entry = entry.map_err(|e| e.to_string())?;
                inspected += 1;
                if inspected > MAX_ENTRIES {
                    return Err(format!(
                        "Library is too large; choose a directory with at most {MAX_ENTRIES} entries"
                    ));
                }
                let name = entry.file_name();
                if skipped(&name) {
                    continue;
                }
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                if kind.is_dir() {
                    pending.push(entry.path());
                } else if kind.is_file() && markdown(&entry.path()) {
                    entries.push(Entry {
                        source: Source::File(entry.path()),
                        label: entry
                            .path()
                            .strip_prefix(&root)
                            .unwrap()
                            .display()
                            .to_string(),
                    });
                }
            }
        }
        entries.sort_by_key(|e| e.label.to_lowercase());
        Ok(Self {
            entries,
            root: BookRoot(Some(root)),
            cache: RefCell::default(),
        })
    }
    pub fn load(&self, source: &Source) -> Result<Arc<Document>, String> {
        if let Some(doc) = self.cache.borrow().get(source).and_then(Weak::upgrade) {
            return Ok(doc);
        }
        let doc = Arc::new(match source {
            Source::Demo(name) => DEMO
                .iter()
                .chain(ARCANE)
                .find(|(n, _)| *n == name)
                .map(|(_, s)| Document::parse(s, name))
                .ok_or_else(|| format!("Document not found: {name}"))?,
            Source::File(path) if !markdown(path) => {
                return Err("Only .md and .markdown documents can be opened".into());
            }
            Source::File(path) => Document::from_file(path, read_markdown(path)?),
            Source::Preview(path) => read_preview(path)?,
        });
        self.remember(source, &doc);
        Ok(doc)
    }
    pub fn remember(&self, source: &Source, doc: &Arc<Document>) {
        let mut cache = self.cache.borrow_mut();
        cache.retain(|_, v| v.strong_count() > 0);
        cache.insert(source.clone(), Arc::downgrade(doc));
    }
    pub fn resolve(&self, from: &Source, link: &str) -> Result<(Source, String), String> {
        self.root.resolve(from, link)
    }
}

impl BookRoot {
    pub fn resolve(&self, from: &Source, link: &str) -> Result<(Source, String), String> {
        let (path, fragment) = link.split_once('#').unwrap_or((link, ""));
        let path: Vec<u8> = percent_decode_str(path).collect();
        if path.starts_with(b"/") || path.iter().any(|&b| matches!(b, b':' | b'?' | b'\\' | 0)) {
            return Err("This reader follows local file links only".into());
        }
        let fragment = percent_decode_str(fragment)
            .decode_utf8()
            .map_err(|_| "Link contains invalid UTF-8")?
            .into_owned();
        if path.is_empty() {
            return Ok((from.clone(), fragment));
        }
        let source = match from {
            Source::Demo(_) => {
                let name = std::str::from_utf8(&path).map_err(|_| "Invalid demo link")?;
                Source::Demo(name.trim_start_matches("./").to_string())
            }
            Source::File(p) | Source::Preview(p) => {
                let path = self.link_path(p, &native_path(path)?)?;
                if markdown(&path) {
                    Source::File(path)
                } else {
                    Source::Preview(path)
                }
            }
        };
        Ok((source, fragment))
    }
    fn link_path(&self, from: &Path, relative: &Path) -> Result<PathBuf, String> {
        let denied = "Cannot open link outside the visible library";
        let root = self.0.as_deref().ok_or(denied)?;
        let mut path = from
            .parent()
            .filter(|p| p.starts_with(root))
            .ok_or(denied)?
            .to_owned();
        let mut parts = relative.components().peekable();
        while let Some(component) = parts.next() {
            match component {
                Component::CurDir => (),
                Component::ParentDir if path != root => {
                    path.pop();
                }
                Component::Normal(name) if !skipped(name) => {
                    path.push(name);
                    let meta = fs::symlink_metadata(&path)
                        .map_err(|e| format!("Cannot open link: {e}"))?;
                    if meta.is_symlink() {
                        return Err("Cannot open link through a symlink".into());
                    }
                    if parts.peek().is_some() && !meta.is_dir() {
                        return Err("Cannot open link through a file".into());
                    }
                }
                _ => return Err(denied.into()),
            }
        }
        let path = path
            .canonicalize()
            .map_err(|e| format!("Cannot open link: {e}"))?;
        let local = path.strip_prefix(root).map_err(|_| denied)?;
        if local.iter().any(skipped) || !path.is_file() {
            return Err("Cannot open link: expected a visible file".into());
        }
        Ok(path)
    }
}

pub fn open_file(path: &Path) -> Result<fs::File, String> {
    let failed = |e| format!("{}: {e}", path.display());
    let meta = fs::symlink_metadata(path).map_err(failed)?;
    if !meta.is_file() || path.canonicalize().ok().as_deref() != Some(path) {
        return Err("Document path changed since discovery".into());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A link target can be replaced by a FIFO or symlink after discovery.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = options.open(path).map_err(failed)?;
    if !file.metadata().map_err(failed)?.is_file() {
        return Err("Expected a regular file".into());
    }
    Ok(file)
}

pub fn read_markdown(path: &Path) -> Result<String, String> {
    let file = open_file(path)?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_BYTES {
        return Err("Document exceeds 1 MiB".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Document exceeds 1 MiB".into());
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn read_preview(path: &Path) -> Result<Document, String> {
    let failed = |e| format!("{}: {e}", path.display());
    let mut file = open_file(path)?;
    let meta = file.metadata().map_err(failed)?;
    let mut bytes = Vec::new();
    #[cfg(feature = "kitty")]
    {
        file.by_ref()
            .take(12)
            .read_to_end(&mut bytes)
            .map_err(failed)?;
        if myr_app_picture::is_picture(&bytes) {
            return Ok(Document::picture(path, meta.len()));
        }
    }
    let too_large = || {
        Ok(Document::details(
            path,
            meta.len(),
            "This file exceeds the 1 MiB preview limit.",
        ))
    };
    if meta.len() > MAX_BYTES {
        return too_large();
    }
    file.by_ref()
        .take(MAX_BYTES + 1 - bytes.len() as u64)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MAX_BYTES {
        return too_large();
    }
    match std::str::from_utf8(&bytes) {
        Ok("") => Ok(Document::details(path, 0, "This file is empty.")),
        Ok(text) if !text.contains('\0') => Ok(Document::source(path, text)),
        _ => Ok(Document::details(
            path,
            meta.len(),
            "This file contains binary data or isn't UTF-8 text.",
        )),
    }
}

fn native_path(bytes: Vec<u8>) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(std::ffi::OsString::from_vec(bytes).into())
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(bytes)
            .map(PathBuf::from)
            .map_err(|_| "Invalid link path".into())
    }
}
fn skipped(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
        || matches!(name.to_str(), Some("target" | "node_modules"))
}
fn markdown(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_links_decode_spaces_and_fragments_without_fetching_urls() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "# A").unwrap();
        fs::write(dir.path().join("two words.md"), "# Two").unwrap();
        let lib = Library::directory(dir.path()).unwrap();
        let src = Source::File(dir.path().join("a.md").canonicalize().unwrap());
        let (target, fragment) = lib.resolve(&src, "two%20words.md#two").unwrap();
        assert_eq!(fragment, "two");
        assert_eq!(lib.load(&target).unwrap().title, "Two");
        assert!(lib.resolve(&src, "https://example.com").is_err());
        assert!(lib.resolve(&src, "missing.md").is_err());
        let first = lib.load(&src).unwrap();
        assert!(Arc::ptr_eq(&first, &lib.load(&src).unwrap()));
    }
    #[test]
    fn links_stay_in_the_opened_book_and_skip_hidden_entries() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("book");
        fs::create_dir_all(root.join("parts")).unwrap();
        fs::write(root.join("parts/a.md"), "# A").unwrap();
        fs::write(root.join("two words.markdown"), "# Été 界").unwrap();
        fs::write(root.join("notes.txt"), "notes").unwrap();
        fs::write(root.join(".private.txt"), "private").unwrap();
        fs::write(root.join(".draft.md"), "# Draft").unwrap();
        fs::write(dir.path().join("outside.md"), "# Outside").unwrap();
        for hidden in [".notes", "target", "node_modules"] {
            fs::create_dir(root.join(hidden)).unwrap();
            fs::write(root.join(hidden).join("a.md"), "# Hidden").unwrap();
        }
        let book = Library::directory(&root).unwrap();
        assert_eq!(book.entries.len(), 2);
        let chapter = Source::File(root.join("parts/a.md"));
        let link = "../two%20words.markdown#%C3%A9t%C3%A9-%E7%95%8C";
        let (target, id) = book.resolve(&chapter, link).unwrap();
        assert_eq!(id, "été-界");
        assert_eq!(book.load(&target).unwrap().anchor(&id).unwrap().block, 0);
        let (linked, _) = book.resolve(&chapter, "../notes.txt").unwrap();
        assert_eq!(book.load(&linked).unwrap().title, "notes.txt");
        let single = Library::file(root.join("parts/a.md"));
        assert!(single.resolve(&chapter, "../notes.txt").is_err());
        assert!(single.resolve(&chapter, link).is_err());
        for denied in [
            "../../outside.md",
            "%2e%2e/%2E%2E%2Foutside.md",
            "../../book/parts/a.md",
            "../%2edraft.md",
            "../.notes/a.md",
            "../target/a.md",
            "../node_modules/a.md",
            "../.private.txt",
            "a.md/../a.md",
            "a.md#%ff",
            "file%3A///a.md",
            "%2F%2Fhost/chapter.md",
            "%5C%5Chost%5Cchapter.md",
        ] {
            assert!(book.resolve(&chapter, denied).is_err(), "{denied}");
        }
        let absolute = root.join("parts/a.md");
        assert!(book.resolve(&chapter, absolute.to_str().unwrap()).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn native_filenames_survive_and_symlink_components_are_refused() {
        use std::os::unix::{ffi::OsStrExt, fs::symlink};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let bytes = b"chapter-\xff.md";
        let decoded = native_path(bytes.to_vec()).unwrap();
        assert_eq!(decoded.as_os_str(), OsStr::from_bytes(bytes));
        let name = "chapter-#.md";
        fs::write(root.join(name), "# Native").unwrap();
        fs::write(root.join("a.md"), "# A").unwrap();
        symlink("a.md", root.join("alias.md")).unwrap();
        fs::write(root.join("text.rs"), "fn main() {}").unwrap();
        symlink("text.rs", root.join("alias.rs")).unwrap();
        symlink(".", root.join("alias")).unwrap();
        let book = Library::directory(&root).unwrap();
        assert_eq!(book.entries.len(), 2);
        let src = Source::File(root.join("a.md"));
        let (native, _) = book.resolve(&src, "chapter-%23.md").unwrap();
        assert_eq!(native, Source::File(root.join(name)));
        assert_eq!(book.load(&native).unwrap().title, "Native");
        assert!(book.resolve(&src, "alias.md").is_err());
        assert!(book.resolve(&src, "alias/a.md").is_err());
        assert!(book.resolve(&src, "alias.rs").is_err());
        assert!(book.resolve(&src, "alias/text.rs").is_err());
        fs::remove_file(root.join("a.md")).unwrap();
        symlink(name, root.join("a.md")).unwrap();
        assert!(book.load(&src).is_err());
    }
    #[test]
    fn document_limits_and_non_markdown_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("huge.md");
        fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        fs::write(root.join("invalid.md"), [0xff]).unwrap();
        fs::write(root.join("data.json"), "{}").unwrap();
        let lib = Library::directory(&root).unwrap();
        assert!(lib.load(&Source::File(path)).is_err());
        assert!(lib.load(&Source::File(root.join("invalid.md"))).is_err());
        assert!(lib.load(&Source::File(root.join("data.json"))).is_err());
    }
}

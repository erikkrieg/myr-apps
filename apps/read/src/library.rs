use crate::document::Document;
use percent_encoding::percent_decode_str;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};
const MAX_BYTES: u64 = 1_048_576;
const MAX_ENTRIES: usize = 4096;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Demo(String),
    File(PathBuf),
}
impl Source {
    pub fn label(&self) -> String {
        match self {
            Self::Demo(s) => s.clone(),
            Self::File(p) => p.display().to_string(),
        }
    }
}
#[derive(Clone)]
pub struct Entry {
    pub source: Source,
    pub label: String,
}
pub struct Library {
    pub entries: Vec<Entry>,
    cache: RefCell<BTreeMap<Source, Weak<Document>>>,
}
pub const DEMO: &[(&str, &str)] = &[
    ("welcome.md", include_str!("../demo/welcome.md")),
    ("field-guide.md", include_str!("../demo/field-guide.md")),
    ("observatory.md", include_str!("../demo/observatory.md")),
];
impl Library {
    pub fn demo() -> Self {
        Self {
            entries: DEMO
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
                if name.to_string_lossy().starts_with('.')
                    || matches!(name.to_str(), Some("target" | "node_modules"))
                {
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
            cache: RefCell::default(),
        })
    }
    pub fn load(&self, source: &Source) -> Result<Arc<Document>, String> {
        if let Some(doc) = self.cache.borrow().get(source).and_then(Weak::upgrade) {
            return Ok(doc);
        }
        let text = match source {
            Source::Demo(name) => DEMO
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, s)| s.to_string())
                .ok_or_else(|| format!("Document not found: {name}"))?,
            Source::File(path) => {
                if !markdown(path) {
                    return Err("Only .md and .markdown documents can be opened".into());
                }
                let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
                if !meta.is_file() || meta.len() > MAX_BYTES {
                    return Err("Open a regular Markdown file up to 1 MiB".into());
                }
                let mut text = String::new();
                fs::File::open(path)
                    .and_then(|f| f.take(MAX_BYTES + 1).read_to_string(&mut text))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                if text.len() > MAX_BYTES as usize {
                    return Err("Document exceeds 1 MiB".into());
                }
                text
            }
        };
        let doc = Arc::new(Document::parse(&text, &source.label()));
        let mut cache = self.cache.borrow_mut();
        cache.retain(|_, v| v.strong_count() > 0);
        cache.insert(source.clone(), Arc::downgrade(&doc));
        Ok(doc)
    }
    pub fn resolve(&self, from: &Source, link: &str) -> Result<(Source, String), String> {
        let (path, fragment) = link.split_once('#').unwrap_or((link, ""));
        if path.contains(':') || path.starts_with("//") || path.contains('?') {
            return Err("This reader follows local Markdown links only".into());
        }
        let decode = |s: &str| {
            percent_decode_str(s)
                .decode_utf8()
                .map(|v| v.into_owned())
                .map_err(|_| "Link contains invalid UTF-8".to_string())
        };
        let path = decode(path)?;
        let fragment = decode(fragment)?;
        if path.is_empty() {
            return Ok((from.clone(), fragment));
        }
        let source = match from {
            Source::Demo(_) => Source::Demo(path.trim_start_matches("./").to_string()),
            Source::File(p) => Source::File(
                p.parent()
                    .unwrap_or(Path::new("."))
                    .join(path)
                    .canonicalize()
                    .map_err(|e| format!("Cannot open link: {e}"))?,
            ),
        };
        Ok((source, fragment))
    }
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
    fn document_limits_and_non_markdown_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.md");
        fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        let lib = Library::demo();
        assert!(lib.load(&Source::File(path)).is_err());
        assert!(
            lib.load(&Source::File(dir.path().join("data.json")))
                .is_err()
        );
    }
}

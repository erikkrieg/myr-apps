use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

pub type Patch = BTreeMap<String, String>;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub project: String,
    pub notes: String,
}
impl Task {
    pub fn blank(id: u64) -> Self {
        Self {
            id,
            title: String::new(),
            status: "todo".into(),
            priority: "normal".into(),
            project: String::new(),
            notes: String::new(),
        }
    }
    pub fn apply(&mut self, patch: &Patch) -> Result<(), String> {
        for (field, value) in patch {
            *match field.as_str() {
                "title" => &mut self.title,
                "status" => &mut self.status,
                "priority" => &mut self.priority,
                "project" => &mut self.project,
                "notes" => &mut self.notes,
                _ => return Err(format!("Unknown task field {field}")),
            } = value.clone();
        }
        self.validate()
    }
    fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() || self.title.chars().count() > 200 {
            return Err("Title must contain 1–200 characters".into());
        }
        if !["todo", "doing", "done"].contains(&self.status.as_str()) {
            return Err("Choose todo, doing or done".into());
        }
        if !["low", "normal", "high"].contains(&self.priority.as_str()) {
            return Err("Choose low, normal or high priority".into());
        }
        if self.project.chars().count() > 120 || self.project.contains(['\n', '\r']) {
            return Err("Project must be a single line of at most 120 characters".into());
        }
        if self.notes.chars().count() > 10_000 {
            return Err("Notes must be at most 10,000 characters".into());
        }
        if self.title.contains(['\n', '\r']) {
            return Err("Title must be a single line".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u8,
    tasks: Vec<Task>,
}
impl Document {
    fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("Unsupported todo file version".into());
        }
        let mut ids = BTreeSet::new();
        for task in &self.tasks {
            if task.id == 0 || !ids.insert(task.id) {
                return Err("Task IDs must be unique and nonzero".into());
            }
            task.validate()?;
        }
        Ok(())
    }
}
const CONFLICT: &str = "Tasks changed on disk. Copy your draft before reopening.";

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileId {
    #[cfg(unix)]
    device_inode: (u64, u64),
}
impl FileId {
    fn checked(metadata: fs::Metadata) -> Result<Self, String> {
        if !metadata.is_file() {
            return Err("Use a regular file for tasks and lock files. Links are refused.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.nlink() != 1 {
                return Err("Use a task file and lock file without hard links.".into());
            }
            Ok(Self {
                device_inode: (metadata.dev(), metadata.ino()),
            })
        }
        #[cfg(not(unix))]
        Ok(Self {})
    }
    fn at(path: &Path) -> Result<Option<Self>, String> {
        match fs::symlink_metadata(path) {
            Ok(metadata) => Self::checked(metadata).map(Some),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn of(file: &File) -> Result<Self, String> {
        Self::checked(file.metadata().map_err(|e| e.to_string())?)
    }
}
#[derive(PartialEq, Eq)]
struct Revision {
    id: FileId,
    bytes: Vec<u8>,
}
impl Revision {
    fn read(path: &Path) -> Result<Option<Self>, String> {
        let Some(id) = FileId::at(path)? else {
            return Ok(None);
        };
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        if FileId::of(&file)? != id {
            return Err(CONFLICT.into());
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if FileId::at(path)? != Some(id) {
            return Err(CONFLICT.into());
        }
        Ok(Some(Self { id, bytes }))
    }
}
pub struct Store {
    pub tasks: Vec<Task>,
    pub path: Option<PathBuf>,
    baseline: Option<Revision>,
    _lock: Option<File>,
    #[cfg(test)]
    pub(super) before_commit: Option<fn(&Path)>,
}
impl Store {
    pub fn demo() -> Self {
        let tasks = [
            (
                "Plan the weekend",
                "todo",
                "normal",
                "Home",
                "Pick a walk and check the weather.",
            ),
            (
                "Book a campsite",
                "doing",
                "high",
                "Outdoors",
                "Compare two nearby parks.",
            ),
            (
                "Fix the bike light",
                "todo",
                "high",
                "Home",
                "Check batteries before replacing the light.",
            ),
            (
                "Read the field guide",
                "done",
                "low",
                "Outdoors",
                "Keep notes on the birds we spot.",
            ),
            (
                "Sketch a small TUI",
                "todo",
                "normal",
                "Workshop",
                "Try keyboard and mouse interaction.",
            ),
            (
                "Organize photographs",
                "doing",
                "low",
                "Home",
                "Choose favorites for the album.",
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (title, status, priority, project, notes))| Task {
            id: i as u64 + 1,
            title: title.into(),
            status: status.into(),
            priority: priority.into(),
            project: project.into(),
            notes: notes.into(),
        })
        .collect();
        Self {
            tasks,
            path: None,
            baseline: None,
            _lock: None,
            #[cfg(test)]
            before_commit: None,
        }
    }
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        fs::create_dir_all(path.parent().ok_or("Missing data directory")?)
            .map_err(|e| e.to_string())?;
        let mut lock_path = path.as_os_str().to_os_string();
        lock_path.push(".lock");
        let lock_path = Path::new(&lock_path);
        let create_lock = FileId::at(lock_path)?.is_none();
        let lock = OpenOptions::new()
            .create_new(create_lock)
            .read(true)
            .write(true)
            .open(lock_path)
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|e| format!("Cannot lock task file (it may already be open): {e}"))?;
        if FileId::at(lock_path)? != Some(FileId::of(&lock)?) {
            return Err("Task lock changed while opening.".into());
        }
        let baseline = Revision::read(&path)?;
        let document: Document = match &baseline {
            Some(saved) => serde_json::from_slice(&saved.bytes)
                .map_err(|e| format!("Cannot read tasks: {e}"))?,
            None => Document {
                version: 1,
                tasks: vec![],
            },
        };
        document.validate()?;
        Ok(Self {
            tasks: document.tasks,
            path: Some(path),
            baseline,
            _lock: Some(lock),
            #[cfg(test)]
            before_commit: None,
        })
    }
    fn target_positions(&self, targets: &[u64]) -> impl Iterator<Item = Option<usize>> {
        let positions = (targets.len() > 1).then(|| {
            let mut positions = HashMap::with_capacity(self.tasks.len());
            for (index, task) in self.tasks.iter().enumerate() {
                positions.entry(task.id).or_insert(index);
            }
            positions
        });
        targets.iter().map(move |id| match &positions {
            Some(index) => index.get(id).copied(),
            None => self.tasks.iter().position(|task| task.id == *id),
        })
    }
    pub fn tasks_for_edit(&self, targets: &[u64]) -> Vec<&Task> {
        self.target_positions(targets)
            .flatten()
            .map(|index| &self.tasks[index])
            .collect()
    }
    pub fn save(&mut self, targets: &[u64], patch: &Patch) -> Result<Vec<u64>, String> {
        let mut next = self.tasks.clone();
        let ids = if targets.is_empty() {
            let id = next
                .iter()
                .map(|t| t.id)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or("Task IDs exhausted")?;
            let mut task = Task::blank(id);
            task.apply(patch)?;
            next.push(task);
            vec![id]
        } else {
            for position in self.target_positions(targets) {
                let index = position.ok_or("A selected task no longer exists")?;
                next[index].apply(patch)?;
            }
            targets.to_vec()
        };
        let document = Document {
            version: 1,
            tasks: next,
        };
        document.validate()?;
        if let Some(path) = &self.path {
            let mut bytes = serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes)
                .and_then(|()| file.as_file().sync_all())
                .map_err(|e| e.to_string())?;
            let id = FileId::of(file.as_file())?;
            #[cfg(test)]
            if let Some(intervene) = self.before_commit.take() {
                intervene(path);
            }
            if self.baseline.is_some() {
                if Revision::read(path)? != self.baseline {
                    return Err(CONFLICT.into());
                }
                file.persist(path).map_err(|e| e.to_string())?;
            } else {
                file.persist_noclobber(path).map_err(|e| {
                    if e.error.kind() == ErrorKind::AlreadyExists {
                        CONFLICT.into()
                    } else {
                        e.to_string()
                    }
                })?;
            }
            self.baseline = Some(Revision { id, bytes });
        }
        self.tasks = document.tasks;
        Ok(ids)
    }
}
#[cfg(test)]
mod batch_tests;
#[cfg(test)]
mod tests {
    use super::*;
    fn patch(values: &[(&str, &str)]) -> Patch {
        values
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
    #[test]
    fn batch_changes_only_named_fields_and_preserves_other_records() {
        let mut store = Store::demo();
        let before = store.tasks.clone();
        store
            .save(&[1, 3], &patch(&[("status", "done"), ("project", "")]))
            .unwrap();
        for (task, old) in store.tasks.iter().zip(before) {
            assert_eq!(task.title, old.title);
            assert_eq!(task.priority, old.priority);
            assert_eq!(task.notes, old.notes);
            if [1, 3].contains(&task.id) {
                assert_eq!(task.status, "done");
                assert_eq!(task.project, "");
            } else {
                assert_eq!(*task, old);
            }
        }
    }
    #[test]
    fn invalid_batch_or_missing_target_changes_nothing() {
        let mut store = Store::demo();
        let before = store.tasks.clone();
        assert!(store.save(&[1, 2], &patch(&[("title", "")])).is_err());
        assert!(
            store
                .save(&[1, 999], &patch(&[("status", "done")]))
                .is_err()
        );
        assert_eq!(store.tasks, before);
    }
    #[test]
    fn persists_reopens_locks_and_refuses_external_edits() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        assert!(Store::load(path.clone()).is_err());
        assert_eq!(
            store.save(&[], &patch(&[("title", "New task")])).unwrap(),
            vec![1]
        );
        drop(store);
        let mut store = Store::load(path.clone()).unwrap();
        assert_eq!(store.tasks[0].title, "New task");
        let before = store.tasks.clone();
        fs::write(&path, b"external change").unwrap();
        assert!(store.save(&[1], &patch(&[("title", "Changed")])).is_err());
        assert_eq!(store.tasks, before);
        assert_eq!(fs::read(&path).unwrap(), b"external change");
    }
    #[test]
    fn deletion_during_save_does_not_recreate_tasks() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        store.save(&[], &patch(&[("title", "Original")])).unwrap();
        let before = store.tasks.clone();
        store.before_commit = Some(|path| fs::remove_file(path).unwrap());
        assert!(store.save(&[1], &patch(&[("title", "Draft")])).is_err());
        assert!(!path.try_exists().unwrap());
        assert_eq!(store.tasks, before);
    }
    #[cfg(unix)]
    #[test]
    fn links_at_load_or_commit_leave_both_names_intact() {
        use std::os::unix::fs::{MetadataExt, symlink};
        for hard in [false, true] {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("tasks.json");
            let other = folder.path().join("other.json");
            let mut store = Store::load(path.clone()).unwrap();
            store.save(&[], &patch(&[("title", "Original")])).unwrap();
            let before = fs::read(&path).unwrap();
            store.before_commit = Some(if hard {
                |path: &Path| fs::hard_link(path, path.with_file_name("other.json")).unwrap()
            } else {
                |path: &Path| {
                    let other = path.with_file_name("other.json");
                    fs::rename(path, &other).unwrap();
                    symlink(other, path).unwrap();
                }
            });
            assert!(store.save(&[1], &patch(&[("title", "Draft")])).is_err());
            assert_eq!(store.tasks[0].title, "Original");
            drop(store);
            assert!(Store::load(path.clone()).is_err());
            assert_eq!(fs::read(&path).unwrap(), before);
            assert_eq!(fs::read(&other).unwrap(), before);
            if hard {
                assert_eq!(
                    fs::metadata(&path).unwrap().ino(),
                    fs::metadata(&other).unwrap().ino()
                );
            } else {
                assert_eq!(fs::read_link(path).unwrap(), other);
            }
        }
    }
    #[cfg(unix)]
    #[test]
    fn dangling_task_and_lock_links_are_never_created_through() {
        use std::os::unix::fs::symlink;
        for name in ["tasks.json", "tasks.json.lock"] {
            let folder = tempfile::tempdir().unwrap();
            let link = folder.path().join(name);
            let other = folder.path().join("missing");
            symlink(&other, &link).unwrap();
            assert!(Store::load(folder.path().join("tasks.json")).is_err());
            assert_eq!(fs::read_link(link).unwrap(), other);
            assert!(!other.try_exists().unwrap());
        }
    }
    #[cfg(unix)]
    #[test]
    fn first_save_preserves_a_dangling_link_created_during_commit() {
        use std::os::unix::fs::symlink;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        store.before_commit = Some(|path| symlink("missing", path).unwrap());
        assert!(store.save(&[], &patch(&[("title", "Draft")])).is_err());
        assert_eq!(fs::read_link(path).unwrap(), Path::new("missing"));
        assert!(!folder.path().join("missing").try_exists().unwrap());
        assert!(store.tasks.is_empty());
    }
    #[cfg(unix)]
    #[test]
    fn same_bytes_replaced_during_save_are_a_new_revision() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        store.save(&[], &patch(&[("title", "Original")])).unwrap();
        let before = fs::read(&path).unwrap();
        store.before_commit = Some(|path| {
            let other = path.with_file_name("replacement");
            fs::copy(path, &other).unwrap();
            fs::rename(other, path).unwrap();
        });
        assert!(store.save(&[1], &patch(&[("title", "Draft")])).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(store.tasks[0].title, "Original");
    }
    #[test]
    fn malformed_data_is_never_replaced_with_an_empty_store() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        for source in ["not json", r#"{"version":2,"tasks":[]}"#] {
            fs::write(&path, source).unwrap();
            assert!(Store::load(path.clone()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), source);
        }
    }
    #[test]
    fn write_failure_leaves_all_records_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::demo();
        let before = store.tasks.clone();
        store.path = Some(temp.path().join("missing/tasks.json"));
        assert!(store.save(&[1, 2], &patch(&[("status", "done")])).is_err());
        assert_eq!(store.tasks, before);
    }
}

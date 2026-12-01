use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::Write,
    path::PathBuf,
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
pub struct Store {
    pub tasks: Vec<Task>,
    pub path: Option<PathBuf>,
    baseline: Option<Vec<u8>>,
    _lock: Option<File>,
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
        }
    }
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        fs::create_dir_all(path.parent().ok_or("Missing data directory")?)
            .map_err(|e| e.to_string())?;
        let mut lock_path = path.as_os_str().to_os_string();
        lock_path.push(".lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|e| format!("Cannot lock task file (it may already be open): {e}"))?;
        let baseline = Self::read(&path)?;
        let document: Document = match &baseline {
            Some(bytes) => {
                serde_json::from_slice(bytes).map_err(|e| format!("Cannot read tasks: {e}"))?
            }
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
        })
    }
    fn read(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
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
            for id in targets {
                next.iter_mut()
                    .find(|t| t.id == *id)
                    .ok_or("A selected task no longer exists")?
                    .apply(patch)?;
            }
            targets.to_vec()
        };
        let document = Document {
            version: 1,
            tasks: next,
        };
        document.validate()?;
        if let Some(path) = &self.path {
            if Self::read(path)? != self.baseline {
                return Err("Tasks changed on disk; reopen before saving".into());
            }
            let mut bytes = serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes)
                .and_then(|()| file.as_file().sync_all())
                .map_err(|e| e.to_string())?;
            file.persist(path).map_err(|e| e.to_string())?;
            self.baseline = Some(bytes);
        }
        self.tasks = document.tasks;
        Ok(ids)
    }
}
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
    fn malformed_data_is_never_replaced_with_an_empty_store() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        fs::write(&path, b"not json").unwrap();
        assert!(Store::load(path.clone()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"not json");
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

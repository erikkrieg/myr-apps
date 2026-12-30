use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File, OpenOptions, TryLockError},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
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
const CONFLICT: &str = "Task file changed on disk. Try again.";
const BUSY: &str = "Task file is busy. Close any older Todo instance and try again.";
pub const TASK_CONFLICT: &str =
    "Conflict: a selected task changed or was deleted. Copy your draft before reopening.";

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    #[cfg(unix)]
    device_inode: (u64, u64),
    len: u64,
    modified: Option<SystemTime>,
}
impl FileStamp {
    fn checked(metadata: fs::Metadata) -> Result<Self, String> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        if !metadata.is_file() {
            return Err("Use a regular file for tasks and lock files. Links are refused.".into());
        }
        #[cfg(unix)]
        if metadata.nlink() != 1 {
            return Err("Use a task file and lock file without hard links.".into());
        }
        Ok(Self {
            #[cfg(unix)]
            device_inode: (metadata.dev(), metadata.ino()),
            len: metadata.len(),
            modified: metadata.modified().ok(),
        })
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
struct TaskLock {
    path: PathBuf,
    file: File,
}
impl TaskLock {
    fn acquire(path: &Path) -> Result<Self, String> {
        let mut name = path.as_os_str().to_os_string();
        name.push(".lock");
        let path = PathBuf::from(name);
        let file = match File::create_new(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                FileStamp::at(&path)?;
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&path)
                    .map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        };
        let mut retries = 10;
        while let Err(error) = file.try_lock() {
            match error {
                TryLockError::WouldBlock if retries > 0 => {
                    retries -= 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
                TryLockError::WouldBlock => return Err(BUSY.into()),
                e => return Err(format!("Cannot lock task file: {e}")),
            }
        }
        let lock = Self { path, file };
        lock.check()?;
        Ok(lock)
    }
    fn check(&self) -> Result<(), String> {
        if FileStamp::at(&self.path)? != Some(FileStamp::of(&self.file)?) {
            return Err("Task lock changed. Try again.".into());
        }
        Ok(())
    }
}
#[derive(PartialEq, Eq)]
struct Revision {
    stamp: FileStamp,
    bytes: Vec<u8>,
}
impl Revision {
    fn read(path: &Path) -> Result<Option<Self>, String> {
        let Some(stamp) = FileStamp::at(path)? else {
            return Ok(None);
        };
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        if FileStamp::of(&file)? != stamp {
            return Err(CONFLICT.into());
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if FileStamp::at(path)? != Some(stamp) {
            return Err(CONFLICT.into());
        }
        Ok(Some(Self { stamp, bytes }))
    }
    fn tasks(&self) -> Result<Vec<Task>, String> {
        let document: Document =
            serde_json::from_slice(&self.bytes).map_err(|e| format!("Cannot read tasks: {e}"))?;
        document.validate()?;
        Ok(document.tasks)
    }
}
#[derive(Default)]
pub struct Store {
    pub tasks: Vec<Task>,
    pub path: Option<PathBuf>,
    baseline: Option<Revision>,
    last_poll: Option<(FileStamp, Option<String>)>,
    highest_id: u64,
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
            ..Self::default()
        }
    }
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        fs::create_dir_all(path.parent().ok_or("Missing data directory")?)
            .map_err(|e| e.to_string())?;
        let _lock = TaskLock::acquire(&path)?;
        let mut store = Self {
            path: Some(path),
            ..Self::default()
        };
        store.refresh()?;
        Ok(store)
    }
    fn changes(&mut self) -> Result<Option<(Revision, Vec<Task>)>, String> {
        let Some(path) = &self.path else {
            return Ok(None);
        };
        let Some(revision) = Revision::read(path)? else {
            return if self.baseline.is_some() {
                Err("Conflict: task file was deleted. Restore it before saving.".into())
            } else {
                Ok(None)
            };
        };
        if self.baseline.as_ref() == Some(&revision) {
            return Ok(None);
        }
        let tasks = revision.tasks().inspect_err(|error| {
            self.last_poll = Some((revision.stamp, Some(error.clone())));
        })?;
        self.highest_id = tasks.iter().map(|t| t.id).fold(self.highest_id, u64::max);
        Ok(Some((revision, tasks)))
    }
    pub fn refresh(&mut self) -> Result<bool, String> {
        if let (Some(path), Some((stamp, error))) = (&self.path, &self.last_poll)
            && stamp.modified.is_some()
            && FileStamp::at(path)? == Some(*stamp)
        {
            return error.clone().map_or(Ok(false), Err);
        }
        let changes = self.changes()?;
        let changed = changes.is_some();
        if let Some((revision, tasks)) = changes {
            self.baseline = Some(revision);
            self.tasks = tasks;
        }
        self.last_poll = self.baseline.as_ref().map(|r| (r.stamp, None));
        Ok(changed)
    }
    fn target_positions(tasks: &[Task], targets: &[u64]) -> impl Iterator<Item = Option<usize>> {
        let positions = (targets.len() > 1).then(|| {
            let mut positions = HashMap::with_capacity(tasks.len());
            for (index, task) in tasks.iter().enumerate() {
                positions.entry(task.id).or_insert(index);
            }
            positions
        });
        targets.iter().map(move |id| match &positions {
            Some(index) => index.get(id).copied(),
            None => tasks.iter().position(|task| task.id == *id),
        })
    }
    pub fn tasks_for_edit(&self, targets: &[u64]) -> Vec<&Task> {
        Self::target_positions(&self.tasks, targets)
            .flatten()
            .map(|index| &self.tasks[index])
            .collect()
    }
    pub fn save(&mut self, targets: &[u64], patch: &Patch) -> Result<Vec<u64>, String> {
        let lock = self.path.as_deref().map(TaskLock::acquire).transpose()?;
        // A failed write may reveal different bytes with the same file stamp.
        self.last_poll = None;
        let (latest, mut next) = match self.changes()? {
            Some((revision, tasks)) => (Some(revision), tasks),
            None => (None, self.tasks.clone()),
        };
        let ids = if targets.is_empty() {
            let id = next
                .iter()
                .map(|t| t.id)
                .fold(self.highest_id, u64::max)
                .checked_add(1)
                .ok_or("Task IDs exhausted")?;
            let mut task = Task::blank(id);
            task.apply(patch)?;
            next.push(task);
            vec![id]
        } else {
            let positions = Self::target_positions(&next, targets).collect::<Vec<_>>();
            if latest.is_some()
                && positions
                    .iter()
                    .flatten()
                    .map(|&i| &next[i])
                    .ne(self.tasks_for_edit(targets))
            {
                return Err(TASK_CONFLICT.into());
            }
            for position in positions {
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
        if let (Some(path), Some(lock)) = (&self.path, lock) {
            let mut bytes = serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes)
                .and_then(|()| file.as_file().sync_all())
                .map_err(|e| e.to_string())?;
            let stamp = FileStamp::of(file.as_file())?;
            #[cfg(test)]
            if let Some(intervene) = self.before_commit.take() {
                intervene(path);
            }
            lock.check()?;
            if let Some(expected) = latest.as_ref().or(self.baseline.as_ref()) {
                if Revision::read(path)?.as_ref() != Some(expected) {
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
            self.baseline = Some(Revision { stamp, bytes });
            self.last_poll = Some((stamp, None));
        }
        if targets.is_empty() {
            self.highest_id = ids[0];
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
    fn a_session_lock_reports_contention_and_allows_retry_after_release() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        let held = TaskLock::acquire(&path).unwrap();
        assert!(matches!(Store::load(path.clone()), Err(e) if e == BUSY));
        let draft = patch(&[("title", "Retry")]);
        assert_eq!(store.save(&[], &draft).unwrap_err(), BUSY);
        assert!(store.tasks.is_empty());
        assert!(!path.exists());
        drop(held);
        assert_eq!(store.save(&[], &draft).unwrap(), [1]);
    }
    fn write_with_fixed_time(path: &Path, data: &str) {
        let mut file = File::create(path).unwrap();
        file.write_all(data.as_bytes()).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000))
            .unwrap();
    }
    #[test]
    fn polling_reuses_a_validation_error_but_saving_rechecks_the_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        write_with_fixed_time(&path, "{]");
        let error = store.refresh().unwrap_err();
        write_with_fixed_time(&path, "{}");
        assert_eq!(store.refresh().unwrap_err(), error);
        let new_error = store.save(&[], &patch(&[("title", "Draft")])).unwrap_err();
        assert_ne!(new_error, error);
        assert_eq!(store.refresh().unwrap_err(), new_error);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{}");
    }
    #[test]
    fn save_checks_contents_even_when_the_refresh_stamp_matches() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        store.save(&[], &patch(&[("title", "First")])).unwrap();
        let original = fs::read_to_string(&path).unwrap();
        write_with_fixed_time(&path, &original);
        store.refresh().unwrap();
        let changed = original.replace("First", "Other");
        write_with_fixed_time(&path, &changed);
        assert!(!store.refresh().unwrap());
        assert_eq!(
            store.save(&[1], &patch(&[("notes", "Draft")])).unwrap_err(),
            TASK_CONFLICT
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), changed);
        assert!(store.refresh().unwrap());
        assert_eq!(store.tasks[0].title, "Other");
        assert!(!store.refresh().unwrap());
    }
    #[test]
    fn additions_never_reuse_a_deleted_id_seen_by_this_store() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        let new = patch(&[("title", "New")]);
        store.save(&[], &new).unwrap();
        let first = fs::read(&path).unwrap();
        assert_eq!(store.save(&[], &new).unwrap(), [2]);
        fs::write(&path, &first).unwrap();
        assert_eq!(store.save(&[], &new).unwrap(), [3]);
        fs::write(&path, first).unwrap();
        assert!(store.refresh().unwrap());
        assert_eq!(store.save(&[], &new).unwrap(), [4]);
    }
    #[test]
    fn concurrent_additions_share_the_lock_and_get_distinct_ids() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut left = Store::load(path.clone()).unwrap();
        let mut right = Store::load(path.clone()).unwrap();
        let start = std::sync::Barrier::new(2);
        let (first, second) = std::thread::scope(|scope| {
            let other = scope.spawn(|| {
                start.wait();
                left.save(&[], &patch(&[("title", "Left")])).unwrap()
            });
            start.wait();
            let id = right.save(&[], &patch(&[("title", "Right")])).unwrap();
            (other.join().unwrap(), id)
        });
        assert_ne!(first, second);
        let saved = Store::load(path).unwrap();
        assert_eq!(saved.tasks.len(), 2);
        assert_eq!(saved.tasks_for_edit(&first)[0].title, "Left");
        assert_eq!(saved.tasks_for_edit(&second)[0].title, "Right");
    }
    #[test]
    fn unrelated_edits_merge_in_either_order_and_refresh_once() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut left = Store::load(path.clone()).unwrap();
        for title in ["Left", "Right"] {
            left.save(&[], &patch(&[("title", title)])).unwrap();
        }
        let mut right = Store::load(path.clone()).unwrap();
        left.save(&[1], &patch(&[("priority", "high")])).unwrap();
        right.save(&[2], &patch(&[("status", "doing")])).unwrap();
        assert_eq!(right.tasks[0].priority, "high");
        left.save(&[1], &patch(&[("project", "Home")])).unwrap();
        assert_eq!(left.tasks[1].status, "doing");
        assert!(right.refresh().unwrap());
        assert!(!right.refresh().unwrap());
        assert_eq!(right.tasks, left.tasks);
        assert_eq!(Store::load(path).unwrap().tasks, left.tasks);
    }
    #[test]
    fn changed_or_deleted_target_rejects_the_whole_batch() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut left = Store::load(path.clone()).unwrap();
        for title in ["Left", "Right"] {
            left.save(&[], &patch(&[("title", title)])).unwrap();
        }
        let mut right = Store::load(path.clone()).unwrap();
        let before = right.tasks.clone();
        left.save(&[2], &patch(&[("notes", "Changed")])).unwrap();
        for tasks in [&left.tasks[..], &left.tasks[..1]] {
            let bytes = serde_json::to_vec(&Document {
                version: 1,
                tasks: tasks.to_vec(),
            })
            .unwrap();
            fs::write(&path, &bytes).unwrap();
            let error = right
                .save(&[1, 2], &patch(&[("status", "done")]))
                .unwrap_err();
            assert_eq!(error, TASK_CONFLICT);
            assert_eq!(right.tasks, before);
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }
    #[test]
    fn failed_refresh_and_save_keep_last_good_tasks() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        assert_eq!(
            store.save(&[], &patch(&[("title", "New task")])).unwrap(),
            vec![1]
        );
        drop(store);
        let mut store = Store::load(path.clone()).unwrap();
        assert_eq!(store.tasks[0].title, "New task");
        let before = store.tasks.clone();
        fs::write(&path, b"external change").unwrap();
        assert!(store.refresh().is_err());
        assert!(store.save(&[1], &patch(&[("title", "Changed")])).is_err());
        assert_eq!(store.tasks, before);
        assert_eq!(fs::read(&path).unwrap(), b"external change");
        fs::remove_file(&path).unwrap();
        assert!(store.refresh().is_err());
        assert!(store.save(&[], &patch(&[("title", "New")])).is_err());
        assert!(!path.exists());
        assert_eq!(store.tasks, before);
    }
    #[cfg(unix)]
    #[test]
    fn replaced_lock_aborts_the_commit() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tasks.json");
        let mut store = Store::load(path.clone()).unwrap();
        store.before_commit = Some(|path| {
            let lock = path.with_file_name("tasks.json.lock");
            fs::rename(&lock, path.with_file_name("old.lock")).unwrap();
            File::create_new(lock).unwrap();
        });
        assert!(store.save(&[], &patch(&[("title", "New")])).is_err());
        assert!(!path.exists());
        assert!(store.tasks.is_empty());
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

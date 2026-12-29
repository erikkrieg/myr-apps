use crate::{
    App, Location,
    document::Document,
    library::{Source, read_markdown},
};
use myr::terminal::{ConfiguredApplication, WakeHandle};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant, SystemTime},
};

type Update = Result<Arc<Document>, String>;
const POLL_INTERVAL: Duration = Duration::from_millis(120);

pub struct Watch {
    path: PathBuf,
    changes: mpsc::Receiver<Update>,
    // Dropping the active file wakes its worker without waiting for a slow read.
    _stop: mpsc::Sender<()>,
    pub error: Option<String>,
}

impl Watch {
    fn start(path: &Path, document: Arc<Document>) -> std::io::Result<Self> {
        let (send, changes) = mpsc::sync_channel(1);
        let (stop, cancelled) = mpsc::channel();
        let file = path.to_owned();
        let ui = WakeHandle::current();
        thread::Builder::new()
            .name("myread-markdown".into())
            .spawn(move || watch(&file, document, send, cancelled, ui))?;
        Ok(Self {
            path: path.to_owned(),
            changes,
            _stop: stop,
            error: None,
        })
    }
}

#[derive(PartialEq)]
struct Revision {
    modified: SystemTime,
    length: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(unix)]
    changed: (i64, i64),
}

fn revision(path: &Path) -> Option<Revision> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path).ok()?;
    Some(Revision {
        modified: meta.modified().ok()?,
        length: meta.len(),
        #[cfg(unix)]
        inode: meta.ino(),
        #[cfg(unix)]
        changed: (meta.ctime(), meta.ctime_nsec()),
    })
}

fn watch(
    path: &Path,
    mut current: Arc<Document>,
    send: mpsc::SyncSender<Update>,
    cancelled: mpsc::Receiver<()>,
    ui: WakeHandle,
) {
    // Editors often rename a replacement over the original. Wait for two matching path samples.
    let mut observed = revision(path);
    let mut check_at = Some(Instant::now());
    let mut error = None;
    while let Err(mpsc::RecvTimeoutError::Timeout) = cancelled.recv_timeout(POLL_INTERVAL) {
        let next = revision(path);
        if next != observed {
            observed = next;
            check_at = Some(Instant::now());
            continue;
        }
        if check_at.is_none_or(|at| Instant::now() < at) {
            continue;
        }
        let update = read_markdown(path).map(|text| {
            if text == current.source_text {
                current.clone()
            } else {
                Arc::new(Document::from_file(path, text))
            }
        });
        if revision(path) != observed {
            continue;
        }
        match &update {
            Ok(document) => {
                check_at = None;
                if error.take().is_none() && Arc::ptr_eq(document, &current) {
                    continue;
                }
                current = document.clone();
            }
            Err(message) => {
                check_at = Some(Instant::now() + Duration::from_secs(1));
                if error.as_ref() == Some(message) {
                    continue;
                }
                error = Some(message.clone());
            }
        }
        if send.send(update).is_err() {
            return;
        }
        ui.wake();
    }
}

impl App {
    pub fn watch_document(&mut self) {
        let visit = self.screens.current();
        let Location::Document(Source::File(path), _) = visit.route() else {
            self.watch = None;
            return;
        };
        if self.watch.as_ref().is_some_and(|watch| watch.path == *path) {
            return;
        }
        let document = visit.state.page().unwrap().document.clone();
        self.watch = match Watch::start(path, document) {
            Ok(watch) => Some(watch),
            Err(error) => {
                self.set_error(Some(format!("Cannot watch Markdown file: {error}")));
                None
            }
        };
    }

    pub fn poll_document(&mut self) -> bool {
        let Some(watch) = &mut self.watch else {
            return false;
        };
        let Ok(update) = watch.changes.try_recv() else {
            return false;
        };
        let document = match update {
            Ok(document) => document,
            Err(message) => {
                watch.error = Some(format!("Showing last good copy · {message}"));
                return true;
            }
        };
        watch.error = None;
        let source = Source::File(watch.path.clone());
        self.library.remember(&source, &document);
        for (route, state) in self.screens.states_mut() {
            if matches!(route, Location::Document(file, _) if file == &source) {
                state.reload(&document);
            }
        }
        true
    }
}

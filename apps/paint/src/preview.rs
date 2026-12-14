use myr_paint::document::{Document, Revision};
use std::{
    fs::{self, File, Metadata},
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

pub struct Drawing {
    pub path: PathBuf,
    pub document: Document,
    pub revision: Revision,
    metadata: Metadata,
}

impl Drawing {
    fn read(path: PathBuf, cancelled: &AtomicBool) -> io::Result<Self> {
        let entry = fs::metadata(&path)?;
        if entry.is_dir() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        if !entry.is_file() {
            return Err(io::Error::other("Choose a regular file"));
        }
        let file = File::open(&path)?;
        let metadata = file.metadata()?;
        let (document, revision) =
            Document::read_cancellable(file, || cancelled.load(Ordering::Relaxed))?;
        Ok(Self {
            path,
            document,
            revision,
            metadata,
        })
    }

    pub fn current(&self) -> bool {
        fs::metadata(&self.path).is_ok_and(|now| same_file(&self.metadata, &now))
    }
}

// A preview stamp only permits reuse. Saves still compare the original revision bytes.
fn same_file(before: &Metadata, now: &Metadata) -> bool {
    if !now.is_file() || before.len() != now.len() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let stamp = |m: &Metadata| {
            (
                m.dev(),
                m.ino(),
                m.mtime(),
                m.mtime_nsec(),
                m.ctime(),
                m.ctime_nsec(),
            )
        };
        stamp(before) == stamp(now)
    }
    #[cfg(not(unix))]
    {
        before
            .modified()
            .is_ok_and(|time| now.modified().ok() == Some(time))
    }
}

pub struct Request {
    pub path: PathBuf,
    pub open: bool,
}

struct Running {
    cancelled: Arc<AtomicBool>,
    handle: JoinHandle<io::Result<Drawing>>,
}

#[derive(Default)]
pub struct Loader {
    wanted: Option<Request>,
    running: Option<Running>,
    #[cfg(test)]
    pub reads: usize,
    #[cfg(test)]
    pub dropped: usize,
}

impl Loader {
    pub fn loading(&self) -> bool {
        self.wanted.is_some()
    }

    pub fn cancel(&mut self) {
        #[cfg(test)]
        if self.wanted.is_some() {
            self.dropped += 1;
        }
        self.wanted = None;
        if let Some(job) = &self.running {
            job.cancelled.store(true, Ordering::Relaxed);
        }
    }

    pub fn cancel_open(&mut self) {
        if self.wanted.as_ref().is_some_and(|job| job.open) {
            self.cancel();
        }
    }

    pub fn request(&mut self, path: PathBuf, open: bool) {
        if open
            && let Some(request) = &mut self.wanted
            && request.path == path
        {
            request.open = true;
            return;
        }
        self.cancel();
        self.wanted = Some(Request { path, open });
    }

    // A burst of hover events between ticks leaves just the last path to read.
    pub fn poll(&mut self) -> Option<(Request, io::Result<Drawing>)> {
        if let Some(job) = &self.running {
            if !job.handle.is_finished() {
                return None;
            }
            let job = self.running.take().unwrap();
            let result = job
                .handle
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("Reader stopped")));
            if !job.cancelled.load(Ordering::Relaxed) {
                return Some((self.wanted.take()?, result));
            }
        }
        let path = self.wanted.as_ref()?.path.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = Arc::clone(&cancelled);
        let handle = match thread::Builder::new()
            .name("paint-reader".into())
            .spawn(move || Drawing::read(path, &token))
        {
            Ok(handle) => handle,
            Err(error) => return Some((self.wanted.take()?, Err(error))),
        };
        #[cfg(test)]
        {
            self.reads += 1;
        }
        self.running = Some(Running { cancelled, handle });
        None
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.cancel();
    }
}

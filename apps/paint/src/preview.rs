use myr::request::{Cancellation, LatestWorker};
use myr_paint::document::{Document, Revision};
#[cfg(test)]
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::{
    fs::{self, File, Metadata},
    io,
    path::PathBuf,
};

pub struct Drawing {
    pub path: PathBuf,
    pub document: Document,
    pub revision: Revision,
    metadata: Metadata,
}

impl Drawing {
    fn read(path: PathBuf, cancel: &Cancellation) -> io::Result<Self> {
        let entry = fs::metadata(&path)?;
        if entry.is_dir() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        if !entry.is_file() {
            return Err(io::Error::other("Choose a regular file"));
        }
        let file = File::open(&path)?;
        let metadata = file.metadata()?;
        let (document, revision) = Document::read_cancellable(file, || cancel.is_cancelled())?;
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

pub struct Loader {
    reader: LatestWorker<Request, Drawing>,
    #[cfg(test)]
    reads: Arc<AtomicUsize>,
    #[cfg(test)]
    pub dropped: usize,
}

impl Loader {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            reader: LatestWorker::new("paint-reader")?,
            #[cfg(test)]
            reads: Arc::default(),
            #[cfg(test)]
            dropped: 0,
        })
    }

    #[cfg(test)]
    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::Relaxed)
    }

    pub fn loading(&self) -> bool {
        self.reader.pending().is_some()
    }

    pub fn cancel(&mut self) {
        #[cfg(test)]
        if self.loading() {
            self.dropped += 1;
        }
        self.reader.cancel();
    }

    pub fn cancel_open(&mut self) {
        if self.reader.pending().is_some_and(|job| job.open) {
            self.cancel();
        }
    }

    pub fn request(&mut self, path: PathBuf, open: bool) {
        if open
            && let Some(request) = self.reader.pending_mut()
            && request.path == path
        {
            request.open = true;
            return;
        }
        #[cfg(test)]
        let reads = self.reads.clone();
        let request = Request {
            path: path.clone(),
            open,
        };
        self.reader.submit(request, move |cancel| {
            #[cfg(test)]
            reads.fetch_add(1, Ordering::Relaxed);
            Drawing::read(path, cancel)
        });
    }

    pub fn poll(&mut self) -> Option<(Request, io::Result<Drawing>)> {
        self.reader.poll()
    }
}

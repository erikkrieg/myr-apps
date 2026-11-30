use myr::{navigation::HistoryEntryId, request::RequestId};
use std::{
    io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

pub struct Job {
    pub visit: HistoryEntryId,
    pub request: RequestId,
    pub path: PathBuf,
}
pub struct Reply<T> {
    pub job: Job,
    pub result: Result<T, String>,
}
pub struct Worker<T> {
    send: Sender<Job>,
    pub replies: Receiver<Reply<T>>,
}
impl<T: Send + 'static> Worker<T> {
    pub fn new(name: &str, read: fn(&Path) -> io::Result<T>) -> io::Result<Self> {
        let (send, jobs) = mpsc::channel::<Job>();
        let (result, replies) = mpsc::channel();
        thread::Builder::new().name(name.into()).spawn(move || {
            while let Ok(mut job) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() {
                    job = newer;
                }
                let outcome = read(&job.path)
                    .map_err(|e| format!("{}: {e}", crate::fs::path_label(&job.path)));
                if result
                    .send(Reply {
                        job,
                        result: outcome,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })?;
        Ok(Self { send, replies })
    }
    pub fn submit(&self, job: Job) -> Result<(), String> {
        self.send
            .send(job)
            .map_err(|_| "Filesystem worker stopped".into())
    }
}

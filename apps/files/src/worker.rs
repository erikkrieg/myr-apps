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
pub struct Worker<T, Context = ()> {
    send: Sender<(Job, Context)>,
    pub replies: Receiver<Reply<T>>,
}
impl<T: Send + 'static, Context: Send + 'static> Worker<T, Context> {
    pub fn new(
        name: &str,
        read: impl Fn(&Path, Context) -> io::Result<T> + Send + 'static,
    ) -> io::Result<Self> {
        let (send, jobs) = mpsc::channel::<(Job, Context)>();
        let (result, replies) = mpsc::channel();
        thread::Builder::new().name(name.into()).spawn(move || {
            while let Ok(mut work) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() {
                    work = newer;
                }
                let (job, context) = work;
                let outcome = read(&job.path, context)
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
    pub fn submit(&self, job: Job, context: Context) -> Result<(), String> {
        self.send
            .send((job, context))
            .map_err(|_| "Filesystem worker stopped".into())
    }
}

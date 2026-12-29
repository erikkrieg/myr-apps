//! Each worker owns its terrain cache and handles one request at a time.
//! Only snapshots and completed pixels cross the thread boundary.
use super::{Blast, Landscape, Picture, Snapshot};
use crate::voxel::Ground;
use myr::{
    graphics::Canvas,
    render::Rect,
    terminal::{WakeHandle, capture_background_unwind},
};
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::Duration,
};

pub(super) struct Job {
    pub state: Arc<Snapshot>,
    pub elapsed: Duration,
    pub blast: Option<Blast>,
    pub region: Option<Rect>,
}

pub(super) enum Paint {
    Layer(Picture),
    Cells(Rect, Canvas, Duration),
}

pub(super) struct Output {
    pub state: Arc<Snapshot>,
    pub paint: Option<Paint>,
}

impl Job {
    pub fn draw(
        self,
        cache: &mut Option<Ground>,
        land: &Arc<Landscape>,
        width: usize,
    ) -> Option<Paint> {
        let s = &self.state;
        if cache.as_ref().is_none_or(|g| {
            g.region != self.region
                || g.projection != s.projection
                || g.tiles.as_slice() != s.tiles.as_ref()
                || g.background != s.background
        }) {
            *cache = Ground::build(
                s.projection,
                s.background,
                land,
                &s.tiles,
                width,
                self.region,
            );
        }
        let ground = cache.as_ref()?;
        if let Some(area) = self.region {
            let patch = ground.canvas(self.elapsed, s.dots, self.blast.as_ref());
            if self
                .blast
                .as_ref()
                .is_none_or(|effect| !effect.active(self.elapsed))
            {
                *cache = None;
            }
            return Some(Paint::Cells(area, patch, self.elapsed));
        }
        let image = ground.paint(self.elapsed, s.dots, s.dimmed, self.blast.as_ref());
        Some(Paint::Layer(image))
    }
}

#[derive(Default)]
pub(super) struct Worker {
    channels: Option<(SyncSender<Job>, Receiver<Output>)>,
    pending: Option<Arc<Snapshot>>,
    pub ready: Option<Output>,
}

impl Worker {
    fn start(
        name: &str,
        land: &Arc<Landscape>,
        width: usize,
    ) -> Option<(SyncSender<Job>, Receiver<Output>)> {
        let (tx, jobs) = mpsc::sync_channel::<Job>(1);
        let (done, rx) = mpsc::sync_channel(1);
        let land = Arc::clone(land);
        let ui = WakeHandle::current();
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let outcome = capture_background_unwind(|| {
                    let mut cache = None;
                    while let Ok(job) = jobs.recv() {
                        let state = job.state.clone();
                        let paint = job.draw(&mut cache, &land, width);
                        if done.send(Output { state, paint }).is_err() {
                            break;
                        }
                        ui.wake();
                    }
                });
                if outcome.result.is_err() {
                    drop(done);
                    ui.wake();
                }
            })
            .ok()?;
        Some((tx, rx))
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.ready.is_some()
    }

    pub fn submit(&mut self, job: Job, land: &Arc<Landscape>, width: usize) -> bool {
        if self.pending.is_some() {
            return true;
        }
        if self.channels.is_none() {
            let name = if job.region.is_some() {
                "island cells"
            } else {
                "island scene"
            };
            self.channels = Self::start(name, land, width);
        }
        let state = job.state.clone();
        if self
            .channels
            .as_ref()
            .is_some_and(|(tx, _)| tx.try_send(job).is_ok())
        {
            self.pending = Some(state);
            true
        } else {
            self.channels = None;
            false
        }
    }

    pub fn poll(&mut self) -> bool {
        if let Some(state) = &self.pending
            && let Some((_, rx)) = &self.channels
        {
            match rx.try_recv() {
                Ok(output) => self.ready = Some(output),
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    self.ready = Some(Output {
                        state: state.clone(),
                        paint: None,
                    });
                    self.channels = None;
                }
            }
            self.pending = None;
        }
        true
    }
}

#[cfg(test)]
pub(super) fn controlled() -> (Worker, Receiver<Job>, SyncSender<Output>) {
    let (tx, jobs) = mpsc::sync_channel(1);
    let (done, rx) = mpsc::sync_channel(1);
    let worker = Worker {
        channels: Some((tx, rx)),
        ..Worker::default()
    };
    (worker, jobs, done)
}

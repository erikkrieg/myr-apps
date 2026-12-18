use super::{Ground, picture::Picture};
use myr::terminal::capture_background_unwind;
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) const INTERVAL: Duration = Duration::from_millis(125);
const POLL: Duration = Duration::from_millis(5);

pub(super) struct Animation {
    clock: SyncSender<Duration>,
    frames: Receiver<Picture>,
    pending: bool,
    cursor: Option<usize>,
    moved: Option<Instant>,
}

impl Animation {
    pub fn start(ground: &Arc<Ground>, picture: &Picture, cursor: Option<usize>) -> Option<Self> {
        let (clock, ticks) = mpsc::sync_channel(1);
        let (ready, frames) = mpsc::sync_channel(1);
        let ground = Arc::clone(ground);
        let dots = picture.dots;
        let dimmed = picture.dimmed;
        // A new terrain or a pause drops both endpoints. No stale frame can
        // land on a different board, and the terminal never waits for a join.
        thread::Builder::new()
            .name("island".into())
            .spawn(move || {
                capture_background_unwind(move || {
                    while let Ok(elapsed) = ticks.recv() {
                        if ready
                            .send(ground.paint(elapsed, dots, dimmed, None))
                            .is_err()
                        {
                            break;
                        }
                    }
                });
            })
            .ok()?;
        Some(Self {
            clock,
            frames,
            pending: false,
            cursor,
            moved: None,
        })
    }

    pub fn waiting(&mut self, picture: &mut Picture) -> bool {
        if self.pending {
            match self.frames.try_recv() {
                Ok(next) => picture.replace(next),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {}
            }
            self.pending = false;
        }
        false
    }

    pub fn next_tick(
        &mut self,
        picture: &mut Picture,
        cursor: Option<usize>,
        now: Instant,
        elapsed: Duration,
    ) -> Option<Instant> {
        if self.cursor != cursor {
            self.cursor = cursor;
            self.moved = Some(now);
        }
        if self.waiting(picture) {
            return Some(now + POLL);
        }
        let moving = self
            .moved
            .is_some_and(|last| now.saturating_duration_since(last) < Duration::from_millis(70));
        if !picture.step(moving) {
            return Some(now + Duration::from_millis(if moving { 18 } else { 11 }));
        }
        let remaining = INTERVAL.saturating_sub(elapsed.saturating_sub(picture.elapsed));
        if !remaining.is_zero() {
            return Some(now + remaining);
        }
        // Request a single frame only after its predecessor is on screen.
        self.clock.try_send(elapsed).ok()?;
        self.pending = true;
        Some(now + POLL)
    }
}

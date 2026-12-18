//! Schedule cell updates and scenery independently. Only results for the
//! current snapshot can change the frame the player sees.
#[cfg(test)]
mod tests;
mod worker;

use super::{Blast, Landscape, Projection, Rgb, Tile, picture::Picture};
use myr::ratatui::layout::Rect;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use worker::{Job, Output, Paint, Worker};

pub(super) const INTERVAL: Duration = Duration::from_millis(125);
const BLAST_INTERVAL: Duration = Duration::from_micros(16_667);
const POLL: Duration = Duration::from_millis(2);

#[derive(PartialEq)]
pub(super) struct Snapshot {
    pub projection: Projection,
    pub tiles: Arc<[Tile]>,
    pub background: Rgb,
    pub dots: bool,
    pub dimmed: bool,
}

pub(super) struct Frame {
    pub state: Arc<Snapshot>,
    pub picture: Picture,
}

#[derive(Default, PartialEq)]
enum Waiting {
    #[default]
    Idle,
    Edits,
    Scenery,
    Failed,
}

#[derive(Default)]
pub(super) struct Renderer {
    wanted: Option<Arc<Snapshot>>,
    pub frame: Option<Frame>,
    edits: Worker,
    scenery: Worker,
    cursor: Option<usize>,
    moved: Option<Instant>,
    waiting: Waiting,
    ambient: Duration,
    flash_requested: Option<Duration>,
}

impl Renderer {
    pub fn poll(&mut self) -> bool {
        match self.waiting {
            Waiting::Idle | Waiting::Failed => true,
            Waiting::Edits => self.edits.poll(),
            Waiting::Scenery => self.scenery.poll(),
        }
    }

    pub fn restart_blast(&mut self, elapsed: Duration) {
        // Repeated input can share an opening flash that's already being drawn.
        self.flash_requested.get_or_insert(elapsed);
        if self.waiting == Waiting::Failed {
            self.waiting = Waiting::Idle;
        }
    }

    pub fn request(&mut self, mut snapshot: Snapshot) {
        if let Some(old) = &self.wanted {
            if **old == snapshot {
                return;
            }
            if old.tiles == snapshot.tiles {
                snapshot.tiles = old.tiles.clone();
            }
        }
        if self.frame.as_ref().is_some_and(|f| {
            f.state.projection != snapshot.projection || f.state.background != snapshot.background
        }) {
            self.frame = None;
        }
        self.waiting = Waiting::Idle;
        self.wanted = Some(Arc::new(snapshot));
    }

    pub fn tiles(&self) -> Option<&[Tile]> {
        let displayed = self
            .frame
            .as_ref()
            .map(|f| &f.state)
            .or(self.wanted.as_ref())?;
        Some(&displayed.tiles)
    }

    pub fn editing(&self) -> bool {
        self.wanted.as_ref().is_some_and(|s| {
            self.frame
                .as_ref()
                .is_none_or(|f| !Arc::ptr_eq(s, &f.state))
        })
    }

    fn collect(&mut self, running: bool, exploding: bool) {
        self.edits.poll();
        self.scenery.poll();
        if let Some(start) = self.flash_requested
            && let Some(Output {
                paint: Some(Paint::Cells(_, _, time)),
                ..
            }) = &self.edits.ready
            && *time < start
        {
            self.edits.ready = None;
        }
        // Stamp the live effect on the new backdrop before exposing either.
        if exploding && !self.editing() && self.edits.ready.is_none() {
            return;
        }
        for output in [self.scenery.ready.take(), self.edits.ready.take()]
            .into_iter()
            .flatten()
        {
            let Output { state, paint } = output;
            if !self.wanted.as_ref().is_some_and(|s| Arc::ptr_eq(s, &state)) {
                continue;
            }
            match paint {
                Some(Paint::Cells(area, canvas, elapsed)) => {
                    self.flash_requested = None;
                    if let Some(frame) = &mut self.frame {
                        frame.picture.apply(
                            state.projection,
                            area,
                            canvas,
                            state.background,
                            elapsed,
                        );
                        if exploding {
                            frame.picture.step(true);
                        }
                        frame.state = state;
                    }
                }
                Some(Paint::Layer(picture)) => {
                    self.ambient = picture.elapsed;
                    if !self.editing()
                        && let Some(frame) = &mut self.frame
                    {
                        if running && (exploding || picture.elapsed >= frame.picture.elapsed) {
                            frame.picture.replace(picture);
                        }
                    } else {
                        self.flash_requested = None;
                        self.frame = Some(Frame { state, picture });
                    }
                }
                None => self.failed(),
            }
        }
    }

    fn failed(&mut self) {
        self.frame = None;
        self.waiting = Waiting::Failed;
    }

    fn enqueue(&mut self, job: Job, land: &Arc<Landscape>, width: usize) -> Option<Instant> {
        let (lane, worker) = if job.region.is_some() {
            (Waiting::Edits, &mut self.edits)
        } else {
            (Waiting::Scenery, &mut self.scenery)
        };
        if !worker.submit(job, land, width) {
            self.failed();
            return None;
        }
        self.waiting = lane;
        Some(Instant::now() + POLL)
    }

    // An earlier frame can still be on the wire when the player edits a cell.
    // Start its replacement from the last projection without waiting for a draw.
    pub fn prepare_cells(&mut self, tiles: Vec<Tile>, land: &Arc<Landscape>, width: usize) {
        if let Some(previous) = &self.wanted {
            self.request(Snapshot {
                tiles: tiles.into(),
                ..**previous
            });
            self.patch(land, width);
        }
    }

    fn patch(&mut self, land: &Arc<Landscape>, width: usize) -> Option<Instant> {
        if !self.editing() {
            return None;
        }
        let state = self.wanted.as_ref()?.clone();
        let front = self.frame.as_mut()?;
        if front.state.dots != state.dots || front.state.dimmed != state.dimmed {
            return None;
        }
        let Some(region) = front
            .picture
            .damage(state.projection, &front.state.tiles, &state.tiles)
        else {
            front.state = state;
            return None;
        };
        let job = Job {
            state,
            elapsed: front.picture.elapsed,
            region: Some(region),
            blast: None,
        };
        self.enqueue(job, land, width)
    }

    fn blast_region(&self, blast: &Blast, land: &Landscape, state: &Snapshot) -> Option<Rect> {
        let front = self.frame.as_ref()?;
        // Revealing every mine, changing labels or draining a river can
        // affect distant cells. Later waves normally stay local.
        if front.state.dots != state.dots
            || front.state.dimmed != state.dimmed
            || front
                .state
                .tiles
                .iter()
                .zip(&*state.tiles)
                .any(|(a, b)| a.face != b.face)
            || land.stream.changed_course(&front.state.tiles, &state.tiles)
        {
            return None;
        }
        let region = blast.damage(
            front.picture.elapsed,
            &front.state.tiles,
            state.projection,
            land,
        )?;
        front.picture.covering(state.projection, region)
    }

    // Use the scenery worker's spare capacity while the cell worker paints
    // debris. The next blast patch will be composited over both backgrounds.
    fn refresh_backdrop(
        &mut self,
        state: &Arc<Snapshot>,
        land: &Arc<Landscape>,
        width: usize,
        elapsed: Duration,
    ) {
        if self.editing()
            || self.scenery.busy()
            || elapsed.saturating_sub(self.ambient) < INTERVAL
            || self.frame.as_ref().is_none_or(|f| f.picture.transferring())
        {
            return;
        }
        let job = Job {
            state: state.clone(),
            elapsed,
            blast: None,
            region: None,
        };
        self.scenery.submit(job, land, width);
    }

    pub fn advance(
        &mut self,
        land: &Arc<Landscape>,
        width: usize,
        elapsed: Duration,
        blast: Option<&Blast>,
        cursor: Option<usize>,
        running: bool,
    ) -> Option<Instant> {
        let now = Instant::now();
        let exploding = blast.is_some_and(|blast| {
            blast.active(elapsed)
                || self
                    .frame
                    .as_ref()
                    .is_some_and(|f| blast.active(f.picture.elapsed))
        });
        let was_editing = self.editing();
        self.collect(running, exploding);
        if self.waiting == Waiting::Failed {
            return None;
        }
        let state = self.wanted.as_ref()?.clone();
        if self.cursor != cursor || was_editing {
            self.cursor = cursor;
            self.moved = Some(now);
        }
        self.waiting = Waiting::Idle;
        if blast.is_none()
            && let Some(deadline) = self.patch(land, width)
        {
            return Some(deadline);
        }
        if self.waiting == Waiting::Failed {
            return None;
        }
        if !self.editing()
            && !exploding
            && let Some(front) = &mut self.frame
        {
            if !running {
                front.picture.finish();
                return None;
            }
            if was_editing {
                return Some(now + Duration::from_millis(16));
            }
            let moving = self.moved.is_some_and(|when| {
                now.saturating_duration_since(when) < Duration::from_millis(70)
            });
            if !front.picture.step(moving) {
                return Some(now + Duration::from_millis(if moving { 18 } else { 11 }));
            }
            let remaining = INTERVAL.saturating_sub(elapsed.saturating_sub(front.picture.elapsed));
            if !remaining.is_zero() {
                return Some(now + remaining);
            }
        }
        if !self.editing()
            && exploding
            && self.flash_requested.is_none()
            && let Some(front) = &self.frame
        {
            let remaining =
                BLAST_INTERVAL.saturating_sub(elapsed.saturating_sub(front.picture.elapsed));
            if !running {
                return None;
            }
            if !remaining.is_zero() {
                return Some(now + remaining);
            }
        }
        let region = blast
            .filter(|_| exploding)
            .and_then(|blast| self.blast_region(blast, land, &state));
        if region.is_some() && running && blast.is_some_and(|effect| effect.active(elapsed)) {
            self.refresh_backdrop(&state, land, width, elapsed);
        }
        let job = Job {
            state,
            elapsed,
            blast: blast.cloned(),
            region,
        };
        self.enqueue(job, land, width)
    }
}

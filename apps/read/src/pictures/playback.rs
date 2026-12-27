use super::{Pictures, Target};
use myr::graphics::Image;
use myr_app_picture::AnimationFrame;
use std::{
    io,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::{Duration, Instant},
};

enum Update {
    Frame(AnimationFrame),
    End(Result<(), String>),
}

pub(super) struct Request(Sender<Update>);

impl Request {
    pub(super) fn run(self, file: Result<std::fs::File, String>) {
        let result = file.and_then(|file| {
            crate::DECODER
                .animation(file, |frame| {
                    self.0
                        .send(Update::Frame(frame))
                        .map_err(|_| io::ErrorKind::Interrupted.into())
                })
                .map_err(|e| e.to_string())
        });
        let _ = self.0.send(Update::End(result));
    }
}

enum Clock {
    Playing(Instant),
    Paused(Duration),
    Ended,
}

pub(super) struct Playback {
    target: Target,
    // The same URL can occur twice on one page. Animate only the chosen occurrence.
    link: Option<usize>,
    request: Option<Request>,
    queue: Receiver<Update>,
    image: Option<Image>,
    clock: Clock,
}

impl Playback {
    fn new(target: Target, link: Option<usize>, now: Instant) -> Self {
        // The helper can finish within its deadline even when the user pauses.
        // Its total pixel budget bounds the queue. Consumed frames drop immediately.
        let (sender, queue) = mpsc::channel();
        Self {
            target,
            link,
            request: Some(Request(sender)),
            queue,
            image: None,
            clock: Clock::Playing(now),
        }
    }

    fn matches(&self, target: &Target, link: Option<usize>) -> bool {
        self.link == link && self.target == *target
    }

    fn advance(&mut self, now: Instant) -> Result<bool, String> {
        let Clock::Playing(at) = self.clock else {
            return Ok(false);
        };
        if now < at {
            return Ok(false);
        }
        match self.queue.try_recv() {
            Ok(Update::Frame(frame)) => {
                self.image = Some(frame.image);
                let next = at + frame.duration;
                self.clock = Clock::Playing(if next > now {
                    next
                } else {
                    now + frame.duration
                });
            }
            Ok(Update::End(result)) => {
                result?;
                self.clock = Clock::Ended;
            }
            Err(TryRecvError::Empty) => {
                self.clock = Clock::Playing(now + Duration::from_millis(12));
                return Ok(false);
            }
            Err(TryRecvError::Disconnected) => return Err("Animation stopped".into()),
        }
        Ok(true)
    }
}

impl Pictures {
    pub fn animated(&self, target: &Target) -> bool {
        self.enabled()
            && matches!(self.cache.get(target), Some(Ok(picture)) if picture.animated && picture.pixels.is_some())
    }

    pub fn play_hint(&self, target: &Target, link: Option<usize>) -> &'static str {
        match self
            .playback
            .as_ref()
            .filter(|p| p.matches(target, link))
            .map(|p| &p.clock)
        {
            None => "play",
            Some(Clock::Playing(_)) => "pause",
            Some(Clock::Paused(_)) => "resume",
            Some(Clock::Ended) => "replay",
        }
    }

    pub fn toggle(&mut self, target: Target, link: Option<usize>, now: Instant) {
        if let Some(active) = self.playback.as_mut().filter(|p| p.matches(&target, link)) {
            match active.clock {
                Clock::Playing(at) => {
                    active.clock = Clock::Paused(at.saturating_duration_since(now));
                    return;
                }
                Clock::Paused(remaining) => {
                    active.clock = Clock::Playing(now + remaining);
                    return;
                }
                Clock::Ended => (),
            }
        }
        self.playback = Some(Playback::new(target, link, now));
    }

    pub fn stop(&mut self) {
        self.playback = None;
    }

    pub(super) fn take_request(&mut self) -> Option<(Target, Request)> {
        let active = self.playback.as_mut()?;
        Some((active.target.clone(), active.request.take()?))
    }

    pub fn wake_at(&self) -> Option<Instant> {
        match self.playback.as_ref()?.clock {
            Clock::Playing(at) => Some(at),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Instant) -> Result<bool, String> {
        let Some(playback) = &mut self.playback else {
            return Ok(false);
        };
        let change = playback.advance(now);
        if change.is_err() {
            self.stop();
        }
        change
    }

    pub(crate) fn current(&self, target: &Target, link: Option<usize>) -> Option<&Image> {
        self.playback
            .as_ref()
            .filter(|p| p.matches(target, link))?
            .image
            .as_ref()
    }

    pub(super) fn stop_hidden(&mut self) {
        if self
            .playback
            .as_ref()
            .is_some_and(|p| !self.visible.contains(&p.target))
        {
            self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Pictures {
        pub(crate) fn with_sample_animation(target: Target, link: usize) -> Self {
            let mut pictures = Self {
                cell: Some([10., 20.]),
                ..Self::default()
            };
            pictures.show(std::iter::once(&target));
            let poster = myr_app_picture::Picture {
                label: "GIF · 320 × 180".into(),
                animated: true,
                pixels: Image::from_fn(320, 180, |_, _| [0, 0, 255]),
            };
            assert!(pictures.receive(target.clone(), Ok(poster)));
            pictures.toggle(target, Some(link), Instant::now());
            let (_, request) = pictures.take_request().unwrap();
            request
                .0
                .send(Update::Frame(AnimationFrame {
                    image: Image::from_fn(320, 180, |_, _| [255, 0, 0]).unwrap(),
                    duration: Duration::from_secs(1),
                }))
                .unwrap();
            pictures
        }
    }

    #[test]
    fn the_clock_respects_frame_delays_pauses_and_holds_the_final_frame() {
        let mut pictures = Pictures::default();
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let id = Some(3);
        let target = Target::Inline("stars.gif".into());
        pictures.toggle(target.clone(), id, now);
        let (_, request) = pictures.take_request().unwrap();
        for (red, ms) in [(5, 70), (9, 30)] {
            let frame = AnimationFrame {
                image: Image::rgb(1, 1, vec![red, 0, 0]).unwrap(),
                duration: Duration::from_millis(ms),
            };
            request.0.send(Update::Frame(frame)).unwrap();
        }
        request.0.send(Update::End(Ok(()))).unwrap();
        assert!(pictures.tick(now).unwrap());
        assert!(pictures.current(&target, Some(1)).is_none());
        pictures.toggle(target.clone(), id, at(40));
        assert!(pictures.wake_at().is_none());
        assert!(!pictures.tick(at(900)).unwrap());
        pictures.toggle(target.clone(), id, at(1000));
        assert_eq!(pictures.wake_at(), Some(at(1030)));
        assert!(!pictures.tick(at(1029)).unwrap());
        assert_eq!(pictures.current(&target, id).unwrap().pixels()[0][0], 5);
        assert!(pictures.tick(at(1030)).unwrap());
        assert_eq!(pictures.wake_at(), Some(at(1060)));
        assert!(pictures.tick(at(1060)).unwrap());
        assert!(pictures.wake_at().is_none());
        assert_eq!(pictures.play_hint(&target, id), "replay");
        assert_eq!(pictures.current(&target, id).unwrap().pixels()[0][0], 9);
        pictures.toggle(target.clone(), id, at(2000));
        assert!(pictures.current(&target, id).is_none());
        assert!(pictures.take_request().is_some());
    }
}

use crate::{
    Lab,
    export::{self, Animation, GifSettings},
    forms,
    raster::{self, Orbit},
};
use myr::{
    Widget,
    event::{KeyCode, KeyEventKind, WidgetEvent},
    focus::PaneId,
    form::{self, Field, FormSession},
    graphics::Image,
    keys::Action,
    terminal::{WakeHandle, capture_background_unwind},
};
use std::{
    error::Error,
    fs::File,
    io::{self, Cursor, Read, Seek},
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::{SpooledData, SpooledTempFile};

pub mod settings;
mod view;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

enum Update {
    Progress([u32; 2], usize),
    Finished(std::result::Result<Recording, String>),
}

// Keep small clips in memory. Exact exports can exceed the reader's budget,
// so large clips stream from an anonymous file that closes with the preview.
enum Recording {
    Memory(Arc<[u8]>),
    Disk(File, u64),
}

impl Recording {
    fn new(mut output: SpooledTempFile) -> io::Result<Self> {
        let length = output.stream_position()?;
        Ok(match output.into_inner() {
            SpooledData::InMemory(bytes) => Self::Memory(bytes.into_inner().into()),
            SpooledData::OnDisk(file) => Self::Disk(file, length),
        })
    }

    fn len(&self) -> u64 {
        match self {
            Self::Memory(bytes) => bytes.len() as u64,
            Self::Disk(_, length) => *length,
        }
    }

    fn reader(&self) -> io::Result<Box<dyn Read>> {
        match self {
            Self::Memory(bytes) => Ok(Box::new(Cursor::new(bytes.clone()))),
            Self::Disk(file, _) => {
                let mut reader = file.try_clone()?;
                reader.rewind()?;
                Ok(Box::new(reader))
            }
        }
    }
}

const PATH: PaneId = PaneId("path");

enum Phase {
    Preparing {
        rx: Receiver<Update>,
        size: [u32; 2],
        percent: usize,
    },
    Playing(Box<Player>),
    Ready,
    SaveAs {
        form: Box<FormSession>,
        error: Option<String>,
    },
}

pub enum Response {
    Ignored,
    Redraw,
    Close,
}

pub struct Preview {
    phase: Phase,
    image: Image,
    frames: usize,
    fps: usize,
    recording: Recording,
    filename: String,
    saved: Option<String>,
}

impl Preview {
    pub fn start(
        lab: &Lab,
        orbit: Orbit,
        canvas: [u32; 2],
        settings: GifSettings,
    ) -> io::Result<Self> {
        let animation = Animation::preview(canvas, lab.settings.fps, settings);
        let frames = animation.frames();
        let fps = animation.fps;
        let size = animation.size;
        let image = raster::render(&lab.world, orbit, size).into_image();
        let filename = format!(
            "{}-{}-{}.gif",
            lab.settings.scene.name(),
            lab.settings.seed,
            lab.step
        );
        let (tx, rx) = mpsc::channel();
        let snapshot = lab.clone();
        let ui = WakeHandle::current();
        thread::Builder::new()
            .name("particles-gif".into())
            .spawn(move || {
                let result = capture_background_unwind(|| {
                    let limit = settings.resolution.is_none().then_some(export::FIT_BYTES);
                    let mut reported = (size, 0);
                    let progress = |size, percent| {
                        // Every checkpoint detects cancellation, even between visible changes.
                        tx.send(Update::Progress(size, percent))
                            .map_err(|_| io::ErrorKind::Interrupted)?;
                        if reported != (size, percent) {
                            reported = (size, percent);
                            ui.wake();
                        }
                        Ok(())
                    };
                    animation
                        .encode_preview(&snapshot, orbit, limit, progress)
                        .and_then(|file| Ok(Recording::new(file)?))
                })
                .result
                .unwrap_or_else(|_| Err("GIF encoder stopped".into()));
                if tx
                    .send(Update::Finished(result.map_err(|e| e.to_string())))
                    .is_ok()
                {
                    ui.wake();
                }
            })?;
        Ok(Self {
            phase: Phase::Preparing {
                rx,
                size,
                percent: 0,
            },
            image,
            frames,
            fps,
            recording: Recording::Memory(Arc::default()),
            filename,
            saved: None,
        })
    }

    pub fn wake_at(&self) -> Option<Instant> {
        match &self.phase {
            Phase::Playing(player) if player.drawn => player.due,
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Instant) -> Result<bool> {
        let frame_due = self.wake_at().is_some_and(|due| due <= now);
        match &mut self.phase {
            Phase::Preparing { rx, size, percent } => {
                let before = (*size, *percent);
                loop {
                    match rx.try_recv() {
                        Ok(Update::Progress(new_size, n)) => {
                            *size = new_size;
                            *percent = n;
                        }
                        Ok(Update::Finished(result)) => {
                            self.recording = result?;
                            self.play()?;
                            break;
                        }
                        Err(mpsc::TryRecvError::Empty) => return Ok((*size, *percent) != before),
                        Err(mpsc::TryRecvError::Disconnected) => {
                            return Err("GIF encoder stopped".into());
                        }
                    }
                }
            }
            Phase::Playing(player) if frame_due => {
                if !player.advance(&mut self.image)? {
                    self.phase = Phase::Ready;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn play(&mut self) -> Result<()> {
        let mut player = Player::new(self.recording.reader()?)?;
        if !player.advance(&mut self.image)? {
            return Err("GIF contains no frames".into());
        }
        self.phase = Phase::Playing(Box::new(player));
        Ok(())
    }

    pub fn input(&mut self, event: WidgetEvent) -> Result<Response> {
        use Response::*;
        if let Phase::SaveAs { form, error } = &mut self.phase {
            if matches!(&event, WidgetEvent::Key(key) if key.kind == KeyEventKind::Repeat
                && matches!(key.code, KeyCode::Enter | KeyCode::Esc))
            {
                return Ok(Ignored);
            }
            let previous = error
                .as_ref()
                .and_then(|_| form.form.value(PATH).map(str::to_owned));
            match form.event(event, Instant::now()).message() {
                Some(Action::Escape | Action::QUIT) => self.phase = Phase::Ready,
                Some(form::SUBMIT | Action::Save | Action::SaveClose) => {
                    let name = form.form.value(PATH).unwrap();
                    match save(name, &self.recording) {
                        Ok(()) => {
                            self.saved = Some(name.to_owned());
                            self.phase = Phase::Ready;
                        }
                        Err(e) => {
                            *error = Some(e.to_string());
                            form.open_new();
                        }
                    }
                }
                _ if previous
                    .as_deref()
                    .is_some_and(|old| Some(old) != form.form.value(PATH)) =>
                {
                    *error = None
                }
                _ => {}
            }
            return Ok(Redraw);
        }

        let WidgetEvent::Key(key) = event else {
            return Ok(Ignored);
        };
        if key.kind == KeyEventKind::Repeat || !key.modifiers.is_empty() {
            return Ok(Ignored);
        }
        match key.code {
            KeyCode::Esc => return Ok(Close),
            KeyCode::Char(' ') if matches!(self.phase, Phase::Ready) => self.play()?,
            KeyCode::Enter if matches!(self.phase, Phase::Ready) => {
                let folder = match std::env::home_dir() {
                    Some(home) if home.join("Pictures").is_dir() => "~/Pictures/",
                    Some(_) => "~/",
                    None => "",
                };
                let path = Field::new(PATH, "File path", format!("{folder}{}", self.filename));
                let mut form = Box::new(forms::dialog(vec![path], "save GIF"));
                form.open_new();
                self.phase = Phase::SaveAs { form, error: None };
            }
            _ => return Ok(Ignored),
        }
        Ok(Redraw)
    }
}

fn save(name: &str, recording: &Recording) -> io::Result<()> {
    if name.trim().is_empty() {
        return Err(io::Error::other("Enter a file path"));
    }
    let path = if let Some(relative) = name.strip_prefix("~/") {
        std::env::home_dir()
            .ok_or_else(|| io::Error::other("Home directory unavailable"))?
            .join(relative)
    } else {
        PathBuf::from(name)
    };
    export::create_new(&path, |mut file| {
        io::copy(&mut recording.reader()?, &mut file).map(|_| ())
    })
    .map_err(|error: io::Error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(error.kind(), "File exists. Choose a different name")
        } else {
            error
        }
    })
}

// Decode only the current frame. Replay and save both use the original encoded bytes.
struct Player {
    reader: gif::Decoder<Box<dyn Read>>,
    palette: Vec<[u8; 3]>,
    number: usize,
    delay: Duration,
    due: Option<Instant>,
    drawn: bool,
}

impl Player {
    fn new(source: Box<dyn Read>) -> Result<Self> {
        let reader = gif::Decoder::new(source)?;
        let palette = reader
            .global_palette()
            .ok_or("Missing GIF palette")?
            .as_chunks::<3>()
            .0
            .to_vec();
        Ok(Self {
            reader,
            palette,
            number: 0,
            delay: Duration::ZERO,
            due: None,
            drawn: false,
        })
    }

    fn displayed(&mut self, visible: bool) {
        self.drawn = visible;
        if !visible {
            self.due = None;
            return;
        }
        // Accumulate encoded delays instead of adding decode time to every frame.
        // Rebase after a stall so a slow terminal never skips a burst of frames.
        let now = Instant::now();
        if self.due.is_none_or(|due| due <= now) {
            self.due = Some(now + self.delay);
        }
    }

    fn advance(&mut self, image: &mut Image) -> Result<bool> {
        let Some(frame) = self.reader.read_next_frame()? else {
            return Ok(false);
        };
        let pixels = frame
            .buffer
            .iter()
            .map(|&i| self.palette[i as usize])
            .collect::<Vec<_>>()
            .into_flattened();
        *image = Image::rgb(frame.width.into(), frame.height.into(), pixels)
            .ok_or("Invalid GIF frame")?;
        self.number += 1;
        self.delay = Duration::from_millis(u64::from(frame.delay) * 10);
        self.due = self.due.map(|at| at + self.delay);
        self.drawn = false;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn large_recordings_can_be_read_again_for_replay_and_save() {
        let mut file = tempfile::spooled_tempfile(4);
        let bytes = b"longer than the memory threshold";
        file.write_all(bytes).unwrap();
        let recording = Recording::new(file).unwrap();
        assert!(matches!(recording, Recording::Disk(_, _)));
        assert_eq!(recording.len(), bytes.len() as u64);
        for _ in 0..2 {
            let mut copy = Vec::new();
            recording.reader().unwrap().read_to_end(&mut copy).unwrap();
            assert_eq!(copy, bytes);
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.gif");
        save(path.to_str().unwrap(), &recording).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

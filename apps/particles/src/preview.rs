use crate::{
    Lab,
    export::{self, Animation},
    raster::{self, Orbit},
};
use myr::{
    event::{KeyCode, KeyEventKind, WidgetEvent},
    graphics::Image,
    input::TextInput,
};
use std::{
    error::Error,
    io::{self, Cursor, Write},
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

mod view;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

enum Update {
    Progress([u32; 2], usize),
    Finished(std::result::Result<Vec<u8>, String>),
}

enum Phase {
    Preparing {
        rx: Receiver<Update>,
        size: [u32; 2],
        percent: usize,
        poll: Instant,
    },
    Playing(Box<Player>),
    Ready,
    SaveAs {
        path: TextInput,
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
    bytes: Arc<[u8]>,
    filename: String,
    saved: Option<String>,
}

impl Preview {
    pub fn start(lab: &Lab, orbit: Orbit, size: [u32; 2]) -> io::Result<Self> {
        let animation = Animation::preview(size, lab.settings.fps);
        let frames = animation.frames();
        let fps = animation.fps;
        let size = animation.size;
        let image = raster::render(&lab.world, orbit, animation.size).into_image();
        let filename = format!(
            "{}-{}-{}.gif",
            lab.settings.scene.name(),
            lab.settings.seed,
            lab.step
        );
        let (tx, rx) = mpsc::channel();
        let snapshot = lab.clone();
        thread::Builder::new()
            .name("particles-gif".into())
            .spawn(move || {
                let result = animation.encode_preview(
                    &snapshot,
                    orbit,
                    16 * 1024 * 1024,
                    |size, percent| {
                        // Dropping the preview disconnects this job at the next frame.
                        tx.send(Update::Progress(size, percent))
                            .map_err(|_| io::ErrorKind::Interrupted.into())
                    },
                );
                let _ = tx.send(Update::Finished(result.map_err(|e| e.to_string())));
            })?;
        Ok(Self {
            phase: Phase::Preparing {
                rx,
                size,
                percent: 0,
                poll: Instant::now(),
            },
            image,
            frames,
            fps,
            bytes: Arc::default(),
            filename,
            saved: None,
        })
    }

    pub fn wake_at(&self) -> Option<Instant> {
        match &self.phase {
            Phase::Preparing { poll, .. } => Some(*poll),
            Phase::Playing(player) if player.drawn => player.due,
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Instant) -> Result<bool> {
        if self.wake_at().is_none_or(|due| due > now) {
            return Ok(false);
        }
        match &mut self.phase {
            Phase::Preparing {
                rx,
                size,
                percent,
                poll,
            } => {
                *poll = now + Duration::from_millis(50);
                let before = *percent;
                loop {
                    match rx.try_recv() {
                        Ok(Update::Progress(new_size, n)) => {
                            *size = new_size;
                            *percent = n;
                        }
                        Ok(Update::Finished(result)) => {
                            self.bytes = result?.into();
                            self.play()?;
                            break;
                        }
                        Err(mpsc::TryRecvError::Empty) => return Ok(*percent != before),
                        Err(mpsc::TryRecvError::Disconnected) => {
                            return Err("GIF encoder stopped".into());
                        }
                    }
                }
            }
            Phase::Playing(player) => {
                if !player.advance(&mut self.image)? {
                    self.phase = Phase::Ready;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn play(&mut self) -> Result<()> {
        let mut player = Player::new(self.bytes.clone())?;
        if !player.advance(&mut self.image)? {
            return Err("GIF contains no frames".into());
        }
        self.phase = Phase::Playing(Box::new(player));
        Ok(())
    }

    pub fn input(&mut self, event: WidgetEvent) -> Result<Response> {
        use Response::*;
        if let Phase::SaveAs { path, error } = &mut self.phase {
            match event {
                WidgetEvent::Key(key)
                    if key.kind == KeyEventKind::Repeat
                        && matches!(key.code, KeyCode::Enter | KeyCode::Esc) =>
                {
                    return Ok(Ignored);
                }
                WidgetEvent::Key(key) if key.code == KeyCode::Esc => self.phase = Phase::Ready,
                WidgetEvent::Key(key) if key.code == KeyCode::Enter => {
                    match save(path.value(), &self.bytes) {
                        Ok(()) => {
                            self.saved = Some(path.value().to_owned());
                            self.phase = Phase::Ready;
                        }
                        Err(e) => *error = Some(e.to_string()),
                    }
                }
                WidgetEvent::Key(key) => {
                    if !path.edit(key) {
                        return Ok(Ignored);
                    }
                    *error = None;
                }
                WidgetEvent::Paste(text) => {
                    path.insert(&text);
                    *error = None;
                }
                _ => return Ok(Ignored),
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
                let path = TextInput::new(format!("{folder}{}", self.filename));
                self.phase = Phase::SaveAs { path, error: None };
            }
            _ => return Ok(Ignored),
        }
        Ok(Redraw)
    }
}

fn save(name: &str, bytes: &[u8]) -> io::Result<()> {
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
    export::create_new(&path, |mut file| file.write_all(bytes)).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(error.kind(), "File exists. Choose a different name")
        } else {
            error
        }
    })
}

// Decode only the current frame. Replay and save both use the original encoded bytes.
struct Player {
    reader: gif::Decoder<Cursor<Arc<[u8]>>>,
    palette: Vec<[u8; 3]>,
    number: usize,
    delay: Duration,
    due: Option<Instant>,
    drawn: bool,
}

impl Player {
    fn new(bytes: Arc<[u8]>) -> Result<Self> {
        let reader = gif::Decoder::new(Cursor::new(bytes))?;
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

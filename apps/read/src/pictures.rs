use myr::{
    graphics::Image,
    render::{Color, Frame, Rect},
};
use std::collections::HashMap;

#[cfg(feature = "kitty")]
use {
    crate::{
        App,
        library::{BookRoot, Source, open_file},
        routes::Location,
    },
    myr::{
        navigation::HistoryEntryId,
        terminal::{ConfiguredApplication, WakeHandle, capture_background_unwind},
    },
    myr_app_picture::{Picture, Preview},
    std::{
        panic::UnwindSafe,
        sync::mpsc::{self, Receiver, TryRecvError},
        thread,
    },
};

#[cfg(all(test, feature = "kitty"))]
mod tests;

#[cfg(feature = "kitty")]
mod playback;

// Bound the working set even for a page packed with tiny images.
const MAX_VISIBLE: usize = 8;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Target {
    Inline(String),
    Linked,
}

impl Target {
    pub fn border(&self) -> u16 {
        u16::from(matches!(self, Self::Inline(_)))
    }

    #[cfg(feature = "kitty")]
    fn open(&self, root: &BookRoot, source: &Source) -> Result<std::fs::File, String> {
        let source = match self {
            Self::Inline(url) => root.resolve(source, url)?.0,
            Self::Linked => source.clone(),
        };
        let Source::Preview(path) = source else {
            return Err("Expected a local picture".into());
        };
        open_file(&path)
    }

    #[cfg(feature = "kitty")]
    fn load(&self, root: &BookRoot, source: &Source) -> Result<Picture, String> {
        let file = self.open(root, source)?;
        let preview = match self {
            Self::Inline(_) => crate::DECODER.preview(file, true),
            Self::Linked => crate::DECODER.large_preview(file),
        };
        match preview.map_err(|e| e.to_string())? {
            Preview::Picture(picture) => Ok(picture),
            Preview::Other(_) => Err("Unsupported image format".into()),
        }
    }
}

struct Cached {
    #[cfg(feature = "kitty")]
    animated: bool,
    size: [u32; 2],
    label: String,
    pixels: Option<Image>,
}

#[derive(Default)]
pub struct Pictures {
    cell: Option<[f64; 2]>,
    #[cfg(feature = "kitty")]
    pub page_cell: Option<[f64; 2]>,
    visible: Vec<Target>,
    cache: HashMap<Target, Result<Cached, String>>,
    #[cfg(feature = "kitty")]
    playback: Option<playback::Playback>,
    #[cfg(feature = "kitty")]
    pub play_on_open: bool,
}

impl Pictures {
    #[cfg(feature = "kitty")]
    pub fn cell_size(&self) -> [f64; 2] {
        self.cell.unwrap_or([10.0, 20.0])
    }

    #[cfg(feature = "kitty")]
    pub fn configure(&mut self, enabled: bool) -> bool {
        let cell = enabled.then(myr_app_picture::cell_size);
        if self.cell == cell {
            return false;
        }
        if !enabled {
            self.stop();
            self.play_on_open = false;
            self.cache.retain(|_, result| result.is_ok());
        }
        self.cell = cell;
        true
    }

    pub fn enabled(&self) -> bool {
        self.cell.is_some()
    }

    pub fn size(&self, target: &Target) -> Option<[u32; 2]> {
        self.cell?;
        Some(self.cache.get(target)?.as_ref().ok()?.size)
    }

    #[cfg(feature = "kitty")]
    pub fn fit(&self, target: &Target, width: u16, height: u16) -> Option<Rect> {
        // Book borders are drawn in pixels. Only the terminal view needs a cell on each side.
        let border = target.border();
        let (cell, dx, dy) = match self.page_cell {
            Some(page) => (page, 0, border),
            None => (self.cell?, 2 * border, 2 * border),
        };
        if width <= dx || height <= dy {
            return None;
        }
        let fit = match target {
            Target::Linked => myr_app_picture::fit_to_pane,
            Target::Inline(_) => myr_app_picture::fit,
        };
        let mut area = fit(
            Rect::new(0, 0, width - dx, height - dy),
            self.size(target)?,
            cell,
        );
        area.width += dx;
        area.height += dy;
        Some(area)
    }

    #[cfg(not(feature = "kitty"))]
    pub fn fit(&self, _: &Target, _: u16, _: u16) -> Option<Rect> {
        None
    }

    pub fn pixels(&self, target: &Target) -> Option<&Image> {
        self.cache.get(target)?.as_ref().ok()?.pixels.as_ref()
    }

    pub fn frame(&self, target: &Target, _link: Option<usize>) -> Option<&Image> {
        #[cfg(feature = "kitty")]
        if let Some(image) = self.current(target, _link) {
            return Some(image);
        }
        self.pixels(target)
    }

    #[cfg(feature = "kitty")]
    pub fn viewing_image(&self) -> bool {
        self.visible.contains(&Target::Linked)
    }

    pub fn draw_border(&self, frame: &mut Frame, area: Rect, color: Color) {
        let Some(cell) = self.cell else { return };
        let [w, h] = cell.map(|px| px.round().max(1.) as u32);
        let stroke = ((w.min(h) + 5) / 10).clamp(1, 2);
        let top = Rect::new(area.x + 1, area.y, area.width - 2, 1);
        let bottom = Rect {
            y: area.bottom() - 1,
            ..top
        };
        let left = Rect::new(area.x, area.y + 1, 1, area.height - 2);
        let right = Rect {
            x: area.right() - 1,
            ..left
        };

        // Stretch a single pixel row or column along each edge. The picture stays cached.
        draw_edge(frame, top, color, '▁', [1, h], |_, y| y + stroke >= h);
        draw_edge(frame, bottom, color, '▔', [1, h], |_, y| y < stroke);
        draw_edge(frame, left, color, '▕', [w, 1], |x, _| x + stroke >= w);
        draw_edge(frame, right, color, '▏', [w, 1], |x, _| x < stroke);
    }

    pub fn label(&self) -> Option<&str> {
        match self.cache.get(&Target::Linked)? {
            Ok(cached) => Some(&cached.label),
            Err(message) => Some(message),
        }
    }

    pub fn show<'a>(&mut self, targets: impl Iterator<Item = &'a Target>) {
        let previous = std::mem::take(&mut self.visible);
        if self.enabled() {
            for target in targets {
                if !self.visible.contains(target) && !matches!(self.cache.get(target), Some(Err(_)))
                {
                    self.visible.push(target.clone());
                    if self.visible.len() == MAX_VISIBLE {
                        break;
                    }
                }
            }
        }
        #[cfg(feature = "kitty")]
        self.stop_hidden();
        // Keep sizes for pagination and history, but release off-page pixels.
        for target in previous {
            if !self.visible.contains(&target)
                && let Some(Ok(image)) = self.cache.get_mut(&target)
            {
                image.pixels = None;
            }
        }
    }

    pub fn pending(&self) -> Option<&Target> {
        self.visible
            .iter()
            .find(|target| match self.cache.get(target) {
                Some(Ok(cached)) => cached.pixels.is_none(),
                Some(Err(_)) => false,
                None => true,
            })
    }

    #[cfg(feature = "kitty")]
    fn receive(&mut self, target: Target, result: Result<Picture, String>) -> bool {
        if !self.visible.contains(&target) {
            return false;
        }
        let image = result.and_then(|picture| {
            let pixels = picture.pixels.ok_or("Image unavailable")?;
            Ok(Cached {
                animated: picture.animated,
                size: pixels.size(),
                label: picture.label,
                pixels: Some(pixels),
            })
        });
        if target == Target::Linked
            && std::mem::take(&mut self.play_on_open)
            && image.as_ref().is_ok_and(|picture| picture.animated)
        {
            self.toggle(Target::Linked, None, std::time::Instant::now());
        }
        self.cache.insert(target, image);
        true
    }
}

fn draw_edge(
    frame: &mut Frame,
    area: Rect,
    color: Color,
    symbol: char,
    [width, height]: [u32; 2],
    on_edge: impl Fn(u32, u32) -> bool,
) {
    let buffer = frame.buffer_mut();
    let background = buffer[(area.x, area.y)].bg;
    for pos in area.positions() {
        buffer[pos].set_char(symbol).set_fg(color);
    }
    // Terminal-defined colors have no known RGB value. Keep the edge-aligned glyphs.
    let (Color::Rgb(r, g, b), Color::Rgb(br, bg, bb)) = (color, background) else {
        return;
    };
    if let Some(image) = Image::from_fn(width, height, |x, y| {
        if on_edge(x, y) {
            [r, g, b]
        } else {
            [br, bg, bb]
        }
    }) {
        frame.render_widget(&image, area);
    }
}

#[cfg(feature = "kitty")]
pub enum Loading {
    Poster {
        visit: HistoryEntryId,
        target: Target,
        task: Receiver<Result<Picture, String>>,
    },
    Animation(Receiver<()>),
}

#[cfg(feature = "kitty")]
fn decode<T: Send + 'static>(
    name: &str,
    work: impl FnOnce(&WakeHandle) -> T + Send + UnwindSafe + 'static,
) -> std::io::Result<Receiver<T>> {
    let ui = WakeHandle::current();
    let (send, result) = mpsc::channel();
    thread::Builder::new().name(name.into()).spawn(move || {
        if let Ok(value) = capture_background_unwind(|| work(&ui)).result {
            let _ = send.send(value);
        }
        // A panicking decoder must disconnect before the UI checks the result.
        drop(send);
        ui.wake();
    })?;
    Ok(result)
}

#[cfg(feature = "kitty")]
impl App {
    pub fn motion_visible(&self) -> bool {
        !self.backgrounded && self.ui.host.floating().is_none()
    }

    pub fn poll_pictures(&mut self) -> bool {
        let visit = self.screens.current_id();
        if let Some(job) = &self.loading {
            match job {
                Loading::Poster {
                    visit: owner,
                    target,
                    task,
                } => {
                    let result = match task.try_recv() {
                        Ok(result) => result,
                        Err(TryRecvError::Empty) => return false,
                        Err(TryRecvError::Disconnected) => Err("Preview stopped".into()),
                    };
                    if *owner == visit {
                        let target = target.clone();
                        self.loading = None;
                        return self.finish_picture(target, result);
                    }
                }
                Loading::Animation(task) if matches!(task.try_recv(), Err(TryRecvError::Empty)) => {
                    return false;
                }
                Loading::Animation(_) => (),
            }
            self.loading = None;
        }

        if self.motion_visible()
            && let Some((target, request)) = self
                .screens
                .current_state_mut()
                .page_mut()
                .and_then(|reader| reader.pictures.take_request())
            && let Location::Document(source, _) = self.screens.current().route()
        {
            let source = source.clone();
            let root = self.library.root.clone();
            match decode("reader-animation", move |ui| {
                request.run(target.open(&root, &source), ui)
            }) {
                Ok(task) => self.loading = Some(Loading::Animation(task)),
                Err(error) => {
                    if let Some(page) = self.screens.current_state_mut().page_mut() {
                        page.pictures.stop();
                    }
                    self.set_error(Some(error.to_string()));
                    return true;
                }
            }
            return false;
        }
        let current = self.screens.current();
        let Some(target) = current
            .state
            .page()
            .and_then(|page| page.pictures.pending())
        else {
            return false;
        };
        let Location::Document(source, _) = current.route() else {
            return false;
        };
        let source = source.clone();
        let root = self.library.root.clone();
        let request = target.clone();
        let task = decode("reader-image", move |_| request.load(&root, &source));
        match task {
            Ok(task) => {
                self.loading = Some(Loading::Poster {
                    visit,
                    target: target.clone(),
                    task,
                });
                false
            }
            Err(error) => self.finish_picture(target.clone(), Err(error.to_string())),
        }
    }

    fn finish_picture(&mut self, target: Target, result: Result<Picture, String>) -> bool {
        if let Some(reader) = self.screens.current_state_mut().page_mut()
            && reader.pictures.receive(target, result)
        {
            reader.layout = None;
            return true;
        }
        false
    }
}

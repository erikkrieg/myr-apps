mod blast;
mod foliage;
mod landscape;
mod paint;
mod projection;
mod relief;
#[cfg(test)]
mod tests;
mod tiles;

use self::{
    blast::Blast,
    landscape::Landscape,
    projection::{CellPixels, Projection},
    tiles::{Motion, Tile},
};
use crate::views::Face;
use myr::{
    graphics::{Canvas, Graphic, Image, Rgb, Scene},
    ratatui::{
        Frame,
        buffer::Buffer,
        layout::{Position, Rect},
        widgets::{Paragraph, Widget},
    },
    theme::{Role, Theme},
    widget::View,
};
use myrsweeper::{Game, Phase};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Copy)]
pub struct Options {
    pub enabled: bool,
    pub paused: bool,
    pub dots: bool,
}

struct Ground {
    projection: Projection,
    background: Rgb,
    tiles: Vec<Tile>,
    scene: Scene,
    motion: Vec<Motion>,
}

#[derive(Default)]
pub struct Island {
    pub options: Options,
    pub deadline: Option<Instant>,
    pub backgrounded: bool,
    controls: Vec<(Rect, &'static str)>,
    last: Option<Instant>,
    elapsed: Duration,
    projection: Option<Projection>,
    cell_pixels: Option<CellPixels>,
    targets: Vec<Rect>,
    land: Option<Landscape>,
    ground: Option<Ground>,
    blast: Option<Blast>,
}

impl Island {
    pub fn resize(&mut self) {
        self.cell_pixels = None;
        self.targets.clear();
        self.projection = None;
        self.controls.clear();
    }

    pub fn cell_at(&self, pos: Position) -> Option<usize> {
        self.targets.iter().position(|r| r.contains(pos))
    }

    pub fn control_at(&self, pos: Position) -> Option<&'static str> {
        self.controls
            .iter()
            .find_map(|&(rect, command)| rect.contains(pos).then_some(command))
    }

    pub fn control(&mut self, command: &str, phase: Phase) -> bool {
        match command {
            "motion" => self.options.paused = !self.options.paused,
            "clues" => self.options.dots = !self.options.dots,
            "replay" if phase == Phase::Lost => self.replay(),
            _ => return false,
        }
        true
    }

    pub fn idle(&mut self) {
        self.deadline = None;
        self.last = None;
    }

    pub fn replay(&mut self) {
        self.options.paused = false;
        self.blast = None;
        self.last = None;
    }

    fn advance(&mut self, game: &Game, now: Instant, focused: bool) {
        let running = focused && !self.options.paused && !self.backgrounded;
        if let Some(previous) = self.last.filter(|_| running) {
            self.elapsed += now
                .saturating_duration_since(previous)
                .min(Duration::from_millis(140));
        }
        self.last = running.then_some(now);
        if game.phase() == Phase::Lost && self.blast.is_none() {
            self.blast = Some(Blast::new(
                game,
                (!self.options.paused).then_some(self.elapsed),
            ));
        }
        let mut period = Duration::from_millis(100);
        if let Some(blast) = &mut self.blast {
            blast.advance(self.elapsed);
            if blast.active(self.elapsed) {
                period = Duration::from_millis(40);
            }
        }
        self.deadline = running.then_some(now + period);
    }

    fn tiles(&mut self, game: &Game) -> Vec<Tile> {
        let land = self.land.get_or_insert_with(|| Landscape::new(game));
        game.cells()
            .iter()
            .enumerate()
            .map(|(i, &cell)| Tile {
                face: Face::visible(cell, game.phase()),
                elevation: land.elevation(i),
                depth: self.blast.as_ref().map_or(0, |blast| blast.depth()[i]),
            })
            .collect()
    }

    fn render_image(
        &mut self,
        game: &Game,
        p: Projection,
        tiles: &[Tile],
        selected: Option<usize>,
        background: Rgb,
    ) -> Option<Image> {
        let land = self.land.as_ref()?;
        if self
            .ground
            .as_ref()
            .is_none_or(|g| g.projection != p || g.background != background || g.tiles != tiles)
        {
            let [width, height] = p.size;
            let mut scene = Scene::new(Canvas::new(width, height, background)?, p.camera())?;
            land.draw(&mut scene);
            let motion = tiles::terrain(&mut scene, land, tiles, game.width());
            self.ground = Some(Ground {
                projection: p,
                background,
                tiles: tiles.to_vec(),
                scene,
                motion,
            });
        }
        let ground = self.ground.as_ref()?;
        let mut scene = ground.scene.clone();
        let t = self.elapsed.as_secs_f32();
        land.animate(&mut scene, t);
        for part in &ground.motion {
            part.draw(&mut scene, t);
        }
        if let Some(blast) = &self.blast {
            blast.draw(&mut scene, land, self.elapsed);
        }
        let mut image = scene.into_canvas();
        tiles::labels(&mut image, p, &ground.tiles, self.options.dots);
        if let Some(i) = selected {
            tiles::cursor(&mut image, p, &ground.tiles, i);
        }
        Some(image.into_image())
    }

    pub fn render(&mut self, frame: &mut Frame, view: View, game: &Game, cursor: usize) -> Rect {
        self.controls.clear();
        let area = view.area;
        let theme = view.theme;
        let body = Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(2),
        );
        let pixels = *self.cell_pixels.get_or_insert_with(CellPixels::terminal);
        self.projection = Projection::fit(game, body, pixels, cursor, self.projection);
        let Some(p) = self.projection else {
            self.targets.clear();
            self.idle();
            frame.render_widget(Paragraph::new("Enlarge the board pane to play."), area);
            return Rect::default();
        };
        self.advance(game, Instant::now(), view.focused);
        let land = self.land.get_or_insert_with(|| Landscape::new(game));
        let mut title = theme.line("Voxel Island", Role::Accent);
        if self.options.paused {
            let hint = "motion paused · m resume";
            let label = if title.width() + 3 + hint.chars().count() <= usize::from(area.width) {
                hint
            } else {
                "motion paused"
            };
            if title.width() + 3 + label.len() <= usize::from(area.width) {
                title.spans.push(theme.span(" · ", Role::Muted));
            } else {
                title.spans.clear();
            }
            let x = area.x + title.width() as u16;
            let width = label.chars().count() as u16;
            self.controls.push((
                Rect::new(x, area.y, width.min(area.right() - x), 1),
                "motion",
            ));
            title.spans.push(theme.span(label, Role::Warning));
        }
        for label in [land.name(), game.phase().label()] {
            if title.width() + 3 + label.len() <= usize::from(area.width) {
                title
                    .spans
                    .push(theme.span(format!(" · {label}"), Role::Muted));
            }
        }
        frame.render_widget(
            Paragraph::new(title),
            Rect::new(area.x, area.y, area.width, 1),
        );
        let selected = view.focused.then_some(cursor);
        let background = theme.palette().background.rgb_or([24, 26, 39]);
        let tiles = self.tiles(game);
        let targets = p.hit_boxes(&tiles);
        let fallback = BoardText {
            game,
            targets: &targets,
            selected,
            theme,
        };
        let layer = Graphic::new(fallback)
            .image(|| self.render_image(game, p, &tiles, selected, background));
        frame.render_widget(layer, p.area);
        self.targets = targets;
        let mut position = theme.line(
            format!(
                "row {} · col {}",
                cursor / game.width() + 1,
                cursor % game.width() + 1
            ),
            Role::Muted,
        );
        if view.focused {
            let replay = if game.phase() == Phase::Lost {
                Some(("r", "replay", Some("replay")))
            } else {
                None
            };
            for (key, label, action) in replay.into_iter().chain([
                (
                    "m",
                    if self.options.paused {
                        "resume"
                    } else {
                        "pause motion"
                    },
                    Some("motion"),
                ),
                (
                    "d",
                    if self.options.dots { "digits" } else { "dots" },
                    Some("clues"),
                ),
                ("hjkl", "move", None),
            ]) {
                let hint = theme.hint_line(&[(key, label)]);
                if position.width() + 3 + hint.width() <= usize::from(area.width) {
                    position.spans.push(theme.span(" · ", Role::Muted));
                    if let Some(command) = action {
                        let x = area.x + position.width() as u16;
                        self.controls.push((
                            Rect::new(x, area.bottom() - 1, hint.width() as u16, 1),
                            command,
                        ));
                    }
                    position.spans.extend(hint.spans);
                }
            }
        }
        frame.render_widget(
            Paragraph::new(position),
            Rect::new(area.x, area.bottom() - 1, area.width, 1),
        );
        p.area
    }
}

struct BoardText<'a> {
    game: &'a Game,
    targets: &'a [Rect],
    selected: Option<usize>,
    theme: Theme,
}

impl Widget for BoardText<'_> {
    fn render(self, _: Rect, buf: &mut Buffer) {
        for (i, &cell) in self.game.cells().iter().enumerate() {
            let target = self.targets[i];
            if target.is_empty() {
                continue;
            }
            let pos = Position::new(target.x + target.width / 2, target.y + target.height / 2);
            let (symbol, role) = Face::visible(cell, self.game.phase()).text();
            let style = if self.selected == Some(i) {
                self.theme.cursor()
            } else {
                self.theme.style(role)
            };
            buf[pos].set_char(symbol).set_style(style);
        }
    }
}

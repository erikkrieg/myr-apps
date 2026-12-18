mod blast;
mod cursor;
mod flags;
mod foliage;
mod landscape;
mod paint;
mod projection;
mod relief;
mod stream;
#[cfg(test)]
mod tests;
mod tiles;

use self::{
    blast::Blast,
    landscape::Landscape,
    projection::Projection,
    tiles::{Motion, Tile},
};
use crate::{
    graphics::BoardImage,
    grid::{CellPixels, Grid, Scale},
    views::{CellText, Face},
};
use myr::{
    graphics::{Canvas, Rgb, Scene},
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
    cursor: cursor::Cursor,
}

pub struct IslandLayout {
    pub grid: Grid,
    projection: Projection,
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
    land: Option<Landscape>,
    ground: Option<Ground>,
    blast: Option<Blast>,
}

impl Island {
    pub fn layout(
        &mut self,
        game: &Game,
        pane: Rect,
        grid: Grid,
        scale: Scale,
        pixels: CellPixels,
    ) -> IslandLayout {
        if scale == Scale::Fit
            && grid.columns() as usize == game.width()
            && grid.rows() as usize == game.height()
        {
            let land = self.land.get_or_insert_with(|| Landscape::new(game));
            if let Some(fitted) = Projection::overview(game, pane, grid, pixels, land.margins()) {
                return fitted;
            }
        }
        IslandLayout {
            grid,
            projection: Projection::fit(game, pane, grid),
        }
    }

    pub fn resize(&mut self) {
        self.controls.clear();
    }

    pub fn cell_at(&self, grid: Grid, pos: Position) -> Option<usize> {
        let ground = self.ground.as_ref()?;
        ground.projection.cell_at(grid, &ground.tiles, pos)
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
            "cursor" => self.options.cursor = self.options.cursor.next(),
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
                channel: land.stream.bed[i].is_some(),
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
    ) -> Option<BoardImage> {
        let land = self.land.as_ref()?;
        if self
            .ground
            .as_ref()
            .is_none_or(|g| g.projection != p || g.background != background || g.tiles != tiles)
        {
            self.ground = None;
            let [width, height] = p.size;
            let mut scene = Scene::new(Canvas::new(width, height, background)?, p.camera())?;
            land.draw(&mut scene);
            let motion = tiles::terrain(&mut scene, land, tiles, game.width());
            land.stream.draw(&mut scene, tiles);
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
        land.stream.animate(&mut scene, tiles, t);
        for part in &ground.motion {
            part.draw(&mut scene, t);
        }
        if let Some(blast) = &self.blast {
            blast.draw(&mut scene, land, self.elapsed);
        }
        let mut image = scene.into_canvas();
        tiles::labels(&mut image, p, &ground.tiles, self.options.dots);
        if let Some(i) = selected {
            let surface = p.surface(&ground.tiles, i);
            if self.options.cursor == cursor::Cursor::Halo && ground.tiles[i].face == Face::Covered
            {
                cursor::illuminate(&mut image, surface, ground.tiles[i].channel);
            }
            self.options.cursor.draw(&mut image, surface, t, background);
        }
        Some(p.image(image))
    }

    pub fn render(
        &mut self,
        frame: &mut Frame,
        view: View,
        game: &Game,
        cursor: usize,
        layout: IslandLayout,
        heading: Rect,
    ) {
        self.controls.clear();
        let area = view.area;
        let theme = view.theme;
        let IslandLayout {
            grid,
            projection: p,
        } = layout;
        self.advance(game, Instant::now(), view.focused);
        let land = self.land.get_or_insert_with(|| Landscape::new(game));
        let mut title = theme.line("Voxel Island", Role::Accent);
        let gap = if heading.width < 40 { "  " } else { " · " };
        let room = usize::from(heading.width);
        let sep = gap.chars().count();
        if self.options.paused {
            let remaining =
                room.saturating_sub(title.width() + 2 * sep + self.options.cursor.label().len());
            let label = ["motion paused · m resume", "motion paused", "paused"]
                .into_iter()
                .find(|label| label.chars().count() <= remaining)
                .unwrap_or("motion paused");
            if title.width() + sep + label.len() <= room {
                title.spans.push(theme.span(gap, Role::Muted));
            } else {
                title.spans.clear();
            }
            let x = heading.x + title.width() as u16;
            let width = label.chars().count() as u16;
            self.controls.push((
                Rect::new(x, heading.y, width.min(heading.right() - x), 1),
                "motion",
            ));
            title.spans.push(theme.span(label, Role::Warning));
        }
        for label in [self.options.cursor.label(), land.name()] {
            if title.width() + sep + label.len() <= room {
                title
                    .spans
                    .push(theme.span(format!("{gap}{label}"), Role::Muted));
            }
        }
        frame.render_widget(Paragraph::new(title), heading);
        let selected = view.focused.then_some(cursor);
        let background = theme.palette().background.rgb_or([24, 26, 39]);
        let tiles = self.tiles(game);
        let fallback = BoardText {
            game,
            grid,
            selected,
            theme,
        };
        frame.render_widget(fallback, p.area);
        if let Some(image) = self.render_image(game, p, &tiles, selected, background) {
            frame.render_widget(&image, p.area);
        }
        let mut position = grid.position(cursor, game, theme, area.width);
        if view.focused {
            let compact = position.width()
                + " · m pause motion · u cursor · d digits".chars().count()
                > usize::from(area.width);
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
                    } else if compact {
                        "pause"
                    } else {
                        "pause motion"
                    },
                    Some("motion"),
                ),
                ("u", "cursor", Some("cursor")),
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
    }
}

struct BoardText<'a> {
    game: &'a Game,
    grid: Grid,
    selected: Option<usize>,
    theme: Theme,
}

impl Widget for BoardText<'_> {
    fn render(self, _: Rect, buf: &mut Buffer) {
        for (i, target) in self.grid.cells(self.game.width()) {
            CellText {
                face: Face::visible(self.game.cells()[i], self.game.phase()),
                selected: self.selected == Some(i),
                theme: self.theme,
            }
            .render(target, buf);
        }
    }
}

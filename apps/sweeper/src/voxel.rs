mod animation;
mod blast;
mod cursor;
mod flags;
mod foliage;
mod landscape;
mod paint;
mod picture;
mod projection;
mod relief;
mod stream;
#[cfg(test)]
mod tests;
mod tiles;

use self::{
    animation::{Renderer, Snapshot},
    blast::Blast,
    landscape::Landscape,
    projection::Projection,
    tiles::{Motion, Tile},
};
use crate::{
    board::{CellText, Face},
    graphics::BoardImage,
    grid::{CellPixels, Grid, Scale},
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
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy)]
pub struct Options {
    pub paused: bool,
    pub dots: bool,
    cursor: cursor::Cursor,
}

pub struct IslandLayout {
    pub grid: Grid,
    projection: Projection,
}

struct Surface {
    area: Rect,
    image: BoardImage,
}

struct Ground {
    projection: Projection,
    region: Option<Rect>,
    background: Rgb,
    tiles: Vec<Tile>,
    scene: Scene,
    motion: Vec<Motion>,
    land: Arc<Landscape>,
}

impl Ground {
    fn build(
        projection: Projection,
        background: Rgb,
        land: &Arc<Landscape>,
        tiles: &[Tile],
        width: usize,
        region: Option<Rect>,
    ) -> Option<Self> {
        let (origin, [w, h]) = region.map_or(([0; 2], projection.size), |r| {
            (
                [u32::from(r.x), u32::from(r.y)],
                [u32::from(r.width), u32::from(r.height)],
            )
        });
        let mut scene = Scene::region(Canvas::new(w, h, background)?, projection.camera(), origin)?;
        land.draw(&mut scene);
        let motion = tiles::terrain(&mut scene, land, tiles, width, |i| {
            region.is_none_or(|r| r.intersects(projection.cell_bounds(tiles, i)))
        });
        land.stream.draw(&mut scene, tiles);
        Some(Self {
            projection,
            region,
            background,
            land: land.clone(),
            scene,
            motion,
            tiles: tiles.to_vec(),
        })
    }

    fn paint(
        &self,
        elapsed: Duration,
        dots: bool,
        dimmed: bool,
        blast: Option<&Blast>,
    ) -> picture::Picture {
        let canvas = self.canvas(elapsed, dots, blast);
        picture::Picture::new(canvas, self.projection, elapsed, dimmed, self.background)
    }

    fn canvas(&self, elapsed: Duration, dots: bool, blast: Option<&Blast>) -> Canvas {
        let mut scene = self.scene.clone();
        // Keep wind and water at their own cadence when debris needs faster frames.
        let time = if blast.is_some_and(|effect| effect.active(elapsed)) {
            let step = animation::INTERVAL.as_secs_f32();
            (elapsed.as_secs_f32() / step).floor() * step
        } else {
            elapsed.as_secs_f32()
        };
        self.land.animate(&mut scene, time);
        self.land.stream.animate(&mut scene, &self.tiles, time);
        for part in &self.motion {
            part.draw(&mut scene, time);
        }
        if let Some(blast) = blast {
            blast.draw(&mut scene, &self.land, elapsed);
        }
        let mut canvas = scene.into_canvas();
        let origin = self.region.map_or([0, 0], |r| [r.x.into(), r.y.into()]);
        tiles::labels(&mut canvas, self.projection, &self.tiles, dots, origin);
        canvas
    }
}

#[derive(Default)]
pub struct Island {
    pub options: Options,
    pub deadline: Option<Instant>,
    pub backgrounded: bool,
    controls: Vec<(Rect, &'static str)>,
    last: Option<Instant>,
    renderer: Renderer,
    elapsed: Duration,
    land: Option<Arc<Landscape>>,
    visible: Option<Projection>,
    surface: Option<Surface>,
    blast: Option<Blast>,
    replaying: bool,
}

impl Island {
    pub fn next_game(&mut self) -> Self {
        // Keep only the displayed pixels. The new game owns its terrain and workers.
        Self {
            options: self.options,
            backgrounded: self.backgrounded,
            surface: self.surface.take(),
            ..Self::default()
        }
    }

    pub fn hide(&mut self) {
        self.surface = None;
        self.visible = None;
    }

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
            let land = self
                .land
                .get_or_insert_with(|| Arc::new(Landscape::new(game)));
            if let Some(fitted) = Projection::overview(game, pane, grid, pixels, land.margins()) {
                return fitted;
            }
        }
        IslandLayout {
            grid,
            projection: Projection::fit(game, pane, grid),
        }
    }

    pub fn cells_changed(&mut self, game: &Game) {
        if game.phase() != Phase::Lost && self.renderer.frame.is_some() {
            let tiles = self.tiles(game);
            if let Some(land) = &self.land {
                self.renderer.prepare_cells(tiles, land, game.width());
            }
        }
    }

    pub fn cells_ready(&self) -> bool {
        self.renderer.frame.is_some() && !self.renderer.editing()
    }

    pub fn completed_time(&self) -> Option<Duration> {
        self.renderer.frame.as_ref()?.picture.completed_time()
    }

    pub fn resize(&mut self) {
        self.controls.clear();
    }

    pub fn cell_at(&self, grid: Grid, pos: Position, width: usize) -> Option<usize> {
        let projection = self.visible?;
        if self.surface.is_none() {
            return grid.cell_at(pos, width);
        }
        projection.cell_at(grid, self.renderer.tiles()?, pos)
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

    pub fn tick(&mut self, now: Instant) -> bool {
        if self.deadline.is_none_or(|deadline| deadline > now) {
            return false;
        }
        if !self.renderer.poll() {
            self.deadline = Some(now + Duration::from_millis(2));
            return false;
        }
        true
    }

    pub fn idle(&mut self) {
        self.deadline = None;
        self.last = None;
    }

    fn replay(&mut self) {
        // Resetting again would discard the first frame while it is still being drawn.
        if self.replaying && !self.options.paused {
            return;
        }
        self.replaying = true;
        self.options.paused = false;
        self.blast = None;
        self.renderer.reset();
        self.last = None;
    }

    fn advance(&mut self, game: &Game, now: Instant, focused: bool) {
        let running = focused && !self.options.paused && !self.backgrounded;
        if let Some(previous) = self.last.filter(|_| running) {
            self.elapsed += now
                .saturating_duration_since(previous)
                .min(Duration::from_millis(140));
        }
        if !running
            && self.blast.is_none()
            && let Some(front) = &self.renderer.frame
        {
            self.elapsed = front.picture.elapsed;
        }
        self.last = running.then_some(now);
        if game.phase() == Phase::Lost && self.blast.is_none() {
            self.blast = Some(Blast::new(
                game,
                (!self.options.paused).then_some(self.elapsed),
            ));
        }
        if let Some(blast) = &mut self.blast {
            blast.advance(self.elapsed);
            if !blast.active(self.elapsed) {
                self.replaying = false;
            }
        }
    }

    fn tiles(&mut self, game: &Game) -> Vec<Tile> {
        let land = self
            .land
            .get_or_insert_with(|| Arc::new(Landscape::new(game)));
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
        tiles: Vec<Tile>,
        selected: Option<usize>,
        background: Rgb,
    ) -> Option<BoardImage> {
        let land = self.land.as_ref()?;
        self.renderer.request(Snapshot {
            projection: p,
            background,
            tiles: tiles.into(),
            dimmed: self.options.cursor == cursor::Cursor::Spotlight && selected.is_some(),
            dots: self.options.dots,
        });
        self.deadline = self.renderer.advance(
            land,
            game.width(),
            self.elapsed,
            self.blast.as_ref(),
            selected,
            self.last.is_some(),
        );
        let front = self.renderer.frame.as_ref()?;
        Some(
            front
                .picture
                .draw(p, &front.state.tiles, selected, self.options, background),
        )
    }

    pub fn render_board(
        &mut self,
        frame: &mut Frame,
        view: View,
        game: &Game,
        cursor: usize,
        layout: IslandLayout,
    ) -> Rect {
        let IslandLayout { grid, projection } = layout;
        self.advance(game, Instant::now(), view.focused);
        let selected = view.focused.then_some(cursor);
        let background = view.theme.palette().background.rgb_or([24, 26, 39]);
        let tiles = self.tiles(game);
        let (world, window) = projection.backing(game, view.area, grid);
        let area = projection.area;
        if let Some(mut image) = self.render_image(game, world, tiles, selected, background) {
            image.clip(window);
            self.surface = Some(Surface { area, image });
        } else if self.deadline.is_some() {
            // A missing placement deletes the old Kitty image. Reuse it until
            // the replacement is ready, without exposing the new text grid.
            self.visible = None;
            if let Some(previous) = &self.surface
                && previous.area.intersection(view.area) == previous.area
                && previous.area.y > view.area.y
                && previous.area.bottom() < view.area.bottom()
            {
                frame.render_widget(&previous.image, previous.area);
                return previous.area;
            }
            return area;
        } else {
            self.surface = None;
        }
        self.visible = Some(world.view(area, window));
        frame.render_widget(
            BoardText {
                game,
                grid,
                selected,
                theme: view.theme,
            },
            area,
        );
        if let Some(surface) = &self.surface {
            frame.render_widget(&surface.image, area);
        }
        area
    }

    pub fn render_controls(
        &mut self,
        frame: &mut Frame,
        view: View,
        game: &Game,
        cursor: usize,
        grid: Grid,
        heading: Rect,
    ) {
        self.controls.clear();
        let area = view.area;
        let theme = view.theme;
        let land = self
            .land
            .get_or_insert_with(|| Arc::new(Landscape::new(game)));
        let mut title = theme.line(crate::board::Style::Voxel.title(), Role::Accent);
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

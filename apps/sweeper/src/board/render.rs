use super::{Board, CellText, Face, MOVES, Style};
use crate::{grid::CellPixels, zoom::ZoomBar};
use myr::{
    graphics::Graphic,
    ratatui::{
        Frame,
        layout::Rect,
        widgets::{Paragraph, Wrap},
    },
    theme::{Role, Theme},
    widget::View,
};

impl Board<'_> {
    pub(super) fn draw(&mut self, frame: &mut Frame, view: View) {
        let pixels = self.pixels();
        let grid = self.state.grid.layout(
            view.area,
            self.game,
            self.state.cursor,
            self.state.scale,
            pixels,
        );
        self.state.grid = grid;
        let style = if grid.raster.width == 0 {
            Style::Text
        } else {
            self.display.current
        };

        #[cfg(feature = "voxel")]
        {
            self.state.island_visible = style == Style::Voxel && !grid.area.is_empty();
            if !self.state.island_visible {
                self.state.island.hide();
            }
        }
        if grid.area.is_empty() {
            self.state.zoom = ZoomBar::default();
            if let Some(meter) = &mut self.meter {
                meter.view(None);
            }
            frame.render_widget(
                Paragraph::new("Enlarge the board pane to play.").wrap(Wrap { trim: false }),
                view.area,
            );
            return;
        }
        #[cfg(feature = "voxel")]
        if self.state.island_visible {
            self.draw_island(frame, view, pixels);
            return;
        }

        let occupied = Rect::new(
            grid.area.x.saturating_sub(3),
            grid.area.y.saturating_sub(1),
            grid.area.width + 3,
            grid.area.height + 1,
        );
        let heading = self.controls(frame, view, pixels, style, occupied);
        let theme = view.theme;
        let difficulty = self.game.difficulty.label();
        let label = if usize::from(frame.area().width)
            < crate::title::FULL_STATS_WIDTH + 2 + difficulty.len()
        {
            difficulty
        } else {
            style.title()
        };
        frame.render_widget(theme.line(label, Role::Accent), heading);
        self.coordinates(frame, theme);
        self.cells(frame, view);
        self.position(frame, view);
        if let Some(meter) = &mut self.meter {
            meter.drawn(self.state.cursor, true, None);
        }
    }

    fn cells(&mut self, frame: &mut Frame, view: View) {
        let grid = self.state.grid;
        let theme = view.theme;
        let selected = view.focused.then_some(self.state.cursor);
        // A fractional zoom puts some tile edges inside terminal cells.
        // Keep the text grid for copying and place one continuous image over it.
        #[cfg(feature = "kitty")]
        let joined = self.display.current == Style::Tiles && grid.fractional();

        for (index, area) in grid.cells(self.game.width()) {
            let face = Face::visible(self.game.cells()[index], self.game.phase());
            let selected = selected == Some(index);
            let tile = Graphic::new(CellText {
                face,
                selected,
                theme,
            });
            #[cfg(feature = "kitty")]
            let tile = tile.image(|| {
                (!joined && grid.raster.width != 0).then(|| {
                    self.state
                        .art
                        .image(theme.palette(), grid.raster, face, selected)
                })
            });
            frame.render_widget(tile, area);
        }
        #[cfg(feature = "kitty")]
        if joined {
            let image = self
                .state
                .art
                .board(theme.palette(), grid, self.game, selected);
            frame.render_widget(image, grid.area);
        }
    }

    #[cfg(feature = "voxel")]
    fn draw_island(&mut self, frame: &mut Frame, view: View, pixels: CellPixels) {
        let state = &mut self.state;
        let layout = state
            .island
            .layout(self.game, view.area, state.grid, state.scale, pixels);
        state.grid = layout.grid;
        let occupied = state
            .island
            .render_board(frame, view, self.game, state.cursor, layout);
        let heading = self.controls(frame, view, pixels, Style::Voxel, occupied);
        let state = &mut self.state;
        state
            .island
            .render_controls(frame, view, self.game, state.cursor, state.grid, heading);
        if let Some(meter) = &mut self.meter {
            meter.drawn(
                state.cursor,
                state.island.cells_ready(),
                state.island.completed_time(),
            );
        }
    }

    fn controls(
        &mut self,
        frame: &mut Frame,
        view: View,
        pixels: CellPixels,
        style: Style,
        occupied: Rect,
    ) -> Rect {
        let mut heading =
            self.state
                .zoom
                .draw(frame, view, self.state.grid, self.state.scale, pixels);
        if let Some(meter) = &mut self.meter {
            meter.view(Some(style));
            meter.render(frame, view, occupied, &mut heading);
        }
        heading
    }

    fn coordinates(&self, frame: &mut Frame, theme: Theme) {
        let grid = self.state.grid;
        let label_spacing = if self.game.width() >= 10 { 3 } else { 2 };
        let sparse_labels = grid.area.width < label_spacing * grid.columns();
        for col in 0..grid.columns() {
            let rect = grid.rect(col, 0);
            let number = grid.left + usize::from(col) + 1;
            if sparse_labels && number != 1 && !number.is_multiple_of(5) {
                continue;
            }
            let x = rect.x + rect.width / 2 - 1;
            frame.render_widget(
                theme.span(format!("{number:>2}"), Role::Muted),
                Rect::new(x, rect.y - 1, 2, 1),
            );
        }
        for row in 0..grid.rows() {
            let rect = grid.rect(0, row);
            let number = grid.top + usize::from(row) + 1;
            frame.render_widget(
                Paragraph::new(theme.line(format!("{number:>2}"), Role::Muted)),
                Rect::new(rect.x - 3, rect.y + rect.height / 2, 2, 1),
            );
        }
    }

    fn position(&self, frame: &mut Frame, view: View) {
        let theme = view.theme;
        let area = view.area;
        let grid = self.state.grid;
        let mut position = grid.position(self.state.cursor, self.game, theme, area.width);
        let keys: String = MOVES.iter().map(|entry| entry.0).collect();
        let movement = theme.hint_line(&[(&keys, "move")]);
        if view.focused && position.width() + 3 + movement.width() <= usize::from(area.width) {
            position.spans.push(theme.span(" · ", Role::Muted));
            position.spans.extend(movement.spans);
        }
        frame.render_widget(
            Paragraph::new(position),
            Rect::new(area.x, area.bottom() - 1, area.width, 1),
        );
    }
}

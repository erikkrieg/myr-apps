use super::*;
use myrsweeper::Difficulty;

pub(super) fn projection(game: &Game, cursor: usize, area: Rect) -> Projection {
    let pixels = crate::grid::CellPixels::measure(800, 800, 100, 50).unwrap();
    let grid = Grid::default().layout(
        area,
        game,
        cursor,
        Default::default(),
        pixels,
        crate::board::Style::Voxel,
    );
    Projection::fit(game, area, grid)
}

fn frame(game: &Game, island: &mut Island, cursor: usize) -> BoardImage {
    let projection = projection(game, cursor, Rect::new(0, 0, 54, 24));
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        let tiles = island.tiles(game);
        let frame = island.render_image(game, projection, tiles, Some(cursor), [30, 30, 46]);
        if !island.renderer.editing() {
            return frame.unwrap();
        }
        assert!(Instant::now() < limit, "rendering timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn same_seed_reproduces_the_landscape_new_games_vary_and_wind_preserves_the_board() {
    let game = Game::new(Difficulty::Beginner, 42);
    let mut a = Island::default();
    let first = frame(&game, &mut a, 0);
    assert!(first == frame(&game, &mut Island::default(), 0));
    let other = Game::new(Difficulty::Beginner, 43);
    assert!(first != frame(&other, &mut Island::default(), 0));
    a.elapsed = Duration::from_millis(370);
    a.renderer = Renderer::default();
    assert!(first != frame(&game, &mut a, 0));
    assert_eq!(game.phase(), Phase::Ready);
    assert_eq!(game.revealed(), 0);
    let frozen = frame(&game, &mut a, 0);
    a.options.paused = true;
    a.advance(&game, Instant::now(), true);
    assert!(frozen == frame(&game, &mut a, 0));
    assert_eq!(a.deadline(), None);
}

#[test]
fn the_flag_flutters_in_projection_and_its_pole_stays_planted() {
    let game = Game::new(Difficulty::Beginner, 42);
    let p = projection(&game, 0, Rect::new(0, 0, 100, 50));
    let [w, h] = p.size;
    let silhouettes = [0., 0.25, 0.5, 0.75].map(|time| {
        let mut scene = Scene::new(Canvas::new(w, h, [0; 3]).unwrap(), p.camera()).unwrap();
        flags::standing(&mut scene, [0.; 3], time);
        let canvas = scene.into_canvas();
        canvas
            .pixels()
            .iter()
            .map(|&c| c != [0; 3])
            .collect::<Vec<_>>()
    });
    let [x, y, _] = p.camera().project([0.36, 0.75, 0.]);
    let mut moved = 0;
    for (i, &pixel) in silhouettes[0].iter().enumerate() {
        if silhouettes[1..].iter().any(|frame| frame[i] != pixel) {
            assert!((i % w as usize) as f32 >= x);
            assert!(((i / w as usize) as f32) < y - 0.16 * p.unit);
            moved += 1;
        }
    }
    assert!(
        moved as f32 > 0.02 * p.unit.powi(2),
        "only {moved} pixels moved"
    );
}

#[test]
fn every_cursor_surrounds_the_cell_on_the_smallest_board_scale() {
    let grass = [152, 194, 81];
    for left in [0, 20, 40] {
        let surface = [left as f32, 10., (left + 45) as f32, 39.];
        let mut cursor = cursor::Cursor::default();
        loop {
            let mut canvas = Canvas::new(85, 49, grass).unwrap();
            cursor.draw(&mut canvas, surface, 0., grass);
            let center = (left + 22, 24);
            assert_eq!(canvas.pixel(center.0, center.1), Some(grass));
            for (dx, dy) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
                let ray: Vec<_> = (1..34)
                    .filter_map(|i| canvas.pixel(center.0 + dx * i, center.1 + dy * i))
                    .filter(|&color| color != grass)
                    .collect();
                assert!(ray.len() >= 6, "{cursor:?} {left} {dx} {dy}: {ray:?}");
                assert!(ray.iter().any(|rgb| rgb.iter().all(|&c| c < 50)));
                assert!(ray.iter().any(|rgb| rgb.iter().any(|&c| c >= 225)));
            }
            cursor = cursor.next();
            if cursor == cursor::Cursor::default() {
                break;
            }
        }
    }
}

#[test]
fn the_cursor_clears_its_old_position_and_reuses_the_same_terrain() {
    let mut game = Game::new(Difficulty::Beginner, 55);
    game.reveal(40, Duration::ZERO);
    let mut island = Island::default();
    let first = frame(&game, &mut island, 40);
    let base = island.renderer.tiles().unwrap().as_ptr();
    assert!(first != frame(&game, &mut island, 41));
    assert!(first == frame(&game, &mut island, 40));
    assert_eq!(base, island.renderer.tiles().unwrap().as_ptr());
}

#[test]
fn cursor_patches_match_whole_canvas_drawing_at_edges_and_on_slopes() {
    let game = Game::new(Difficulty::Beginner, 55);
    let mut island = Island::default();
    let p = projection(&game, 0, Rect::new(0, 0, 36, 13));
    let tiles = island.tiles(&game);
    let background = [30, 30, 46];
    let mut options = Options::default();
    let [w, h] = p.size;
    let mut base = Canvas::new(w, h, background).unwrap();
    base.fill_rect(1, 1, w - 2, h - 2, [100, 134, 106]);
    loop {
        let cursor = options.cursor;
        let picture = picture::Picture::new(
            base.clone(),
            p,
            Duration::ZERO,
            cursor == cursor::Cursor::Spotlight,
            background,
        );
        for i in [0, 8, 43, 72, 80] {
            let surface = p.surface(&tiles, i);
            let mut full = base.clone();
            if cursor == cursor::Cursor::Halo {
                cursor::illuminate(&mut full, surface, tiles[i].channel);
            }
            cursor.draw(&mut full, surface, 0., background);
            let result = picture.draw(p, &tiles, Some(i), options, background);
            assert!(result == p.image(&full), "{cursor:?} at {i}");
        }
        options.cursor = cursor.next();
        if options.cursor == cursor::Cursor::default() {
            break;
        }
    }
}

#[test]
fn paused_loss_skips_motion_and_replay_rebuilds_the_same_craters_without_touching_flags() {
    let mut game = Game::new(Difficulty::Beginner, 42);
    game.toggle_flag(0);
    game.reveal(1, Duration::ZERO);
    game.reveal(56, Duration::from_secs(1));
    assert_eq!(game.phase(), Phase::Lost);
    let cells = game.cells().to_vec();
    let mut island = Island::default();
    island.options.paused = true;
    let start = Instant::now();
    island.advance(&game, start, true);
    let settled = island.blast.as_ref().unwrap().depth().to_vec();
    assert_eq!(settled[56], 2);
    assert_eq!(settled[66], 2);
    assert!(island.deadline().is_none());
    let final_image = frame(&game, &mut island, 56);
    assert!(island.control("replay", game.phase()));
    island.advance(&game, start, true);
    assert_eq!(island.blast.as_ref().unwrap().depth()[66], 1);
    assert!(frame(&game, &mut island, 56) != final_image);
    for tick in 1..=52 {
        island.advance(&game, start + Duration::from_millis(tick * 40), true);
    }
    let blast = island.blast.as_ref().unwrap();
    assert_eq!(blast.depth(), settled);
    assert!(!blast.active(island.elapsed));
    assert_eq!(cells, game.cells());
    assert_eq!(
        game.elapsed(Duration::from_secs(60)),
        Duration::from_secs(1)
    );
    assert_eq!(game.flags(), 1);
}

#[test]
fn every_replay_rewinds_the_chain_while_the_island_clock_keeps_running() {
    let mut game = Game::new(Difficulty::Beginner, 42);
    game.reveal(1, Duration::ZERO);
    game.reveal(56, Duration::from_secs(1));
    let mut island = Island::default();
    let mut now = Instant::now();
    let mut frames = |island: &mut Island, count: usize| {
        for _ in 0..count {
            island.advance(&game, now, true);
            now += Duration::from_millis(40);
        }
    };
    let second_mine_depth = |island: &Island| island.blast.as_ref().unwrap().depth()[66];
    frames(&mut island, 11);
    for _ in 0..3 {
        assert_eq!(second_mine_depth(&island), 2);
        assert!(island.control("replay", game.phase()));
        frames(&mut island, 1);
        assert_eq!(second_mine_depth(&island), 1);
        frames(&mut island, 10);
    }

    let before = island.elapsed;
    for _ in 0..40 {
        assert!(island.control("replay", game.phase()));
        frames(&mut island, 1);
        assert_eq!(second_mine_depth(&island), 1);
    }
    assert_eq!(island.elapsed - before, Duration::from_millis(1600));
    frames(&mut island, 8);
    assert_eq!(second_mine_depth(&island), 1);
    frames(&mut island, 1);
    assert_eq!(second_mine_depth(&island), 2);
    frames(&mut island, 35);
    assert!(!island.blast.as_ref().unwrap().active(island.elapsed));
}

#[test]
fn hills_are_seeded_and_revealing_a_tile_only_cuts_its_surface() {
    let mut game = Game::new(Difficulty::Beginner, 42);
    let elevation = |game: &Game| {
        Island::default()
            .tiles(game)
            .iter()
            .map(|tile| tile.elevation)
            .collect::<Vec<_>>()
    };
    let hills = elevation(&game);
    assert_eq!(hills, elevation(&game));
    assert_ne!(hills, elevation(&Game::new(Difficulty::Beginner, 43)));
    assert!(hills.iter().max().unwrap() - hills.iter().min().unwrap() >= 5);
    let mut island = Island::default();
    let covered = island.tiles(&game);
    game.reveal(40, Duration::ZERO);
    let revealed = island.tiles(&game);
    assert_eq!(hills, elevation(&game));
    for (before, after) in covered.iter().zip(&revealed) {
        if matches!(after.face, Face::Open(_)) && !before.channel {
            assert!(after.level() < before.level());
        } else {
            assert_eq!(after.level(), before.level());
        }
    }
    for difficulty in Difficulty::ALL {
        for seed in 0..32 {
            let game = Game::new(difficulty, seed);
            let field = elevation(&game);
            assert!(field.windows(2).any(|w| w[0] != w[1]));
            for (&a, &b) in field.iter().zip(field.iter().skip(game.width())) {
                assert!(b <= a + 2 && a <= b + 5);
            }
        }
    }
}

#[test]
fn a_terrace_meets_the_next_tiles_recessed_rim_without_exposing_the_background() {
    let mut game = Game::new(Difficulty::Beginner, 42);
    let mut island = Island::default();
    game.toggle_flag(0);
    game.reveal(1, Duration::ZERO);
    for cell in [1, 56] {
        if cell == 56 {
            game.reveal(cell, Duration::from_secs(1));
            island.options.paused = true;
            island.advance(&game, Instant::now(), true);
        }
        frame(&game, &mut island, cell);
        let state = &island.renderer.frame.as_ref().unwrap().state;
        let p = state.projection;
        let ground = Ground::build(
            p,
            state.background,
            island.land.as_ref().unwrap(),
            &state.tiles,
            game.width(),
            None,
        )
        .unwrap();
        let canvas = ground.scene.clone().into_canvas();
        let width = p.size[0] as usize;
        for col in 0..game.width() {
            let [left, top, right, _] = p.surface(&ground.tiles, col);
            let bottom = p.surface(&ground.tiles, col + game.cells().len() - game.width())[3];
            for row in top.ceil() as usize + 1..bottom.floor() as usize - 1 {
                let start = row * width + left.ceil() as usize;
                let end = row * width + right.floor() as usize;
                assert!(
                    !canvas.pixels()[start..end].contains(&ground.background),
                    "gap at {col} y={row}"
                );
            }
        }
    }
}

#[test]
fn forests_grow_in_stands_and_leave_open_meadows_on_variable_terraces() {
    let mut trees = 0;
    let mut adjacent = 0;
    let mut steep = 0;
    for seed in 0..32 {
        let game = Game::new(Difficulty::Beginner, seed);
        let land = Landscape::new(&game);
        let mut low = 255;
        let mut high = 0;
        let mut count = 0;
        for i in 0..81 {
            let z = land.elevation(i);
            low = low.min(z);
            high = high.max(z);
            if i < 72 && z >= land.elevation(i + 9) + 4 {
                steep += 1;
            }
            let (x, y) = (i % 9, i / 9);
            if land.has_tree(x, y) {
                count += 1;
                if (x > 0 && land.has_tree(x - 1, y))
                    || (x < 8 && land.has_tree(x + 1, y))
                    || (y > 0 && land.has_tree(x, y - 1))
                    || (y < 8 && land.has_tree(x, y + 1))
                {
                    adjacent += 1;
                }
            }
        }
        trees += count;
        assert!((5..=20).contains(&count));
        assert!(high - low >= 6, "too flat on seed {seed}");
    }
    assert!(adjacent * 4 > trees * 3);
    assert!(steep >= 32);
}

#[test]
fn a_wrong_flag_breaks_only_after_loss_and_survives_a_crater() {
    let mut game = Game::new(Difficulty::Beginner, 42);
    game.toggle_flag(0);
    game.reveal(1, Duration::ZERO);
    let mut island = Island::default();
    assert_eq!(island.tiles(&game)[0].face, Face::Flag);
    game.reveal(56, Duration::from_secs(1));
    let mut tiles = island.tiles(&game);
    assert_eq!(tiles[0].face, Face::WrongFlag);
    let p = projection(&game, 0, Rect::new(0, 0, 54, 24));
    for depth in [0, 1] {
        tiles[0].depth = depth;
        let mut scene = Scene::new(
            Canvas::new(p.size[0], p.size[1], [0; 3]).unwrap(),
            p.camera(),
        )
        .unwrap();
        tiles::terrain(&mut scene, island.land.as_ref().unwrap(), &tiles, 9, |_| {
            true
        });
        let canvas = scene.into_canvas();
        let [l, top, r, bottom] = p.surface(&tiles, 0);
        let mut red = 0;
        let mut gold = 0;
        for y in top as i32..bottom as i32 {
            for x in l as i32..r as i32 {
                let [r, g, b] = canvas.pixel(x, y).unwrap();
                if r > 177 && g < 81 && b < 100 {
                    red += 1;
                }
                if r > 241 && g > 152 && b < 111 {
                    gold += 1;
                }
            }
        }
        assert!(red > 55 && gold > 12, "missing torn flag at depth {depth}");
    }
}

#[test]
fn cursor_previews_share_a_board_and_only_tracer_needs_a_clock() {
    let game = Game::new(Difficulty::Beginner, 42);
    let mut island = Island::default();
    let mut seen = Vec::new();
    let initial = frame(&game, &mut island, 40);
    let terrain = island.renderer.tiles().unwrap().as_ptr();
    for name in ["Amber", "Compass", "Spotlight", "Glove", "Tracer"] {
        assert!(island.control("cursor", game.phase()));
        let cursor = island.options.cursor;
        assert_eq!(cursor.label(), name);
        let current = frame(&game, &mut island, 40);
        assert!(current != initial && !seen.contains(&current));
        seen.push(current);
        assert_eq!(terrain, island.renderer.tiles().unwrap().as_ptr());
        let overlay = |t| {
            let mut canvas = Canvas::new(72, 64, [104, 126, 51]).unwrap();
            cursor.draw(&mut canvas, [0., 0., 72., 64.], t, [0; 3]);
            canvas.into_image()
        };
        assert_eq!(overlay(0.) != overlay(0.3), name == "Tracer");
    }
    assert!(island.control("cursor", game.phase()));
    assert!(initial == frame(&game, &mut island, 40));
}

#[test]
fn cell_edits_match_the_full_scene_for_flags_rivers_and_floods() {
    for (difficulty, seed) in [
        (Difficulty::Beginner, 42),
        (Difficulty::Expert, 6),
        (Difficulty::Beginner, 9),
    ] {
        let mut game = Game::new(difficulty, seed);
        let mut island = Island::default();
        let p = projection(&game, 0, Rect::new(0, 0, 120, 43));
        let mut tiles = island.tiles(&game);
        let land = island.land.clone().unwrap();
        let background = [30, 30, 46];
        let t = Duration::from_millis(875);
        let width = game.width();
        let render = |tiles: &[Tile]| {
            Ground::build(p, background, &land, tiles, width, None)
                .unwrap()
                .paint(t, false, false, None)
        };
        let mut picture = render(&tiles);
        let n = tiles.len();
        let river = tiles.iter().position(|tile| tile.channel).unwrap_or(1);
        for (step, index) in [0, 0, n - 1, n - 1, river, river, n / 2 + 2, n / 2 + 2, 0]
            .into_iter()
            .enumerate()
        {
            if step == 8 {
                game.reveal(index, t);
            } else {
                game.toggle_flag(index);
            }
            let next = island.tiles(&game);
            let area = picture.damage(p, &tiles, &next).unwrap();
            let patch = Ground::build(p, background, &land, &next, game.width(), Some(area))
                .unwrap()
                .canvas(t, false, None);
            picture.apply(p, area, patch, background, t);
            let check = render(&next);
            let got = picture.draw(p, &next, None, island.options, background);
            let expected = check.draw(p, &next, None, island.options, background);
            assert!(
                got == expected,
                "seed {seed}, edit {step} at {index} region {area:?}"
            );
            tiles = next;
        }
    }
}

#[test]
fn a_local_effect_finishes_even_while_the_backdrop_is_in_flight() {
    let game = Game::new(Difficulty::Expert, 42);
    let p = projection(&game, 0, Rect::new(0, 0, 120, 43));
    let [w, h] = p.size;
    let background = [30, 30, 46];
    let layer = |color, time| {
        picture::Picture::new(
            Canvas::new(w, h, color).unwrap(),
            p,
            time,
            false,
            background,
        )
    };
    let mut picture = layer(background, Duration::ZERO);
    picture.replace(layer([3, 22, 55], Duration::from_millis(125)));
    assert!(!picture.step(true));
    assert_eq!(picture.completed_time(), None);

    let area = picture.covering(p, Rect::new(10, 10, 1, 1)).unwrap();
    let patch = Canvas::new(area.width.into(), area.height.into(), [255, 190, 80]).unwrap();
    let stamp = Duration::from_millis(142);
    picture.apply(p, area, patch, background, stamp);
    assert!(picture.transferring());
    assert_eq!(picture.completed_time(), Some(stamp));
    assert!(!picture.step(true));
    assert_eq!(picture.completed_time(), Some(stamp));
    picture.replace(layer([3, 22, 60], Duration::from_millis(250)));
    assert_eq!(picture.completed_time(), None);
}

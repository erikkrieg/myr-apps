use super::*;
use myrsweeper::Difficulty;

fn frame(game: &Game, island: &mut Island, cursor: usize) -> Image {
    let projection = Projection::fit(game, Rect::new(0, 0, 54, 20), 2., cursor, None).unwrap();
    island
        .render_image(game, projection, Some(cursor), [30, 30, 46])
        .unwrap()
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
    assert!(first != frame(&game, &mut a, 0));
    assert_eq!(game.phase(), Phase::Ready);
    assert_eq!(game.revealed(), 0);
    let frozen = frame(&game, &mut a, 0);
    a.options.paused = true;
    a.advance(&game, Instant::now(), true);
    assert!(frozen == frame(&game, &mut a, 0));
    assert_eq!(a.deadline, None);
}

#[test]
fn cursor_only_paints_four_corners_and_moving_it_does_not_rebuild_terrain() {
    let mut game = Game::new(Difficulty::Beginner, 55);
    game.reveal(40, Duration::ZERO);
    let mut island = Island::default();
    let first = frame(&game, &mut island, 40);
    let ground = island.ground.as_ref().unwrap();
    let p = ground.projection;
    let base = ground.tiles.as_ptr();
    let mut overlay = Canvas::new(p.size[0], p.size[1], [0; 3]).unwrap();
    tiles::cursor(&mut overlay, p, 40, 9);
    let [cx, cy, _] = p.camera().project([4.5, 4.5, 0.]);
    let mut corners = [0; 4];
    for (i, color) in overlay.pixels_mut().iter().enumerate() {
        if *color == [0; 3] {
            continue;
        }
        let x = (i % p.size[0] as usize) as f32 + 0.5 - cx;
        let y = (i / p.size[0] as usize) as f32 + 0.5 - cy;
        assert!(x.abs() <= p.unit * 0.5 && y.abs() <= p.unit * 0.45);
        assert!(x.abs() > p.unit * 0.32 || y.abs() > p.unit * 0.30);
        corners[usize::from(x > 0.) + 2 * usize::from(y > 0.)] += 1;
    }
    assert!(corners.iter().all(|&n| n > 3));
    assert!(first != frame(&game, &mut island, 41));
    assert!(first == frame(&game, &mut island, 40));
    assert_eq!(base, island.ground.as_ref().unwrap().tiles.as_ptr());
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
    assert!(island.deadline.is_none());
    let final_image = frame(&game, &mut island, 56);
    island.replay();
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

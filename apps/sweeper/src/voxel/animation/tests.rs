use super::{worker::controlled, *};
use crate::voxel::{BoardImage, Ground, Island, tests::projection};
use myrsweeper::{Difficulty, Game};
use std::sync::mpsc::SyncSender;

fn draw(island: &mut Island, game: &Game) -> Option<BoardImage> {
    let tiles = island.tiles(game);
    let p = projection(game, 0, Rect::new(0, 0, 54, 24));
    island.render_image(game, p, tiles, None, [30, 30, 46])
}

fn finish(job: Job, results: &SyncSender<Output>, land: &Arc<Landscape>, game: &Game) {
    let state = job.state.clone();
    let paint = job.draw(&mut None, land, game.width());
    assert!(paint.is_some());
    results.try_send(Output { state, paint }).unwrap();
}

#[test]
fn cell_work_can_overtake_animation_and_replaced_jobs_cannot_undo_input() {
    let mut game = Game::new(Difficulty::Beginner, 42);
    let mut island = Island::default();
    let (edits, patches, changed) = controlled();
    let (scenery, layers, animated) = controlled();
    island.renderer.edits = edits;
    island.renderer.scenery = scenery;

    assert!(draw(&mut island, &game).is_none());
    let land = island.land.clone().unwrap();
    finish(layers.try_recv().unwrap(), &animated, &land, &game);
    let initial = draw(&mut island, &game).unwrap();
    island.elapsed = INTERVAL;
    island.last = Some(Instant::now());
    assert!(draw(&mut island, &game).unwrap() == initial);
    let delayed = layers.try_recv().unwrap();

    game.toggle_flag(0);
    island.cells_changed(&game);
    let first = patches.try_recv().expect("patch requested before drawing");
    assert!(draw(&mut island, &game).unwrap() == initial);
    assert!(first.region.is_some());
    game.toggle_flag(1);
    island.cells_changed(&game);
    game.toggle_flag(0);
    island.cells_changed(&game);
    assert!(patches.try_recv().is_err());
    assert!(!island.renderer.poll());

    finish(first, &changed, &land, &game);
    assert!(island.renderer.poll());
    assert!(draw(&mut island, &game).unwrap() == initial);
    assert!(!island.cells_ready());
    let newest = patches.try_recv().unwrap();
    assert!(newest.state.tiles.as_ref() == island.tiles(&game));
    finish(newest, &changed, &land, &game);
    let current = draw(&mut island, &game).unwrap();
    assert!(initial != current && island.cells_ready());

    finish(delayed, &animated, &land, &game);
    island.last = None;
    assert!(draw(&mut island, &game).unwrap() == current);
    assert!(island.cells_ready() && island.deadline.is_none());
    assert!(game.cells()[1].flagged && game.flags() == 1);
}

#[test]
fn disconnected_worker_leaves_text_available_without_a_poll_loop() {
    let game = Game::new(Difficulty::Beginner, 42);
    let mut island = Island::default();
    let (scenery, _jobs, done) = controlled();
    island.renderer.scenery = scenery;
    assert!(draw(&mut island, &game).is_none());
    drop(done);
    assert!(island.renderer.poll());
    assert!(draw(&mut island, &game).is_none());
    assert!(island.deadline.is_none());
    assert!(island.renderer.tiles().is_some());
    assert!(!island.renderer.scenery.busy());

    island.renderer.reset();
    assert!(draw(&mut island, &game).is_none());
    assert!(island.deadline.is_some(), "a reset starts a fresh worker");
}

#[test]
fn repeat_replay_does_not_discard_a_pending_first_frame() {
    let mut game = Game::new(Difficulty::Beginner, 42);
    game.reveal(0, Duration::ZERO);
    game.reveal(23, Duration::from_secs(1));
    let (scenery, layers, animated) = controlled();
    let mut island = Island::default();
    island.renderer.scenery = scenery;
    let now = Instant::now();
    island.advance(&game, now, true);
    assert!(island.control("replay", game.phase()));
    island.advance(&game, now, true);
    assert!(draw(&mut island, &game).is_none());
    let first = layers.try_recv().unwrap();
    for step in 1..=6 {
        assert!(island.control("replay", game.phase()));
        island.advance(&game, now + Duration::from_millis(20 * step), true);
        assert!(draw(&mut island, &game).is_none());
    }
    finish(first, &animated, island.land.as_ref().unwrap(), &game);
    assert!(island.renderer.poll());
    assert!(draw(&mut island, &game).is_some());
    assert!(island.cells_ready());
}

#[test]
fn expert_blast_patches_match_full_frames_across_waves_and_cleanup() {
    let mut game = Game::new(Difficulty::Expert, 42);
    game.reveal(0, Duration::ZERO);
    game.reveal(421, Duration::from_secs(1));
    assert_eq!(game.blast_waves().len(), 7);
    let p = projection(&game, 421, Rect::new(0, 0, 98, 36));
    let land = Arc::new(Landscape::new(&game));
    let background = [30, 30, 46];
    // Hold the wind and water at the same instant for a pixel comparison.
    let clock = Duration::from_secs(4);
    let snapshot = |age| {
        let mut blast = Blast::new(&game, Some(clock - Duration::from_millis(age)));
        blast.advance(clock);
        let mut island = Island {
            land: Some(land.clone()),
            blast: Some(blast.clone()),
            ..Island::default()
        };
        let state = Arc::new(Snapshot {
            projection: p,
            background,
            tiles: island.tiles(&game).into(),
            dots: false,
            dimmed: false,
        });
        let picture = Ground::build(p, background, &land, &state.tiles, game.width(), None)
            .unwrap()
            .paint(clock, false, false, Some(&blast));
        (Frame { state, picture }, blast)
    };
    let (edits, patches, changed) = controlled();
    let (scenery, layers, _hold_scenery) = controlled();
    let first = snapshot(0).0;
    let mut renderer = Renderer {
        wanted: Some(first.state.clone()),
        frame: Some(first),
        edits,
        scenery,
        ..Renderer::default()
    };
    let mut previous = 0;
    for age in [17, 170, 380, 1100, 2050, 2930, 3500] {
        let (expected, effect) = snapshot(age);
        renderer.frame.as_mut().unwrap().picture.elapsed =
            clock - Duration::from_millis(age - previous);
        let state = &expected.state;
        renderer.request(Snapshot {
            tiles: state.tiles.clone(),
            ..**state
        });
        renderer.advance(&land, game.width(), clock, Some(&effect), None, true);
        let job = patches
            .try_recv()
            .expect("blast scheduled on the cell worker");
        let area = job.region.expect("local update");
        assert!(u32::from(area.width) * u32::from(area.height) < p.size[0] * p.size[1] / 2);
        if previous == 0 {
            // Hold this job through the last wave. The blast must never queue behind it.
            let backdrop = layers.try_recv().expect("separate scenery update");
            assert!(backdrop.region.is_none() && backdrop.blast.is_none());
        }
        finish(job, &changed, &land, &game);
        assert!(renderer.poll());
        renderer.advance(&land, game.width(), clock, Some(&effect), None, true);
        let shown = renderer.frame.as_ref().unwrap();
        let options = Default::default();
        let actual = shown
            .picture
            .draw(p, &state.tiles, None, options, background);
        let reference = expected
            .picture
            .draw(p, &state.tiles, None, options, background);
        assert!(
            actual == reference,
            "frame differs at {age} ms, patch {area:?}"
        );
        previous = age;
    }
}

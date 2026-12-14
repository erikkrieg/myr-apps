use super::*;

fn dense_batch(count: usize) -> (Store, Vec<u64>) {
    let mut store = Store::demo();
    let examples = store.tasks;
    store.tasks = (0..count)
        .map(|i| {
            let mut task = examples[i % examples.len()].clone();
            task.id = 7 + 3 * i as u64;
            task
        })
        .collect();
    let targets = store
        .tasks
        .iter()
        .enumerate()
        .rev()
        .filter(|(i, _)| !i.is_multiple_of(5))
        .map(|(_, task)| task.id)
        .collect();
    (store, targets)
}

#[test]
fn dense_batch_preserves_storage_order_and_all_untouched_values() {
    let patch = Patch::from([("status".into(), "done".into())]);
    for count in [100, 1_000, 5_000] {
        let (mut store, targets) = dense_batch(count);
        let mut expected = store.tasks.clone();
        for group in expected.chunks_mut(5) {
            for task in &mut group[1..] {
                task.status = "done".into();
            }
        }
        let captured = store.tasks_for_edit(&targets);
        let ids: Vec<_> = captured.iter().map(|task| task.id).collect();
        assert_eq!(ids, targets);
        assert_eq!(store.save(&targets, &patch).unwrap(), targets);
        assert_eq!(store.tasks, expected);
    }
}

#[test]
fn batch_keeps_duplicate_targets_and_resolves_ids_after_reordering() {
    let mut store = Store::demo();
    let targets: Vec<_> = store
        .tasks_for_edit(&[6, 99, 1, 6, 3])
        .iter()
        .map(|task| task.id)
        .collect();
    assert_eq!(targets, [6, 1, 6, 3]);
    store.tasks.reverse();
    let mut expected = store.tasks.clone();
    for task in &mut expected {
        if matches!(task.id, 1 | 3 | 6) {
            task.project.clear();
        }
    }
    let patch = Patch::from([("project".into(), String::new())]);
    assert_eq!(store.save(&targets, &patch).unwrap(), targets);
    assert_eq!(store.tasks, expected);
}

#[test]
fn batch_reports_first_error_without_committing_partial_changes() {
    let mut store = Store::demo();
    let before = store.tasks.clone();
    let missing = "A selected task no longer exists";
    for (ids, status, error) in [
        ([6, 6, 99], "done", missing),
        ([99, 6, 1], "invalid", missing),
        ([6, 99, 1], "invalid", "Choose todo, doing or done"),
    ] {
        let patch = Patch::from([("status".into(), status.into())]);
        assert_eq!(store.save(&ids, &patch).unwrap_err(), error);
        assert_eq!(store.tasks, before);
    }
    store.tasks[5].id = 1;
    let before = store.tasks.clone();
    let patch = Patch::from([("status".into(), "done".into())]);
    assert_eq!(
        store.save(&[1, 2], &patch).unwrap_err(),
        "Task IDs must be unique and nonzero"
    );
    assert_eq!(store.tasks, before);
}

#[test]
#[ignore = "manual release timings for dense in-memory edits"]
fn dense_batch_release_timings() {
    use std::{hint::black_box, time::Instant};

    fn timed<T>(run: impl FnOnce() -> T) -> (T, u128) {
        let start = Instant::now();
        let result = black_box(run());
        (result, start.elapsed().as_nanos())
    }

    let patch = Patch::from([("status".into(), "done".into())]);
    for count in [100, 1_000, 5_000] {
        let mut samples = [[0; 5]; 4];
        for pass in 0..=5 {
            let (mut baseline, targets) = dense_batch(count);
            let (mut store, _) = dense_batch(count);
            let (original, scan) = timed(|| {
                targets
                    .iter()
                    .filter_map(|id| baseline.tasks.iter().find(|task| task.id == *id).cloned())
                    .collect::<Vec<_>>()
            });
            let (selected, capture) = timed(|| store.tasks_for_edit(&targets));
            assert!(selected.into_iter().eq(&original));

            // Match the former in-memory save, including staging and document validation.
            let (expected, linear_save) = timed(|| {
                let mut tasks = baseline.tasks.clone();
                for id in &targets {
                    let task = tasks.iter_mut().find(|task| task.id == *id).unwrap();
                    task.apply(&patch).unwrap();
                }
                let ids = targets.clone();
                let document = Document { version: 1, tasks };
                document.validate().unwrap();
                baseline.tasks = document.tasks;
                ids
            });
            let (actual, save) = timed(|| store.save(&targets, &patch).unwrap());
            assert_eq!(actual, expected);
            assert_eq!(store.tasks, baseline.tasks);
            if pass > 0 {
                let times = [scan, capture, linear_save, save];
                for (phase, time) in samples.iter_mut().zip(times) {
                    phase[pass - 1] = time;
                }
            }
        }
        let [scan, capture, linear_save, save] = samples.map(|mut phase| {
            phase.sort_unstable();
            phase[2]
        });
        eprintln!(
            "tasks={count} targets={} median_ns (linear/indexed) \
             capture={scan}/{capture} save={linear_save}/{save}",
            count * 4 / 5
        );
    }
}

use super::*;
use myr::{
    crossterm::event::KeyCode,
    ratatui::{Terminal, backend::TestBackend},
    table::Sort,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    fs as disk,
    hint::black_box,
    time::Duration,
};

fn publish(view: &mut DirectoryView, update: DirectoryUpdate) {
    let request = view.listing.begin();
    assert!(view.complete(request, Ok(update)));
}

#[test]
fn refresh_reuses_unchanged_rows_and_keeps_filter_sort_cursor_and_marks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let selected: FileId = root.join("item one").into();
    let marked: FileId = root.join("other").into();
    disk::write(&selected, "one").unwrap();
    disk::write(&marked, "hidden by filter").unwrap();
    disk::write(root.join(".dot"), "").unwrap();
    let entries = fs::list(root).unwrap();
    let now = entries.iter().filter_map(|e| e.modified).max().unwrap();
    let mut view = DirectoryView::default();
    publish(&mut view, DirectoryUpdate::prepare(entries, now, None));
    let sort = Sort {
        column: 2,
        direction: Direction::Descending,
    };
    view.files.session.set_sort(sort).unwrap();
    let rows = &mut view.files.session.picker.rows;
    rows.mark(marked.clone());
    assert!(rows.select(&selected));
    view.files.session.begin_filter();
    view.files
        .event(Event::Paste("item".into()), Instant::now());
    let snapshot = view.listing.value().unwrap().clone();
    let same = DirectoryUpdate::prepare(fs::list(root).unwrap(), now, Some(snapshot.clone()));
    assert!(same.table.is_none());
    publish(&mut view, same);
    assert!(Arc::ptr_eq(view.listing.value().unwrap(), &snapshot));
    let aged = DirectoryUpdate::prepare(
        fs::list(root).unwrap(),
        now + Duration::from_secs(60),
        Some(snapshot.clone()),
    );
    assert!(aged.table.is_some());
    let stale = view.listing.begin();
    disk::write(root.join("item two"), "new and larger").unwrap();
    let update = DirectoryUpdate::read(root, Some(snapshot)).unwrap();
    publish(&mut view, update);
    assert!(!view.complete(stale, Ok(aged)));
    view.toggle_hidden();
    assert_eq!(view.files.session.sort, Some(sort));
    assert!(view.files.session.filter.is_some());
    assert_eq!(view.files.session.picker.query.value(), "item");
    let rows = &view.files.session.picker.rows;
    assert_eq!(rows.ids().len(), 2);
    assert_eq!(rows.ids()[0].file_name().unwrap(), "item two");
    assert_eq!(rows.hidden_marks(), 1);
    assert_eq!(view.selected().unwrap().path, selected);
    view.files.session.cancel_filter();
    let rows = &view.files.session.picker.rows;
    assert_eq!(rows.ids().len(), 4);
    assert!(rows.marked().contains(&marked));
    assert_eq!(view.selected().unwrap().path, selected);
}

struct CountingSystem;

#[global_allocator]
static ALLOCATOR: CountingSystem = CountingSystem;
thread_local! {
    static CALLS: Cell<u64> = const { Cell::new(0) };
}

fn count_call() {
    let _ = CALLS.try_with(|calls| calls.set(calls.get().wrapping_add(1)));
}

// The counter has no destructor or heap storage. Forward all pointers and layouts unchanged.
unsafe impl GlobalAlloc for CountingSystem {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_call();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count_call();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count_call();
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn measure<T>(count: usize, phase: &str, run: impl FnOnce() -> T) -> T {
    let before = CALLS.get();
    let start = Instant::now();
    let result = black_box(run());
    let elapsed = start.elapsed();
    let calls = CALLS.get().wrapping_sub(before);
    eprintln!("{count:>5} {phase:<26} {elapsed:>12.3?} {calls:>10} alloc/realloc");
    result
}

#[test]
#[ignore = "creates at most 50,000 disposable files, run explicitly in release mode"]
fn directory_refresh_costs() {
    for count in [1_000, 10_000, 50_000] {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..count {
            let file = dir.path().join(format!("item-{index:05}.txt"));
            let size = if index < 2 { index } else { 2 + index % 23 };
            disk::write(file, &[0; 25][..size]).unwrap();
        }
        let entries = measure(count, "enumerate + index", || fs::list(dir.path()).unwrap());
        assert_eq!(entries.len(), count);
        let now = SystemTime::now();
        // Myr computes cells and ranks together. Probe the app's labels and keys separately.
        measure(count, "format labels", || {
            for entry in &entries {
                black_box((
                    name_label(entry),
                    entry.kind.label(),
                    size_label(entry),
                    age(entry.modified, now),
                ));
            }
        });
        measure(count, "sort keys (proxy)", || {
            let mut order = entries.iter().collect::<Vec<_>>();
            order.sort_by_cached_key(|e| name_key(e));
            order.sort_by_key(|e| e.kind);
            order.sort_by_key(|e| e.bytes);
            order.sort_by_key(|e| e.modified);
            black_box(order);
        });
        let update = measure(count, "table cells + ranks", || {
            DirectoryUpdate::prepare(entries, now, None)
        });
        let mut view = DirectoryView::default();
        measure(count, "publish + picker + sort", || {
            publish(&mut view, update)
        });
        measure(count, "ranked size sort", || {
            view.files.session.set_sort(Sort::ascending(2)).unwrap();
        });
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        let mut paint = |view: &mut DirectoryView| {
            terminal
                .draw(|frame| {
                    let area = frame.area();
                    view.files.render(
                        frame,
                        View {
                            area,
                            outer: area,
                            focused: true,
                            bordered: false,
                            theme: myr::theme::Theme::new(false),
                        },
                    );
                })
                .unwrap();
        };
        paint(&mut view);
        measure(count, "repaint", || paint(&mut view));
        measure(count, "down key to frame", || {
            view.files
                .event(Event::Key(KeyCode::Down.into()), Instant::now());
            paint(&mut view);
        });
        assert_eq!(view.files.session.picker.rows.cursor(), 1);
        view.files.session.picker.rows.toggle();
        view.files.session.begin_filter();
        measure(count, "filter + sort", || {
            view.files
                .event(Event::Paste("item-00001".into()), Instant::now());
        });
        assert_eq!(view.selected().unwrap().name, "item-00001.txt");
        disk::write(dir.path().join("item-00001.txt"), "changed").unwrap();
        let update = DirectoryUpdate::read(dir.path(), view.listing.value().cloned()).unwrap();
        measure(count, "filtered publish to frame", || {
            publish(&mut view, update);
            paint(&mut view);
        });
        assert_eq!(view.selected().unwrap().bytes, 7);
        assert_eq!(view.files.session.sort, Some(Sort::ascending(2)));
        assert!(view.files.session.filter.is_some());
        assert_eq!(view.files.session.picker.query.value(), "item-00001");
        let picker = &mut view.files.session.picker;
        assert!(picker.rows.is_marked(picker.rows.current().unwrap()));
        measure(count, "picker match only", || picker.refresh());
    }
}

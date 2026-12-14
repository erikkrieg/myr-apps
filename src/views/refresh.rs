use super::{Interface, Picker, Sample, network_items, network_table, speed};
use crate::{App, terminal};
use myr::{
    crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers},
    ratatui::{Terminal, backend::TestBackend},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hint::black_box,
    time::Instant,
};

struct CountingSystem;

#[global_allocator]
static ALLOCATOR: CountingSystem = CountingSystem;

thread_local! {
    static REQUESTS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: All pointers and layouts pass unchanged to System. The counter
// has constant TLS initialization, no destructor and no allocating operations.
unsafe impl GlobalAlloc for CountingSystem {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        REQUESTS.set(REQUESTS.get().wrapping_add(1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        REQUESTS.set(REQUESTS.get().wrapping_add(1));
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        REQUESTS.set(REQUESTS.get().wrapping_add(1));
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn measure<T>(stage: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let before = REQUESTS.get();
    let result = black_box(f());
    let calls = REQUESTS.get().wrapping_sub(before);
    let elapsed = start.elapsed();
    eprintln!("{stage}: {elapsed:?}, {calls} allocation requests");
    result
}

fn devices(count: usize, reverse: bool) -> Sample {
    Sample {
        elapsed: if reverse { 2.0 } else { 1.0 },
        network: (0..count)
            .map(|i| Interface {
                name: format!("if{i:05}"),
                down: Some((if reverse { i + 1 } else { count - i }) as f64),
                up: Some(1024.0),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
#[ignore = "synthetic release measurements, no machine-specific time limit"]
fn changing_device_snapshots() {
    for count in [1_000, 10_000, 50_000] {
        eprintln!("{count} interfaces");
        let sample = measure("enumerate", || devices(count, false));
        measure("format only", || {
            for item in &sample.network {
                black_box((item.name.clone(), speed(item.down), speed(item.up)));
            }
        });
        let table = measure("table with typed ranks", || network_table(&sample));
        let mut picker = measure("index", || Picker::new(network_items(&sample)).unwrap());
        measure("apply ranks", || {
            table.sort(&mut picker.rows, None).unwrap()
        });
        picker.query.set("if00000");
        measure("match", || picker.refresh());
        assert_eq!(picker.rows.ids(), &["if00000"]);
        drop((picker, table));

        let mut app = App::new(false, None, false).unwrap();
        let mut surface = Terminal::new(TestBackend::new(140, 42)).unwrap();
        let mut paint = |app: &mut App| {
            surface.draw(|frame| terminal::draw(app, frame)).unwrap();
        };
        let key = |app: &mut App, code| {
            terminal::dispatch(app, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
        };
        app.receive(Ok(sample));
        paint(&mut app);
        key(&mut app, KeyCode::Char('n'));
        key(&mut app, KeyCode::Char(' '));
        paint(&mut app);
        measure("motion to frame", || {
            key(&mut app, KeyCode::Char('j'));
            paint(&mut app);
        });
        let mut counters = devices(count, false);
        counters.network[0].received = 100;
        measure("counters only", || app.receive(Ok(counters)));
        let changed = devices(count, true);
        measure("changed rates", || app.receive(Ok(changed)));
        measure("paint", || paint(&mut app));
        assert_eq!(
            app.views.network.session.picker.rows.current().unwrap(),
            "if00001"
        );
        key(&mut app, KeyCode::Char('/'));
        measure("filter to frame", || {
            terminal::dispatch(&mut app, Event::Paste("if000".into()));
            paint(&mut app);
        });
        let mut next = devices(count, false);
        next.elapsed = 3.0;
        measure("refresh while filtering", || app.receive(Ok(next)));
        assert_eq!(app.views.network.session.picker.query.value(), "if000");
        key(&mut app, KeyCode::Esc);
        let rows = &app.views.network.session.picker.rows;
        assert_eq!(rows.ids().len(), count);
        assert_eq!(rows.current().unwrap(), "if00001");
        assert_eq!(rows.ids()[0], "if00000");
        assert!(rows.marked().contains("if00000"));
        assert_eq!(app.model.sample.elapsed, 3.0);
    }
}

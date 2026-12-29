use super::*;
use myr_paint::document::Document;
use std::{fs, io::Write, path::Path};

fn drawing(path: &Path, width: usize) {
    Document::capture(&Canvas::new(width, 2), &[[12, 34, 56]])
        .save(path, false)
        .unwrap();
}

fn start_read(app: &mut App) {
    let before = app.widgets.open.loader.reads();
    assert!(!app.poll_document());
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while app.widgets.open.loader.reads() == before {
        assert!(Instant::now() < deadline, "Document read did not start");
        std::thread::yield_now();
    }
}

#[test]
fn enter_promotes_a_dispatched_preview_without_a_second_read() {
    let mut app = app();
    fs::create_dir_all(&app.files.directory).unwrap();
    drawing(&app.files.directory.join("drawing.myrpaint"), 4);
    keys(&mut app, "o");
    draw(&mut app, 80, 20);
    start_read(&mut app);
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.active(), CANVAS);
    assert_eq!(app.canvas.width(), 4);
    assert_eq!(app.widgets.open.loader.reads(), 1);
}

#[test]
fn only_the_latest_preview_can_open_and_escape_cancels_reads() {
    let mut app = app();
    let dir = &app.files.directory;
    fs::create_dir_all(dir).unwrap();
    drawing(&dir.join("a.myrpaint"), 1);
    fs::write(dir.join("b.myrpaint"), b"invalid").unwrap();
    drawing(&dir.join("c.myrpaint"), 3);
    keys(&mut app, "o");
    draw(&mut app, 80, 20);
    start_read(&mut app);
    keys(&mut app, "jj");
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.canvas.width(), 3);
    assert_eq!(app.ink.custom, [[12, 34, 56]]);
    assert_eq!(app.widgets.open.loader.reads(), 2);
    assert_eq!(app.widgets.open.loader.dropped, 2);
    assert!(app.widgets.open.preview_error.is_none());

    keys(&mut app, "Plo");
    draw(&mut app, 80, 20);
    keys(&mut app, "k");
    key(&mut app, KeyCode::Enter);
    app.poll_document();
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.active(), CANVAS);
    assert!(!app.widgets.open.loader.loading());
    keys(&mut app, "o");
    finish_read(&mut app);
    assert_eq!(app.active(), OPEN_FILE);
    assert!(app.widgets.open.preview_error.is_none());
    assert_eq!(app.widgets.open.preview.as_ref().unwrap().width(), 3);
    assert_eq!(app.canvas.undo_count(), 1);
}

#[test]
fn cached_open_preserves_revision_and_rechecks_after_confirmation() {
    let mut app = app();
    let dir = app.files.directory.clone();
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("drawing.myrpaint");
    drawing(&path, 2);
    keys(&mut app, "o");
    finish_read(&mut app);
    draw(&mut app, 80, 20);
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.canvas.width(), 2);
    #[cfg(unix)]
    assert_eq!(app.widgets.open.loader.reads(), 1);

    keys(&mut app, "Pl");
    fs::write(&path, b"other writer").unwrap();
    app.start_save(false);
    assert_eq!(app.active(), OVERWRITE);
    key(&mut app, KeyCode::Esc);
    assert_eq!(fs::read(&path).unwrap(), b"other writer");
    fs::remove_file(&path).unwrap();
    drawing(&path, 3);
    keys(&mut app, "o");
    finish_read(&mut app);
    draw(&mut app, 80, 20);
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.active(), UNSAVED);
    fs::remove_file(&path).unwrap();
    draw(&mut app, 80, 20);
    keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.active(), OPEN_FILE);
    assert!(app.widgets.open.editor.error.is_some());
    assert_eq!(app.canvas.width(), 2);
    assert_eq!(app.canvas.pixels()[1], Some([238, 100, 100]));
    assert_eq!(app.canvas.undo_count(), 1);
}

#[test]
fn replaced_or_invalid_preview_is_never_installed_from_cache() {
    let mut app = app();
    let dir = app.files.directory.clone();
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("drawing.myrpaint");
    drawing(&path, 2);
    keys(&mut app, "Plo");
    finish_read(&mut app);
    assert_eq!(app.widgets.open.preview.as_ref().unwrap().width(), 2);
    let mut replacement = fs::read(&path).unwrap();
    replacement[0] = b'!';
    let other = dir.join("new");
    fs::write(&other, replacement).unwrap();
    fs::rename(other, &path).unwrap();
    draw(&mut app, 80, 20);
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.active(), OPEN_FILE);
    assert!(app.widgets.open.editor.error.is_some());
    assert!(app.widgets.open.preview.is_none());
    assert_eq!(app.canvas.painted(), 1);
    assert_eq!(app.canvas.undo_count(), 1);
    fs::remove_file(&path).unwrap();
    drawing(&path, 4);
    terminal::dispatch(
        &mut *app,
        Event::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
    );
    finish_read(&mut app);
    assert_eq!(app.widgets.open.preview.as_ref().unwrap().width(), 4);
    assert!(app.widgets.open.editor.error.is_none());
}

#[test]
#[ignore = "Measure with the isolated test executable and the platform's time utility"]
fn measure_preview_traversal() {
    let mut app = app();
    let dir = &app.files.directory;
    fs::create_dir_all(dir).unwrap();
    for (name, tail) in [("a.myrpaint", b' '), ("b.myrpaint", b'!')] {
        let path = dir.join(name);
        Document::capture(&Canvas::new(512, 512), &[])
            .save(&path, false)
            .unwrap();
        let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
        let mut remaining = 16 * 1024 * 1024 - file.metadata().unwrap().len() as usize - 1;
        let spaces = [b' '; 65536];
        while remaining > 0 {
            let n = remaining.min(spaces.len());
            file.write_all(&spaces[..n]).unwrap();
            remaining -= n;
        }
        file.write_all(&[tail]).unwrap();
    }
    keys(&mut app, "o");
    draw(&mut app, 80, 20);
    keys(&mut app, "j");
    finish_read(&mut app);
    assert!(app.widgets.open.preview_error.is_some());
    keys(&mut app, "k");
    start_read(&mut app);
    let previous_reads = app.widgets.open.loader.reads();
    for _ in 0..32 {
        keys(&mut app, "jk");
    }
    let latest = Instant::now();
    finish_read(&mut app);
    let latency = latest.elapsed();
    assert_eq!(app.widgets.open.preview.as_ref().unwrap().width(), 512);
    let preview_reads = app.widgets.open.loader.reads();
    assert_eq!(preview_reads - previous_reads, 1);
    key(&mut app, KeyCode::Enter);
    finish_read(&mut app);
    assert_eq!(app.canvas.width(), 512);
    let loader = &app.widgets.open.loader;
    eprintln!(
        "latest={latency:?} dropped={} reads_started={} reads_for_last_preview_and_open={}",
        loader.dropped,
        loader.reads(),
        loader.reads() - previous_reads
    );
    assert!(loader.dropped >= 64);
    #[cfg(unix)]
    assert_eq!(loader.reads(), preview_reads);
}

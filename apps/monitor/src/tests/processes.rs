use super::*;

fn press(app: &mut App, c: char) {
    key(app, KeyCode::Char(c));
}

#[test]
fn activity_preview_follows_selection_across_layout_and_graph_modes() {
    let mut app = demo_app();
    render(&mut app, 120, 24);
    press(&mut app, 'P');
    let wide = render(&mut app, 120, 24);
    assert!(wide.contains("process activity") && wide.contains("PID 243"));
    press(&mut app, 'j');
    let selected = render(&mut app, 120, 24);
    assert!(selected.contains("PID 317") && selected.contains("Resident memory"));
    assert!(!render(&mut app, 119, 24).contains("process activity"));
    assert!(!render(&mut app, 120, 23).contains("process activity"));
    if app.ui.runtime.session().graphics().is_available() {
        for _ in 0..2 {
            let before = app.ui.runtime.session().graphics();
            press(&mut app, ':');
            terminal::dispatch(&mut app, Event::Paste("graphics".into()));
            key(&mut app, KeyCode::Enter);
            assert_ne!(app.ui.runtime.session().graphics(), before);
            assert_eq!(render(&mut app, 120, 24), selected);
        }
    }
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.controls().active(), PROCESSES);
    key(&mut app, KeyCode::Enter);
    let detail = render(&mut app, 120, 24);
    assert!(detail.contains("PID 317") && !detail.contains("process activity"));
    let changed = layout::parse("test.myr", "pane details { showHistory: false }").unwrap();
    app.apply_config(
        config::definition()
            .unwrap()
            .resolve(&changed.overrides)
            .unwrap(),
    )
    .unwrap();
    assert!(!render(&mut app, 120, 24).contains("peak"));
    key(&mut app, KeyCode::Esc);
    let preview = render(&mut app, 120, 24);
    assert!(preview.contains("PID 317") && !preview.contains("peak"));
}

#[test]
fn a_changing_cpu_rank_follows_the_process_until_it_exits() {
    let mut app = demo_app();
    render(&mut app, 80, 24);
    press(&mut app, 'P');
    let mut sample = metrics::synthetic(60, 60.0);
    sample.processes.get_mut("317:1").unwrap().cpu = Some(290.0);
    app.receive(Ok(sample.clone()));
    let rows = app.views.processes.rows();
    assert_eq!(rows.current().unwrap(), "243:1");
    assert_eq!(rows.cursor(), 1);
    sample.processes.remove("243:1");
    sample.elapsed += 1.0;
    app.receive(Ok(sample));
    assert_eq!(app.views.processes.rows().cursor(), 1);
}

#[test]
fn cpu_and_memory_open_ranked_processes_and_back_restores_the_origin() {
    let mut app = demo_app();
    for (hotkey, origin, metric, first) in
        [('c', CPU, "CPU", "243:1"), ('m', MEMORY, "Memory", "317:1")]
    {
        render(&mut app, 135, 40);
        press(&mut app, hotkey);
        key(&mut app, KeyCode::Enter);
        let list = render(&mut app, 135, 40);
        assert_eq!(app.controls().active(), PROCESSES);
        assert!(list.contains(&format!("Sort: {metric} ↓")));
        assert!(
            list.contains("Enter details") && list.contains("Esc back"),
            "{list}"
        );
        assert_eq!(app.views.processes.rows().current().unwrap(), first);
        key(&mut app, KeyCode::Enter);
        let detail = render(&mut app, 135, 40);
        assert!(detail.contains("Parent") && detail.contains("Resident memory"));
        assert!(
            detail.contains("Esc back") && detail.contains("100% per core"),
            "{detail}"
        );
        key(&mut app, KeyCode::Esc);
        assert_eq!(app.controls().active(), PROCESSES);
        assert_eq!(app.views.processes.rows().current().unwrap(), first);
        key(&mut app, KeyCode::Esc);
        assert_eq!(app.controls().active(), origin);
    }
}

#[test]
fn back_resolves_memory_in_the_current_layout() {
    for (start, end) in [(50, 160), (160, 50), (50, 50)] {
        let mut app = demo_app();
        render(&mut app, start, 40);
        press(&mut app, 'm');
        assert_eq!(app.ui.host.floating(), (start == 50).then_some(MEMORY));
        key(&mut app, KeyCode::Enter);
        render(&mut app, end, 40);
        assert_eq!(app.controls().active(), PROCESSES);
        key(&mut app, KeyCode::Esc);
        render(&mut app, end, 40);
        assert_eq!(app.controls().active(), MEMORY);
        assert_eq!(app.ui.host.floating(), (end == 50).then_some(MEMORY));
    }
}

#[test]
fn process_filters_sorts_and_marks_survive_samples_and_detail_visits() {
    let mut app = demo_app();
    render(&mut app, 90, 34);
    press(&mut app, 'P');
    press(&mut app, '/');
    terminal::dispatch(&mut app, Event::Paste("orchard".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.controls().active(), PROCESSES);
    assert!(render(&mut app, 90, 34).contains("2 of 8 processes"));
    press(&mut app, 's');
    assert!(app.views.processes.sort_is_open());
    key(&mut app, KeyCode::Esc);
    press(&mut app, ' ');
    assert!(!app.paused);
    let current = app.views.processes.rows().current().unwrap().clone();
    assert!(app.views.processes.rows().is_marked(&current));
    assert!(render(&mut app, 100, 34).contains("Esc clear marks"));
    key(&mut app, KeyCode::Enter);
    let mut sample = metrics::synthetic(60, 60.0);
    sample.processes.get_mut(&current).unwrap().cpu = Some(238.0);
    app.receive(Ok(sample));
    let frame = render(&mut app, 90, 34);
    assert!(frame.contains("238.0%") && frame.contains("300%"));
    key(&mut app, KeyCode::Esc);
    let list = &app.views.processes.session.picker;
    assert_eq!(list.query.value(), "orchard");
    assert!(list.rows.is_marked(&current));
    assert_eq!(list.rows.current(), Some(&current));
    key(&mut app, KeyCode::Esc);
    assert!(app.views.processes.rows().marked().is_empty());
    assert_eq!(app.controls().active(), PROCESSES);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.controls().active(), CPU);
    press(&mut app, ':');
    terminal::dispatch(&mut app, Event::Paste("processes".into()));
    key(&mut app, KeyCode::Enter);
    assert!(render(&mut app, 80, 26).contains("2 of 8 processes"));
}

#[test]
fn pid_reuse_does_not_retarget_an_open_detail_or_inherit_history() {
    let mut app = demo_app();
    render(&mut app, 80, 24);
    press(&mut app, 'P');
    press(&mut app, '/');
    terminal::dispatch(&mut app, Event::Paste("243".into()));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.views.processes.rows().ids(), &["243:1"]);
    key(&mut app, KeyCode::Enter);
    let mut sample = metrics::synthetic(61, 61.0);
    let mut replacement = sample.processes.remove("243:1").unwrap();
    replacement.name = "another-program".into();
    sample.processes.insert("243:61".into(), replacement);
    app.receive(Ok(sample));
    let detail = render(&mut app, 80, 24);
    assert!(detail.contains("no longer present") && !detail.contains("another-program"));
    assert!(!app.model.process_history.contains_key("243:1"));
    assert_eq!(app.model.process_history["243:61"].len(), 1);
    assert!(app.model.sample.processes["243:61"].cpu.is_none());
    key(&mut app, KeyCode::Esc);
    assert!(render(&mut app, 135, 36).contains("another-program"));
}

#[test]
fn device_details_keep_the_selected_device_even_when_it_disappears() {
    let mut app = demo_app();
    for (hotkey, pane, target, label) in [
        ('n', NETWORK, "en1", "Received"),
        ('d', DISKS, "/Volumes/archive", "Write"),
    ] {
        render(&mut app, 64, 22);
        press(&mut app, hotkey);
        press(&mut app, 'j');
        key(&mut app, KeyCode::Enter);
        let detail = render(&mut app, 64, 22);
        assert!(detail.contains(target) && detail.contains(label) && detail.contains("peak"));
        key(&mut app, KeyCode::Esc);
        assert_eq!(app.ui.host.floating(), Some(pane));
        assert_eq!(
            app.views.table(pane).unwrap().rows().current().unwrap(),
            target
        );
        key(&mut app, KeyCode::Enter);
        let mut sample = metrics::synthetic(61, 61.0);
        sample.network.retain(|n| n.name != target);
        sample.disks.retain(|d| d.mount != target);
        app.receive(Ok(sample));
        assert!(render(&mut app, 64, 22).contains("no longer"));
        assert!(!app.model.disk_history.contains_key(target));
        key(&mut app, KeyCode::Esc);
        key(&mut app, KeyCode::Esc);
    }
}

#[test]
fn compact_and_empty_views_stay_usable() {
    let mut app = demo_app();
    render(&mut app, 30, 12);
    press(&mut app, 'P');
    let list = render(&mut app, 30, 12);
    assert!(
        !list.contains("Widen pane") && list.contains("CPU"),
        "{list}"
    );
    key(&mut app, KeyCode::Enter);
    assert!(render(&mut app, 30, 12).contains("PID 243"));
    key(&mut app, KeyCode::Esc);
    app.receive(Ok(metrics::Sample::default()));
    key(&mut app, KeyCode::Enter);
    let empty = render(&mut app, 80, 24);
    assert!(empty.contains("No processes reported"));
    assert!(!empty.contains("Enter details"));
}

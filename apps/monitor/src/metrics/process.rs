use std::collections::BTreeMap;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Clone, Debug)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub status: String,
    pub seconds: u64,
    pub cpu: Option<f32>,
    pub resident: u64,
    pub read: u64,
    pub written: u64,
}

pub type Processes = BTreeMap<String, Process>;

pub(super) fn collect(system: &mut System) -> Processes {
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cpu()
            .with_memory()
            .with_disk_usage(),
    );
    system
        .processes()
        .values()
        .map(|process| {
            let pid = process.pid().as_u32();
            let io = process.disk_usage();
            let cpu = process.cpu_usage();
            let name = process
                .name()
                .to_string_lossy()
                .replace(char::is_control, "�");
            let reading = Process {
                pid,
                name: if name.is_empty() {
                    "Unknown".into()
                } else {
                    name
                },
                parent: process.parent().map(|id| id.as_u32()),
                status: process.status().to_string(),
                seconds: process.run_time(),
                cpu: cpu.is_finite().then_some(cpu.max(0.0)),
                resident: process.memory(),
                read: io.total_read_bytes,
                written: io.total_written_bytes,
            };
            (format!("{pid}:{}", process.start_time()), reading)
        })
        .collect()
}

pub(super) fn synthetic(step: usize) -> Processes {
    [
        (101, "orchard", 2, 48),
        (243, "pixel-forge", 112, 856),
        (317, "atlas-index", 38, 2380),
        (419, "field-notes", 14, 516),
        (511, "studio", 7, 1248),
        (768, "postbox", 1, 210),
        (889, "night-watch", 3, 36),
        (904, "orchard-helper", 1, 8),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (pid, name, load, mib))| {
        let phase = step as f32 / 5.0 + index as f32;
        let cpu = load as f32 * (1.0 + phase.sin() * 0.4);
        let seconds = 8400 - 946 * index as u64 + step as u64;
        let process = Process {
            pid,
            name: name.into(),
            parent: (pid != 101).then_some(101),
            status: if load > 5 { "Run" } else { "Sleep" }.into(),
            seconds,
            cpu: Some(cpu),
            resident: (mib as f32 * (1.0 + (phase / 2.0).cos() * 0.08) * 1048576.0) as u64,
            read: seconds * 32768 * load,
            written: seconds * 1024 * load,
        };
        (format!("{pid}:1"), process)
    })
    .collect()
}

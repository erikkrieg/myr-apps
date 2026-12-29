use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use sysinfo::{DiskRefreshKind, Disks, Networks, System};

mod process;
pub use process::Process;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Volume {
    pub mount: String,
    pub filesystem: String,
    pub total: u64,
    pub available: u64,
    pub read: Option<f64>,
    pub write: Option<f64>,
}
#[derive(Clone, Debug, Default)]
pub struct Interface {
    pub name: String,
    pub received: u64,
    pub transmitted: u64,
    pub down: Option<f64>,
    pub up: Option<f64>,
}
#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub elapsed: f64,
    pub cpu: Vec<f32>,
    pub cpu_ready: bool,
    pub memory_total: u64,
    pub memory_used: u64,
    pub memory_available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub uptime: u64,
    pub load: [f64; 3],
    pub disks: Vec<Volume>,
    pub network: Vec<Interface>,
    pub processes: process::Processes,
}
impl Sample {
    pub fn cpu_average(&self) -> f64 {
        self.cpu.iter().map(|v| *v as f64).sum::<f64>() / self.cpu.len().max(1) as f64
    }
}
pub type RateHistory = VecDeque<(f64, f64, f64)>;

pub struct ProcessPoint {
    pub elapsed: f64,
    pub cpu: Option<f32>,
    pub resident: u64,
}

#[derive(Default)]
pub struct Model {
    pub sample: Sample,
    pub cpu_history: VecDeque<(f64, f64)>,
    pub memory_history: VecDeque<(f64, f64)>,
    pub network_history: HashMap<String, RateHistory>,
    pub disk_history: HashMap<String, RateHistory>,
    pub process_history: HashMap<String, VecDeque<ProcessPoint>>,
    pub samples: usize,
}
impl Model {
    pub fn accept(&mut self, mut sample: Sample, history_seconds: f64) {
        let cutoff = sample.elapsed - history_seconds;
        if sample.cpu_ready {
            self.cpu_history
                .push_back((sample.elapsed, sample.cpu_average()));
        }
        self.memory_history.push_back((
            sample.elapsed,
            percent(sample.memory_used, sample.memory_total),
        ));
        while self.cpu_history.front().is_some_and(|p| p.0 < cutoff) {
            self.cpu_history.pop_front();
        }
        while self.memory_history.front().is_some_and(|p| p.0 < cutoff) {
            self.memory_history.pop_front();
        }
        record_rates(
            &mut self.network_history,
            sample.network.iter().map(|n| (&n.name, n.down, n.up)),
            sample.elapsed,
            cutoff,
        );
        record_rates(
            &mut self.disk_history,
            sample.disks.iter().map(|d| (&d.mount, d.read, d.write)),
            sample.elapsed,
            cutoff,
        );
        for (id, process) in &mut sample.processes {
            let history = history_for(&mut self.process_history, id);
            // CPU usage is a delta. A newly observed PID has no baseline.
            if history.is_empty() {
                process.cpu = None;
            }
            history.push_back(ProcessPoint {
                elapsed: sample.elapsed,
                cpu: process.cpu,
                resident: process.resident,
            });
            while history.front().is_some_and(|p| p.elapsed < cutoff) {
                history.pop_front();
            }
        }
        if self.process_history.len() != sample.processes.len() {
            self.process_history
                .retain(|id, _| sample.processes.contains_key(id));
        }
        self.sample = sample;
        self.samples += 1;
    }
}

fn history_for<'a, T>(all: &'a mut HashMap<String, VecDeque<T>>, id: &str) -> &'a mut VecDeque<T> {
    if all.contains_key(id) {
        all.get_mut(id).unwrap()
    } else {
        all.entry(id.to_owned()).or_default()
    }
}

fn record_rates<'a>(
    histories: &mut HashMap<String, RateHistory>,
    devices: impl ExactSizeIterator<Item = (&'a String, Option<f64>, Option<f64>)> + Clone,
    elapsed: f64,
    cutoff: f64,
) {
    for (id, input, output) in devices.clone() {
        let history = history_for(histories, id);
        if let (Some(input), Some(output)) = (input, output) {
            history.push_back((elapsed, input, output));
        }
        while history.front().is_some_and(|p| p.0 < cutoff) {
            history.pop_front();
        }
    }
    if histories.len() != devices.len() {
        let present: BTreeSet<_> = devices.map(|(id, _, _)| id).collect();
        histories.retain(|id, _| present.contains(id));
    }
}

pub fn percent(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        (100.0 * used as f64 / total as f64).clamp(0.0, 100.0)
    }
}
pub fn rate(previous: Option<u64>, current: u64, seconds: f64) -> Option<f64> {
    let previous = previous?;
    (current >= previous && seconds > 0.0).then(|| (current - previous) as f64 / seconds)
}

struct Collector {
    system: System,
    disks: Disks,
    networks: Networks,
    counters: BTreeMap<String, (u64, u64)>,
    previous: Option<Instant>,
    started: Instant,
    warm: bool,
}
impl Collector {
    fn new() -> Self {
        let mut system = System::new();
        system.refresh_cpu_usage();
        Self {
            system,
            disks: Disks::new(),
            networks: Networks::new(),
            counters: BTreeMap::new(),
            previous: None,
            started: Instant::now(),
            warm: false,
        }
    }
    fn sample(&mut self) -> Sample {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.disks
            .refresh_specifics(true, DiskRefreshKind::everything());
        self.networks.refresh(true);
        let processes = process::collect(&mut self.system);
        let now = Instant::now();
        let seconds = self
            .previous
            .map(|v| now.duration_since(v).as_secs_f64())
            .unwrap_or(0.0);
        let mut counters = BTreeMap::new();
        let disks = self
            .disks
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                let mount = d.mount_point().to_string_lossy().into_owned();
                let key = format!("disk:{mount}");
                let usage = d.usage();
                let old = self.counters.get(&key);
                counters.insert(key, (usage.total_read_bytes, usage.total_written_bytes));
                Volume {
                    mount,
                    filesystem: d.file_system().to_string_lossy().into_owned(),
                    total: d.total_space(),
                    available: d.available_space(),
                    read: rate(old.map(|v| v.0), usage.total_read_bytes, seconds),
                    write: rate(old.map(|v| v.1), usage.total_written_bytes, seconds),
                }
            })
            .collect();
        let network = self
            .networks
            .iter()
            .filter(|(name, _)| *name != "lo" && *name != "lo0")
            .map(|(name, data)| {
                let key = format!("net:{name}");
                let old = self.counters.get(&key);
                let received = data.total_received();
                let transmitted = data.total_transmitted();
                counters.insert(key, (received, transmitted));
                Interface {
                    name: name.clone(),
                    received,
                    transmitted,
                    down: rate(old.map(|v| v.0), received, seconds),
                    up: rate(old.map(|v| v.1), transmitted, seconds),
                }
            })
            .collect();
        let load = System::load_average();
        let sample = Sample {
            elapsed: now.duration_since(self.started).as_secs_f64(),
            cpu: self.system.cpus().iter().map(|c| c.cpu_usage()).collect(),
            cpu_ready: self.warm,
            memory_total: self.system.total_memory(),
            memory_used: self.system.used_memory(),
            memory_available: self.system.available_memory(),
            swap_total: self.system.total_swap(),
            swap_used: self.system.used_swap(),
            uptime: System::uptime(),
            load: [load.one, load.five, load.fifteen],
            disks,
            network,
            processes,
        };
        self.counters = counters;
        self.previous = Some(now);
        self.warm = true;
        sample
    }
}

pub enum Control {
    Pause(bool),
    Interval(Duration),
}
pub struct Sampler {
    control: Option<mpsc::Sender<Control>>,
    latest: Arc<Mutex<Option<Result<Sample, String>>>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Sampler {
    pub fn spawn(demo: bool, interval: Duration) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let latest = Arc::new(Mutex::new(None));
        let output = latest.clone();
        let ui = myr::terminal::WakeHandle::current();
        let publish = move |result| {
            *output.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
            ui.wake();
        };
        let handle = thread::Builder::new()
            .name("monitor-sampling".into())
            .spawn(move || {
                let run = myr::terminal::capture_background_unwind(|| {
                    let mut collector = (!demo).then(Collector::new);
                    let mut interval = interval;
                    let mut paused = false;
                    let mut step = if demo { 60usize } else { 0 };
                    let mut elapsed = if demo { 60.0 } else { 0.0 };
                    loop {
                        if !paused {
                            let sample = if let Some(c) = &mut collector {
                                c.sample()
                            } else {
                                synthetic(step, elapsed)
                            };
                            publish(Ok(sample));
                            step += 1;
                            elapsed += interval.as_secs_f64();
                        }
                        loop {
                            match rx.recv_timeout(interval) {
                                Ok(Control::Pause(value)) => {
                                    if paused
                                        && !value
                                        && let Some(c) = &mut collector
                                    {
                                        // Exclude paused time from throughput averages.
                                        c.sample();
                                    }
                                    paused = value;
                                }
                                Ok(Control::Interval(value)) => interval = value,
                                Err(mpsc::RecvTimeoutError::Timeout) => break,
                                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                            }
                        }
                    }
                });
                if run.result.is_err() {
                    publish(Err(format!(
                        "Metric sampler failed: {}",
                        run.panics.join("; ")
                    )));
                }
            })?;
        Ok(Self {
            control: Some(tx),
            latest,
            thread: Some(handle),
        })
    }
    pub fn take(&self) -> Option<Result<Sample, String>> {
        self.latest.lock().unwrap_or_else(|p| p.into_inner()).take()
    }
    pub fn send(&self, command: Control) {
        if let Some(sender) = &self.control {
            let _ = sender.send(command);
        }
    }
}
impl Drop for Sampler {
    fn drop(&mut self) {
        self.control.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn synthetic(step: usize, elapsed: f64) -> Sample {
    let wave = |phase: f64| ((step as f64 / 7.0 + phase).sin() + 1.0) / 2.0;
    let gib = 1024 * 1024 * 1024;
    Sample {
        elapsed,
        cpu: (0..12)
            .map(|i| (8.0 + wave(0.0) * 35.0 + wave(i as f64 / 2.0) * 42.0) as f32)
            .collect(),
        cpu_ready: true,
        memory_total: 32 * gib,
        memory_used: 18 * gib + (wave(0.0) * 2.0 * gib as f64) as u64,
        memory_available: 10 * gib,
        swap_total: 4 * gib,
        swap_used: gib / 4,
        uptime: 178_320 + step as u64,
        load: [3.25, 2.81, 2.44],
        processes: process::synthetic(step),
        disks: vec![
            Volume {
                mount: "/".into(),
                filesystem: "APFS".into(),
                total: 1024 * gib,
                available: 327 * gib,
                read: Some(4_200_000.0 + wave(1.0) * 7_000_000.0),
                write: Some(1_200_000.0),
            },
            Volume {
                mount: "/Volumes/archive".into(),
                filesystem: "exFAT".into(),
                total: 2048 * gib,
                available: 1490 * gib,
                read: Some(0.0),
                write: Some(0.0),
            },
            Volume {
                mount: "/Volumes/projects".into(),
                filesystem: "APFS".into(),
                total: 512 * gib,
                available: 143 * gib,
                read: Some(680_000.0),
                write: Some(240_000.0),
            },
        ],
        network: vec![
            Interface {
                name: "en0".into(),
                received: 12 * gib,
                transmitted: 2 * gib,
                down: Some(4_000_000.0 + wave(1.0) * 12_000_000.0),
                up: Some(600_000.0 + wave(2.0) * 1_000_000.0),
            },
            Interface {
                name: "en1".into(),
                received: 3 * gib,
                transmitted: gib,
                down: Some(80_000.0),
                up: Some(12_000.0),
            },
            Interface {
                name: "utun0".into(),
                received: gib / 4,
                transmitted: gib / 8,
                down: Some(0.0),
                up: Some(0.0),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate_uses_elapsed_time_and_resets_without_spikes() {
        assert_eq!(rate(Some(1000), 1600, 2.0), Some(300.0));
        assert_eq!(rate(None, 1_000_000, 1.0), None);
        assert_eq!(rate(Some(1600), 1000, 1.0), None);
        assert_eq!(rate(Some(1000), 1600, 0.0), None);
    }
    #[test]
    fn history_is_time_bounded_and_removes_disconnected_interfaces() {
        let mut model = Model::default();
        for i in 0..200 {
            model.accept(synthetic(i, i as f64), 60.0);
        }
        assert_eq!(model.cpu_history.len(), 61);
        assert_eq!(model.cpu_history.front().unwrap().0, 139.0);
        assert_eq!(model.process_history["243:1"].len(), 61);
        assert_eq!(model.disk_history["/"].front().unwrap().0, 139.0);
        let mut last = synthetic(201, 201.0);
        last.network.clear();
        last.disks.clear();
        last.processes.clear();
        model.accept(last, 60.0);
        assert!(model.network_history.is_empty());
        assert!(model.process_history.is_empty());
        assert!(model.disk_history.is_empty());
    }
}

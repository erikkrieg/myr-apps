use super::{
    DETAILS, MetricWidget, Page, Series, bytes, line, meter, percent,
    processes::{cpu_label, duration},
    speed, top,
};
use myr::{
    render::{Frame, Line},
    theme::Role,
    widget::View,
};

impl MetricWidget<'_> {
    pub(super) fn details(&mut self, frame: &mut Frame, mut view: View) {
        let theme = view.theme;
        let mut row = |text: String, role| {
            line(frame, top(&mut view.area, 1), theme.line(text, role));
        };
        match self.page {
            Page::Processes => {
                let selected = self.views.processes.session.picker.rows.current().cloned();
                if let Some(id) = selected {
                    self.process(frame, view, &id);
                } else {
                    row("No process selected".into(), Role::Muted);
                }
            }
            Page::Process { id, pid, name } => {
                if self.model.sample.processes.contains_key(id) {
                    self.process(frame, view, id);
                } else {
                    row(format!("PID {pid}   {name}"), Role::Strong);
                    row("Process no longer present".into(), Role::Warning);
                }
            }
            Page::Volume(mount) => {
                let Some(disk) = self
                    .model
                    .sample
                    .disks
                    .iter()
                    .find(|disk| &disk.mount == mount)
                else {
                    row(mount.clone(), Role::Strong);
                    row("Volume no longer mounted".into(), Role::Warning);
                    return;
                };
                row(
                    format!("{}   ·   {}", disk.mount, disk.filesystem),
                    Role::Strong,
                );
                let used = disk.total.saturating_sub(disk.available);
                let ratio = percent(used, disk.total);
                row(
                    format!(
                        "{} free of {}",
                        bytes(disk.available as f64),
                        bytes(disk.total as f64)
                    ),
                    Role::Muted,
                );
                meter(
                    frame,
                    top(&mut view.area, 1),
                    ratio,
                    format!("{ratio:.1}% used"),
                    theme,
                    [theme.palette().positive, theme.palette().accent2],
                );
                self.device(
                    frame,
                    view,
                    ["Read", "Write"],
                    [disk.read, disk.write],
                    self.model.disk_history.get(mount),
                );
            }
            Page::Interface(name) => {
                let Some(net) = self
                    .model
                    .sample
                    .network
                    .iter()
                    .find(|net| &net.name == name)
                else {
                    row(name.clone(), Role::Strong);
                    row("Interface no longer present".into(), Role::Warning);
                    return;
                };
                row(format!("{}   ·   since reset", net.name), Role::Strong);
                row(
                    format!("Received   {}", bytes(net.received as f64)),
                    Role::Text,
                );
                row(
                    format!("Sent       {}", bytes(net.transmitted as f64)),
                    Role::Text,
                );
                self.device(
                    frame,
                    view,
                    ["Down", "Up"],
                    [net.down, net.up],
                    self.model.network_history.get(name),
                );
            }
            _ => row("Select a row to inspect it".into(), Role::Muted),
        }
    }

    fn process(&mut self, frame: &mut Frame, mut view: View, id: &str) {
        let sample = &self.model.sample;
        let process = &sample.processes[id];
        let theme = view.theme;
        let narrow = view.area.width < 38;
        let mut row = |text: String, role| {
            line(frame, top(&mut view.area, 1), theme.line(text, role));
        };
        row(
            format!("PID {}   {}", process.pid, process.name),
            Role::Strong,
        );
        row(
            format!(
                "{}   ·   elapsed {}",
                process.status,
                duration(process.seconds)
            ),
            Role::Muted,
        );
        if let Some(parent) = process.parent {
            let name = sample
                .processes
                .values()
                .find(|p| p.pid == parent)
                .map_or("", |p| p.name.as_str());
            row(format!("Parent   {parent}  {name}"), Role::Text);
        }
        let read = bytes(process.read as f64);
        let written = bytes(process.written as f64);
        if narrow {
            row(format!("Read      {read}"), Role::Text);
            row(format!("Written   {written}"), Role::Text);
        } else {
            row(format!("Read {read}   Written {written}"), Role::Text);
        }
        let cpu = cpu_label(process.cpu);
        let ram = bytes(process.resident as f64);
        if !self.views.show_history(DETAILS) || view.area.height < 9 {
            line(
                frame,
                top(&mut view.area, 1),
                theme.line(format!("CPU   {cpu}"), Role::Accent),
            );
            line(
                frame,
                top(&mut view.area, 1),
                theme.line(format!("RAM   {ram}"), Role::Accent2),
            );
            return;
        }
        let points = &self.model.process_history[id];
        let usage: Vec<_> = points
            .iter()
            .filter_map(|p| Some((p.elapsed, f64::from(p.cpu?))))
            .collect();
        let memory: Vec<_> = points
            .iter()
            .map(|p| (p.elapsed, p.resident as f64))
            .collect();
        let gap = u16::from(view.area.height >= 12);
        let height = (view.area.height - gap * 2) / 2 - 1;
        let lanes = [
            (
                Series::ProcessCpu,
                usage,
                format!("CPU   {cpu}"),
                Role::Accent,
            ),
            (
                Series::Resident,
                memory,
                format!("Resident memory   {ram}"),
                Role::Accent2,
            ),
        ];
        for (series, data, label, role) in lanes {
            top(&mut view.area, gap);
            let mut spans = vec![theme.span(label, role)];
            if !data.is_empty() {
                let peak = data.iter().map(|p| p.1).fold(0.0_f64, f64::max);
                let peak = if matches!(series, Series::ProcessCpu) {
                    format!("{peak:.1}%")
                } else {
                    bytes(peak)
                };
                let hint = theme.span(format!("   ·   peak {peak}"), Role::Muted);
                if spans[0].width() + hint.width() <= usize::from(view.area.width) {
                    spans.push(hint);
                }
            }
            if matches!(series, Series::ProcessCpu) && view.area.width >= 72 {
                spans.push(theme.span("   ·   100% per core", Role::Muted));
            }
            line(frame, top(&mut view.area, 1), Line::from(spans));
            let area = top(&mut view.area, height);
            if data.is_empty() {
                line(
                    frame,
                    area,
                    theme.line("Waiting for CPU usage…", Role::Muted),
                );
            } else {
                self.views.charts.level(
                    frame,
                    area,
                    series,
                    &data,
                    (sample.elapsed, self.history_seconds),
                    theme,
                );
            }
        }
    }

    fn device(
        &mut self,
        frame: &mut Frame,
        mut view: View,
        labels: [&str; 2],
        rates: [Option<f64>; 2],
        history: Option<&crate::metrics::RateHistory>,
    ) {
        let theme = view.theme;
        if view.area.height >= 10 {
            top(&mut view.area, 1);
        }
        let points = history.filter(|h| !h.is_empty() && self.views.show_history(DETAILS));
        for i in 0..2 {
            let role = [Role::Accent, Role::Accent2][i];
            let mut row = vec![theme.span(format!("{:<7}{}", labels[i], speed(rates[i])), role)];
            if let Some(points) = points
                && view.area.width >= 48
            {
                let maximum = points
                    .iter()
                    .map(|p| if i == 0 { p.1 } else { p.2 })
                    .fold(0.0_f64, f64::max);
                row.push(theme.span(format!("   ·   peak {}", speed(Some(maximum))), Role::Muted));
            }
            line(frame, top(&mut view.area, 1), Line::from(row));
        }
        if let Some(points) = points {
            if view.area.height >= 6 {
                top(&mut view.area, 1);
            }
            self.views.charts.throughput(
                frame,
                view.area,
                labels,
                points,
                (self.model.sample.elapsed, self.history_seconds),
                theme,
            );
        }
    }
}

use crate::metrics::{Interface, Model, Sample, Volume, percent};
use myr::ratatui::{
    Frame,
    layout::{Position, Rect},
    symbols::Marker,
    text::{Line, Span},
    widgets::{Axis, Chart, Dataset, GraphType, Paragraph},
};
use myr::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    picker::{Item, Picker},
    table::{Column, Direction, Table, TableOptions, TableSession, TableWidget},
    theme::{Role, Theme, ThemeColor},
    widget::{Event, Outcome, View},
};
use std::collections::BTreeMap;

#[cfg(all(test, not(debug_assertions)))]
mod refresh;

pub const CPU: PaneId = PaneId("cpu");
pub const MEMORY: PaneId = PaneId("memory");
pub const DISKS: PaneId = PaneId("disks");
pub const NETWORK: PaneId = PaneId("network");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub const LOGS: PaneId = PaneId("logs");
pub const PANES: myr::pane_hotkeys::PaneSet<7> = myr::pane_set![
    (CPU, "cpu", 'c'),
    (MEMORY, "memory", 'm'),
    (DISKS, "disks", 'd'),
    (NETWORK, "network", 'n'),
    (HELP, "help"),
    (COMMANDS, "commands"),
    (LOGS, "logs"),
];
pub fn bytes(value: f64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = value.max(0.0);
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.1} {}", units[unit])
    }
}
fn speed(value: Option<f64>) -> String {
    value
        .map(|v| format!("{}/s", bytes(v)))
        .unwrap_or_else(|| "—".into())
}
fn line(frame: &mut Frame, area: Rect, content: impl Into<Line<'static>>) {
    frame.render_widget(Paragraph::new(content.into()), area);
}
fn top(area: &mut Rect, height: u16) -> Rect {
    let n = height.min(area.height);
    let result = Rect::new(area.x, area.y, area.width, n);
    area.y += n;
    area.height -= n;
    result
}
fn meter(
    frame: &mut Frame,
    area: Rect,
    value: f64,
    label: String,
    theme: Theme,
    colors: [ThemeColor; 2],
) {
    if area.is_empty() {
        return;
    }
    let label = theme.line(label, Role::Text);
    let label_width = (label.width().min(usize::from(area.width / 2))) as u16;
    line(frame, Rect::new(area.x, area.y, label_width, 1), label);
    let padding = (area.width - label_width).min(2);
    let bar = Rect::new(
        area.x + label_width + padding,
        area.y,
        area.width - label_width - padding,
        1,
    );
    let gradient = theme.gradient(colors[0], colors[1]);
    let ratio = if value.is_finite() {
        (value / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fill = ratio * f64::from(bar.width);
    let blocks = ["─", "▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];
    for column in 0..bar.width {
        let level = ((fill - f64::from(column)).clamp(0.0, 1.0) * 8.0).round() as usize;
        let style = if level == 0 {
            theme.style(Role::Muted)
        } else {
            theme
                .base_style()
                .fg(gradient.step(usize::from(column), usize::from(bar.width)))
        };
        frame.buffer_mut()[(bar.x + column, bar.y)]
            .set_symbol(blocks[level])
            .set_style(style);
    }
}

fn history(
    frame: &mut Frame,
    area: Rect,
    series: &[(&[(f64, f64)], Role)],
    window: (f64, f64),
    theme: Theme,
) {
    let (now, seconds) = window;
    if area.width < 12 || area.height < 3 {
        return;
    }
    let datasets = series
        .iter()
        .map(|(data, role)| {
            Dataset::default()
                .data(data)
                .graph_type(GraphType::Line)
                .marker(Marker::Braille)
                .style(theme.style(*role))
        })
        .collect();
    frame.render_widget(
        Chart::new(datasets)
            .style(theme.base_style())
            .x_axis(
                Axis::default()
                    .bounds([now - seconds, now])
                    .labels([format!("−{seconds:.0}s"), "now".into()])
                    .style(theme.style(Role::Muted)),
            )
            .y_axis(
                Axis::default()
                    .bounds([0.0, 100.0])
                    .labels(["0", "100%"])
                    .style(theme.style(Role::Muted)),
            ),
        area,
    );
}

fn network_history(
    frame: &mut Frame,
    area: Rect,
    down: &[(f64, f64)],
    up: &[(f64, f64)],
    window: (f64, f64),
    max: f64,
    theme: Theme,
) {
    if area.width < 12 || area.height < 5 {
        return;
    }
    let (now, seconds) = window;
    let height = (area.height - 1) / 2;
    let palette = theme.palette();
    let lanes = [
        (
            "Down",
            down,
            Role::Accent,
            theme.gradient(palette.accent, palette.warning),
        ),
        (
            "Up",
            up,
            Role::Accent2,
            theme.gradient(palette.accent2, palette.positive),
        ),
    ];
    for (index, (label, data, role, ramp)) in lanes.into_iter().enumerate() {
        let y = area.y + index as u16 * height;
        line(frame, Rect::new(area.x, y, 4, 1), theme.line(label, role));
        let plot = Rect::new(area.x + 5, y, area.width - 5, height);
        let trace = Dataset::default()
            .data(data)
            .graph_type(GraphType::Line)
            .marker(Marker::Braille)
            .style(theme.style(role));
        frame.render_widget(
            Chart::new(vec![trace])
                .style(theme.base_style())
                .x_axis(Axis::default().bounds([now - seconds, now]))
                .y_axis(Axis::default().bounds([0.0, max.max(1.0)])),
            plot,
        );
        for row in 0..height {
            let color = ramp.step(usize::from(height - 1 - row), usize::from(height));
            for x in plot.left()..plot.right() {
                let cell = &mut frame.buffer_mut()[(x, y + row)];
                if cell
                    .symbol()
                    .chars()
                    .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
                {
                    cell.set_fg(color);
                }
            }
        }
    }
    line(
        frame,
        Rect::new(area.x, area.bottom() - 1, area.width, 1),
        theme.line(
            format!("−{seconds:.0}s → now · {}", speed(Some(max))),
            Role::Muted,
        ),
    );
}

#[derive(Clone, Copy)]
pub struct MetricSettings {
    pub show_history: bool,
    pub table: Option<TableOptions>,
}

pub struct Views {
    history_visible: std::collections::BTreeSet<PaneId>,
    pub sampling_failed: bool,
    range_anchors: BTreeMap<PaneId, String>,
    pub core_offset: usize,
    pub disks: TableWidget<String>,
    pub network: TableWidget<String>,
}
impl Views {
    pub fn new(sample: &Sample) -> Self {
        Self {
            history_visible: [CPU, MEMORY, DISKS, NETWORK].into_iter().collect(),
            sampling_failed: false,
            range_anchors: BTreeMap::new(),
            core_offset: 0,
            disks: session(disk_table(sample), disk_items(sample))
                .with_empty_message("No mounted volumes reported"),
            network: session(network_table(sample), network_items(sample))
                .with_empty_message("No non-loopback interfaces reported"),
        }
    }
    pub fn update(&mut self, previous: &Sample, sample: &Sample) {
        if previous.disks != sample.disks {
            let same_devices = previous
                .disks
                .iter()
                .map(|v| (&v.mount, &v.filesystem))
                .eq(sample.disks.iter().map(|v| (&v.mount, &v.filesystem)));
            refresh_table(
                &mut self.disks,
                self.range_anchors.get(&DISKS),
                same_devices,
                disk_table(sample),
                || disk_items(sample),
            );
        }
        let same_interfaces = previous
            .network
            .iter()
            .map(|n| &n.name)
            .eq(sample.network.iter().map(|n| &n.name));
        if !same_interfaces
            || previous
                .network
                .iter()
                .zip(&sample.network)
                .any(|(old, new)| (old.down, old.up) != (new.down, new.up))
        {
            refresh_table(
                &mut self.network,
                self.range_anchors.get(&NETWORK),
                same_interfaces,
                network_table(sample),
                || network_items(sample),
            );
        }
    }
    pub fn show_history(&self, id: PaneId) -> bool {
        self.history_visible.contains(&id)
    }
    pub fn context(&self, id: PaneId) -> Option<Context> {
        self.table(id).and_then(|table| table.context(id))
    }
    pub fn bindings(&self, id: PaneId) -> Vec<Binding> {
        if let Some(table) = self.table(id) {
            let mut bindings = table.bindings(id);
            if !table.sort_is_open() {
                bindings.push(
                    Binding::new(vec![Key::ctrl('p')], Action::Custom("panes"), "Choose pane")
                        .modes(&[Mode::Filter])
                        .pane(id),
                );
            }
            return bindings;
        }
        if id != CPU {
            return Vec::new();
        }
        [
            ('j', Action::Down, "Scroll cores down"),
            ('k', Action::Up, "Scroll cores up"),
        ]
        .into_iter()
        .map(|(key, action, label)| {
            Binding::new(vec![Key::char(key)], action, label)
                .pane(CPU)
                .kind(Kind::Display)
                .command_scope(CommandScope::Pane)
        })
        .collect()
    }
    pub fn table(&self, id: PaneId) -> Option<&TableWidget<String>> {
        match id {
            DISKS => Some(&self.disks),
            NETWORK => Some(&self.network),
            _ => None,
        }
    }
    pub fn table_mut(&mut self, id: PaneId) -> Option<&mut TableWidget<String>> {
        match id {
            DISKS => Some(&mut self.disks),
            NETWORK => Some(&mut self.network),
            _ => None,
        }
    }
}
fn refresh_table(
    widget: &mut TableWidget<String>,
    anchor: Option<&String>,
    same_devices: bool,
    table: Table<String>,
    items: impl FnOnce() -> Vec<Item<String>>,
) {
    let session = &mut widget.session;
    let rows = &mut session.picker.rows;
    let endpoints = anchor
        .filter(|_| rows.is_visual())
        .zip(rows.current())
        .map(|(a, c)| (a, c.clone()));
    // Search terms are device metadata. A live numeric sort during filtering
    // also needs Myr to re-sort the private Escape snapshot.
    let numeric_sort = session.sort.is_some_and(|sort| sort.column != 0);
    if same_devices && !(numeric_sort && session.filter.is_some()) {
        if !numeric_sort {
            session.table = table;
            return;
        }
        table
            .sort(rows, session.sort)
            .expect("Stable device columns");
        session.table = table;
    } else {
        widget
            .replace_items(table, items())
            .expect("Stable device columns");
    }
    let rows = &mut widget.session.picker.rows;
    if let Some((anchor, cursor)) = endpoints
        && rows.current() == Some(&cursor)
        && rows.select(anchor)
    {
        rows.begin_visual();
        rows.select(&cursor);
    }
}
fn session(table: Table<String>, items: Vec<Item<String>>) -> TableWidget<String> {
    TableWidget::new(
        TableSession::new(table, Picker::new(items).expect("Unique device identities"))
            .expect("Matching table and picker"),
    )
}
fn disk_items(sample: &Sample) -> Vec<Item<String>> {
    sample
        .disks
        .iter()
        .map(|v| Item::new(v.mount.clone(), &v.mount, &v.filesystem))
        .collect()
}
fn network_items(sample: &Sample) -> Vec<Item<String>> {
    sample
        .network
        .iter()
        .map(|v| Item::new(v.name.clone(), &v.name, "Network interface"))
        .collect()
}
fn disk_table(sample: &Sample) -> Table<String> {
    Table::new(
        vec![
            Column::text("Volume", |v: &&Volume| v.mount.clone().into())
                .role(Role::Text)
                .sort_by(|v| v.mount.clone())
                .default_sort(Direction::Ascending),
            Column::value("Used", |v: &&Volume| {
                format!(
                    "{:.0}%",
                    percent(v.total.saturating_sub(v.available), v.total)
                )
                .into()
            })
            .role(Role::Strong)
            .sort_by(|v| (percent(v.total.saturating_sub(v.available), v.total) * 100.0) as u64),
            Column::value("Free", |v: &&Volume| bytes(v.available as f64).into())
                .role(Role::Text)
                .sort_by(|v| v.available)
                .optional(),
            Column::value("Read/s", |v: &&Volume| speed(v.read).into())
                .role(Role::Accent)
                .sort_by(|v| v.read.unwrap_or(0.0) as u64)
                .optional(),
            Column::value("Write/s", |v: &&Volume| speed(v.write).into())
                .role(Role::Warning)
                .sort_by(|v| v.write.unwrap_or(0.0) as u64)
                .optional(),
        ],
        sample.disks.iter().map(|v| (v.mount.clone(), v)).collect(),
        None,
    )
    .unwrap()
}
fn network_table(sample: &Sample) -> Table<String> {
    Table::new(
        vec![
            Column::text("Interface", |v: &&Interface| v.name.clone().into())
                .role(Role::Text)
                .sort_by(|v| v.name.clone()),
            Column::value("Down", |v: &&Interface| speed(v.down).into())
                .role(Role::Accent)
                .sort_by(|v| v.down.unwrap_or(0.0) as u64)
                .default_sort(Direction::Descending),
            Column::value("Up", |v: &&Interface| speed(v.up).into())
                .role(Role::Accent2)
                .sort_by(|v| v.up.unwrap_or(0.0) as u64)
                .optional(),
        ],
        sample.network.iter().map(|v| (v.name.clone(), v)).collect(),
        None,
    )
    .unwrap()
}

pub struct MetricWidget<'a> {
    pub id: PaneId,
    pub model: &'a Model,
    pub views: &'a mut Views,
    pub history_seconds: f64,
}
impl Widget for MetricWidget<'_> {
    type Settings = MetricSettings;
    type Message = String;
    fn copy_text(&self) -> Option<String> {
        self.views.table(self.id).and_then(Widget::copy_text)
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        self.views.table(self.id).and_then(Widget::copy_regions)
    }
    fn overlay_active(&self) -> bool {
        self.views
            .table(self.id)
            .is_some_and(Widget::overlay_active)
    }
    fn context(&self, _: PaneId) -> Option<Context> {
        self.views.context(self.id)
    }
    fn bindings(&self, _: PaneId) -> Vec<Binding> {
        self.views.bindings(self.id)
    }
    fn event(&mut self, event: Event, now: std::time::Instant) -> Outcome<String> {
        if let Some(table) = self.views.table_mut(self.id) {
            let was_visual = table.session.picker.rows.is_visual();
            let result = table.event(event, now);
            let rows = &table.session.picker.rows;
            if !was_visual
                && rows.is_visual()
                && let Some(id) = rows.current().cloned()
            {
                self.views.range_anchors.insert(self.id, id);
            } else if was_visual && !rows.is_visual() {
                self.views.range_anchors.remove(&self.id);
            }
            return result;
        }
        if self.id != CPU {
            return Outcome::Ignored;
        }
        let delta = match event {
            Event::Action(Action::Down, count) => count as i32,
            Event::Action(Action::Up, count) => -(count as i32),
            Event::Mouse(mouse) => match myr::scroll::wheel_delta(mouse) {
                Some(delta) => delta,
                None => return Outcome::Ignored,
            },
            _ => return Outcome::Ignored,
        };
        self.views.core_offset = self.views.core_offset.saturating_add_signed(delta as isize);
        Outcome::Handled
    }
    fn configure(&mut self, settings: &MetricSettings) {
        if settings.show_history {
            self.views.history_visible.insert(self.id);
        } else {
            self.views.history_visible.remove(&self.id);
        }
        if let Some(options) = &settings.table
            && let Some(table) = self.views.table_mut(self.id)
        {
            table.configure(options);
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        if self.model.samples == 0
            && !self
                .views
                .table(self.id)
                .is_some_and(TableWidget::is_editing)
        {
            let label = if self.views.sampling_failed {
                "Sample unavailable"
            } else {
                "Waiting for first sample…"
            };
            line(frame, view.area, view.theme.line(label, Role::Muted));
            return;
        }
        match self.id {
            CPU => self.cpu(frame, view),
            MEMORY => self.memory(frame, view),
            DISKS => self.disks(frame, view),
            NETWORK => self.network(frame, view),
            _ => (),
        }
    }
}
impl MetricWidget<'_> {
    fn cpu(&mut self, frame: &mut Frame, view: View) {
        let sample = &self.model.sample;
        let mut area = view.area;
        let ready = sample.cpu_ready;
        line(
            frame,
            top(&mut area, 1),
            Line::from(vec![
                Span::styled(
                    if ready {
                        format!("{:.1}% ", sample.cpu_average())
                    } else {
                        "sampling… ".into()
                    },
                    view.theme.style(Role::Accent).bold(),
                ),
                view.theme.span(
                    format!("total · {} logical cores", sample.cpu.len()),
                    Role::Muted,
                ),
            ]),
        );
        if self.views.show_history(self.id) && area.height >= 7 {
            let h = (area.height / 2).clamp(4, 9);
            let data: Vec<_> = self.model.cpu_history.iter().copied().collect();
            history(
                frame,
                top(&mut area, h),
                &[(&data, Role::Accent)],
                (sample.elapsed, self.history_seconds),
                view.theme,
            );
        }
        if area.height > 2 {
            top(&mut area, 1);
        }
        let rows = area.height.saturating_sub(1) as usize;
        let columns = sample
            .cpu
            .len()
            .div_ceil(rows.max(1))
            .clamp(1, (area.width / 24).clamp(1, 4) as usize);
        let capacity = rows * columns;
        self.views.core_offset = self
            .views
            .core_offset
            .min(sample.cpu.len().saturating_sub(capacity));
        let offset = self.views.core_offset;
        for (index, usage) in sample.cpu.iter().enumerate().skip(offset).take(capacity) {
            let relative = index - offset;
            let col = relative / rows.max(1);
            let row = relative % rows.max(1);
            let width = area.width / columns as u16;
            let rect = Rect::new(
                area.x + col as u16 * width,
                area.y + row as u16,
                width.saturating_sub(2),
                1,
            );
            meter(
                frame,
                rect,
                *usage as f64,
                if ready {
                    format!("{:02}  {:5.1}%", index + 1, usage)
                } else {
                    format!("{:02}  …", index + 1)
                },
                view.theme,
                [view.theme.palette().positive, view.theme.palette().warning],
            );
        }
        if area.height > 0 {
            line(
                frame,
                Rect::new(area.x, area.bottom() - 1, area.width, 1),
                view.theme.line(
                    format!(
                        "cores {}–{} / {} · load {:.2}  {:.2}  {:.2}",
                        if sample.cpu.is_empty() { 0 } else { offset + 1 },
                        (offset + capacity).min(sample.cpu.len()),
                        sample.cpu.len(),
                        sample.load[0],
                        sample.load[1],
                        sample.load[2]
                    ),
                    Role::Muted,
                ),
            );
        }
    }
    fn memory(&mut self, frame: &mut Frame, view: View) {
        let s = &self.model.sample;
        let mut area = view.area;
        line(
            frame,
            top(&mut area, 1),
            Line::styled(
                format!("{} used", bytes(s.memory_used as f64)),
                view.theme.style(Role::Accent2).bold(),
            ),
        );
        line(
            frame,
            top(&mut area, 1),
            view.theme.line(
                format!("of {} RAM", bytes(s.memory_total as f64)),
                Role::Muted,
            ),
        );
        top(&mut area, 1);
        let value = percent(s.memory_used, s.memory_total);
        meter(
            frame,
            top(&mut area, 1),
            value,
            format!("RAM {value:.1}%"),
            view.theme,
            [view.theme.palette().accent2, view.theme.palette().accent],
        );
        line(
            frame,
            top(&mut area, 1),
            view.theme.line(
                format!("Available {}", bytes(s.memory_available as f64)),
                Role::Muted,
            ),
        );
        if self.views.show_history(self.id) && area.height >= 8 {
            let data: Vec<_> = self.model.memory_history.iter().copied().collect();
            let h = area.height.saturating_sub(4);
            history(
                frame,
                top(&mut area, h),
                &[(&data, Role::Accent2)],
                (s.elapsed, self.history_seconds),
                view.theme,
            );
        }
        top(&mut area, 1);
        meter(
            frame,
            top(&mut area, 1),
            percent(s.swap_used, s.swap_total),
            format!("Swap {:.1}%", percent(s.swap_used, s.swap_total)),
            view.theme,
            [view.theme.palette().warning, view.theme.palette().negative],
        );
        line(
            frame,
            top(&mut area, 1),
            view.theme
                .line(format!("{} used", bytes(s.swap_used as f64)), Role::Muted),
        );
        line(
            frame,
            top(&mut area, 1),
            view.theme.line(
                format!("of {} swap", bytes(s.swap_total as f64)),
                Role::Muted,
            ),
        );
    }
    fn disks(&mut self, frame: &mut Frame, mut view: View) {
        if let Some(selected) = self.views.disks.session.picker.rows.current()
            && let Some(v) = self
                .model
                .sample
                .disks
                .iter()
                .find(|v| &v.mount == selected)
        {
            line(
                frame,
                top(&mut view.area, 1),
                view.theme
                    .line(format!("{} · {}", v.mount, v.filesystem), Role::Strong),
            );
            meter(
                frame,
                top(&mut view.area, 1),
                percent(v.total.saturating_sub(v.available), v.total),
                format!(
                    "{:.1}% used",
                    percent(v.total.saturating_sub(v.available), v.total)
                ),
                view.theme,
                [view.theme.palette().positive, view.theme.palette().accent2],
            );
            if view.area.height > 4 {
                line(
                    frame,
                    top(&mut view.area, 1),
                    view.theme.line(
                        format!(
                            "{} free of {}",
                            bytes(v.available as f64),
                            bytes(v.total as f64)
                        ),
                        Role::Muted,
                    ),
                );
            }
        }
        render_table(&mut self.views.disks, frame, view);
    }
    fn network(&mut self, frame: &mut Frame, mut view: View) {
        if let Some(selected) = self.views.network.session.picker.rows.current()
            && let Some(v) = self
                .model
                .sample
                .network
                .iter()
                .find(|v| &v.name == selected)
        {
            let narrow = view.area.width < 36;
            if narrow {
                line(
                    frame,
                    top(&mut view.area, 1),
                    view.theme
                        .line(format!("{}  ↓ {}", v.name, speed(v.down)), Role::Strong),
                );
                line(
                    frame,
                    top(&mut view.area, 1),
                    view.theme.line(format!("↑ {}", speed(v.up)), Role::Accent2),
                );
            } else {
                line(
                    frame,
                    top(&mut view.area, 1),
                    Line::from(vec![
                        view.theme.span(format!("{}  ", v.name), Role::Strong),
                        Span::styled(
                            format!("↓ {}  ", speed(v.down)),
                            view.theme.style(Role::Accent),
                        ),
                        Span::styled(
                            format!("↑ {}", speed(v.up)),
                            view.theme.style(Role::Accent2),
                        ),
                    ]),
                );
            }
            if self.views.show_history(self.id)
                && view.area.height >= 10
                && let Some(points) = self.model.network_history.get(&v.name)
                && !points.is_empty()
            {
                let down: Vec<_> = points.iter().map(|p| (p.0, p.1)).collect();
                let up: Vec<_> = points.iter().map(|p| (p.0, p.2)).collect();
                let max = points
                    .iter()
                    .map(|p| p.1.max(p.2))
                    .fold(1024.0_f64, f64::max)
                    * 1.1;
                let h = if view.area.height >= 12 { 7 } else { 5 };
                network_history(
                    frame,
                    top(&mut view.area, h),
                    &down,
                    &up,
                    (self.model.sample.elapsed, self.history_seconds),
                    max,
                    view.theme,
                );
            }
            if !narrow && view.area.height > 4 {
                line(
                    frame,
                    top(&mut view.area, 1),
                    view.theme.line(
                        format!(
                            "Since interface reset: ↓ {} · ↑ {}",
                            bytes(v.received as f64),
                            bytes(v.transmitted as f64)
                        ),
                        Role::Muted,
                    ),
                );
            }
        }
        render_table(&mut self.views.network, frame, view);
    }
}

fn render_table(table: &mut TableWidget<String>, frame: &mut Frame, view: View) {
    table.render(frame, view);
    let rows = &table.session.picker.rows;
    if view.bordered
        && view.area.x > 0
        && !table.sort_is_open()
        && (rows.is_visual() || !rows.marked().is_empty())
    {
        for y in view.area.top()..view.area.bottom() {
            if let Some(id) = rows.row_at(Position::new(view.area.x, y))
                && rows.is_marked(id)
            {
                frame.buffer_mut()[(view.area.x - 1, y)].set_symbol("*");
            }
        }
    }
}

#[cfg(test)]
mod gradient_tests {
    use super::*;
    use myr::{
        ratatui::{Terminal, backend::TestBackend, style::Color},
        theme::BuiltinTheme,
    };

    #[test]
    fn network_history_colors_follow_height_without_recoloring_axes() {
        let down = [(0.0, 0.0), (15.0, 100.0), (30.0, 0.0), (60.0, 0.0)];
        let up = [(0.0, 0.0), (30.0, 0.0), (45.0, 100.0), (60.0, 0.0)];
        let area = Rect::new(2, 1, 28, 7);
        for (palette, color) in [
            (BuiltinTheme::Lavender, true),
            (BuiltinTheme::Paper, true),
            (BuiltinTheme::Terminal, true),
            (BuiltinTheme::Lavender, false),
        ] {
            let theme = Theme::builtin(palette, color);
            let mut terminal = Terminal::new(TestBackend::new(32, 9)).unwrap();
            terminal
                .draw(|frame| {
                    theme.background(frame, frame.area());
                    network_history(frame, area, &down, &up, (60.0, 60.0), 100.0, theme)
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let row = |y| (2..30).map(|x| buffer[(x, y)].symbol()).collect::<String>();
            assert!(row(1).starts_with("Down"));
            assert!(row(4).starts_with("Up"));
            assert!(row(7).contains("−60s → now · 100 B/s"));
            let ink = |x: u16, y: u16| {
                buffer[(x, y)]
                    .symbol()
                    .chars()
                    .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
            };
            for (y, left, high, low) in [
                (1, true, Role::Warning, Role::Accent),
                (4, false, Role::Positive, Role::Accent2),
            ] {
                let peak = (7..30).filter(|&x| ink(x, y)).collect::<Vec<_>>();
                assert!(!peak.is_empty());
                for x in peak {
                    assert_eq!(x < 18, left);
                    assert_eq!(
                        buffer[(x, y)].fg,
                        theme.style(high).fg.unwrap_or(Color::Reset)
                    );
                }
                let base = (7..30).find(|&x| ink(x, y + 2)).unwrap();
                assert_eq!(
                    buffer[(base, y + 2)].fg,
                    theme.style(low).fg.unwrap_or(Color::Reset)
                );
            }
            assert_eq!(
                buffer[(2, 7)].fg,
                theme
                    .style(Role::Muted)
                    .fg
                    .unwrap_or_else(|| theme.base_style().fg.unwrap_or(Color::Reset))
            );
            if !color {
                assert!(buffer.content.iter().all(|cell| cell.fg == Color::Reset));
            }
        }
    }

    #[test]
    fn gradient_meter_keeps_labels_separate_and_encodes_the_value_in_its_length() {
        let theme = Theme::builtin(BuiltinTheme::Paper, true);
        let mut terminal = Terminal::new(TestBackend::new(16, 1)).unwrap();
        terminal
            .draw(|frame| {
                theme.background(frame, frame.area());
                meter(
                    frame,
                    frame.area(),
                    50.0,
                    "load".into(),
                    theme,
                    [ThemeColor::Rgb(0, 0, 0), ThemeColor::Rgb(180, 90, 0)],
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].symbol(), "l");
        assert_eq!(buffer[(0, 0)].fg, Color::Rgb(41, 43, 56));
        assert_eq!(buffer[(6, 0)].symbol(), "█");
        assert_eq!(buffer[(6, 0)].fg, Color::Rgb(0, 0, 0));
        assert_eq!(buffer[(10, 0)].symbol(), "█");
        assert_eq!(buffer[(10, 0)].fg, Color::Rgb(80, 40, 0));
        assert_eq!(buffer[(11, 0)].symbol(), "─");
        assert_eq!(buffer[(15, 0)].symbol(), "─");
    }

    #[test]
    fn gradient_meter_handles_narrow_areas_and_no_color() {
        let theme = Theme::builtin(BuiltinTheme::Lavender, false);
        for width in [1, 2, 3, 16] {
            let mut terminal = Terminal::new(TestBackend::new(width, 1)).unwrap();
            terminal
                .draw(|frame| {
                    theme.background(frame, frame.area());
                    meter(
                        frame,
                        frame.area(),
                        150.0,
                        "load".into(),
                        theme,
                        [theme.palette().accent2, theme.palette().accent],
                    );
                })
                .unwrap();
            assert!(
                terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .all(|cell| cell.fg == Color::Reset)
            );
        }
    }
}

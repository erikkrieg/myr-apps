use crate::metrics::{Interface, Model, Sample, Volume, percent};
use myr::ratatui::{
    Frame,
    layout::Rect,
    symbols::Marker,
    text::{Line, Span},
    widgets::{Axis, Chart, Dataset, GraphType, Paragraph},
};
use myr::{
    Widget,
    focus::{Context, Kind, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    picker::{Item, Picker},
    table::{Column, Direction, Table, TableOptions, TableSession, TableWidget},
    theme::{Role, Theme, ThemeColor},
    widget::{Event, Outcome, View},
};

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
    max: f64,
    theme: Theme,
    percentage: bool,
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
    let ceiling = if percentage {
        "100%".into()
    } else {
        speed(Some(max))
    };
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
                    .bounds([0.0, max.max(1.0)])
                    .labels(["0".to_owned(), ceiling])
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
    history(
        frame,
        area,
        &[(down, Role::Accent), (up, Role::Accent2)],
        window,
        max,
        theme,
        false,
    );
    if area.width < 12 || area.height < 3 {
        return;
    }
    let palette = theme.palette();
    let ramps = [
        (
            theme.style(Role::Accent).fg,
            theme.gradient(palette.accent, palette.warning),
        ),
        (
            theme.style(Role::Accent2).fg,
            theme.gradient(palette.accent2, palette.positive),
        ),
    ];
    // Chart reserves the bottom two rows for the x axis and its labels.
    let plot_height = usize::from(area.height - 2);
    for row in 0..plot_height {
        for x in area.left()..area.right() {
            let cell = &mut frame.buffer_mut()[(x, area.y + row as u16)];
            if cell
                .symbol()
                .chars()
                .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
                && let Some((_, ramp)) = ramps.iter().find(|(color, _)| *color == Some(cell.fg))
            {
                cell.set_fg(ramp.step(plot_height - 1 - row, plot_height));
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct MetricSettings {
    pub show_history: bool,
    pub table: Option<TableOptions>,
}

pub struct Views {
    history_visible: std::collections::BTreeSet<PaneId>,
    pub core_offset: usize,
    pub disks: TableWidget<String>,
    pub network: TableWidget<String>,
}
impl Views {
    pub fn new(sample: &Sample) -> Self {
        Self {
            history_visible: [CPU, MEMORY, DISKS, NETWORK].into_iter().collect(),
            core_offset: 0,
            disks: session(disk_table(sample), disk_items(sample))
                .with_empty_message("No mounted volumes reported"),
            network: session(network_table(sample), network_items(sample))
                .with_empty_message("No non-loopback interfaces reported"),
        }
    }
    pub fn update(&mut self, sample: &Sample) {
        self.disks
            .replace_items(disk_table(sample), disk_items(sample))
            .expect("Stable device columns");
        self.network
            .replace_items(network_table(sample), network_items(sample))
            .expect("Stable device columns");
    }
    pub fn show_history(&self, id: PaneId) -> bool {
        self.history_visible.contains(&id)
    }
    pub fn context(&self, id: PaneId) -> Option<Context> {
        self.table(id).and_then(|table| table.context(id))
    }
    pub fn bindings(&self, id: PaneId) -> Vec<Binding> {
        if let Some(table) = self.table(id) {
            return table.bindings(id);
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
            Column::text("Volume", |v: &Volume| v.mount.clone().into())
                .role(Role::Text)
                .sort_by(|v| v.mount.clone())
                .default_sort(Direction::Ascending),
            Column::value("Used", |v: &Volume| {
                format!(
                    "{:.0}%",
                    percent(v.total.saturating_sub(v.available), v.total)
                )
                .into()
            })
            .role(Role::Strong)
            .sort_by(|v| (percent(v.total.saturating_sub(v.available), v.total) * 100.0) as u64),
            Column::value("Free", |v: &Volume| bytes(v.available as f64).into())
                .role(Role::Text)
                .sort_by(|v| v.available),
            Column::value("Read/s", |v: &Volume| speed(v.read).into())
                .role(Role::Accent)
                .sort_by(|v| v.read.unwrap_or(0.0) as u64)
                .optional(),
            Column::value("Write/s", |v: &Volume| speed(v.write).into())
                .role(Role::Warning)
                .sort_by(|v| v.write.unwrap_or(0.0) as u64)
                .optional(),
        ],
        sample
            .disks
            .iter()
            .map(|v| (v.mount.clone(), v.clone()))
            .collect(),
        None,
    )
    .unwrap()
}
fn network_table(sample: &Sample) -> Table<String> {
    Table::new(
        vec![
            Column::text("Interface", |v: &Interface| v.name.clone().into())
                .role(Role::Text)
                .sort_by(|v| v.name.clone()),
            Column::value("Down", |v: &Interface| speed(v.down).into())
                .role(Role::Accent)
                .sort_by(|v| v.down.unwrap_or(0.0) as u64)
                .default_sort(Direction::Descending),
            Column::value("Up", |v: &Interface| speed(v.up).into())
                .role(Role::Accent2)
                .sort_by(|v| v.up.unwrap_or(0.0) as u64),
        ],
        sample
            .network
            .iter()
            .map(|v| (v.name.clone(), v.clone()))
            .collect(),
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
            return table.event(event, now);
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
                100.0,
                view.theme,
                true,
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
                100.0,
                view.theme,
                true,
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
        self.views.disks.render(frame, view);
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
            if self.views.show_history(self.id)
                && view.area.height >= 9
                && let Some(points) = self.model.network_history.get(&v.name)
            {
                let down: Vec<_> = points.iter().map(|p| (p.0, p.1)).collect();
                let up: Vec<_> = points.iter().map(|p| (p.0, p.2)).collect();
                let max = points
                    .iter()
                    .map(|p| p.1.max(p.2))
                    .fold(1024.0_f64, f64::max)
                    * 1.1;
                let h = (view.area.height / 2).min(7);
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
        self.views.network.render(frame, view);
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
        let down = [(0.0, 100.0), (30.0, 100.0), (30.0, 0.0), (60.0, 0.0)];
        let up = [(0.0, 50.0), (60.0, 50.0)];
        let area = Rect::new(2, 1, 28, 7);
        for color in [true, false] {
            let theme = Theme::builtin(BuiltinTheme::Lavender, color);
            let mut plain = Terminal::new(TestBackend::new(32, 9)).unwrap();
            plain
                .draw(|frame| {
                    history(
                        frame,
                        area,
                        &[(&down, Role::Accent), (&up, Role::Accent2)],
                        (60.0, 60.0),
                        100.0,
                        theme,
                        false,
                    )
                })
                .unwrap();
            let mut shaded = Terminal::new(TestBackend::new(32, 9)).unwrap();
            shaded
                .draw(|frame| network_history(frame, area, &down, &up, (60.0, 60.0), 100.0, theme))
                .unwrap();
            let mut top_colors = Vec::new();
            let mut bottom_colors = Vec::new();
            let mut middle_colors = Vec::new();
            for y in 0..9 {
                for x in 0..32 {
                    let before = &plain.backend().buffer()[(x, y)];
                    let after = &shaded.backend().buffer()[(x, y)];
                    assert_eq!(before.symbol(), after.symbol());
                    assert_eq!(before.bg, after.bg);
                    assert_eq!(before.modifier, after.modifier);
                    if before
                        .symbol()
                        .chars()
                        .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
                    {
                        match y {
                            1 => top_colors.push(after.fg),
                            3 => middle_colors.push(after.fg),
                            5 => bottom_colors.push(after.fg),
                            _ => {}
                        }
                        if !color {
                            assert_eq!(after.fg, Color::Reset);
                        }
                    } else {
                        assert_eq!(before.fg, after.fg);
                    }
                }
            }
            assert!(
                !top_colors.is_empty() && !bottom_colors.is_empty() && !middle_colors.is_empty()
            );
            assert!(
                top_colors
                    .iter()
                    .all(|c| *c == theme.style(Role::Warning).fg.unwrap_or(Color::Reset)),
                "color={color}: {top_colors:?}, expected {:?}",
                theme.style(Role::Warning).fg
            );
            assert!(
                bottom_colors
                    .iter()
                    .all(|c| *c == theme.style(Role::Accent).fg.unwrap_or(Color::Reset))
            );
            if color {
                assert!(
                    middle_colors
                        .iter()
                        .all(|c| *c == Color::Rgb(155, 191, 204))
                );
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

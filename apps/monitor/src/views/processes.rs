use super::{CPU, MEMORY, MetricWidget, PROCESSES, Series, Views, bytes, line, render_table, top};
use crate::metrics::{Process, Sample};
use myr::{
    focus::PaneId,
    picker::Item,
    render::{Frame, Line},
    selection::Motion,
    table::{Column, Direction, Sort, Table, TableModel, TableWidget, Width},
    theme::Role,
    widget::View,
};

const CPU_COLUMN: usize = 2;
const MEMORY_COLUMN: usize = 3;

pub(super) fn cpu_label(cpu: Option<f32>) -> String {
    cpu.map_or_else(|| "—".into(), |value| format!("{value:.1}%"))
}

pub(super) fn duration(seconds: u64) -> String {
    if seconds >= 86400 {
        format!("{}d {:02}h", seconds / 86400, seconds / 3600 % 24)
    } else {
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}

pub(super) fn list() -> TableWidget<String> {
    model(&Sample::default())
        .widget()
        .with_controls_on_bottom_border()
        .with_empty_message("No processes reported")
}

fn model(sample: &Sample) -> TableModel<String> {
    TableModel::new(
        columns(),
        sample.processes.iter().map(|(id, p)| {
            (
                Item::new(id.clone(), &p.name, "").search_terms(p.pid.to_string()),
                p,
            )
        }),
    )
    .expect("Unique processes")
}

fn columns<'a>() -> Vec<Column<'a, &'a Process>> {
    vec![
        Column::text("Name", |p: &&Process| p.name.clone().into())
            .role(Role::Strong)
            .sort_by(|p| p.name.to_lowercase())
            .width(Width::Flexible { min: 4 }),
        Column::value("PID", |p: &&Process| p.pid.to_string().into())
            .role(Role::Text)
            .sort_by(|p| p.pid)
            .optional(),
        Column::value("CPU", |p: &&Process| cpu_label(p.cpu).into())
            .role(Role::Accent)
            .sort_by(|p| p.cpu.map(|usage| (usage * 10.0).round() as u32))
            .default_sort(Direction::Descending),
        Column::value("Memory", |p: &&Process| bytes(p.resident as f64).into())
            .role(Role::Accent2)
            .sort_by(|p| p.resident),
        Column::value("State", |p: &&Process| p.status.clone().into())
            .role(Role::Text)
            .sort_by(|p| p.status.clone())
            .optional(),
        Column::value("Elapsed", |p: &&Process| duration(p.seconds).into())
            .role(Role::Muted)
            .sort_by(|p| p.seconds)
            .optional(),
        Column::value("Read", |p: &&Process| bytes(p.read as f64).into())
            .role(Role::Text)
            .sort_by(|p| p.read)
            .optional(),
        Column::value("Written", |p: &&Process| bytes(p.written as f64).into())
            .role(Role::Text)
            .sort_by(|p| p.written)
            .optional(),
    ]
}

impl Views {
    pub fn refresh_processes(&mut self, sample: &Sample) {
        let same_processes = self
            .processes
            .session
            .picker
            .items()
            .iter()
            .map(|item| (&item.id, &item.label))
            .eq(sample
                .processes
                .iter()
                .map(|(id, process)| (id, &process.name)));
        let rows = self.processes.rows();
        let departed = rows
            .current()
            .is_some_and(|id| !sample.processes.contains_key(id));
        let rank = rows.cursor();
        if same_processes {
            let rows = sample
                .processes
                .iter()
                .map(|(id, p)| (id.clone(), p))
                .collect();
            let table = Table::new(columns(), rows, None).expect("Unique processes");
            self.processes.refresh(table, None)
        } else {
            self.processes.replace_model(&model(sample))
        }
        .expect("Stable process columns and unique IDs");
        if departed {
            self.processes
                .rows_mut()
                .move_cursor(Motion::Line(rank + 1));
        }
    }

    pub fn rank_processes(&mut self, source: PaneId) {
        let column = match source {
            CPU => CPU_COLUMN,
            MEMORY => MEMORY_COLUMN,
            _ => return,
        };
        self.processes
            .session
            .set_sort(Sort {
                column,
                direction: Direction::Descending,
            })
            .expect("Sortable process metric");
        self.processes.rows_mut().move_cursor(Motion::First);
    }
}

impl MetricWidget<'_> {
    pub(super) fn processes(&mut self, frame: &mut Frame, mut view: View) {
        let sample = &self.model.sample;
        let list = &self.views.processes;
        let count = sample.processes.len();
        let visible = list.rows().ids().len();
        let theme = view.theme;
        let label = if count == visible {
            format!("{count} processes")
        } else {
            format!("{visible} of {count} processes")
        };
        let mut summary = vec![theme.span(label, Role::Strong)];
        let memory = list.session.sort.is_some_and(|s| s.column == MEMORY_COLUMN);
        if view.area.width >= 48 {
            let cpu = cpu_label(sample.cpu_ready.then(|| sample.cpu_average() as f32));
            summary.push(theme.span(format!("   CPU {cpu}"), Role::Accent));
            summary.push(theme.span(
                format!("   RAM {}", bytes(sample.memory_used as f64)),
                Role::Accent2,
            ));
        }
        if view.area.width >= 87 {
            summary.push(theme.span("   ·   100% CPU per process = one core", Role::Muted));
        }
        line(frame, top(&mut view.area, 1), Line::from(summary));
        if self.views.show_history(PROCESSES) && view.area.height >= 17 {
            let (series, points, label) = if memory {
                (Series::Memory, &self.model.memory_history, "System memory")
            } else {
                (Series::Cpu, &self.model.cpu_history, "System CPU")
            };
            line(
                frame,
                top(&mut view.area, 1),
                theme.line(label, Role::Muted),
            );
            let h = (view.area.height / 5).clamp(4, 8);
            self.views.charts.level(
                frame,
                top(&mut view.area, h),
                series,
                &points.iter().copied().collect::<Vec<_>>(),
                (sample.elapsed, self.history_seconds),
                theme,
            );
        }
        render_table(&mut self.views.processes, frame, view);
    }
}

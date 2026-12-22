use crate::views::*;
use myr::{
    focus::Kind,
    layout::{
        self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, SettingsContract,
        WidgetSettings,
    },
    logs::LogPane,
    render::Size,
    table::TableOptions,
};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub interval_ms: u64,
    pub history_seconds: u64,
}

impl Settings {
    pub fn from_config(config: &layout::Configuration) -> Result<Self, &'static str> {
        config
            .app()
            .custom
            .get::<Self>()
            .copied()
            .ok_or("Missing monitor settings")
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PanelSettings {
    pub show_history: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TablePanelSettings {
    pub show_history: bool,
    pub filtering: bool,
    pub sorting: bool,
}

pub fn definition() -> Result<ApplicationDefinition, layout::Error> {
    let panes = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            PaneSpec::new(CPU, Kind::Display, Size::new(30, 9)).with_settings(panel_settings()),
            PaneSpec::new(MEMORY, Kind::Display, Size::new(24, 9)).with_settings(panel_settings()),
            PaneSpec::new(DISKS, Kind::Rows, Size::new(30, 8)).with_settings(table_settings()),
            PaneSpec::new(NETWORK, Kind::Rows, Size::new(30, 9)).with_settings(table_settings()),
            PaneSpec::new(PROCESSES, Kind::Rows, Size::new(30, 9)).with_settings(table_settings()),
            PaneSpec::new(DETAILS, Kind::Display, Size::new(30, 9)).with_settings(panel_settings()),
            LogPane::spec("logs", LOGS),
        ],
    )?;
    Ok(layout::parse("app.myr", include_str!("app.myr"))?
        .application(&panes)?
        .with_app_settings(app_settings()))
}

fn panel_settings() -> WidgetSettings {
    WidgetSettings::new(Options::object([("showHistory", true.into())]), |options| {
        let settings: PanelSettings = options.decode()?;
        Ok(MetricSettings {
            show_history: settings.show_history,
            table: None,
        })
    })
}

fn table_settings() -> WidgetSettings {
    WidgetSettings::new(
        Options::object([
            ("showHistory", true.into()),
            ("filtering", true.into()),
            ("sorting", true.into()),
        ]),
        |options| {
            let settings: TablePanelSettings = options.decode()?;
            Ok(MetricSettings {
                show_history: settings.show_history,
                table: Some(TableOptions {
                    filtering: settings.filtering,
                    sorting: settings.sorting,
                    activate: true,
                    ..Default::default()
                }),
            })
        },
    )
}

fn app_settings() -> SettingsContract {
    SettingsContract::new(
        Options::object([
            (
                "intervalMs",
                Options::new(layout::Value::Number("1000".into())),
            ),
            (
                "historySeconds",
                Options::new(layout::Value::Number("60".into())),
            ),
        ]),
        |options| {
            let settings: Settings = options.decode()?;
            if !(500..=10_000).contains(&settings.interval_ms) {
                return Err(options
                    .get("intervalMs")?
                    .error("intervalMs must be between 500 and 10000"));
            }
            if !(10..=300).contains(&settings.history_seconds) {
                return Err(options
                    .get("historySeconds")?
                    .error("historySeconds must be between 10 and 300"));
            }
            Ok(settings)
        },
    )
}

pub fn catalog() -> Result<layout::catalog::Catalog, Box<dyn std::error::Error>> {
    use layout::catalog::{Kind, Setting};

    let mut catalog = definition()?.tooling_catalog("Myr Monitor")?;
    let setting = |key: &str, kind, description: &str| Setting {
        path: vec![key.into()],
        kind: Some(kind),
        description: description.into(),
        choices: vec![],
    };
    catalog.app_settings = vec![
        setting(
            "intervalMs",
            Kind::Number,
            "Sampling interval in milliseconds (500 to 10000)",
        ),
        setting(
            "historySeconds",
            Kind::Number,
            "History length in seconds (10 to 300)",
        ),
    ];
    for pane in &mut catalog.panes {
        let name = pane.definition.name.value.as_str();
        if matches!(
            name,
            "cpu" | "memory" | "disks" | "network" | "processes" | "details"
        ) {
            let history = setting("showHistory", Kind::Boolean, "Show the history chart");
            pane.settings.push(history);
        }
        if matches!(name, "disks" | "network" | "processes") {
            pane.settings.extend([
                setting("filtering", Kind::Boolean, "Allow filtering rows"),
                setting("sorting", Kind::Boolean, "Allow sorting rows"),
            ]);
        }
    }
    Ok(catalog)
}

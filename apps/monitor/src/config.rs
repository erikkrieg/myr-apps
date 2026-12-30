use crate::views::*;
use myr::{
    focus::Kind,
    layout::{
        self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, SettingsContract,
        WidgetSettings,
        catalog::{Kind as SettingKind, Setting},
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
        .with_app_settings(app_settings()?))
}

fn history_descriptor() -> Setting {
    Setting::new(
        "showHistory",
        SettingKind::Boolean,
        "Show the history chart",
    )
}

fn panel_settings() -> WidgetSettings {
    WidgetSettings::new(Options::object([("showHistory", true.into())]), |options| {
        let settings: PanelSettings = options.decode()?;
        Ok(MetricSettings {
            show_history: settings.show_history,
            table: None,
        })
    })
    .with_catalog_settings([history_descriptor()])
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
    .with_catalog_settings([history_descriptor()])
    .with_catalog_settings(TableOptions::filter_sort_descriptors())
}

fn app_settings() -> Result<SettingsContract, layout::Error> {
    SettingsContract::typed::<Settings>(Options::default())
        .with_integer(
            "intervalMs",
            1000,
            500..=10_000,
            "Sampling interval in milliseconds",
        )?
        .with_integer("historySeconds", 60, 10..=300, "History length in seconds")
}

#[test]
fn catalog_and_runtime_share_sampling_defaults_and_limits() {
    let app = definition().unwrap();
    let catalog = app.tooling_catalog("Myr Monitor").unwrap();
    let empty = layout::parse("ui.myr", "").unwrap();
    let runtime = app.resolve(&empty.overrides).unwrap();
    let settings = Settings::from_config(&runtime).unwrap();
    assert_eq!((settings.interval_ms, settings.history_seconds), (1000, 60));
    assert_eq!(
        catalog.resolve(&empty).unwrap().app().custom,
        runtime.app().custom.values
    );
    for input in [
        "app { intervalMs: 499 }",
        "app { intervalMs: 10001 }",
        "app { historySeconds: 9 }",
        "app { historySeconds: 301 }",
    ] {
        let document = layout::parse("ui.myr", input).unwrap();
        assert!(app.resolve(&document.overrides).is_err(), "{input}");
        assert!(catalog.resolve(&document).is_err(), "{input}");
    }
}

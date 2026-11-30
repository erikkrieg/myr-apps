use crate::views::*;
use myr::{
    focus::Kind,
    help::HelpPane,
    interaction::CommandDialog,
    layout::{
        self, ApplicationDefinition, Options, PaneCatalog, PaneSpec, SettingsContract,
        WidgetSettings,
    },
    logs::LogPane,
    ratatui::layout::Size,
    table::TableOptions,
};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub interval_ms: u64,
    pub history_seconds: u64,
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

pub fn definition() -> Result<ApplicationDefinition, Box<dyn std::error::Error>> {
    let mut panes = Vec::new();
    for (id, kind, minimum) in [
        (CPU, Kind::Display, Size::new(30, 9)),
        (MEMORY, Kind::Display, Size::new(24, 9)),
        (DISKS, Kind::Rows, Size::new(30, 8)),
        (NETWORK, Kind::Rows, Size::new(30, 9)),
    ] {
        panes.push(PaneSpec {
            name: id.0.to_string().into(),
            id,
            kind,
            minimum,
            widget: if matches!(id, DISKS | NETWORK) {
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
                                ..Default::default()
                            }),
                        })
                    },
                )
            } else {
                WidgetSettings::new(Options::object([("showHistory", true.into())]), |options| {
                    let settings: PanelSettings = options.decode()?;
                    Ok(MetricSettings {
                        show_history: settings.show_history,
                        table: None,
                    })
                })
            },
            defaults: Default::default(),
        });
    }
    panes.push(HelpPane::spec("help", HELP));
    panes.push(CommandDialog::<()>::spec("commands", COMMANDS));
    panes.push(LogPane::spec("logs", LOGS));
    let catalog = PaneCatalog::new(panes)?;
    Ok(layout::parse("app.myr", include_str!("app.myr"))?
        .application(&catalog)?
        .with_app_settings(SettingsContract::new(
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
        )))
}

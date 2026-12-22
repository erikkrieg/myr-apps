use crate::{App, actions, content, views::*};
use myr::{
    focus::PaneId,
    layout::ScreenNavigation,
    screen::{Destination, Route, ScreenCatalog, ScreenDefinition, ScreenId},
    terminal::ConfiguredApplication,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Monitor,
    Processes,
    Process { id: String, pid: u32, name: String },
    Volume(String),
    Interface(String),
}

impl Route for Page {
    fn screen_id(&self) -> ScreenId {
        ScreenId(match self {
            Self::Monitor => "monitor",
            Self::Processes => "processes",
            _ => "details",
        })
    }
}

pub struct Catalog;

impl ScreenCatalog for Catalog {
    type Route = Page;
    // A narrow window can put the originating table in a floating pane.
    type State = Option<PaneId>;

    fn definitions(&self) -> &[ScreenDefinition] {
        &[
            ScreenDefinition {
                id: ScreenId("monitor"),
                name: "monitor",
                description: "System overview",
                parameters: &[],
            },
            ScreenDefinition {
                id: ScreenId("processes"),
                name: "processes",
                description: "Live processes",
                parameters: &[],
            },
            ScreenDefinition {
                id: ScreenId("details"),
                name: "details",
                description: "Inspect a reading",
                parameters: &["selection"],
            },
        ]
    }

    fn load(&self, _: &Page) -> Result<Self::State, String> {
        Ok(None)
    }

    fn title(&self, page: &Page, _: &Self::State) -> String {
        match page {
            Page::Monitor => "Monitor".into(),
            Page::Processes => "Processes".into(),
            Page::Process { pid, .. } => format!("Processes › PID {pid}"),
            Page::Volume(_) => "Disks › Volume".into(),
            Page::Interface(_) => "Network › Interface".into(),
        }
    }

    fn resolve(&self, input: &str, _: &Page) -> Result<Page, String> {
        match input {
            "monitor" => Ok(Page::Monitor),
            "processes" => Ok(Page::Processes),
            _ => Err("Choose monitor or processes".into()),
        }
    }

    fn complete(&self, _: &str, _: &Page) -> Vec<Destination<Page>> {
        Vec::new()
    }
}

impl App {
    pub(super) fn inspect(&mut self, pane: PaneId, row: String) {
        let page = match pane {
            PROCESSES => {
                let Some(process) = self.model.sample.processes.get(&row) else {
                    return;
                };
                Page::Process {
                    id: row,
                    pid: process.pid,
                    name: process.name.clone(),
                }
            }
            DISKS => Page::Volume(row),
            NETWORK => Page::Interface(row),
            _ => return,
        };
        self.navigate(ScreenNavigation::Goto(page));
    }

    pub(super) fn navigate(&mut self, to: ScreenNavigation<Page>) {
        let origin = self.ui.host.floating();
        self.router.current_mut().state = origin;
        self.ui.host.close(&mut self.screens.focus);
        let has_config = self.ui.runtime.path().is_some();
        let result = self.screens.navigate(
            &mut self.router,
            to,
            &Catalog,
            self.ui.runtime.configuration(),
            &self.ui.host,
            |_, screen| actions::screen_setup(screen, has_config),
        );
        match result {
            Ok(true) => {
                self.utility_context = None;
                self.refresh_processes();
                let widgets = content::Widgets {
                    page: self.router.current().route(),
                    logs: &mut self.diagnostics.pane,
                    views: &mut self.views,
                    model: &self.model,
                    history_seconds: self.settings.history_seconds as f64,
                };
                if let Err(error) = self.ui.configure_widgets(&self.screens.screen, widgets) {
                    self.set_error(Some(error.to_string()));
                }
            }
            Ok(false) => (),
            Err(error) => self.set_error(Some(error)),
        }
        if let Some(pane) = self.router.current().state {
            self.focus_pane(pane);
        }
    }

    pub(super) fn refresh_processes(&mut self) {
        if self
            .screens
            .screen
            .layout()
            .panes()
            .iter()
            .any(|p| p.id == PROCESSES)
        {
            self.views.refresh_processes(&self.model.sample);
        }
    }
}

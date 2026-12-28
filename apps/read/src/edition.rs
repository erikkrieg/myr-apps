use crate::{App, config};
use myr::{
    layout::{self, ConfigRuntime, Options},
    terminal::{ConfiguredApplication, Reloadable},
    theme::Theme,
};

const ARCANE: &str = "arcane";

#[derive(Default)]
pub struct Edition {
    previous: Option<String>,
    awaiting_startup: bool,
    preview: Option<Theme>,
}

impl Edition {
    pub fn is_book(&mut self, runtime: &ConfigRuntime) -> bool {
        let session = runtime.session();
        if !session.active() {
            self.preview = None;
            return runtime.configuration().app().theme_name.value == ARCANE;
        }

        // During a picker preview Myr exposes the live palette but keeps the
        // published theme name until acceptance. Look it up once per picker.
        let current = session.theme();
        if self.preview.is_none() {
            self.preview = runtime
                .configuration()
                .theme_choices(current.color)
                .into_iter()
                .find(|choice| choice.name == ARCANE)
                .and_then(|choice| choice.theme.ok());
        }
        self.preview == Some(current)
    }
}

impl App {
    pub fn launch_arcane(&mut self) {
        if !self.ui.runtime.session().graphics().is_available()
            || self.ui.runtime.configuration().app().theme_name.value == ARCANE
        {
            return;
        }
        match self.toggle_arcane() {
            Ok(()) => self.edition.awaiting_startup = self.ui.runtime.path().is_some(),
            Err(error) => self.set_error(Some(error)),
        }
    }

    pub fn after_config_reload(&mut self) {
        // The watcher publishes the startup file a second time. Preserve the
        // temporary CLI choice across that echo only, never later edits.
        if std::mem::take(&mut self.edition.awaiting_startup)
            && self.edition.previous.as_ref()
                == Some(&self.ui.runtime.configuration().app().theme_name.value)
            && let Err(error) = self.toggle_arcane()
        {
            self.set_error(Some(error));
        }
    }

    pub fn toggle_arcane(&mut self) -> Result<(), String> {
        self.edition.awaiting_startup = false;
        let current = &self.ui.runtime.configuration().app().theme_name.value;
        let next = if current == ARCANE {
            self.edition
                .previous
                .as_deref()
                .unwrap_or("catppuccin-mocha")
        } else {
            self.edition.previous = Some(current.clone());
            ARCANE
        };
        let candidate = session_theme(&self.ui.runtime, next).map_err(|e| e.to_string())?;
        self.apply_config(candidate)
    }
}

fn session_theme(
    runtime: &layout::ConfigRuntime,
    name: &str,
) -> Result<layout::Configuration, layout::Error> {
    // CLI and shortcut selections are temporary. Only the theme picker saves preferences.
    let mut overrides = match runtime.path() {
        Some(path) if path.exists() => layout::read(path)?.overrides.clone(),
        _ => layout::Overrides::default(),
    };
    let keys = runtime.configuration().app().navigation_keys.value;
    let patch = Options::object([
        ("theme", Options::new(layout::Value::String(name.into()))),
        (
            "navigationKeys",
            Options::new(layout::Value::String(keys.name().into())),
        ),
    ]);
    overrides
        .app
        .get_or_insert_with(|| Options::default().into())
        .value
        .overlay(&patch, layout::Layer::User);
    config::definition()?.resolve(&overrides)
}

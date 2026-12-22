use myr::logs::{LogEntry, LogPane};
use std::time::Instant;

const RETAINED_ERRORS: usize = 100;

pub struct Diagnostics {
    pub pane: LogPane,
    entries: Vec<LogEntry>,
    next_id: u64,
    started: Instant,
    latest: Option<String>,
}
impl Default for Diagnostics {
    fn default() -> Self {
        Self {
            pane: LogPane::new(vec![]).with_source("Current session · up to 100 errors"),
            entries: vec![],
            next_id: 0,
            started: Instant::now(),
            latest: None,
        }
    }
}
impl Diagnostics {
    pub fn latest(&self) -> Option<&str> {
        self.latest.as_deref()
    }
    pub fn dismiss(&mut self, operations: &[&str]) {
        if self
            .entries
            .first()
            .is_some_and(|entry| operations.contains(&entry.operation.as_str()))
        {
            self.latest = None;
        }
    }
    pub fn record(&mut self, operation: &str, message: impl Into<String>) {
        let message = message.into();
        self.latest = Some(message.clone());
        self.append(operation, message);
    }
    pub fn config_error(&mut self, error: myr::layout::Error) {
        self.append("config", error.to_string());
        self.latest = Some(error.message);
    }
    fn append(&mut self, operation: &str, message: String) {
        if self
            .entries
            .first()
            .is_some_and(|entry| entry.operation == operation && entry.message == message)
        {
            return;
        }
        self.next_id += 1;
        self.entries.insert(
            0,
            LogEntry {
                id: self.next_id.to_string(),
                timestamp: format!("+{:.1}s", self.started.elapsed().as_secs_f64()),
                operation: operation.into(),
                message,
                ..Default::default()
            },
        );
        self.entries.truncate(RETAINED_ERRORS);
        self.pane.update(self.entries.clone(), None);
    }
    pub fn result(&mut self, operation: &str, error: Option<String>) {
        if let Some(error) = error {
            self.record(operation, error);
        } else {
            self.latest = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_are_bounded_and_success_keeps_history() {
        let mut diagnostics = Diagnostics::default();
        for n in 0..120 {
            diagnostics.record("sample", format!("unavailable {n}"));
        }
        diagnostics.record("sample", "unavailable 119");
        assert_eq!(diagnostics.entries.len(), RETAINED_ERRORS);
        assert_eq!(diagnostics.entries[0].id, "120");
        assert_eq!(diagnostics.entries[99].id, "21");
        diagnostics.result("config", None);
        assert_eq!(diagnostics.latest(), None);
        assert_eq!(diagnostics.entries.len(), RETAINED_ERRORS);
    }
}

use crate::{
    App,
    fs::Entry,
    header::PathBar,
    preview,
    views::*,
    worker::{Job, Worker},
};
use myr::{
    Widget, clipboard::Content, focus::PaneId, keys::Action, request::RequestSlot, theme::Role,
};
use std::{io, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Path,
    Relative,
    Name,
    Contents,
    Details,
}

pub const COMMANDS: [(&str, &str, Target); 4] = [
    ("yankPath", "Copy absolute paths", Target::Path),
    (
        "yankRelative",
        "Copy paths relative to the starting directory",
        Target::Relative,
    ),
    ("yankName", "Copy file or directory names", Target::Name),
    (
        "yankContents",
        "Copy focused file contents",
        Target::Contents,
    ),
];

impl Target {
    pub fn resolve(pane: PaneId, action: Action) -> Option<Self> {
        match (pane, action) {
            (FILES | BOOKMARKS, Action::Yank) => Some(Self::Path),
            (PREVIEW, Action::Yank) => Some(Self::Contents),
            (DETAILS, Action::Yank) => Some(Self::Details),
            (FILES | PREVIEW | DETAILS | BOOKMARKS, Action::Custom(name)) => COMMANDS
                .iter()
                .find(|(command, _, _)| name == *command)
                .map(|(_, _, target)| *target)
                .filter(|target| pane != BOOKMARKS || *target != Self::Contents),
            _ => None,
        }
    }

    fn paths(
        self,
        bar: &PathBar,
        paths: impl IntoIterator<Item = impl AsRef<Path>>,
    ) -> Result<String, String> {
        let mut text = String::new();
        for path in paths {
            let path = path.as_ref();
            let relative;
            let value = match self {
                Self::Relative => {
                    relative = bar.relative(path);
                    relative.as_os_str()
                }
                Self::Name => path.file_name().unwrap_or(path.as_os_str()),
                Self::Path => path.as_os_str(),
                Self::Contents | Self::Details => unreachable!(),
            };
            let line = value.to_str().ok_or("Cannot copy a non-UTF-8 path.")?;
            if line.contains(['\n', '\r']) {
                return Err("Cannot copy paths with line breaks.".into());
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
        }
        if text.is_empty() {
            return Err("No paths selected.".into());
        }
        Ok(text)
    }
}

pub struct Yanks {
    reader: Worker<Content, Entry>,
    request: RequestSlot<(PaneId, Entry)>,
    result: Option<Result<&'static str, String>>,
}

impl Yanks {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            reader: Worker::new("file-contents", preview::contents)?,
            request: RequestSlot::default(),
            result: None,
        })
    }

    pub fn dismiss(&mut self) {
        self.result = None;
    }

    pub fn feedback(&self) -> Option<(&str, Role)> {
        if self.request.pending().is_some() {
            return Some(("Copying contents…", Role::Muted));
        }
        Some(match self.result.as_ref()? {
            Ok(label) => (label, Role::Positive),
            Err(message) => (message, Role::Negative),
        })
    }
}

impl App {
    pub fn yank(&mut self, target: Target) {
        self.yanks.request.cancel();
        self.yanks.dismiss();
        let pane = self.active();
        let state = &self.router.current().state;
        let selected = state.selected();
        if target == Target::Contents {
            let Some(entry) = selected else {
                self.yanks.result = Some(Err("Select a file first.".into()));
                return;
            };
            let job = Job {
                visit: self.router.current_id(),
                request: self.yanks.request.begin((pane, entry.clone())),
                path: entry.path.to_path_buf(),
            };
            if let Err(error) = self.yanks.reader.submit(job, entry.clone()) {
                self.yanks.request.cancel();
                self.yanks.result = Some(Err(error));
            }
            return;
        }
        let text = if target == Target::Details {
            selected
                .map(|_| state.details())
                .ok_or_else(|| "Select a file first.".into())
        } else if pane == BOOKMARKS {
            target.paths(
                &self.path_bar,
                self.bookmark_table.session.picker.rows.copy_targets(),
            )
        } else if pane == FILES {
            target.paths(
                &self.path_bar,
                state.files.session.picker.rows.copy_targets(),
            )
        } else {
            target.paths(&self.path_bar, selected.map(|entry| &entry.path))
        };
        self.finish_yank(pane, target, text.map(Content::Text));
    }

    pub fn poll_yanks(&mut self) -> bool {
        while let Ok(reply) = self.yanks.reader.replies.try_recv() {
            let Some((pane, entry)) = self.yanks.request.finish(reply.job.request) else {
                continue;
            };
            let state = &self.router.current().state;
            if self.router.current_id() == reply.job.visit
                && self.active() == pane
                && state.selected() == Some(&entry)
            {
                self.finish_yank(pane, Target::Contents, reply.result);
            }
            return true;
        }
        false
    }

    fn finish_yank(&mut self, pane: PaneId, target: Target, result: Result<Content, String>) {
        self.yanks.result = Some(result.and_then(|content| {
            let regions = match pane {
                FILES if target == Target::Contents => Some(Vec::new()),
                FILES => self.router.current().state.files.copy_regions(),
                BOOKMARKS => self.bookmark_table.copy_regions(),
                _ => None,
            };
            let multiple = matches!(&content, Content::Text(text) if text.contains('\n'));
            let label = match target {
                Target::Contents if matches!(content, Content::Text(_)) => "Copied text",
                Target::Contents => "Copied image",
                Target::Details => "Copied details",
                Target::Name if multiple => "Copied names",
                Target::Name => "Copied name",
                Target::Path | Target::Relative if multiple => "Copied paths",
                Target::Path | Target::Relative => "Copied path",
            };
            self.screens
                .input
                .clipboard()
                .write(pane, content, regions)
                .map(|_| label)
                .map_err(|error| error.to_string())
        }));
    }
}

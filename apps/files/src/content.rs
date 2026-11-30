use crate::views::*;
use myr::{
    focus::{Context, Focus, PaneId},
    help::HelpPane,
    interaction::{ActiveInput, CommandDialog, CommandResult, InputDispatcher, InputResult},
    pane::PaneHost,
    table::TableWidget,
    widget::Event,
};
use std::{path::PathBuf, time::Instant};
pub enum Message {
    Open(PathBuf),
    Action(myr::keys::Action),
    Command(CommandResult<()>),
}
pub enum Content<'a> {
    Table(&'a mut TableWidget<PathBuf>),
    Text(TextContent<'a>),
    Help(&'a mut HelpPane),
    Commands(&'a mut CommandDialog),
}
impl<'a> Content<'a> {
    pub fn select(
        id: PaneId,
        directory: &'a mut DirectoryView,
        bookmarks: &'a mut TableWidget<PathBuf>,
        help: &'a mut HelpPane,
        commands: &'a mut CommandDialog,
    ) -> Self {
        match id {
            HELP => Self::Help(help),
            COMMANDS => Self::Commands(commands),
            BOOKMARKS => Self::Table(bookmarks),
            FILES => Self::Table(&mut directory.files),
            id => Self::Text(TextContent {
                text: "",
                scroll: if id == DETAILS {
                    &mut directory.details_scroll
                } else {
                    &mut directory.preview_scroll
                },
                settings: Default::default(),
                json: false,
                error: false,
            }),
        }
    }
    pub fn context(&self, host: Context) -> Context {
        match self {
            Self::Table(w) => InputDispatcher::context_for(host, w),
            Self::Text(w) => InputDispatcher::context_for(host, w),
            Self::Help(w) => InputDispatcher::context_for(host, w),
            Self::Commands(w) => InputDispatcher::context_for(host, w),
        }
    }
    pub fn active(&self, input: &InputDispatcher, host: Context) -> ActiveInput {
        match self {
            Self::Table(w) => input.active_for(host, w),
            Self::Text(w) => input.active_for(host, w),
            Self::Help(w) => input.active_for(host, w),
            Self::Commands(w) => input.active_for(host, w),
        }
        .expect("Valid browser bindings")
    }
    pub fn event(
        &mut self,
        input: &mut InputDispatcher,
        host: &mut PaneHost<()>,
        focus: &mut Focus,
        event: Event,
    ) -> Result<InputResult<Message>, String> {
        let now = Instant::now();
        match self {
            Self::Table(w) => input
                .event(host, focus, w, event, now)
                .map(|r| r.map_message(Message::Open)),
            Self::Text(w) => input
                .event(host, focus, w, event, now)
                .map(|r| r.map_message(|never| match never {})),
            Self::Help(w) => input
                .event(host, focus, w, event, now)
                .map(|r| r.map_message(Message::Action)),
            Self::Commands(w) => input
                .event(host, focus, w, event, now)
                .map(|r| r.map_message(Message::Command)),
        }
    }
}

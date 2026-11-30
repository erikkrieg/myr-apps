use crate::views::*;
use myr::{
    focus::PaneId,
    help::HelpPane,
    interaction::{CommandDialog, CommandResult},
    table::TableWidget,
    widget::WidgetRef,
};
use std::path::PathBuf;
pub enum Message {
    Open(PathBuf),
    Action(myr::keys::Action),
    Command(CommandResult<()>),
}
pub fn select<'a>(
    id: PaneId,
    directory: &'a mut DirectoryView,
    bookmarks: &'a mut TableWidget<PathBuf>,
    help: &'a mut HelpPane,
    commands: &'a mut CommandDialog,
) -> WidgetRef<'a, Message> {
    match id {
        HELP => WidgetRef::new(help, Message::Action),
        COMMANDS => WidgetRef::new(commands, Message::Command),
        BOOKMARKS => WidgetRef::new(bookmarks, Message::Open),
        FILES => WidgetRef::new(&mut directory.files, Message::Open),
        id => WidgetRef::new(
            TextContent {
                text: "",
                scroll: if id == DETAILS {
                    &mut directory.details_scroll
                } else {
                    &mut directory.preview_scroll
                },
                settings: Default::default(),
                json: false,
                error: false,
            },
            |never| match never {},
        ),
    }
}

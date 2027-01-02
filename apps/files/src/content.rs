use crate::{header::PathBar, routes::Directory, views::*, yank};
use myr::{
    actions::Availability,
    focus::{Context, Mode, PaneId},
    history::HistoryResult,
    keys::Action,
    layout::PaneWidgets,
    loading::LoadStatus,
    navigation::HistoryEntryId,
    pane::{Footer, Pane, PaneRender},
    table::TableWidget,
    theme::{InterfaceStyle, Role},
    widget::WidgetRef,
};
use std::{borrow::Cow, path::PathBuf, time::Instant};

pub enum Message {
    Open(PathBuf),
    History(HistoryResult<HistoryEntryId>),
}

pub struct Widgets<'a> {
    pub directory: &'a Directory,
    pub state: &'a mut DirectoryView,
    pub path_bar: &'a mut PathBar,
    pub graphics: bool,
    pub bookmarks: &'a mut TableWidget<PathBuf>,
    pub history: &'a mut crate::history::Visits,
}

impl PaneWidgets for Widgets<'_> {
    type Message = Message;

    fn configure_when_omitted(&self, id: PaneId) -> bool {
        matches!(id, FILES | BOOKMARKS | HISTORY)
    }

    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        |context, action| {
            if let Action::Custom(name) = action
                && yank::COMMANDS
                    .iter()
                    .any(|(command, _, _)| name == *command)
                && yank::Target::resolve(context.pane, action).is_none()
            {
                return Availability::Unavailable;
            }
            Availability::Available
        }
    }

    fn action_label(&self, context: Context, action: Action) -> Option<Cow<'static, str>> {
        let label = match (context.pane, action) {
            (FILES, Action::Accept) if context.mode == Mode::Normal => {
                "Enter directory or open file with default app"
            }
            (FILES | BOOKMARKS, Action::Yank) => "Copy absolute paths",
            (PREVIEW, Action::Yank) => "Copy original file contents",
            (DETAILS, Action::Yank) => "Copy full details",
            _ => return None,
        };
        Some(label.into())
    }

    fn decorate<'a>(&mut self, render: PaneRender, mut pane: Pane<'a>) -> Pane<'a> {
        let PaneRender { id, presentation } = render;
        let theme = presentation.theme;
        let state = &self.state;
        let status = match id {
            FILES => LoadStatus::for_resource(&state.listing),
            PREVIEW => LoadStatus::for_resource(&state.preview),
            _ => None,
        };
        if theme.interface_style() != InterfaceStyle::Classic
            && let Some(entry) = state.selected()
        {
            let rows = state.files.rows();
            pane = match id {
                FILES => pane.summary(format!("{}/{}", rows.cursor() + 1, rows.ids().len())),
                PREVIEW => pane.summary(entry.name.clone()),
                DETAILS => pane.summary(entry.format_label()),
                _ => pane,
            };
        }
        if let Some(status) = status {
            pane = pane.title_right(status.line(Instant::now(), theme));
        }
        match id {
            FILES => {
                let row = pane.controls_area(presentation.area);
                pane = pane.controls(self.path_bar.line(&self.directory.0, row, theme));
                if let Some(error) = state.listing.error() {
                    pane = pane.footer(Footer::new(theme.line(error.to_owned(), Role::Negative)));
                }
            }
            #[cfg(feature = "kitty")]
            PREVIEW if self.graphics => {
                if let Some(crate::preview::Preview::Image(picture)) = state.preview.value()
                    && picture.pixels.is_some()
                {
                    pane = pane.title_right(theme.line(picture.label.clone(), Role::Muted));
                }
            }
            _ => {}
        }
        pane
    }

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            HISTORY => WidgetRef::retained(self.history, Message::History),
            BOOKMARKS => WidgetRef::retained(self.bookmarks, Message::Open),
            FILES => WidgetRef::retained(&mut self.state.files, |path| {
                Message::Open(path.to_path_buf())
            }),
            id => self.state.content(id, self.graphics, self.path_bar),
        }
    }
}

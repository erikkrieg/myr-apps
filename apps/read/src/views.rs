use crate::{
    library::{Entry, Source},
    reader::Reader,
};
use myr::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    interaction::{UtilityMessage, UtilityPanes},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        widgets::{Paragraph, Wrap},
    },
    table::{Column, Direction, Table, TableOptions, TableSession, TableWidget},
    theme::Role,
    widget::{View, WidgetRef},
};
pub const DOCUMENTS: PaneId = PaneId("documents");
pub const GUIDE: PaneId = PaneId("guide");
pub const PAGE: PaneId = PaneId("page");
pub const CONTENTS: PaneId = PaneId("contents");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub enum Body {
    Library(Box<TableWidget<Source>>),
    Reader(Reader),
}
pub struct Visit {
    pub body: Body,
    pub contents: TableWidget<usize>,
}
impl Visit {
    pub fn library(entries: &[Entry]) -> Self {
        let table = Table::new(
            vec![
                Column::text("Document", |e: &Entry| e.label.clone().into())
                    .sort_by(|e| e.label.to_lowercase())
                    .default_sort(Direction::Ascending),
            ],
            entries
                .iter()
                .map(|e| (e.source.clone(), e.clone()))
                .collect(),
            None,
        )
        .unwrap();
        let picker = Picker::new(
            entries
                .iter()
                .map(|e| Item::new(e.source.clone(), e.label.clone(), "Markdown document"))
                .collect(),
        )
        .unwrap();
        Self {
            body: Body::Library(Box::new(
                TableWidget::new(TableSession::new(table, picker).unwrap())
                    .with_empty_message("No Markdown documents in this directory."),
            )),
            contents: contents(&[]),
        }
    }
    pub fn reader(reader: Reader) -> Self {
        let headings: Vec<_> = reader
            .document
            .headings
            .iter()
            .map(|h| h.title.clone())
            .collect();
        Self {
            contents: contents(&headings),
            body: Body::Reader(reader),
        }
    }
    pub fn prepare_settings(
        &self,
        screen: &myr::layout::ResolvedScreen,
    ) -> Result<impl FnOnce(&mut Self) + use<>, myr::layout::Error> {
        enum BodySettings {
            Library(TableOptions),
            Reader(crate::reader::Settings),
        }
        let body = match &self.body {
            Body::Library(table) => {
                BodySettings::Library(*screen.prepare_widget(DOCUMENTS, table.as_ref())?)
            }
            Body::Reader(reader) => BodySettings::Reader(*screen.prepare_widget(PAGE, reader)?),
        };
        let contents = *screen.prepare_widget(CONTENTS, &self.contents)?;
        Ok(move |visit: &mut Self| {
            match (&mut visit.body, body) {
                (Body::Library(table), BodySettings::Library(settings)) => {
                    table.configure(&settings)
                }
                (Body::Reader(reader), BodySettings::Reader(settings)) => {
                    reader.configure(&settings)
                }
                _ => unreachable!("Settings belong to the same retained visit"),
            }
            visit.contents.configure(&contents);
        })
    }
    pub fn configure(
        &mut self,
        screen: &myr::layout::ResolvedScreen,
    ) -> Result<(), myr::layout::Error> {
        let apply = self.prepare_settings(screen)?;
        apply(self);
        Ok(())
    }
    pub fn page(&self) -> Option<&Reader> {
        if let Body::Reader(r) = &self.body {
            Some(r)
        } else {
            None
        }
    }
    pub fn page_mut(&mut self) -> Option<&mut Reader> {
        if let Body::Reader(r) = &mut self.body {
            Some(r)
        } else {
            None
        }
    }
}
fn contents(headings: &[String]) -> TableWidget<usize> {
    let table = Table::new(
        vec![Column::text("Heading", |s: &String| s.clone().into()).unsortable()],
        headings
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s.clone()))
            .collect(),
        None,
    )
    .unwrap();
    let picker = Picker::new(
        headings
            .iter()
            .enumerate()
            .map(|(i, s)| Item::new(i, s.clone(), "Jump to heading"))
            .collect(),
    )
    .unwrap();
    let mut widget = TableWidget::new(TableSession::new(table, picker).unwrap())
        .with_empty_message("This document has no headings.");
    widget.configure(&TableOptions {
        filtering: true,
        sorting: false,
        activate: true,
        ..Default::default()
    });
    widget
}
pub struct Guide;
impl Widget for Guide {
    type Settings = ();
    type Message = std::convert::Infallible;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            kind: Kind::Display,
            mode: Mode::Normal,
        })
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let lines = vec![
            view.theme
                .line("Read a page. Follow a trail.", Role::Accent),
            view.theme.line("", Role::Text),
            view.theme
                .line("Enter the document list, then open a book.", Role::Text),
            view.theme.line("", Role::Text),
            view.theme.line("h/l · Turn pages", Role::Accent2),
            view.theme.line("Enter · Focus links", Role::Text),
            view.theme.line("hjkl · Select a link", Role::Text),
            view.theme.line("Enter · Follow it", Role::Text),
            view.theme
                .line("Esc · Leave links; then library", Role::Text),
            view.theme.line("", Role::Text),
            view.theme
                .line("Ctrl-o/Ctrl-f · Back/forward", Role::Accent3),
            view.theme.line("c · Contents", Role::Text),
            view.theme.line(":theme · Change the palette", Role::Text),
        ];
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), view.area);
    }
}
pub enum Message {
    Open(Source),
    Link(String),
    Heading(usize),
    Utility(UtilityMessage),
}
pub fn select<'a>(
    id: PaneId,
    visit: &'a mut Visit,
    utilities: &'a mut UtilityPanes,
) -> WidgetRef<'a, Message> {
    if let Some(widget) = utilities.widget(id) {
        return WidgetRef::new(widget, Message::Utility);
    }
    if id == CONTENTS {
        return WidgetRef::new(&mut visit.contents, Message::Heading);
    }
    match (&mut visit.body, id) {
        (Body::Library(table), DOCUMENTS) => WidgetRef::new(table.as_mut(), Message::Open),
        (Body::Reader(reader), PAGE) => WidgetRef::new(reader, Message::Link),
        _ => WidgetRef::new(Guide, |never| match never {}),
    }
}

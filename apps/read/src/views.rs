use crate::{
    document::{Document, Heading},
    library::{Entry, Source},
    reader::Reader,
};
use myr::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    layout::PaneWidgets,
    picker::{Item, Picker},
    render::{Frame, Paragraph, Wrap},
    table::{Column, Direction, Table, TableOptions, TableSession, TableWidget},
    theme::Role,
    widget::{View, WidgetRef},
};
use std::sync::Arc;
pub const DOCUMENTS: PaneId = PaneId("documents");
pub const GUIDE: PaneId = PaneId("guide");
pub const PAGE: PaneId = PaneId("page");
pub const CONTENTS: PaneId = PaneId("contents");
pub const HELP: PaneId = PaneId("help");
pub const COMMANDS: PaneId = PaneId("commands");
pub enum Body {
    Library(Box<TableWidget<Source>>),
    Reader(Box<Reader>),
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
        Self {
            contents: contents(&reader.document.headings),
            body: Body::Reader(Box::new(reader)),
        }
    }
    pub fn reload(&mut self, document: &Arc<Document>) {
        let Body::Reader(reader) = &mut self.body else {
            return;
        };
        if Arc::ptr_eq(&reader.document, document) {
            return;
        }
        if reader.document.headings != document.headings {
            let (table, items) = heading_rows(&document.headings);
            self.contents
                .replace_items(table, items)
                .expect("Each heading has a unique index and a matching row");
        }
        reader.reload(document.clone());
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
            Body::Reader(reader) => {
                BodySettings::Reader(*screen.prepare_widget(PAGE, reader.as_ref())?)
            }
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
fn heading_rows(headings: &[Heading]) -> (Table<usize>, Vec<Item<usize>>) {
    let table = Table::new(
        vec![Column::text("Heading", |s: &String| s.clone().into()).unsortable()],
        headings
            .iter()
            .enumerate()
            .map(|(i, h)| (i, h.title.clone()))
            .collect(),
        None,
    )
    .unwrap();
    let items = headings
        .iter()
        .enumerate()
        .map(|(i, h)| Item::new(i, h.title.clone(), "Jump to heading"))
        .collect();
    (table, items)
}
fn contents(headings: &[Heading]) -> TableWidget<usize> {
    let (table, items) = heading_rows(headings);
    let picker = Picker::new(items).unwrap();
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
                .line("Press ? for the current controls.", Role::Text),
            view.theme.line("", Role::Text),
            view.theme.line("h/l · Previous/next page", Role::Accent2),
            view.theme.line("n/N · Next/previous link", Role::Text),
            view.theme.line("Enter · Follow selected link", Role::Text),
            view.theme.line("b · Library", Role::Text),
            view.theme.line("", Role::Text),
            view.theme.line("Esc · Back", Role::Accent3),
            view.theme.line("c · Contents", Role::Text),
            view.theme.line(":theme · Choose a theme", Role::Text),
        ];
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), view.area);
    }
}
pub enum Message {
    Open(Source),
    Link(String),
    Heading(usize),
}
impl PaneWidgets for Visit {
    type Message = Message;
    #[cfg(feature = "kitty")]
    fn decorate<'a>(
        &mut self,
        render: myr::pane::PaneRender,
        pane: myr::pane::Pane<'a>,
    ) -> myr::pane::Pane<'a> {
        if render.id == PAGE && self.page().is_some_and(|r| r.book.is_some()) {
            pane.with_title("").borderless()
        } else {
            pane
        }
    }

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        if id == CONTENTS {
            return WidgetRef::new(&mut self.contents, Message::Heading);
        }
        match (&mut self.body, id) {
            (Body::Library(table), DOCUMENTS) => WidgetRef::new(table.as_mut(), Message::Open),
            (Body::Reader(reader), PAGE) => WidgetRef::new(reader.as_mut(), Message::Link),
            _ => WidgetRef::new(Guide, |never| match never {}),
        }
    }
}

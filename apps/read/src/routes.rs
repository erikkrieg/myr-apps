use crate::{
    library::{Library, Source},
    reader::Reader,
    views::Visit,
};
use myr::screen::{Destination, Route, ScreenCatalog, ScreenDefinition, ScreenId};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Library,
    Document(Source, String),
}
impl Route for Location {
    fn screen_id(&self) -> ScreenId {
        match self {
            Self::Library => ScreenId("library"),
            Self::Document(..) => ScreenId("reader"),
        }
    }
}
impl ScreenCatalog for Library {
    type Route = Location;
    type State = Visit;
    fn definitions(&self) -> &[ScreenDefinition] {
        &[
            ScreenDefinition {
                id: ScreenId("library"),
                name: "library",
                description: "Browse Markdown documents",
                parameters: &[],
            },
            ScreenDefinition {
                id: ScreenId("reader"),
                name: "reader",
                description: "Read a document",
                parameters: &["document"],
            },
        ]
    }
    fn load(&self, route: &Location) -> Result<Visit, String> {
        match route {
            Location::Library => Ok(Visit::library(&self.entries)),
            Location::Document(source, fragment) => {
                let doc = self.load(source)?;
                let anchor = doc.anchor(fragment)?;
                Ok(Visit::reader(Reader::new(doc, anchor)))
            }
        }
    }
    fn parent(&self, route: &Location) -> Option<Location> {
        if matches!(route, Location::Document(..)) {
            Some(Location::Library)
        } else {
            None
        }
    }
    fn title(&self, _: &Location, state: &Visit) -> String {
        state
            .page()
            .map_or("library".into(), |r| r.document.title.clone())
    }
    fn resolve(&self, input: &str, _: &Location) -> Result<Location, String> {
        if input == "library" {
            return Ok(Location::Library);
        }
        self.entries
            .iter()
            .find(|e| e.label == input)
            .map(|e| Location::Document(e.source.clone(), String::new()))
            .ok_or("Document not in library".into())
    }
    fn complete(&self, _: &str, _: &Location) -> Vec<Destination<Location>> {
        vec![]
    }
}

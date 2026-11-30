use crate::{fs, views::DirectoryView};
use myr::screen::{Destination, Route, ScreenCatalog, ScreenDefinition, ScreenId};
use std::path::{Component, Path, PathBuf};
#[derive(Clone, PartialEq, Eq)]
pub struct Directory(pub PathBuf);
impl Route for Directory {
    fn screen_id(&self) -> ScreenId {
        ScreenId("browser")
    }
}
pub struct Catalog;
impl ScreenCatalog for Catalog {
    type Route = Directory;
    type State = DirectoryView;
    fn definitions(&self) -> &[ScreenDefinition] {
        &[ScreenDefinition {
            id: ScreenId("browser"),
            name: "directory",
            description: "Browse a directory",
            parameters: &["path"],
        }]
    }
    fn load(&self, _: &Directory) -> Result<DirectoryView, String> {
        Ok(DirectoryView::default())
    }
    fn parent(&self, route: &Directory) -> Option<Directory> {
        route.0.parent().map(|p| Directory(p.to_owned()))
    }
    fn title(&self, route: &Directory, _: &DirectoryView) -> String {
        fs::path_label(&route.0)
    }
    fn resolve(&self, input: &str, current: &Directory) -> Result<Directory, String> {
        let value = input.strip_prefix("directory ").unwrap_or(input).trim();
        if value.is_empty() {
            return Err("Provide a directory path".into());
        }
        let path = PathBuf::from(value);
        Ok(Directory(logical_path(&if path.is_absolute() {
            path
        } else {
            current.0.join(path)
        })))
    }
    fn complete(&self, _: &str, _: &Directory) -> Vec<Destination<Directory>> {
        vec![]
    }
}

fn logical_path(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => (),
            Component::ParentDir => {
                result.pop();
            }
            part => result.push(part.as_os_str()),
        }
    }
    result
}

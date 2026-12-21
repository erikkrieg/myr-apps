use crate::fs::open_regular;
use myr_app_syntax::Highlighter;
use std::{fs, io::Read, path::Path};

pub(super) fn load(directory: Option<&Path>) -> Highlighter {
    let Some(entries) = directory.and_then(|dir| fs::read_dir(dir).ok()) else {
        return Highlighter::default();
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sublime-syntax"))
        .collect();
    paths.sort();
    Highlighter::with_definitions(paths.iter().filter_map(|path| definition(path)))
}

fn definition(path: &Path) -> Option<(String, String)> {
    const LIMIT: u64 = 1024 * 1024;
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut yaml = String::new();
    open_regular(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_string(&mut yaml)
        .ok()?;
    if yaml.len() as u64 > LIMIT {
        return None;
    }
    Some((path.file_stem()?.to_string_lossy().into_owned(), yaml))
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::theme::{BuiltinTheme, Role, Theme};

    #[test]
    fn only_configured_grammars_override_bundled_and_native_syntaxes() {
        let dir = tempfile::tempdir().unwrap();
        let definition = "name: Sample\nfile_extensions: [rs, json5, demo]\nscope: source.demo\ncontexts:\n  main:\n    - match: apple\n      scope: constant.numeric.demo\n";
        fs::write(dir.path().join("Sample.sublime-syntax"), definition).unwrap();
        fs::write(dir.path().join("Other.sublime-syntax"), "bad yaml [").unwrap();
        fs::write(
            dir.path().join("Bad.sublime-syntax"),
            format!("first_line_match: '['\n{definition}"),
        )
        .unwrap();
        let theme = Theme::builtin(BuiltinTheme::Lavender, true);
        let custom = load(Some(dir.path()));
        for name in ["a.rs", "a.json5", "a.demo"] {
            let line = custom.lines(Path::new(name), "apple")[0].resolve(theme);
            assert_eq!(line.spans[0].style, theme.style(Role::CodeNumber));
        }
        let plain = load(None).lines(Path::new("a.demo"), "apple")[0].resolve(theme);
        assert_eq!(plain.spans[0].style, theme.style(Role::Text));
    }
}

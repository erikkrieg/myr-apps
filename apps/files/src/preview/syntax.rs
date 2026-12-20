use super::plain_lines;
use crate::fs::open_regular;
use myr::{text::SemanticLine, theme::Role};
use std::{fs, io::Read, path::Path, sync::LazyLock};
use syntect::{
    dumps::from_uncompressed_data,
    easy::ScopeRegionIterator,
    parsing::{ParseState, Regex, Scope, ScopeStack, SyntaxDefinition, SyntaxReference, SyntaxSet},
};

#[cfg(test)]
mod tests;

const BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/syntaxes.packdump"));
const MAX_LINE_BYTES: usize = 4096;

pub(super) struct Highlighter {
    set: SyntaxSet,
    bundled: usize,
}

impl Highlighter {
    pub fn new(directory: Option<&Path>) -> Self {
        let mut set: SyntaxSet = from_uncompressed_data(BUNDLE).expect("embedded syntax set");
        let bundled = set.syntaxes().len();
        let extras = directory.map(user_definitions).unwrap_or_default();
        if !extras.is_empty() {
            let mut builder = set.into_builder();
            for definition in extras {
                builder.add(definition);
            }
            set = builder.build();
        }
        Self { set, bundled }
    }

    pub fn lines(&self, path: &Path, text: &str) -> Vec<SemanticLine> {
        // A single minified line can dominate the preview worker's time.
        if text.lines().any(|line| line.len() > MAX_LINE_BYTES) {
            return plain_lines(text);
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let syntax = match self.custom(name, &extension) {
            Some(syntax) => Some(syntax),
            None => match extension.as_str() {
                "myr" => return myr_lines(text),
                "json" | "json5" => return myr::json5::semantic(text),
                "mjs" | "cjs" => self.set.find_syntax_by_extension("js"),
                _ => self
                    .set
                    .find_syntax_by_extension(name)
                    .or_else(|| self.set.find_syntax_by_extension(&extension))
                    .or_else(|| self.set.find_syntax_by_first_line(text.lines().next()?)),
            },
        };
        syntax
            .and_then(|syntax| self.parse(syntax, text))
            .unwrap_or_else(|| plain_lines(text))
    }

    fn custom(&self, name: &str, extension: &str) -> Option<&SyntaxReference> {
        self.set.syntaxes()[self.bundled..]
            .iter()
            .rev()
            .find(|syntax| {
                syntax.file_extensions.iter().any(|key| {
                    key.eq_ignore_ascii_case(name) || key.eq_ignore_ascii_case(extension)
                })
            })
    }

    fn parse(&self, syntax: &SyntaxReference, text: &str) -> Option<Vec<SemanticLine>> {
        let mut state = ParseState::new(syntax);
        let mut stack = ScopeStack::new();
        let mut lines = Vec::new();
        for source in text.split_inclusive('\n') {
            let ops = state.parse_line(source, &self.set).ok()?;
            let mut line = SemanticLine::default();
            for (region, op) in ScopeRegionIterator::new(&ops, source) {
                stack.apply(op).ok()?;
                let part = region.trim_end_matches('\n');
                if !part.is_empty() {
                    line.push(part.to_owned().into(), role(stack.as_slice()));
                }
            }
            lines.push(line);
        }
        if text.ends_with('\n') {
            lines.push(SemanticLine::default());
        }
        Some(lines)
    }
}

fn user_definitions(directory: &Path) -> Vec<SyntaxDefinition> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sublime-syntax"))
        .collect();
    paths.sort();
    paths.iter().filter_map(|path| definition(path)).collect()
}

fn definition(path: &Path) -> Option<SyntaxDefinition> {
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
    let name = path.file_stem()?.to_str();
    let syntax = SyntaxDefinition::load_from_str(&yaml, true, name).ok()?;
    // Syntect compiles the first-line rule lazily, outside the YAML loader.
    if let Some(pattern) = &syntax.first_line_match
        && Regex::try_compile(pattern).is_some()
    {
        return None;
    }
    Some(syntax)
}

fn role(stack: &[Scope]) -> Role {
    static ROLES: LazyLock<Vec<(Scope, Role)>> = LazyLock::new(|| {
        [
            ("comment", Role::Muted),
            ("string", Role::CodeString),
            ("constant.numeric", Role::CodeNumber),
            ("constant", Role::CodeLiteral),
            ("keyword.operator", Role::Accent2),
            ("keyword", Role::Accent),
            ("storage", Role::Accent),
            ("entity.name.section.markdown", Role::Accent),
            ("entity.name.type", Role::Accent3),
            ("entity", Role::CodeKey),
            ("support", Role::Accent3),
            ("variable.language", Role::CodeLiteral),
            ("variable.function", Role::CodeKey),
            ("variable.type", Role::Accent3),
            ("variable.parameter", Role::Accent4),
            ("markup.heading", Role::Accent),
            ("markup.bold", Role::Strong),
            ("markup.raw", Role::CodeString),
            ("markup.underline.link", Role::CodeKey),
            ("markup.inserted", Role::Positive),
            ("markup.deleted", Role::Negative),
            ("invalid", Role::Negative),
        ]
        .map(|(scope, role)| (Scope::new(scope).unwrap(), role))
        .into()
    });
    stack
        .iter()
        .rev()
        .find_map(|&scope| ROLES.iter().find(|(prefix, _)| prefix.is_prefix_of(scope)))
        .map_or(Role::Text, |&(_, role)| role)
}

fn myr_lines(text: &str) -> Vec<SemanticLine> {
    use myr_language::syntax::{Kind, tokens};
    let mut lines = Vec::new();
    let mut line = SemanticLine::default();
    for token in tokens(text) {
        let value = token.text(text);
        let role = match token.kind {
            Kind::BlockComment | Kind::LineComment => Role::Muted,
            Kind::Quoted => Role::CodeString,
            Kind::Word => match value {
                "app" | "pane" | "screen" | "cols" | "rows" => Role::Accent,
                "true" | "false" | "null" => Role::CodeLiteral,
                _ if value.parse::<f64>().is_ok() => Role::CodeNumber,
                _ => Role::CodeKey,
            },
            Kind::Whitespace | Kind::Symbol => Role::Text,
        };
        for (index, part) in value.split('\n').enumerate() {
            if index > 0 {
                lines.push(std::mem::take(&mut line));
            }
            if !part.is_empty() {
                line.push(part.to_owned().into(), role);
            }
        }
    }
    lines.push(line);
    lines
}

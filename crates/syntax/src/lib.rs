use myr::{text::SemanticLine, theme::Role};
use std::{path::Path, sync::LazyLock};
use syntect::{
    dumps::from_uncompressed_data,
    easy::ScopeRegionIterator,
    parsing::{ParseState, Regex, Scope, ScopeStack, SyntaxDefinition, SyntaxReference, SyntaxSet},
};

#[cfg(test)]
mod tests;

const BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/syntaxes.packdump"));
const MAX_LINE_BYTES: usize = 4096;

pub struct Highlighter {
    set: SyntaxSet,
    bundled: usize,
}

impl Default for Highlighter {
    fn default() -> Self {
        Self::with_definitions([])
    }
}

impl Highlighter {
    pub fn with_definitions(sources: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut set: SyntaxSet = from_uncompressed_data(BUNDLE).expect("embedded syntax set");
        let bundled = set.syntaxes().len();
        let extras: Vec<_> = sources
            .into_iter()
            .filter_map(|(name, yaml)| definition(&name, &yaml))
            .collect();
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
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        self.highlight(name, extension, text, || {
            self.set
                .find_syntax_by_extension(name)
                .or_else(|| self.set.find_syntax_by_extension(extension))
                .or_else(|| self.set.find_syntax_by_first_line(text.lines().next()?))
        })
        .unwrap_or_else(|| plain_lines(text))
    }

    pub fn fence(&self, info: &str, text: &str) -> Option<Vec<SemanticLine>> {
        let tag = info.split_whitespace().next()?.split(',').next()?;
        let language = match tag.to_ascii_lowercase().as_str() {
            "shell" => "sh",
            "js" | "javascript" => "js",
            "ts" | "typescript" => "ts",
            "text" | "txt" | "plaintext" | "" => return None,
            _ => tag,
        };
        self.highlight(language, language, text, || {
            self.set.find_syntax_by_token(language)
        })
    }

    fn highlight<'a>(
        &'a self,
        name: &str,
        language: &str,
        text: &str,
        lookup: impl FnOnce() -> Option<&'a SyntaxReference>,
    ) -> Option<Vec<SemanticLine>> {
        // One minified line can dominate the cost of a preview.
        if text.lines().any(|line| line.len() > MAX_LINE_BYTES) {
            return None;
        }
        let syntax = match self.custom(name, language) {
            Some(syntax) => syntax,
            None => match language.to_ascii_lowercase().as_str() {
                "myr" => return Some(myr_lines(text)),
                "json" | "json5" => return Some(myr::json5::semantic(text)),
                "mjs" | "cjs" => self.set.find_syntax_by_extension("js")?,
                _ => lookup()?,
            },
        };
        self.parse(syntax, text)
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
            let parsed = state.parse_line(source, &self.set).ok()?;
            let mut line = SemanticLine::default();
            for (region, op) in ScopeRegionIterator::new(&parsed.ops, source) {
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

pub fn plain_lines(text: &str) -> Vec<SemanticLine> {
    text.lines()
        .map(|line| SemanticLine::new(line.to_owned(), Role::Text))
        .collect()
}

fn definition(name: &str, yaml: &str) -> Option<SyntaxDefinition> {
    let syntax = SyntaxDefinition::load_from_str(yaml, true, Some(name)).ok()?;
    // Syntect compiles the first-line rule lazily, outside the YAML loader.
    if let Some(pattern) = &syntax.first_line_match
        && Regex::try_compile(pattern).is_some()
    {
        return None;
    }
    Some(syntax)
}

fn role(stack: &[Scope]) -> Role {
    static SECTION: LazyLock<Scope> =
        LazyLock::new(|| Scope::new("entity.name.section.markdown").unwrap());
    static ROLES: LazyLock<Vec<(Scope, Role)>> = LazyLock::new(|| {
        [
            ("comment", Role::Muted),
            ("string", Role::CodeString),
            ("constant.numeric", Role::CodeNumber),
            ("constant", Role::CodeLiteral),
            ("keyword.operator", Role::Accent2),
            ("keyword", Role::Accent),
            ("storage", Role::Accent),
            ("punctuation.definition.list_item.markdown", Role::Accent3),
            ("entity.name.type", Role::Accent3),
            ("entity", Role::CodeKey),
            ("support", Role::Accent3),
            ("variable.language", Role::CodeLiteral),
            ("variable.function", Role::CodeKey),
            ("variable.type", Role::Accent3),
            ("variable.parameter", Role::Accent4),
            ("markup.heading.1.markdown", Role::Accent2),
            ("markup.heading", Role::Accent4),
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
        // The enclosing heading scope carries the level. The section name would mask it.
        .filter(|&&scope| scope != *SECTION)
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

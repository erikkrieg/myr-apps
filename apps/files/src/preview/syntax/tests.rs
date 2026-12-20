use super::*;
use myr::theme::{BuiltinTheme, Theme};

fn styled(line: &SemanticLine, token: &str, role: Role) {
    for theme in [BuiltinTheme::Lavender, BuiltinTheme::Dracula] {
        let theme = Theme::builtin(theme, true);
        let spans = line.resolve(theme).spans;
        assert!(
            spans
                .iter()
                .any(|span| span.content.contains(token) && span.style == theme.style(role)),
            "expected {token:?} in {role:?}, got {spans:?}",
        );
    }
}

#[test]
fn file_types_use_the_active_theme_without_changing_text() {
    let syntax = Highlighter::new(None);
    for (file, source, token, role) in [
        ("example.rs", "pub fn main() {}", "main", Role::CodeKey),
        ("index.html", "<abbr>hello</abbr>", "abbr", Role::CodeKey),
        ("site.css", "p { color: red; }", "color", Role::Accent3),
        ("script.js", "const n = 42;", "42", Role::CodeNumber),
        ("module.mjs", "let n = 42;", "42", Role::CodeNumber),
        ("main.go", "package main // hello", "hello", Role::Muted),
        ("main.py", "print('hi')", "hi", Role::CodeString),
        ("install.bash", "echo 'ok'", "ok", Role::CodeString),
        (".zshrc", "setopt EXTENDED_GLOB", "setopt", Role::Accent3),
        (
            "script.zsh",
            "autoload -Uz compinit",
            "autoload",
            Role::Accent3,
        ),
        (
            "script",
            "#!/usr/bin/env zsh\nzstyle ':a' b c",
            "zstyle",
            Role::Accent3,
        ),
        (
            "types.ts",
            "interface User { id: number }",
            "User",
            Role::Accent3,
        ),
        (
            "view.tsx",
            "const a = <Box size={1} />;",
            "Box",
            Role::CodeKey,
        ),
        ("view.jsx", "<i lang=\"en\">hi</i>", "lang", Role::CodeKey),
        (
            "Cargo.toml",
            "package.edition = \"2024\"",
            "edition",
            Role::CodeKey,
        ),
        ("Cargo.lock", "version = 4", "4", Role::CodeNumber),
        (
            "flake.nix",
            "{ outputs = { self }: {}; }",
            "outputs",
            Role::CodeKey,
        ),
        (
            "ui.myr",
            "pane preview { wrap: true }",
            "wrap",
            Role::CodeKey,
        ),
        ("settings.json5", "{ 'leaf': '茶' }", "茶", Role::CodeString),
        ("README.md", "# Hello", "Hello", Role::Accent),
        ("data.yml", "a: true", "true", Role::CodeLiteral),
    ] {
        let lines = syntax.lines(Path::new(file), source);
        assert_eq!(
            lines
                .iter()
                .map(SemanticLine::plain_text)
                .collect::<Vec<_>>()
                .join("\n"),
            source,
            "{file}"
        );
        styled(lines.last().unwrap(), token, role);
    }
}

#[test]
fn typescript_inside_jsx_keeps_quoted_text_and_nested_tags_distinct() {
    let syntax = Highlighter::new(None);
    let lines = syntax.lines(
        Path::new("view.tsx"),
        "function Page(n: number) {\n  return <Box value={n + 42}><Label text=\"ok\" /></Box>\n}\nconst label = '<Button />'; // note",
    );
    styled(&lines[0], "number", Role::Accent3);
    styled(&lines[1], "Box", Role::CodeKey);
    styled(&lines[1], "42", Role::CodeNumber);
    styled(&lines[1], "Label", Role::CodeKey);
    styled(&lines[1], "ok", Role::CodeString);
    styled(&lines[3], "Button", Role::CodeString);
    styled(&lines[3], "note", Role::Muted);
}

#[test]
fn custom_rules_override_both_native_and_bundled_syntaxes_and_ignore_broken_neighbors() {
    let dir = tempfile::tempdir().unwrap();
    let definition = "name: Sample\nfile_extensions: [rs, json5, demo]\nscope: source.demo\ncontexts:\n  main:\n    - match: apple\n      scope: constant.numeric.demo\n";
    fs::write(dir.path().join("Sample.sublime-syntax"), definition).unwrap();
    fs::write(dir.path().join("Other.sublime-syntax"), "bad yaml [").unwrap();
    fs::write(
        dir.path().join("Bad.sublime-syntax"),
        format!("first_line_match: '['\n{definition}"),
    )
    .unwrap();
    let custom = Highlighter::new(Some(dir.path()));
    assert_eq!(custom.set.syntaxes().len(), custom.bundled + 1);
    for name in ["a.rs", "a.json5", "a.demo"] {
        styled(
            &custom.lines(Path::new(name), "apple")[0],
            "apple",
            Role::CodeNumber,
        );
    }
    styled(
        &Highlighter::new(None).lines(Path::new("a.demo"), "apple")[0],
        "apple",
        Role::Text,
    );
}

#[test]
fn multiline_scopes_survive_blanks_and_long_lines_fall_back_to_text() {
    let syntax = Highlighter::new(None);
    let rust = Path::new("test.rs");
    let lines = syntax.lines(rust, "/* hello\n\nworld */\nfn f() {}\n");
    assert_eq!(lines.len(), 5);
    styled(&lines[2], "world", Role::Muted);
    styled(&lines[3], "f", Role::CodeKey);
    let long = format!("fn main() {{}}{}", " ".repeat(MAX_LINE_BYTES));
    styled(&syntax.lines(rust, &long)[0], &long, Role::Text);
}

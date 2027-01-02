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
    let syntax = Highlighter::default();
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
            ".zcompdump",
            "autoload -Uz compinit",
            "autoload",
            Role::Accent3,
        ),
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
        ("README.md", "# Hello", "Hello", Role::Accent2),
        ("README.md", "## Next", "Next", Role::Accent4),
        ("README.md", "- one", "-", Role::Accent3),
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
    let syntax = Highlighter::default();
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
fn multiline_scopes_survive_blanks_and_long_lines_fall_back_to_text() {
    let syntax = Highlighter::default();
    let rust = Path::new("test.rs");
    let lines = syntax.lines(rust, "/* hello\n\nworld */\nfn f() {}\n");
    assert_eq!(lines.len(), 5);
    styled(&lines[2], "world", Role::Muted);
    styled(&lines[3], "f", Role::CodeKey);
    let long = format!("fn main() {{}}{}", " ".repeat(MAX_LINE_BYTES));
    styled(&syntax.lines(rust, &long)[0], &long, Role::Text);
}

#[test]
fn fenced_code_uses_the_same_roles_as_files_and_ignores_unknown_tags() {
    let highlighter = Highlighter::default();
    for (info, file, source, token, role) in [
        (
            "Rust,no_run",
            "main.rs",
            "pub fn test() {}",
            "test",
            Role::CodeKey,
        ),
        (
            "sh title=example",
            "main.sh",
            "echo 'hi'",
            "hi",
            Role::CodeString,
        ),
        ("shell", "main.sh", "echo 'hi'", "hi", Role::CodeString),
        (
            "ts",
            "main.ts",
            "interface Thing {}",
            "Thing",
            Role::Accent3,
        ),
        (
            "myr",
            "app.myr",
            "app { value: true }",
            "true",
            Role::CodeLiteral,
        ),
        ("JSON5", "config.json5", "{key: 42}", "42", Role::CodeNumber),
    ] {
        let lines = highlighter.fence(info, source).unwrap();
        assert_eq!(lines[0].plain_text(), source);
        styled(&lines[0], token, role);
        let theme = Theme::builtin(BuiltinTheme::Dracula, true);
        assert_eq!(
            lines[0].resolve(theme),
            highlighter.lines(Path::new(file), source)[0].resolve(theme)
        );
    }
    for tag in ["", "text", "unrecognized"] {
        assert!(highlighter.fence(tag, "#!/bin/sh\necho hello").is_none());
    }
}

#[test]
fn malformed_user_definitions_are_skipped() {
    let invalid =
        "name: Invalid\nscope: source.bad\nfirst_line_match: '['\ncontexts:\n  main: []\n";
    assert!(definition("bad-pattern", invalid).is_none());
    assert!(definition("bad-yaml", "bad yaml [").is_none());
}

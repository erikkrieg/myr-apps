"""Check Markdown navigation and literal command targets without executing commands.

With --rust, type-check trusted Rust fences offline. Use rust,ignore for excerpts
that need their enclosing application. Plain statements get a main function.
"""

import argparse
from collections import defaultdict
from html import escape, unescape
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import unicodedata
from urllib.parse import unquote


ROOT = Path(__file__).resolve().parents[1]
SKIP = {"target", "dist", "result", "scratch", "__pycache__", "node_modules"}
DEMO = Path("apps/read/demo")
BLOCK = re.compile(
    r"<!--.*?(?:-->|\Z)|<(?P<tag>pre|code)\b[^>]*>.*?</(?P=tag)>|"
    r"^(?P<quote>(?: {0,3}> ?)*)(?: {0,3})(?P<fence>(?P<marker>`|~)(?P=marker){2,})(?P<info>[^\n]*)\n(?P<body>.*?)"
    r"(?:^(?P=quote) {0,3}(?P=fence)(?P=marker)*[ \t]*$|\Z)", re.M | re.S | re.I
)
INLINE = re.compile(r"(?<!`)(`+)(?!`)(.+?)(?<!`)\1(?!`)", re.S)
LABEL = r"\[((?:[^\[\]]|\[[^\[\]]*\])*)\]"
DEST = r"<([^>\n]+)>|((?:\\.|[^\s()\\]|\([^()\n]*\))+)"
LINK = re.compile(r"(?<![!\\])(?=(!?)" + LABEL + r"\(\s*(?:" + DEST + r")(?=\s|\)))")
DEFINITION = re.compile(r"^ {0,3}\[([^\]\n]+)\]:\s*(?:" + DEST + r")", re.M)
REFERENCE = re.compile(r"(!?)\[([^\[\]\n]+)\](?:\[([^\]\n]*)\]|(?![(:\[]))")


def inventory(root):
    for parent, dirs, names in os.walk(root):
        folder = Path(parent)
        dirs[:] = [d for d in dirs if d not in SKIP and not (folder / d).is_symlink()
                   and (not d.startswith(".") or d in {".github", ".cargo", ".githooks"})]
        for name in names:
            path = folder / name
            if not path.is_symlink() and path.is_file():
                yield path.relative_to(root)


def slug(title):
    title = INLINE.sub(lambda m: escape(m[2]), title)
    title = re.sub(r"<[^>]+>", "", title)
    title = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", title)
    title = re.sub(r"(?<!\w)(_+)(.+?)\1(?!\w)", r"\2", title)
    return "".join("-" if c == " " else c for c in unescape(title).strip().lower()
                   if c in " -_" or unicodedata.category(c)[0] in "LMN")


def headings(text):
    seen = set()
    previous = ""
    for line in text.splitlines():
        atx = re.match(r"^ {0,3}#{1,6}[ \t]+(.+)", line)
        if atx:
            title = re.sub(r"[ \t]+#+\s*$", "", atx[1])
        elif previous and re.fullmatch(r" {0,3}(?:=+|-+)\s*", line):
            title = previous
        else:
            previous = line.strip()
            continue
        previous = ""
        base = anchor = slug(title)
        suffix = 0
        while anchor in seen:
            suffix += 1
            anchor = f"{base}-{suffix}"
        seen.add(anchor)
    return seen


class Html(HTMLParser):
    def __init__(self, text):
        super().__init__()
        self.links = []
        self.ids = set()
        self.feed(text)
        self.close()

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if value and (key == "id" or (tag == "a" and key == "name")):
                self.ids.add(value)
            if value and key in {"href", "src"}:
                self.links.append((self.getpos()[0], value, key == "src"))
            if value and key == "srcset" and "data:" not in value:
                for item in value.split(","):
                    if item.strip():
                        self.links.append((self.getpos()[0], item.split()[0], True))


def line_at(text, match):
    return text.count("\n", 0, match.start()) + 1


def references(text, errors):
    def key(name):
        return " ".join(name.casefold().split())

    definitions = {key(m[1]): m for m in DEFINITION.finditer(text)}
    for m in REFERENCE.finditer(text):
        name = m[3] or m[2]
        definition = definitions.get(key(name))
        if definition:
            yield line_at(text, definition), definition[2] or definition[3], bool(m[1])
        elif m[3] is not None:
            errors.append((line_at(text, m), f"undefined reference [{name}]"))


class Page:
    def __init__(self, source):
        self.errors = []
        self.commands = []
        self.rust = []
        self.source = source
        layout = None

        def block(m):
            nonlocal layout
            if m["fence"]:
                line = line_at(source, m) + 1
                if m.end("body") == m.end():
                    self.errors.append((line - 1, "unclosed code fence"))
                lang, *flags = re.split(r"[,\s]+", m["info"].strip().lower())
                body = m["body"]
                if m["quote"]:
                    body = re.sub(r"(?m)^" + re.escape(m["quote"]), "", body)
                if lang in {"sh", "bash", "shell", "console", "zsh"}:
                    for command in re.finditer(r"(?m)^(?:[^\n]*\\\n)*[^\n]+", body):
                        joined = command[0].replace("\\\n", " ")
                        self.commands.append((line + line_at(body, command) - 1, joined))
                if lang in {"text", "myr"}:
                    prompt = source[:m.start()].rstrip().rsplit("\n\n", 1)[-1]
                    if filename := re.search(r"\b(?:src/)?app\.myr\b", prompt):
                        layout = (filename[0], body)
                if lang in {"rust", "rs"} and not {"ignore", "compile_fail", "fragment"}.intersection(flags):
                    self.rust.append((line, body, layout))
            return "\n" * m[0].count("\n")

        prose = re.sub(r"(?m)^(?: {0,3}> ?)+", "", BLOCK.sub(block, source))
        self.anchors = headings(prose)
        self.commands.extend((line_at(prose, m), m[2]) for m in INLINE.finditer(prose))
        text = INLINE.sub(lambda m: "x" + "\n" * m[0].count("\n"), prose)
        html = Html(text)
        self.anchors.update(html.ids)
        self.links = html.links
        self.links.extend((line_at(text, m), m[3] or m[4], bool(m[1])) for m in LINK.finditer(text))
        self.links.extend(references(text, self.errors))


def check_link(root, files, pages, page, raw, image, edges):
    url = unescape(re.sub(r"\\([()])", r"\1", raw))
    if re.match(r"^(?:[a-zA-Z][\w+.-]*:|//)", url):
        return
    path, _, fragment = url.partition("#")
    path, anchor = unquote(path.split("?")[0]), unquote(fragment)
    base = Path(".") if path.startswith("/") else page.parent
    target = Path(os.path.normpath(base / path.lstrip("/"))) if path else page
    if not image and target / "README.md" in pages:
        target /= "README.md"
    if target not in files:
        if not image and not anchor and any(target in f.parents for f in files):
            return
        return f"missing {'image' if image else 'target'} {raw}"
    if target in pages and not image:
        edges.add(target)
    if match := re.fullmatch(r"L(\d+)(?:-L?(\d+))?", anchor):
        with (root / target).open("rb") as source:
            if not 1 <= int(match[1]) <= int(match[2] or match[1]) <= sum(1 for _ in source):
                return f"invalid line range {raw}"
    elif target in pages and anchor and anchor not in pages[target].anchors:
        return f"missing anchor {raw}"


class Commands:
    def __init__(self, root, files):
        self.files = files
        self.root = root

        def read(path):
            return (root / path).read_text(encoding="utf-8") if path in files else ""

        self.recipes = set(re.findall(r"^([\w-]+)[^:\n]*:", read(Path("Justfile")), re.M))
        self.flake = set(re.findall(r"^\s*([\w-]+)\s*=", read(Path("flake.nix")), re.M))
        self.packages = {}
        self.targets = defaultdict(dict)
        for manifest in files:
            if manifest.name != "Cargo.toml":
                continue
            package = re.search(r'(?ms)^\[package\][^\[]*?^name\s*=\s*"([^"]+)"', read(manifest))
            if not package:
                continue
            name, base = package[1], manifest.parent
            self.packages[name] = base
            if base / "src/main.rs" in files:
                self.targets["--bin", name][name] = base / "src/main.rs"
            for kind, folder in [("--example", "examples"), ("--bin", "src/bin"), ("--test", "tests")]:
                directory = base / folder
                for path in files:
                    if path.parent == directory and path.suffix == ".rs":
                        self.targets[kind, path.stem][name] = path
                    if path.parent.parent == directory and path.name == "main.rs":
                        self.targets[kind, path.parent.name][name] = path

    def arguments(self, kind, name, args, packages=()):
        matches = [path for package, path in self.targets[kind, name].items()
                   if not packages or package in packages]
        if len(matches) != 1 or not args:
            return
        entry = self.root / matches[0]
        source = entry.read_text(encoding="utf-8")
        cli = entry.with_name("cli.rs")
        if re.search(r"^mod cli;$", source, re.M) and cli.is_file():
            source += "\n" + cli.read_text(encoding="utf-8")
        if "--config" in args and "--no-config" in args:
            yield "--config and --no-config are alternatives"
        actions = re.findall(rf'(?:^|"|\\n){re.escape(name)} ([a-z][\w-]*) [A-Z]+\b', source, re.M)
        if len(actions) > 1 and re.fullmatch(r"[a-z][\w-]*", args[0]) and args[0] not in actions:
            yield f"unknown {name} command {args[0]}"
        flags = set(re.findall(r'"(--[\w-]+)"', source))
        for i, arg in enumerate(args):
            if not re.fullmatch(r"--[\w-]+", arg):
                continue
            if "--help" in flags and arg not in flags:
                yield f"unknown {name} argument {arg}"
            if re.search(rf"{arg} [A-Z]+\b", source) and (
                i + 1 == len(args) or args[i + 1].startswith("--")
            ):
                yield f"{name} needs a value for {arg}"

    def cargo(self, args, source):
        split = args.index("--") if "--" in args else len(args)
        before = args[:split]
        packages, targets = set(), []
        for i, word in enumerate(before):
            option, eq, value = word.partition("=")
            if option not in {"-p", "--package", "--bin", "--example", "--test"}:
                continue
            if not eq:
                value = before[i + 1] if i + 1 < len(before) else ""
            if not value or value.startswith("-"):
                yield f"missing value for {option}"
                continue
            if not re.fullmatch(r"[\w-]+", value):
                continue
            if option in {"-p", "--package"}:
                packages.add(value)
                if value not in self.packages:
                    yield f"unknown Cargo package {value}"
            else:
                targets.append((option, value))
        for kind, name in targets:
            owners = self.targets[kind, name]
            if owners and (not packages or packages.intersection(owners)):
                continue
            # Reader-created targets only count in that page's own project.
            if not packages and (kind, name) in self.tutorial_targets(source):
                continue
            yield f"missing Cargo target {kind} {name}"
        if args[0] == "run" and split < len(args):
            if not targets:
                defaults = packages or {p for p, base in self.packages.items() if base == Path(".")}
                targets = [("--bin", name) for name in defaults]
            for kind, name in targets:
                yield from self.arguments(kind, name, args[split + 1:], packages)

    @staticmethod
    def tutorial_targets(source):
        for folder, name in re.findall(
            r"(?i)\b(?:save|create|write|mkdir)\b[^\n]*?\b(examples|src/bin)/([\w-]+)\b", source
        ):
            yield ("--bin" if folder == "src/bin" else "--example", name)

    def check(self, command, source):
        try:
            words = shlex.split(command.strip().removeprefix("$ "))
        except ValueError:
            return
        if len(words) < 2:
            return
        program, *args = words
        if program == "cargo" and args[0] in {"run", "test", "check", "build", "clippy", "doc"}:
            yield from self.cargo(args, source)
        elif program == "just" and re.fullmatch(r"[\w][\w-]*", args[0]):
            if args[0] not in self.recipes:
                yield f"missing just recipe {args[0]}"
        elif program == "nix" and args[0] in {"build", "run"}:
            for i, arg in enumerate(args[1:], 1):
                if arg == "--":
                    break
                if re.match(r"^(?:\.|\$MYR_FLAKE|git\+.*github.com/erikkrieg/myr(?:\.git)?\?)", arg):
                    name = arg.partition("#")[2]
                    if name and name not in self.flake:
                        yield f"missing flake target {name}"
                    elif name.startswith("demo-") and args[i + 1:i + 2] == ["--"]:
                        yield from self.arguments("--example", name[5:], args[i + 2:])
        elif ("--bin", program) in self.targets:
            yield from self.arguments("--bin", program, args)
        elif program not in {"python", "python3", "cp"}:
            return
        for arg in (args[:1] if program == "cp" else args):
            if re.fullmatch(r"(?:\./)?(?:tools|apps|examples|crates)/[\w./-]+\.(?:py|myr|rs)", arg):
                if Path(arg) not in self.files:
                    yield f"missing command input {arg}"


def check(root):
    files = set(inventory(root))
    commands = Commands(root, files)
    pages = {p: Page((root / p).read_text(encoding="utf-8"))
             for p in sorted(files) if p.suffix.lower() in {".md", ".markdown"}}
    edges = defaultdict(set)
    errors, examples = [], []
    for path, page in pages.items():
        for line, target, image in page.links:
            problem = check_link(root, files, pages, path, target, image, edges[path])
            if problem:
                page.errors.append((line, problem))
        if DEMO not in path.parents:
            for line, command in page.commands:
                page.errors.extend((line, msg) for msg in commands.check(command, page.source))
            for line, body, layout in page.rust:
                for i, code in enumerate(body.splitlines()):
                    if re.match(r"^\s*#\s+", code):
                        page.errors.append((line + i, "rustdoc hidden line in ordinary Markdown"))
                examples.append((path, line, body, layout))
        errors.extend(f"{path}:{line}: {msg}" for line, msg in sorted(set(page.errors)))

    reachable = set()
    pending = [Path("README.md"), Path("CONTRIBUTING.md")]
    if pending[0] not in pages:
        errors.append("missing README.md")
    while pending:
        path = pending.pop()
        if path not in reachable:
            reachable.add(path)
            pending.extend(edges[path])
    for path in sorted(pages.keys() - reachable):
        if path.name != "AGENTS.md" and path.parts[0] != ".github" and DEMO not in path.parents:
            errors.append(f"{path}: orphan page (unreachable from README or CONTRIBUTING)")
    return errors, examples


def rust_program(body):
    if re.search(r"(?m)^\s*(?:pub\s+)?(?:async\s+)?fn\s+main\s*\(", body):
        return body
    return ("fn main() -> Result<(), Box<dyn std::error::Error>> {\n"
            + body + "\nOk(())\n}\n")


def compile_examples(root, examples):
    if not examples:
        return 0
    with tempfile.TemporaryDirectory(prefix="myr-docs-") as tmp:
        project = Path(tmp)
        manifest = ['[workspace]', '[package]', 'name = "doc-check"', 'version = "0.0.0"',
                    'edition = "2024"', 'publish = false']
        if (root / "crates/myr/Cargo.toml").is_file():
            dependency = json.dumps(str(root.resolve() / "crates/myr"), ensure_ascii=False)
            manifest += ['[dependencies.myr]', f'path = {dependency}',
                         'features = ["layout-config", "derive"]']
        elif (root / "Cargo.toml").is_file():
            # The apps use the locked workspace dependency from the offline cache.
            workspace = (root / "Cargo.toml").read_text(encoding="utf-8")
            if dependency := re.search(r"^myr[ \t]*=[ \t]*\{[^\n]*\}", workspace, re.M):
                manifest += ["[dependencies]", dependency[0]]
        if (root / "Cargo.lock").is_file():
            shutil.copyfile(root / "Cargo.lock", project / "Cargo.lock")
        for i, (page, line, body, layout) in enumerate(examples):
            name = f"block_{i}"
            print(f"{name}: {page}:{line}", flush=True)
            path = Path(name) / "src/main.rs"
            manifest += ['[[bin]]', f'name = "{name}"', f'path = "{path.as_posix()}"']
            (project / path.parent).mkdir(parents=True)
            (project / path).write_text(rust_program(body), encoding="utf-8")
            if layout:
                filename, contents = layout
                (project / name / filename).write_text(contents, encoding="utf-8")
        (project / "Cargo.toml").write_text("\n".join(manifest) + "\n", encoding="utf-8")
        return subprocess.run(["cargo", "check", "--offline", "--jobs", "2", "--keep-going", "--bins"],
                              cwd=project).returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust", action="store_true", help="also run offline cargo check on Rust fences")
    args = parser.parse_args()
    errors, examples = check(ROOT)
    for error in errors:
        print(error, file=sys.stderr)
    print(f"Documentation issues: {len(errors)}. Rust blocks: {len(examples)}.", flush=True)
    if args.rust:
        try:
            if compile_examples(ROOT, examples):
                return 1
        except OSError as exc:
            print(f"could not check Rust examples: {exc}", file=sys.stderr)
            return 1
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())

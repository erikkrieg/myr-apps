"""Synthetic documentation checks. No network, command execution or Rust toolchain."""

import contextlib
import io
from pathlib import Path
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import check_docs


class Documentation(unittest.TestCase):
    def setUp(self):
        draft = tempfile.TemporaryDirectory(prefix="myr-doc-test-")
        self.addCleanup(draft.cleanup)
        self.root = Path(draft.name)

    def write(self, name, text=""):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def errors(self, readme):
        self.write("README.md", readme)
        return check_docs.check(self.root)[0]

    def test_relative_links_headings_and_directory_readme(self):
        self.write("docs/README.md", """## What's `a_b`?
## What's `a_b`?
[more](a%20file.md?plain=1#caf%C3%A9--tea)
[repo](/README.md#start)
""")
        self.write("docs/a file.md", "Café & Tea\n==========\n[up](../docs/#whats-a_b)")
        self.assertEqual(self.errors("# Start\n[docs](docs/#whats-a_b-1)"), [])
        self.assertEqual(self.errors("# Start\n[docs](docs/#whats-a_b-2)"),
                         ["README.md:2: missing anchor docs/#whats-a_b-2"])

    def test_unclosed_fences_do_not_hide_the_rest_of_a_guide(self):
        for source in ("\n```sh\npwd\n``\n", "\n~~~~rust\n~~~\n", "\n```rust\n```~\n"):
            self.assertEqual(self.errors(source), ["README.md:2: unclosed code fence"])
        self.assertEqual(self.errors("~~~text\n~~~"), [])
        self.assertEqual(self.errors("```rust\n````\n"), [])

    def test_code_in_headings_and_picture_sources(self):
        self.write("image.png")
        self.assertEqual(self.errors("""## Use `Vec<T>` with **Myr**
[jump](#use-vect-with-myr)
<picture><source srcset="image.png 1x, retina.png 2x"></picture>
"""), ["README.md:3: missing image retina.png"])

    def test_html_references_images_and_source_lines(self):
        self.write("guide.md", '<a name="top"></a>\n[back][home]\n[home]: README.md')
        self.write("pic (1).png")
        self.write("lib.rs", "first\nlast\n")
        self.assertEqual(self.errors("""<details>
<a
 href='guide.md#top'>guide</a>
<img src="pic%20(1).png">
</details>
[![preview](<pic (1).png>)](lib.rs#L1-L2)
[code][Source]
[source]: lib.rs#L2 "end"
[external](https://example.invalid/doc) ![external](//example.invalid/pic)
"""), [])
        self.assertEqual(self.errors("""[guide](guide.md)
<img src=missing.svg>
[![broken](pic.png)](lost.md)
[lines](lib.rs#L2-L3)
[case](Guide.md)
[out](%2e%2e/README.md)
[missing][unknown]
"""), [
            "README.md:2: missing image missing.svg",
            "README.md:3: missing image pic.png",
            "README.md:3: missing target lost.md",
            "README.md:4: invalid line range lib.rs#L2-L3",
            "README.md:5: missing target Guide.md",
            "README.md:6: missing target %2e%2e/README.md",
            "README.md:7: undefined reference [unknown]",
        ])

    def test_ignore_literal_markdown_and_nested_fences(self):
        self.assertEqual(self.errors("""`[example](lost.md)` and ``![x](bad)``
<!-- ignored
<a href="missing.md"> -->
<pre>[missing](file)</pre> <code><img src="bad.png"></code>
````markdown
```rust
# fake
```
[missing](lost.md)
````
> ~~~text
> # fake
> ~~~~
[real](#fake)
"""), ["README.md:14: missing anchor #fake"])

    def test_orphan_cycles_and_separate_entry_points(self):
        self.write("docs/a.md", "[b](b.md)")
        self.write("docs/b.md", "[a](a.md)")
        self.write("docs/AGENTS.md", "[a](a.md)")
        self.write("CONTRIBUTING.md", "[steps](docs/steps.md)")
        self.write("docs/steps.md")
        self.write(".github/pull_request_template.md")
        self.write("apps/read/demo/story.md", "```rust\nlet x = book.next();\n```")
        self.write("target/dep/README.md", "[broken](bad)")
        self.assertEqual([e.split(":")[0] for e in self.errors("[unused]: docs/a.md")],
                         ["docs/a.md", "docs/b.md"])
        self.assertEqual(self.errors("[first](docs/a.md)"), [])
        self.assertEqual(check_docs.check(self.root)[1], [])

    def test_concrete_targets_and_reader_created_examples(self):
        self.write("crates/lib/Cargo.toml", '[package]\nname = "lib"')
        self.write("crates/lib/examples/simple.rs")
        self.write("crates/lib/examples/pair/main.rs")
        self.write("Justfile", "test-all *args:\n    echo ok")
        self.write("flake.nix", 'demo-pair = demo "pair";')
        self.write("tools/helper.py")
        self.assertEqual(self.errors("""Save the example as `examples/trace.rs`.
`cargo run --example trace`, `just test-all`
```sh
cargo build -p lib --example simple --example=pair
nix run "$MYR_FLAKE#demo-pair"
python3 -B tools/helper.py
python3 "tools/${driver}.py"
cargo new --bin tutorial
```
"""), [])
        self.assertEqual(self.errors("""`cargo test --example absent`
```sh
cargo build --package=absent --bin bad
cargo run --example
python3 -B tools/missing.py
cp examples/lost.myr "$dir/user.myr"
just absent
nix run .#demo-absent
```
"""), [
            "README.md:1: missing Cargo target --example absent",
            "README.md:3: missing Cargo target --bin bad",
            "README.md:3: unknown Cargo package absent",
            "README.md:4: missing value for --example",
            "README.md:5: missing command input tools/missing.py",
            "README.md:6: missing command input examples/lost.myr",
            "README.md:7: missing just recipe absent",
            "README.md:8: missing flake target demo-absent",
        ])

    def test_package_scope_and_cli_help(self):
        self.write("a/Cargo.toml", '[package]\nname = "one"')
        self.write("b/Cargo.toml", '[package]\nname = "two"')
        self.write("a/examples/demo.rs", 'let flags = ["--help", "--rows"]; // --rows N')
        self.write("b/src/bin/cli.rs", r'let usage = "cli check FILE\\ncli show FILE";')
        self.assertEqual(self.errors("""See `examples/unwritten.rs`.
```sh
cargo run -p two --example demo
cargo run -p one --example=demo -- --rows
cargo run --example unwritten
cli show sample
cli typo sample
```
"""), [
            "README.md:3: missing Cargo target --example demo",
            "README.md:4: demo needs a value for --rows",
            "README.md:5: missing Cargo target --example unwritten",
            "README.md:7: unknown cli command typo",
        ])

    def test_app_arguments_and_continuations(self):
        self.write("apps/example/Cargo.toml", '[package]\nname = "sample"')
        self.write("apps/example/src/main.rs", """
let flags = ["--help", "--config", "--no-config", "--demo"];
let usage = "sample [--demo] [--config PATH | --no-config]";
""")
        self.assertEqual(self.errors("""```sh
cargo run -p sample -- --demo --config "$path"
cargo run -p sample -- --no-config \\
  --config x
cargo run -p sample -- --invalid
cargo run -p sample -- --config
cargo test -p sample -- --ignored
```
"""), [
            "README.md:3: --config and --no-config are alternatives",
            "README.md:5: unknown sample argument --invalid",
            "README.md:6: sample needs a value for --config",
        ])

    def test_flags_in_a_separate_cli_module(self):
        self.write("apps/demo/Cargo.toml", '[package]\nname = "demo"')
        self.write("apps/demo/src/main.rs", "mod cli;")
        self.write("apps/demo/src/cli.rs", 'let flags = ["--help", "--tiles"];')
        self.assertEqual(self.errors("""```sh
cargo run -p demo -- --tiles
cargo run -p demo -- --tile
```
"""), ["README.md:3: unknown demo argument --tile"])

    def test_rust_fence_lines_and_fragments(self):
        self.assertEqual(self.errors("""> A long note with a nested quotation
> > detail
```rust,ignore
# ignored
```
~~~rust,no_run
let work = run()?;
# Ok::<(), String>(())
~~~
"""), ["README.md:8: rustdoc hidden line in ordinary Markdown"])
        self.assertEqual(len(check_docs.check(self.root)[1]), 1)

    def test_app_consumer_reuses_workspace_dependency_and_lock(self):
        self.write("Cargo.toml", '[workspace.dependencies]\nmyr = { version = "1" }')
        self.write("Cargo.lock", "fixture")
        self.write("README.md", "```rust\nfn main() {}\n```")

        def inspect(command, cwd):
            self.assertIn("--offline", command)
            self.assertIn('myr = { version = "1" }', (cwd / "Cargo.toml").read_text())
            self.assertEqual((cwd / "Cargo.lock").read_text(), "fixture")
            return check_docs.subprocess.CompletedProcess(command, 0)

        with patch.object(check_docs.subprocess, "run", side_effect=inspect) as run, \
                contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(check_docs.compile_examples(self.root, []), 0)
            run.assert_not_called()
            _, examples = check_docs.check(self.root)
            self.assertEqual(check_docs.compile_examples(self.root, examples), 0)
            run.assert_called_once()

    def test_opt_in_offline_check_isolated_from_prose(self):
        self.write("crates/myr/Cargo.toml", '[package]\nname = "myr"')
        self.write("README.md", """Save `app.myr`.
```text
screen home [sample]
```
```rust
fn main() { let _ = include_str!("../app.myr"); }
```
```rs
let number = "7".parse::<usize>()?;
```
```sh
do-not-run
```
""")

        def inspect(command, cwd):
            self.assertEqual(command[:3], ["cargo", "check", "--offline"])
            self.assertFalse(cwd.is_relative_to(self.root))
            self.consumer = cwd
            self.assertEqual((cwd / "block_0/app.myr").read_text(), "screen home [sample]\n")
            self.assertFalse((cwd / "block_0/src/app.myr").exists())
            self.assertEqual((cwd / "block_0/src/main.rs").read_text().count("fn main"), 1)
            self.assertIn("fn main() -> Result", (cwd / "block_1/src/main.rs").read_text())
            manifest = (cwd / "Cargo.toml").read_text()
            self.assertEqual(manifest.count("[[bin]]"), 2)
            self.assertEqual(Path(tomllib.loads(manifest)["dependencies"]["myr"]["path"]),
                             self.root.resolve() / "crates/myr")
            return check_docs.subprocess.CompletedProcess(command, 1)

        with patch.object(check_docs, "ROOT", self.root), patch.object(
            check_docs.subprocess, "run", side_effect=inspect
        ) as run, contextlib.redirect_stdout(io.StringIO()):
            with patch("sys.argv", ["check_docs.py"]):
                self.assertEqual(check_docs.main(), 0)
            run.assert_not_called()
            with patch("sys.argv", ["check_docs.py", "--rust"]):
                self.assertEqual(check_docs.main(), 1)
            run.assert_called_once()
        self.assertFalse(self.consumer.exists())


if __name__ == "__main__":
    unittest.main()

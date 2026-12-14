# Myr apps

Small, independently runnable terminal apps built with [Myr](https://github.com/erikkrieg/myr).
Each app owns its data and uses Myr for modal interaction, configurable panes, themes, and help.

<details>
<summary>Table of contents</summary>

- [Choose an app](#choose-an-app)
- [Run](#run)
- [Try Myr interactions](#try-myr-interactions)
- [Configuration](#configuration)
- [Development](#development)
- [License](#license)

</details>

## Choose an app

| App | Try it for… | Guide |
| --- | --- | --- |
| **myread** | Linked Markdown documents, terminal-sized pages and screen history | [Read with myread](apps/read/README.md) |
| **Todo** | Single and batch forms, mixed values, selection and task persistence | [Manage tasks](apps/todo/README.md) |
| **Paint** | Mouse dragging, forms, document saving, image export and undo/redo | [Draw with Myr Paint](apps/paint/README.md) |
| **myrsweeper** | A custom game grid, mouse actions, keyboard movement and retained board state | [Play myrsweeper](apps/sweeper/README.md) |
| **Files** | Browsing directories, previewing text, bookmarking locations, opening files in your editor | [File browser](apps/files/README.md) |
| **Monitor** | CPU cores and history, memory, disk usage and network traffic | [System monitor](docs/monitor.md) |

![Myr Files showing a directory listing, text preview, and file metadata.](docs/assets/files.png)

## Run

You need Nix with flakes enabled and SSH access to the private Myr repository.
From this checkout, enter the development shell once:

```sh
nix develop
```

Start the file browser in the current directory, or pass a directory:

```sh
cargo run --locked -p myr-files -- .
```

Explore its disposable sample workspace:

```sh
cargo run --locked -p myr-files -- --demo --no-config
```

Start the monitor (the existing default command still works):

```sh
cargo run --locked
```

Play Minesweeper:

```sh
cargo run --locked -p myrsweeper
```

Draw with a mouse or keyboard:

```sh
cargo run --locked -p myr-paint
```

Try creating and batch-editing tasks:

```sh
cargo run --locked -p myr-todo -- --demo --no-config
```

Read a linked Markdown library:

```sh
cargo run --locked -p myread -- --demo --no-config
```

With Rust 1.90+ already installed, the Cargo commands work without Nix; SSH access
to Myr is still required. The apps have been exercised on Apple Silicon macOS.

## Try Myr interactions

The apps share Myr controls alongside their own interactions:

| Try | What it demonstrates |
| --- | --- |
| `p`, then `h` / `j` / `k` / `l`; `Esc` to finish | Modal pane navigation |
| Enter / Escape in Todo and myread; `:navigationKeys` to switch | Configurable screen and pane navigation |
| `/` in a table, then `s` after accepting the filter | Widget-owned filtering and numeric sorting |
| `?` or `:` | Actions for the focused widget, plus app commands |
| `:panes`, especially after narrowing the terminal | Retained panes that move between the grid and floating placement |
| `:theme`, then `j` / `k` | Live theme preview, palette swatches, and cancel/accept |
| Drag or `HJKL` in Paint | App-owned canvas editing with Myr pointer capture |
| Click or `hjkl` in myrsweeper | A custom grid widget with app-owned game rules |
| `:logs` in Monitor; `/` to filter | Myr's live logs widget, with app-owned diagnostic entries |

The [example configurations](examples/README.md) put bookmarks or logs in the
main grid and use different built-in themes. Copy one to a temporary file to
experiment with live reload and `:editPaneConfig` without changing your normal
settings.

## Configuration

All six apps provide `?` help, `:` commands, `:theme`, configurable `.myr` layouts,
and live configuration reload. Each has its own optional settings directory:

| App | Default user configuration |
| --- | --- |
| myread | `~/.config/myread/ui.myr` |
| Todo | `~/.config/myr-todo/ui.myr` |
| Paint | `~/.config/myr-paint/ui.myr` |
| myrsweeper | `~/.config/myrsweeper/ui.myr` |
| Files | `~/.config/myr-files/ui.myr` |
| Monitor | `~/.config/myr-monitor/ui.myr` |

`$XDG_CONFIG_HOME` replaces `~/.config` when set. See the app guides for controls,
settings, and data persistence.

## Development

This workspace consumes Myr through its Git dependency on `main`; the lockfiles
pin the tested revision. Domain data and filesystem/OS access stay in these apps.

Inside the development shell, run checks serially:

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
python3 -B tools/files_terminal_check.py
python3 -B tools/terminal_check.py
python3 -B tools/framework_panes_check.py
python3 -B tools/sweeper_terminal_check.py
python3 -B tools/paint_terminal_check.py
python3 -B tools/todo_terminal_check.py
python3 -B tools/read_terminal_check.py
```

The browser checks use disposable files and a test editor. The monitor check uses
synthetic metrics plus a brief live sampling check. Captures use real terminal
output. Dependencies and build output stay in `.cargo-home` and `target`.

See the [monitor framework assessment](docs/framework-feedback.md) and
[file-browser integration notes](apps/files/README.md#framework-integration).

## License

Copyright © 2026 Erik Krieg. Choose either the [MIT License](LICENSE-MIT) or
[Apache License 2.0](LICENSE-APACHE) for first-party code, examples and
documentation. [Third-party notices](THIRD_PARTY.md) apply separately.

# Myr apps

[Myr](https://github.com/erikkrieg/myr) is a Rust framework for terminal
interfaces. These six apps use it for pane layouts, keyboard and mouse input,
tables, forms and help. Each app supplies its own data and actions.

[Run](#run) · [Apps and source](#choose-an-app) ·
[Controls](#try-myr-interactions) · [Configuration](#configuration) ·
[Development](#development) · [License](#license)

## Run

You need a terminal, Git and HTTPS access to Myr and
[myr-apps](https://github.com/erikkrieg/myr-apps). If you already have a
checkout, skip the clone and start in its root.

```sh
git clone https://github.com/erikkrieg/myr-apps.git
cd myr-apps
```

Use Rust 1.90 or later. If you prefer Nix, enable flakes and run
`nix develop` once from the repository root. Cargo fetches Myr on the
first build. Start with the [Monitor demo](#monitor) or pick another app.

## Choose an app

- [Filter interfaces](#monitor) · [Monitor source](src/main.rs)
- [Preview text files](#files) · [Files source](apps/files/src/main.rs)
- [Edit tasks in bulk](#todo) · [Todo source](apps/todo/src/main.rs)
- [Read Markdown](#myread) · [myread source](apps/read/src/main.rs)
- [Draw pixel art](#paint) · [Paint source](apps/paint/src/main.rs)
- [Play Minesweeper](#myrsweeper) · [myrsweeper source](apps/sweeper/src/main.rs)

Run one app at a time. Press `?` for help and `q` to quit in normal mode.
Each command skips saved UI settings with `--no-config`. Keep `--demo`
where shown to use sample data.

### Monitor

Start with synthetic readings. Without `--demo`, Monitor samples this computer.

```sh
cargo run --locked -p myr-monitor -- --demo --no-config
```

1. Look for `myr monitor · demo`. Press `n` to focus **network**.
   At 80 columns it opens in a floating pane.
2. Type `/en1` and press Enter. Myr keeps the table filtered to `en1`
   as Monitor supplies new samples.
3. Press `s` to see sort choices, then Esc to cancel. If the pane is
   floating, press Esc again to close it. Press `q` to quit.

![Paused Monitor demo with CPU and memory graphs above the disks and network tables.](docs/assets/monitor.png)

*Before filtering, the network table at lower right lists `en0`, `en1` and
`utun0`. The floating pane shows the same interfaces.*

[Monitor guide](docs/monitor.md)

### Files

```sh
cargo run --locked -p myr-files -- --demo --no-config
```

Type `/README`, press Enter, then press `v` to preview **Aster workspace**.
Files creates a temporary directory and keeps demo bookmarks in memory.

[Files guide](apps/files/README.md)

### Todo

```sh
cargo run --locked -p myr-todo -- --demo --no-config
```

The task list starts focused. Press `V`, `j` and `e` to edit two
tasks together. Look for **Mixed values** in the form. Esc closes the
untouched form. Only `--demo` keeps tasks in memory. With just
`--no-config`, Todo still opens your task file.

[Todo guide](apps/todo/README.md)

### myread

```sh
cargo run --locked -p myread -- --demo --no-config
```

In the library list, type `/welcome` and press Enter to
apply the filter, then Enter again to open the bundled Markdown document.
Use Tab to pick a link, Enter to follow it and
Ctrl-o to return to your reading position.

[myread guide](apps/read/README.md)

### Paint

```sh
art=$(mktemp -d) &&
  cargo run --locked -p myr-paint -- --demo --no-config \
    --documents-dir "$art"
```

Drag across the sample landscape or press `P` then `l` to paint one cell to the
right. Press `u` to undo. The sample starts unsaved. Press `q` and choose
**Discard changes** to leave without saving. Paint uses the temporary
directory for relative saves and exports. Files saved there remain after exit.

[Paint guide](apps/paint/README.md)

### myrsweeper

```sh
cargo run --locked -p myrsweeper -- --seed 42 --no-config
```

Press Enter to reveal the first cell. Move with the arrow keys and press
`f` to flag a covered cell. The same seed and first reveal reproduce the
initial board.

In Rex or Kitty, try [Voxel Island](apps/sweeper/README.md#optional-graphics).
Press `v` on the board to cycle through the three views of the same game.

```sh
cargo run --release --locked -p myrsweeper --features voxel -- --voxel --no-config
```

[myrsweeper guide](apps/sweeper/README.md) · [How a cell gets its text and image](apps/sweeper/README.md#inside-the-sample)

## Try Myr interactions

- Press `?` for help in the focused pane or `:` to browse commands.
  Type `:panes` and press Enter to choose a pane that no longer fits
  after a resize.
- Each app starts in its primary pane. Shift+H/J/K/L moves focus left,
  down, up or right. Enter activates the current item. Escape cancels the
  active interaction before going back.
- Press `q` or Ctrl-C to request a normal exit. Todo and Paint let you
  review unsaved work. In a text field, `q` types a letter.
- Use `:navigationKeys escapeEnter` for separate screen and pane modes,
  `:navigationKeys hl` for parent and open, or `:navigationKeys shiftHjkl`
  to restore the default.
- Run `:theme` and move with `j` or `k` to preview a theme. Esc cancels the
  preview. With `--no-config`, accepted themes last for this session.
- In Monitor, open `:logs` and press `/` to search session errors.

## Configuration

Each app reads an optional `ui.myr` from `~/.config/<package>/`, where
`<package>` is the name after `-p` above. For example, Monitor reads
`~/.config/myr-monitor/ui.myr`. `$XDG_CONFIG_HOME` replaces `~/.config` when set.

Try the [example layouts](examples/README.md) to put bookmarks beside files
or logs beside network readings. Both examples use `--config` with a temporary
copy so you can try live reload and `:editPaneConfig` without changing your
usual settings. To get editor completions for both applications in the same
checkout, [export separate catalogs](docs/catalogs.md).

## Development

Each source link above opens `main.rs`. Look for `impl Application for App`
to see how the app handles events and draws its panes. The adjacent `app.myr`
defines the default layout. Compare [Monitor's layout](src/app.myr) with
[its network table](src/views.rs) and [sample data](src/metrics.rs).

The [workspace](Cargo.toml) depends on Myr's `main` branch over HTTPS.
[Cargo.lock](Cargo.lock) pins the revision compiled into the apps.
[flake.lock](flake.lock) pins the Myr input for the development shell.
Check both when updating Myr. The [toolchain file](rust-toolchain.toml)
selects Rust 1.90.0. The apps have been exercised on Apple Silicon macOS.

Run these checks one at a time in the same `nix develop` shell.

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
python3 -B tools/check_terminal.py
```

The [terminal tests](docs/testing.md) cover navigation, cleanup and all six apps
using synthetic data. Live sampling and image capture are separate, opt-in checks.
The development shell sets `CARGO_HOME` to `.cargo-home` and
`CARGO_TARGET_DIR` to `target` in this checkout.

See the [Monitor framework assessment](docs/framework-feedback.md),
[Files integration notes](apps/files/README.md#framework-integration),
[dependency checks](docs/dependencies.md), [terminal measurements](docs/terminal-measurements.md)
and [capture instructions](docs/assets/README.md).

Start with [Contributing](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md).
For questions, see [Support](SUPPORT.md). Follow the [security policy](SECURITY.md)
to report a vulnerability privately.

## License

Copyright © 2026 Erik Krieg. Choose either the [MIT License](LICENSE-MIT) or
[Apache License 2.0](LICENSE-APACHE) for first-party code, examples and
documentation. [Third-party notices](THIRD_PARTY.md) apply separately.

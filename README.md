# Myr apps

Six Rust examples built with [Myr](https://github.com/erikkrieg/myr). Each guide
includes a demo, controls and a look at how the app uses the framework.

## Run

Use a terminal, Git and Rust 1.90 or later. With Nix flakes, you can use
`nix develop` in the checkout for the pinned Rust toolchain. Cargo fetches
Myr over HTTPS on the first build.

```sh
git clone https://github.com/erikkrieg/myr-apps.git
cd myr-apps
cargo run --locked -p myr-monitor -- --demo --no-config
```

Press `?` for help and `q` to quit in normal mode. The demo uses fictional
readings. Run the commands in each app's guide from the repository root.

With Nix flakes, run one app from the checkout without compiling the other
five. Pass app arguments after `--`.

```sh
nix run .#myrsweeper
nix run .#myr-files -- --demo --no-config
```

With [direnv](https://direnv.net/) hooked into your shell and Nix flakes
enabled, run `direnv allow` once in the checkout. The shell loads Rust and
`just` automatically. Use `just list`, `just` or `just run` to see the available
apps. To launch one, pass its name and any options after `just run`.

```sh
just list
just run myrsweeper
just run myr-monitor --demo --no-config
just run myread README.md
```

## Choose an app

| Guide | Try it | Source |
| --- | --- | --- |
| [Monitor](apps/monitor/README.md) | Filter network interfaces while the graphs update | [main.rs](src/main.rs) |
| [Files](apps/files/README.md) | Browse a demo directory and preview text and images | [main.rs](apps/files/src/main.rs) |
| [Todo](apps/todo/README.md) | Edit several tasks in one form | [main.rs](apps/todo/src/main.rs) |
| [myread](apps/read/README.md) | Follow Markdown links and return to your reading position | [main.rs](apps/read/src/main.rs) |
| [Paint](apps/paint/README.md) | Draw pixel art and export a picture | [main.rs](apps/paint/src/main.rs) |
| [myrsweeper](apps/sweeper/README.md) | Play the same board in text, with Kitty tiles or on a voxel island | [main.rs](apps/sweeper/src/main.rs) |

`--no-config` skips saved UI settings. Use the guides' demo commands to
keep personal files and live readings out of the examples.

For custom drawing, start with [Myr’s rendering guide](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/ui-styling.md#draw-in-terminal-cells).
[Monitor](src/views.rs) plots network history with `myr::chart`.
[Myrsweeper](apps/sweeper/src/perf.rs) uses `myr::render::Readout`
to fit performance readings around the board.

## Try Myr interactions

- Shift+H/J/K/L moves between panes. Enter activates the current item.
  Esc cancels an interaction or goes back.
- Type `:` to browse commands. Try `:panes` to reach a pane hidden by a
  resize, or `:theme` to preview a color scheme.
- Try `:navigationKeys escapeEnter` for separate screen and pane modes or
  `:navigationKeys hl` for parent and open. Use `:navigationKeys shiftHjkl`
  to restore the default.

## Configuration

Settings live in `~/.config/<package>/ui.myr`. The package is the name
after `-p`. If set, `$XDG_CONFIG_HOME` replaces `~/.config`.
Try the [Files](apps/files/README.md#try-a-layout) or
[Monitor](apps/monitor/README.md#try-a-layout) layout on a temporary copy.
See [editor catalogs](docs/catalogs.md) to get completions for both apps.

## Development

Each `main.rs` shows how to handle events and draw panes. The adjacent
`app.myr` defines the default layout. The [workspace](Cargo.toml) uses
Myr's public Git dependency. [Cargo.lock](Cargo.lock) and
[flake.lock](flake.lock) pin the same revision.

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
```

See [Contributing](CONTRIBUTING.md) for the [project checks](docs/ci.md)
and [code of conduct](CODE_OF_CONDUCT.md). Use [Support](SUPPORT.md) for
questions or the [security policy](SECURITY.md) to report a vulnerability
privately.

## License

Copyright © 2026 Erik Krieg. Choose either the [MIT License](LICENSE-MIT) or
[Apache License 2.0](LICENSE-APACHE) for first-party code, examples and
documentation. [Third-party notices](THIRD_PARTY.md) apply separately.

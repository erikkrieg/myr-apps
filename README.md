# Myr apps

Rust examples built with [Myr](https://github.com/erikkrieg/myr). Each app
has its own Cargo workspace, lockfile and guide. You can build and run one
without compiling the others.

![A 55-second tour with on-screen keystrokes. Edit layouts and themes in Neovim, switch between text and Kitty graphics, then watch Particles and Myrsweeper in motion.](docs/demos/chapters.gif)

## Run

Use a terminal, Git and Rust 1.90 or later. With Nix flakes, you can use
`nix develop` in the checkout for the pinned Rust toolchain. Cargo fetches
Myr over HTTPS on the first build.

```sh
git clone https://github.com/erikkrieg/myr-apps.git
cd myr-apps
cargo run --locked --manifest-path apps/monitor/Cargo.toml -- --demo --no-config
```

Press `?` for help and `q` to quit in normal mode. The demo uses fictional
readings. To work inside an app, change to its folder under `apps/` and
omit `--manifest-path`. Each guide uses that app's folder for Cargo commands.

With Nix flakes, run an app from the repository root. Pass arguments after `--`.

```sh
nix run .#myrsweeper
nix run .#myr-files -- --demo --no-config
nix run .#myr-particles -- --no-config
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
| [Monitor](apps/monitor/README.md) | Filter network interfaces while the graphs update | [main.rs](apps/monitor/src/main.rs) |
| [Files](apps/files/README.md) | Browse a demo directory and preview text and images | [main.rs](apps/files/src/main.rs) |
| [Todo](apps/todo/README.md) | Edit several tasks in one form | [main.rs](apps/todo/src/main.rs) |
| [myread](apps/read/README.md) | Follow Markdown links and return to your reading position | [main.rs](apps/read/src/main.rs) |
| [Paint](apps/paint/README.md) | Draw pixel art and export a picture | [main.rs](apps/paint/src/main.rs) |
| [Particles](apps/particles/README.md) | Compare Kitty frame times across nine simulations, including [stars and planets](apps/particles/README.md#stars-and-planets) and [black holes](apps/particles/README.md#black-hole-scenes), or [export a GIF](apps/particles/README.md#export-a-gif) | [main.rs](apps/particles/src/main.rs) |
| [myrsweeper](apps/sweeper/README.md) | Play the same board in text, with Kitty tiles or on a voxel island | [main.rs](apps/sweeper/src/main.rs) |

`--no-config` skips saved UI settings. Use the guides' demo commands to
keep personal files and live readings out of the examples.

For custom drawing, start with [Myr’s rendering guide](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/ui-styling.md#draw-in-terminal-cells).
[Monitor](apps/monitor/src/views/history.rs) pairs `myr::chart` with Kitty
graphics for the same history data.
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

Settings live in `~/.config/<package>/ui.myr`. Use the package name from
`just list`, such as `myr-monitor`. If set, `$XDG_CONFIG_HOME` replaces `~/.config`.
Try the [Files](apps/files/README.md#try-a-layout) or
[Monitor](apps/monitor/README.md#try-a-layout) layout on a temporary copy.
See [editor catalogs](docs/catalogs.md) to get completions for both apps.

## Development

Each app's `src/main.rs` shows how to handle events and draw panes. The
adjacent `app.myr` defines the default layout. From the repository root,
try the [Monitor workspace](apps/monitor/Cargo.toml).

```sh
cd apps/monitor
cargo test --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
```

The apps share a build cache in `target/`. Files and myread use two local
libraries in the [shared library workspace](crates/Cargo.toml). Each
`Cargo.lock` pins the same public Myr revision as [flake.lock](flake.lock).

See [Contributing](CONTRIBUTING.md) for the [project checks](docs/ci.md)
and [code of conduct](CODE_OF_CONDUCT.md). Use [Support](SUPPORT.md) for
questions or the [security policy](SECURITY.md) to report a vulnerability
privately.

## License

Copyright © 2026 Erik Krieg. Choose either the [MIT License](LICENSE-MIT) or
[Apache License 2.0](LICENSE-APACHE) for first-party code, examples and
documentation. [Third-party notices](THIRD_PARTY.md) apply separately.

# Myr apps

Rust examples built with [Myr](https://github.com/erikkrieg/myr). Each app
has its own Cargo workspace, lockfile and guide. You can build and run one
without compiling the others.

![A 55-second tour with on-screen keystrokes. Edit layouts and themes in Neovim, switch between text and Kitty graphics, then watch Particles and Myrsweeper in motion.](docs/demos/chapters.gif)

<details>
<summary>Table of contents</summary>

- [Run](#run)
- [Choose an app](#choose-an-app)
- [Try Myr interactions](#try-myr-interactions)
- [Configuration](#configuration)
- [Text and Kitty graphics](#text-and-kitty-graphics)
- [Development](#development)
- [License](#license)

</details>

## Run

With Nix flakes, try Monitor with fictional readings. No checkout required.

```sh
nix run 'git+https://github.com/erikkrieg/myr-apps.git?ref=main#myr-monitor' -- \
  --demo --no-config
```

Or use Git and Rust 1.90+ to run the same demo from source. With Nix,
`nix develop` in the checkout provides the pinned toolchain.

```sh
git clone https://github.com/erikkrieg/myr-apps.git
cd myr-apps
cargo run --locked --manifest-path apps/monitor/Cargo.toml -- --demo --no-config
```

Press `n` to focus the network table. Type `/en1` and press Enter to
watch one interface. Press `?` for help or `q` to quit.

## Choose an app

| Guide | Try it | Source |
| --- | --- | --- |
| [Monitor](apps/monitor/README.md) | Filter network interfaces while the graphs update | [main.rs](apps/monitor/src/main.rs) |
| [Files](apps/files/README.md) | Browse a demo directory and preview text and images | [main.rs](apps/files/src/main.rs) |
| [Todo](apps/todo/README.md) | Edit several tasks in one form | [main.rs](apps/todo/src/main.rs) |
| [myread](apps/read/README.md) | Follow Markdown links and return to your reading position | [main.rs](apps/read/src/main.rs) |
| [Paint](apps/paint/README.md) | Draw pixel art and export a picture | [main.rs](apps/paint/src/main.rs) |
| [Particles](apps/particles/README.md) | Run a galaxy collision or [export a simulation as a GIF](apps/particles/README.md#export-a-gif) | [main.rs](apps/particles/src/main.rs) |
| [Myrsweeper](apps/sweeper/README.md) | Play the same board in text, with Kitty tiles or on a voxel island | [main.rs](apps/sweeper/src/main.rs) |

Each guide runs Cargo inside its app directory. From the repository root,
Nix also accepts the package names in [the app list](tools/apps.json).

```sh
nix run .#myrsweeper
nix run .#myr-files -- --demo --no-config
nix run .#myr-particles -- --no-config
```

## Try Myr interactions

- Shift+H/J/K/L moves between panes. Enter activates the current item.
  Esc cancels an interaction or goes back.
- Type `:` to browse commands. Try `:panes` to reach a pane hidden by a resize.
- Use `:navigationKeys escapeEnter` to select a pane before entering it,
  or `:navigationKeys hl` for parent and open. Apps can reserve lowercase
  `h/l` for local actions such as page turns. Restore the default with
  `:navigationKeys shiftHjkl`.

## Configuration

In any app, run `:style` to preview [pane and screen styles](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/ui-styling.md#interface-styles).
Move with `j/k`, press Enter to keep a style for this session or Esc to cancel.
Try `:style tiles` for borderless panes. Use `:theme` to change the
[palette](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/reference/palettes.md)
or load a [custom theme](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/recipes/themes.md).

- Myr saves theme and navigation choices in `~/.config/<package>/ui.myr`,
  for example `~/.config/myr-monitor/ui.myr`. `$XDG_CONFIG_HOME` overrides
  `~/.config`. To set defaults for all seven apps, put a line such as
  `app { theme: 'paper', style: 'tiles', navigationKeys: 'shiftHjkl' }` in
  `~/.config/myr/preferences.myr`. Per-app settings take precedence.
- Try `:background` for a gradient. To use your own PNG in Kitty, set
  [`backgroundImage`](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/ui-styling.md#choose-a-background)
  in either file.
- Use `--config PATH` to try a different file. Change a
  [Files](apps/files/README.md#try-a-layout) or
  [Monitor](apps/monitor/README.md#try-a-layout) layout while the app runs.
- [Floating panes](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/layout.md#tint-the-screen-behind-a-pane)
  can tint text and graphics while keeping pane backgrounds unchanged.
  Set `app { floatingOverlay: false }` in `ui.myr` to turn the effect off.
  The apps leave `:theme` previews untinted so you can judge the palette.
- Check an override with `--check-config PATH` or write a new
  [editor catalog](docs/catalogs.md) with `--export-catalog PATH`. Both work
  in all seven apps without starting the TUI.
- With `--no-config`, choices last only for the session. To avoid live
  readings or personal files, use the app guide's demo command as well.

## Text and Kitty graphics

Monitor, Files, myread, Particles and Myrsweeper detect Rex and Kitty in
their default builds. On a compatible terminal, run `:graphics` to switch
between images and text. To enable detection for another compatible
terminal, set `MYR_KITTY=1`. Use `MYR_KITTY=0` to disable it. Myr uses
text with `NO_COLOR`, a dumb terminal, GNU Screen or tmux. See [graphics support](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/ui-styling.md#optional-kitty-graphics).

## Development

Start with an app's `src/main.rs` and its default layout in `src/app.myr`.
For [custom drawing](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/ui-styling.md#draw-in-terminal-cells),
see how [Monitor](apps/monitor/src/views/history.rs) draws the same history in
text and pixels, or how [Myrsweeper](apps/sweeper/src/perf.rs) fits performance
readings around the board.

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

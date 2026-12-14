# Myr Monitor

A small btop-style system monitor built with [Myr](https://github.com/erikkrieg/myr). Watch CPU cores, memory, disks, and network traffic in live, rearrangeable panes.

<details>
<summary>Table of contents</summary>

- [Run](#run)
- [Controls](#controls)
- [Configure](#configure)
- [Metric meanings](#metric-meanings)
- [Development](#development)

</details>

![CPU history and core gauges, memory and swap, disk capacity and throughput, and network history](assets/monitor.png)

## Run

You need Nix with flakes enabled and SSH access to the private Myr repository. From the repository root:

```sh
nix develop
cargo run --locked
```

Four panes appear in a sufficiently large terminal. Readings update once a second. CPU and throughput measurements need a second sample before they become available.

To explore with synthetic metrics:

```sh
cargo run --locked -- --demo --no-config
```

With Rust 1.90 or newer already installed, the same Cargo commands work without Nix. Verified on Apple Silicon macOS; other platforms have not been exercised here.

## Controls

| Key | Action |
| --- | --- |
| `c` / `m` / `d` / `n` | Focus CPU / memory / disks / network |
| `p`, then `h` `j` `k` `l` | Move between panes; `Esc` returns to normal mode |
| `Tab` / `Shift-Tab` | Next / previous visible pane |
| `j` / `k`, arrows, mouse wheel | Navigate a table; `j` / `k` and wheel scroll CPU cores |
| `/` | Filter the focused table; `Enter` accepts, `Esc` cancels |
| `s` | Choose the table's sort column and direction |
| `Space` | Mark a row in disks/network; pause or resume sampling in other panes |
| `V`, then `j` / `k` | Select a range in a table |
| `y` / `:yank` | Copy selected table rows, or the focused row |
| `:pause` | Pause / resume sampling from any pane |
| `?` | Contextual help |
| `:` | Commands, including `panes`, `pause`, `theme`, and `logs` |
| `:theme` | Open the floating theme picker; focus a theme to preview the whole monitor |
| `:logs` (or `:errors`) | Filter and scroll errors from this session |
| `q`, `:q!`, or `Ctrl-c` | Quit |

Click a pane to focus it. On smaller terminals, use its letter or `:panes` to open an omitted pane as a floating pane; `Esc` closes it. Its filter and selected device survive resizing. Escape cancels active filtering or sorting before closing the pane.

`:theme` lists Myr's built-in and configured custom themes. Use `j`/`k`, arrows,
or a row click to preview; `/` filters the list. Enter saves `app.theme` in your
user configuration for the next launch; Esc restores the opening theme without
saving. While filtering, Enter or Esc first finishes or cancels the filter.
Compare the built-in colors in Myr's [palette reference](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/reference/palettes.md).

Sampling, history, selection, and table filters
continue unchanged. Previewing does not write your configuration. A save error stays
in the picker so you can retry or cancel. `--no-config` keeps choices for the session.

## Configure

Myr reads overrides from `~/.config/myr-monitor/ui.myr`, or
`$XDG_CONFIG_HOME/myr-monitor/ui.myr` when set. The file is optional. Changes reload
while the monitor runs; invalid changes leave the previous configuration active
and show an error.

Use `:logs` to read the full message. The logs pane retains up to 100 errors from
the current session, newest first; entries are not written to disk. `/` searches
operations and messages, and live updates keep the current filter and reading
position. Like help and commands, logs can be floating or placed in the grid.

```myr
app { theme: 'slate', intervalMs: 1500, historySeconds: 120 }
pane cpu { title: 'processor' }
pane memory { showHistory: false }

screen monitor [
  cpu     cpu
  memory  network
  disks   disks
] cols < 80 [
  cpu
  memory
]
```

Grids use equal cells and repeated pane names for spans. Supplying a screen layout replaces its built-in layout and size variants. Pane settings alone inherit the layout.

| Setting | Default | Accepted values |
| --- | --- | --- |
| `app.theme` | `'lavender'` | `terminal`, `lavender`, `slate`, `paper`, `catppuccin-mocha`, `catppuccin-latte`, `dracula`, or a configured custom theme |
| `app.intervalMs` | `1000` | `500`–`10000` milliseconds |
| `app.historySeconds` | `60` | `10`–`300` seconds |
| Disk/network `filtering` | `true` | Show filter controls and enable `/` |
| Disk/network `sorting` | `true` | Show sort controls and enable `s`; preserves the current order when disabled |
| `pane.showHistory` | `true` | Show the CPU, memory, or network history chart |
| Pane `title`, `border`, `floating` | [Built-in configuration](../src/app.myr) | Myr pane presentation settings |

Try the [tested configuration example](../examples/README.md#system-monitor) for
a layout with logs in the main grid.

Custom palettes and reusable JSON5 theme files use Myr's
[theme configuration](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/recipes/themes.md).
Changes to the selected theme file reload live. Invalid edits keep the last good
palette; an unavailable theme in the picker shows an error without changing the
preview. A valid configuration reload reapplies the configured theme. `NO_COLOR`
disables palette colors.

`:editConfig`, `:editScreenConfig`, and `:editPaneConfig` use Myr's scoped configuration editor and `$EDITOR`. For a temporary configuration file:

```sh
cargo run --locked -- --config /tmp/monitor.myr
```

## Metric meanings

- **CPU:** average usage across logical cores, individual core gauges, and 1/5/15-minute load averages. History uses elapsed seconds, not sample counts.
- **Memory:** used and available RAM, total RAM, and swap usage, as reported by the operating system.
- **Disks:** mounted volume capacity and read/write throughput where the OS exposes it. The bar represents used space. Volumes can share storage—particularly APFS volumes—so their capacities are not added together.
- **Network:** receive/transmit rates for the selected non-loopback interface, plus cumulative interface counters. Values are bytes per second, with binary units. Interfaces can overlap, such as a VPN and its physical interface, so there is no aggregate traffic total.

An em dash means a rate is not yet available, including the first sample or a counter reset. Pause stops collection and freezes the display. Resume establishes fresh counter baselines before calculating rates again.

## Development

This repository consumes Myr through Git, outside the framework workspace. Sampling and bounded histories belong to the app; Myr supplies modal input, tables, pane focus, responsive layouts, help, commands, and configuration editing/reload.

[Framework assessment](framework-feedback.md) records what worked and where integration required extra code.

Inside `nix develop`, run these serially:

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked
python3 -B tools/terminal_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
python3 -B tools/framework_panes_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
```

The terminal check exercises the built binary, validates terminal restoration, checks live configuration changes, and regenerates the synthetic screenshot. PNG rendering uses macOS Menlo. It also briefly samples live metrics without saving a live screenshot. Dependencies and build output stay in `.cargo-home` and `target`.

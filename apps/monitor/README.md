# Myr Monitor

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

A read-only system monitor built with [Myr](https://github.com/erikkrieg/myr).
Watch CPU, memory, disks and network traffic, then inspect a process,
mounted volume or network interface.

<details>
<summary>Table of contents</summary>

- [Run](#run)
- [Inspect a reading](#inspect-a-reading)
- [Controls](#controls)
- [Configure](#configure)
- [Try a layout](#try-a-layout)
- [Metric meanings](#metric-meanings)
- [Development](#development)

</details>

![CPU history and core gauges, memory and swap, disk capacity and throughput, and network history](docs/monitor.png)

## Run

Use [Rust or the Nix shell](../../README.md#run). From the repository root,
enter the Monitor workspace and start with fictional readings.

```sh
cd apps/monitor
cargo run --locked -- --demo --no-config
```

1. Look for **myr monitor · demo** and press `n` to focus **network**.
   At 80 columns the table opens in a floating pane.
2. Type `/en1` and press Enter. The filter stays active as samples arrive.
3. Press `s` to see sort choices and Esc to cancel. If the pane is
   floating, Esc closes it. Press `q` to quit.

To sample this computer, run `cargo run --locked` from `apps/monitor`.
Readings update once a second. CPU and throughput need a second sample.

Rex and Kitty start with shaded line graphs for CPU, memory, download and
upload history. Other terminals get text graphs. To compare the same readings,
type `:pause`, then `:graphics` and press Enter. Repeat `:graphics` to
switch back and `:pause` to resume.

## Inspect a reading

1. Press `m` to focus memory, then Enter. Processes opens with the largest
   resident memory users first. In the demo, `atlas-index` is at the top.
2. Use `j` and `k` to move. At 120 columns and 24 rows or larger, the
   selected process's CPU and memory graphs appear beside the list.
3. Type `/243` and press Enter to keep the filter. In the demo this finds
   `pixel-forge`. Press Enter again to inspect it full-screen.
4. Press Esc to return to the filtered list. Press Esc again to return
   to memory. `Shift+P` reopens the list with your filter and sort.

From CPU, Enter ranks the matching processes by CPU usage. From disks
or network, Enter shows the selected device's rates, recent peaks and
history. Esc returns to the same pane, even when it was floating.

## Controls

| Key | Action |
| --- | --- |
| `c` / `m` / `d` / `n` | Focus CPU / memory / disks / network |
| `Shift+P` / `:processes` | Open the process list from the dashboard |
| `Enter` | Rank processes from CPU or memory, or inspect the focused table row |
| `Esc` | Cancel editing, clear marks, close a float or go back one screen |
| Shift+H/J/K/L | Move focus left, down, up or right |
| `Tab` / `Shift-Tab` | Next / previous visible pane, including while editing a device filter |
| `j` / `k`, arrows, mouse wheel | Navigate a table; `j` / `k` and wheel scroll CPU cores |
| `/` | Filter the focused table; `Enter` accepts, `Esc` cancels |
| `Ctrl-p` | Choose another pane while editing a device filter |
| `s` | Choose the table's sort column and direction |
| `Space` | Mark a row in a table or pause and resume sampling in a display pane |
| `V`, then `j` / `k` | Select a range in a table |
| `y` / `:yank` | Copy selected table rows, or the focused row |
| `:pause` | Pause / resume sampling from any pane |
| `:graphics` | Toggle text and Kitty graphs for this session on compatible terminals |
| `:graphics text` / `:graphics kitty` | Choose a graph mode directly |
| `?` | Contextual help |
| `:` | Commands, including `panes`, `pause`, `theme`, and `logs` |
| `:theme` | Open the floating theme picker; focus a theme to preview the whole monitor |
| `:logs` (or `:errors`) | Filter and scroll errors from this session |
| `q`, `:q!`, or `Ctrl-c` | Quit |

The table describes the default navigation profile. Use `:navigationKeys escapeEnter`
to select panes with the arrow keys and enter them with `Enter`. The footer
distinguishes screen navigation from interaction inside the pane.
`:navigationKeys shiftHjkl` restores the default.

Click a pane to focus it. On smaller terminals, use its letter or `:panes` to
open a pane omitted by the current size variant. Switching focus by mouse,
keyboard, chooser or resize keeps a device filter draft. Return to the table
and press `Esc` to restore the previous query, surviving cursor and marks
against the latest sample, or `Enter` to keep the draft. Escape cancels an
active filter or sort before closing a floating pane.

During a live range selection the starting device and cursor follow their IDs.
The range includes the rows between them in the current sort order. If either
endpoint disappears, the range ends and surviving explicit marks remain.
`Space` commits a range to marks. In bordered tables `*` marks rows beside
the cursor indicator. The footer counts explicit marks, including hidden ones.
Copy includes all columns, with visible selections in display order followed
by hidden marks in ID order. Only visible copied cells flash. With no selection
and no current row, the clipboard stays unchanged.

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
while the monitor runs. Invalid changes leave the previous configuration active.
The footer shows the validation reason before the sampling interval and history.

Use `:logs` to read the full message with its file path, line and column.
The logs pane keeps up to 100 errors in memory for the current session, newest
first. Use `/` to search operations and messages. Live updates keep the current
filter and reading position. Like help and commands, logs can be floating or
placed in the grid.

```myr
app { theme: 'slate', intervalMs: 1500, historySeconds: 120 }
pane cpu { title: 'processor' }
pane memory { showHistory: false }

screen monitor [
  cpu     cpu
  memory  network
  disks   disks
] rows < 21 [
  cpu
] cols < 80 || rows < 30 [
  cpu
  memory
]
```

Grids use equal cells and repeated pane names for spans. Supplying a screen layout replaces its built-in layout and size variants. Pane settings alone inherit the layout.
The first focusable pane supplies initial focus, so `screen monitor [ network ]`
also works. Conditions use the whole terminal. Allow three rows for the header
and footer. Both the built-in and sample layouts start at 30×12.
The sample with logs stacks CPU and memory from 21 rows and shows all five
panes at 90×30. Narrow tables hide optional columns first.

| Defaults in `app` | Accepted values |
| --- | --- |
| `theme: 'lavender'` | Any built-in theme or configured custom theme |
| `graphics: 'kitty'` | Prefer `'kitty'` when supported or start with `'text'` |
| `intervalMs: 1000` | `500` to `10000` milliseconds between samples |
| `historySeconds: 60` | `10` to `300` seconds of history |

The built-in themes are `terminal`, `lavender`, `slate`, `paper`,
`catppuccin-mocha`, `catppuccin-latte` and `dracula`.

Set `app { graphics: 'text' }` to start with text and keep the toggle.
For another terminal that supports the Kitty graphics protocol, try
`MYR_KITTY=1`. With `MYR_KITTY=0` or `NO_COLOR` set, Monitor uses text
and omits the command.

| Pane defaults | Effect |
| --- | --- |
| `filtering: true` | Enable `/` in disks, network and processes. Process filters match names and PIDs. |
| `sorting: true` | Enable `s` in disks, network and processes. |
| `showHistory: true` | Show history in CPU, memory, network, processes and details. |

Myr's `title`, `border` and `floating` settings control pane presentation.
See the [built-in configuration](src/app.myr) for each pane's defaults.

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

## Try a layout

[monitor.myr](examples/monitor.myr) uses Catppuccin Mocha, keeps two
minutes of history and puts the logs beside the disk and network tables.

```sh
sample_config=$(mktemp -d) &&
  cp examples/monitor.myr "$sample_config/ui.myr" &&
  cargo run --locked -- --demo --config "$sample_config/ui.myr"
```

Open `:logs` to focus diagnostics. In the temporary copy, set
`intervalMs: 0`. The app keeps the last working layout and logs an error.
Type `/config` to filter the log. Restore `1000` to clear the error
on the next reload.

## Metric meanings

- **CPU:** average usage across logical cores, individual core gauges, and 1/5/15-minute load averages. History uses elapsed seconds, not sample counts.
- **Memory:** used and available RAM, total RAM, and swap usage, as reported by the operating system.
- **Processes** show CPU relative to one logical core. A process using two
  full cores reads 200%. The system graph above the table averages all cores.
  Memory is resident RAM. Read and Written are cumulative disk I/O reported
  by the OS for that process. Available processes and counters depend on OS
  permissions. Monitor requests no command arguments or environment variables.
- **Disks:** mounted volume capacity and read/write throughput where the OS exposes it. The bar represents used space. Volumes can share storage—particularly APFS volumes—so their capacities are not added together.
- **Network:** receive/transmit rates for the selected non-loopback interface, plus cumulative interface counters when space permits. Down and Up histories use separate labeled plots with a shared time window and rate ceiling. Values are bytes per second, with binary units. Interfaces can overlap, such as a VPN and its physical interface, so there is no aggregate traffic total.

An em dash means a rate is not yet available, including the first sample or a counter reset. Pause stops collection and freezes the display. Resume establishes fresh counter baselines before calculating rates again.

The process list follows the selected PID and start time as rows reorder.
When a process exits, its history is dropped. An open detail view reports
the exit even if a new process receives the same PID.

## Development

Start with [main.rs](src/main.rs), then follow a sample from
[metrics.rs](src/metrics.rs) to the [network table](src/views.rs).
The [history widget](src/views/history.rs) pairs a Braille chart with a
[pixel renderer](src/views/history/pixels.rs) using Myr’s `Graphic`.
Both use the same time window and scale. Build with
`cargo build --locked --no-default-features` for a text-only binary.

Monitor implements `ConfiguredApplication`.
Its [pane selector](src/content.rs) borrows the latest sample and
retained widgets while Myr routes input. The [framework assessment](docs/framework-feedback.md)
explains how the app uses Myr for focus, tables and configuration.

Follow a [process sample](src/metrics/process.rs) through the
[process table](src/views/processes.rs) and its [detail view](src/views/details.rs).
The [screen routes](src/routes.rs) keep selections independent of row positions.
`AppSession::navigate` checks a detail view before switching to it. The
[monitor](src/main.rs) collects samples on each tick while Myr watches
for configuration changes.

```sh
cargo test --locked
```

To profile changing synthetic network snapshots, run the ignored measurement
separately in the release test binary.

```sh
cargo test --locked --release --bin myr-monitor views::refresh::changing_device_snapshots -- --exact --ignored --nocapture --test-threads=1
```

It reports elapsed times and allocation requests on the test thread, including
reallocations. The counter wraps the system allocator only in release tests.
Table construction includes formatting and rank creation. Applying cached
ranks, matching, painting and key-to-frame timings use an in-memory terminal.
Compare repeated runs on the same target and profile.

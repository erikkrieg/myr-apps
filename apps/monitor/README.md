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
3. Press `s` to see sort choices and Esc to cancel. Press Esc again to
   close a floating pane. Press `q` to quit.

To sample this computer, run `cargo run --locked` from `apps/monitor`.
Readings update once a second. CPU and throughput need a second sample.

In Rex or Kitty, run `:pause` to freeze the readings. Run `:graphics` to
compare shaded line graphs with text charts for the same samples. Repeat
`:graphics` to switch back and `:pause` to resume.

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

These keys use the [default navigation profile](../../README.md#try-myr-interactions).

Click a pane to focus it. On smaller terminals, use its letter or `:panes` to
open a pane omitted by the current size variant. Switching focus by mouse,
keyboard, chooser or resize keeps a device filter draft. Return to the table
and press `Esc` to restore the previous query, surviving cursor and marks
against the latest sample, or `Enter` to keep the draft. Escape cancels an
active filter or sort before closing a floating pane.

A range follows its starting row and cursor as devices reorder. If either
disappears, the range ends and surviving marks remain. Space commits a
range to marks. The footer includes hidden marks in its count. Copy puts
visible selections first and hidden marks in ID order. Only visible cells
flash. [Table selection](https://github.com/erikkrieg/myr/blob/main/crates/myr/docs/reference/tables.md#use-stable-row-identities)
explains how Myr tracks each row.

## Configure

Save [user settings](../../README.md#configuration) in
`~/.config/myr-monitor/ui.myr`. If a change fails validation, Monitor
keeps the previous settings and shows the reason in the footer.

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

A new grid replaces the built-in grid and **all** its size variants.
Settings alone preserve them. Conditions use the whole terminal.
Allow three rows for the header and footer. The built-in layout fits
30 columns by 12 rows. Focus starts on the first focusable pane, so
`screen monitor [network]` works too.

| Defaults in `app` | Accepted values |
| --- | --- |
| `theme: 'lavender'` | Any built-in theme or configured custom theme |
| `graphics: 'kitty'` | Prefer `'kitty'` when supported or start with `'text'` |
| `intervalMs: 1000` | `500` to `10000` milliseconds between samples |
| `historySeconds: 60` | `10` to `300` seconds of history |

See [text and Kitty graphics](../../README.md#text-and-kitty-graphics)
for terminal detection and overrides.

| Pane defaults | Effect |
| --- | --- |
| `filtering: true` | Enable `/` in disks, network and processes. Process filters match names and PIDs. |
| `sorting: true` | Enable `s` in disks, network and processes. |
| `showHistory: true` | Show history in CPU, memory, network, processes and details. |

Myr's `title`, `border` and `floating` settings control pane presentation.
See the [built-in configuration](src/app.myr) for each pane's defaults.

Use `:editConfig`, `:editScreenConfig` or `:editPaneConfig` with `$EDITOR`
to edit all settings, the screen or the current pane. Try this on the temporary
copy below.

## Try a layout

[monitor.myr](examples/monitor.myr) uses Catppuccin Mocha, keeps two
minutes of history and puts logs beside disks and network at 90 columns
by 30 rows. In smaller windows it shows CPU and memory, or just CPU
below 21 rows.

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

| View | How to read it |
| --- | --- |
| CPU | Average across logical cores, individual gauges and 1, 5 and 15 minute load averages. History uses elapsed seconds. |
| Memory | Used, available and total RAM, plus swap usage reported by the OS. |
| Processes | CPU per logical core, resident RAM and cumulative disk reads and writes. Two busy cores can give one process 200% CPU. |
| Disks | Capacity, used space and throughput per mounted volume. Volumes can share storage, so adding their capacities could count the same space twice. |
| Network | Receive and transmit rates in bytes per second with a shared scale. A VPN and its physical interface can count the same traffic. |

An em dash means the rate is unavailable, for example after a counter reset.
Pause stops collection. Resume takes a fresh sample before computing rates.

The process table tracks PID and start time. An open detail reports when
a process exits, even if a new process reuses its PID. OS permissions
affect available counters. Monitor doesn't request command arguments or
environment variables.

## Development

[Follow a sample through Monitor](docs/framework-feedback.md) to see how
`WakeHandle` signals new data, tables retain selection and Myr restores
focus after a drill-down. The [history widget](src/views/history.rs) pairs
a Braille chart with a [pixel renderer](src/views/history/pixels.rs).
Build with `cargo build --locked --no-default-features` for text only.

```sh
cargo test --locked
```

To profile changing synthetic network snapshots, run the ignored measurement
separately in the release test binary.

```sh
cargo test --locked --release --bin myr-monitor \
  views::refresh::changing_device_snapshots -- \
  --exact --ignored --nocapture --test-threads=1
```

It reports elapsed times and allocation requests on the test thread, including
reallocations. The counter wraps the system allocator only in release tests.
Table construction includes formatting and rank creation. Applying cached
ranks, matching, painting and key-to-frame timings use an in-memory terminal.
Compare repeated runs on the same target and profile.

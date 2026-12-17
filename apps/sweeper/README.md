# myrsweeper

Minesweeper with mouse controls, Vim-style movement, and Myr's configurable panes.
Reveal the safe cells, flag the mines, and keep the same game while rearranging the UI.

<details>
<summary>Table of contents</summary>

- [Play](#play)
- [Controls](#controls)
- [Configure](#configure)
- [Inside the sample](#inside-the-sample)
- [Checks](#checks)

</details>

![A partially cleared Minesweeper board beside the game status and controls.](../../docs/assets/sweeper.png)

## Play

From the repository root, enter the [development shell](../../README.md#run) and launch the app.

```sh
nix develop
cargo run --locked -p myrsweeper
```

With Rust 1.90+ installed, the Cargo command also works without Nix.

Start at a different difficulty, or try a reproducible board without saved UI settings:

```sh
cargo run --locked -p myrsweeper -- --difficulty expert
cargo run --locked -p myrsweeper -- --seed 42 --no-config
```

The first reveal and its neighboring cells contain no mines. Numbers count mines
in the eight adjacent cells. Reveal every safe cell to win; flags are reminders,
not a requirement for winning. The timer starts on the first reveal and stops
on win or loss. It keeps running while help or another pane is open.

| Difficulty | Board | Mines |
| --- | --- | --- |
| Beginner | 9 × 9 | 10 |
| Intermediate | 16 × 16 | 40 |
| Expert | 30 × 16 | 99 |

The seed and first revealed position determine the initial board. Later games use
new seeds. Games are kept in memory for the current session.

## Controls

| Input | Action |
| --- | --- |
| `hjkl` / arrows | Move the board cursor |
| `Enter`, `Space`, left-click | Reveal a cell; on a revealed number, clear neighbors if its flags match |
| `f` / right-click | Flag or unflag a covered cell |
| `c` / middle-click | Clear neighbors of a revealed number when adjacent flags match |
| `n` / `:newGame` | Open the difficulty selector; `j/k` chooses, `Enter` starts, `Esc` cancels |
| `b` | Focus board |
| Shift+H/J/K/L | Move focus between interactive panes when several are visible |
| `Tab` / `Shift-Tab` | Cycle visible interactive panes |
| `?` / `:` | Contextual help / commands |
| `:theme` / `:panes` | Preview themes / choose a pane |
| `q`, `:q!`, `Ctrl-c` | Quit |

Incorrect flags can cause a mine to be revealed when clearing neighbors. After a
loss, `*` shows a mine and `x` marks an incorrect flag. On small terminals, the
board viewport follows the cursor. The header keeps the timer and flag count visible
when the status pane is omitted. Status is display-only: clicks leave keyboard
focus unchanged, and pane navigation skips it. The visible brackets mark the cursor
even without color.

## Configure

Myr reads optional overrides from `~/.config/myrsweeper/ui.myr` (or
`$XDG_CONFIG_HOME/myrsweeper/ui.myr`). `--config PATH` chooses another file;
`--no-config` keeps theme choices session-only.

```myr
app { theme: 'dracula' }
pane board { title: 'minefield' }
pane status { border: false, focusable: false }

screen game { floating: ['newGame', 'help', 'commands'] } [
  board board
  status status
] cols < 60 [
  board
]
```

Changes reload without resetting the board, flags, cursor, or clock. Invalid
configuration leaves the previous layout active and shows the error in the footer.
Use `:editConfig`, `:editScreenConfig`, or `:editPaneConfig` to edit effective
settings in `$EDITOR`. Accepting a theme saves it to the user configuration.

`board`, `newGame`, `help`, and `commands` can be arranged in the grid or
listed as floating panes. Status defaults to `focusable: false`: it stays in the
grid but is skipped by focus navigation and the pane chooser. Override it with
`pane status { focusable: true }` to enable focus, scrolling and floating access.
Myr's `themes` and `panes` widgets are also available.
For example, move `newGame` into the grid and remove it from the `floating` list to
keep difficulty choices visible. A selection starts a new game only when accepted.

## Inside the sample

| App owns | Myr provides |
| --- | --- |
| Mine generation, flags, flood fill, adjacent-cell clearing, win/loss and clock | Terminal lifecycle and event delivery |
| Board coordinate mapping, cursor and viewport | Widget input composition and modal pane navigation |
| New-game semantics | Table selection, contextual help and commands |
| Game state shared by board and status widgets | Responsive layouts, floating panes, themes and live configuration |

The [game model](src/lib.rs) does not use Myr. The [board widget](src/views.rs)
borrows it for rendering and emits domain messages for reveals, flags and clearing.
The app applies those messages. Status opts out of focus through its `.myr` pane
settings; the user can override that choice. The difficulty table uses a framework
widget.

Myr routes left, right and middle mouse presses through pane focus before the
board interprets them. The app supplies cell hit-testing and game actions.

## Checks

Inside the development shell:

```sh
cargo test --locked -p myrsweeper
cargo clippy --locked -p myrsweeper --all-targets -- -D warnings
cargo build --locked -p myrsweeper
python3 -B tools/sweeper_terminal_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
```

Tests use fixed board fixtures and seeded generation. The terminal check covers
mouse/keyboard interaction, utility panes, themes, layout reload, small viewports
and terminal restoration. Tested on Apple Silicon macOS; screenshot capture uses
Menlo, as the other sample checks do.

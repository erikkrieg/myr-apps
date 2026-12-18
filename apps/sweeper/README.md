# myrsweeper

Minesweeper with mouse controls, Vim-style movement, and Myr's configurable panes.
Reveal the safe cells, flag the mines, and keep the same game while rearranging the UI.

<details>
<summary>Table of contents</summary>

- [Play](#play)
- [Controls](#controls)
- [Performance display](#performance-display)
- [Optional graphics](#optional-graphics)
- [Configure](#configure)
- [Inside the sample](#inside-the-sample)
- [Checks](#checks)

</details>

![A partially cleared board with the timer, flags and safe-cell progress in the title line.](../../docs/assets/sweeper.png)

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
| Scroll over the board or run `:zoomIn` / `:zoomOut` | Zoom in / out one step |
| Click or drag the slider above the board | Set the size directly |
| Click **Fit**, press `=` or run `:zoomReset` | Fit the whole board and keep it fitted on resize |
| `Enter`, `Space`, left-click | Reveal a cell; on a revealed number, clear neighbors if its flags match |
| `f` / right-click | Flag or unflag a covered cell |
| `c` / middle-click | Clear neighbors of a revealed number when adjacent flags match |
| `n` / `:newGame` | Choose a difficulty with `j/k` and `Enter`, or click a row to start. `Esc` cancels. |
| `b` | Focus board |
| `t` | Open detailed status and controls. Press `Esc` to return to the board. |
| Shift+H/J/K/L | Move focus between interactive panes when several are visible |
| `Tab` / `Shift-Tab` | Cycle visible interactive panes |
| `?` / `:` | Contextual help / commands |
| `:perf` | Show or hide the floating performance display |
| `:theme` / `:panes` | Preview themes / choose a pane |
| `q`, `:q!`, `Ctrl-c` | Quit |

Incorrect flags can cause a mine to be revealed when clearing neighbors. After a
loss, `*` shows a mine and `x` marks an incorrect flag. On small terminals, the
board viewport follows the cursor. The text cursor uses brackets, a single `›`
at two columns, and reverse video at one column. These work without color.
When adjacent column numbers would touch, text and tile views label column 1
and every fifth column.

Text, Kitty tiles and Voxel Island use the same single title line. It shows
the game state, elapsed minutes and seconds, flags placed out of total mines,
and safe cells cleared out of all safe cells. Narrow windows use `F` and `S`
and omit totals when space runs out. Press `t` for the full counts.

The game starts at 3 × 1 terminal cells per tile. Scroll over the board or
click the ends of the slider to zoom one step. On narrow panes the slider
gives way to **Fit**. The terminal keeps its `+` and `-` shortcuts.

Text has seven whole-cell sizes. Both graphics views use quarter-column
steps, up to 25 sizes. The percentage shows the tile width relative to the
largest supported zoom. Text rounds to the nearest whole size and remembers
the finer setting when you switch back to graphics.

**Fit** is underlined while active. It refits when you resize the window,
switch views or start a new game. On Voxel Island it includes the treetops,
shore and waterfall. On a tight board, the outer scenery can compress to
keep each tile clickable. If even the smallest board cannot fit, the viewport
follows the cursor. Scrolling from **Fit** resumes manual zoom at that size.

## Performance display

Run `:perf` on the board or start with `--perf`. The readings float
in the space around the board. When the grid fills the pane, a compact
badge shares the board heading with the zoom controls. The app footer,
grid size and mouse targets stay in place.
Hold a movement key and compare the same path in each view.

| Reading | Meaning |
| --- | --- |
| **fps** | Game frames that Myr flushed to the terminal in the last second. An idle text board can show zero. |
| **cursor** | Distinct cursor updates sent / accepted moves. For example, `6/8` means eight moves produced six visible position changes in the output. |
| **move max** | Longest time from handling the first move in a frame to flushing it. The count and time stay visible until the next move after a one-second pause. |
| **last edit** | Time from handling a flag, reveal or chord until the frame with the changed cells finishes flushing. If several edits share a frame, timing starts with the first. |
| **frame** | Average / maximum time to draw and flush a frame. |
| **Kitty** | Graphics bytes sent per second, including uploads, placements and deletions. |
| **scene** | Completed island updates per second. The game can send one update in several frames to keep the cursor responsive. |

The meter samples a rolling second four times per second and ignores
refreshes of the meter itself. It measures the game through terminal
output. Keyboard repeat delays and the terminal's final display time
are outside that measurement. Changing views starts a fresh comparison.

## Optional graphics

The default build uses text. Build with the `kitty` feature for pixel tiles
in Rex or Kitty.

```sh
cargo run --locked -p myrsweeper --features kitty -- --seed 42
```

For all three views, build with `voxel`. Pass `--voxel` to start on
**Voxel Island**. Omit the flag to start with pixel tiles.

```sh
cargo run --locked -p myrsweeper --features voxel -- --voxel --seed 42 --no-config
```

Press `v` on the board to cycle through pixel tiles, Voxel Island and text.
The `kitty` build cycles between tiles and text. Switching views preserves
your cursor, flags, opened cells and clock. Press `n`, then Enter to play
on a new island with the same view. Each seed shapes the ridges, shoreline
and groves. Some islands are dry. Others have a stream that follows the bank,
crosses the board, ends in a pond or spills over the edge. Stream tiles play
like grass tiles. A small bridge keeps a clue readable over moving water.

| Voxel Island control | Action |
| --- | --- |
| `u` / `:cursor` | Cycle the cursor style on the current island |
| `d` | Switch between digits and dots for adjacent mine counts |
| `m` | Pause or resume motion while the game clock keeps running |
| `r` after a loss | Replay the blast without changing the result |

Use `hjkl` or the arrow keys to move, or click a tile. **Halo** marks
the selected tile with an ivory outline, gold corners and a dark edge.
Covered tiles catch a little light. Flags and open clues keep their colors.
Press `u` to try **Amber** (gold), **Compass** (four pointers),
**Spotlight** (dim surroundings), **Glove** (pixel hand) and **Tracer**
(moving dashes). Press again to return to Halo. All six frame the tile
without raising it. Your choice lasts through new games and view changes
until you quit. Pausing motion also stops Tracer.

A blast cuts a stepped crater into the mine's cell and its eight neighbors.
Mines within that footprint trigger the next wave. Broken pennants show
misplaced flags after a loss. If you hit a mine with motion paused, the final
craters appear immediately. Replaying resumes motion.

You can also click the motion, clue, cursor and replay controls along the
bottom of the board. A paused island shows a highlighted resume control at the
top. While a dialog is open, the island stays visible and still behind it.

When the terminal reports focus loss, island animation stops. Switching
back resumes motion unless you paused it with `m`. During a game, the
clock keeps time while you are away. A terminal that opens a tab in the
background may send no initial focus event, so motion can start there too.

[Minesweeper's app settings](src/app.myr) prefer Kitty when the terminal
supports it and fall back to text elsewhere. To start in text even on a
compatible terminal, add this setting to your [configuration](#configure).

```myr
app { graphics: 'text' }
```

From any ordinary pane, `:graphics` switches between text and the current
graphical view. Use `:graphics text` or `:graphics kitty` to select the
backend for this session. These commands leave your settings file alone.

Myr recognizes Rex and Kitty from the terminal environment. For another terminal
with compatible graphics, set `MYR_KITTY=1` for the command above. Set
`MYR_KITTY=0` to hide the toggle. Without the feature or in `NO_COLOR`, dumb,
screen or tmux sessions, the board stays in text.

## Configure

Myr reads optional overrides from `~/.config/myrsweeper/ui.myr` (or
`$XDG_CONFIG_HOME/myrsweeper/ui.myr`). `--config PATH` chooses another file;
`--no-config` skips user overrides and keeps theme choices session-only.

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

By default the board uses the full width. The status, new game, help and
command panes float over it on demand. The example above docks status below
the board and sets `focusable: false` to skip it during focus navigation.
Remove that setting to focus and scroll through the docked pane.
Myr's `themes` and `panes` widgets are also available.
For example, move `newGame` into the grid and remove it from the `floating` list to
keep difficulty choices visible. A selection starts a new game only when accepted.

## Inside the sample

| App owns | Myr provides |
| --- | --- |
| Mine generation, flags, flood fill, adjacent-cell clearing, win/loss and clock | Terminal lifecycle and event delivery |
| Board coordinate mapping, cursor and viewport | Widget input composition and modal pane navigation |
| [Tile artwork](src/graphics.rs) and visible cell state | `Graphic` pairs each text cell with an optional image and handles placement and cleanup |
| [Voxel Island](src/voxel.rs), its scenery, animations and hit-testing | A depth-tested `Scene`, a `Canvas` for overlays, compressed Kitty frames and a wake-up deadline |
| New-game semantics | Table selection, contextual help and commands |
| Game state shared by board and status widgets | Responsive layouts, floating panes, themes and live configuration |

At whole-cell sizes, the pixel view gives `Graphic` a text cell and a closure
that fetches cached artwork. Myr calls the closure only on graphics frames.
On a cache miss, `Image::from_fn` builds the tile in pixel order. At fractional
sizes, the game draws the tiles on a continuous grid so they stay equally
wide. The game uses the active palette's `rgb_or` colors and drops cached
artwork when the palette changes.

The [grid](src/grid.rs) computes the viewport and mouse targets for each
view. The game measures terminal cell pixels and uses a 20 × 40 estimate if
the terminal doesn't report them. Graphics render at or above the display
resolution, with a 189 × 168 pixel ceiling per tile. Larger fonts can reduce
the maximum zoom. If even the smallest step exceeds that limit, the board
uses text.

The game divides fractional tile grids and voxel islands into
[patches](src/graphics/patches.rs) that meet at terminal cell boundaries.
When you move the cursor, the game restores the patches at the old position
and draws the cursor at the new one. Kitty reuses the unchanged images.
Each upload stays within 4,096,000 pixels.

The game loop owns the board and applies input in order. In graphical
terminals the app opts into `Application::background_output`. Myr sends
one frame at a time through a background writer. While it encodes and
flushes images, the game can keep accepting input and updating the board.

The island keeps terrain in memory as you pan. Its
[renderer](src/voxel/animation.rs) gives cell edits and landscape animation
separate workers. A flag or reveal redraws the affected region without
waiting for the next wind or water update. Workers read snapshots, and the
game discards stale results so an older frame can't undo a move. Clues,
cursors and mouse targets follow the visible tile surfaces.

The [game model](src/lib.rs) does not use Myr. The [board widget](src/views.rs)
borrows it for rendering and emits domain messages for reveals, flags and clearing.
The app applies those messages. The title and optional status pane read the
same game state and clock. The difficulty table uses a framework widget.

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

Run each graphics check against its matching build.

```sh
cargo test --locked -p myrsweeper --features kitty
cargo build --locked -p myrsweeper --features kitty
python3 -B tools/sweeper_graphics_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"

cargo test --locked -p myrsweeper --features voxel
cargo build --locked -p myrsweeper --features voxel
python3 -B tools/sweeper_voxel_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
```

Tests use fixed board fixtures and seeded generation. The terminal check covers
mouse/keyboard interaction, utility panes, themes, layout reload, small viewports
and terminal restoration. Tested on Apple Silicon macOS; screenshot capture uses
Menlo, as the other sample checks do.

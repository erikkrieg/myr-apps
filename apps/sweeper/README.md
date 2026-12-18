# myrsweeper

Minesweeper with mouse controls, Vim-style movement, and Myr's configurable panes.
The same game works in text, as pixel tiles and on a 3D island. To see how
Myr draws each view, [follow a cell through the example](#inside-the-sample).

<details>
<summary>Table of contents</summary>

- [Play](#play)
- [Controls](#controls)
- [Optional graphics](#optional-graphics)
- [Performance display](#performance-display)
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

Try Expert, or use a fixed seed and ignore saved UI settings.

```sh
cargo run --locked -p myrsweeper -- --difficulty expert
cargo run --locked -p myrsweeper -- --seed 42 --no-config
```

The first reveal and its neighboring cells contain no mines. Numbers count mines
in the eight adjacent cells. You win when you reveal every safe cell. Flags
are optional reminders. The timer starts on the first reveal and stops on
win or loss. It keeps running while help or another pane is open.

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
| `Enter`, `Space`, left-click | Reveal a cell. On a number, clear neighbors if the flag count matches. |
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
loss, the text view shows `*` for mines and `x` for incorrect flags. On small terminals, the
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

## Optional graphics

The default build uses text. Build with the `kitty` feature for pixel tiles
in Rex or Kitty.

```sh
cargo run --locked -p myrsweeper --features kitty -- --seed 42
```

For all three views, enable `voxel`. Use a release build for smooth animation.
Pass `--voxel` to start on **Voxel Island** or omit it to start with pixel tiles.

```sh
cargo run --release --locked -p myrsweeper --features voxel -- --voxel --seed 42 --no-config
```

| Kitty tiles | Voxel Island |
| --- | --- |
| ![A flagged pixel board with 48 safe cells open.](../../docs/assets/sweeper-tiles.png) | ![The same 48 open cells on a grassy island with a stream.](../../docs/assets/sweeper-island.png) |

To reproduce the board above with seed 42, press `f` to flag the first cell,
move right once, then press `Enter`.

Press `v` on the board to cycle through pixel tiles, Voxel Island and text.
The `kitty` build cycles between tiles and text. Switching views preserves
your cursor, flags, opened cells and clock. Press `n`, then `Enter` to play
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
craters appear immediately.

Press `r` or click **replay** at any point to restart the chain from the
first mine. Replaying resumes motion. If you press repeatedly, the chain
continues from the last press without queuing extra replays.

You can also click the motion, clue, cursor and replay controls along the
bottom of the board. A paused island shows a highlighted resume control at the
top. While a dialog is open, the island stays visible and still behind it.

When the terminal reports focus loss, island animation stops. Switching
back resumes motion unless you paused it with `m`. During a game, the
clock keeps time while you are away. A terminal that opens a tab in the
background may send no initial focus event, so motion can start there too.

[Myrsweeper's app settings](src/app.myr) prefer Kitty when the terminal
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

## Performance display

Run `:perf` on the board or start with `--perf`. The readings float
in the space around the board. When the grid fills the pane, a compact
badge shares the board heading with the zoom controls. The app footer,
grid size and mouse targets stay in place.
Hold a movement key and compare the same path in each view.

| Reading | Meaning |
| --- | --- |
| **fps** | In graphics views, frames with image updates flushed in the last second. In text, game redraws. An idle board can show zero. |
| **cursor** | Distinct cursor updates sent / accepted moves. For example, `6/8` means eight moves produced six visible position changes in the output. |
| **move max** | Longest time from handling the first move in a frame to flushing it. The count and time stay visible until the next move after a one-second pause. |
| **last edit** | Time from handling a flag, reveal or chord until the frame with the changed cells finishes flushing. If several edits share a frame, timing starts with the first. |
| **frame** | Average / maximum time to draw and flush a frame. |
| **Kitty** | Graphics bytes sent per second, including uploads, placements and deletions. |
| **scene** | Completed island updates per second. A local effect counts when its patches finish sending, even if scenery is still in progress. |

Frame rate, scene rate and traffic use the same rolling second, sampled
four times per second. Refreshing the meter alone adds no frames.
The meter measures the game through terminal output. Keyboard repeat
delays and the terminal's final display time are outside that measurement.
Changing views starts a fresh comparison.

To compare explosions on the same board, start this release build in a
graphics-capable terminal.

```sh
cargo run --release --locked -p myrsweeper --features voxel -- \
  --voxel --perf --difficulty expert --seed 42 --no-config
```

Reveal the first cell at row 1, column 1. Move to row 15, column 2 and
reveal the mine. Press `r` to repeat the seven waves without resetting the
board. Keep the window size and zoom fixed while comparing runs.

## Configure

Myr reads optional overrides from `~/.config/myrsweeper/ui.myr` (or
`$XDG_CONFIG_HOME/myrsweeper/ui.myr`). `--config PATH` chooses another file.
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

Start at [`Board::cells`](src/board/render.rs) to see how a widget gains
graphics. You can follow one cell without reading the 3D renderer.

1. The [board widget](src/board.rs) maps a key or click to a message such
   as `Message::Flag(index)`. [`App::message`](src/main.rs) applies it to
   [`Game`](src/lib.rs), whose rules have no Myr dependency.
2. [`Face::visible`](src/board/cell.rs) decides what the player can see.
   `CellText` renders that face, including the cursor, on every tile draw.
3. [`Graphic::new`](src/board/render.rs) pairs the text widget with a lazy
   image. The [tile cache](src/graphics.rs) uses `Image::from_fn` to build
   missing artwork. Switch to text and Myr skips the image closure.
4. [`Display::new`](src/board/display.rs) maps the session's graphics
   mode to the views compiled into the game. The board owns `v`. Myr
   provides `:graphics` and handles terminal support.

[Pane selection and status](src/views.rs) read the same game as the board.
The [layout](src/app.myr) and [pane catalog](src/config.rs) describe where
those widgets appear.

| App owns | Myr provides |
| --- | --- |
| Mine generation, flags, flood fill, adjacent-cell clearing, win/loss and clock | Terminal lifecycle and event delivery |
| Board coordinate mapping, cursor and viewport | Widget input composition and modal pane navigation |
| [Tile artwork](src/graphics.rs) and visible cell state | `Graphic` pairs each text cell with an optional image and handles placement and cleanup |
| [Voxel Island](src/voxel.rs), its scenery, animations and hit-testing | A depth-tested `Scene`, a `Canvas` for overlays, compressed Kitty frames and a wake-up deadline |
| New-game semantics | Table selection, contextual help and commands |
| Game state shared by board and status widgets | Responsive layouts, floating panes, themes and live configuration |

At fractional zoom a tile edge can fall inside a terminal cell. The game
then combines the same cached tiles into a continuous image, reading
`Image::pixels()` row by row. Individual text cells stay underneath for
copying. Changing the palette or tile size invalidates the cache.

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
separate [workers](src/voxel/animation/worker.rs). Each worker caches its
terrain and accepts one job at a time. A flag or reveal redraws the affected
region without waiting for the next wind or water update. Workers read
snapshots. The game discards stale results so an older frame can't undo
a move. Clues, cursors and mouse targets follow the visible tile surfaces.

Revealing all mines or changing a stream's course can require a full
render. During a [chain reaction](src/voxel/blast.rs), the cell worker
usually redraws just the area covered by active and fading debris. Replay
rewinds the blast clock and reuses the mine sequence. The affected area
also includes craters from later waves still visible on screen. Water and
foliage keep their own clock. A [pixel comparison](src/voxel/animation/tests.rs)
holds back the scenery worker and checks these local updates against full
renders, including restarts during and after the explosion.

## Checks

Run the text checks in the development shell.

```sh
cargo test --locked -p myrsweeper
cargo clippy --locked -p myrsweeper --all-targets -- -D warnings
cargo build --locked -p myrsweeper
python3 -B tools/sweeper_terminal_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
```

Run each graphics check against its matching build. The terminal scripts
simulate a compatible terminal. To run the graphical session tests on a
headless machine, use the [Rust suite](../../docs/ci.md#choose-a-suite).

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
and terminal restoration. See the [capture instructions](../../docs/assets/README.md)
to render images locally.

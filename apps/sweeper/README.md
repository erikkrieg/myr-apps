# myrsweeper

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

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
  - [Update the board without blocking input](#update-the-board-without-blocking-input)
- [Checks](#checks)

</details>

![A partially cleared board with the timer, flags and safe-cell progress in the title line.](docs/sweeper.png)

## Play

With [Rust or the Nix shell](../../README.md#run), enter the Myrsweeper
workspace from the repository root.

```sh
cd apps/sweeper
cargo run --locked
```

Try Expert, or use a fixed seed and ignore saved UI settings.

```sh
cargo run --locked -- --difficulty expert
cargo run --locked -- --seed 42 --no-config
```

Press Enter to reveal the first cell. Move with the arrow keys or `hjkl`
and press `f` to flag a covered cell. The first cell and its neighbors
contain no mines. Numbers count mines in the eight adjacent cells. You win when you reveal every safe cell. Flags
are optional reminders. The timer starts on the first reveal and stops on
win or loss. It keeps running while help or another pane is open.

| Difficulty | Board | Mines |
| --- | --- | --- |
| Beginner | 9 × 9 | 10 |
| Intermediate | 16 × 16 | 40 |
| Expert | 30 × 16 | 99 |

To reproduce a board, use the same difficulty, seed and first reveal.
Each new game gets a new seed. Games last for the current session.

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

The [default build](Cargo.toml) includes text, Kitty tiles and Voxel Island.
It starts with pixel tiles in Rex and Kitty and text elsewhere. Use a
release build for animation. To start on **Voxel Island**, run

```sh
cargo run --release --locked -- --voxel --seed 42 --no-config
```

To build only text, use `cargo run --locked --no-default-features`.
Add `--features kitty` to that command for text and tiles without the island.

| Kitty tiles | Voxel Island |
| --- | --- |
| ![A flagged pixel board with 48 safe cells open.](docs/sweeper-tiles.png) | ![The same 48 open cells on a grassy island with a stream.](docs/sweeper-island.png) |

To reproduce the board above with seed 42, press `f` to flag the first cell,
move right once, then press `Enter`.

Press `v` on the board to cycle through the available views without
changing the game. Press `n` then Enter for a new board in the same view.
On the island, the seed shapes the ridges, groves and streams. Water tiles
play like grass tiles. A small bridge keeps clues readable.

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

To start in [text mode](../../README.md#text-and-kitty-graphics), set
`app { graphics: 'text' }` in your [configuration](#configure).
Use `:graphics text` or `:graphics kitty` to switch for this session.
`:graphics` toggles between text and the current artwork.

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
cargo run --release --locked -- \
  --voxel --perf --difficulty expert --seed 42 --no-config
```

Reveal the first cell at row 1, column 1. Move to row 15, column 2 and
reveal the mine. Press `r` to repeat the seven waves without resetting the
board. Keep the window size and zoom fixed while comparing runs.

## Configure

By [default](src/app.myr) the board fills the window. Press `t` for
status. To dock status below the board, add this layout to the
[configuration](../../README.md#configuration) for `myrsweeper`.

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

Remove `focusable: false` to focus and scroll the docked pane. To keep
difficulty choices visible, move `newGame` into the grid and remove it
from `floating`. Only accepting a choice starts a new game.

Use `:editConfig`, `:editScreenConfig` or `:editPaneConfig` to try changes
in `$EDITOR`. Reloads preserve the game. Invalid edits leave the previous
layout active and show the error in the footer.

## Inside the sample

Start at [`Board::cells`](src/board/render.rs) to see how a widget gains
graphics. You can follow one cell without reading the 3D renderer.

1. The [board widget](src/board.rs) maps a key or click to a message such
   as `Message::Flag(index)`. [`App::message`](src/main.rs) applies it to
   [`Game`](src/lib.rs), whose rules have no Myr dependency.
2. [`Face::visible`](src/board/cell.rs) decides what the player can see.
   `CellText` implements `myr::render::Drawable` to draw that face and
   the cursor in terminal cells.
3. [`Graphic::new`](src/board/render.rs) pairs the text widget with a lazy
   image. The [tile cache](src/graphics.rs) uses `Image::from_fn` to build
   missing artwork. Switch to text and Myr skips the image closure.
4. [`Display::new`](src/board/display.rs) maps the session's graphics
   mode to the views compiled into the game. The board owns `v`. Myr
   provides `:graphics` and handles terminal support.

[`GameWidgets`](src/views.rs) shares the game between board and status.
The [pane catalog](src/config.rs) defines the available widgets.
[Input timing](src/main.rs) starts in `on_input` and ends when Myr reports
the completed frame. [The meter](src/perf.rs) uses `render::Readout`
for the floating panel and compact heading.

### Update the board without blocking input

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

The game loop applies input in order. In graphics mode,
`ConfiguredApplication::use_background_output` lets Myr encode and
flush one frame while the game accepts input.

The [island renderer](src/voxel/animation.rs) gives cell edits and scenery
separate [workers](src/voxel/animation/worker.rs). A flag can update before
the next wind or water frame. Workers read snapshots, cache terrain and
call `WakeHandle::wake` when results arrive. The game discards stale
results so an old frame cannot undo a move.

Revealing all mines or changing a stream's course can require a full
render. During a [chain reaction](src/voxel/blast.rs), the cell worker
usually redraws just the area covered by active and fading debris. Replay
rewinds the blast clock and reuses the mine sequence. The affected area
also includes craters from later waves still visible on screen. Water and
foliage keep their own clock. A [pixel comparison](src/voxel/animation/tests.rs)
holds back the scenery worker and checks these local updates against full
renders, including restarts during and after the explosion.

## Checks

Run the Rust tests for the build you're changing.

```sh
cargo test --locked
cargo test --locked --no-default-features --features kitty
cargo test --locked --no-default-features
```

For a visual comparison, start the [seeded island](#optional-graphics)
and press `v` to cycle views. The cursor, flags and open cells should stay
in place while the artwork changes.

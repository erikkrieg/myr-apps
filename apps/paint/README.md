# Myr Paint

Draw pixel art with a mouse or keyboard. Myr Paint is a small, session-only canvas
app that uses Myr for modal input, configurable panes, themes and pointer capture.

<details>
<summary>Table of contents</summary>

- [Draw](#draw)
- [Controls](#controls)
- [Configure](#configure)
- [Inside the sample](#inside-the-sample)
- [Checks](#checks)

</details>

![Myr Paint with a mountain landscape, pencil and eraser tools, and eight drawing colors.](../../docs/assets/paint.png)

## Draw

From the repository root, with SSH access to the private Myr dependency:

```sh
nix develop
cargo run --locked -p myr-paint
```

This opens an empty 48 × 24 canvas. Choose a color, then click and drag to draw.
Select **Eraser** to return cells to the checkerboard. Each pixel occupies two
terminal columns so it appears approximately square.

Try the editable sample landscape:

```sh
cargo run --locked -p myr-paint -- --demo --no-config
```

With Rust 1.90+ installed, the Cargo commands also work without Nix.
**Drawings last only for this session.** Saving, loading and export are outside
this first version; quitting discards the drawing.

## Controls

Canvas controls apply while the canvas is focused:

| Input | Action |
| --- | --- |
| Left-click and drag | Draw with the selected tool and color |
| `hjkl` / arrows | Move the cursor without drawing |
| `HJKL` | Move and paint the next cell |
| `Space` / `Enter` | Paint the current cell |
| `d` / `e` | Pencil / eraser |
| `u` / `Ctrl-r` | Undo / redo a complete stroke |
| A count before movement, such as `8L` | Paint eight cells as one undoable edit |
| Wheel / `Shift` + wheel | Pan vertically / horizontally |

Click a tool or color to select it immediately. In those panes, `j/k` changes the
selection and `Enter` accepts it. The header always shows the current tool and color.

| Input | Myr interaction |
| --- | --- |
| `c` / `t` / `a` | Focus canvas / tools / palette |
| `p`, then `hjkl`; `Esc` to finish | Modal pane navigation |
| `Tab` / `Shift-Tab` | Cycle panes |
| `?` / `:` | Contextual help / commands |
| `:theme` | Preview and choose a UI theme |
| `:panes` | Open a pane omitted by the current layout |
| `Esc` in a floating tool or palette pane | Return to the underlying pane |
| `q`, `:q!`, `Ctrl-c` | Quit |

A drag remains one stroke even when it leaves the pane. Leaving the canvas pauses
painting; re-entry starts a new segment of that stroke. Release anywhere to finish.
Resize, terminal focus loss or another command ends the partial stroke and keeps
it undoable. Each keyboard painting action is its own edit.

On smaller terminals, the canvas scrolls to follow keyboard movement. Tools and
palette remain available as floating panes through `t` and `a`. The cursor is
marked with `[]`; `NO_COLOR` uses symbols in place of colored cells.

## Configure

Optional UI overrides live in `~/.config/myr-paint/ui.myr`, or
`$XDG_CONFIG_HOME/myr-paint/ui.myr`. Use `--config PATH` for a different file or
`--no-config` for a session without saved UI settings.

```myr
app { theme: 'catppuccin-latte' }
pane canvas { title: 'drawing' }

screen paint { floating: ['help', 'commands'] } [
  tools canvas canvas canvas palette
] cols < 100 [
  canvas
]
```

Layouts and themes reload without resetting pixels, undo history or tool selection.
Drawing colors are fixed RGB values independent of the UI theme. Invalid UI settings
leave the last valid configuration active and show an error in the footer.

Use `:editConfig`, `:editScreenConfig` or `:editPaneConfig` to edit effective settings
in `$EDITOR`. Accepting a theme saves the UI theme to your user configuration.

## Inside the sample

| App owns | Myr provides |
| --- | --- |
| Pixels, brush tools, line interpolation and stroke undo/redo | Terminal lifecycle, drag reporting and pointer capture |
| Canvas hit-testing, cursor and viewport | Focus, modal input and configurable fixed/floating panes |
| Immediate tool/color selection | Table navigation, contextual help and commands |
| Drawing colors | UI themes, theme picker and live configuration reload |

The [canvas model](src/lib.rs) has no Myr imports. The [canvas widget](src/views.rs)
borrows the document and emits edit messages; the app applies them. It opts into
left-button capture, and the app forwards Myr's cancellation notification to finish
an interrupted stroke.

Tool and palette widgets wrap Myr tables to apply selection immediately on click or
cursor movement. Layout/render setup follows the other sample apps. These are
integration observations, not proposals for new framework features.

## Checks

Inside the development shell:

```sh
cargo test --locked -p myr-paint
cargo clippy --locked -p myr-paint --all-targets -- -D warnings
cargo build --locked -p myr-paint
python3 -B tools/paint_terminal_check.py
```

Tests cover interpolation, stroke history, focus/capture, cancellation, small
viewports and configuration retention. Terminal checks exercise the binary with a
disposable configuration and restore terminal modes on exit. PNG capture requires
Menlo on macOS, like the other sample capture scripts.

# Myr Paint

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

Draw pixel art with a mouse or keyboard. Save an editable drawing or
export it as an image.

<details>
<summary>Table of contents</summary>

- [Draw](#draw)
- [Save, open and export](#save-open-and-export)
- [Brushes, canvas and colors](#brushes-canvas-and-colors)
- [Controls](#controls)
- [Configure](#configure)
- [Inside the sample](#inside-the-sample)
- [Checks](#checks)

</details>

![Myr Paint with a mountain landscape, pencil and eraser tools, and eight drawing colors.](docs/paint.png)

## Draw

With [Rust or the Nix shell](../../README.md#run), enter the Paint workspace
from the repository root.

```sh
cd apps/paint
cargo run --locked
```

This opens an empty 48 × 24 canvas. Choose a color, then click and drag to draw.
Select **Eraser** to return cells to the checkerboard. Each pixel occupies two
terminal columns so it appears approximately square.

To try the sample landscape with a temporary folder for saves and exports,
run the following command.

```sh
art=$(mktemp -d) &&
  cargo run --locked -- --demo --no-config \
    --documents-dir "$art"
```

Drag to draw or press `P` then `l` to paint one cell to the right.
Press `u` to undo. Use Ctrl-S to save an editable `.myrpaint` file, or
press `q`, `j`, then Enter to choose **Discard changes**. The sample
starts with an unsaved drawing, so this prompt also appears after undo.
Saved files stay in the temporary directory after you quit.

## Save, open and export

| Input | Action |
| --- | --- |
| `:new` or **New file** in Tools | Start a blank 48 × 24 drawing after offering to save unsaved work |
| `Ctrl-s` / `:w` / `:save` | Save the editable document, asking for a path the first time |
| `:saveAs` or **Save as** in Tools | Save to another `.myrpaint` file |
| `o` / `:openFile` or **Open** in Tools | Browse and preview saved documents |
| `:export` or **Export** in Tools | Write PNG, JPEG or SVG, selected by filename extension |
| `:wq` from the canvas | Save the document, then quit |
| `q` / `Ctrl-c` / `:quit` | Offer **Save work**, **Discard changes** or **Cancel** when dirty |
| `:q!` or `:forceQuit` | Discard unsaved work and quit immediately. A partial search needs Tab to complete the name first. |

Paint stores new drawings in **Pictures/Myr Paint** under your user account
(`~/Pictures/Myr Paint` on macOS). The folder is created when needed. Launching
from the source checkout does not make it the save location. Use
`--documents-dir PATH` to choose a different default folder.

**Open** starts in the current document's folder or the default folder.
Hover over a file or move with `j/k` to preview it on the canvas. Only the
latest selection matters. Enter opens it, reusing a current or pending
preview. Paint asks about unsaved changes first. A failed open leaves
your drawing and undo history intact.

Use `/` to filter, `Backspace` to go up and `Ctrl-r` to refresh. Press `Tab`
to focus the path in NORMAL or `i` to start typing after the folder name.
`Esc` leaves INSERT, then returns to the list, then to the canvas.
Pressing `i` from the list or the **select document** button resumes the draft.
On narrow terminals the list moves below the canvas. Below 19 rows,
only the list fits.

![Editing the path to Sunset.myrpaint above the document list, with the drawing preview on the left.](docs/paint-open.png)

**Save as** and **Export** start in INSERT with a suggested path. Use `Ctrl-u`
to clear it. Type a name, press `Tab` to focus the button, then `Enter` to save.
In NORMAL, `s` focuses the button, `:w` writes and keeps the pane open, and
`:wq` writes and closes it.

Relative paths in Save and Export use the current document folder or the
default document folder. Open uses the folder being browsed. `~/` expands
to your home directory. Explicit command-line paths remain
relative to your shell. Saving without an extension adds `.myrpaint`.
Paint asks before replacing an existing file. You can save the current document
directly while it matches the version Paint opened or last saved.

If another writer changes or deletes the current file, Paint pauses the save,
including a save before New, Open or Quit. **Cancel** keeps your canvas and undo
history and stops the pending action. **Save As** lets you keep both versions by
choosing a different name. **Reload** discards local work only after the file
loads successfully and cancels the pending action. **Replace file on disk** saves
your canvas over the changed file. For a deleted file, choose **Recreate file**.
If the destination changes again before you confirm, Paint asks again.

Reopen a document directly:

```sh
cargo run --locked -- painting.myrpaint
```

A `*` beside the filename means unsaved changes. Starting a new file or opening
another document offers the same save/discard/cancel choice. New files reset the
canvas, undo history and drawing tools to their startup defaults; use `r` to resize.
Failed saves keep the drawing open; invalid documents leave the current drawing intact. Undoing back to the saved content clears
the `*`. Brush size and cursor position are editing tools, not document changes.

| Format | What it keeps |
| --- | --- |
| `.myrpaint` | Editable canvas dimensions, exact RGB pixels, empty cells and custom colors |
| `.png` | Lossless RGB pixels with transparency for empty cells |
| `.jpg` / `.jpeg` | Lossy RGB image; empty cells become white |
| `.svg` | Crisp pixel rectangles with transparent empty cells |

Exports use one image pixel per canvas cell. **Exporting does not save the editable
document or clear its unsaved state.** Reopening currently supports `.myrpaint`;
image import is not implemented. Undo history, tool selection and cursor position
start fresh on load.

<details>
<summary>Editable document format</summary>

`.myrpaint` is versioned JSON. Pixels are row-major RGB triples or `null` for an
empty cell. For example, a two-cell canvas with one red pixel:

```json
{"version":1,"width":2,"height":1,"pixels":[[255,0,0],null],"custom_colors":[[255,0,0]]}
```

Loading validates the version, dimensions, RGB channels and pixel count. Files are
limited to 16 MiB and 4096 custom colors. At the limit you can select existing
colors and keep drawing. Paint refuses a new custom color before changing the
palette.

Paint syncs a temporary sibling before committing a save or export. It creates
new files without overwriting a competing file. Before replacement it checks
the exact destination bytes and, on Unix, file identity. Unix Paint instances
lock the parent directory for this final check and rename. Other writers can
still race the rename if they ignore the lock. On other systems the check runs
without a lock. Paint can open a symbolic link but refuses to replace one.
For a link or an existing destination over 16 MiB, choose a different path.

Ordinary quit offers to save dirty work. Forced quit and interruptions can lose
unsaved edits. Paint has no crash recovery and does not sync the directory after
renaming, so a power failure can also lose the latest save.

</details>

## Brushes, canvas and colors

| Open | Change |
| --- | --- |
| `b` or **Brush** in Tools | Square or circular brush, 1–64 cells wide |
| `r` or **Resize** in Tools | Canvas width and height, each 1–512 cells |
| `n` or **New color** in Palette | Any RGB color, using text or the clickable picker |
| `:palette` or **Palettes** in Palette | Classic, Catppuccin Mocha, Catppuccin Latte or Dracula drawing colors |

**Brush** and **Resize** open in NORMAL so you can review the current values.
Press `i` or `Enter` to edit. **New color** starts in INSERT with an empty field
and the current color in the picker.

- `Tab` and `Shift-Tab` move between fields and the button, keeping your mode.
  Use `j/k` to choose a shape while the selector is open.
- In NORMAL, `s` focuses the button. Press `Enter` there or click the button to apply.
- `:w` applies and keeps the form open. `:wq` applies and closes it.
- `Esc` leaves INSERT first, then closes the form without applying pending edits.

Set `$EDITOR` to your terminal editor, then press `e` or run `:edit` in a form
to edit its fields as JSON. Returning updates the draft; Apply, `:w`, or `:wq`
still validates and applies it. If the JSON is invalid, Paint blocks every
submit action, including saving to the previous path. Reopen the draft with
`:edit` to correct it or use `:discardEdit` to discard the editor draft.

User configuration can open a form directly in the editor:

```myr
pane brush { editor: { enabled: true, open: 'editor', mode: 'auto' } }
```

Use `open: 'form'` to keep the form first, or `enabled: false` to disable editor
integration. `mode: 'auto'` uses an available floating multiplexer pane with a
suspend fallback; `mode: 'suspend'` always suspends Paint. Tab to a form-opening
button in tools or palette and use `e` / `:edit` to invoke the same entry behavior.

The cursor previews the brush footprint, clipped at the canvas edges. `[` and `]`
shrink or grow it while drawing. The eraser uses the same footprint. Even brush
sizes extend one extra cell to the right and below the cursor anchor.

Resizing keeps the upper-left artwork and adds empty cells when growing. Shrinking
crops the right and bottom edges. **Undo restores the old dimensions and cropped
pixels**, in the same history as strokes.

![Color picker with a saturation/brightness field, hue strip, RGB preview and hex input.](docs/paint-color.png)

Enter `#8b5cf6`, `#08f`, `rgb(139, 92, 246)` or `139,92,246`, or click and drag the
hue strip and saturation/brightness field. Text and picker stay synchronized.
Saved custom colors join the drawing palette and remain available across preset
changes. Native documents preserve them between sessions. Drawing colors are stored as RGB: switching the UI theme
with `:theme` never recolors the artwork. On narrow terminals the picker stacks
above the input; very short panes keep the text input available.

## Controls

Canvas controls apply while the canvas is focused:

| Input | Action |
| --- | --- |
| Left-click and drag | Draw with the selected tool and color |
| `hjkl` / arrows | Move the cursor without drawing |
| `P` then `h`, `j`, `k` or `l` | Move and paint the next cell |
| `Space` / `Enter` | Paint the current cell |
| `d` / `e` | Pencil / eraser |
| `u` / `Ctrl-r` | Undo / redo a complete stroke or canvas resize |
| `[` / `]` | Shrink / grow the brush |
| A count before movement, such as `8Pl` | Paint eight cells as one undoable edit |
| Wheel / `Shift` + wheel | Pan vertically / horizontally and keep the cursor within the visible canvas |

Click a tool or color to select it immediately. In those panes, `j/k` changes the
selection and `Enter` accepts it. The header always shows the current tool and color.

| Input | Myr interaction |
| --- | --- |
| `c` / `t` / `a` | Focus canvas / tools / palette |
| `b` / `r` / `n` | Brush / resize / new color form |
| Shift+H/J/K/L | Move between panes without painting |
| `Tab` / `Shift-Tab` | Cycle panes from the canvas, or move between the list and buttons in Tools and Palette |
| `?` / `:` | Contextual help / commands |
| `:theme` | Preview and choose a UI theme |
| `:graphics` | Switch between text and Kitty buttons in a compatible terminal |
| `:panes` | Open a pane omitted by the current layout |
| `Esc` in a floating tool or palette pane | Return to the underlying pane |
| `q` / `Ctrl-c` | Quit with an unsaved-work prompt |
| `:q!` | Force quit without saving |

A drag remains one stroke even when it leaves the pane. Leaving the canvas pauses
painting; re-entry starts a new segment of that stroke. Release anywhere to finish.
Resize, terminal focus loss or another command ends the partial stroke and keeps
it undoable. Each keyboard painting action is its own edit.

On smaller terminals, the canvas scrolls to follow keyboard movement. Tools and
palette remain available as floating panes through `t` and `a`. The cursor is
marked with `[]` for pencil and `{}` for eraser. Larger brushes show these marks
only along the footprint perimeter, keeping the interior visible. Both outlines
work with `NO_COLOR`, which uses symbols in place of colored cells.

Paint draws the canvas with terminal cells in both modes. To build with
text buttons only, run `cargo run --locked --no-default-features`.

## Configure

To move the tools to the left, put this in your
[Paint configuration](../../README.md#configuration) (`myr-paint/ui.myr`).
The [default layout](src/app.myr) also defines the document browser.

```myr
app { theme: 'catppuccin-latte' }
pane canvas { title: 'drawing' }

screen paint {
  floating: ['saveFile', 'openFile', 'exportFile', 'unsaved', 'overwrite',
             'brush', 'resize', 'newColor', 'palettes', 'help', 'commands']
} [
  tools canvas canvas canvas palette
] cols < 100 [
  canvas
]
```

Use `:editConfig`, `:editScreenConfig` or `:editPaneConfig` to edit settings
in `$EDITOR`. Reloads preserve pixels, undo history and tool selection.
Invalid edits leave the last working layout in place and show a footer error.

## Inside the sample

- **Drawing.** The [canvas widget](src/views.rs) borrows the
  [document](src/lib.rs) and emits edit messages. It captures the left
  mouse button so Myr can deliver the rest of the stroke, including
  cancellation if a new layout takes effect.
- **Opening.** The [preview loader](src/preview.rs) uses `LatestWorker`.
  Enter on a pending preview upgrades that request through `pending_mut()`.
  Paint checks the file revision before replacing the canvas.
- **Saving.** New, Open and Quit use `UnsavedChanges<Intent>`.
  [Paint](src/files.rs) keeps the pending action through filename and
  overwrite prompts, then continues after a successful write. File
  conflicts have a separate `Confirmation`.
- **Sharing forms.** The [pane selector](src/main.rs) retains one set of
  [editors](src/editors.rs) for both screens. Its `configure_when_omitted`
  hook keeps them configured even in a canvas-only layout.

## Checks

```sh
cargo test --locked
```

When changing the document format, save a copy of the sample landscape,
reopen it and compare the colors and canvas size.

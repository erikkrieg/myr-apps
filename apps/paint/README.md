# Myr Paint

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

Draw pixel art with a mouse or keyboard. Myr Paint is a small canvas app that uses Myr for modal input, configurable panes, themes and pointer capture.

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
press `q` and choose **Discard changes**. Saved files stay in the
temporary directory after you quit.

## Save, open and export

| Input | Action |
| --- | --- |
| `:new` or **new file** in tools | Start a blank 48 × 24 drawing; offer to save unsaved work first |
| `Ctrl-s` / `:w` / `:save` | Save the editable document; ask for a path the first time |
| `:saveAs` or **save** in tools | Save to another `.myrpaint` file |
| `o` / `:openFile` or **open** in tools | Browse and preview saved documents |
| `:export` or **export** in tools | Write PNG, JPEG or SVG, selected by filename extension |
| `:wq` from the canvas | Save the document, then quit |
| `q` / `Ctrl-c` / `:quit` | Offer **Save work**, **Discard changes** or **Cancel** when dirty |
| `:q!` or `:forceQuit` | Discard unsaved work and quit immediately. A partial search needs Tab to complete the name first. |

Paint stores new drawings in **Pictures/Myr Paint** under your user account
(`~/Pictures/Myr Paint` on macOS). The folder is created when needed. Launching
from the source checkout does not make it the save location. Use
`--documents-dir PATH` to choose a different default folder.

Open starts in that folder, or the current document's folder. Its file list sits
beside the **canvas pane**. Hover a file or move with `j`/`k` to display that drawing
on the canvas. Your working document and undo history stay intact until you press
`Enter`. If it has unsaved changes, the same **Save work / Discard changes / Cancel**
pane used for quitting appears before the selected document opens.

Paint reads previews in the background. When you move quickly, the last selection
wins. Pressing `Enter` during a preview uses the read already in progress.
Paint can also reuse a finished preview if the file is still current. A failed
open leaves the original document and its undo history intact. For the full path
of an abbreviated folder, press `i`.

Use `/` to filter names, `Backspace` to go up a folder, and `Ctrl-r` to refresh.
`i` lets you enter another file or folder path. After leaving input mode, `Esc`
returns from the path form to the list; another `Esc` restores your working canvas.
On narrow terminals the file list sits below the canvas.

![A focused file displayed on the main canvas beside the document list.](docs/paint-open.png)

In a file pane, `i` edits the path; `Enter` leaves input mode. Click the submit
button or press `s` to finish. `:w` saves without closing a save/export pane;
`:wq` saves and closes that pane. Relative paths in Save/Export use the current
document folder or the default document folder; in Open they use the folder being
browsed. `~/` expands to your home directory. Explicit command-line paths remain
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
| `b` or **brush** in tools | Square or circular brush, 1–64 cells wide |
| `r` or **resize** in tools | Canvas width and height, each 1–512 cells |
| `n` or **new color** in palette | Any RGB color, using text or the clickable picker |
| `:palette` or **palettes** in palette | Classic, Catppuccin Mocha, Catppuccin Latte or Dracula drawing colors |

In a form, `i` or `Enter` edits the selected field. `Tab` moves between fields;
`j/k` chooses a shape while its select input is open. Click the submit button or
press `s` in normal mode to apply and return to the canvas. `:w` applies while
keeping the pane open; `:wq` applies and closes it. `Esc` leaves input mode first,
then closes the pane without applying pending edits.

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
| `Tab` / `Shift-Tab` | Cycle panes |
| `?` / `:` | Contextual help / commands |
| `:theme` | Preview and choose a UI theme |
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

## Configure

Optional UI overrides live in `~/.config/myr-paint/ui.myr`, or
`$XDG_CONFIG_HOME/myr-paint/ui.myr`. Use `--config PATH` for a different file or
`--no-config` for a session without saved UI settings.

```myr
app { theme: 'catppuccin-latte' }
pane canvas { title: 'drawing' }

screen paint { floating: ['saveFile', 'openFile', 'exportFile', 'unsaved', 'overwrite', 'brush', 'resize', 'newColor', 'palettes', 'help', 'commands'] } [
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
| Documents, image export, dirty tracking, pixels and undo/redo | Terminal lifecycle, drag reporting and pointer capture |
| Canvas hit-testing, cursor and viewport | Focus, modal input and configurable fixed/floating panes |
| Immediate tool/color selection | Table navigation, contextual help and commands |
| RGB/HSV color selection, drawing palettes and resize validation | Forms, UI themes, theme picker and live configuration reload |

The [canvas model](src/lib.rs) has no Myr imports. The [canvas widget](src/views.rs)
borrows the document and emits edit messages. It opts into left-button
capture. Myr routes cancellation back to the canvas so Paint can finish
an interrupted stroke.

Paint uses [`ConfiguredApplication`](src/main.rs) to share focus and
command routing. Its `focus_pane` hook prepares editors and switches to
the file browser. A click that switches screens stops there.

The [preview loader](src/preview.rs) submits reads to Myr's `LatestWorker`.
Pressing `Enter` for the same path updates the pending request with `pending_mut()`.
Paint checks the file revision and handles unsaved edits before changing the canvas.

New, Open and Quit share Myr's `UnsavedChanges<Intent>` prompt.
After Save, [Paint](src/files.rs) holds the requested action until the
document write succeeds, even if the user needs to choose a filename
or confirm an overwrite. A separate `Confirmation` handles file conflicts.
`Command::force_quit()` requires the complete name or alias.

The canvas and document browser share one set of forms. The [pane
selector](src/main.rs) returns `true` from `configure_when_omitted` for
all its widgets. A layout with only the canvas still keeps draft forms configured.
Myr ends an active stroke when a new layout takes effect.
Invalid widget settings leave the stroke and layout intact.

Tool and palette widgets wrap Myr tables to apply selection immediately on click or
cursor movement. The form adapter
in [editors.rs](src/editors.rs) translates the host pane's dispatched actions to
`FormSession`'s field-focused keymap; form data and validation remain in Paint.

## Checks

```sh
cargo test --locked
```

When changing the document format, save a copy of the sample landscape,
reopen it and compare the colors and canvas size.

# Myr Files

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

Browse directories with a sortable file list, text and image previews, and file details.
Bookmark useful locations and open files in their default app or your editor.

<details>
<summary>Table of contents</summary>

- [Run](#run)
- [Controls](#controls)
- [Search a text preview](#search-a-text-preview)
- [Copy paths and contents](#copy-paths-and-contents)
- [Directory history](#directory-history)
- [Configure](#configure)
- [Try a layout](#try-a-layout)
- [Syntax highlighting](#syntax-highlighting)
- [Preview behavior](#preview-behavior)
- [Framework integration](#framework-integration)

</details>

![The Files pane shows a dot above the column names and Filter and Sort on the bottom border. The preview shows the demo README.](docs/files.png)

## Run

Use [Rust or the Nix shell](../../README.md#run). From the repository root,
enter the Files workspace and open a directory.

```sh
cd apps/files
cargo run --locked -- /path/to/directory
```

Omit the path to browse the current directory. To try disposable sample files:

```sh
cargo run --locked -- --demo --no-config
```

The demo starts on `sunset.png` when graphics are enabled, including in
Rex and Kitty by default. In text mode it starts on `README.md`.
Press `v` if the preview pane is hidden. The demo uses a temporary
directory and keeps bookmarks in memory.

Press `Enter` on a regular file to open it with the system default app.
Files uses `open` on macOS and `xdg-open` on Linux. You can keep browsing
while the app runs. Press `r` to refresh after saving changes there.

Press `e` to edit in `$EDITOR` (or `$VISUAL` if `EDITOR` is unset). Myr hands
the terminal to your editor and refreshes the listing and preview when it
exits. One edit can wait for a configuration editor.

Files checks the selected file against the listing before either handoff.
If it disappeared, changed identity or became a link or directory, press
`r` and select it again. On Unix the check uses the device, inode and
change time. Elsewhere it uses creation time, modification time and size.
The external app opens the path itself, so a later replacement can still
affect what it opens.

## Controls

| Key or command | Action |
| --- | --- |
| `j` / `k`, arrows, wheel | Move through files; scroll preview/details when focused |
| `Enter` in Files | Enter the selected directory or open the selected file in its default app |
| `l` in Files | Enter the selected directory. On files, stay on the current row. |
| `h` in Files or `:parent` | Go up one level and select the directory you just left |
| `Esc` | Cancel the current interaction, leave a secondary pane or go back to the previous visit |
| `o` / `:history` | Open the searchable History list |
| `Ctrl-o` / `:back` | Restore the previous directory visit, including its filter and selection |
| `:forward` | Restore the next visit |
| `:cd PATH` | Open an absolute path or a path relative to the current directory; spaces are accepted without quotes; `.` and `..` are resolved logically |
| `f` / `v` / `d` / `b` | Focus files / preview / details / bookmarks |
| `Tab` / `Shift-Tab` | Cycle visible panes |
| `Shift+H` / `Shift+J` / `Shift+K` / `Shift+L` | Move focus left, down, up or right between panes |
| `/` | Filter files, bookmarks or history. `Enter` accepts and `Esc` cancels. |
| `/` or `?` in a text preview | [Search forward or backward](#search-a-text-preview) |
| `n` / `N` in a text preview | Jump in the search direction or the opposite direction |
| `s` | Pick the sort column and direction |
| `.` | Show/hide dotfiles |
| `B` | Bookmark/unbookmark the current directory |
| `r` | Refresh the directory and preview |
| `e` | Open the selected regular file in `$EDITOR` |
| `y` / `:yank` | [Copy from the focused pane](#copy-paths-and-contents) |
| `F1` in a text preview, `?` elsewhere | Open contextual help |
| `:` | Open commands |
| `:theme` | Preview and select a Myr theme |
| `:graphics` | Toggle between the image and its dimensions in a compatible terminal |
| `q` / `:q!` / `Ctrl-c` | Quit |

Click to focus a pane. The preview follows the selected row. On a narrow terminal,
`v`, `d`, `b`, or `:panes` opens content that does not fit as a floating pane.
Escape closes it after finishing any active filter or sort interaction.

While typing a filter, click Preview to leave the draft open. Click Files
or press `f` to return. Press Enter to keep the draft or Esc to restore
the previous query, cursor and marks. Hidden marks still count when copying.

Use `:cd directory notes` to open the literal name `directory notes`. For a name
that starts with a space, use a relative path such as `:cd ./ notes`. For names
that cannot be typed as UTF-8, select the row and press Enter. Display labels can
coincide. Selection, directory history and bookmarks retain the native paths.

Bookmarks are saved in `~/.config/myr-files/bookmarks.json`; `$XDG_CONFIG_HOME`
replaces `~/.config`. Demo bookmarks last only for that run. `--no-config` disables
saved configuration and bookmarks. You can provide separate paths explicitly:

```sh
cargo run --locked -- . --config /tmp/files.myr --bookmarks /tmp/bookmarks.json
```

UTF-8 bookmarks remain JSON strings. Other names use a platform-tagged native
value that requires a compatible reader on the same platform.

## Search a text preview

Select a text file, press `v` to focus Preview and type `/word`. Matches
appear as you type. A solid highlight marks the current match and an
underline marks the others. The last row of Preview shows the query and
your position among the matches.
Search treats punctuation literally. Lowercase queries ignore case.
An uppercase letter makes the entire query case-sensitive.

Press `Enter` to keep the search. Use `n` to continue in the same direction
or `N` to jump once in the opposite direction. After `?word`, `n` goes
backward and `2n` goes back two matches. Jumps wrap around and center the match when
there is room. Press `Esc` while typing to restore the previous search and
scroll position, or after accepting to clear the highlights.

Search covers the [previewed text](#preview-behavior) up to 64 KiB.
Changing files clears the search. Press `e` to search a longer file in
your editor.

## Copy paths and contents

In **Files**, select a photo and press `y` to copy its absolute path. Press
`v` to focus **Preview**, then `y` to copy the original image. The header
shows the result. Both `y` and `:yank` follow pane focus.

| Focus | What gets copied |
| --- | --- |
| Files or Bookmarks | Absolute paths, one per line. Marks and visual selections take precedence over the cursor. |
| Preview | The focused file's complete UTF-8 text or original encoded image, including embedded metadata |
| Details | The full metadata text, including lines outside the visible pane |

Use `:yankName` for names, `:yankRelative` for paths relative to the directory
where Files started and `:yankPath` for absolute paths. In Preview or Details
these commands use the focused file. `:yankContents` copies that one file
directly from Files, Preview or Details, even when other files are marked.

Copying contents reads up to **16 MiB** on a worker. Text keeps tabs and
line endings, including content beyond the 64 KiB preview. Images pass
through the [preview sandbox](#preview-behavior) for validation. The
clipboard receives the original image bytes. A changed file, symlink,
unsupported binary or failed read produces an error. Files never copies
a placeholder or a partial file.

Local macOS builds enable Myr's `native-clipboard` feature by default.
Image copying works even with graphics switched to text at runtime.
On other platforms, over SSH or with `MYR_NATIVE_CLIPBOARD=0`, text uses
the terminal's OSC 52 support and image copying is unavailable. Build with
`--no-default-features --features kitty` to keep image previews without
the native clipboard.

## Directory history

The path above the column names is relative to the directory where you
started Files. Click a path component to open that folder. The bottom
border shows Filter and Sort. Press `/` to edit the filter there or `s` to
choose a sort order.

In the demo, try the following from the starting directory, `aster`.

| Action | Path in Files |
| --- | --- |
| Start Files | `.` |
| Open `notes/` with `l` | `./notes` |
| Press `Esc` to go back | `.` |
| Press `h` to go up to `projects/` | `..` |
| Open `birch/` with `l` | `../birch` |

Press `Esc` twice to retrace the last two visits and return to `aster/`.
When you go up with `h`, Files selects the folder you just left.

Press `o` or run `:history` to browse all visits, newest first. History
starts on **Back** when available. Use `j` and `k` to preview a path or
`/` to filter the list. Press `Enter` to restore the visit's filter and
selection, or `Esc` to leave History without moving.

Visiting the same folder again creates a separate entry. Jumping to a visit
keeps Forward available. Opening a new directory from there replaces the
forward visits. History lasts until you quit.

## Configure

The optional user layout lives at `~/.config/myr-files/ui.myr`, respecting
`$XDG_CONFIG_HOME`. Changes reload live; invalid edits retain the previous layout.
The `:theme` picker saves the accepted theme there.

```myr
app { theme: 'catppuccin-mocha' }
pane files { filtering: true, sorting: true }
pane bookmarks { sorting: false }
pane preview { wrap: false }

screen browser { floating: ['history', 'help', 'commands'] } [
  bookmarks files files preview preview
  bookmarks files files details details
] cols < 80 || rows < 20 [
  files
] cols < 110 [
  bookmarks files preview
  bookmarks files details
]
```

The [embedded defaults](src/app.myr) define the responsive layout. Layouts use equal
cells, repeated names for spans, and terminal-size conditions. Files and bookmarks
expose `filtering` and `sorting`; preview and details expose `wrap`. Columns remain
app-defined. `help`, `commands`, and Myr's `themes` and `panes` panes can also be placed and configured.

Use `:editConfig`, `:editScreenConfig` or `:editPaneConfig` to edit settings
at different scopes.

## Try a layout

[files.myr](examples/files.myr) uses Catppuccin Latte, puts bookmarks
beside the directory list and disables wrapping in the preview. Try it
on a temporary copy so theme changes stay out of your usual settings.

```sh
sample_config=$(mktemp -d) &&
  cp examples/files.myr "$sample_config/ui.myr" &&
  cargo run --locked -- --demo --config "$sample_config/ui.myr"
```

Press `b` for bookmarks, `v` for preview and `o` for floating history.
Try filtering Files or Bookmarks.
Only the files table supports sorting in this layout. Narrow the terminal
and open `:panes` to reach omitted views.

## Syntax highlighting

In `apps/files`, select `Cargo.toml` or `src/main.rs` to see code
in the active Myr theme. Press `v` to scroll the preview. Highlighting
works in a text terminal and leaves [copied contents](#copy-paths-and-contents)
unchanged.

Files uses [Syntect](https://github.com/trishume/syntect) for Rust,
Markdown, HTML, CSS, JavaScript, Python, Go, Bash, Zsh and other bundled syntaxes.
The [extra grammars](../../crates/syntax/syntaxes) cover TypeScript, TSX, JSX,
TOML, Nix and Zsh completion caches.
Myr supplies the tokens for `.myr`, JSON and JSON5. Files checks the
filename and extension before trying the first line, so a shebang can
identify a script without an extension.

To [add or override a syntax](src/preview/syntax.rs) in Files, save a trusted `.sublime-syntax` file directly
in `$XDG_CONFIG_HOME/myr-files/syntaxes/` or `~/.config/myr-files/syntaxes/`
and restart Files. For example, save this as `Notes.sublime-syntax` to
highlight the word `TODO` in `.notes` files.

```yaml
%YAML 1.2
---
name: Notes
file_extensions: [notes]
scope: text.notes
contexts:
  main:
    - match: '\bTODO\b'
      scope: keyword.other.notes
```

User definitions take precedence for matching names and extensions. The
last matching file in filename order wins. Files skips unreadable definitions,
links and definitions over 1 MiB. Use `--no-config` to skip user definitions.
The directory being browsed never supplies syntax rules.

## Preview behavior

Files recognizes PNG, JPEG, GIF and WebP by their contents. Images fit inside
the pane and respect the photo's orientation. Transparent areas show a
checkerboard. Animated files show their first frame.

Myr detects Rex and Kitty automatically. Set `app { graphics: 'text' }` in
`ui.myr` to start in text mode. Use `MYR_KITTY=1` to opt in on another
compatible terminal or `MYR_KITTY=0` to disable graphics. To build without
the decoder, run `cargo run --locked --no-default-features`.

Files starts a fresh sandboxed process for each image preview, including
text summaries. The browser checks the file signature and sends bytes over
a private socket after the helper installs its restrictions. The helper
gets no file path. It can return dimensions and RGB pixels. Files supplies
all labels and error text.

The helper has **4 seconds of CPU time** and **6 seconds total**. Linux
limits its address space to **384 MiB**. On macOS, the helper can map
**384 MiB** beyond its startup mappings and Files also monitors its memory
footprint against the same budget. A failed or timed-out preview leaves
the browser running.

Image previews use Seatbelt on macOS and seccomp on 64-bit x86 and ARM
Linux. If the sandbox is unavailable, Files skips image decoding. You can
still browse directories and preview text files.

- Background workers read files and discard obsolete results when the selection changes.
- The preview fits within **1,280 px** on its longest side. The pane title
  shows the original dimensions, adjusted for orientation.
- Files decodes large JPEGs at reduced resolution with
  [`zune-jpeg`](https://docs.rs/zune-jpeg/latest/zune_jpeg/struct.JpegDecoder.html#method.decode_scaled_into).
  The source limit is **64 megapixels** for JPEG and **24 megapixels**
  for PNG, GIF and WebP.
- Graphical previews have a **16 MiB** file limit, a **16,384 px** limit per side
  and a **96 MiB** limit on decoded pixel buffers. Progressive JPEGs can
  use additional working memory while the decoder combines scans.
- UTF-8 previews show up to **64 KiB**. Unknown formats and previews with
  a line longer than 4,096 bytes use plain text.
- Empty, binary, non-UTF-8, symlink, and special files have explicit preview states.
- Symlinks are displayed, but the preview does not follow them. Special files are not read.
- Control characters are displayed as text, so file content cannot emit terminal commands.
- A refresh failure appears in its pane. `r` retries; parent and history navigation remain available.

## Framework integration

| Myr owns | The app owns |
| --- | --- |
| `TableWidget`: filtering, sorting, selection, mouse interaction | Directory entries, metadata and table columns |
| `RoutedSession` keeps destinations, visits and focus together | Directory identities and parent relationships |
| `LatestWorker` runs replaceable reads and drops obsolete replies | Bounded file reads, decoding and clipboard policy |
| `Resource` tracks request IDs, loading and errors | Per-visit listings, previews and refresh policy |
| `PaneHost`, `.myr`, `ConfigRuntime` | Widget storage and interpreting app actions |
| `PaneControls` routes clicks, focus changes, Help and Commands | `PaneWidgets` selects the current visit's widgets and returns paths |
| `ConfigSession` manages the theme and pane pickers | Available application actions and directory navigation |
| Terminal runner and scoped configuration editor | Bookmarks and explicit file-editor requests |

Files implements `ConfiguredApplication`. `AppSession::visit_controls` borrows
the current directory and bookmarks through the [pane selector](src/content.rs).
Both tables return a path. [Files](src/main.rs) decides what to open.
`AppSession::navigate` checks the destination's widgets before changing history.
Only a successful move starts a fresh directory read.
The [path bar](src/header.rs) uses `Pane::controls_area` to position links.
Only the file list opts into `TableWidget::with_controls_on_bottom_border()`.
The [History pane](src/history.rs) uses Myr's `HistoryPane` with retained
visit IDs. `ScreenNavigation::Jump` restores the chosen visit even when two
rows have the same directory name. `HistoryPane::reset` clears the last
search while keeping the pane settings.
For `:cd directory notes`, Myr restores focus and passes the entire argument
to Files. Files resolves the path and creates a visit. Opening and closing
Help leaves directory history alone.

Each [directory visit](src/views.rs) keeps a `ScrollState` for its preview.
Myr's `TextView::semantic` uses it for scrolling and search. The
[preview worker](src/preview.rs) maps [syntax scopes](../../crates/syntax/src/lib.rs)
to Myr roles once per text preview. The widget highlights matches across
syntax spans and skips messages marked with `SemanticLine::without_search`.
The worker requests pixels only for a visible graphical preview.
Files and [myread](../read/README.md#view-images) share the image helper.
The [sandbox supervisor](../../crates/picture/src/sandbox.rs) enforces the deadline
and bounds replies from the [decoder](../../crates/picture/src/sandbox/decoder.rs).
[`PictureView`](../../crates/picture/src/picture.rs) pairs the thumbnail with a text fallback
using `myr::graphics::Graphic`. Myr handles placement, overlays and cleanup.

Myr's existing `FileBrowser` is a file-selection dialog. This app uses its generic
`TableWidget` to support sortable metadata columns and independent preview/details
panes without implementing another filtering or sorting interaction.

Files prepares settings for directories in Back and Forward history with
`prepare_inactive`. Myr checks the active directory, bookmarks and history
tables even when the layout omits them. If any check fails,
every directory keeps its previous settings.

Files keeps separate `LatestWorker` instances for directory listings, previews
and [clipboard reads](src/yank.rs). Moving the cursor can cancel an image decode
without interrupting a directory refresh. Before writing to the clipboard, Files
checks that the visit, pane and selected file still match the copy request.

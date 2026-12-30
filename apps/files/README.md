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
enter the Files workspace and try a disposable directory.

```sh
cd apps/files
cargo run --locked -- --demo --no-config
```

To browse your own files, run `cargo run --locked` in the current
directory or pass a path, for example `cargo run --locked -- src`.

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

Bookmarks live in `~/.config/myr-files/bookmarks.json`. `$XDG_CONFIG_HOME`
replaces `~/.config`. Demo bookmarks last one run. `--no-config` disables
saved configuration and bookmarks. To try both with temporary settings, use

```sh
settings=$(mktemp -d) &&
  cargo run --locked -- . --config "$settings/ui.myr" \
    --bookmarks "$settings/bookmarks.json"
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

In the demo, start in `aster/` and try this route.

| Keys | What happens | Path in Files |
| --- | --- | --- |
| `gg`, then `l` | Select the first row and enter `notes/` | `./notes` |
| `Esc` | Return to `aster/` with `notes/` selected | `.` |
| `h` | Go up to `projects/` with `aster/` selected | `..` |
| `j`, then `l` | Select and enter `birch/` | `../birch` |
| `Esc`, then `Esc` | Retrace both visits and return to `aster/` | `.` |

Press `o` or run `:history` to browse all visits, newest first. History
starts on **Back** when available. Use `j` and `k` to preview a path or
`/` to filter the list. Press `Enter` to restore the visit's filter and
selection, or `Esc` to leave History without moving.

Visiting the same folder again creates a separate entry. Jumping to a visit
keeps Forward available. Opening a new directory from there replaces the
forward visits. History lasts until you quit.

## Configure

User [settings](../../README.md#configuration) for `myr-files` override
the [embedded layout](src/app.myr). Save a change to see it immediately.
An invalid edit leaves the last working layout in place.

```myr
pane bookmarks { sorting: false }
pane preview { wrap: false }
```

Files and Bookmarks accept `filtering` and `sorting`. Preview and Details
accept `wrap`. Files defines the columns. Use `:editConfig`,
`:editScreenConfig` or `:editPaneConfig` to edit the corresponding scope.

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
Both Files and Bookmarks support filtering. Only Files supports sorting
in this layout. Narrow the terminal and open `:panes` to reach hidden views.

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

For [text mode](../../README.md#text-and-kitty-graphics), set
`app { graphics: 'text' }` in `ui.myr`. Use
`cargo run --locked --no-default-features` to omit the decoder and native clipboard.

| Resource | Limit |
| --- | --- |
| Text preview | 64 KiB. Lines over 4,096 bytes disable highlighting. |
| Image source | 16 MiB and 16,384 px per side |
| Source pixels | 64 megapixels for JPEG, 24 for PNG, GIF and WebP |
| Decoded pixel buffer | 96 MiB |
| Thumbnail | 1,280 px on the longest side. The title uses the original, oriented dimensions. |

Large JPEGs use [reduced-resolution decoding](https://docs.rs/zune-jpeg/latest/zune_jpeg/struct.JpegDecoder.html#method.decode_scaled_into).
Progressive scans can require extra working memory. Files displays control
characters as text and skips symlinks and special files. Press `r` to retry
a failed read.

<details>
<summary>How Files isolates image decoding</summary>

For each preview, including a dimensions-only summary, Files checks the
signature and starts a [sandboxed helper](../../crates/picture/src/sandbox.rs).
After applying its restrictions, the helper receives bytes over a private
socket. The [decoder](../../crates/picture/src/sandbox/decoder.rs) returns
dimensions and optional RGB pixels. Files supplies labels and error text.

The helper has 4 seconds of CPU time and 6 seconds total. Linux limits its
address space to 384 MiB. On macOS it can map 384 MiB beyond its startup
mappings and Files monitors its footprint against the same budget.

Files uses Seatbelt on macOS and seccomp on 64-bit x86 and ARM Linux.
If the sandbox is unavailable, Files skips image decoding. You can still
browse directories and preview text.

</details>

## Framework integration

Follow a [directory visit](#directory-history) from one pane to the next.

1. [Files](src/main.rs) asks `AppSession::navigate` to check a destination
   before it leaves the current directory. A successful move starts a fresh
   listing. The [path bar](src/header.rs) and the [history picker](src/history.rs)
   can both request navigation. History jumps use visit IDs so two visits to
   the same path remain distinct.
2. [Listings](src/views.rs) share a `TableModel` when entries and displayed
   ages are unchanged. Each visit saves its own `TableState` for filters,
   sort, cursor, marks and scrolling. On a layout reload, `prepare_inactive`
   checks the other visits before settings change.
3. The [pane selector](src/content.rs) pairs a visit's scroll state with
   `TextView::semantic`. Search can cross the [syntax spans](../../crates/syntax/src/lib.rs)
   prepared by the [preview worker](src/preview.rs). Files and
   [myread](../read/README.md#view-images) share image decoding.
   [`PictureView`](../../crates/picture/src/picture.rs) provides the
   thumbnail and text fallback.

Separate `LatestWorker` instances handle directories, previews and
[clipboard reads](src/yank.rs). Moving the cursor can cancel an image
decode without interrupting a listing. Before copying, Files checks the
visit, pane and selected file again.

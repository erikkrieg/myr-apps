# myread

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

Read Markdown a page at a time. Follow a link into another document and
press Esc to return to the same page and link.

<details>
<summary>Table of contents</summary>

- [Try it](#try-it)
- [Read the Arcane edition](#read-the-arcane-edition)
- [Read and follow links](#read-and-follow-links)
- [Open your documents](#open-your-documents)
- [View images](#view-images)
- [Configuration](#configuration)
- [Framework integration](#framework-integration)
- [Development](#development)

</details>

![myread with the first link selected and shortcuts for page turns, links and Back.](docs/read.png)

## Try it

From the repository root, use [Rust or the Nix shell](../../README.md#run)
to open the bundled library.

```sh
cd apps/read
cargo run --locked -- --demo --no-config
```

1. In **documents**, type `/welcome` and press Enter to apply the filter.
2. Open `welcome.md` with Enter. If it spans several pages, try `l` then `h`.
3. Use `n` to select **observatory** and press Enter to follow the link.
4. Press Esc to return to the same link. Press Esc again to see the filtered library.

## Read the Arcane edition

In Rex or another terminal with Kitty graphics, open *The Hollow Stars*
from `apps/read` with the following command.

```sh
cargo run --release --locked -- --arcane --no-config
```

Arcane shows two facing pages in a wide window. Press `n` or `N` to move
between links. The focused link pulses with a soft blue glow. Press Enter
to follow it.

- Turn a leaf with `l` or click the right margin. Use `h` or the left
  margin to turn back. A narrow window shows one page at a time.
- Click **the drowned tower** to skim to a later part of the same book.
  Press Esc to return to the link.
- Open **the keeper’s letter** to see the writing fade into the text
  of another file. Press Esc to return.
  The [local file rules](#open-your-documents) apply to both editions.

Use `--arcane path/to/book.md` to read your own book. In `:theme`,
choose `arcane` for the book or any other theme for the standard reader.
The picker saves your choice when you use a configuration file.
The `:arcane` shortcut switches themes for this session only.
The standard reader takes over in small windows, when Kitty graphics are unavailable, or when the book fonts
cannot display the document’s characters.

## Read and follow links

These are the default controls. Press `?` to check the current bindings after
switching [navigation profiles](#configuration).

| Context | Input | Action |
| --- | --- | --- |
| Any screen | Shift+H/J/K/L | Move focus left, down, up or right |
| Reader | `h` / `l` | Previous / next page |
| Reader | `n` / `N` | Cycle through links, images and summaries on this page |
| Reader | `j/k` or up / down | Nearest link, image or summary below / above |
| Link | Enter or click | Follow the link |
| Image | Enter or click | Open the picture in the full pane |
| Animated GIF | Space | Play, pause, resume or replay the selected picture |
| Summary | Enter, Space or click | Expand or collapse the section |
| Any screen | Esc | Cancel input, close a dialog or go back one visit |
| Reader | `c` / `:contents` | Find a heading and jump to it |
| Any screen | Ctrl-o / Ctrl-f | Back / forward through visits |
| Any screen | `b` / `:library` | Open the library |
| Any screen | `?` / `:` | Contextual help / commands |
| Any screen | `:theme` | Preview and choose a theme |
| Reader with Kitty graphics | `:arcane` | Toggle the arcane theme for this session |
| Document or text preview | `y` | Copy the visible page or spread |
| File details or full-pane image | `y` | Copy the absolute file path |
| Compatible terminal | `:graphics` | Switch between images and text |
| Any screen | `q` / `:q` | Quit |

**Esc retraces visits.** Opening a document or picture, following a link to a
different position or jumping to a heading adds a visit. Turning pages and
moving the selection keep the current visit. Back and Forward restore your
place and selection even after a resize. Esc stops where you started, including
when you opened a file directly. Press `b` to open the library from there.

The counter `[2/3]` means the second of three selectable items on this
page. Tab and Shift-Tab also cycle through them. Page Up and Page Down
still turn pages.

**Try the table of contents.** Open this README in myread, select
**▸ Table of contents** with `n` and press Space. Follow an entry with
Enter. Esc returns to the open list with that entry selected. To search
all headings, including those inside collapsed sections, press `c`.

## Open your documents

From `apps/read`, try this guide as a multi-page document or browse the
bundled Markdown files as a directory.

```sh
cargo run --locked -- README.md --no-config
cargo run --locked -- demo --no-config
```

Opening a directory lists Markdown files recursively. Discovery skips dotfiles,
dot directories, `target`, `node_modules` and symlinks. It stops with an error
if it encounters more than 4,096 entries. Opening a file lists just that document.

To start a new page in one Markdown file, put `---` on its own line with a
blank line on either side. Use `l` to turn the page and `h` to turn back.
Long passages still flow onto extra pages in small windows. Use `***` for
a visible horizontal rule.

For an illustrated spread in Arcane, put a picture on one page and
the writing on the next. A picture on its own can use the whole page
below an optional heading. On a page with both text and art, myread
can shrink the picture to keep the last few lines with it.

Save the open Markdown file in your editor to see the changes in myread.
You stay on the same page number, or the new last page if the book is
shorter. If a save leaves the file unreadable, myread keeps the last
readable copy on screen and retries automatically.

Links can reach neighboring chapters under the directory you opened, or under
the resolved file's parent when you opened a single file. For example,
`[Next](part%20two.md#details)` opens a file named `part two.md`. A path like
`../intro.md` works from a subdirectory if it stays inside the book. Links
cannot cross that boundary, use an absolute path or follow a symlink. They
skip the same hidden entries and directories as discovery. The reader decodes
paths and fragments once. Use forward slashes and omit URL schemes and queries.
Missing files and blocked links leave your current visit intact.

Follow a link to a local UTF-8 file to read it as text. Try [the page layout](src/app.myr)
or [the reader source](src/reader.rs). A link like `[Source](src/reader.rs#L12)`
opens the page containing line 12. Use `h` and `l` to turn pages and Esc to
return to the link. [Images](#view-images) open on their own page. Other
binary files, non-UTF-8 text, empty files and oversized text files open a
details page with their size and path. Press `y` there to copy the path.

`[Details](#details)` jumps within a chapter. Generated IDs keep lowercase
Unicode letters, numbers, hyphens and underscores, replacing whitespace with
hyphens. Repeated headings receive `-1`, `-2` and so on, skipping IDs already
used. Explicit IDs such as `## Details {#Part-One}` preserve spelling and case.

The reader displays headings, paragraphs, lists, emphasis, quotes, code and links.
Tables fill the [reading width](#configuration). Text wraps inside each cell,
and column headings repeat on later pages when space allows. In narrow panes,
rows stack into labeled fields. Use `n` and `N` to select links inside cells.

Code blocks have a shaded background, including blank and wrapped lines.
When the theme can't show shading, thin lines mark the sides of each block.
Add a language such as `sh`, `rust`, `myr` or `ts` after the opening fence
to highlight the code. Unknown or missing tags keep the plain code style.

Fences and text previews use the [built-in grammars from Files](../files/README.md#syntax-highlighting).
myread skips highlighting for blocks or previews over 64 KiB or with a line
over 4,096 bytes. The text stays readable.

A `<details>` section starts collapsed unless it has the `open` attribute.
Its `<summary>` supplies the label, which defaults to **Details**. Nested
sections toggle independently. Jumping to a heading opens its enclosing
sections. Other HTML in the document body appears as text.

The reader never fetches web pages or remote images.
Open a regular UTF-8 Markdown file (`.md` or `.markdown`) or a trusted local
library. Documents and linked text previews are read-only and limited to
1 MiB. Path checks assume files and directories stay in place during a read.

## View images

[Open this guide](#open-your-documents) in Rex or Kitty. Press `n` until a thin border appears around the screenshot. The border
matches the highlight on selected text. Press Enter to view the picture
in the full pane, then Esc to return. You can also click the picture.

This works for embedded images such as `![Reading a book](docs/read.png)`
and for pictures in their own table cells. If an image is wrapped in a
link, Enter follows that link so a thumbnail can point to a larger file.

An animated GIF starts as a still. Select it with `n` and press Space to
play it on the page. Press Space again to pause or resume. Enter opens
the GIF in the full pane and plays it once from the start. Playback stops
on the last frame, even if the file normally loops. Space replays it.
Esc returns to the still on the page.

Type `:graphics` to switch to alt text and back. To start in text mode,
set `app { graphics: 'text' }` in [your configuration](#configuration).
See [terminal detection](../../README.md#text-and-kitty-graphics).
Build with `cargo build --locked --no-default-features` to omit the image helper.

myread loads local PNG, JPEG, GIF and WebP images within the same library
boundary as links. The [Files preview limits](../files/README.md#preview-behavior)
apply to source files, including the 16 MiB size limit. The longest side of
a decoded preview is at most 1,280 pixels inline or 2,400 pixels in the
full pane. When you open a picture or GIF, myread fits it to the pane,
preserving its proportions even when enlarging a small image.

For playback, keep each GIF within 1,920 pixels per side, 2.1 megapixels
per frame, 45 megapixels across all frames, 240 frames and 60 seconds.
For example, 72 frames at 800 × 450 use about 26 megapixels. If playback
exceeds a limit, the reader falls back to the still.

The reader shows alt text for missing or unsupported images, when graphics
are off, or when the sandbox is unavailable. In text mode, Enter on a local
image opens its file details. If you restore a missing image, switch graphics
off and back on to load it.

## Configuration

The [embedded layout](src/app.myr) starts in the library with the
`catppuccin-mocha` theme. To use Arcane by default, add this to your
[configuration](../../README.md#configuration) for `myread`.

```myr
app { theme: 'arcane', navigationKeys: 'shiftHjkl' }
pane page { maxWidth: 80 }
```

The Kitty build includes the [book typefaces](../../THIRD_PARTY.md) for
offline reading. In the standard reader, `maxWidth` sets a limit of 20–240
columns (default 92). Narrow panes wrap sooner.

With [two-step navigation](../../README.md#try-myr-interactions), press Enter
to use the page, Esc to leave it, then Esc to go back. The reader reserves
`h/l` for page turns, including in the `hl` profile.

## Framework integration

- **Visits.** [myread](src/main.rs) opens a link with
  `ScreenNavigation::Visit`. Each [visit](src/views.rs) keeps its own
  position and selection. Visits can share a parsed document. Leaving
  a page releases its layout cache.
- **Two kinds of reload.** The [Markdown watcher](src/reload.rs) waits
  for a stable file revision and calls `WakeHandle::wake` after publishing
  a result. For a `.myr` edit, `prepare_inactive` checks Back and Forward
  visits alongside Myr's active-screen check before settings change.
- **Rendering.** [pulldown-cmark](https://docs.rs/pulldown-cmark/latest/pulldown_cmark/)
  parses Markdown. The [code renderer](src/document/code.rs) keeps tokens as
  Myr color roles so theme changes and reflow can reuse them. The
  [picture loader](src/pictures.rs) sends visible images through the
  [shared sandbox](../../crates/picture/src/lib.rs) and wakes the UI for
  completed images and GIF frames. [Pagination](src/document/figures.rs)
  keeps each image together.

## Development

```sh
cargo test --locked
```

Try the [bundled documents](#try-it) when changing navigation. Follow a
link, then press Esc and check the original reading position and selection.

# myread

[All apps](../../README.md#choose-an-app) · [Source](src/main.rs)

Read Markdown a page at a time. Follow a link into another document and
press Esc to return to the same page and link.

<details>
<summary>Table of contents</summary>

- [Try it](#try-it)
- [Read and follow links](#read-and-follow-links)
- [Open your documents](#open-your-documents)
- [Configuration](#configuration)
- [Framework integration](#framework-integration)
- [Development](#development)

</details>

![myread with the first link selected and shortcuts for page turns, links and Back.](docs/read.png)

## Try it

From the myr-apps checkout, use [Rust or the development shell](../../README.md#run)
to open the bundled library.

```sh
cargo run --locked -p myread -- --demo --no-config
```

1. In **documents**, type `/welcome` and press Enter to apply the filter.
2. Press Enter to open the document. Press `l` to turn the page and `h` to return.
3. Press `n` to select the observatory link and Enter to follow it.
4. Press Esc to return to the same link. Press Esc again to see the filtered library.

## Read and follow links

These are the default controls. Press `?` to check the current bindings after
switching [navigation profiles](#configuration).

| Context | Input | Action |
| --- | --- | --- |
| Any screen | Shift+H/J/K/L | Move focus left, down, up or right |
| Reader | `h` / `l` | Previous / next page |
| Links | `n` / `N` | Next / previous link on this page, wrapping at either end |
| Links | `j/k` or up / down | Nearest link on a line below / above |
| Links | Enter or click | Follow a link |
| Any screen | Esc | Cancel input, close a dialog or go back one visit |
| Reader | `c` / `:contents` | Find a heading and jump to it |
| Any screen | Ctrl-o / Ctrl-f | Back / forward through visits |
| Any screen | `b` / `:library` | Open the library |
| Any screen | `?` / `:` | Contextual help / commands |
| Any screen | `:theme` | Preview and choose a theme |
| Document or text preview | `y` | Copy the current page |
| File details | `y` | Copy the absolute file path |
| Any screen | `q` / `:q` | Quit |

**Esc retraces visits.** Opening a document, following a link to a different
position or jumping to a heading adds a visit. Turning pages and selecting
links keep the current visit. Back and Forward restore your place and selected
link even after a resize. Esc stops where you started, including when you
opened a file directly. Press `b` to open the library from there.

The counter `[2/3]` means the second of three links on this page. Tab and
Shift-Tab also select the next and previous links. Page Up and Page Down
still turn pages.

## Open your documents

Pass a Markdown file to read it directly, or a directory to browse its documents:

```sh
cargo run --locked -p myread -- /path/to/book.md
cargo run --locked -p myread -- /path/to/library
```

Opening a directory lists Markdown files recursively. Discovery skips dotfiles,
dot directories, `target`, `node_modules` and symlinks. It stops with an error
if it encounters more than 4,096 entries. Opening a file lists just that document.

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
return to the link. Binary, non-UTF-8, empty and oversized files open a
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

Images appear as alt-text placeholders. HTML appears as text. The reader
does not fetch web pages or open external links.

Open a regular UTF-8 Markdown file (`.md` or `.markdown`) or a trusted local
library. Documents and linked previews are read-only and limited to 1 MiB.
Path checks assume files and directories stay in place during a read.

## Configuration

User settings live at `~/.config/myread/ui.myr`, or
`$XDG_CONFIG_HOME/myread/ui.myr`. Use `--config PATH` for another file, or
`--no-config` for session-only preferences.

```myr
app { theme: 'dracula', navigationKeys: 'shiftHjkl' }
pane page { maxWidth: 80 }
```

`maxWidth` controls the reading measure in terminal columns (20–240; default 92).
Smaller terminals still wrap to the available width. Layout and theme edits reload
live without reopening the document.

With `:navigationKeys escapeEnter`, press Enter to use the page, Esc to
leave it, then Esc again to go back. You can turn pages with `h/l` in
either mode. In the `:navigationKeys hl` profile, the page also keeps
`h/l` for page turns. Use `:navigationKeys shiftHjkl` to restore the default.

Use `:editConfig`, `:editScreenConfig` or `:editPaneConfig` to open a
configuration draft in your editor.

## Framework integration

| Myr owns | myread owns |
| --- | --- |
| Panes, themes, configuration and live reload | Markdown loading and interpretation |
| Table filtering, sorting and activation | Library discovery and link resolution |
| Screen visits and retained history | Reading positions and pagination |
| Input dispatch, contextual help and commands | Page-turn and link-selection actions |
| Floating panes and focus | Contents derived from document headings |

[Each visit](src/views.rs) implements `PaneWidgets`. The reader's
[`ConfiguredApplication` implementation](src/main.rs) passes the current
visit to `AppSession::visit`. The app binds page turns to the page pane.
The reader widget handles link selection. Both contribute shortcuts to the
same Help pane.
During reload, `ScreenSession::refresh_visits` asks each visit to prepare
its settings. A failure in forward history leaves the current view intact.

Markdown parsing uses [pulldown-cmark](https://docs.rs/pulldown-cmark/latest/pulldown_cmark/).
The [code renderer](src/document/code.rs) keeps syntax colors as Myr roles
so changing the theme or reading width reuses the same tokens.
The app caches parsed documents shared between retained visits and drops inactive
pagination caches. It does not add a framework-owned document model.

## Development

```sh
cargo test --locked -p myread
```

Try the [bundled documents](#try-it) when changing navigation. Follow a
link, then press Esc and check the original reading position and selection.

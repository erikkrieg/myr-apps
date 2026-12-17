# myread

Read Markdown as a book: turn terminal-sized pages, enter links, and follow them
into another document. Back restores the place you left.

<details>
<summary>Table of contents</summary>

- [Try it](#try-it)
- [Read and follow links](#read-and-follow-links)
- [Open your documents](#open-your-documents)
- [Configuration](#configuration)
- [Framework integration](#framework-integration)
- [Development](#development)

</details>

![myread with a Markdown document and its focused link.](../../docs/assets/read.png)

## Try it

From the myr-apps checkout, use [Rust or the development shell](../../README.md#run)
to open the bundled library.

```sh
cargo run --locked -p myread -- --demo --no-config
```

1. In **documents**, type `/welcome` and press Enter to apply the filter.
2. Press Enter to open the document. Page Down and Page Up turn pages.
3. Use `h/l` to select a link, then Enter to follow it.
4. Press Ctrl-o to return to the previous document and reading position.

## Read and follow links

These are the default controls. Press `?` to check the current bindings after
switching [navigation profiles](#configuration).

| Context | Input | Action |
| --- | --- | --- |
| Any screen | Shift+H/J/K/L | Move focus left, down, up or right |
| Links | `h/l` or Shift-Tab / Tab | Previous / next link in reading order |
| Links | `j/k` or up / down | Nearest link on a line below / above |
| Links | Enter or click | Follow a link |
| Reader screen | Escape | Return to the library |
| Reader | Page Up / Page Down | Turn pages without changing interaction scope |
| Reader | `c` / `:contents` | Find a heading and jump to it |
| Any screen | Ctrl-o / Ctrl-f | Back / forward through document visits |
| Any screen | `b` / `:library` | Open the library |
| Any screen | `?` / `:` | Contextual help / commands |
| Any screen | `:theme` | Preview and choose a theme |
| Page entered | `y` | Copy the current page |
| Any screen | `q` / `:q` | Quit |

**Page turns keep the same visit.** Following a link or choosing a heading adds
a visit when it changes your place, even if you jump to the same heading again.
Back and Forward restore the reading position and selected link at the new
terminal size. In link mode, `[2/3]` means the second of three links on this page.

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
Missing or unsupported targets leave your current visit intact.

`[Details](#details)` jumps within a chapter. Generated IDs keep lowercase
Unicode letters, numbers, hyphens and underscores, replacing whitespace with
hyphens. Repeated headings receive `-1`, `-2` and so on, skipping IDs already
used. Explicit IDs such as `## Details {#Part-One}` preserve spelling and case.

The reader displays headings, paragraphs, lists, emphasis, quotes, code and links.
Images appear as alt-text placeholders; HTML appears as text. This first version
does not render tables as grids, fetch web pages or open external links.

Documents are read-only. Use regular UTF-8 Markdown files (`.md` or `.markdown`)
up to 1 MiB. Open trusted local libraries. Path checks assume files and
directories stay in place during a read.

## Configuration

User settings live at `~/.config/myread/ui.myr`, or
`$XDG_CONFIG_HOME/myread/ui.myr`. Use `--config PATH` for another file, or
`--no-config` for session-only preferences.

```myr
app { theme: 'dracula', navigationKeys: 'escapeEnter' }
pane page { maxWidth: 80 }
screen library { backToParent: false }
```

`maxWidth` controls the reading measure in terminal columns (20–240; default 92).
Smaller terminals still wrap to the available width. Layout and theme edits reload
live without reopening the document.

With `:navigationKeys escapeEnter`, use `h/l` at screen level to turn pages,
Enter to focus links and Escape to leave them. Use `:navigationKeys shiftHjkl`
to restore the default or `:navigationKeys hl` to select parent and open.
In the h/l profile, use `p` to enter pane/page navigation and Escape to leave it.
Page Up / Page Down remain available while using links. `:editConfig`,
`:editScreenConfig` and `:editPaneConfig` open scoped configuration drafts in your
editor.

## Framework integration

| Myr owns | myread owns |
| --- | --- |
| Panes, themes, configuration and live reload | Markdown loading and interpretation |
| Table filtering, sorting and activation | Library discovery and link resolution |
| Screen visits and retained history | Reading positions and pagination |
| Input dispatch, contextual help and commands | Page-turn and link-selection actions |
| Floating panes and focus | Contents derived from document headings |

The reader registers explicit screen-level page-turn bindings. Entered-page link
bindings belong to the custom reader widget. Both use Myr's action discovery and
dispatch; the app does not intercept raw navigation keys ahead of the framework.

Markdown parsing uses [pulldown-cmark](https://docs.rs/pulldown-cmark/latest/pulldown_cmark/).
The app caches parsed documents shared between retained visits and drops inactive
pagination caches. It does not add a framework-owned document model.

## Development

Inside the development shell:

```sh
cargo test --locked -j 2 -p myread
cargo clippy --locked -j 2 -p myread --all-targets -- -D warnings
cargo build --locked -j 2 -p myread
python3 -B tools/read_terminal_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
```

The terminal workflow uses synthetic documents and temporary configuration. It
checks links, history, pagination, resizing, contents, themes, mouse interaction,
all three navigation profiles and terminal restoration. Captures default to
`/tmp/myread-captures`.

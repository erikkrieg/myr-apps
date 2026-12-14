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

From the myr-apps checkout, enter `nix develop` once. Nix needs flakes enabled and
SSH access to the private Myr repository. Then run the bundled library:

```sh
cargo run --locked -p myread -- --demo --no-config
```

1. Press Enter to enter **documents**.
2. Type `/welcome`, press Enter to apply the filter, then Enter to open the document.
3. Use `h/l` to turn pages. Press Enter to focus links.
4. Use `h/l` to select a link, then Enter to follow it.
5. Press Ctrl-o to return to the previous document and reading position.

## Read and follow links

| Context | Input | Action |
| --- | --- | --- |
| Screen | `h/l` | Previous / next page |
| Screen | Enter | Enter the page's links |
| Links | `h/l` or Shift-Tab / Tab | Previous / next link in reading order |
| Links | `j/k` or up / down | Nearest link on a line below / above |
| Links | Enter or click | Follow a link |
| Links | Escape | Return to page turning |
| Reader screen | Escape | Return to the library |
| Reader | Page Up / Page Down | Turn pages without changing interaction scope |
| Reader | `c` / `:contents` | Find a heading and jump to it |
| Any screen | Ctrl-o / Ctrl-f | Back / forward through document visits |
| Any screen | `b` / `:library` | Open the library |
| Any screen | `?` / `:` | Contextual help / commands |
| Any screen | `:theme` | Preview and choose a theme |
| Page entered | `y` | Copy the current page |
| Any screen | `q` / `:q` | Quit |

**Pages are view state; links create visits.** Turning ten pages does not add ten
history entries. Resizing keeps a position in the text and recalculates the page
containing it. Documents and reading positions are retained for the current session.

## Open your documents

Pass a Markdown file to read it directly, or a directory to browse its documents:

```sh
cargo run --locked -p myread -- /path/to/book.md
cargo run --locked -p myread -- /path/to/library
```

Relative links such as `[Next](chapter-two.md)` and heading anchors such as
`[Details](#details)` work within and between documents. Percent-encoded spaces
in paths are supported. Heading IDs are lowercase text with spaces replaced by
hyphens; repeated headings receive `-1`, `-2`, and so on. Explicit heading IDs
such as `## Details {#details}` are supported too.

The reader displays headings, paragraphs, lists, emphasis, quotes, code and links.
Images appear as alt-text placeholders; HTML appears as text. This first version
does not render tables as grids, fetch web pages or open external links.

Files must be UTF-8 Markdown (`.md` or `.markdown`) up to 1 MiB. Directory discovery
is recursive, skips hidden entries, `target`, `node_modules` and symlinked entries,
and stops with an error beyond 4,096 entries. Documents are read-only.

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

`:navigationKeys` toggles between Myr's Escape/Enter and h/l navigation profiles.
In the h/l profile, use `p` to enter pane/page navigation and Escape to leave it;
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
both navigation profiles and terminal restoration. Captures default to
`/tmp/myread-captures`.

# Myr apps changelog

## Unreleased

These notes cover the development line. See the [release policy](docs/release-policy.md)
to reproduce a build or update the locked Myr revision.

### Navigation and selection

- [Todo](apps/todo/README.md#controls) and [myread](apps/read/README.md)
  start with `escapeEnter`. Press Enter to enter the selected pane and Esc
  to leave it. Monitor, Files, Paint and myrsweeper default to `hl`. Use
  `:navigationKeys hl` to select that profile explicitly.
- [Monitor](docs/monitor.md) accepts `:errors` as an alias for `:logs`.
  In [Paint](apps/paint/README.md), `:save` aliases `:w`. Use ordinary quit
  to review unsaved work. In Todo and Paint, `:q!` discards unsaved edits.
- In Monitor, Files and Todo, switching panes keeps a
  [filter draft](docs/filter-focus.md) open. Return and press Enter to
  accept or Esc to restore the original query, cursor and marks that still
  exist. Copy includes hidden marks. Check the selection before a
  [bulk edit](apps/todo/README.md#try-a-batch-edit).

### Configuration and files

- Try [layout overrides](examples/README.md) on a temporary copy. Use
  equal cells and repeated pane names for spans. Replace nested groups
  or track sizing with terminal-size variants.
- [Files](apps/files/README.md) keeps UTF-8 bookmarks as JSON strings.
  Other names need a reader that understands the native format on the
  same platform. Retain a copy before switching versions.
- A failed Todo save keeps the draft open. Paint checks for changes on disk
  before replacing a document. Save or copy your work before exiting.
  Neither app restores unsaved work after a forced quit.

### Building the apps

- Cargo and Nix track Myr over HTTPS. Keep both committed locks when
  reproducing a build. The [terminal checks](docs/testing.md) use fictional
  data. Live monitoring and screenshot capture are separate opt-in steps.

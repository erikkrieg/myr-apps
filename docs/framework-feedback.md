# Building a system monitor with Myr

This is an independent consumer exercise: one screen with CPU, memory, disk, and network widgets. It uses Myr's public Git dependency without path patches. It now consumes the `codex/table-interactions` feature branch while the framework changes await integration.

**Result:** the model boundary works well. Most integration effort went into connecting interaction components. The observations below are evidence from this app, not an approved feature plan.

## What worked

| Capability | Evidence from the monitor |
| --- | --- |
| App-owned data | One worker samples metrics into a single latest-value slot. Widgets borrow the model. Hiding or moving a pane does not affect collection or history. |
| Custom widgets | CPU gauges and charts use Ratatui through Myr's public re-export inside a Myr widget. No framework renderer changes were needed. |
| Responsive layouts | Flat cell grids and size conditions cover the dashboard. `PaneHost` opens omitted panes without introducing screen history. |
| Retained table state | Replacing live projections preserves the selected device, query, and sort. Tests cover cursor identity even when numeric sorting moves rows. |
| Configuration | Typed app and widget settings validate before application. Reload changes presentation while preserving the model and table state. Invalid files keep the previous configuration. |
| Terminal lifecycle | The terminal runner handles raw mode, mouse capture, shutdown, and editor integration. PTY checks verify restoration after both normal quit and Ctrl-C. |

## Friction encountered

### A command palette needs routing infrastructure

`CommandDialog` requires a route type and `ScreenCatalog`, even for commands that never navigate. This app provides `MonitorRoute` and `CommandsOnly` as adapters. They contain no useful domain behavior.

A command-only constructor could remove this scaffolding. The existing destination-aware API remains useful for apps with multiple screens.

### Resolved: table controls and event routing

The monitor now retains `TableWidget<String>` for disks and network. Myr owns
filter controls, input placement, sort choices, keyboard/mouse interaction and
contextual bindings. The app supplies `Table` columns and searchable `Item`s.
`replace_items` retains interaction state as samples arrive, including a filter
cancel snapshot refreshed against the latest devices.

The app no longer constructs a sort overlay or paints its own filter and sort
controls. It exposes `filtering` and `sorting` booleans for disk/network panes and
maps those to `TableOptions`; columns remain app-defined. For example:

```myr
pane network { filtering: true, sorting: false }
```

`PaneHost::route_event` gives widgets first refusal outside Pane mode and handles
unconsumed navigation. Escape cancels a filter, sort chooser or selection before
closing a floating pane. The monitor also uses the existing command widget
adapter and keeps CPU scrolling in its custom widget.

### Key validation needs both pane and widget kind

A CPU-only `j` binding initially conflicted with the standard row binding. Adding the `Display` kind made its scope unambiguous. The validator has no pane catalog from which to infer that relationship.

The error was useful, but the required combination was not obvious from a pane-scoped binding alone.

### Numeric settings defaults are verbose

Typed numeric settings work, but their Rust defaults use `Options::new(Value::Number("1000".into()))`. Boolean and string defaults already support `Into<Options>`. Equivalent numeric constructors would make the typed settings interface more consistent.

## Boundaries of this exercise

The monitor validates one-screen composition, custom drawing, tables, live updates, and configuration. It does not establish anything about large screen catalogs, editable domain models, or persisted sessions.

The app implements its own lightweight error view and sampling policy. Those are application choices, not evidence that Myr lacks a logs pane or background-work facilities. The app chooses which widget settings to expose; using a framework table does not expose its column schema automatically.

## Validation

- Rust tests cover rate calculations and counter resets, bounded history, numeric sorting, filter retention, configuration validation, hidden-pane retention, help, and command dispatch.
- PTY checks exercise the compiled binary with synthetic metrics, followed by a brief live sampling check on Apple Silicon macOS.
- The screenshot is rendered from terminal cells produced by the binary. Live machine details are not saved in it.
- Myr composition and routing have focused framework coverage; this app validates them through a Git dependency. Other operating systems have not been tested.

# Building a system monitor with Myr

This is an independent consumer exercise: one screen with CPU, memory, disk, and network widgets. It uses Myr's public Git dependency without a path patch or changes to the framework.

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

### Table composition is spread across several APIs

`TableSession` retains table interaction state, but the host still connects:

- filter controls and input placement;
- an explicit `sort_binding` and a sort-choice dialog;
- key dispatch, mouse selection, and overlay lifecycle;
- `Table` rows and `Picker` items with matching identities.

I initially displayed a sort hint without registering its binding. The PTY check caught that application error; the monitor now registers the framework binding and has a regression test for it. A small composition example or helper that keeps controls, bindings, and actions together would make this mistake harder to introduce.

### Escape needs host precedence

`TableSession` consumes normal-mode Escape to clear selection marks. The host also uses Escape to close a floating pane. This app explicitly gives closing an unedited floating pane priority; active filter editing still gets Escape first.

A documented event-routing recipe would help establish this precedence. It should preserve the distinction between application navigation and widget input.

### Key validation needs both pane and widget kind

A CPU-only `j` binding initially conflicted with the standard row binding. Adding the `Display` kind made its scope unambiguous. The validator has no pane catalog from which to infer that relationship.

The error was useful, but the required combination was not obvious from a pane-scoped binding alone.

### Numeric settings defaults are verbose

Typed numeric settings work, but their Rust defaults use `Options::new(Value::Number("1000".into()))`. Boolean and string defaults already support `Into<Options>`. Equivalent numeric constructors would make the typed settings interface more consistent.

## Boundaries of this exercise

The monitor validates one-screen composition, custom drawing, tables, live updates, and configuration. It does not establish anything about large screen catalogs, editable domain models, or persisted sessions.

The app implements its own lightweight error view and sampling policy. Those are application choices, not evidence that Myr lacks a logs pane or background-work facilities. Likewise, exposing only `showHistory` for these widgets is deliberate; it does not constrain arbitrary app-defined settings.

## Validation

- Rust tests cover rate calculations and counter resets, bounded history, numeric sorting, filter retention, configuration validation, hidden-pane retention, help, and command dispatch.
- PTY checks exercise the compiled binary with synthetic metrics, followed by a brief live sampling check on Apple Silicon macOS.
- The screenshot is rendered from terminal cells produced by the binary. Live machine details are not saved in it.
- Myr's own source and checkout are unchanged. Other operating systems have not been tested.

# Building a system monitor with Myr

[Monitor](../README.md) combines a dashboard, a process list and a detail screen.
It uses Myr's public Git dependency without path patches. Cargo and Nix lock the same Myr revision.

Most integration effort went into connecting interactive components. These notes describe how Monitor uses the framework.

## What worked

| Capability | Evidence from the monitor |
| --- | --- |
| App-owned data | One worker samples metrics into a single latest-value slot. Widgets borrow the model. Hiding or moving a pane does not affect collection or history. |
| Custom widgets | [Meters](../src/views.rs) use `myr::render`. [History graphs](../src/views/history.rs) pair a text chart with a lazy Kitty image using `myr::graphics::Graphic`. Myr handles the `:graphics` command and clips images around floating panes. |
| Responsive layouts | Flat cell grids and size conditions cover the dashboard. `PaneHost` opens omitted panes without introducing screen history. |
| Retained table state | Replacing live projections preserves the selected process or device, query and sort. Process keys combine the PID with its start time. |
| Screen navigation | [Typed routes](../src/routes.rs) identify a process, mount or interface. Myr restores the fixed pane's focus on return. Monitor saves the originating float with its visit. |
| Configuration | Typed app and widget settings validate before application. Reload changes presentation while preserving the model and table state. Invalid files keep the previous configuration. |
| Terminal lifecycle | The terminal runner handles raw mode, mouse capture, shutdown, and editor integration. |

## Composition now shared

### Input and focus

Monitor implements [`ConfiguredApplication`](../src/main.rs).
`PaneControls::refresh` combines the active widget and host bindings,
including those for Myr's pickers. [Monitor's actions](../src/actions.rs)
use `ActionCatalog::hint_key` to find the effective shortcut. Monitor caches
the hint until the input context or theme changes.

| Earlier app code | Shared Myr interface |
| --- | --- |
| Manual dispatch between framework panes and content | `PaneControls` selects utilities and framework pickers. `PaneWidgets` borrows the active metric or log widget. |
| Decoding keys and merging active bindings in the event loop | `InputDispatcher` applies the same binding precedence to dispatch and discovery. `PaneHost` handles navigation. |
| Repeating host and widget mode precedence rules | `context_for` and `active_for` follow the dispatch rule. `WidgetRef` borrows the selected widget and maps its messages without repeating matches for context, bindings and events. |
| Removing unsupported actions from the full default keymap | `Keymap::defaults` selects common controls and pane navigation. Widgets supply their own interactions. |

### Commands and help

The monitor previously needed a dummy route and an empty screen catalog.
`CommandDialog::from_commands` creates a command-only widget.
Routed apps can still supply destination completion.

| Earlier app code | Shared Myr interface |
| --- | --- |
| Defining shortcuts, commands and help separately | `ActionCatalog` combines app actions with active widget bindings. Config editing keeps its pane, screen and application scopes. |
| Hard-coded command overlay and duplicate pane keys | `UtilityPanes::specs` registers Help and Commands for placement in `.myr`. `ActionCatalog::add_panes` uses the configured titles in Help. |
| Rebuilding help and commands from active shortcuts | `ActiveInput::actions` adds app metadata and preserves resolved shortcuts and command-only actions. |
| Tracking help and command origins and clearing accepted drafts | `UtilityPanes` retains the source context and restores focus for fixed and floating panes. It clears accepted command input and keeps the draft on cancellation. |

### Panes and settings

Display and table schemas decode settings into the types the metric widgets
expect. `ResolvedSettings::configure` applies presentation changes to retained
views. The monitor no longer needs to downcast settings while drawing or
configure tables separately.

| Earlier app code | Shared Myr interface |
| --- | --- |
| Chooser overlay, input adapters, placement and focus on acceptance | `ConfigSession` owns the pane chooser. `ConfiguredApplication::draw_widgets` draws it and `PaneControls` routes its input. |
| Separate drawing code for metrics and logs | `PaneWidgets::select` supplies the widget for input and drawing. `decorate` adds the log filter when enabled. |
| Hard-coded error overlay and special handling for quit | `LogPane` provides scrolling, filtering and standard fixed or floating placement. The app supplies a bounded session log. |
| Startup loading, polling the watcher and editor, and tracking pending changes | `ConfigRuntime::watched` loads and watches the override. The runner checks the active widgets before publishing the new interval. |

The monitor retains `TableWidget<String>` for processes, disks and network. Myr owns filter
controls, input placement, sort choices, keyboard/mouse interaction and contextual
bindings. The app supplies columns and searchable items. `replace_items` retains
query, sort, cursor and scroll state as samples arrive.

The app exposes `filtering` and `sorting` as table-widget settings:

```myr
pane network { filtering: true, sorting: false }
```

Disabling either capability removes its controls and actions from help and commands.
Columns remain app-defined.

Commands can be moved into the grid without another event loop:

```myr
screen monitor { floating: ['help'] } [
  cpu     memory
  network commands
]
```

Escape preserves an unfinished command. Running a command clears its input and
returns to the originating pane before applying a pane-scoped action. Reconfiguration
changes placement and appearance without replacing the retained command widget.

## Remaining app responsibilities

- Collect metrics, calculate rates and retain time series.
- Project domain records into tables and draw CPU/memory charts.
- Choose the retained widget for the focused pane and interpret its messages.
- Handle pause, sampling changes and editor diagnostics.
- Keep the full location of a configuration error in the log.

Myr defers valid updates while editing. Monitor's `prepare_config` reads
sampling settings and returns a closure. Myr runs it after publication,
so a rejected layout leaves the sampling interval alone.

Myr handles quit, pane focus and restoring the original pane after a command.
Monitor's `on_action` handles navigation, pause and configuration reload.
Its `message` method turns an activated row ID into a detail route.

## Smaller interface observations

### Key validation needs both pane and widget kind

A CPU-only `j` binding initially conflicted with the standard row binding. Adding the `Display` kind made its scope unambiguous. The validator has no pane catalog from which to infer that relationship.

The error was useful, but the required combination was not obvious from a pane-scoped binding alone.

### Numeric settings defaults are verbose

Typed numeric settings work, but their Rust defaults use `Options::new(Value::Number("1000".into()))`. Boolean and string defaults already support `Into<Options>`. Equivalent numeric constructors would make the typed settings interface more consistent.

## Boundaries of this exercise

The monitor validates one-screen composition, custom drawing, tables, live updates, and configuration. It does not establish anything about large screen catalogs, editable domain models, or persisted sessions.

The app owns diagnostic collection/retention and sampling policy; Myr supplies the log view and background-work primitives. The app chooses which widget settings to expose; using a framework table does not expose its column schema automatically.

## Validation

- Rust tests cover rate calculations and counter resets, bounded history, numeric sorting, filter retention, configuration validation, hidden-pane retention, help, and command dispatch.
- The [demo image](monitor.png) uses fictional readings. Start with `--demo` to explore the same layout.

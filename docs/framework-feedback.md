# Building a system monitor with Myr

This is an independent consumer exercise: one screen with CPU, memory, disk, and network widgets. It uses Myr's public Git dependency without path patches. Cargo and Nix lock the same Myr revision.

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

## Composition now shared

| Earlier app wiring | Shared interface now used |
| --- | --- |
| Chooser overlay, input adapters, placement and accepted focus | `ConfigSession` owns the registered `panes` pane; the app uses its ordinary pane draw/input path. |
| Framework-picker bindings missing from contextual help | `ConfigSession::input(...).active(...)` composes the actual framework widget with the host dispatcher; `Application::action` receives unconsumed app intent. |
| Manual framework-or-app dispatch and impossible message conversion | `ConfiguredInput` selects the focused framework pane or lazily borrows an app widget for context, discovery and events. |
| Hard-coded error overlay and special quit handling | `LogPane` supplies scrolling, filtering and normal fixed/floating placement. The app supplies a bounded session log. |
| Dummy route and empty screen catalog for commands | `CommandDialog::from_commands` provides a command-only widget. Routed apps can still supply destination completion. |
| Separate shortcut, command and help definitions | `ActionCatalog` combines app actions with the active widget bindings. Config editing retains its pane/screen/application scopes. |
| Hard-coded command overlay and duplicated pane keys | Commands use `spec`/`draw` and `.myr` placement. `PaneSet` supplies keys and title mnemonics; help labels follow configured titles. |
| Key decoding and active-binding merging in the event loop | `InputDispatcher` applies the same binding precedence for dispatch and discovery, using `PaneHost` for navigation. |
| Rebuilding help/commands from effective shortcuts | `ActiveInput::actions` attaches app metadata while preserving resolved shortcuts and command-only actions. |
| Repeating host/widget mode precedence | `context_for` and `active_for` share the dispatch rule. `WidgetRef` borrows the selected widget and maps its messages without repeating context, binding and event matches. |
| Downcasting settings during rendering and configuring tables separately | Display/table schemas decode to the metric widget's settings contract; `ResolvedSettings::configure` applies presentation changes to retained views. |
| Tracking help/command origins and resetting accepted drafts | `UtilityPanes` retains the source context, restores fixed/floating focus and clears accepted command input. Cancellation keeps the draft. |
| Startup loading, watcher/editor polling and pending configuration | `ConfigRuntime` stages complete candidates; the app chooses when to validate and publish them. |
| Filtering the complete default keymap with a list of unsupported actions | `Keymap::defaults` selects common controls and pane navigation; widgets contribute their own interaction. |

The monitor retains `TableWidget<String>` for disks and network. Myr owns filter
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
- Handle pause, quit, domain editor requests and configuration publication.
- Decide when focus changes should accept a filter and when config reload is safe.

`InputDispatcher` returns unhandled actions and mouse focus requests. This leaves
app effects and widget storage explicit while sharing key sequences, counts, text
acceptance and widget-before-pane cancellation.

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
- PTY checks exercise the compiled binary with synthetic metrics, followed by a brief live sampling check on Apple Silicon macOS.
- The screenshot is rendered from terminal cells produced by the binary. Live machine details are not saved in it.
- Myr composition and routing have focused framework coverage; this app validates them through a Git dependency. Other operating systems have not been tested.

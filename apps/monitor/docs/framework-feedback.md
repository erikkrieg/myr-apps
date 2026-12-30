# How Monitor uses Myr

[Monitor](../README.md) keeps one model across its dashboard, process list
and detail screens. To follow a reading through the app, run the
[demo](../README.md#inspect-a-reading) and open a process from **memory**.

## From a sample to the screen

1. [`Sampler`](../src/metrics.rs) collects live or fictional readings on a
   worker thread. It replaces the pending result in a single slot, then calls
   `WakeHandle::wake`. A slow screen can skip intermediate samples.
2. [`App::on_tick`](../src/main.rs) takes the pending result. `receive`
   updates the device tables and history, refreshes the process list when
   needed and records sampling errors in the session log.
3. [`Widgets::select`](../src/content.rs) borrows the model and retained
   views for the active route. Myr uses the same selection for drawing,
   input and Help. The [history graph](../src/views/history.rs) pairs a text
   chart with a Kitty image. Both use the same samples and scale.

## Keep selection as readings change

[Device tables](../src/views.rs) and the [process list](../src/views/processes.rs)
use `TableModel` for rows and search entries. Each `TableWidget` keeps its own
filter, sort, marks and cursor.

- When only readings change, `refresh` reuses the search index.
- When identifiers or searchable labels change, Monitor builds a new
  `TableModel`. The widget adopts its index with `replace_model`.

A process key includes its start time, so a reused PID identifies a new
process. If the current process exits, the cursor stays at its former rank
when possible.

## Open a detail and return

[Routes](../src/routes.rs) identify a process, mount or interface. The
router's visit state is `()` because [`App`](../src/main.rs) keeps the
tables and model across visits. `AppSession::navigate` checks the destination
widgets before changing screens. `PaneNavigation::Restore` returns focus to
the originating pane, even if a resize moved it between the grid and a float.

## Change settings while sampling

[Pane settings](../src/config.rs) expose filtering and sorting independently.
Try `pane network { filtering: true, sorting: false }` in a
[temporary configuration](../README.md#try-a-layout). The network filter
still works and the sort action disappears from Help.

`prepare_config` stages the new sampling interval. Myr runs the returned
closure only after accepting the configuration. On failure the old interval
stays in effect and `:logs` shows the diagnostic.

## Notes for widget authors

- The [CPU scroll keys](../src/views.rs) specify both the pane and
  `Kind::Display`. A pane ID alone does not tell the keymap validator which
  widget kind will handle `j`.
- The [sampling defaults](../src/config.rs) construct numeric `Options` from
  `Value::Number`. Boolean settings such as `showHistory` use `.into()`.

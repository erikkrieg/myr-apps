# Try different layouts

[Sample apps](../README.md) / Configuration examples

Copy an example to a temporary file, then run its app with synthetic data. Theme
choices and scoped edits update that copy; your usual user configuration stays separate.

## File browser

[files.myr](files.myr) uses Catppuccin Latte, puts bookmarks beside the directory
list, and disables line wrapping in the preview. The narrow bookmarks pane keeps
filtering but disables sorting; the files table still supports both.

```sh
sample_config=$(mktemp -d)
cp examples/files.myr "$sample_config/ui.myr"
cargo run --locked -p myr-files -- --demo --no-config --config "$sample_config/ui.myr"
```

Try `b` for bookmarks, `v` for preview, and `?` for the current pane's controls.
Narrow the terminal and open `:panes` to reach the omitted views.

## System monitor

[monitor.myr](monitor.myr) uses Catppuccin Mocha, keeps two minutes of history,
and places the logs pane beside disk and network tables.

```sh
sample_config=$(mktemp -d)
cp examples/monitor.myr "$sample_config/ui.myr"
cargo run --locked -p myr-monitor -- --demo --config "$sample_config/ui.myr"
```

Open `:logs` to focus diagnostics. To see an error, edit the copied file and set
`intervalMs: 0`. The previous configuration stays active and the failure appears
in logs. Restore `1000` to resume valid configuration. `/config` filters the log.

## Edit while running

- `:theme` previews the whole app and saves the accepted theme to your copy.
- `:editPaneConfig` opens the focused pane's effective settings in `$EDITOR`.
- `:editScreenConfig` edits the active screen layout and settings.
- `:editConfig` edits application-wide configuration.

All layouts use equal cells, repeated names for rectangular spans, and
terminal-size conditions. The `floating` list declares optional panes outside the
grid. The app still owns its records and workers when a pane moves or is hidden.

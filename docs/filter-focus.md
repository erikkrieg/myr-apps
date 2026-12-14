# Keep a table filter open across pane changes

Typing after `/` previews matching rows. Moving focus leaves the draft open.
Return to the table and press `Enter` to keep the new query or `Esc` to restore
the opening query, cursor and marks. Monitor applies that choice to the latest
sample. Hidden marks still count when copying.

| Table | Leave during filtering | Return |
| --- | --- | --- |
| Files | Click Preview | Click Files, press `f` or choose Files in `:panes` |
| Todo | Click Details | Click Tasks, press `t` or choose Tasks in `:panes` |
| Monitor | Click CPU, press `Tab` or use `Ctrl-P` to choose CPU | Click Network, press `Shift-Tab` or choose Network in `:panes` |

Files and Todo have no dedicated pane switch or chooser key in the filter.
Typing `:panes` there would edit the query. Todo starts in screen navigation,
so press `Enter` to enter Tasks before filtering.

## Run the opt-in terminal check

From the workspace root, use the [prebuilt apps](testing.md) in the development shell.

```sh
python3 -B tools/filter_focus_check.py --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
```

Append `--only files`, `--only todo` or `--only monitor` to isolate an app.
Each return route gets separate Escape and Enter sessions. The check filters
to `en`, marks `en0`, moves to `en1` and previews `ut` before leaving. Escape
restores `en1`. Enter keeps `utun0`. Both must copy just `en0` through OSC 52
inside the test terminal. Files and tasks are temporary. Monitor uses changing
demo samples.

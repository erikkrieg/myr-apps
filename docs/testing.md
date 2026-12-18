# Test the sample apps in a terminal

[Sample apps](../README.md) · [Focused checks](#repeat-a-focused-check) ·
[Image review](#review-images-separately)

Work from the root of a clean checkout in the
[development shell](../README.md#development). The drivers use pyte to check
visible cells and terminal restoration without a desktop, a font or a
screenshot. Pillow also decodes Paint's test exports and the optional board graphics.

## Run the synthetic gate

Run `git status --porcelain --untracked-files=all` before and after the checks,
including after a failure. Expect no output. If you already built the
workspace, run just the Python command. Leave Python assertions enabled.

```sh
cargo build --locked --workspace &&
  python3 -B tools/check_terminal.py
```

The [test runner](../tools/check_terminal.py) starts with the session tests,
then runs all nine drivers against the same build. The tests cover startup
failure, timeouts, child cleanup, output limits and terminal restoration.
Navigation checks switch keyboard profiles in Monitor, Files, myrsweeper
and Paint. The myread and Todo drivers include their own navigation checks.
Use the [filter and focus check](filter-focus.md) for a change to filter editing,
pane navigation or the selection retained across a switch.

The terminal job builds [myrsweeper](../apps/sweeper/README.md#checks)
twice more. The `kitty` driver checks tile reuse, cleanup, text fallback,
session preferences and live reload. The `voxel` driver checks animation,
zoom, pointer mapping, blocked output and board visibility when starting a
new game. Both decode graphics commands and text from a PTY. Their optional
captures reconstruct the placements without needing a graphical terminal.

Each driver prints the resolved executable paths and SHA-256 digests. Each
child gets a disposable home and working directory. Sessions fail after
120 seconds or 16 MiB of output. A failed synthetic session prints the
last screen on stderr. On Ctrl+C or SIGTERM, the runner gives the driver
up to eight seconds to reap its process group and remove the temporary
home. Use `-B` to keep Python bytecode out of the checkout.

## Repeat a focused check

The session and command-line tests run without any app binaries.

```sh
python3 -B -m unittest discover -s tools -p 'test_terminal*.py'
```

To check the [Monitor walkthrough](../README.md#monitor), run the Monitor
driver against the same build. It checks the `en1` filter, sort picker and
floating network pane, then restores the wide layout and checks the filter.

```sh
python3 -B tools/terminal_check.py \
  --binary-dir "${CARGO_TARGET_DIR:-target}/debug"
```

To check just Todo navigation and row selection, select both cases.

```sh
python3 -B tools/todo_terminal_check.py \
  --binary-dir "${CARGO_TARGET_DIR:-target}/debug" \
  --only navigation --only selection
```

## Review images separately

Give each driver a new or empty directory outside the checkout. For example,
capture the fictional Monitor and Paint screens for visual review.

```sh
bin="${CARGO_TARGET_DIR:-target}/debug"
images=$(mktemp -d) &&
  python3 -B tools/terminal_check.py --binary-dir "$bin" \
    --capture "$images/monitor" &&
  python3 -B tools/paint_terminal_check.py --binary-dir "$bin" \
    --capture "$images/paint"
```

Review the PNGs in `$images` at normal size. Check the focus indicator,
labels and pane borders. The Pillow fallback can have different glyph
coverage and weights from Menlo. Before copying a selected image to
`docs/assets`, check it for machine-specific paths. Describe the visible
state in the alt text and explain the interaction in the caption.
Keep logs and temporary output outside the repository.

Monitor's separate `--live` check samples the local machine. Run it only
in private when investigating sampler behavior. It cannot be combined
with `--capture` and suppresses screen dumps.

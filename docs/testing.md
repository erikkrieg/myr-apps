# Test the sample apps in a terminal

Run these checks from a clean checkout in the pinned development shell. Use
the workspace binaries from one build. The drivers use pyte to check visible
cells and terminal restoration without a desktop, a font or a screenshot.
Pillow also decodes Paint's test exports.

## Run the synthetic gate

Build once with `cargo build --locked --workspace` if needed. Run
`python3 -B tools/check_terminal.py` or use the individual commands below. Leave Python
assertions enabled. The first command below checks for tracked changes and
unexpected untracked files. Repeat it after the run, including after a failure.

```sh
test -z "$(git status --porcelain --untracked-files=all)" || exit 1
bin="${CARGO_TARGET_DIR:-target}/debug"
python3 -B -m unittest discover -s tools -p 'test_terminal*.py' || exit 1
for driver in files_terminal_check terminal_check framework_panes_check \
              sweeper_terminal_check paint_terminal_check todo_terminal_check \
              read_terminal_check navigation_terminal_check; do
  python3 -B "tools/$driver.py" --binary-dir "$bin" || exit 1
done
test -z "$(git status --porcelain --untracked-files=all)"
```

The session tests cover startup failure, timeouts, child cleanup, output
limits and terminal restoration. Navigation checks switch keyboard profiles
in Monitor, Files, Sweeper and Paint. Reader and Todo include their own
navigation checks. To repeat just Todo navigation and row selection, run

```sh
python3 -B tools/todo_terminal_check.py --binary-dir "$bin" --only navigation --only selection
```

Each driver prints the resolved executable paths and SHA-256 digests. Each
child gets a disposable home and working directory. Sessions fail after
120 seconds or 16 MiB of output. A failed synthetic session prints the
last screen on stderr. Use `-B` to keep Python bytecode out of the checkout.

## Review images separately

Give each driver a new or empty directory outside the checkout. For example,
capture the fictional Monitor and Paint screens for visual review.

```sh
images=$(mktemp -d)
python3 -B tools/terminal_check.py --binary-dir "$bin" --capture "$images/monitor"
python3 -B tools/paint_terminal_check.py --binary-dir "$bin" --capture "$images/paint"
```

Review the PNGs at normal size before intentionally copying selected
images to `docs/assets`. The bundled Pillow fallback can have different
glyph coverage and weights from Menlo. Keep logs and temporary output
outside the repository.

Monitor's separate `--live` check samples the local machine. Run it only
in private when investigating sampler behavior. It cannot be combined
with `--capture` and suppresses screen dumps.

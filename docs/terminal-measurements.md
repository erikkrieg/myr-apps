# Measure startup and keyboard response

Use [the opt-in driver](../tools/measure_terminal.py) to compare prebuilt Todo
and Reader binaries in 120×38 PTYs. Keep the [terminal checks](testing.md)
as the behavioral gate. Ordinary tests have no latency budget.

## Reproduce a run

Work from the app repository root in the existing pinned shell with pyte.
Reuse one trusted build throughout. If you need a native release build,
time `cargo build --locked --release -j 2 -p myr-todo -p myread` separately.
Record the revision, compiler flags, and whether compilation was incremental
alongside the run. The driver never builds, installs packages or invokes Rust.

```sh
python3 -B -m unittest discover -s tools -p 'test_measure_terminal.py'
out=$(mktemp -d)
python3 -B tools/measure_terminal.py \
  --binary-dir "${CARGO_TARGET_DIR:-target}/release" --profile release \
  --toolchain "$(rustc -V)" --target "$(rustc -vV | sed -n 's/^host: //p')" \
  --runs 5 --steps 32 > "$out/terminal.json"
python3 -B -c 'import json, sys
for app, data in json.load(open(sys.argv[1]))["apps"].items():
    for action, metrics in data["summary"].items():
        print(app, action, metrics["paint_ms"])' "$out/terminal.json"
```

Those build labels assume the current compiler and its native target. Supply
the actual toolchain, target, binary directory and profile for other builds.
Use `--app myread` or `--app myr-todo` for a single workload. A quick wiring
check can use `--runs 1 --steps 2`. The limits are 1–10 runs per app and 2–100
steps. Keep assertions enabled and generated reports outside the checkout.

## What a run does

Each run starts a fresh process with `--no-config`. The driver owns the
temporary input directory. The shared [Session](../tools/terminal_check.py)
owns the PTY, isolated home and working directory, process group, restoration
check and cleanup. Only one session runs at a time. The driver accepts no
document, task file, user configuration or live data. It emits no screen or
PTY transcript. The 120-second session, 16 MiB output and 10-second marker
limits bound stalled or broken workflows. A missing transition fails the run.

- **Todo** opens the [three-task fixture](../tools/todo_terminal_check.py)
  and waits for the first record's notes. The table starts focused. Space
  marks the first task. Each step moves down and back with `j` and `k`,
  checking the changed details and the surviving mark. Space clears it.
- **Reader** opens the first of `steps + 1` generated, one-page Markdown
  documents. Each document starts with its first link focused. Enter follows
  that link. Ctrl-o then walks all the way back. Every return checks the exact
  document body, pane mode and selected link destination.

## Interpret the JSON

Each app has a binary SHA-256, ordered `runs` with fixture digests, `events`
and `samples`, and a per-action `summary`. Times use a monotonic clock.

| Observation | Boundary |
| --- | --- |
| `startup` | From immediately before session construction through first fixture content and screen mode. Includes PTY, home, emulator and process setup. Cold means a new process. Files are freshly written and OS caches may be warm. |
| Key events | From just before one key write through the expected changed cells in pyte. An already visible target is rejected. |
| `first_output_ms` | Time to the first PTY read. Control bytes or a previous paint's trailing output can arrive first. |
| `paint_ms` | Time through the read that satisfies the screen check, including decode and matching. This measures visible terminal state, excluding physical display refresh. |
| `decode_check_ms` | Wall time spent feeding and checking chunks within that event. Observer work can overlap the child. Subtracting it cannot recover app-only time. |
| `samples` | At start, midpoint and end of traversal, plus Reader's return checkpoints. Includes key count, verified state, child RSS in KiB and separate sampling time. |

RSS uses `ps` for the session child PID only on macOS and Linux. Unavailable
readings are `null`. Sampling occurs between keys and can affect scheduling.
Marks and restored links are observable state. RSS includes allocator and
shared pages and cannot establish allocation counts, peak memory or leaks.

Compare repeated runs on the same idle host, terminal dimensions, fixture
hashes, steps, profile, target and observer versions. Inspect ordered events
for first-use and history-depth effects. Summaries pool like actions across
runs and give count, minimum, median, nearest-rank p95 and maximum. With five
starts the p95 is the maximum. Keep compilation, watcher reloads and idle
measurements separate. Establish target-specific budgets only after observing
normal variation on controlled hosts.

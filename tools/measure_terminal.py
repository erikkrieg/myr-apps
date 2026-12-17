"""Measure synthetic interactions in prebuilt sample apps. Emit one JSON report."""
import argparse
import hashlib
from importlib import metadata
import json
import math
import os
from pathlib import Path
import platform
import select
import statistics
import subprocess
import tempfile
import time

APPS = ("myr-todo", "myread")
WIDTH, HEIGHT = 120, 38
PANE = "PANE · NORMAL"


def distribution(values):
    ordered = sorted(values)
    return dict(count=len(ordered), min=ordered[0], median=statistics.median(ordered),
                p95=ordered[math.ceil(len(ordered) * 0.95) - 1], max=ordered[-1])


def parse_rss_kib(output):
    field = output.strip()
    return int(field) if field.isascii() and field.isdecimal() else None


def child_rss_kib(pid):
    if platform.system() not in ("Darwin", "Linux"):
        return None
    try:
        output = subprocess.check_output(
            ["ps", "-p", str(pid), "-o", "rss="], stderr=subprocess.DEVNULL,
            env=dict(PATH=os.defpath, LC_ALL="C"), text=True, timeout=1,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    return parse_rss_kib(output)


def visible(text, markers):
    return all(marker in text for marker in markers)


def observe(ui, action, markers, started, timeout=10):
    # Session.read normally waits the full settling interval, even after a paint.
    deadline = min(ui.deadline, started / 1e9 + timeout)
    initial_bytes = ui.received
    first_output = None
    observer = 0
    while (remaining := deadline - time.monotonic()) > 0:
        if ui.process.poll() is not None:
            raise RuntimeError(f"App exited during {action}")
        if not select.select([ui.master], [], [], min(remaining, 0.1))[0]:
            continue
        data = os.read(ui.master, 131072)
        received = time.monotonic_ns()
        if not data:
            raise EOFError(f"PTY closed during {action}")
        if first_output is None:
            first_output = received
        ui.received += len(data)
        if ui.received > ui.output_limit:
            raise RuntimeError("Session output limit exceeded")
        ui.stream.feed(ui.decoder.decode(data))
        matched = visible(ui.text(), markers)
        checked = time.monotonic_ns()
        observer += checked - received
        if matched:
            return dict(action=action, first_output_ms=(first_output - started) / 1e6,
                        paint_ms=(checked - started) / 1e6, decode_check_ms=observer / 1e6,
                        bytes=ui.received - initial_bytes)
    raise TimeoutError(f"No visible {markers!r} during {action}")


def start_session(binary, args, content):
    from terminal_check import MAX_OUTPUT, Session

    class MeasuredSession(Session):
        output_limit = MAX_OUTPUT

        def wait_for(self, text, timeout=10):
            # Session waits for NORMAL inside construction. Capture that same first frame.
            self.startup = observe(self, "startup", (text, PANE, content), started, timeout)

    started = time.monotonic_ns()
    return MeasuredSession(binary=binary, width=WIDTH, height=HEIGHT, args=args, private=True)


class Trial:
    def __init__(self, ui):
        self.ui = ui
        self.events = [ui.startup]
        self.samples = []

    def key(self, action, key, *markers):
        if visible(self.ui.text(), markers):
            raise RuntimeError(f"Target already visible before {action}")
        started = time.monotonic_ns()
        self.ui._write(key)
        self.events.append(observe(self.ui, action, markers, started))

    def sample(self, **state):
        if self.ui.process.poll() is not None:
            raise RuntimeError("App exited before checkpoint")
        started = time.monotonic_ns()
        rss = child_rss_kib(self.ui.process.pid)
        self.samples.append(dict(after_keys=len(self.events) - 1, state=state, rss_kib=rss,
                                 sample_ms=(time.monotonic_ns() - started) / 1e6))


def todo(trial, steps):
    trial.key("mark", " ", "1 marked", "First record")
    trial.sample(marked=1, round_trips=0)
    for i in range(1, steps + 1):
        trial.key("next_row", "j", "Second record", "1 marked")
        trial.key("previous_row", "k", "First record", "1 marked")
        if i in (steps // 2, steps):
            trial.sample(marked=1, round_trips=i)
    trial.key("unmark", " ", "0 marked", "First record")


def reader(trial, steps):
    trial.sample(document=0, links_followed=0)
    for i in range(1, steps + 1):
        link = f"page 1 / 1 · [1/1] {i:03}.md"
        if link not in trial.ui.text():
            raise RuntimeError(f"Missing active link before opening document {i}")
        trial.key("follow_link", "\r", PANE, f"Field note {i:03}")
        if i in (steps // 2, steps):
            trial.sample(document=i, links_followed=i)
    for i in reversed(range(steps)):
        trial.key("back", "\x0f", PANE, f"Field note {i:03}", f"page 1 / 1 · [1/1] {i + 1:03}.md")
        if i in (steps // 2, 0):
            trial.sample(document=i, links_followed=steps, restored=steps - i)


def prepare(app, folder, steps):
    if app == "myr-todo":
        from todo_terminal_check import fixture
        path = folder / "tasks.json"
        path.write_text(json.dumps(fixture()), encoding="utf-8")
        return ("--data", str(path), "--no-config"), "First record", todo

    for i in range(steps + 1):
        link = f"[Next]({i + 1:03}.md)" if i < steps else "End"
        (folder / f"{i:03}.md").write_text(
            f"# Trail {i:03}\n\nField note {i:03}\n\n{link}\n", encoding="utf-8")
    return (str(folder / "000.md"), "--no-config"), "Field note 000", reader


def run_once(app, binary, steps):
    with tempfile.TemporaryDirectory(prefix="myr-measure-") as folder:
        root = Path(folder)
        args, content, workload = prepare(app, root, steps)
        fixture = hashlib.sha256()
        for path in sorted(root.iterdir()):
            fixture.update(path.name.encode() + b"\0" + path.read_bytes() + b"\0")
        ui = start_session(binary, args, content)
        try:
            trial = Trial(ui)
            workload(trial, steps)
            return dict(fixture_sha256=fixture.hexdigest(), events=trial.events, samples=trial.samples)
        finally:
            ui.close()


def summarize(runs):
    actions = {}
    for run in runs:
        for event in run["events"]:
            actions.setdefault(event["action"], []).append(event)
    return {
        action: {field: distribution(event[field] for event in events)
                 for field in ("first_output_ms", "paint_ms", "decode_check_ms")}
        for action, events in actions.items()
    }


def sha256(binary):
    digest = hashlib.sha256()
    with binary.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", required=True, type=Path)
    parser.add_argument("--profile", required=True, help="Build profile of the supplied binaries")
    parser.add_argument("--toolchain", required=True, help="Rust compiler version used to build")
    parser.add_argument("--target", required=True, help="Rust build target triple")
    parser.add_argument("--app", choices=APPS, help="Default: both, serially")
    parser.add_argument("--runs", type=int, default=5, help="Fresh processes per app (1–10)")
    parser.add_argument("--steps", type=int, default=32, help="Row round trips or reader links (2–100)")
    args = parser.parse_args(argv)
    if not __debug__:
        parser.error("Enable Python assertions for terminal restoration checks")
    if not 1 <= args.runs <= 10 or not 2 <= args.steps <= 100:
        parser.error("Expected 1–10 runs and 2–100 steps")
    binaries = {}
    apps = (args.app,) if args.app else APPS
    for app in apps:
        binary = (args.binary_dir / app).resolve()
        if not binary.is_file() or not os.access(binary, os.X_OK):
            parser.error(f"Missing prebuilt executable for {app}")
        binaries[app] = binary

    results = {}
    for app, binary in binaries.items():
        runs = [run_once(app, binary, args.steps) for _ in range(args.runs)]
        results[app] = dict(sha256=sha256(binary), summary=summarize(runs), runs=runs)
    try:
        pyte_version = metadata.version("pyte")
    except metadata.PackageNotFoundError:
        pyte_version = None
    report = dict(schema=1, host=platform.system(), machine=platform.machine(),
                  python=platform.python_version(), pyte=pyte_version, width=WIDTH, height=HEIGHT,
                  profile=args.profile, toolchain=args.toolchain, target=args.target,
                  runs_per_app=args.runs, steps=args.steps, apps=results)
    print(json.dumps(report, allow_nan=False))


if __name__ == "__main__":
    main()

"""Opt-in PTY check for table filter drafts across pane changes."""
import argparse
from contextlib import closing
import json
from pathlib import Path
import re
import tempfile
import time

from files_terminal_check import clipboard_reader
from terminal_check import Session
from todo_terminal_check import fixture


ROWS = ("en0", "en1", "utun0")
PANES = {"files": "files", "todo": "tasks", "monitor": "network"}


class CheckFailed(Exception):
    pass


def inputs(app, root):
    if app == "monitor":
        return ("--demo", "--no-config")
    if app == "files":
        for name in ROWS:
            (root / name).write_text(f"Row {name}\n")
        return (str(root), "--no-config")
    data = root / "tasks.json"
    document = fixture()
    for task, name in zip(document["tasks"], ROWS, strict=True):
        task.update(title=name, notes=f"Row {name}")
    data.write_text(json.dumps(document))
    return ("--data", str(data), "--no-config")


def expect(ui, description, matches):
    deadline = time.monotonic() + 4
    while not matches():
        if ui.process.poll() is not None:
            raise CheckFailed(f"app exited while waiting for {description}")
        if time.monotonic() >= deadline:
            raise CheckFailed(f"timed out waiting for {description}")
        ui.read(0.05)


def mode(ui, app, name):
    label = "PANE · " + name if app == "todo" else name
    return ui.screen.display[-1].lstrip().startswith(label + " ")


def table(ui, app, phase, expected_mode, query, row):
    cursor = f"{row}  ↓" if app == "monitor" else f"Row {row}"
    expect(ui, f"{phase} {expected_mode} mode", lambda: mode(ui, app, expected_mode))
    expect(ui, f"{phase} query {query}", lambda: re.search(rf"Filter: {query}\b", ui.text()))
    expect(ui, f"{phase} cursor on {row}", lambda: cursor in ui.text())
    # Keep file paths and the selected row's preview out of the row check.
    columns = slice(70, None) if app == "monitor" else slice(0, 55)
    content = "\n".join(line[columns] for line in ui.screen.display[2:-1])
    visible = [name for name in ROWS if name in content]
    expected = ["en0", "en1"] if query == "en" else ["utun0"]
    if visible != expected:
        raise CheckFailed(f"{phase} filter {query} showed {visible}, expected {expected}")


def check_mark(yank, keys):
    try:
        names = yank(keys)
    except AssertionError:
        raise CheckFailed(f"{keys.strip()} should emit one OSC 52 write") from None
    if names != ["en0"]:
        raise CheckFailed(f"{keys.strip()} should copy only en0")


def click(ui, x, y):
    ui.send(f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m")


def choose(ui, keys, pane):
    ui.send(keys)
    expect(ui, f"pane chooser for {pane}", lambda: "In layout" in ui.text())
    ui.send("/\x05\x15" + pane + "\r\r")


def change_focus(ui, app, route):
    if app != "monitor":
        # Files and Todo have no pane shortcut in the table's text input.
        click(ui, 115, 8)
    elif route == "keyboard":
        ui.send("\t")
    elif route == "chooser":
        choose(ui, "\x10", "cpu")
    else:
        click(ui, 6, 6)
    expect(ui, "normal mode away from the table", lambda: mode(ui, app, "NORMAL"))

    if app == "monitor":
        expect(ui, "CPU focus", lambda: "Scroll cores down" in ui.screen.display[-1])
        cpu = re.compile(r"\d+\.\d+% total · 12 logical cores")
        reading = cpu.search(ui.text())
        if not reading:
            raise CheckFailed("missing synthetic CPU reading")
        expect(ui, "another demo sample",
               lambda: any(s != reading[0] for s in cpu.findall(ui.text())))

    if route == "chooser":
        choose(ui, ":panes\r", PANES[app])
    elif route == "keyboard":
        ui.send({"files": "f", "todo": "t", "monitor": "\x1b[Z"}[app])
    elif app == "monitor":
        click(ui, 76, 24)
    else:
        click(ui, 8, 18)


def exercise(ui, app, route, accept):
    expect(ui, "all three rows", lambda: all(name in ui.text() for name in ROWS))
    if app == "todo":
        expect(ui, "Todo screen navigation", lambda: "SCREEN · NORMAL" in ui.screen.display[-1])
        ui.send("\r")
    elif app == "monitor":
        ui.send("n")
    yank = clipboard_reader(ui)
    ui.send("/en\rgg j")
    table(ui, app, "opening", "NORMAL", "en", "en1")
    check_mark(yank, "y")
    ui.send("/\x05\x15ut")
    table(ui, app, "draft", "FILTER", "ut", "utun0")
    change_focus(ui, app, route)
    table(ui, app, "returned", "FILTER", "ut", "utun0")
    ui.send("\r" if accept else "\x1b")
    if accept:
        table(ui, app, "accepted", "NORMAL", "ut", "utun0")
    else:
        table(ui, app, "cancelled", "NORMAL", "en", "en1")
    check_mark(yank, ":yank\r")


def check(binary, app, route, accept):
    with tempfile.TemporaryDirectory(prefix="myr-filter-") as folder:
        options = inputs(app, Path(folder))
        with closing(Session(binary=binary, width=140, height=42, args=options, private=True)) as ui:
            exercise(ui, app, route, accept)


def run():
    # The normal capture driver logs resolved paths. Keep these diagnostics path-free.
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", required=True, type=Path)
    parser.add_argument("--only", choices=PANES, action="append")
    args = parser.parse_args()
    for app in args.only or PANES:
        binary = args.binary_dir / f"myr-{app}"
        for route in ("mouse", "keyboard", "chooser"):
            for accept in (False, True):
                case = f"{app} / {route} return / {'Enter' if accept else 'Esc'}"
                try:
                    check(binary, app, route, accept)
                except CheckFailed as error:
                    raise SystemExit(f"FAIL: {case} — {error}") from None
                except Exception as error:
                    raise SystemExit(f"FAIL: {case} — {type(error).__name__}") from None
                print(f"PASS: {case}", flush=True)


if __name__ == "__main__":
    run()

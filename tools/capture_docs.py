"""Check the documentation views in real PTYs. Render only with --capture."""
from contextlib import closing
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from terminal_check import Session, capture
from terminal_gate import arguments
from todo_terminal_check import fixture

DEMO = ("--demo", "--no-config")


def frame(ui, output, name, *labels, footer):
    text = ui.text()
    for label in labels:
        assert label in text, f"{name}: missing {label!r}"
    assert footer in ui.screen.display[-1], f"{name}: missing footer {footer!r}"
    assert Path(ui.home.name).name not in text, f"{name}: temporary home visible"
    if name in ("files", "paint-open"):
        assert not any(word.startswith("/") and word != "/" for word in text.split()), (
            f"{name}: absolute path visible"
        )
    if output is not None:
        capture(ui.screen, output / f"{name}.png")
        (output / f"{name}.txt").write_text(text, encoding="utf-8")


def monitor(binary, output):
    with closing(Session(binary=binary, width=140, height=42, args=DEMO)) as ui:
        # Pause at the first sampler update after the preloaded history.
        ui.wait_for("58.7% total · 12 logical cores")
        ui.send(" ")
        ui.wait_for("PAUSED")
        frame(ui, output, "monitor", "myr monitor · demo", "58.7% total", "32.0 GiB",
              "disks", "network", "Down", "Up", footer="Scroll cores down")


def files(binary, output):
    with TemporaryDirectory(prefix="myr-browser-") as root:
        # A wrapped offscreen path would change the scrollbar with the host's temp directory.
        config = Path(root) / "ui.myr"
        config.write_text("pane details { wrap: false }\n", encoding="utf-8")
        args = ("--demo", "--config", str(config))
        with closing(Session(binary=binary, width=120, height=30, args=args)) as ui:
            ui.wait_for("README.md")
            ui.send("/README\r/\x15\r")
            ui.wait_for("# Aster workspace")
            assert "Path      " not in ui.text() and "myr-files-demo-" not in ui.text()
            frame(ui, output, "files", "myr files · demo /", "README.md", "preview",
                  "details", "Read-only", "Filter with /", footer="5 entries · dotfiles hidden · ? help")


def paint(binary, output):
    with TemporaryDirectory(prefix="myr-sketches-") as root:
        folder = Path(root) / "Summer illustration workshop and sketch practice" / "Sketchbook"
        (folder / "Studies").mkdir(parents=True)
        args = (*DEMO, "--documents-dir", str(folder))
        with closing(Session(binary=binary, width=140, height=36, args=args)) as ui:
            ui.wait_for("1152 painted")
            frame(ui, output, "paint", "Pencil", "Eraser", "Coral", "Gold",
                  footer="Space paint · u undo · ? help")
            ui.send("n")
            ui.wait_for("hex or rgb")
            ui.send("i\x15#8b5cf6\r")
            ui.wait_for("rgb(139, 92, 246)")
            frame(ui, output, "paint-color", "saturation →", "hue", "#8b5cf6",
                  footer="i edit · s apply · Esc cancel")
            ui.send("s")
            ui.wait_for("Pencil · #8b5cf6")
            ui.send(":w\r")
            ui.wait_for("file path")
            ui.send("i\x15mountains.myrpaint\rs")
            ui.wait_for("myr paint · mountains.myrpaint")
            assert (folder / "mountains.myrpaint").is_file()
            ui.resize(120, 36)
            ui.wait_for_frame(
                "tools pane at the resized right edge",
                lambda text: any("┌ tools " in line and line.endswith("┐") for line in text.splitlines()),
            )
            ui.send("o")
            ui.wait_for("48 × 24 · 1152 painted")
            assert Path(root).name not in ui.text()
            frame(ui, output, "paint-open", "…/Sketchbook", "Studies/", "mountains.myrpaint",
                  "Backspace parent", footer="Enter open · Esc back · i path")
            ui.send("\x1b")


def read(binary, output):
    with closing(Session(binary=binary, width=110, height=32, args=DEMO)) as ui:
        ui.wait_for("myread / library")
        ui.send("\r/welcome\r\r")
        ui.wait_for("myread / A small library of journeys")
        ui.send("\r")
        ui.wait_for("field-guide.md")
        frame(ui, output, "read", "page 1 /", "field guide", "PANE · NORMAL",
              footer="Enter follow · Tab next")


def sweeper(binary, output):
    args = ("--seed", "42", "--no-config")
    with closing(Session(binary=binary, width=90, height=27, args=args)) as ui:
        ui.wait_for("Ready")
        ui.send("lllfjjlllf")
        ui.wait_for("2 / 10 flags")
        ui.send("kkhhhhhh ")
        ui.wait_for("Playing")
        frame(ui, output, "sweeper", "[·]", "000 seconds", "2 / 10 flags",
              "Board controls", "hjkl move", footer="n new · ? help")


def todo(binary, output):
    with TemporaryDirectory(prefix="myr-tasks-") as root:
        data = Path(root) / "tasks.json"
        sample = fixture()
        for task in sample["tasks"][:2]:
            task.update(status="done", project="")
        data.write_text(json.dumps(sample), encoding="utf-8")
        args = ("--data", str(data), "--no-config")
        with closing(Session(binary=binary, width=80, height=24, args=args)) as ui:
            ui.wait_for("Enter use pane")
            ui.send("\rVje")
            ui.wait_for("2 tasks selected")
            frame(ui, output, "todo", "Only changed fields apply", "done", "priority",
                  "Mixed values", "project", "[ save changes ]",
                  footer="i edit field · s save and close")
            ui.send("\x1b")


if __name__ == "__main__":
    cases = {"myr-monitor": monitor, "myr-files": files, "myr-paint": paint,
             "myread": read, "myrsweeper": sweeper, "myr-todo": todo}
    args = arguments(*cases, checks=cases)
    for name in args.only or cases:
        cases[name](args.binaries[name], args.capture)
        print(f"PASS: {name} documentation views")

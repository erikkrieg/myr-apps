"""Real-terminal reader workflows with synthetic documents and disposable config."""
from pathlib import Path
import re
import tempfile
from terminal_gate import arguments
from terminal_check import Session, capture, wait_background
from todo_terminal_check import wait_mode, command


def page(ui):
    match = re.search(r"page (\d+) / (\d+)", ui.text())
    assert match, ui.text()
    return tuple(map(int, match.groups()))


def run(binary, output):
    with tempfile.TemporaryDirectory(prefix="myread-check-") as folder:
        root = Path(folder)
        config = root / "ui.myr"
        ui = Session(binary=binary, width=110, height=32, args=("--demo", "--config", str(config)))
        try:
            ui.wait_for("myread / library")
            wait_mode(ui, "PANE · NORMAL")
            command(ui, "navigationKeys escapeEnter")
            wait_mode(ui, "SCREEN · NORMAL")
            if output:
                capture(ui.screen, output / "library.png")
            ui.send("\r/welcome\r\r")
            ui.wait_for("myread / A small library of journeys")
            wait_mode(ui, "SCREEN · NORMAL")
            assert page(ui)[0] == 1 and page(ui)[1] > 1
            if output:
                capture(ui.screen, output / "reader.png")
            ui.send("l")
            assert page(ui)[0] == 2, ui.text()
            ui.send("h\r")
            wait_mode(ui, "PANE · NORMAL")
            ui.send("j")
            ui.wait_for("#reading-notes")
            ui.send("k")
            ui.wait_for("field-guide.md")
            ui.send("l\r")
            ui.wait_for("myread / The observatory")
            wait_mode(ui, "SCREEN · NORMAL")
            ui.send("\x0f")
            ui.wait_for("myread / A small library of journeys")
            wait_mode(ui, "PANE · NORMAL")
            assert "observatory.md" in ui.text(), "Back lost selected link"
            assert page(ui)[0] == 1
            if output:
                capture(ui.screen, output / "links.png")
            ui.send("\x06")
            ui.wait_for("myread / The observatory")
            ui.send("\x0f")
            ui.wait_for("myread / A small library of journeys")
            wait_mode(ui, "PANE · NORMAL")
            ui.send("\x1b")
            wait_mode(ui, "SCREEN · NORMAL")
            ui.send("c")
            ui.wait_for("Reading notes")
            ui.send("/reading notes\r\r")
            ui.wait_for("myread / A small library of journeys")
            wait_mode(ui, "SCREEN · NORMAL")
            ui.wait_for("Reading notes")
            ui.resize(62, 19)
            ui.read(0.4)
            ui.wait_for("Reading notes")
            if output:
                capture(ui.screen, output / "narrow.png")
            ui.resize(110, 32)
            ui.read(0.3)
            ui.wait_for("Reading notes")
            command(ui, "theme")
            ui.wait_for("Palette")
            ui.send("/dracula\r\r")
            wait_background(ui, "282a36")
            ui.wait_for("Reading notes")
            assert "dracula" in config.read_text()
            if output:
                capture(ui.screen, output / "dracula.png")
            ui.send("?")
            ui.wait_for("Next page")
            ui.send("\x1b")
            command(ui, "navigationKeys hl")
            wait_mode(ui, "NORMAL")
            command(ui, "navigationKeys escapeEnter")
            wait_mode(ui, "SCREEN · NORMAL")
            ui.send("\x1b")
            ui.wait_for("myread / library")
            command(ui, "q!")
            ui.close()
        finally:
            ui.cleanup()
        first = root / "first.md"
        second = root / "second doc.md"
        original = "# First\n\n[Second](second%20doc.md#target) · [Missing](missing.md) · [Web](https://example.com)\n"
        first.write_text(original)
        second.write_text("# Second\n\nIntro.\n\n## Target\n\nA local heading target.\n\n[First](first.md)\n")
        ui = Session(binary=binary, width=90, height=25, args=(str(first), "--no-config"))
        try:
            ui.wait_for("myread / First")
            wait_mode(ui, "PANE · NORMAL")
            ui.send("\r")
            ui.wait_for("A local heading target.")
            ui.send("\x0f")
            ui.wait_for("myread / First")
            ui.send("l\r")
            ui.wait_for("Cannot open link")
            assert "myread / First" in ui.text()
            ui.send("l\r")
            ui.wait_for("local Markdown links only")
            assert "myread / First" in ui.text()
            ui.send("hhl")
            # A real mouse press follows the first link, without opening an external program.
            row = next(y for y, line in enumerate(ui.screen.display) if "Second" in line)
            col = ui.screen.display[row].index("Second")
            ui.send(f"\x1b[<0;{col + 1};{row + 1}M\x1b[<0;{col + 1};{row + 1}m")
            ui.wait_for("myread / Second")
            ui.close()
        finally:
            ui.cleanup()
        assert first.read_text() == original
    print("PASS: library/reader screens, page turns, links/anchors, retained history, resize, contents, themes, help, all three profiles, local files, errors, mouse and clean exit")


if __name__ == "__main__":
    args = arguments("myread")
    run(args.binaries["myread"], args.capture)

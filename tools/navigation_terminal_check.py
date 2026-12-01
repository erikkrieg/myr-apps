"""Check the shared navigation switch in the other sample apps, using disposable state."""
from pathlib import Path
import tempfile
from terminal_check import ROOT, Session
from todo_terminal_check import command, wait_mode


def run():
    with tempfile.TemporaryDirectory(prefix="myr-apps-navigation-") as folder:
        root = Path(folder)
        workspace = root / "workspace"
        workspace.mkdir()
        (workspace / "notes.txt").write_text("Synthetic preview\n")
        samples = {
            "myr-monitor": ("--demo",),
            "myr-files": (str(workspace), "--bookmarks", str(root / "bookmarks.json")),
            "myrsweeper": ("--seed", "42"),
            "myr-paint": ("--demo", "--documents-dir", str(root / "drawings")),
        }
        for name, arguments in samples.items():
            config = root / f"{name}.myr"
            ui = Session(width=120, height=38, binary=ROOT / "target/debug" / name,
                args=(*arguments, "--config", str(config)))
            try:
                wait_mode(ui, "NORMAL")
                command(ui, "navigationKeys escapeEnter")
                wait_mode(ui, "SCREEN · NORMAL")
                assert '"escapeEnter"' in config.read_text()
                ui.send("\r")
                wait_mode(ui, "PANE · NORMAL")
                ui.send("\x1b")
                wait_mode(ui, "SCREEN · NORMAL")
                command(ui, "navigationKeys hl")
                wait_mode(ui, "NORMAL")
                assert '"hl"' in config.read_text()
                command(ui, "q!")
                ui.process.wait(timeout=3)
                ui.close()
            finally:
                ui.cleanup()
            print(f"PASS: {name} default controls, screen commands, enter/leave, saved profile and clean exit")


if __name__ == "__main__":
    run()

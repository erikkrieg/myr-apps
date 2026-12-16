"""Exercise Monitor's synthetic device tables and responsive layouts in a PTY."""
import base64
from contextlib import closing
from pathlib import Path
import re
import tempfile
import time

from terminal_check import Session, capture
import terminal_gate as gate


EN1 = "en1\t78.1 KiB/s\t11.7 KiB/s"
TUNNEL = "utun0\t0 B/s\t0 B/s"
INTERVAL = "app { intervalMs: 500 }\n"
DOWN_ORDER = ["en0", "en1", "utun0"]


def click(ui, label):
    y, line = next((y, line) for y, line in enumerate(ui.screen.display) if label in line)
    x = line.index(label)
    ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")


def two_samples(ui, mode, order):
    # Only en0's rates change. Ignore its chart summary so a stale table fails.
    rates = set()
    deadline = time.monotonic() + 4
    while time.monotonic() < deadline:
        footer = ui.screen.display[-1]
        assert mode in footer and "LIVE" in footer, footer
        rows = re.findall(r"\b(en0|en1|utun0) +(\d+(?:\.\d+)? (?:Ki|Mi)?B/s)", ui.text())
        assert [name for name, _ in rows] == order, rows
        rates.add(dict(rows)["en0"])
        if len(rates) == 3:
            return
        ui.read(0.05)
    raise AssertionError(f"Expected two fresh en0 samples during {mode}, saw {rates}")


def check_yanks(ui, *rows):
    expected = ["\n".join(rows)] if rows else []
    chunks = []
    feed = ui.stream.feed

    def record(chunk):
        chunks.append(chunk)
        feed(chunk)

    ui.stream.feed = record
    try:
        for keys in ("y", ":yank\r"):
            chunks.clear()
            ui.send(keys)
            ui.read()
            stream = "".join(chunks)
            payloads = re.findall(r"\x1b\]52;c;([A-Za-z0-9+/=]*)(?:\x07|\x1b\\)", stream)
            copies = [base64.b64decode(value, validate=True).decode() for value in payloads]
            assert stream.count("\x1b]52;") == len(expected), (keys, copies)
            assert copies == expected, (keys, copies, expected)
    finally:
        ui.stream.feed = feed


def sampling(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-monitor-samples-") as folder:
        config = Path(folder) / "ui.myr"
        config.write_text(INTERVAL)
        with closing(Session(binary=binary, width=140, height=42,
                             args=("--demo", "--config", str(config)))) as ui:
            ui.wait_for("0.5s · 60s history")
            click(ui, "en1")
            ui.wait_for("en1  ↓")
            ui.send(" j/en0")
            ui.wait_for("1 marked (1 hidden)")
            click(ui, "12 logical cores")
            ui.wait_for("Scroll cores down")
            click(ui, "en0  ↓")
            ui.wait_for("FILTER")
            two_samples(ui, "FILTER", ["en0"])
            assert "Filter: en0" in ui.text() and "1 marked (1 hidden)" in ui.screen.display[-1]
            ui.send("\x1b")
            ui.wait_for("utun0  ↓")
            check_yanks(ui, EN1)

            ui.send("\x1b")
            ui.send("Vkk")
            ui.wait_for("VISUAL")
            ui.send(":pause\r")
            ui.wait_for("PAUSED")
            ui.send(":pause\r")
            ui.wait_for("LIVE")
            two_samples(ui, "VISUAL", DOWN_ORDER)
            ui.send("j")
            ui.wait_for("en1  ↓")
            if output:
                capture(ui.screen, output / "monitor-range-140.png")
            check_yanks(ui, EN1, TUNNEL)

            ui.send(" ")
            ui.wait_for("2 marked")
            ui.send("s")
            ui.wait_for(" · Sort")
            ui.send("k\r")
            two_samples(ui, "NORMAL", DOWN_ORDER[::-1])
            check_yanks(ui, TUNNEL, EN1)
            ui.send("/en1\r")
            ui.wait_for("2 marked (1 hidden)")
            check_yanks(ui, EN1, TUNNEL)
            ui.send(" ")
            ui.wait_for("1 marked (1 hidden)")
            check_yanks(ui, TUNNEL)
            ui.send("\x1b")
            check_yanks(ui, EN1)
            ui.send("/\x15missing\r")
            ui.wait_for("No matching rows")
            check_yanks(ui)
    print("PASS: Monitor live filter, mouse focus, range, pause/resume, sort and exact row copies")


def plain_history(ui):
    lines = ui.screen.display
    summary = next(y for y, line in enumerate(lines) if "en0  ↓" in line and "↑" in line)
    axis = next(y for y, line in enumerate(lines) if "−60s → now ·" in line)
    plot = lines[summary + 1:axis]
    split = next(y for y, line in enumerate(plot) if "Up" in line)
    assert split > 0 and "Down" in plot[0], plot
    # On the shared scale en0's download peak reaches the top, its upload never does.
    ink = re.compile("[\u2801-\u28ff]")
    assert ink.search(plot[0]), plot
    assert not ink.search(plot[split]) and ink.search("".join(plot[split + 1:])), plot
    assert all(cell.fg == cell.bg == "default"
               for row in ui.screen.buffer.values() for cell in row.values())


def plain(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-monitor-plain-") as folder:
        config = Path(folder) / ("synthetic-" * 12) / "ui.myr"
        config.parent.mkdir()
        network = INTERVAL + "screen monitor [ network ]\n"
        config.write_text(network)
        options = dict(binary=binary, width=80, height=24, env_overrides={"NO_COLOR": "1"},
                       args=("--demo", "--config", str(config)))
        with closing(Session(**options)) as ui:
            ui.wait_for("en0  ↓")
            plain_history(ui)
            if output:
                capture(ui.screen, output / "monitor-plain-network-80.png")
            ui.send("jVj")
            two_samples(ui, "VISUAL", DOWN_ORDER)
            ui.send(" ")
            ui.wait_for("2 marked")
            assert any("▐*" in line and "utun0" in line for line in ui.screen.display)
            ui.send(" ")
            ui.wait_for("1 marked")
            assert any("*" in line and "en1" in line for line in ui.screen.display)
            assert any("▐" in line and "*" not in line and "utun0" in line for line in ui.screen.display)

            config.write_text("app { intervalMs: 0 }\n")
            reason = "intervalMs must be between 500 and 10000"
            ui.wait_for(reason)
            assert f"LIVE · {reason}" in ui.screen.display[-1]
            assert "utun0  ↓" in ui.text() and "1 marked" in ui.screen.display[-1]
            if output:
                capture(ui.screen, output / "monitor-plain-reload-80.png")
            config.write_text("screen monitor [ cpu ]\n")
            ui.wait_for_frame(
                "CPU layout after recovery",
                lambda frame: "12 logical cores" in frame and reason not in frame and "utun0" not in frame,
            )
            config.write_text(network)
            ui.wait_for_frame(
                "network layout with retained focus and mark",
                lambda frame: "utun0  ↓" in frame and "1 marked" in frame.splitlines()[-1],
            )
            ui.send("k")
            ui.wait_for("en1  ↓")
        with closing(Session(**options)) as ui:
            ui.send("j")
            ui.wait_for("en1  ↓")
            assert "12 logical cores" not in ui.text()
    print("PASS: Monitor plain histories, cursor and marks, long-path error, network-only reload and restart")


def layouts(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-monitor-layout-") as folder:
        config = Path(folder) / "ui.myr"
        config.write_bytes((gate.ROOT / "examples/monitor.myr").read_bytes())
        with closing(Session(binary=binary, width=80, height=20,
                             args=("--demo", "--config", str(config)))) as ui:
            for width, height in [(80, 20), (80, 21), (89, 30), (90, 29), (90, 30)]:
                ui.resize(width, height)
                ui.wait_for("12 logical cores")
                screen = ui.text()
                assert ("32.0 GiB" in screen) == (height >= 21), (width, height)
                full = width >= 90 and height >= 30
                for label in ("disks", "en0  ↓", "logs"):
                    assert (label in screen) == full, (width, height, label)
            ui.send("nj")
            ui.wait_for("en1  ↓ 78.1 KiB/s")
            ui.wait_for("↑ 11.7 KiB/s")
            check_yanks(ui, EN1)
            if output:
                capture(ui.screen, output / "monitor-example-90.png")
            ui.resize(80, 20)
            ui.wait_for_frame(
                "compact CPU layout",
                lambda frame: "12 logical cores" in frame and "en1" not in frame,
            )
            ui.send("n")
            ui.wait_for("en1  ↓")
            check_yanks(ui, EN1)
    print("PASS: Monitor example layout thresholds, narrow table copy and retained floating device")


if __name__ == "__main__":
    checks = dict(sampling=sampling, plain=plain, layouts=layouts)
    args = gate.arguments("myr-monitor", checks=checks)
    for name in args.only or checks:
        checks[name](args.binaries["myr-monitor"], args.capture)

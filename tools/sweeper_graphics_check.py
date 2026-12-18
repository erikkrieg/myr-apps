"""Check the optional board graphics over a real PTY with a synthetic game."""
from base64 import b64decode
import fcntl
from pathlib import Path
import re
import struct
import tempfile
import termios
import time
import zlib

import pyte
from PIL import Image, ImageChops

from sweeper_terminal_check import mouse
from terminal_check import Session, capture
from terminal_gate import arguments


class GraphicsStream:
    """Resolve direct RGB packets at the text terminal's cursor for assertions and captures."""
    def __init__(self, screen):
        self.screen = screen
        self.stream = pyte.Stream(screen)
        self.tail = ""
        self.pixels = bytearray()
        self.images = {}
        self.placements = {}
        self.commands = 0
        self.frames = 0
        self.sync = False
        self.control_tail = ""
        self.on_present = None
        self.uploaded = False
        self.compressed = 0
        self.upload_pixels = 0

    def feed(self, data):
        data = self.tail + data
        self.tail = ""
        while data:
            prefix, sep, rest = data.partition("\x1b_G")
            if not sep:
                for partial in ("\x1b_", "\x1b"):
                    if prefix.endswith(partial):
                        self.tail = partial
                        prefix = prefix[:-len(partial)]
                        break
            # A read can split a sync marker, or contain the end of one
            # frame and text from the next. Inspect the exact presented text.
            controls = self.control_tail + prefix
            start = 0
            for marker in re.finditer(r"\x1b\[\?2026([hl])", controls):
                end = marker.end() - len(self.control_tail)
                self.stream.feed(prefix[start:end])
                start = end
                self.sync = marker[1] == "h"
                if not self.sync and self.on_present is not None:
                    self.on_present(self)
                if not self.sync and self.uploaded:
                    self.frames += 1
                    self.uploaded = False
            self.stream.feed(prefix[start:])
            self.control_tail = controls[-7:] if not sep else ""
            if not sep:
                break
            packet, end, data = rest.partition("\x1b\\")
            if not end:
                self.tail = sep + rest
                break
            self.packet(*packet.split(";", 1))

    def packet(self, fields, payload):
        self.commands += 1
        args = dict(item.split("=", 1) for item in fields.split(","))
        assert args["q"] == "2"
        if args.get("a") == "t":
            assert args["f"] == "24" and args["t"] == "d"
            self.upload = args
            self.pixels.clear()
        if "m" in args:
            assert len(payload) <= 4096
            self.pixels.extend(b64decode(payload, validate=True))
            if args["m"] == "0":
                size = int(self.upload["s"]), int(self.upload["v"])
                expected = size[0] * size[1] * 3
                assert 0 < expected <= 16 * 1024 * 1024
                pixels = bytes(self.pixels)
                if "o" in self.upload:
                    assert self.upload["o"] == "z"
                    self.compressed += 1
                    decoder = zlib.decompressobj()
                    pixels = decoder.decompress(pixels, expected + 1)
                    assert decoder.eof and not decoder.unused_data
                assert len(pixels) == expected
                self.uploaded = True
                self.upload_pixels += size[0] * size[1]
                self.images[self.upload["i"]] = Image.frombytes("RGB", size, pixels)
            return
        image = args["i"]
        if args["a"] == "p":
            assert image in self.images and args["C"] == "1"
            cursor = self.screen.cursor
            self.placements[image, args["p"]] = cursor.x, cursor.y, int(args["c"]), int(args["r"])
        elif args["a"] == "d" and args["d"] == "I":
            del self.images[image]
            self.placements = {k: v for k, v in self.placements.items() if k[0] != image}
        else:
            assert args["a"] == "d" and args["d"] == "i"
            del self.placements[image, args["p"]]

    @property
    def complete(self):
        return bool(self.placements) and not self.tail and not self.sync and not self.uploaded

    def bounds(self):
        rects = self.placements.values()
        x, y = min(a[0] for a in rects), min(a[1] for a in rects)
        return x, y, max(a + w for a, _, w, _ in rects) - x, max(b + h for _, b, _, h in rects) - y

    def board(self):
        """Reassemble native pixels, checking both terminal axes and every shared edge."""
        assert self.complete and set(self.images) == {image for image, _ in self.placements}
        tiles = self.tiles()
        bounds = self.bounds()

        def edges(axis):
            lengths = {}
            for area, image in tiles:
                size = area[axis + 2], image.size[axis]
                assert lengths.setdefault(area[axis], size) == size
            cells = bounds[axis + 2]
            pixels = sum(p for _, p in lengths.values())
            offsets = {}
            cell = pixel = 0
            for position, (count, span) in sorted(lengths.items()):
                assert position == bounds[axis] + cell
                assert pixel == (cell * pixels + cells // 2) // cells
                offsets[position] = pixel
                cell += count
                pixel += span
            assert cell == cells
            return offsets, pixels

        xs, width = edges(0)
        ys, height = edges(1)
        positions = {(x, y) for (x, y, _, _), _ in tiles}
        assert len(positions) == len(tiles) == len(xs) * len(ys)
        joined = Image.new("RGB", (width, height))
        for (x, y, _, _), image in tiles:
            assert image.width * image.height <= 2560 * 1600
            joined.paste(image, (xs[x], ys[y]))
        return bounds, joined

    def tiles(self):
        return [(area, self.images[key[0]]) for key, area in self.placements.items()]


def check(binary, output):
    ui = Session(binary=binary, width=80, height=24, args=("--seed", "42", "--no-config"),
                 env_overrides={"TERM_PROGRAM": "rex"}, stream_factory=GraphicsStream)
    graphics = ui.stream

    def save(name):
        if output:
            capture(ui.screen, output / f"{name}.png", images=graphics.tiles())

    def board(x, y):
        return [line[x:x + 27] for line in ui.screen.display[y:y + 9]]

    try:
        ui.wait_for("Kitty tiles")
        ui.wait_for("Ready")
        ui.wait_for("v text")
        ui.wait_for_frame("full beginner board", lambda _: len(graphics.placements) == 81)
        assert len(graphics.images) == 2 and len(graphics.placements) == 81
        x, y = min(graphics.placements.values(), key=lambda r: (r[1], r[0]))[:2]
        assert set(graphics.placements.values()) == {
            (x + 3 * col, y + row, 3, 1) for row in range(9) for col in range(9)
        }
        assert board(x, y)[0].startswith("[■]")
        assert all(image.size == (63, 56) for image in graphics.images.values())
        save("covered")
        visible = set(graphics.images)
        count = graphics.commands
        ui.send("l")
        assert 0 < graphics.commands - count <= 4 and visible == set(graphics.images)
        ui.send("hfl ")
        ui.wait_for("Safe 48/71")
        ui.wait_for("Flags 1/10")
        cells = board(x, y)
        assert cells[0].startswith(" F [·]")
        assert len(graphics.images) == 7, "Expected closed, flag, cursor, empty and three numbers"

        def check_flag(background, warning):
            tile = dict(graphics.tiles())[x, y, 3, 1]
            assert tile.getpixel((0, 0)) == background
            assert tile.getpixel((30, 21)) == warning

        check_flag((30, 30, 46), (249, 226, 175))
        save("graphics")
        count = graphics.commands
        def clock():
            minutes, seconds = re.search(r"(\d+):(\d{2})", ui.screen.display[0]).groups()
            return int(minutes) * 60 + int(seconds)
        tick = clock()
        ui.wait_for_frame("next clock tick", lambda _: clock() > tick)
        assert graphics.commands == count, "Clock redrew the board"
        ui.send(":graphics\r")
        ui.wait_for("v graphics")
        assert board(x, y) == cells and not graphics.placements and not graphics.images
        save("text")
        ui.send("v")
        ui.wait_for("v text")
        assert len(graphics.placements) == 81
        old_colors = {image.tobytes() for image in graphics.images.values()}
        ui.send(":theme\r/latte\r\r")
        ui.wait_for("v text")
        assert len(graphics.placements) == 81 and board(x, y) == cells
        assert all(image.tobytes() not in old_colors for image in graphics.images.values())
        check_flag((239, 241, 245), (137, 87, 18))
        save("light")
        mouse(ui, 2, x + 1, y)
        ui.wait_for("Flags 0/10")
        ui.wait_for("row 1 · col 1")
        ui.send("?")
        ui.wait_for("Reveal cell")
        assert not graphics.placements
        save("help")
        ui.send("\x1b")
        ui.wait_for("v text")
        assert len(graphics.placements) == 81
        ui.send("f")
        mouse(ui, 0, x + 7, y + 6)
        ui.wait_for("Mine hit")
        assert "x" in board(x, y)[0] and "[*]" in board(x, y)[6]
        save("lost")
        ui.resize(24, 16)
        ui.wait_for("v text")
        ui.wait_for("Mine hit")
        assert 0 < len(graphics.placements) < 81
        assert all(x + w <= 24 and y + h <= 16 for x, y, w, h in graphics.placements.values())
        save("compact")
        ui.resize(120, 38)
        ui.wait_for("Safe 48/71")
        assert len(graphics.placements) == 81
        ui.send("n")
        ui.wait_for("Difficulty")
        save("difficulty")
        ui.send("j\r")
        ui.wait_for("Intermediate")
        ui.wait_for("v text")
        assert len(graphics.placements) == 256
        ui.send("lljj ")
        ui.wait_for("Playing")
        save("intermediate")
        ui.send("q")
        ui.process.wait(timeout=3)
        ui.read()
        assert not graphics.images and not graphics.placements
    finally:
        ui.close()
    print("PASS: graphics, text, flags, timer, commands, modal overlays, resize and shutdown")


def fine_zoom(binary, output):
    ui = Session(binary=binary, width=80, height=24, args=("--seed", "42", "--no-config"),
                 env_overrides={"TERM_PROGRAM": "rex"}, stream_factory=GraphicsStream)
    graphics = ui.stream
    try:
        ui.wait_for_frame("initial tiles", lambda _: len(graphics.placements) == 81)
        ui.send(":zoomIn\r")
        ui.wait_for_frame("one fine step", lambda t: "46%" in t and graphics.complete)
        (x, y, w, h), first = graphics.board()
        assert (w, h) == (29, 10) and first.size == (648, 576)
        assert w * 20 <= first.width and h * 40 <= first.height
        before = graphics.upload_pixels
        ui.send("l")
        ui.wait_for_frame("move on a fractional tile", lambda t:
                          "row 1 · col 2  46%" in t and graphics.complete)
        moved = graphics.board()[1]
        assert 0 < graphics.upload_pixels - before < first.width * first.height // 3
        changed = ImageChops.difference(first, moved).getbbox()
        assert changed and changed[2] <= 144 and changed[3] <= 64
        ui.send("h")
        ui.wait_for_frame("restore first tile", lambda t:
                          "row 1 · col 1  46%" in t and graphics.complete)
        assert graphics.board()[1].tobytes() == first.tobytes()
        mouse(ui, 2, x + w - 1, y + h - 1)
        ui.wait_for("row 9 · col 9  46%")
        ui.wait_for("Flags 1/10")
        assert graphics.board()[1].tobytes() != first.tobytes()
        if output:
            capture(ui.screen, output / "fine-zoom.png", images=graphics.tiles())
        ui.send("v")
        ui.wait_for("[F]")
        assert "3×1" in ui.text() and not graphics.placements
        ui.send("v")
        ui.wait_for_frame("restored fine step", lambda t: "46%" in t and graphics.complete)
        assert graphics.board()[0] == (x, y, w, h)
        ui.send(":zoomOut\r")
        ui.wait_for_frame("individual tiles", lambda t: "43%" in t and len(graphics.placements) == 81)
        assert all(p[2:] == (3, 1) for p in graphics.placements.values())
        ui.send("=")
        ui.wait_for_frame("fitted tiles", lambda t: "64%" in t and graphics.complete)
        (_, _, w, h), fitted = graphics.board()
        assert (w, h) == (40, 15) and fitted.size == (810, 720)
        assert "row 9 · col 9" in ui.text() and "Flags 1/10" in ui.text()
        ui.send("q")
        ui.process.wait(timeout=3)
        ui.read()
        assert not graphics.images and not graphics.placements
    finally:
        ui.close()
    print("PASS: fine zoom, complete tile pixels, bottom-right click and text round trip")


def expert(binary, output):
    ui = Session(binary=binary, width=150, height=40,
                 args=("--seed", "42", "--no-config", "--difficulty", "expert"),
                 env_overrides={"TERM_PROGRAM": "other", "MYR_KITTY": "1"}, stream_factory=GraphicsStream)
    graphics = ui.stream
    try:
        ui.wait_for("Kitty tiles")
        ui.wait_for("Ready")
        ui.wait_for_frame("full expert board", lambda _: len(graphics.placements) == 480)
        assert len(graphics.images) == 2, "Identical cells should share a single image"
        setup = ui.received
        count, before = graphics.commands, ui.received
        ui.send("l")
        ui.wait_for("row 1 · col 2")
        assert graphics.commands - count == 4, "Only the old and new cursor cells should change"
        movement = ui.received - before
        ui.send(" ")
        ui.wait_for("Playing")
        if output:
            capture(ui.screen, output / "expert.png", images=graphics.tiles())
        ui.send("q")
        ui.process.wait(timeout=3)
        ui.read()
        assert not graphics.images and not graphics.placements
    finally:
        ui.close()
    print(f"PASS: 480 tiles, 2 initial images, {setup} bytes at startup, {movement} bytes to move")


def blocked_output(binary, output, *, voxel=False):
    args = ["--no-config", "--difficulty", "expert", "--seed", "6", "--perf"]
    if voxel:
        args.append("--voxel")
    # The standalone Kitty build transmits RGB without zlib. Start it at a
    # whole-tile scale so the stalled zoom fits the same 16 MiB PTY budget.
    width, height, fit = (170, 60, "68%") if voxel else (100, 40, "43%")
    ui = Session(binary=binary, width=width, height=height, args=args, ready="fps",
                 env_overrides={"TERM_PROGRAM": "rex"}, stream_factory=GraphicsStream)
    g = ui.stream
    try:
        ui.send("m=" if voxel else "=")
        ui.wait_for_frame("Expert Fit", lambda t: fit in t and g.complete)
        before = g.upload_pixels
        ui._write(":zoomIn\r")
        end = time.monotonic() + 4
        while not (g.sync and g.upload_pixels > before):
            assert time.monotonic() < end, "never saw an in-flight upload"
            ui.read(.001)

        # Leave the upload incomplete. The PTY's output buffer fills while the
        # input side stays available. A synchronous writer cannot read the keys.
        ui._write("flflfllf")
        end = time.monotonic() + 2
        while struct.unpack("I", fcntl.ioctl(ui.slave, termios.FIONREAD, bytes(4)))[0]:
            assert time.monotonic() < end, "output blocked the controls"
            time.sleep(.005)

        def edited(text):
            return ("Flags 4/99" in text and "row 1 · col 5 " in text
                    and re.search(r"last edit +[\d.]+ ms", text) and g.complete)

        ui.wait_for_frame("all four edits after the stalled frame", edited)
        assert "fps" not in ui.screen.display[-1] and "NORMAL" in ui.screen.display[-1]
        marked = g.board()[1].tobytes()
        ui.send("fhhfhfhf")
        ui.wait_for_frame("clear the flags", lambda t: "Flags 0/99" in t and "col 1 " in t and g.complete)
        assert g.board()[1].tobytes() != marked
        ui.send("flflfllf")
        ui.wait_for_frame("repeat the edits", lambda t: edited(t) and g.board()[1].tobytes() == marked)
        if output:
            capture(ui.screen, output / "input-during-upload.png", images=g.tiles())
        ui.send("q")
        ui.process.wait(timeout=3)
        ui.read()
        assert not g.images and not g.placements
    finally:
        ui.close()
    print("PASS: input during a blocked upload, ordered cell edits and visible edit timing")


def preference(binary, output):
    with tempfile.TemporaryDirectory(prefix="myrsweeper-graphics-") as folder:
        config = Path(folder) / "ui.myr"
        saved = ("// Keep this comment\napp {graphics:'text'}\npane status {focusable:true}\n"
                 "screen game {floating:['newGame','help','commands']} [board board status]\n")
        config.write_text(saved)
        args = ("--seed", "42", "--config", str(config))

        def start():
            return Session(binary=binary, width=110, height=32, args=args,
                           env_overrides={"TERM_PROGRAM": "rex"}, stream_factory=GraphicsStream)

        ui = start()
        graphics = ui.stream
        try:
            ui.wait_for("v graphics")
            assert graphics.commands == 0
            ui.send("fl ")
            ui.wait_for("Safe 48/71")
            ui.send("\t")
            assert "[·]" not in ui.text()
            ui.send(":graphics kitty\r")
            ui.wait_for("Kitty tiles")
            ui.wait_for("Playing")
            ui.wait_for_frame("full board from status", lambda _: len(graphics.placements) == 81)
            ui.send("v")
            assert "Playing" in ui.text() and "Kitty tiles" in ui.text() and len(graphics.placements) == 81
            if output:
                capture(ui.screen, output / "from-status.png", images=graphics.tiles())
            assert config.read_text() == saved
            changed = saved.replace("focusable:true", "focusable:true, title:'status updated'")
            config.write_text(changed)
            ui.wait_for("status updated")
            assert len(graphics.placements) == 81
            ui.send(":graphics\r")
            ui.wait_for_frame("text from status", lambda frame: "Kitty tiles" not in frame and not graphics.images)
            assert config.read_text() == changed
            config.write_text(changed.replace("'text'", "'kitty'"))
            ui.wait_for_frame("reload to Kitty", lambda _: len(graphics.placements) == 81)
            ui.send(":graphics text\r")
            ui.wait_for_frame("text command", lambda frame: "Kitty tiles" not in frame and not graphics.images)
            ui.send("\t")
            ui.wait_for("[·]")
            ui.wait_for("Flags 1/10")
            ui.wait_for("Safe 48/71")
            config.write_text(saved)
            ui.wait_for_frame("original config", lambda frame: "status updated" not in frame)
            ui.send(":graphics kitty\r")
            ui.wait_for("Kitty tiles")
            ui.wait_for("Playing")
            ui.send("q")
            ui.process.wait(timeout=3)
            ui.read()
            assert not graphics.images and not graphics.placements
            assert config.read_text() == saved
        finally:
            ui.close()

        ui = start()
        try:
            ui.wait_for("v graphics")
            assert ui.stream.commands == 0
            ui.send("q")
        finally:
            ui.close()
    print("PASS: app-wide commands, board-only v, live reload and saved text after restart")


def fallback(binary):
    for env in ({"TERM_PROGRAM": "unknown"}, {"TERM_PROGRAM": "rex", "NO_COLOR": "1"},
                {"TERM_PROGRAM": "rex", "MYR_KITTY": "0"}, {"TERM_PROGRAM": "rex", "TERM": "screen"}):
        ui = Session(binary=binary, width=80, height=24, args=("--seed", "42", "--no-config"),
                     env_overrides=env, stream_factory=GraphicsStream)
        graphics = ui.stream
        try:
            ui.wait_for("[■]")
            assert not any(hint in ui.text() for hint in ("v graphics", "v text", "Kitty tiles"))
            ui.send("vf")
            ui.wait_for("[F]")
            ui.send("?")
            ui.wait_for("Reveal cell")
            assert "Kitty" not in ui.text()
            ui.send("\x1b")
            ui.send("q")
            ui.process.wait(timeout=3)
            ui.read()
            assert graphics.commands == 0
        finally:
            ui.close()
    print("PASS: unsupported, monochrome, disabled and multiplexed sessions send no graphics")


if __name__ == "__main__":
    args = arguments("myrsweeper")
    check(args.binaries["myrsweeper"], args.capture)
    fine_zoom(args.binaries["myrsweeper"], args.capture)
    expert(args.binaries["myrsweeper"], args.capture)
    blocked_output(args.binaries["myrsweeper"], args.capture)
    preference(args.binaries["myrsweeper"], args.capture)
    fallback(args.binaries["myrsweeper"])

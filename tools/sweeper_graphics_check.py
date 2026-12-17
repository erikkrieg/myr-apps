"""Check the optional board graphics over a real PTY with a synthetic game."""
from base64 import b64decode
import re

from PIL import Image

from sweeper_terminal_check import mouse
from terminal_check import Session, capture
from terminal_gate import arguments


class GraphicsStream:
    """Resolve direct RGB packets at the text terminal's cursor for assertions and captures."""
    def __init__(self, ui):
        self.screen = ui.screen
        self.stream, ui.stream = ui.stream, self
        self.tail = ""
        self.pixels = bytearray()
        self.images = {}
        self.placements = {}
        self.commands = 0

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
            self.stream.feed(prefix)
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
                assert len(self.pixels) == size[0] * size[1] * 3
                self.images[self.upload["i"]] = Image.frombytes("RGB", size, bytes(self.pixels))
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

    def tiles(self):
        return [(area, self.images[key[0]]) for key, area in self.placements.items()]


def check(binary, output):
    ui = Session(binary=binary, width=80, height=24, args=("--seed", "42", "--no-config"),
                 env_overrides={"TERM_PROGRAM": "rex"})
    graphics = GraphicsStream(ui)

    def save(name):
        if output:
            capture(ui.screen, output / f"{name}.png", images=graphics.tiles())

    def board(x, y):
        return [line[x:x + 27] for line in ui.screen.display[y:y + 9]]

    try:
        ui.wait_for("v graphics")
        assert not graphics.images
        ui.send("v")
        ui.wait_for("v text")
        assert len(graphics.images) == 2 and len(graphics.placements) == 81
        x, y = min(graphics.placements.values(), key=lambda r: (r[1], r[0]))[:2]
        assert set(graphics.placements.values()) == {
            (x + 3 * col, y + row, 3, 1) for row in range(9) for col in range(9)
        }
        assert board(x, y)[0].startswith("[■]")
        save("covered")
        visible = set(graphics.images)
        count = graphics.commands
        ui.send("l")
        assert 0 < graphics.commands - count <= 4 and visible == set(graphics.images)
        ui.send("hfl ")
        ui.wait_for("48 / 71 safe cells")
        ui.wait_for("1 / 10 flags")
        cells = board(x, y)
        assert cells[0].startswith(" F [·]")
        assert len(graphics.images) == 7, "Expected closed, flag, cursor, empty and three numbers"
        save("graphics")
        count = graphics.commands
        clock = re.compile(r"(\d+) seconds")
        tick = int(clock.search(ui.text())[1])
        ui.wait_for_frame("next clock tick", lambda frame: int(clock.search(frame)[1]) > tick)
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
        save("light")
        mouse(ui, 2, x + 1, y)
        ui.wait_for("0 / 10 flags")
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
        ui.wait_for("Board controls")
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


def expert(binary, output):
    ui = Session(binary=binary, width=150, height=40,
                 args=("--seed", "42", "--no-config", "--difficulty", "expert"),
                 env_overrides={"TERM_PROGRAM": "other", "MYR_KITTY": "1"})
    graphics = GraphicsStream(ui)
    try:
        ui.wait_for("v graphics")
        initial = ui.received
        ui.send("v")
        ui.wait_for_frame("full expert board", lambda _: len(graphics.placements) == 480)
        assert len(graphics.images) == 2, "Identical cells should share a single image"
        setup = ui.received - initial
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
    print(f"PASS: 480 tiles, 2 initial images, {setup} bytes to switch, {movement} bytes to move")


def fallback(binary):
    for env in ({"TERM_PROGRAM": "unknown"}, {"TERM_PROGRAM": "rex", "NO_COLOR": "1"}):
        ui = Session(binary=binary, width=80, height=24, args=("--seed", "42", "--no-config"),
                     env_overrides=env)
        graphics = GraphicsStream(ui)
        try:
            ui.wait_for("[■]")
            assert "v graphics" not in ui.text()
            ui.send("vf")
            ui.wait_for("[F]")
            ui.send("?")
            ui.wait_for("Reveal cell")
            assert "Kitty" not in ui.text()
            ui.send("\x1b")
            ui.send("q")
            ui.process.wait(timeout=3)
            assert graphics.commands == 0
        finally:
            ui.close()
    print("PASS: unsupported and monochrome sessions keep the text board")


if __name__ == "__main__":
    args = arguments("myrsweeper")
    check(args.binaries["myrsweeper"], args.capture)
    expert(args.binaries["myrsweeper"], args.capture)
    fallback(args.binaries["myrsweeper"])

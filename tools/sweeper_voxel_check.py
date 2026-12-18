"""Play the voxel build through a PTY using synthetic, seeded boards."""
import fcntl
import re
from hashlib import sha256
import struct
import termios
import time

from PIL import Image, ImageChops

from sweeper_graphics_check import GraphicsStream, blocked_output
from sweeper_terminal_check import mouse
from terminal_check import Session, capture
from terminal_gate import arguments


def start(binary, width=120, height=40, difficulty="beginner", graphics=True, *, session=Session):
    env = {"TERM_PROGRAM": "rex"}
    if not graphics:
        env["MYR_KITTY"] = "0"
    return session(binary=binary, width=width, height=height, stream_factory=GraphicsStream,
                   args=("--seed", "42", "--no-config", "--voxel", "--difficulty", difficulty),
                   env_overrides=env)


def has_text_grid(graphics):
    # The previous image can remain visible while a replacement board loads.
    x, y, w, h = graphics.bounds()
    return any(row[x:x+w].strip() for row in graphics.screen.display[y:y+h])


def board_ready(graphics):
    return graphics.complete and has_text_grid(graphics)


def island(ui, *, after=0, moved_from=None):
    g = ui.stream
    ui.wait_for_frame("voxel island", lambda text:
                      "Voxel Island" in text and g.frames > after and board_ready(g)
                      and moved_from != g.bounds())
    area, image = g.board()
    # The PTY reports no pixel size, so check the fallback raster per terminal cell.
    assert image.width >= area[2] * 20 and image.height >= area[3] * 40
    assert g.compressed, "scenery was never compressed"
    return area, image


def save(ui, output, name):
    if output:
        capture(ui.screen, output / f"{name}.png", images=ui.stream.tiles())


def click_hint(ui, label, *, beside=""):
    ui.wait_for(label)
    y, row = next((y, row) for y, row in enumerate(ui.screen.display) if label in row and beside in row)
    mouse(ui, 0, row.index(label) + len(label) // 2, y)


def footprint(bounds):
    x, y, w, h = bounds
    return {(i, j) for i in range(x, x + w) for j in range(y, y + h)}


def dialog_bounds(screen, heading):
    y, line = next((j, s) for j, s in enumerate(screen) if heading in s)
    x = line.index(heading)
    w = line.index("┐", x) - x + 1
    h = next(i for i, row in enumerate(screen[y:]) if row[x] == "└") + 1
    return x, y, w, h


def check_dialog(ui, area, title):
    heading = "┌ " + title + " "
    ui.wait_for(heading)
    x, y, w, h = dialog_bounds(ui.screen.display, heading)
    assert abs(2*x + w - (2*area[0] + area[2])) <= 2, "dialog not centered over board"
    assert "Click a row to start" in ui.text()
    expected = footprint(area) - footprint((x, y, w, h))
    assert expected
    ui.wait_for_frame("island clipped around " + title, lambda _:
                      ui.stream.complete and set().union(*map(footprint, ui.stream.placements.values())) == expected)
    assert sum(w*h for _, _, w, h in ui.stream.placements.values()) == len(expected)


def cells(ui, area):
    x, y, width, height = area
    screen = ui.screen.display
    columns = []
    for i in range(x, x + width):
        column = [(i, j) for j in range(y, y + height) if screen[j][i] == "■"]
        if column:
            columns.append(column)
    assert len(columns) == 9 and all(len(column) == 9 for column in columns)
    return list(zip(*columns))


def assert_framed(image):
    blank = Image.new("RGB", image.size, (30, 30, 46))
    left, top, right, bottom = ImageChops.difference(image, blank).getbbox()
    assert 0 < left < right < image.width and 0 < top < bottom < image.height
    assert right - left > image.width * .85 and bottom - top > image.height * .85


def zoom(binary, output):
    ui = start(binary)
    try:
        ui.send("m")
        ui.wait_for("motion paused")
        origin = island(ui)[0]
        for key, percent, span, raster, text_size in [
            ("−", 39, (24, 9), (63, 56), "3×1"),
            ("+", 43, (27, 9), (63, 56), "3×1"),
            ("+", 46, (29, 10), (72, 64), "3×1"),
            ("+", 50, (31, 11), (72, 64), "4×2"),
            ("+", 54, (33, 12), (81, 72), "4×2"),
            ("+", 57, (36, 13), (81, 72), "4×2"),
        ]:
            before = ui.stream.frames
            click_hint(ui, key, beside="Fit")
            ui.wait_for(f"col 1  {percent}%")
            area, image = island(ui, after=before)
            points = cells(ui, area)
            if percent == 43:
                assert area == origin
            ui.send("v")
            ui.wait_for("v tiles")
            assert text_size in ui.text() and not ui.stream.placements
            ui.send("v")
            ui.wait_for_frame("scaled tiles", lambda t:
                              f"{percent}%" in t and "Kitty tiles" in t and ui.stream.complete)
            if percent != 43:
                (_, _, w, h), tile = ui.stream.board()
                assert (w, h) == span and tile.size == (9 * raster[0], 9 * raster[1])
                assert w * 20 <= tile.width and h * 40 <= tile.height
            else:
                assert len(ui.stream.placements) == 81
                assert all(p[2:] == (3, 1) for p in ui.stream.placements.values())
                assert all(im.size == raster for im in ui.stream.images.values())
            assert cells(ui, area) == points
            ui.send("v")
            assert island(ui)[1].tobytes() == image.tobytes()
        mouse(ui, 2, *points[6][3])
        ui.wait_for("row 7 · col 4")
        ui.wait_for("Flags 1/10")
        ui.send("v")
        ui.wait_for("[F]")
        ui.send("f")
        ui.wait_for("Flags 0/10")
        ui.send("v")
        ui.wait_for("57%")
        mouse(ui, 2, *points[6][3])
        ui.wait_for("Flags 1/10")
        assert "row 7 · col 4" in ui.text()
        ui.send("v")
        island(ui)
        ui.send("n\r")
        ui.wait_for("row 1 · col 1  57%")
        ui.wait_for("Flags 0/10")
        assert cells(ui, island(ui)[0]) == points
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: fine zoom, rounded text, retained precision, pointer targets and new game")


def zoom_pointer(binary, output):
    ui = start(binary)
    try:
        ui.send("mlllljjjj")
        ui.wait_for("row 5 · col 5  43%")
        area, initial = island(ui)
        x, y = cells(ui, area)[4][4]
        top, header = next((i, line) for i, line in enumerate(ui.screen.display) if "●" in line)
        thumb, fit = header.index("●"), header.index("Fit")

        def wheel(button):
            ui.send(f"\x1b[<{button};{x + 1};{y + 1}M")

        def zoomed(percent, distance, previous=0):
            ui.wait_for(f"row 5 · col 5  {percent}%")
            bounds, image = island(ui, after=previous)
            points = cells(ui, bounds)
            first_x, first_y = points[0][0]
            last_x, last_y = points[-1][-1]
            assert (last_x - first_x, last_y - first_y) == distance
            assert "Safe 0/71" in ui.text()
            return bounds, image

        ui.send("+l")
        ui.wait_for("row 5 · col 6  43%")
        ui.send("-h")
        ui.wait_for("row 5 · col 5  43%")
        before = ui.stream.frames
        wheel(64)
        zoomed(46, (26, 9), before)
        before = ui.stream.frames
        wheel(65)
        assert zoomed(43, (24, 8), before)[1].tobytes() == initial.tobytes()

        ui.send(f"\x1b[<0;{thumb + 1};{top + 1}M")
        ui.send(f"\x1b[<32;115;{y + 1}M")
        zoomed(100, (56, 24))
        save(ui, output, "large")
        ui.send(f"\x1b[<32;{x + 1};{y + 1}M")
        ui.send(f"\x1b[<0;{x + 1};{y + 1}m")
        zoomed(14, (8, 8))
        before = ui.stream.frames
        mouse(ui, 0, fit + 1, top)
        large, image = zoomed(82, (45, 19), before)
        assert_framed(image)
        assert large[2:] == (76, 34)
        save(ui, output, "fit")
        ui.resize(80, 24)
        ui.wait_for("50%")
        narrow, image = island(ui, moved_from=large)
        assert_framed(image)
        assert narrow[2:] == (46, 18)
        zoomed(50, (28, 10))
        save(ui, output, "fit-narrow")
        ui.resize(160, 50)
        ui.wait_for("100%")
        wide, image = island(ui, moved_from=narrow)
        assert_framed(image)
        assert wide[2:] == (94, 43)
        save(ui, output, "fit-wide")
        ui.resize(80, 24)
        ui.wait_for("50%")
        island(ui, moved_from=wide)
        ui.send("v")
        ui.wait_for("v tiles")
        assert "3×1" in ui.text()
        wheel(64)
        ui.wait_for("4×2")
        ui.send("v")
        ui.wait_for_frame("fine tiles", lambda t: "57%" in t and ui.stream.complete)
        wheel(65)
        ui.wait_for("54%")
        assert ui.stream.board()[0][2:] == (33, 12)
        ui.send("v")
        zoomed(54, (29, 11))
        ui.send("=")
        assert zoomed(50, (28, 10))[0] == narrow
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: wheel, slider, Fit on resize, complete scenery and unchanged play")


def fit_expert(binary, output):
    ui = start(binary, 80, 24, "expert")
    try:
        ui.send("m=")
        ui.wait_for("29%")
        (x, y, w, h), image = island(ui)
        assert_framed(image)
        covered = [(i, j) for j, line in enumerate(ui.screen.display)
                   for i, glyph in enumerate(line) if glyph == "■"]
        assert len(covered) == 480
        left, top = covered[0]
        last = covered[-1]
        assert (last[0] - left, last[1] - top) == (58, 15)
        assert x < left and y < top and last[0] < x + w - 1 and last[1] < y + h - 1
        header = ui.screen.display[0]
        assert header.startswith("myrsweeper · Expert · 30 × 16")
        assert header.endswith("Ready  00:00  Flags 0/99  Safe 0/381")
        assert "Board controls" not in ui.text()
        save(ui, output, "title-voxel")
        ui.send("t")
        ui.wait_for("Board controls")
        assert "0 / 381 safe cells" in ui.text() and ui.screen.display[0] == header
        save(ui, output, "title-status")
        ui.send("\x1b")
        assert island(ui)[0] == (x, y, w, h)
        mouse(ui, 2, *last)
        ui.wait_for("row 16 · col 30")
        ui.wait_for("Flags 1/99")
        save(ui, output, "fit-expert")
        ui.send(":zoomIn\r")
        ui.wait_for("row 16 · col 30  32%")
        island(ui)
        ui.send(":zoomReset\r")
        ui.wait_for("row 16 · col 30  29%")
        assert island(ui)[0] == (x, y, w, h)
        assert ui.text().count("■") == 479
        assert ui.screen.display[last[1]][last[0]] == "F"
        ui.send("v")
        ui.wait_for("v tiles")
        flagged = header.replace("Flags 0/99", "Flags 1/99")
        assert ui.screen.display[0] == flagged
        assert "2×1" in ui.text() and ui.text().count("■") == 479
        def check_axes():
            assert ui.screen.display[3].strip("│ ").split() == ["1", "5", "10", "15", "20", "25", "30"]

        check_axes()
        save(ui, output, "title-text")
        ui.resize(53, 24)
        ui.wait_for("1×1")
        check_axes()
        assert any("■" * 29 + "F" in row for row in ui.screen.display)
        ui.resize(80, 24)
        ui.wait_for("2×1")
        ui.send("v")
        ui.wait_for_frame("fractional Expert tiles", lambda t:
                          "32%" in t and ui.stream.complete)
        (_, _, cols, rows), tiles = ui.stream.board()
        assert (cols, rows) == (67, 16) and tiles.size == (1350, 640)
        assert ui.screen.display[0] == flagged and ui.text().count("■") == 479
        check_axes()
        save(ui, output, "title-tiles")
        ui.send("v")
        ui.wait_for("29%")
        island(ui)
        mouse(ui, 2, *last)
        ui.wait_for("Flags 0/99")
        assert "Safe 0/381" in ui.text()
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: all 480 Expert targets and the complete island at 80 × 24")


class RexSession(Session):
    def resize(self, width, height):
        super().resize(width, height)
        # Rex reports logical pixels for its high-density display.
        size = struct.pack("HHHH", height, width, width * 10, height * 20)
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, size)


def wide_expert(binary, output):
    ui = start(binary, 167, 60, "expert", session=RexSession)

    def board(label, width, height):
        g = ui.stream
        ui.wait_for_frame(label, lambda text:
                          label in text and board_ready(g) and len(g.placements) > 1
                          and g.bounds()[2:] == (width, height), timeout=10)
        (left, top, _, _), joined = g.board()
        assert 2 <= left and left + width <= 165 and 3 <= top and top + height <= 57
        for (_, _, w, h), image in g.tiles():
            assert image.width >= w * 24 and image.height >= h * 48
        return joined

    def covered():
        points = [(x, y) for y, line in enumerate(ui.screen.display)
                  for x, glyph in enumerate(line) if glyph == "■"]
        assert len(points) == 480
        assert len({x for x, _ in points}) == 30 and len({y for _, y in points}) == 16
        return points

    try:
        ui.send("m=")
        fitted = board("motion paused", 156, 38)
        covered()
        assert_framed(fitted)
        save(ui, output, "wide-fit")
        before = ui.stream.upload_pixels
        ui.send("l")
        moved = board("row 1 · col 2 ", 156, 38)
        assert 0 < ui.stream.upload_pixels - before < fitted.width * fitted.height // 12
        changed = ImageChops.difference(fitted, moved).getbbox()
        assert changed and changed[2] - changed[0] < fitted.width // 8
        ui.send("h")
        restored = board("row 1 · col 1 ", 156, 38)
        assert fitted.tobytes() == restored.tobytes()

        mouse(ui, 0, ui.screen.display[2].index("━") + 17, 2)
        board("75%", 163, 48)
        last = covered()[-1]
        save(ui, output, "wide-manual")
        mouse(ui, 2, *last)
        ui.wait_for("row 16 · col 30  75%", timeout=10)
        ui.wait_for("Flags 1/99")
        ui.send("v")
        ui.wait_for("v tiles")
        assert ui.text().count("■") == 479 and not ui.stream.placements
        ui.send("v")
        board("Kitty tiles", 157, 34)
        assert "row 16 · col 30  75%" in ui.text() and ui.text().count("■") == 479
        save(ui, output, "wide-tiles")
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: wide Expert Fit, 75% zoom, contiguous uploads and last-cell flag")


def cursors(binary, output):
    ui = start(binary, 80, 24)
    try:
        ui.wait_for("u cursor")
        assert any("u cursor" in line and "row 1" in line for line in ui.screen.display)
        ui.send("mfl llllljjjjj")
        ui.wait_for("row 6 · col 7")
        ui.wait_for("Safe 48/71")
        area, original = island(ui)
        assert "Halo" in ui.text()
        save(ui, output, "halo")
        seen = {"Halo": sha256(original.tobytes()).digest()}
        for name in ("Amber", "Compass", "Spotlight", "Glove", "Tracer"):
            before = ui.stream.frames
            ui.send("u")
            ui.wait_for(name)
            bounds, image = island(ui, after=before)
            assert bounds == area and image.size == original.size
            digest = sha256(image.tobytes()).digest()
            assert digest not in seen.values()
            seen[name] = digest
            assert "row 6 · col 7" in ui.text() and "Flags 1/10" in ui.text()
            assert "Safe 48/71" in ui.text()
        save(ui, output, "tracer")
        count = ui.stream.frames
        ui.read(0.31)
        assert ui.stream.frames == count, "Tracer ignored pause"
        click_hint(ui, "u cursor", beside="row 6 · col 7")
        ui.wait_for("Halo")
        assert island(ui, after=count)[1].tobytes() == original.tobytes()
        ui.send(":cursor\r")
        ui.wait_for("Amber")
        ui.send("v")
        ui.wait_for("v tiles")
        ui.send("v")
        ui.wait_for_frame("2D board", lambda _: len(ui.stream.placements) == 81)
        ui.send("v")
        ui.wait_for("Amber")
        assert sha256(island(ui)[1].tobytes()).digest() == seen["Amber"]
        ui.send("n\r")
        ui.wait_for("row 1 · col 1")
        ui.wait_for("Flags 0/10")
        ui.send(":zoomIn\r:zoomIn\r")
        ui.wait_for("50%")
        assert any("u cursor" in line and "row 1" in line for line in ui.screen.display)
        assert "Amber" in ui.text() and "motion paused" in ui.text()
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: six outlined cursors, pause, click, command and retention")


def finish(ui):
    ui.send("q")
    # The last frame can still be in flight when the terminal receives q.
    end = time.monotonic() + 3
    while ui.process.poll() is None and time.monotonic() < end:
        ui.read()
    ui.read()
    assert ui.process.poll() == 0, "game did not quit cleanly"
    assert not ui.stream.placements and not ui.stream.images


def controls(binary, output):
    ui = start(binary)
    try:
        area, initial = island(ui)
        assert area[2:] == (39, 15)
        assert initial.size == (819, 840)
        board = cells(ui, area)
        assert board[0][-1][0] - board[0][0][0] == 8 * 3
        g = ui.stream
        ui.wait_for_frame("wind and flowing water", lambda _: g.complete
                          and g.board()[1].tobytes() != initial.tobytes())
        ui.send("m")
        ui.wait_for("motion paused")
        area, resting = island(ui)
        save(ui, output, "island")
        count = g.frames
        ui.read(0.31)
        assert g.frames == count, "paused scenery was sent again"
        ui.send("l")
        ui.wait_for("row 1 · col 2")
        _, moved = island(ui)
        left, top, right, bottom = ImageChops.difference(resting, moved).getbbox()
        assert 0 < left < right < resting.width * 0.35 and 0 < top < bottom < resting.height * 0.4
        ui.send("h")
        assert island(ui)[1].tobytes() == resting.tobytes()
        mouse(ui, 0, area[0], area[1])
        assert "Ready" in ui.text() and "Safe 0/71" in ui.text()
        mouse(ui, 2, *board[0][0])
        mouse(ui, 0, *board[0][1])
        ui.wait_for("Safe 48/71")
        ui.wait_for("Flags 1/10")
        _, playing = island(ui)
        save(ui, output, "digits")
        click_hint(ui, "d dots")
        assert island(ui)[1].tobytes() != playing.tobytes()
        save(ui, output, "dots")
        ui.send("d")
        assert island(ui)[1].tobytes() == playing.tobytes()
        ui.send("v")
        ui.wait_for("v tiles")
        assert " F [·]" in ui.text() and not g.images
        ui.send("v")
        ui.wait_for_frame("pixel tiles", lambda text: "Playing" in text and "Kitty tiles" in text and len(g.placements) == 81)
        ui.send("v")
        assert island(ui)[1].tobytes() == playing.tobytes()
        ui.send(":graphics text\r")
        ui.wait_for("v tiles")
        assert not g.images
        ui.send(":graphics kitty\r")
        assert island(ui)[1].tobytes() == playing.tobytes()
        ui.send("n")
        ui.wait_for("Intermediate")
        check_dialog(ui, area, "new game")
        save(ui, output, "new-game")
        ui.send("\x1b")
        assert island(ui)[1].tobytes() == playing.tobytes()
        click_hint(ui, "motion paused")
        ui.wait_for("m pause motion")
        count = g.frames
        ui.wait_for_frame("motion after clicking resume", lambda _: g.frames >= count + 2)
        assert "Flags 1/10" in ui.text() and "Safe 48/71" in ui.text()
        ui.send("n")
        check_dialog(ui, area, "new game")
        count = g.frames
        ui.read(0.32)
        assert g.frames == count
        ui.send("\x1b")
        island(ui)
        count = g.frames
        ui.wait_for_frame("motion after closing New Game", lambda _: g.frames >= count + 2)
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: motion, flat cursor, pointer mapping, clues, three views and modal")


def uninterrupted_island(graphics):
    assert graphics.placements, "voxel board disappeared between frames"
    screen = graphics.screen.display
    expected = footprint(graphics.bounds())
    # A picker frame can be in flight when the test sends its selection.
    heading = "┌ new game "
    if any(heading in line for line in screen):
        expected -= footprint(dialog_bounds(screen, heading))
    covered = set().union(*map(footprint, graphics.placements.values()))
    assert covered == expected, "island has an exposed gap or overlaps the picker"
    assert sum(w*h for _, _, w, h in graphics.placements.values()) == len(covered)
    for row, line in enumerate(screen):
        for match in re.finditer("■", line):
            assert (match.start(), row) in covered, "text grid extends beyond the visible island"


def new_game(binary, output):
    ui = start(binary)
    try:
        area, initial = island(ui)
        g = ui.stream
        ui.send("fl ")
        ui.wait_for("Safe 48/71")
        ui.wait_for("Flags 1/10")
        ui.send("n")
        check_dialog(ui, area, "new game")
        count = g.frames
        g.on_present = uninterrupted_island
        ui.send("\r")
        ui.wait_for("Ready")
        assert island(ui, after=count)[1].tobytes() != initial.tobytes()
        count = g.frames
        ui.wait_for_frame("new island is animated", lambda _: g.frames >= count + 2)
        g.on_present = None
        assert "Flags 1/10" not in ui.text() and "row 1 · col 1" in ui.text()
        save(ui, output, "new-island")
        old_area, _ = island(ui)
        ui.resize(166, 58)
        area, larger = island(ui, moved_from=old_area)
        assert larger.size == initial.size
        ui.send("n")
        check_dialog(ui, area, "new game")
        previous = set(g.placements.values())
        ui.resize(94, 32)
        ui.wait_for_frame("resized picker", lambda text: "Click a row to start" in text
                          and "Safe 0/71" in text and g.complete
                          and set(g.placements.values()) != previous)
        previous_area = g.bounds()
        g.on_present = uninterrupted_island
        click_hint(ui, "Intermediate")
        ui.wait_for("Flags 0/40")
        island(ui, moved_from=previous_area)
        g.on_present = None
        assert "Safe 0/216" in ui.text() and "Ready" in ui.text()
        count = g.frames
        ui.wait_for_frame("motion after switching difficulty", lambda _: g.frames >= count + 2)
        save(ui, output, "intermediate")
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: new seed, resized picker, difficulty selection and motion")


def chain(binary, output):
    ui = start(binary, 80, 24)
    try:
        area, _ = island(ui)
        board = cells(ui, area)
        ui.send("fl ")
        ui.wait_for("Safe 48/71")
        ui.send("\x1b[O")
        island(ui)
        count = ui.stream.frames
        ui.read(0.3)
        assert ui.stream.frames == count
        ui.send("\x1b[I")
        ui.wait_for_frame("motion resumed", lambda _: ui.stream.frames > count)
        mouse(ui, 0, *board[6][2])
        ui.wait_for("Mine hit")
        ui.wait_for("row 7 · col 3")
        ui.wait_for("r replay")
        count = ui.stream.frames
        ui.read(1.95)
        assert ui.stream.frames >= count + 3
        island(ui)
        save(ui, output, "crater")
        assert "Flags 1/10" in ui.text() and "Safe 48/71" in ui.text()
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: terminal focus, mine click, chain and persistent loss")


def replay(binary, output):
    ui = start(binary)
    try:
        ui.send("mfl ")
        ui.wait_for("motion paused")
        ui.wait_for("Safe 48/71")
        ui.send("jjjjjjl ")
        ui.wait_for("Mine hit")
        _, crater = island(ui)
        count = ui.stream.frames
        ui.stream.on_present = uninterrupted_island
        click_hint(ui, "r replay", beside="row 7 · col 3")
        ui.wait_for("m pause motion")
        _, replay = island(ui, after=count)
        assert replay.tobytes() != crater.tobytes()
        save(ui, output, "replay")

        def still_playable(graphics):
            uninterrupted_island(graphics)
            assert has_text_grid(graphics), "repeat replay replaced the live board"

        ui.stream.on_present = still_playable
        click_hint(ui, "r replay", beside="row 7 · col 3")
        ui.send("rrrrrrrrh")
        ui.wait_for("row 7 · col 2")
        ui.stream.on_present = None
        ui.send("l")
        assert "Flags 1/10" in ui.text() and "Safe 48/71" in ui.text()
        ui.send("v")
        ui.wait_for("[*]")
        assert not ui.stream.images
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: paused loss, replay bursts, cursor movement and return to text")


def performance(binary, output):
    ui = start(binary, 120, 38)
    try:
        ui.send("m")
        ui.wait_for("motion paused")
        original = island(ui)[1]
        footer = ui.screen.display[-1]
        ui.send(":perf\r")
        ui.wait_for("fps")
        assert ui.screen.display[-1] == footer and "NORMAL" in footer
        assert original.tobytes() == island(ui)[1].tobytes()
        ui.send("l")
        ui.wait_for_frame("voxel cursor stats", lambda t:
                          "cursor" in t and "1/1" in t and "Kitty " in t and "iB/s" in t and ui.stream.complete)
        assert "row 1 · col 2" in ui.text()
        save(ui, output, "perf-voxel")
        ui.send("v")
        ui.wait_for("[■]")
        assert "iB/s" not in ui.text() and "fps" in ui.text() and "fps" not in ui.screen.display[-1]
        ui.send("v")
        ui.wait_for("Kitty tiles")
        ui.send("h")
        ui.wait_for_frame("tile cursor stats", lambda t:
                          "cursor" in t and "1/1" in t and "iB/s" in t and ui.stream.complete)
        save(ui, output, "perf-tiles")
        ui.send("v")
        ui.wait_for("motion paused")
        assert original.tobytes() == island(ui)[1].tobytes()
        ui.resize(80, 24)
        ui.wait_for_frame("compact meter", lambda t:
                          "fps" in t and "iB/s" in t and "row 1 · col 1" in t and ui.stream.complete)
        assert "frame " in ui.text() and "last edit" in ui.text()
        save(ui, output, "perf-compact")
        ui.send(":perf\r")
        ui.wait_for_frame("hidden meter", lambda t: "fps" not in t and "v text" in ui.screen.display[-1])
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: performance display, all three views and compact resize")


def compact(binary, output):
    ui = start(binary, 60, 20, "expert")
    try:
        ui.send("m")
        ui.wait_for("motion paused")
        before, initial = island(ui)
        columns = max(row.count("■") for row in ui.screen.display)
        assert 1 < columns < 30
        ui.send("l" * (columns - 1))
        ui.wait_for(f"row 1 · col {columns} ")
        held = set(ui.stream.images)
        pixels = ui.stream.upload_pixels
        ui.send("l")
        ui.wait_for(f"row 1 · col {columns + 1} ")
        _, shifted = island(ui)
        assert len(held.intersection(ui.stream.images)) > len(held) // 2
        assert 0 < ui.stream.upload_pixels - pixels < shifted.width * shifted.height // 3
        ui.send("h" * columns)
        ui.wait_for("row 1 · col 1 ")
        assert island(ui)[1].tobytes() == initial.tobytes()
        ui.resize(42, 15)
        ui.wait_for_frame("compact expert grid", lambda text:
                          "motion paused" in text and ui.stream.complete and ui.stream.bounds() != before)
        ui.send("l" * 30 + "j" * 16 + "f")
        ui.wait_for("row 16 · col 30")
        ui.wait_for("F1/99")
        (x, y, w, h), _ = island(ui)
        assert x + w <= 42 and y + h <= 15
        assert "F" in "\n".join(row[x:x+w] for row in ui.screen.display[y:y+h])
        ui.resize(150, 46)
        ui.wait_for("Expert")
        island(ui)
        assert "row 16 · col 30" in ui.text() and "Flags 1/99" in ui.text()
        save(ui, output, "expert")
        finish(ui)
    finally:
        ui.close()
    ui = start(binary, graphics=False)
    try:
        ui.wait_for("[■]")
        ui.send("vf")
        ui.wait_for("[F]")
        assert ui.stream.commands == 0 and "Voxel Island" not in ui.text()
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: compact expert panning, resize and unsupported terminal fallback")


if __name__ == "__main__":
    args = arguments("myrsweeper")
    blocked_output(args.binaries["myrsweeper"], args.capture, voxel=True)
    for check in (controls, new_game, chain, replay, compact, zoom, zoom_pointer, fit_expert, wide_expert, cursors, performance):
        check(args.binaries["myrsweeper"], args.capture)

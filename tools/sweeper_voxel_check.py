"""Play the voxel build through a PTY using synthetic, seeded boards."""
from hashlib import sha256
import time

from PIL import ImageChops

from sweeper_graphics_check import GraphicsStream
from sweeper_terminal_check import mouse
from terminal_check import Session, capture
from terminal_gate import arguments


def start(binary, width=120, height=40, difficulty="beginner", graphics=True):
    env = {"TERM_PROGRAM": "rex"}
    if not graphics:
        env["MYR_KITTY"] = "0"
    return Session(binary=binary, width=width, height=height, stream_factory=GraphicsStream,
                   args=("--seed", "42", "--no-config", "--voxel", "--difficulty", difficulty),
                   env_overrides=env)


def island(ui, *, after=0, moved_from=None):
    g = ui.stream
    ui.wait_for_frame("voxel island", lambda text:
                      "Voxel Island" in text and g.frames > after and not g.tail
                      and len(g.placements) == 1 and len(g.images) == 1
                      and moved_from not in g.placements.values())
    area, image = g.tiles()[0]
    # The PTY reports no pixel size, so check the fallback raster per terminal cell.
    assert image.width >= area[2] * 20 and image.height >= area[3] * 40
    assert image.width <= 2560 and image.height <= 1600
    assert g.upload["o"] == "z"
    return area, image


def save(ui, output, name):
    if output:
        capture(ui.screen, output / f"{name}.png", images=ui.stream.tiles())


def click_hint(ui, label, *, beside=""):
    ui.wait_for(label)
    y, row = next((y, row) for y, row in enumerate(ui.screen.display) if label in row and beside in row)
    mouse(ui, 0, row.index(label) + len(label) // 2, y)


def check_dialog(ui, area, title):
    def footprint(bounds):
        x, y, w, h = bounds
        return {(i, j) for i in range(x, x + w) for j in range(y, y + h)}

    heading = "┌ " + title + " "
    ui.wait_for(heading)
    screen = ui.screen.display
    y, line = next((j, s) for j, s in enumerate(screen) if heading in s)
    x = line.index(heading)
    w = line.index("┐", x) - x + 1
    h = next(i for i, row in enumerate(screen[y:]) if row[x] == "└") + 1
    assert abs(2*x + w - (2*area[0] + area[2])) <= 2, "dialog not centered over board"
    assert "Click a row to start" in ui.text()
    expected = footprint(area) - footprint((x, y, w, h))
    assert expected
    ui.wait_for_frame("island clipped around " + title, lambda _:
                      not ui.stream.tail and set().union(*map(footprint, ui.stream.placements.values())) == expected)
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


def zoom(binary, output):
    ui = start(binary)
    try:
        ui.send("m")
        ui.wait_for("motion paused")
        origin = island(ui)[0]
        for keys, w, h, raster in [
            ("−", 2, 1, (45, 40)),
            ("+", 3, 1, (63, 56)),
            ("+", 4, 2, (90, 80)),
            ("+", 5, 2, (108, 96)),
            ("+", 6, 3, (135, 120)),
            ("=", 7, 3, (144, 128)),
        ]:
            # Text coordinates can arrive while the previous Kitty frame is still placed.
            before = ui.stream.frames
            if keys == "=":
                ui.send(keys)
            else:
                click_hint(ui, keys, beside="Fit")
            area, image = island(ui, after=before)
            points = cells(ui, area)
            x, y = points[0][0]
            layout = {(x - w // 2 + w * col, y - h // 2 + h * row, w, h)
                      for row in range(9) for col in range(9)}
            assert points == [tuple((x + w * col, y + h * row) for col in range(9))
                              for row in range(9)]
            assert w * 20 <= raster[0] and h * 40 <= raster[1]
            if w == 3:
                assert area == origin
            ui.send("v")
            ui.wait_for("v tiles")
            assert not ui.stream.placements and cells(ui, area) == points
            ui.send("v")
            ui.wait_for_frame("scaled tiles", lambda _: len(ui.stream.placements) == 81)
            assert set(ui.stream.placements.values()) == layout
            assert all(im.size == raster for im in ui.stream.images.values())
            ui.send("v")
            assert island(ui)[1].tobytes() == image.tobytes()
        save(ui, output, "large")
        mouse(ui, 2, *points[6][3])
        ui.wait_for("row 7 · col 4")
        ui.wait_for("1 / 10 flags")
        ui.send("v")
        ui.wait_for("[F]")
        mouse(ui, 2, *points[6][3])
        ui.wait_for("0 / 10 flags")
        ui.send("v")
        ui.wait_for_frame("tiles", lambda _: len(ui.stream.placements) == 81)
        mouse(ui, 2, *points[6][3])
        ui.wait_for("1 / 10 flags")
        ui.send("v")
        island(ui)
        ui.send("n\r")
        ui.wait_for("row 1 · col 1")
        ui.wait_for("0 / 10 flags")
        assert cells(ui, island(ui)[0]) == points
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: shared zoom, keyboard, pointer targets, view cycling and new game")


def zoom_pointer(binary, output):
    ui = start(binary)
    try:
        ui.send("mlllljjjj")
        ui.wait_for("row 5 · col 5")
        area, initial = island(ui)
        x, y = cells(ui, area)[4][4]
        top, header = next((i, line) for i, line in enumerate(ui.screen.display) if "●" in line)
        thumb, fit = header.index("●"), header.index("Fit")

        def wheel(button):
            ui.send(f"\x1b[<{button};{x + 1};{y + 1}M")

        def zoomed(w, h):
            points = cells(ui, island(ui)[0])
            assert points[0][1][0] - points[0][0][0] == w
            assert points[1][0][1] - points[0][0][1] == h
            assert "row 5 · col 5" in ui.text() and "0 / 71 safe cells" in ui.text()

        wheel(64)
        ui.wait_for("4×2")
        zoomed(4, 2)
        before = ui.stream.frames
        wheel(65)
        ui.wait_for("3×1")
        assert island(ui, after=before)[1].tobytes() == initial.tobytes()

        ui.send(f"\x1b[<0;{thumb + 1};{top + 1}M")
        ui.send(f"\x1b[<32;115;{y + 1}M")
        ui.wait_for("7×3")
        zoomed(7, 3)
        ui.send(f"\x1b[<32;{x + 1};{y + 1}M")
        ui.send(f"\x1b[<0;{x + 1};{y + 1}m")
        ui.wait_for("1×1")
        zoomed(1, 1)
        mouse(ui, 0, fit + 1, top)
        ui.wait_for("7×3")
        zoomed(7, 3)
        save(ui, output, "fit")
        large, _ = island(ui)
        ui.resize(80, 24)
        ui.wait_for("3×1")
        island(ui, moved_from=large)
        zoomed(3, 1)
        save(ui, output, "fit-narrow")

        ui.send("v")
        ui.wait_for("v tiles")
        wheel(64)
        ui.wait_for("4×2")
        ui.send("v")
        ui.wait_for_frame("zoomed tiles", lambda _: len(ui.stream.placements) == 72)
        wheel(65)
        ui.wait_for_frame("restored tiles", lambda _: len(ui.stream.placements) == 81)
        assert all(p[2:] == (3, 1) for p in ui.stream.placements.values())
        ui.send("v")
        zoomed(3, 1)
        assert island(ui)[1].tobytes() == initial.tobytes()
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: wheel in each view, slider capture, Fit on resize and unchanged play")


def fit_expert(binary, output):
    ui = start(binary, 80, 24, "expert")
    try:
        ui.send("m=")
        ui.wait_for("1×1")
        (x, y, w, h), _ = island(ui)
        covered = [(i, j) for j, line in enumerate(ui.screen.display)
                   for i, glyph in enumerate(line) if glyph == "■"]
        assert len(covered) == 480
        left, top = covered[0]
        assert covered == [(left + col, top + row) for row in range(16) for col in range(30)]
        assert x <= left and y < top and left + 30 <= x + w and top + 16 < y + h
        last = covered[-1]
        mouse(ui, 2, *last)
        ui.wait_for("row 16 · col 30")
        ui.wait_for("1 / 99 flags")
        save(ui, output, "fit-expert")
        ui.send(":zoomIn\r")
        ui.wait_for("2×1")
        assert "row 16 · col 30" in ui.text()
        ui.send(":zoomReset\r")
        ui.wait_for("1×1")
        assert ui.screen.display[last[1]][last[0]] == "F"
        ui.send("v")
        ui.wait_for("v tiles")
        assert ui.screen.display[top - 1][left:last[0] + 1].split() == ["1", "5", "10", "15", "20", "25", "30"]
        assert ui.screen.display[last[1]][last[0]] == "F"
        ui.send("v")
        ui.wait_for_frame("one-cell Expert tiles", lambda _: len(ui.stream.placements) == 480)
        assert set(ui.stream.placements.values()) == {(x, y, 1, 1) for x, y in covered}
        ui.send("v")
        island(ui)
        mouse(ui, 2, *last)
        ui.wait_for("0 / 99 flags")
        assert "0 / 381 safe cells" in ui.text()
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: whole Expert board, last-cell flag, pan and command reset at 80x24")


def cursors(binary, output):
    ui = start(binary, 80, 24)
    try:
        ui.wait_for("u cursor")
        assert any("u cursor" in line and "row 1" in line for line in ui.screen.display)
        ui.send("mfl llllljjjjj")
        ui.wait_for("row 6 · col 7")
        ui.wait_for("48 / 71 safe cells")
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
            assert "row 6 · col 7" in ui.text() and "1 / 10 flags" in ui.text()
            assert "48 / 71 safe cells" in ui.text()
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
        ui.wait_for("0 / 10 flags")
        ui.send(":zoomIn\r:zoomIn\r")
        ui.wait_for("5×2")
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
        ui.wait_for_frame("wind and flowing water", lambda _: len(g.images) == 1
                          and next(iter(g.images.values())).tobytes() != initial.tobytes())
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
        assert "Ready" in ui.text() and "0 / 71 safe cells" in ui.text()
        mouse(ui, 2, *board[0][0])
        mouse(ui, 0, *board[0][1])
        ui.wait_for("48 / 71 safe cells")
        ui.wait_for("1 / 10 flags")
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
        ui.wait_for_frame("pixel tiles", lambda text: "Playing · Kitty" in text and len(g.placements) == 81)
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
        assert "1 / 10 flags" in ui.text() and "48 / 71 safe cells" in ui.text()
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


def new_game(binary, output):
    ui = start(binary)
    try:
        _, initial = island(ui)
        g = ui.stream
        ui.send("fl ")
        ui.wait_for("48 / 71 safe cells")
        ui.wait_for("1 / 10 flags")
        ui.send("n\r")
        ui.wait_for("Ready")
        assert island(ui)[1].tobytes() != initial.tobytes()
        count = g.frames
        ui.wait_for_frame("new island is animated", lambda _: g.frames >= count + 2)
        assert "1 / 10 flags" not in ui.text() and "row 1 · col 1" in ui.text()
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
                          and "Board controls" in text and g.placements and not g.tail
                          and set(g.placements.values()) != previous)
        click_hint(ui, "Intermediate")
        ui.wait_for("0 / 40 flags")
        island(ui)
        assert "0 / 216 safe cells" in ui.text() and "Ready" in ui.text()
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
        ui.wait_for("48 / 71 safe cells")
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
        assert "1 / 10 flags" in ui.text() and "48 / 71 safe cells" in ui.text()
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: terminal focus, mine click, chain and persistent loss")


def replay(binary, output):
    ui = start(binary)
    try:
        ui.send("mfl ")
        ui.wait_for("motion paused")
        ui.wait_for("48 / 71 safe cells")
        ui.send("jjjjjjl ")
        ui.wait_for("Mine hit")
        _, crater = island(ui)
        click_hint(ui, "r replay", beside="row 7 · col 3")
        ui.wait_for("m pause motion")
        _, replay = island(ui)
        assert replay.tobytes() != crater.tobytes()
        save(ui, output, "replay")
        assert "1 / 10 flags" in ui.text() and "48 / 71 safe cells" in ui.text()
        ui.send("v")
        ui.wait_for("[*]")
        assert not ui.stream.images
        finish(ui)
    finally:
        ui.close()
    print("PASS voxel: paused loss, replay and return to text")


def compact(binary, output):
    ui = start(binary, 60, 20, "expert")
    try:
        ui.send("m")
        ui.wait_for("motion paused")
        before = island(ui)[0]
        ui.resize(42, 15)
        ui.wait_for_frame("compact expert grid", lambda text:
                          "motion paused" in text and not ui.stream.tail
                          and len(ui.stream.placements) == 1
                          and next(iter(ui.stream.placements.values())) != before)
        ui.send("l" * 30 + "j" * 16 + "f")
        ui.wait_for("row 16 · col 30")
        ui.wait_for("1 / 99 flags")
        (x, y, w, h), _ = island(ui)
        assert x + w <= 42 and y + h <= 15
        assert "F" in "\n".join(row[x:x+w] for row in ui.screen.display[y:y+h])
        ui.resize(150, 46)
        ui.wait_for("Expert")
        island(ui)
        assert "row 16 · col 30" in ui.text() and "1 / 99 flags" in ui.text()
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
    for check in (controls, new_game, chain, replay, compact, zoom, zoom_pointer, fit_expert, cursors):
        check(args.binaries["myrsweeper"], args.capture)

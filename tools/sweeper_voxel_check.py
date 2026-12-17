"""Play the voxel build through a PTY using synthetic, seeded boards."""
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


def island(ui):
    g = ui.stream
    ui.wait_for_frame("voxel island", lambda text:
                      "Voxel Island" in text and len(g.placements) == 1 and not g.tail)
    assert len(g.images) == 1
    area, image = g.tiles()[0]
    assert image.width <= 640 and image.height <= 584
    assert g.upload["o"] == "z"
    return area, image


def save(ui, output, name):
    if output:
        capture(ui.screen, output / f"{name}.png", images=ui.stream.tiles())


def click_hint(ui, label):
    ui.wait_for(label)
    y, row = next((y, row) for y, row in enumerate(ui.screen.display) if label in row)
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
    rows = []
    for j in range(y, y + height):
        row = [(i, j) for i in range(x, x + width) if ui.screen.display[j][i] == "■"]
        if row:
            rows.append(row)
    assert len(rows) == 9 and all(len(row) == 9 for row in rows)
    return rows


def finish(ui):
    ui.send("q")
    ui.process.wait(timeout=3)
    ui.read()
    assert not ui.stream.placements and not ui.stream.images


def controls(binary, output):
    ui = start(binary)
    try:
        area, initial = island(ui)
        board = cells(ui, area)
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
        ui.send("n\r")
        ui.wait_for("Ready")
        assert island(ui)[1].tobytes() != resting.tobytes()
        count = g.frames
        ui.wait_for_frame("new island is animated", lambda _: g.frames >= count + 2)
        assert "1 / 10 flags" not in ui.text() and "row 1 · col 1" in ui.text()
        save(ui, output, "new-island")
        ui.resize(166, 58)
        area, _ = island(ui)
        ui.send("n")
        check_dialog(ui, area, "new game")
        ui.resize(94, 32)
        ui.wait_for_frame("resized picker", lambda text: "Click a row to start" in text and "Board controls" in text)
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
    print("PASS voxel: motion, flat cursor, pointer mapping, clues, three views, modal and new seed")


def chain(binary, output):
    ui = start(binary, 108, 34)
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
        _, crater = island(ui)
        save(ui, output, "crater")
        click_hint(ui, "r replay")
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
    print("PASS voxel: terminal focus, mine click, chain, persistent loss and replay")


def compact(binary, output):
    ui = start(binary, 60, 20, "expert")
    try:
        ui.send("m")
        island(ui)
        ui.resize(42, 15)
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
    for check in (controls, chain, compact):
        check(args.binaries["myrsweeper"], args.capture)

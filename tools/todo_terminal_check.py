"""Real terminal workflows against synthetic tasks and isolated files."""
import json
from pathlib import Path
import tempfile
import time
from terminal_gate import arguments
from terminal_check import Session, capture

def command(ui, text):
    ui.send(":" + text + "\r")

def wait_mode(ui, mode):
    end = time.monotonic() + 4
    while time.monotonic() < end:
        ui.read()
        if ui.screen.display[-1].lstrip().startswith(mode + " "):
            return
    raise AssertionError(f"Missing exact mode {mode!r}:\n{ui.text()}")

def legacy_session(**kwargs):
    ui = Session(**kwargs)
    try:
        command(ui, "navigationKeys hl")
        wait_mode(ui, "NORMAL")
        assert "SCREEN · NORMAL" not in ui.text(), ui.text()
        return ui
    except BaseException:
        ui.cleanup()
        raise

def fixture():
    return {"version":1,"tasks":[
        dict(id=1,title="Alpha task",status="todo",priority="normal",project="Home",notes="First record"),
        dict(id=2,title="Beta task",status="doing",priority="high",project="Work",notes="Second record"),
        dict(id=3,title="Gamma task",status="done",priority="low",project="Home",notes="Unselected record"),
    ]}

def multiline_notes(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-todo-notes-") as folder:
        data = Path(folder) / "tasks.json"
        document = fixture()
        document["tasks"] = document["tasks"][:1]
        document["tasks"][0]["notes"] = ""
        data.write_text(json.dumps(document))
        args = ("--data", str(data), "--no-config")
        expected = "\nFirst paragraph\n\n  Second paragraph\n\n"

        def check_spacing(ui):
            rows = ui.screen.display
            first = next(i for i, row in enumerate(rows) if "First paragraph" in row)
            second = next(i for i, row in enumerate(rows) if "Second paragraph" in row)
            assert second == first + 2, ui.text()
            assert rows[second].index("Second paragraph") == rows[first].index("First paragraph") + 2, ui.text()

        ui = legacy_session(width=120, height=38, args=args, binary=binary)
        try:
            ui.send("\r"); ui.wait_for("1 task selected")
            ui.send("jjjji")
            ui.send("\rFirst paragraph\r\r  Second paragraph\r\r")
            ui.send("\x1b"); command(ui, "wq")
            ui.wait_for("First paragraph")
            assert json.loads(data.read_text())["tasks"][0]["notes"] == expected
            check_spacing(ui)
            if output: capture(ui.screen, output / "todo-multiline-notes.png")
        finally:
            ui.close()
        ui = legacy_session(width=120, height=38, args=args, binary=binary)
        try:
            ui.wait_for("First paragraph")
            check_spacing(ui)
            ui.send("\r"); ui.wait_for("1 task selected")
            ui.send("jjjji\x05Tail")
            ui.send("\x1b"); command(ui, "wq")
            assert json.loads(data.read_text())["tasks"][0]["notes"] == expected + "Tail"
        finally:
            ui.close()
    print("PASS: typed blank lines, indentation, save/restart/edit and details spacing")

def run(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-todo-check-") as folder:
        root=Path(folder); data=root/"tasks.json"; config=root/"ui.myr"
        data.write_text(json.dumps(fixture()))
        editor=root/"editor.py"
        editor.write_text("import json,sys\np=sys.argv[-1]\nv=json.load(open(p))\nv['project']='Edited JSON'\nopen(p,'w').write(json.dumps(v))\n")
        import sys, shlex
        env={"EDITOR": f"{shlex.quote(sys.executable)} {shlex.quote(str(editor))}", "VISUAL":""}
        args=("--data",str(data),"--config",str(config))
        ui=legacy_session(width=120,height=38,args=args,binary=binary,env_overrides=env)
        try:
            ui.wait_for("Alpha task")
            ui.send(":unusedCommandDraft")
            ui.wait_for("unusedCommandDraft")
            ui.send("\x1b")
            ui.send(":")
            ui.wait_for("commands")
            assert "unusedCommandDraft" not in ui.text(),ui.text()
            ui.send("\x1b")
            if output: capture(ui.screen,output/"todo.png")
            ui.send("\r"); ui.wait_for("1 task selected")
            ui.send("jjjj")
            before = list(ui.screen.display)
            top = next(i for i, row in enumerate(before) if "edit tasks" in row)
            bottom = top + 28
            ui.send(":")
            assert ui.screen.cursor.y == bottom, ui.text()
            assert ": " in ui.screen.display[bottom], ui.text()
            assert ui.screen.display[top:top + 9] == before[top:top + 9], ui.text()
            if output: capture(ui.screen, output / "todo-form-commands.png")
            ui.send("wq")
            assert ui.screen.cursor.y == bottom, ui.text()
            assert ui.screen.display[top:top + 9] == before[top:top + 9], ui.text()
            ui.send("\x1b")
            assert ui.screen.display[top:bottom + 1] == before[top:bottom + 1], ui.text()
            ui.send("\x1b")
            ui.send("Vje")
            ui.wait_for("2 tasks selected")
            ui.wait_for("Mixed values")
            if output: capture(ui.screen,output/"todo-batch.png")
            # Set status to done; keep priority mixed; explicitly clear project.
            ui.send("ijj\rjj")
            command(ui,"clear")
            ui.send("s")
            ui.wait_for("NORMAL")
            saved=json.loads(data.read_text())["tasks"]
            assert [(t["status"],t["project"],t["priority"]) for t in saved] == [("done","","normal"),("done","","high"),("done","Home","low")],saved
            # Starting a new task, validation failure, then successful save.
            ui.send("n")
            ui.wait_for("new task")
            ui.send("s");ui.wait_for("Title must contain")
            ui.send("iDelta task\x1b")
            command(ui,"w")
            ui.wait_for("Saved 1 task(s)")
            command(ui,"wq")
            assert len(json.loads(data.read_text())["tasks"])==4
            # Clear marks/range, filter to a single task, edit through the JSON editor.
            ui.send("\x1b")
            ui.send("/Delta\r")
            ui.send("\r")
            ui.wait_for("1 task selected")
            ui.send("e")
            ui.wait_for("Edited JSON")
            command(ui,"wq")
            assert json.loads(data.read_text())["tasks"][-1]["project"]=="Edited JSON"
            # Unsaved edit -> quit prompt -> cancel -> discard and quit.
            ui.send("\r")
            ui.wait_for("1 task selected")
            command(ui,"clear")
            ui.send("q");ui.wait_for("Save this task draft")
            ui.send("\x1b");ui.wait_for("1 task selected")
            ui.send("q");ui.wait_for("Save this task draft")
            ui.send("j\r")
        finally:
            ui.close()
        ui=legacy_session(width=80,height=24,args=args,binary=binary)
        try:
            ui.wait_for("Delta task")
            ui.send("?");ui.wait_for("help");ui.send("\x1b")
            ui.send("Vje");ui.wait_for("2 tasks selected")
            if output:capture(ui.screen,output/"todo-narrow.png")
            ui.send("\x1b")
            command(ui,"q!")
        finally:
            ui.close()
        ui=legacy_session(width=100,height=30,args=args,binary=binary)
        try:
            ui.send("/Delta\r")
            ui.send("\r")
            ui.wait_for("1 task selected")
            ui.send("jjjiX")
            ui.send("\x03")
            ui.wait_for("Save this task draft")
            ui.send("\r")
        finally:
            ui.close()
        saved_project=json.loads(data.read_text())["tasks"][-1]["project"]
        assert saved_project=="Edited JSONX",saved_project
    print("PASS: batch patches, create/validate/save, JSON editing, unsaved save/cancel/discard, Ctrl-c in Insert, reload, empty reopened commands, pane-footer command overlay, help, narrow layout")

def confirmations(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-todo-decisions-") as folder:
        data = Path(folder) / "tasks.json"
        expected = fixture()
        original = json.dumps(expected)
        data.write_text(original)
        ui = legacy_session(width=120, height=38, binary=binary,
                            args=("--data", str(data), "--no-config"))
        prompt = "Save this task draft"

        def click(label):
            y, row = next((i, line) for i, line in enumerate(ui.screen.display) if label in line)
            x = row.index(label) + 1
            ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")

        def choose(label):
            click(label)
            if prompt in ui.text():
                ui.send("\r")
            assert prompt not in ui.text(), ui.text()

        def edit(suffix):
            ui.send("\r")
            ui.wait_for("1 task selected")
            ui.send("i\x05" + suffix)
            ui.send("\x1b")
            ui.wait_for("Alpha task" + suffix)

        try:
            for name, pointer in [("unsaved", False), ("unsaved", True), ("edit tasks", False)]:
                command(ui, "panes")
                if name == "unsaved" and not pointer:
                    ui.wait_for("In layout")
                ui.send("/\x15" + name + "\r")
                if pointer and "unsaved changes" in ui.text():
                    click("unsaved changes")
                    assert prompt not in ui.text(), ui.text()
                if not pointer or "unsaved changes" in ui.text():
                    ui.send("\r")
                assert prompt not in ui.text(), ui.text()
                assert "Select tasks and press" not in ui.text(), ui.text()
                ui.send("\x1b")
                assert prompt not in ui.text(), ui.text()
                assert "edit tasks" not in ui.text(), ui.text()
                assert data.read_text() == original

            edit(" temporary")
            ui.send("q")
            ui.wait_for(prompt)
            ui.send("j")
            choose("Keep editing")
            ui.wait_for("Alpha task temporary")
            ui.send("\x1b")
            ui.wait_for(prompt)
            choose("Discard changes")
            assert "1 task selected" not in ui.text(), ui.text()
            assert data.read_text() == original

            edit(" retained")
            ui.send("q")
            ui.wait_for(prompt)
            if output:
                capture(ui.screen, output / "todo-reopened-confirmation.png")
            ui.send("\r")
            ui.process.wait(timeout=3)
            expected["tasks"][0]["title"] = "Alpha task retained"
            assert json.loads(data.read_text()) == expected
            ui.close()
        finally:
            ui.cleanup()
    print("PASS: guarded chooser, pointer cancel/discard, fresh save selection and persisted tasks")

def marked_rows(binary, output):
    for monochrome in [False, True]:
        with tempfile.TemporaryDirectory(prefix="myr-todo-selection-") as folder:
            data = Path(folder) / "tasks.json"
            original = json.dumps(fixture())
            data.write_text(original)
            ui = legacy_session(
                width=120, height=32, binary=binary,
                args=("--data", str(data), "--no-config"),
                env_overrides={"NO_COLOR": "1"} if monochrome else {},
            )
            try:
                ui.send("j j gg")
                for focused in [True, False]:
                    if not focused:
                        ui.send("d")
                    right = next(x for x, cell in ui.screen.buffer[2].items() if cell.data == "┐")
                    unmarked = next(y for y, text in enumerate(ui.screen.display) if "Alpha task" in text[:right])
                    for task in fixture()["tasks"][1:]:
                        y = next(y for y, text in enumerate(ui.screen.display) if task["title"] in text[:right])
                        text = ui.screen.display[y][:right]
                        cells = [ui.screen.buffer[y][text.index(task[key])] for key in ["title", "status", "priority", "project"]]
                        assert len({(cell.fg, cell.bg, cell.reverse) for cell in cells}) == 1
                        assert all(not cell.bold for cell in cells), "Marks add bold"
                        start = text.index(task["title"])
                        end = text.index(task["project"]) + len(task["project"])
                        for x in range(start, end):
                            cell = ui.screen.buffer[y][x]
                            assert cell.bg == cells[0].bg
                            assert cell.reverse == monochrome, ("Selection inversion", monochrome, x, y, cell)
                        if not focused:
                            unmarked_cell = ui.screen.buffer[unmarked][start]
                            assert (cells[0].bg, cells[0].reverse) != (unmarked_cell.bg, unmarked_cell.reverse)
                assert "✓" not in ui.text() and "›" not in ui.text()
                if output:
                    capture(ui.screen, output / ("selection-mono.png" if monochrome else "selection-color.png"))
                ui.send("te")
                ui.wait_for("2 tasks selected")
                ui.send("\x1b")
                assert data.read_text() == original
            finally:
                ui.close()
    print("PASS: full-row selection with/without NO_COLOR, focus changes, batch targets and unchanged data")


def clipboard(binary, output):
    import base64
    import re
    with tempfile.TemporaryDirectory(prefix="myr-todo-copy-") as folder:
        data = Path(folder) / "tasks.json"
        original = json.dumps(fixture())
        data.write_text(original)
        ui = legacy_session(width=120, height=38, args=("--data", str(data), "--no-config"), binary=binary)
        chunks = []
        feed = ui.stream.feed
        def record(value):
            chunks.append(value)
            feed(value)
        ui.stream.feed = record
        def copied():
            values = re.findall(r"\x1b\]52;c;([A-Za-z0-9+/=]*)(?:\x07|\x1b\\)", "".join(chunks))
            assert values, "No clipboard write received"
            return base64.b64decode(values[-1]).decode()
        alpha = "Alpha task\ttodo\tnormal\tHome"
        beta = "Beta task\tdoing\thigh\tWork"
        try:
            ui.send("y")
            assert copied() == alpha, copied()
            ui.send("j")
            command(ui, "yank")
            assert copied() == beta, copied()
            ui.send("k j y")
            selected = "Alpha task\ttodo\tnormal\tHome\nBeta task\tdoing\thigh\tWork"
            assert copied() == selected, copied()
            ui.send("/Gamma\ry")
            assert copied() == selected, copied()
            ui.send("\x1b")
            ui.send("y")
            assert copied() == "Gamma task\tdone\tlow\tHome", copied()
            ui.send("/\x15\rggd")
            command(ui, "yank")
            assert copied() == "Alpha task\n\ntodo · normal priority\nHome\n\nFirst record", copied()
            ui.send("t")
            ui.send("y")
            assert copied() == alpha, copied()
        finally:
            ui.close()
        assert data.read_text() == original, "Copying must not modify task data"
    print("PASS: pane yank, selected/hidden rows, scoped command, terminal clipboard and unchanged data")

def yank_highlight(binary, output):
    import base64
    import copy
    import os
    import re
    import pyte
    with tempfile.TemporaryDirectory(prefix="myr-todo-highlight-") as folder:
        root = Path(folder)
        data, config = root / "tasks.json", root / "ui.myr"
        original = json.dumps(fixture())
        data.write_text(original)
        config.write_text("app {navigationKeys: 'hl'}")
        ui = legacy_session(width=120, height=38, args=("--data", str(data), "--config", str(config)), binary=binary)
        chunks = []
        feed = ui.stream.feed
        def record(value):
            chunks.append(value)
            feed(value)
        ui.stream.feed = record
        def cells(screen):
            return tuple(tuple(screen.buffer[y][x] for x in range(screen.columns)) for y in range(screen.lines))
        def highlight(ids, name):
            baseline = cells(ui.screen)
            expected = set()
            right = next(x for x, cell in enumerate(baseline[2]) if cell.data == "┐")
            for task in fixture()["tasks"]:
                if task["id"] not in ids:
                    continue
                y = next(y for y, row in enumerate(baseline) if task["title"] in "".join(c.data for c in row[:right]))
                line = "".join(c.data for c in baseline[y][:right])
                for key in ["title", "status", "priority", "project"]:
                    left = line.index(task[key])
                    expected.update((x, y) for x in range(left, left + len(task[key])))
            # A slow reader can receive the highlight and its expiry in one PTY read.
            visible = copy.deepcopy(ui.screen)
            chunks.clear()
            ui.send("y")
            end = "\x1b[?2026l"
            expected_frames = 2 if expected else 1
            deadline = time.monotonic() + 3
            while "".join(chunks).count(end) < expected_frames and time.monotonic() < deadline:
                ui.read(0.05)
            ui.read(0.15)
            raw = "".join(chunks)
            starts, ends = raw.count("\x1b[?2026h"), raw.count(end)
            assert starts == ends == expected_frames, (name, "unexpected yank frame count", starts, ends, expected_frames)
            pyte.Stream(visible).feed(raw.partition(end)[0])
            current = cells(visible)
            changed = {
                (x, y) for y, row in enumerate(current)
                for x, cell in enumerate(row) if cell != baseline[y][x]
            }
            assert changed == expected, (changed - expected, expected - changed)
            for x, y in changed:
                before, after = baseline[y][x], current[y][x]
                assert after.data == before.data, "Yank changed text or borders"
                assert after.fg != before.fg and after.bg != before.bg
            assert cells(ui.screen) == baseline, "Yank left styling artifacts"
            if output and expected:
                capture(visible, output / f"todo-yank-{name}.png")
        try:
            ui.wait_for("Alpha task")
            ui.read(0.2)
            highlight([1], "focused")
            ui.send(" j")
            highlight([1], "marked")
            ui.send("/Gamma\r")
            highlight([], "hidden")
            ui.send("\x1b")
            highlight([3], "filtered")
            ui.send("/\x15\rgg")
            os.write(ui.master, b"y")
            ui.read(0.04)
            ui.send("j")
            ui.wait_for("Second record")
            ui.read(0.3)
            copied = re.findall(r"\x1b\]52;c;([A-Za-z0-9+/=]*)(?:\x07|\x1b\\)", "".join(chunks))
            assert copied and "Alpha task\ttodo" in base64.b64decode(copied[-1]).decode()
            chunks.clear()
            ui.read(0.3)
            assert not chunks, "Highlight kept redrawing after expiry"
            if output: capture(ui.screen, output / "todo-yank-restored.png")
        finally:
            ui.close()
        assert data.read_text() == original
    print("PASS: copied-cell highlight, marked/hidden/filtered rows, unchanged chrome, clipboard, expiry, idle and input")

def floating_overlay(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-todo-overlay-") as folder:
        root = Path(folder)
        data, config = root / "tasks.json", root / "ui.myr"
        original = json.dumps(fixture())
        data.write_text(original)
        config.write_text("app {navigationKeys: 'hl'}")
        ui = legacy_session(width=120, height=38, args=("--data", str(data), "--config", str(config)), binary=binary)
        def cells():
            return tuple(tuple(ui.screen.buffer[y][x] for x in range(ui.screen.columns)) for y in range(ui.screen.lines))
        def check_float(title, name, deferred=False):
            rows = ui.screen.display
            top = next(y for y, row in enumerate(rows) if title in row and "┌" in row)
            left = rows[top].index("┌")
            right = rows[top].index("┐", left)
            bottom = next(y for y in range(top + 1, len(rows)) if rows[y][left] == "└")
            dimmed = cells()
            if output: capture(ui.screen, output / f"todo-overlay-{name}.png")
            config.write_text("app {navigationKeys: 'hl', floatingOverlay: false}")
            if deferred:
                ui.read(0.6)
                assert cells() == dimmed, "Theme preview must defer configuration reload"
                ui.send("\x1b")
                ui.read(0.3)
                command(ui, "theme")
                ui.wait_for(title)
            ui.wait_for_frame("undimmed floating backdrop", lambda _: cells() != dimmed)
            plain = cells()
            changed = set()
            for y, row in enumerate(dimmed):
                for x, cell in enumerate(row):
                    assert cell.data == plain[y][x].data, "Overlay changed content or geometry"
                    if left <= x <= right and top <= y <= bottom:
                        assert cell == plain[y][x], "Overlay dimmed the floating pane"
                    elif cell != plain[y][x]:
                        changed.add((x,y))
            assert changed, "Missing floating overlay"
            assert any(y < top for x,y in changed), "Screen header was not dimmed"
            config.write_text("app {navigationKeys: 'hl', floatingOverlay: true}")
            if deferred:
                ui.read(0.6)
                assert cells() == plain, "Theme preview must defer configuration reload"
                ui.send("\x1b")
                ui.read(0.3)
                command(ui, "theme")
                ui.wait_for(title)
            ui.wait_for_frame("original floating backdrop and pane", lambda _: cells() == dimmed)
        try:
            ui.wait_for("Alpha task")
            normal = cells()
            if output: capture(ui.screen, output / "todo-overlay-before.png")
            ui.send("\r")
            ui.wait_for("1 task selected")
            check_float("edit tasks", "form")
            ui.send("\x1b")
            assert cells() == normal, "Closing a floating form left the background dimmed"
            command(ui, "theme")
            ui.wait_for("Themes")
            check_float("Themes", "themes", deferred=True)
            ui.send("\x1b")
            assert cells() == normal, "Closing framework float left the background dimmed"
            if output: capture(ui.screen, output / "todo-overlay-restored.png")
        finally:
            ui.close()
        assert data.read_text() == original
    print("PASS: floating form/framework overlay, unchanged foreground, live override, exact restoration and data")

def sort_overlay(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-todo-sort-") as folder:
        root = Path(folder)
        data, config = root / "tasks.json", root / "ui.myr"
        original = json.dumps(fixture())
        data.write_text(original)
        config.write_text("app {navigationKeys: 'hl'}")
        ui = legacy_session(width=120, height=38, args=("--data", str(data), "--config", str(config)), binary=binary)
        def cells():
            return tuple(tuple(ui.screen.buffer[y][x] for x in range(ui.screen.columns)) for y in range(ui.screen.lines))
        def bounds():
            rows = ui.screen.display
            top = next(y for y, row in enumerate(rows) if " sort " in row and "┌" in row)
            left, right = rows[top].index("┌"), rows[top].index("┐")
            bottom = next(y for y in range(top + 1, len(rows)) if rows[y][left] == "└")
            assert left == (ui.screen.columns - 64) // 2, ui.text()
            assert top == (ui.screen.lines - 13) // 2, ui.text()
            return left, top, right, bottom
        def click(x, y):
            ui.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")
        try:
            ui.wait_for("Alpha task")
            normal = cells()
            ui.send("s")
            ui.wait_for("Task ↑ · ascending")
            left, top, right, bottom = bounds()
            dimmed = cells()
            if output: capture(ui.screen, output / "todo-sort-overlay.png")
            config.write_text("app {navigationKeys: 'hl', floatingOverlay:false}")
            ui.wait_for_frame("undimmed sort backdrop", lambda _: cells() != dimmed)
            plain = cells()
            changed = set()
            for y, row in enumerate(dimmed):
                for x, cell in enumerate(row):
                    assert cell.data == plain[y][x].data, "Backdrop altered content"
                    if left <= x <= right and top <= y <= bottom:
                        assert cell == plain[y][x], "Sort picker was dimmed"
                    elif cell != plain[y][x]:
                        changed.add((x,y))
            assert any(x > right for x,y in changed), "Details pane was not dimmed"
            assert any(y < top for x,y in changed), "Header was not dimmed"
            config.write_text("app {navigationKeys: 'hl', floatingOverlay:true}")
            ui.wait_for_frame("original sort backdrop and picker", lambda _: cells() == dimmed)
            # Parent buttons, pane switching, and background clicks stay beneath the picker.
            click(100, 5)
            ui.send("\tn")
            assert cells() == dimmed, "Input leaked to the background"
            ui.send("/Priority")
            assert ui.screen.cursor.y == bottom, ui.text()
            ui.send("\x1b")
            ui.send("\x1b")
            assert cells() == normal, "Closing sort left a backdrop or changed the table\n" + ui.text()
            # Keyboard accept and a click over the neighboring pane both reach the picker.
            ui.send("sj\r")
            ui.wait_for("Sort: Task ↓")
            ui.send("s")
            left, top, right, bottom = bounds()
            click(right - 2, top + 2)
            ui.send("\r")
            ui.wait_for("Sort: Task ↑")
            assert cells() == normal, "Mouse sort failed or changed pane focus"
            ui.send("s")
            ui.resize(80, 24)
            ui.read(0.3)
            bounds()
            if output: capture(ui.screen, output / "todo-sort-overlay-narrow.png")
            ui.send("\x1b")
            assert "ascending" not in ui.text(), ui.text()
        finally:
            ui.send("\x1b")
            ui.send("\x1b")
            ui.close()
        assert data.read_text() == original
    print("PASS: screen-centered sort, backdrop override/restoration, keyboard/filter/mouse containment and resize")

def hints(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-todo-hints-") as folder:
        data = Path(folder) / "tasks.json"
        data.write_text(json.dumps(fixture()))
        ui = Session(width=120, height=38, binary=binary, env_overrides={"NO_COLOR": "1"},
                     args=("--data", str(data), "--no-config"))

        def footer(mode, *expected):
            wait_mode(ui, mode)
            line = ui.screen.display[-1]
            for hint in expected:
                assert hint in line, ui.text()
            if not any(hint.startswith("Space mark") for hint in expected):
                assert "Space mark" not in line and "e edit selected" not in line, ui.text()

        try:
            footer("PANE · NORMAL", "Space mark", "e edit selected", "n new")
            ui.send("L")
            footer("PANE · NORMAL", "y copy details", "t tasks")
            ui.send("H")
            footer("PANE · NORMAL", "Space mark", "e edit selected")
            command(ui, "navigationKeys escapeEnter")
            footer("SCREEN · NORMAL", "Enter use pane")
            assert ui.screen.display[2].startswith("╔"), ui.text()
            assert not any("▐" in line and "Alpha task" in line for line in ui.screen.display)
            ui.send("l\r")
            footer("PANE · NORMAL", "y copy details", "t tasks")
            ui.send("?")
            ui.wait_for("Scroll down")
            footer("PANE · NORMAL", "/ filter help")
            ui.send("\x1b")
            ui.send(":edit")
            footer("PANE · COMMAND", "Enter run")
            assert "Edit selected tasks" not in ui.text(), ui.text()
            ui.send("\x1b")
            ui.send("t")
            footer("PANE · NORMAL", "Space mark", "e edit selected", "n new")
            assert any("▐" in line and "Alpha task" in line for line in ui.screen.display)
            ui.send("s")
            footer("PANE · NORMAL", "Enter apply sort")
            ui.send("\x1b")
            ui.send("/no-such-task")
            ui.wait_for("No matching rows")
            footer("PANE · FILTER", "Enter apply filter", "Esc cancel")
            ui.send("\r")
            footer("PANE · NORMAL", "n new")
            ui.send("/\x05\x15\r")
            ui.wait_for("Alpha task")
            ui.send("V")
            footer("PANE · VISUAL", "Space mark range", "e edit selected")
            ui.send("\x1b")
            ui.send(":edit")
            ui.wait_for("Edit selected tasks")
            ui.send("\r")
            ui.wait_for("1 task selected")
            footer("PANE · NORMAL", "i edit field", "s save and close", ":w save")
            ui.send("i\x05!")
            footer("PANE · INSERT", "Esc leave input")
            ui.send("\x1b")
            ui.send(":w")
            footer("PANE · COMMAND", "Enter run")
            ui.send("\r")
            ui.wait_for("Saved 1 task(s)")
            ui.send("i\x05Z")
            ui.wait_for("Alpha task!Z")
            assert "Saved 1 task(s)" not in ui.text(), ui.text()
            if output:
                capture(ui.screen, output / "todo-hints-dirty.png")
            ui.send("\x1b")
            ui.send("\x1b")
            ui.wait_for("Save this task draft")
            footer("PANE · NORMAL", "Enter choose", "Esc keep editing")
            ui.send("\x1b")
            ui.wait_for("Alpha task!Z")
            command(ui, "resetField")
            assert "Saved 1 task(s)" not in ui.text(), ui.text()
            ui.send("\x1b")
            footer("PANE · NORMAL", "Space mark")
            command(ui, "navigationKeys hl")
            footer("NORMAL", "Space mark", "n new")
            assert json.loads(data.read_text())["tasks"][0]["title"] == "Alpha task!"
        finally:
            ui.close()
    print("PASS: contextual hints, monochrome focus, commands, save notice expiry and profile switch")


def navigation(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-todo-navigation-") as folder:
        root = Path(folder)
        data, config = root / "tasks.json", root / "ui.myr"
        data.write_text(json.dumps(fixture()))
        config.write_text("// Keep this preference\napp {theme:'catppuccin-mocha'}\n")
        args = ("--data", str(data), "--config", str(config))
        ui = Session(width=120, height=38, args=args, binary=binary)
        try:
            wait_mode(ui, "PANE · NORMAL")
            command(ui, "navigationKeys escapeEnter")
            wait_mode(ui, "SCREEN · NORMAL")
            if output: capture(ui.screen, output / "todo-navigation-screen.png")
            ui.send("\x1b")
            wait_mode(ui, "SCREEN · NORMAL")
            assert ui.process.poll() is None
            ui.send("l\r")
            wait_mode(ui, "PANE · NORMAL")
            assert "1 task selected" not in ui.text(), ui.text()
            ui.send("\x1b")
            wait_mode(ui, "SCREEN · NORMAL")
            ui.send("h\r")
            wait_mode(ui, "PANE · NORMAL")
            if output: capture(ui.screen, output / "todo-navigation-entered.png")
            ui.send("l")
            assert "1 task selected" not in ui.text(), "l still activated a task"
            ui.send(" ")
            ui.wait_for("1 marked")
            ui.send("\x1b")
            wait_mode(ui, "SCREEN · NORMAL")
            ui.send("lh\r")
            ui.wait_for("1 marked")
            ui.send("e")
            ui.wait_for("1 task selected")
            ui.send("\x1b")
            wait_mode(ui, "PANE · NORMAL")
            assert "edit tasks" not in ui.text(), ui.text()
            command(ui,"theme")
            ui.wait_for("Palette")
            ui.send("\x1b")
            wait_mode(ui, "PANE · NORMAL")
            ui.send("\x1b")
            wait_mode(ui, "SCREEN · NORMAL")
            # A click directly enters the details widget; no extra Enter is needed.
            ui.send("\x1b[<0;105;8M\x1b[<0;105;8m")
            wait_mode(ui, "PANE · NORMAL")
            ui.send("\x1b")
            ui.send("h\rgg\r")
            ui.wait_for("1 task selected")
            ui.send("i\x05hl")
            wait_mode(ui, "PANE · INSERT")
            config.write_text("// Keep this preference\napp {theme:'catppuccin-mocha', navigationKeys:'hl'}\n")
            ui.read(0.7)
            assert "PANE · INSERT" in ui.text(), "Reload interrupted input"
            ui.send("\x1b")
            wait_mode(ui, "PANE · NORMAL")
            ui.send("\x1b")
            ui.wait_for("Save this task draft")
            if output: capture(ui.screen, output / "todo-navigation-unsaved.png")
            ui.send("\x1b")
            ui.wait_for("1 task selected")
            assert "hl" in ui.text(), "Cancel lost the field draft"
            command(ui,"wq")
            wait_mode(ui, "NORMAL")
            assert "SCREEN · NORMAL" not in ui.text(), ui.text()
            assert json.loads(data.read_text())["tasks"][0]["title"] == "Alpha taskhl"
            # Existing h/l profile still activates immediately, and switching persists.
            ui.send("l")
            ui.wait_for("1 task selected")
            ui.send("\x1b")
            command(ui,"navigationKeys escapeEnter")
            wait_mode(ui, "SCREEN · NORMAL")
            saved = config.read_text()
            assert "Keep this preference" in saved and "theme:'catppuccin-mocha'" in saved
            assert 'navigationKeys:"escapeEnter"' in saved, saved
            command(ui,"q!")
            ui.process.wait(timeout=3)
            ui.close()
        finally:
            ui.cleanup()
        ui = Session(width=80,height=24,args=args,binary=binary)
        try:
            wait_mode(ui, "SCREEN · NORMAL")
            ui.send("\r")
            wait_mode(ui, "PANE · NORMAL")
            assert "1 task selected" not in ui.text()
            ui.send("s")
            ui.wait_for("ascending")
            ui.send("\x1b")
            wait_mode(ui, "PANE · NORMAL")
            ui.send("\x1b")
            wait_mode(ui, "SCREEN · NORMAL")
            if output: capture(ui.screen, output / "todo-navigation-narrow.png")
            command(ui,"navigationKeys")
            wait_mode(ui, "NORMAL")
            assert 'navigationKeys:"hl"' in config.read_text()
            assert "SCREEN · NORMAL" not in ui.text()
            ui.close()
        finally:
            ui.cleanup()
    print("PASS: screen/pane navigation, enter versus activation, retained marks, direct mouse, float return, draft guard, deferred reload, persisted switching and narrow sort")

if __name__=="__main__":
    checks = dict(navigation=navigation, hints=hints, workflow=run, confirmations=confirmations, multiline=multiline_notes,
        clipboard=clipboard, selection=marked_rows, yank=yank_highlight, overlay=floating_overlay, sort=sort_overlay)
    args = arguments("myr-todo", checks=list(checks))
    for name in args.only or checks:
        checks[name](args.binaries["myr-todo"], args.capture)

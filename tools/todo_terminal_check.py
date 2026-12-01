"""Real terminal workflows against synthetic tasks and isolated files."""
import argparse
import json
from pathlib import Path
import tempfile
from terminal_check import ROOT, Session, capture

BINARY=ROOT / "target/debug/myr-todo"

def command(ui, text):
    ui.send(":" + text + "\r")

def fixture():
    return {"version":1,"tasks":[
        dict(id=1,title="Alpha task",status="todo",priority="normal",project="Home",notes="First record"),
        dict(id=2,title="Beta task",status="doing",priority="high",project="Work",notes="Second record"),
        dict(id=3,title="Gamma task",status="done",priority="low",project="Home",notes="Unselected record"),
    ]}

def multiline_notes(output=None):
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

        ui = Session(width=120, height=38, args=args, binary=BINARY)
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
        ui = Session(width=120, height=38, args=args, binary=BINARY)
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

def run(output=None):
    with tempfile.TemporaryDirectory(prefix="myr-todo-check-") as folder:
        root=Path(folder); data=root/"tasks.json"; config=root/"ui.myr"
        data.write_text(json.dumps(fixture()))
        editor=root/"editor.py"
        editor.write_text("import json,sys\np=sys.argv[-1]\nv=json.load(open(p))\nv['project']='Edited JSON'\nopen(p,'w').write(json.dumps(v))\n")
        import sys, shlex
        env={"EDITOR": f"{shlex.quote(sys.executable)} {shlex.quote(str(editor))}", "VISUAL":""}
        args=("--data",str(data),"--config",str(config))
        ui=Session(width=120,height=38,args=args,binary=BINARY,env_overrides=env)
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
        ui=Session(width=80,height=24,args=args,binary=BINARY)
        try:
            ui.wait_for("Delta task")
            ui.send("?");ui.wait_for("help");ui.send("\x1b")
            ui.send("Vje");ui.wait_for("2 tasks selected")
            if output:capture(ui.screen,output/"todo-narrow.png")
            ui.send("\x1b")
            command(ui,"q!")
        finally:
            ui.close()
        ui=Session(width=100,height=30,args=args,binary=BINARY)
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

def clipboard(output=None):
    import base64
    import re
    with tempfile.TemporaryDirectory(prefix="myr-todo-copy-") as folder:
        data = Path(folder) / "tasks.json"
        original = json.dumps(fixture())
        data.write_text(original)
        ui = Session(width=120, height=38, args=("--data", str(data), "--no-config"), binary=BINARY)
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
        all_rows = "Alpha task\ttodo\tnormal\tHome\nBeta task\tdoing\thigh\tWork\nGamma task\tdone\tlow\tHome"
        try:
            ui.send("y")
            assert copied() == all_rows, copied()
            ui.send(" j y")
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
            assert copied() == all_rows, copied()
        finally:
            ui.close()
        assert data.read_text() == original, "Copying must not modify task data"
    print("PASS: pane yank, selected/hidden rows, scoped command, terminal clipboard and unchanged data")

def yank_animation(output=None):
    import base64
    import copy
    import os
    import re
    import time
    with tempfile.TemporaryDirectory(prefix="myr-todo-animation-") as folder:
        root = Path(folder)
        data, config = root / "tasks.json", root / "ui.myr"
        original = json.dumps(fixture())
        data.write_text(original)
        config.write_text("app {}")
        ui = Session(width=120, height=38, args=("--data", str(data), "--config", str(config)), binary=BINARY)
        chunks = []
        feed = ui.stream.feed
        def record(value):
            chunks.append(value)
            feed(value)
        ui.stream.feed = record
        def cells():
            return tuple(tuple(ui.screen.buffer[y][x] for x in range(ui.screen.columns)) for y in range(ui.screen.lines))
        try:
            ui.wait_for("Alpha task")
            ui.read(0.2)
            baseline = cells()
            right = next(x for x, cell in enumerate(baseline[2]) if cell.data == "┐")
            os.write(ui.master, b"y")
            start = time.monotonic()
            frames = []
            captured = {}
            while time.monotonic() - start < 0.85:
                ui.read(0.02)
                frame = cells()
                frames.append(frame)
                # Adjacent details and screen chrome never participate in the effect.
                assert tuple(row[right+1:] for row in frame) == tuple(row[right+1:] for row in baseline)
                elapsed = time.monotonic() - start
                for name, at in [("contract", 0.05), ("center", 0.11), ("expand", 0.185), ("fill", 0.255)]:
                    if output and elapsed >= at and name not in captured:
                        captured[name] = copy.deepcopy(ui.screen)
            assert any(frame != baseline for frame in frames), "No animation frames"
            assert cells() == baseline, "Yank left drawing artifacts"
            copied = re.findall(r"\x1b\]52;c;([A-Za-z0-9+/=]*)(?:\x07|\x1b\\)", "".join(chunks))
            assert copied and "Alpha task\ttodo" in base64.b64decode(copied[-1]).decode()
            chunks.clear()
            ui.read(0.3)
            assert not chunks, "Animation kept redrawing after completion"
            for name, screen in captured.items():
                capture(screen, output / f"todo-yank-{name}.png")
            config.write_text("app { animations: false }")
            ui.read(0.6)
            baseline = cells()
            os.write(ui.master, b"y")
            for _ in range(14):
                ui.read(0.05)
                assert cells() == baseline, "User override did not disable animation"
            # Enabled effects do not delay navigation, even during the contracting phase.
            config.write_text("app { animations: true }")
            ui.read(0.6)
            os.write(ui.master, b"y")
            ui.read(0.08)
            ui.send("j")
            ui.wait_for("Second record")
            ui.read(0.6)
            assert "Beta task" in ui.text()
            if output: capture(ui.screen, output / "todo-yank-restored.png")
        finally:
            ui.close()
        assert data.read_text() == original
    print("PASS: yank animation, pane clipping, clipboard, restoration, idle output, live disable and responsive input")

if __name__=="__main__":
    parser=argparse.ArgumentParser();parser.add_argument("--capture",type=Path)
    args=parser.parse_args()
    if args.capture:args.capture.mkdir(parents=True,exist_ok=True)
    run(args.capture)
    multiline_notes(args.capture)
    clipboard(args.capture)
    yank_animation(args.capture)

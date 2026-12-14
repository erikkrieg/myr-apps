"""Exercise Paint through a real PTY with a disposable configuration and drawing."""
from pathlib import Path
import tempfile
from terminal_gate import arguments
from terminal_check import Session as TerminalSession, capture


class Session(TerminalSession):
    def __init__(self, *args, **kwargs):
        self.documents = tempfile.TemporaryDirectory(prefix='myr-paint-documents-')
        arguments = kwargs.pop('args', ('--demo', '--no-config'))
        try:
            super().__init__(*args, args=(*arguments, '--documents-dir', self.documents.name), **kwargs)
        except BaseException:
            self.documents.cleanup()
            raise

    def close(self):
        try:
            super().close()
        finally:
            self.documents.cleanup()


def mouse(ui, code, x, y, release=False):
    ui.send(f'\x1b[<{code};{x+1};{y+1}{"m" if release else "M"}')


def cursor(ui):
    row = next(y for y, line in enumerate(ui.screen.display) if '[]' in line and 'Pencil' not in line)
    return ui.screen.display[row].index('[]'), row


def close(ui):
    try:
        if ui.process.poll() is None:
            ui.send('\x1b\x1b:q!\r')
    finally:
        ui.close()


def check(binary, output):
    with tempfile.TemporaryDirectory(prefix='myr-paint-check-') as folder:
        config = Path(folder) / 'ui.myr'
        config.write_text('')
        ui = Session(width=140, height=36, binary=binary, args=('--config', str(config)))
        try:
            ui.wait_for('0 painted')
            x, y = cursor(ui)
            ui.send('t')
            mouse(ui, 0, x, y)
            mouse(ui, 32, x+12, y)
            mouse(ui, 32, 135, 16)
            mouse(ui, 0, 135, 16, release=True)
            ui.wait_for('7 painted · undo 1')
            assert ui.screen.buffer[y][x+4].bg == 'ee6464'
            mouse(ui, 32, x+12, y+1)
            mouse(ui, 0, x+12, y+1, release=True)
            ui.wait_for('7 painted · undo 1')
            ui.send('u')
            ui.wait_for('0 painted · undo 0 · redo 1')
            ui.send('\x12')
            ui.wait_for('7 painted · undo 1')
            ui.send('eH')
            ui.wait_for('6 painted · undo 2')
            ui.send('udajcJ')
            ui.wait_for('Gold')
            ui.wait_for('8 painted · undo 2')
            for label, expected in [('Eraser', 'Eraser · Gold'), ('Pencil', 'Pencil · Gold'), ('Mint', 'Pencil · Mint')]:
                row = next(y for y, line in enumerate(ui.screen.display) if label in line and y > 2)
                column = ui.screen.display[row].index(label)
                mouse(ui, 0, column, row)
                mouse(ui, 0, column, row, release=True)
                ui.wait_for(expected)
            ui.send('c')
            # A release lost during terminal focus change ends, rather than extends, the stroke.
            x, y = cursor(ui)
            mouse(ui, 0, x+2, y)
            ui.send('\x1b[O')
            ui.wait_for('9 painted · undo 3')
            mouse(ui, 32, x+8, y)
            mouse(ui, 0, x+8, y, release=True)
            ui.wait_for('9 painted · undo 3')
            ui.send('?')
            ui.wait_for('Paint right')
            ui.send('\x1b')
            ui.send(':theme\r')
            ui.wait_for('Palette')
            ui.send('j\x1b')
            ui.wait_for('9 painted · undo 3')
            config.write_text("app {theme:'paper'} pane canvas {title:'drawing'}")
            ui.wait_for('drawing')
            ui.wait_for('9 painted · undo 3')
            # The image retains its RGB colors after the UI theme changes.
            assert any(
                c.bg == 'ee6464' for row in ui.screen.buffer.values() for c in row.values())
            ui.resize(48, 19)
            ui.wait_for('drawing')
            ui.send('99l99j ')
            ui.wait_for('col 48 · row 24')
            if output:
                capture(ui.screen, output / 'myr-paint-narrow.png')
            ui.send('a')
            ui.wait_for('Coral')
            ui.send('j\x1b')
            ui.wait_for('drawing')
            # Resize while the mouse is down, then verify the orphan release is harmless.
            x, y = cursor(ui)
            mouse(ui, 0, x-2, y)
            ui.resize(100, 30)
            ui.read(0.3)
            before = ui.screen.display[1]
            mouse(ui, 32, 10, 10)
            mouse(ui, 0, 10, 10, release=True)
            assert ui.screen.display[1] == before
            ui.send(':q!\r')
        finally:
            close(ui)
    demo = Session(width=140, height=36, binary=binary)
    try:
        demo.wait_for('1152 painted')
        if output:
            capture(demo.screen, output / 'myr-paint-demo.png')
    finally:
        close(demo)
    print('PASS: captured strokes, outside release, undo/redo, keyboard painting, tools/colors, interruption, help, themes, live config, narrow viewports and terminal restoration')


def expanded_check(binary, output):
    ui = Session(width=140, height=36, binary=binary, args=('--no-config',))
    try:
        ui.send('b')
        ui.wait_for('size (1–64 cells)')
        ui.send('i\x153\r\t\rj\r:wq\r')
        ui.wait_for('Circle 3')
        ui.send('3l3j ')
        ui.wait_for('5 painted · undo 1')
        ui.send('r')
        ui.wait_for('width (1–512 cells)')
        ui.send('i\x1516\r\ti\x1512\rs')
        ui.wait_for('16 × 12')
        ui.send('u')
        ui.wait_for('48 × 24')
        ui.send('n')
        ui.wait_for('hex or rgb')
        ui.send('i\x15rgb(17, 34, 51)\rs')
        ui.wait_for('Pencil · #112233')
        ui.send('n')
        ui.wait_for('hex or rgb')
        # Exercise both ends of the mouse picker using the rendered labels.
        row = next(y for y, line in enumerate(ui.screen.display) if 'saturation →' in line)
        left = ui.screen.display[row].index('saturation →')
        hue_row = next(y for y, line in enumerate(ui.screen.display) if line.strip(' │').startswith('hue'))
        mouse(ui, 0, left, hue_row + 1)
        mouse(ui, 0, left, hue_row + 1, release=True)
        mouse(ui, 0, left, row + 1)
        mouse(ui, 0, left, row + 1, release=True)
        ui.wait_for('#ffffff')
        # RGB edits immediately update the picker and its preview.
        ui.send('i\x15#8b5cf6\r')
        ui.wait_for('rgb(139, 92, 246)')
        if output:
            capture(ui.screen, output / 'myr-paint-color-wide.png')
        ui.resize(48, 28)
        ui.wait_for('saturation →')
        ui.wait_for('#8b5cf6')
        if output:
            capture(ui.screen, output / 'myr-paint-color-narrow.png')
        ui.resize(30, 16)
        ui.wait_for('hex or rgb')
        assert 'saturation →' not in ui.text()
        ui.send('s')
        ui.wait_for('Pencil · #8b5cf6')
        ui.resize(48, 28)
        ui.send(':palette\r')
        ui.wait_for('Dracula')
        ui.send('jjj\x1b')
        ui.send('a')
        ui.wait_for('Accent 4')
        ui.send('G')
        ui.wait_for('#8b5cf6')
        ui.send('\x1b')
        ui.resize(140, 36)
        ui.send('b')
        ui.wait_for('Circle')
        if output:
            capture(ui.screen, output / 'myr-paint-brush.png')
        ui.send('\x1b')
        ui.send(':q!\r')
    finally:
        close(ui)
    print('PASS: brush form, circular footprint, canvas resize/undo, RGB/hex colors, mouse picker, palettes, wide/narrow editor layouts')


def persistence_check(binary, output):
    import json
    import xml.etree.ElementTree as ET
    from PIL import Image
    with tempfile.TemporaryDirectory(prefix='myr-paint-files-') as folder:
        folder = Path(folder)
        document = folder / 'painting.myrpaint'
        ui = Session(width=120, height=32, binary=binary, args=('--no-config',))
        try:
            ui.send('ni\x15#123abc\rs3Lq')
            ui.wait_for('Save work')
            ui.wait_for('Discard changes')
            if output:
                capture(ui.screen, output / 'myr-paint-unsaved.png')
            ui.send('\x1b')
            for suffix in ['png', 'jpg', 'svg']:
                exported = folder / ('painting.' + suffix)
                ui.send(':export\r')
                ui.wait_for('file path')
                ui.send('i\x15' + str(exported) + '\rs')
                ui.wait_for('Exported ')
                assert exported.exists()
            with Image.open(folder / 'painting.png') as png:
                assert png.size == (48, 24)
                assert png.getpixel((1, 0)) == (18, 58, 188, 255)
                assert png.getpixel((0, 0)) == (0, 0, 0, 0)
            with Image.open(folder / 'painting.jpg') as jpg:
                assert jpg.size == (48, 24)
                assert min(jpg.getpixel((40, 20))) >= 254
            svg = ET.parse(folder / 'painting.svg').getroot()
            assert svg.attrib['viewBox'] == '0 0 48 24'
            assert len(svg) == 3
            assert all(rect.attrib['fill'] == '#123abc' for rect in svg)
            # Exporting is not a native save; quitting still offers to save the document.
            ui.send('q')
            ui.wait_for('Save work')
            ui.send('\r')
            ui.wait_for('save document')
            ui.send('i\x15' + str(document) + '\rs')
            ui.process.wait(timeout=4)
        finally:
            close(ui)
        saved = json.loads(document.read_text())
        assert saved['version'] == 1
        assert saved['custom_colors'] == [[18, 58, 188]]
        assert saved['pixels'][1:4] == [[18, 58, 188]] * 3
        other = folder / 'other.myrpaint'
        other.write_text(json.dumps(dict(version=1, width=3, height=2, pixels=[None]*6)))
        ui = Session(width=120, height=32, binary=binary, args=('--no-config', str(document)))
        try:
            ui.wait_for('3 painted · undo 0')
            ui.send('3lL')
            ui.wait_for('4 painted')
            for cancel in [True, False]:
                ui.send('o')
                ui.wait_for('open document')
                ui.send('i\x15' + str(other) + '\rs')
                ui.wait_for('Save work')
                if cancel:
                    ui.send('\x1b')
                    ui.wait_for('4 painted')
                else:
                    ui.send('j\r')
                    ui.wait_for('3 × 2')
                    ui.wait_for('0 painted · undo 0')
            ui.send('q')
            ui.process.wait(timeout=4)
        finally:
            close(ui)
    print('PASS: save/discard/cancel, save-and-quit, CLI and in-app loading, independent PNG/JPEG/SVG decoding, transparency, custom colors and clean quit')


def browser_check(binary, output):
    import json
    with tempfile.TemporaryDirectory(prefix='myr-paint-browser-') as folder:
        folder = Path(folder)
        first = folder / 'current.myrpaint'
        first.write_text(json.dumps(dict(version=1, width=4, height=3, pixels=[None]*12)))
        landscape = folder / 'mountains.myrpaint'
        pixels = []
        for y in range(24):
            for x in range(48):
                pixels.append([83, 195, 153] if y >= 19 else
                              [154, 124, 221] if y >= 5 + abs(x-17) else
                              [244, 196, 73] if (x-38)**2 + (y-5)**2 < 12 else
                              [86, 169, 224])
        landscape.write_text(json.dumps(dict(version=1, width=48, height=24, pixels=pixels)))
        (folder / 'ignored.png').write_bytes(b'not a native document')
        (folder / 'broken.myrpaint').write_text('invalid')
        ui = Session(width=120, height=36, binary=binary, args=('--no-config', str(first)))
        try:
            assert 1003 << 5 in ui.screen.mode, 'Hover reporting was not enabled'
            ui.send('Lo')
            ui.wait_for('mountains.myrpaint')
            assert 'ignored.png' not in ui.text()
            row = next(y for y, line in enumerate(ui.screen.display) if 'mountains.myrpaint' in line and y > 6)
            column = ui.screen.display[row].index('mountains.myrpaint')
            mouse(ui, 35, column, row)
            ui.wait_for('48 × 24 · 1152 painted')
            assert '1 painted · undo 1' in ui.screen.display[1]
            assert 'current.myrpaint *' in ui.screen.display[0]
            assert ' preview ' not in ui.text()
            if output:
                capture(ui.screen, output / 'myr-paint-open-wide.png')
            ui.resize(48, 30)
            ui.wait_for('48 × 24 · 1152 painted')
            if output:
                capture(ui.screen, output / 'myr-paint-open-narrow.png')
            ui.send('/broken\r')
            ui.wait_for('Cannot preview:')
            assert '1 painted · undo 1' in ui.screen.display[1]
            ui.send('\x1b')
            ui.wait_for('canvas')
            ui.send('o/mountains\r\r')
            ui.wait_for('Save work')
            ui.send('\x1b')
            ui.wait_for('1 painted · undo 1')
            ui.send('o/mountains\r\r')
            ui.wait_for('Save work')
            ui.send('j\r')
            ui.wait_for('1152 painted · undo 0')
            ui.send('q')
            ui.process.wait(timeout=4)
        finally:
            close(ui)
    print('PASS: saved-folder listing, main-canvas hover preview, name filtering, narrow layout, corrupt files and guarded open')


def new_file_check(binary, output):
    import json
    ui = Session(width=140, height=36, binary=binary, args=('--no-config',))
    try:
        ui.send(']]4l3j ')
        ui.wait_for('9 painted · undo 1')
        ui.wait_for('[    ]')
        if output:
            capture(ui.screen, output / 'myr-paint-pencil-cursor.png')
        ui.send('e')
        ui.wait_for('{    }')
        if output:
            capture(ui.screen, output / 'myr-paint-eraser-cursor.png')
        ui.resize(48, 24)
        ui.wait_for('{    }')
        if output:
            capture(ui.screen, output / 'myr-paint-eraser-narrow.png')
        ui.send(':new\r')
        ui.wait_for('Save work')
        ui.send('\x1b')
        ui.wait_for('9 painted · undo 1')
        ui.resize(140, 36)
        ui.send(':new\r\r')
        ui.wait_for('save document')
        ui.send('i\x15before-new\rs')
        ui.wait_for('myr paint · untitled')
        ui.wait_for('0 painted · undo 0')
        saved = json.loads((Path(ui.documents.name) / 'before-new.myrpaint').read_text())
        assert sum(pixel is not None for pixel in saved['pixels']) == 9
        ui.send('Lt')
        ui.wait_for('new file')
        row = next(y for y, line in enumerate(ui.screen.display) if '[ new file ]' in line)
        column = ui.screen.display[row].index('[ new file ]') + 2
        mouse(ui, 0, column, row)
        mouse(ui, 0, column, row, release=True)
        ui.wait_for('Save work')
        ui.send('j\r')
        ui.wait_for('0 painted · undo 0')
        ui.send('?/new\r')
        ui.wait_for('New file')
        if output:
            capture(ui.screen, output / 'myr-paint-new-help.png')
        ui.send('\x1b')
        ui.send('q')
        ui.process.wait(timeout=4)
    finally:
        close(ui)
    mono = Session(width=100, height=30, binary=binary, args=('--no-config',), env_overrides={'NO_COLOR': '1'})
    try:
        mono.send(']]4l3j')
        mono.wait_for('[····]')
        mono.send('e')
        mono.wait_for('{····}')
        if output:
            capture(mono.screen, output / 'myr-paint-eraser-monochrome.png')
    finally:
        close(mono)
    print('PASS: New file save/cancel/discard, tools button, help discovery and distinct wide/narrow/monochrome cursor outlines')


def form_editor_check(binary, output):
    import json
    import shlex
    import sys
    with tempfile.TemporaryDirectory(prefix='myr-paint-editor-') as folder:
        folder = Path(folder)
        config, payload, record, script = [folder / name for name in ('ui.myr', 'payload', 'record', 'editor.py')]
        script.write_text("from pathlib import Path\nimport sys\npayload, record, draft = map(Path, sys.argv[1:])\nwith record.open('a') as log: log.write(repr(draft.read_text()) + '\\n')\ndraft.write_text(payload.read_text())\n")
        editor = ' '.join(shlex.quote(str(p)) for p in (sys.executable, script, payload, record))
        config.write_text("pane brush {editor:{mode:'suspend'}}")
        payload.write_text(json.dumps({'size': '5', 'shape': 'circle'}))
        ui = Session(width=110, height=32, binary=binary, args=('--config', str(config)), env_overrides={'EDITOR': editor})
        def wait_edits(count):
            for _ in range(30):
                ui.read()
                if record.exists() and len(record.read_text().splitlines()) == count:
                    ui.wait_for('set brush')
                    return
            raise AssertionError(ui.text())
        try:
            ui.send('b')
            ui.wait_for('size (1–64 cells)')
            ui.send('e')
            wait_edits(1)
            assert '\\n  "shape"' in record.read_text(), 'Editor receives pretty JSON'
            assert 'Circle 5' not in ui.text(), 'Editor must not apply brush changes'
            ui.send(':wq\r')
            ui.wait_for('Circle 5')
            payload.write_text('not JSON')
            ui.send('b')
            ui.send(':edit\r')
            ui.wait_for(':discardEdit to discard.')
            if output:
                capture(ui.screen, output / 'myr-paint-editor-error.png')
            payload.write_text(json.dumps({'size': '7', 'shape': 'circle'}))
            ui.send(':edit\r')
            wait_edits(3)
            ui.send(':wq\r')
            ui.wait_for('Circle 7')
            config.write_text("pane brush {title:'editor disabled',editor:{enabled:false,mode:'suspend'}}")
            ui.send('b')
            ui.wait_for('editor disabled')
            ui.send('e')
            ui.read(0.3)
            assert len(record.read_text().splitlines()) == 3
        finally:
            close(ui)
        config.write_text("pane brush {editor:{open:'editor',mode:'suspend'}}")
        payload.write_text(json.dumps({'size': '9', 'shape': 'circle'}))
        ui = Session(width=110, height=32, binary=binary, args=('--config', str(config)), env_overrides={'EDITOR': editor})
        try:
            ui.send('t\t:edit\r')
            wait_edits(4)
            if output:
                capture(ui.screen, output / 'myr-paint-editor-return.png')
            ui.send(':wq\r')
            ui.wait_for('Circle 9')
        finally:
            close(ui)
    print('PASS: form e/:edit, pretty JSON, invalid-draft recovery, explicit apply, user disable and direct editor entry')


if __name__ == '__main__':
    args = arguments('myr-paint')
    check(args.binaries['myr-paint'], args.capture)
    expanded_check(args.binaries['myr-paint'], args.capture)
    persistence_check(args.binaries['myr-paint'], args.capture)
    browser_check(args.binaries['myr-paint'], args.capture)
    new_file_check(args.binaries['myr-paint'], args.capture)
    form_editor_check(args.binaries['myr-paint'], args.capture)

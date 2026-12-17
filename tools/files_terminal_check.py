"""Focused file-browser workflows against synthetic files in real terminal sessions."""
from pathlib import Path
import tempfile
import json
import base64
import re
import shlex
import sys
from terminal_gate import arguments
from terminal_check import Session, capture, wait_background

def browser(binary, root, config, **kwargs):
    return Session(binary=binary, args=(str(root), '--config', str(config), '--bookmarks', str(config.parent / 'bookmarks.json')), **kwargs)

def run(binary, output):
    with tempfile.TemporaryDirectory(prefix='myr-files-check-') as folder:
        base = Path(folder).resolve()
        root = base / 'workspace'
        root.mkdir()
        (root / 'notes').mkdir()
        (root / 'notes' / 'ideas.txt').write_text('Keep the app small.\n')
        document = root / 'document with spaces.txt'
        document.write_text('\n'.join(f'Preview line {i:03}' for i in range(120)))
        (root / '.hidden').write_text('hidden')
        (root / 'binary.dat').write_bytes(b'\x00\x01')
        (root / 'palette.json5').write_text("{theme:'lavender', enabled:true}\n")
        config = base / 'ui.myr'
        config.write_text("app {theme:'lavender'}")
        editor = base / 'editor.py'
        editor.write_text("from pathlib import Path\nimport sys\n"
                          "Path(sys.argv[1]).write_text(sys.argv[2])\n"
                          "Path(sys.argv[2]).write_text('Edited in the external editor.\\n')\n")
        command = shlex.join([sys.executable, str(editor), str(base / 'editor-argument')])
        ui = browser(binary, root, config, width=120, height=34,
                     env_overrides={'EDITOR': command, 'TUI_EDITOR_MODE': 'suspend'})
        try:
            ui.wait_for('notes/')
            ui.wait_for('4 entries · dotfiles hidden')
            ui.send('/document\r')
            ui.wait_for('Preview line 000')
            ui.wait_for('1 entry · dotfiles hidden')
            ui.send('\rvG')
            ui.wait_for('Preview line 119')
            ui.send('fe')
            ui.wait_for('Edited in the external editor.')
            assert (base / 'editor-argument').read_text() == str(document)
            ui.send('/\x15notes\r\r')
            ui.wait_for('ideas.txt')
            ui.send(':cd ..\r')
            ui.wait_for('palette.json5')
            ui.send('\x0f')
            ui.wait_for('ideas.txt')
            ui.send('\x0f')
            ui.wait_for('Filter: notes')
            ui.send('.')
            ui.wait_for('1 entry · dotfiles shown')
            ui.send('/\x15\rB')
            ui.wait_for('5 entries · dotfiles shown')
            assert json.loads((base / 'bookmarks.json').read_text())['paths'] == [str(root)]
            ui.send('b')
            ui.wait_for('bookmarks')
            ui.send('\x1b')
            ui.send('?')
            ui.wait_for('Focused pane')
            ui.wait_for('Sort by column')
            ui.send('\x1b')
            ui.send(':theme\r/dracula\r\r')
            wait_background(ui, '282a36')
            assert 'dracula' in config.read_text()
            ui.send('f/palette\r')
            ui.wait_for("enabled:true")
            if output:
                capture(ui.screen, output / 'myr-files-theme.png')
            config.write_text("app {theme:'paper'} pane preview {wrap:false}")
            wait_background(ui, 'f5f1e9')
            ui.wait_for('Filter: palette')
            ui.resize(45, 22)
            ui.read(0.3)
            ui.send('v')
            ui.wait_for("enabled:true")
            if output:
                capture(ui.screen, output / 'myr-files-narrow.png')
            ui.send('\x1b')
            ui.send(':cd missing\r')
            ui.wait_for('Failed')
            ui.send('\x1b')
            ui.wait_for('palette.json5')
        finally:
            ui.close()
        reopened = browser(binary, root, config, width=100, height=30)
        try:
            reopened.send('b')
            reopened.wait_for("Directory")
            assert clipboard_reader(reopened)() == [str(root)]
            assert json.loads((base / 'bookmarks.json').read_text())['paths'] == [str(root)]
            reopened.send(':q!\r')
        finally:
            reopened.close()
    demo = Session(binary=binary, width=120, height=36)
    try:
        demo.wait_for('README.md')
        demo.send('/README\r/\x15\r')
        demo.wait_for('# Aster workspace')
        if output:
            capture(demo.screen, output / 'myr-files-demo.png')
    finally:
        demo.close()
    print('PASS: browsing, previews, editor handoff, history, filters, bookmarks, theme persistence, reload, narrow panes, errors and terminal restoration')

def clipboard_reader(ui):
    chunks = []
    feed = ui.stream.feed
    def record(value):
        chunks.append(value)
        feed(value)
    ui.stream.feed = record
    def yank(keys='y'):
        chunks.clear()
        ui.send(keys)
        values = re.findall(r"\x1b\]52;c;([A-Za-z0-9+/=]*)(?:\x07|\x1b\\)", ''.join(chunks))
        assert len(values) == 1, 'Expected exactly one clipboard write'
        text = base64.b64decode(values[-1]).decode()
        return [row.split('\t')[0] for row in text.splitlines()]
    return yank


def selection(binary, output):
    with tempfile.TemporaryDirectory(prefix='myr-files-selection-') as folder:
        base = Path(folder).resolve()
        root = base / 'workspace'
        root.mkdir()
        files = {'file-a.txt': 'Alpha', 'file-b.txt': 'Beta'}
        for name, text in files.items():
            (root / name).write_text(text)
        config = base / 'ui.myr'
        config.write_text("app {navigationKeys:'hl'}")
        ui = browser(binary, root, config, width=120, height=30)
        yank = clipboard_reader(ui)
        try:
            ui.wait_for('file-a.txt')
            ui.send('gg j ')
            assert yank() == ['file-a.txt', 'file-b.txt']
            if output:
                capture(ui.screen, output / 'myr-files-selected-rows.png')
            ui.send('/file-b\r')
            assert yank(':yank\r') == ['file-b.txt', 'file-a.txt']
            ui.send('\x1b')
            ui.send('/\x15\rggVj')
            selected = yank()
            assert selected == ['file-a.txt', 'file-b.txt'], (selected, ui.text())
            ui.send('\x1b')
            assert yank() == ['file-b.txt']
        finally:
            ui.close()
        assert {p.name:p.read_text() for p in root.iterdir()} == files
    print('PASS: default file-table marks, hidden marks, visual range, yank and unchanged files')



def layouts(binary, output):
    with tempfile.TemporaryDirectory(prefix='myr-files-layouts-') as folder:
        base = Path(folder).resolve()
        root = base / 'workspace'
        root.mkdir()
        (root / 'docs').mkdir()
        (root / 'report.txt').write_text('a short preview')
        config = base / 'ui.myr'
        config.write_bytes((Path(__file__).resolve().parents[1] / 'examples/files.myr').read_bytes())
        ui = browser(binary, root, config, width=80, height=20)
        try:
            ui.wait_for('docs/')
            ui.send('e')
            ui.wait_for('Select a regular file')
            ui.send('j/')
            ui.wait_for('FILTER')
            assert 'Select a regular file' not in ui.text()
            ui.send('report')
            ui.wait_for('Filter: report')
            for width, height in [(79, 20), (80, 19), (80, 20), (109, 21), (110, 20), (80, 20)]:
                ui.resize(width, height)
                ui.read()
                state = ui.text()
                assert all(label in state for label in ('workspace', 'report.txt', 'FILTER', 'Filter: report')), state
                assert ('bookmarks' in state) == (width >= 80 and height >= 20), state
                assert 'Resize' not in state, state
            if output:
                capture(ui.screen, output / 'myr-files-override-80.png')
            ui.send('\x1b')
            ui.send('?')
            ui.wait_for('Focused pane')
            ui.send('\x1b')
            ui.wait_for('report.txt')
        finally:
            ui.close()
    print('PASS: Files override boundaries, mode visibility, resize, help and return')

if __name__ == '__main__':
    checks = {'browser': run, 'selection': selection, 'layouts': layouts}
    args = arguments('myr-files', checks=checks)
    for name in args.only or checks:
        checks[name](args.binaries['myr-files'], args.capture)

"""Focused file-browser workflows against synthetic files in real terminal sessions."""
from pathlib import Path
import tempfile
import json
import base64
import re
from terminal_check import Session, ROOT, capture, wait_background

BINARY = ROOT / 'target/debug/myr-files'

def browser(root, config, **kwargs):
    return Session(binary=BINARY, args=(str(root), '--no-config', '--config', str(config), '--bookmarks', str(config.parent / 'bookmarks.json')), **kwargs)

def run():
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
        editor = base / 'test-editor'
        editor.write_text('#!/bin/sh\nprintf "%s" "$1" > "$CAPTURE_PATH"\nprintf "Edited in the external editor.\\n" > "$1"\n')
        editor.chmod(0o700)
        ui = browser(root, config, width=120, height=34, env_overrides={'EDITOR': str(editor), 'TUI_EDITOR_MODE': 'suspend', 'CAPTURE_PATH': str(base / 'editor-argument')})
        try:
            ui.wait_for('notes/')
            ui.send('/document\r')
            ui.wait_for('Preview line 000')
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
            ui.send('H')
            ui.wait_for('dotfiles shown')
            ui.send('/\x15\rB')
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
            capture(ui.screen, Path('/tmp/myr-files-theme.png'))
            config.write_text("app {theme:'paper'} pane preview {wrap:false}")
            wait_background(ui, 'f5f1e9')
            ui.wait_for('Filter: palette')
            ui.resize(45, 22)
            ui.read(0.3)
            ui.send('v')
            ui.wait_for("enabled:true")
            capture(ui.screen, Path('/tmp/myr-files-narrow.png'))
            ui.send('\x1b')
            ui.send(':cd missing\r')
            ui.wait_for('Failed')
            ui.send('h')
            ui.wait_for('palette.json5')
        finally:
            ui.close()
        reopened = browser(root, config, width=100, height=30)
        try:
            reopened.send('b')
            reopened.wait_for(str(root))
            assert json.loads((base / 'bookmarks.json').read_text())['paths'] == [str(root)]
            reopened.send(':q!\r')
        finally:
            reopened.close()
    demo = Session(binary=BINARY, width=120, height=36)
    try:
        demo.wait_for('README.md')
        demo.send('/README\r/\x15\r')
        demo.wait_for('# Aster workspace')
        capture(demo.screen, Path('/tmp/myr-files-demo.png'))
    finally:
        demo.close()
    print('PASS: browsing, previews, editor handoff, history, filters, bookmarks, theme persistence, reload, narrow panes, errors and terminal restoration')

def selection():
    with tempfile.TemporaryDirectory(prefix='myr-files-selection-') as folder:
        base = Path(folder).resolve()
        root = base / 'workspace'
        root.mkdir()
        files = {'file-a.txt': 'Alpha', 'file-b.txt': 'Beta'}
        for name, text in files.items():
            (root / name).write_text(text)
        config = base / 'ui.myr'
        config.write_text("app {navigationKeys:'hl'}")
        ui = browser(root, config, width=120, height=30)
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
            assert values, 'No clipboard write'
            text = base64.b64decode(values[-1]).decode()
            return [row.split('\t')[0] for row in text.splitlines()]
        try:
            ui.wait_for('file-a.txt')
            ui.send('gg j ')
            assert yank() == ['file-a.txt', 'file-b.txt']
            capture(ui.screen, Path('/private/tmp/myr-files-selected-rows.png'))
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


if __name__ == '__main__':
    run()
    selection()

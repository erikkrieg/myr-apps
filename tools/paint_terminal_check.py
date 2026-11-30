"""Exercise Paint through a real PTY with a disposable configuration and drawing."""
from pathlib import Path
import tempfile
from terminal_check import ROOT, Session, capture

BINARY = ROOT / 'target/debug/myr-paint'


def mouse(ui, code, x, y, release=False):
    ui.send(f'\x1b[<{code};{x+1};{y+1}{"m" if release else "M"}')


def cursor(ui):
    row = next(y for y, line in enumerate(ui.screen.display) if '[]' in line)
    return ui.screen.display[row].index('[]'), row


def check():
    with tempfile.TemporaryDirectory(prefix='myr-paint-check-') as folder:
        config = Path(folder) / 'ui.myr'
        config.write_text('')
        ui = Session(width=140, height=36, binary=BINARY, args=('--config', str(config)))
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
            capture(ui.screen, Path('/tmp/myr-paint-narrow.png'))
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
            ui.close()
    demo = Session(width=140, height=36, binary=BINARY)
    try:
        demo.wait_for('1152 painted')
        capture(demo.screen, Path('/tmp/myr-paint-demo.png'))
    finally:
        demo.close()
    print('PASS: captured strokes, outside release, undo/redo, keyboard painting, tools/colors, interruption, help, themes, live config, narrow viewports and terminal restoration')


def expanded_check():
    ui = Session(width=140, height=36, binary=BINARY, args=('--no-config',))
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
        capture(ui.screen, Path('/tmp/myr-paint-color-wide.png'))
        ui.resize(48, 28)
        ui.wait_for('saturation →')
        ui.wait_for('#8b5cf6')
        capture(ui.screen, Path('/tmp/myr-paint-color-narrow.png'))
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
        capture(ui.screen, Path('/tmp/myr-paint-brush.png'))
        ui.send('\x1b')
        ui.send(':q!\r')
    finally:
        ui.close()
    print('PASS: brush form, circular footprint, canvas resize/undo, RGB/hex colors, mouse picker, palettes, wide/narrow editor layouts')


if __name__ == '__main__':
    check()
    expanded_check()

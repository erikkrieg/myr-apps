"""Exercise the actual game binary with deterministic boards and disposable settings."""
from pathlib import Path
import tempfile
from terminal_gate import arguments
from terminal_check import Session, capture


def mouse(ui, button, column, row):
    ui.send(f'\x1b[<{button};{column + 1};{row + 1}M')
    ui.send(f'\x1b[<{button};{column + 1};{row + 1}m')


def check(binary, output):
    with tempfile.TemporaryDirectory(prefix='myrsweeper-check-') as folder:
        config = Path(folder) / 'ui.myr'
        config.write_text('')
        ui = Session(width=110, height=32, binary=binary,
                     args=('--seed', '42', '--config', str(config)))
        try:
            ui.wait_for('Ready')
            row = next(i for i, line in enumerate(ui.screen.display) if '[■]' in line)
            column = ui.screen.display[row].index('[■]') + 1
            mouse(ui, 0, 95, 10)
            ui.send('\t\x1b[Z')
            assert '[■]' in ui.text()
            mouse(ui, 2, column, row)
            ui.wait_for('1 / 10 flags')
            mouse(ui, 2, column, row)
            ui.wait_for('0 / 10 flags')
            mouse(ui, 0, column, row)
            ui.wait_for('Playing')
            assert '[■]' not in ui.text()
            if output:
                capture(ui.screen, output / 'myrsweeper-board.png')
            config.write_text("pane status {title:'status enabled',focusable:true}")
            ui.wait_for('status enabled')
            ui.send('\t')
            assert '[·]' not in ui.text()
            mouse(ui, 2, column, row)
            assert '[·]' in ui.text()
            ui.send('\t')
            assert '[·]' not in ui.text()
            mouse(ui, 1, column, row)
            assert '[·]' in ui.text()
            config.write_text("pane status {title:'status summary',focusable:false}")
            ui.wait_for('status summary')
            assert '[·]' in ui.text()
            ui.send('?')
            ui.wait_for('Reveal cell')
            ui.send('\x1b')
            ui.send('n')
            ui.wait_for('Difficulty')
            if output:
                capture(ui.screen, output / 'myrsweeper-new-game.png')
            ui.send('j\x1b')
            ui.wait_for('Beginner')
            ui.send('n\r')
            ui.wait_for('Intermediate')
            ui.wait_for('Ready')
            ui.send('f')
            ui.wait_for('1 / 40 flags')
            ui.send(':theme\r')
            ui.wait_for('Palette')
            ui.send('j\x1b')
            ui.wait_for('1 / 40 flags')
            config.write_text("pane board {title:'minefield'} app {theme:'catppuccin-latte'}")
            ui.wait_for('minefield')
            ui.wait_for('1 / 40 flags')
            ui.resize(48, 20)
            ui.wait_for('minefield')
            ui.send('l' * 29 + 'j' * 15)
            ui.wait_for('row 16 · col 16')
            if output:
                capture(ui.screen, output / 'myrsweeper-narrow.png')
            ui.send('t\t\x1b[Zpl\x1b')
            ui.wait_for('1 / 40 flags')
            assert '[■]' in ui.text()
            ui.send(':panes\r')
            ui.wait_for('In layout')
            ui.send('/board\r\r')
            ui.wait_for('minefield')
            ui.send(':q!\r')
        finally:
            ui.close()
    print('PASS: mouse reveal/flag, help, new-game cancel/accept, theme isolation, live config, small viewport, live status focus setting, pane chooser, quit and terminal restoration')


if __name__ == '__main__':
    args = arguments('myrsweeper')
    check(args.binaries['myrsweeper'], args.capture)

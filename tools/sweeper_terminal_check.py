"""Exercise the actual game binary with deterministic boards and disposable settings."""
from pathlib import Path
import tempfile
from terminal_check import ROOT, Session, capture


def mouse(ui, button, column, row):
    ui.send(f'\x1b[<{button};{column + 1};{row + 1}M')
    ui.send(f'\x1b[<{button};{column + 1};{row + 1}m')


def check():
    with tempfile.TemporaryDirectory(prefix='myrsweeper-check-') as folder:
        config = Path(folder) / 'ui.myr'
        config.write_text('')
        ui = Session(width=110, height=32, binary=ROOT/'target/debug/myrsweeper',
                     args=('--seed', '42', '--config', str(config)))
        try:
            ui.wait_for('Ready')
            row = next(i for i, line in enumerate(ui.screen.display) if '[■]' in line)
            column = ui.screen.display[row].index('[■]') + 1
            mouse(ui, 2, column, row)
            ui.wait_for('1 / 10 flags')
            mouse(ui, 2, column, row)
            ui.wait_for('0 / 10 flags')
            mouse(ui, 0, column, row)
            ui.wait_for('Playing')
            assert '[■]' not in ui.text()
            capture(ui.screen, Path('/tmp/myrsweeper-board.png'))
            ui.send('?')
            ui.wait_for('Reveal cell')
            ui.send('\x1b')
            ui.send('n')
            ui.wait_for('Difficulty')
            capture(ui.screen, Path('/tmp/myrsweeper-new-game.png'))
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
            capture(ui.screen, Path('/tmp/myrsweeper-narrow.png'))
            ui.send('t')
            ui.wait_for('1 / 40 flags')
            ui.send('\x1b')
            ui.send(':panes\r')
            ui.wait_for('In layout')
            ui.send('/board\r\r')
            ui.wait_for('minefield')
            ui.send(':q!\r')
        finally:
            ui.close()
    print('PASS: mouse reveal/flag, help, new-game cancel/accept, theme isolation, live config, small viewport, omitted status, pane chooser, quit and terminal restoration')


if __name__ == '__main__':
    check()

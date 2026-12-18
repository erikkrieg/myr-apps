"""Exercise the actual game binary with deterministic boards and disposable settings."""
from pathlib import Path
import re
import tempfile
from terminal_gate import arguments
from terminal_check import Session, capture


DOCKED = "screen game {floating:['newGame','help','commands']} [board board status] cols < 80 [board]\n"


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
            def centers():
                return [(x,y) for y,line in enumerate(ui.screen.display)
                        for x,c in enumerate(line) if c == "■"]
            for key, position in [('+l', 'col 2'), ('-h', 'col 1')]:
                ui.send(key)
                ui.wait_for(f"row 1 · {position}  3×1")
            for key, width, height in [
                (':zoomOut\r', 2, 1), (':zoomIn\r', 3, 1), (':zoomIn\r', 4, 2),
                ('=', 5, 2), (':zoomOut\r', 4, 2), (':zoomOut\r', 3, 1),
            ]:
                ui.send(key)
                ui.wait_for_frame("board zoom", lambda _: len(centers()) == 81
                                  and centers()[1][0] - centers()[0][0] == width
                                  and centers()[9][1] - centers()[0][1] == height)
            row = next(i for i, line in enumerate(ui.screen.display) if '[■]' in line)
            column = ui.screen.display[row].index('[■]') + 1
            mouse(ui, 0, 95, 10)
            ui.send('\t\x1b[Z')
            assert '[■]' in ui.text()
            mouse(ui, 2, column, row)
            ui.wait_for('Flags 1/10')
            mouse(ui, 2, column, row)
            ui.wait_for('Flags 0/10')
            mouse(ui, 0, column, row)
            ui.wait_for('Playing')
            assert '[■]' not in ui.text()
            if output:
                capture(ui.screen, output / 'myrsweeper-board.png')
            config.write_text(DOCKED + "pane status {title:'status enabled',focusable:true}")
            ui.wait_for('status enabled')
            row = next(i for i, line in enumerate(ui.screen.display) if '[·]' in line)
            column = ui.screen.display[row].index('[·]') + 1
            ui.send('\t')
            assert '[·]' not in ui.text()
            mouse(ui, 2, column, row)
            assert '[·]' in ui.text()
            ui.send('\t')
            assert '[·]' not in ui.text()
            mouse(ui, 1, column, row)
            assert '[·]' in ui.text()
            config.write_text(DOCKED + "pane status {title:'status summary',focusable:false}")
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
            ui.wait_for('Flags 1/40')
            ui.send(':theme\r')
            ui.wait_for('Palette')
            ui.send('j\x1b')
            ui.wait_for('Flags 1/40')
            config.write_text("pane board {title:'minefield'} app {theme:'catppuccin-latte'}")
            ui.wait_for('minefield')
            ui.wait_for('Flags 1/40')
            ui.resize(48, 20)
            ui.wait_for('minefield')
            ui.send('l' * 29 + 'j' * 15)
            ui.wait_for('row 16 · col 16')
            if output:
                capture(ui.screen, output / 'myrsweeper-narrow.png')
            ui.send('\t\x1b[Zp')
            ui.wait_for('SCREEN · NORMAL')
            assert '[■]' not in ui.text()
            ui.send(' ')
            ui.wait_for('PANE · NORMAL')
            ui.wait_for('Flags 1/40')
            assert '[■]' in ui.text()
            ui.send(':panes\r')
            ui.wait_for('In layout')
            ui.send('/board\r\r')
            ui.wait_for('minefield')
            ui.send(':q!\r')
        finally:
            ui.close()
    print('PASS: mouse reveal/flag, help, new-game cancel/accept, theme isolation, live config, small viewport, live status focus setting, pane chooser, quit and terminal restoration')


def compact(binary, output):
    options = dict(width=24, height=16, binary=binary, ready="PANE · n new · ? help",
                   args=('--seed', '42', '--no-config'),
                   env_overrides={'NO_COLOR': '1'})
    ui = Session(**options)
    try:
        ui.wait_for('[■]')
        ui.send('fl h')
        ui.wait_for('Playing')
        ui.wait_for('[F]')
        ui.send('n')
        ui.wait_for('Difficulty')
        assert any('▐' in line and 'Beginner' in line for line in ui.screen.display), ui.text()
        assert 'Expert' in ui.text() and 'Enter start' in ui.screen.display[-1], ui.text()
        ui.send('j')
        assert any('▐' in line and 'Intermediate' in line for line in ui.screen.display), ui.text()
        if output:
            capture(ui.screen, output / 'myrsweeper-compact-difficulty.png')
        ui.send('\x1b')
        ui.wait_for('[F]')
        assert 'Playing' in ui.screen.display[0] and 'F1/10' in ui.screen.display[0], ui.text()
        ui.send('n')
        ui.wait_for('Difficulty')
        assert any('▐' in line and 'Intermediate' in line for line in ui.screen.display), ui.text()
        ui.send('\r')
        ui.wait_for('[■]')
        assert 'Ready' in ui.screen.display[0] and 'Intermediate' in ui.text(), ui.text()
        assert ui.screen.display[0].strip() == 'Ready 00:00 F0/40 S0/216', ui.text()
    finally:
        ui.close()

    ui = Session(**options)
    try:
        ui.wait_for('[■]')
        ui.send(':zoomOut\r:zoomOut\r')
        ui.wait_for("1×1")
        def text_cursor():
            active = [(x, y) for y, row in enumerate(ui.screen.display) for x, glyph in enumerate(row)
                      if glyph == '■' and ui.screen.buffer[y][x].reverse]
            assert len(active) == 1, active
            return active[0]
        x, y = text_cursor()
        ui.send("l")
        assert text_cursor() == (x + 1, y)
        ui.send("h:zoomIn\r:zoomIn\r")
        ui.wait_for("[■]")
        assert 'Ready' in ui.screen.display[0], ui.text()
        assert ui.screen.display[0].strip() == 'Ready 00:00 F0/10 S0/71', ui.text()
        assert ui.screen.display[-1].startswith('PANE · n new · ? help'), ui.text()
        ui.send('f')
        ui.wait_for('[F]')
        assert ui.screen.display[0].strip() == 'Ready 00:00 F1/10 S0/71', ui.text()
        ui.send('\r')
        assert 'Ready' in ui.screen.display[0] and '[F]' in ui.text(), ui.text()
        ui.send('l ')
        ui.wait_for('Playing')
        ui.send('h')
        ui.wait_for('[F]')
        assert re.fullmatch(r'Playing \d+:\d{2} F1/10 S48', ui.screen.display[0].strip()), ui.text()
        if output:
            capture(ui.screen, output / 'myrsweeper-compact-plain.png')
        ui.resize(120, 38)
        ui.wait_for('Flags 1/10')
        ui.send('t')
        ui.wait_for('Board controls')
        ui.send('\x1b')
        ui.wait_for('[F]')
        ui.send('?')
        ui.wait_for('Reveal cell')
        assert 'unflagged neighbors' in ui.text() and 'clear flagged' not in ui.text(), ui.text()
        assert 'n new' not in ui.screen.display[-1], ui.text()
        ui.send('\x1b')
        ui.send(':chord')
        ui.wait_for('Open unflagged neighbors when flags match')
        ui.send('\x1b')
        ui.send(':flag\r')
        ui.wait_for('Flags 0/10')
        ui.wait_for('[■]')
        ui.send('n')
        ui.wait_for('Difficulty')
        assert 'Enter start' in ui.screen.display[-1], ui.text()
        ui.send('\x1b')
        ui.wait_for('[■]')
        ui.send(':navigationKeys escapeEnter\r')
        ui.wait_for('SCREEN · NORMAL')
        assert '[■]' not in ui.text() and 'hjkl move' not in ui.text(), ui.text()
        ui.send('\r')
        ui.wait_for('[■]')
        ui.wait_for('hjkl move')
        ui.resize(24, 16)
        ui.wait_for('F0/10')
        assert 'Playing' in ui.screen.display[0], ui.text()
        assert re.fullmatch(r'Playing \d+:\d{2} F0/10 S48', ui.screen.display[0].strip()), ui.text()
    finally:
        ui.close()
    print('PASS: compact difficulty cancel/accept, monochrome status, keyboard flag and reveal, help, commands and profile switch')


def performance(binary, output):
    ui = Session(width=110, height=32, binary=binary, ready='fps',
                 args=('--perf', '--seed', '42', '--no-config'), env_overrides={'MYR_KITTY': '0'})
    try:
        footer = ui.screen.display[-1]
        assert 'NORMAL' in footer and 'new' in footer and 'fps' not in footer
        ui.send('l')
        ui.wait_for_frame('floating stats', lambda t: 'cursor' in t and '1/1' in t)
        assert 'move max' in ui.text()
        assert ui.screen.display[-1] == footer
        assert 'Kitty' not in ui.text()
        assert 'row 1 · col 2' in ui.text()
        ui.wait_for_frame('idle meter', lambda _: any(' 0 fps' in line for line in ui.screen.display[2:-2]))
        settled = ui.received
        ui.read(0.4)
        assert ui.received == settled, 'idle meter kept drawing itself'
        ui.send('h')
        ui.wait_for('row 1 · col 1')
        ui.wait_for_frame('new movement burst', lambda _: any(' 1 fps' in line for line in ui.screen.display[2:-2]))
        if output:
            capture(ui.screen, output / 'myrsweeper-perf.png')
        ui.send(':perf\r')
        ui.wait_for_frame('meter hidden', lambda t: 'fps' not in t and ui.screen.display[-1] == footer)
        ui.send('q')
        ui.process.wait(timeout=3)
    finally:
        ui.close()
    print('PASS: floating performance display, new cursor burst, idle quiescence and command toggle')


if __name__ == '__main__':
    checks = {'gameplay': check, 'compact': compact, 'performance': performance}
    args = arguments('myrsweeper', checks=list(checks))
    for name in args.only or checks:
        checks[name](args.binaries['myrsweeper'], args.capture)

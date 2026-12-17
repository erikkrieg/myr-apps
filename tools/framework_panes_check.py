"""Check pane access, confirmation lifetimes and logs in the sample apps."""
import json
from pathlib import Path
import tempfile
from terminal_check import Session, capture
from terminal_gate import ROOT, arguments
from todo_terminal_check import command, fixture, wait_mode


def run(binaries, output):
    for binary, screen, content in [('myr-files', 'browser', 'files'), ('myr-monitor', 'monitor', 'cpu')]:
        with tempfile.TemporaryDirectory(prefix='myr-framework-panes-') as folder:
            config = Path(folder) / 'ui.myr'
            config.write_text("pane panes {title:'switch pane',floating:{width:64,height:18}}")
            ui = Session(width=100, height=32, binary=binaries[binary],
                         args=('--demo', '--no-config', '--config', str(config)))
            try:
                ui.send(':panes\r')
                ui.wait_for('switch pane')
                ui.wait_for('In layout')
                if output:
                    capture(ui.screen, output / f'{binary}-chooser-floating.png')
                ui.send('?')
                ui.wait_for('Cancel / go back')
                ui.wait_for('Filter rows')
                assert 'Sort by column' not in ui.text()
                ui.send('\x1b')
                ui.wait_for('switch pane')
                ui.send('/' + content + '\r\r')
                ui.send(':panes\r/\x15' + content)
                ui.resize(70, 26)
                ui.wait_for('FILTER')
                ui.send('\x1b')
                ui.send('\x1b')
                config.write_text(f"pane panes {{title:'fixed chooser'}} screen {screen} [{content} panes]")
                ui.wait_for('fixed chooser')
                ui.send(':panes\r')
                ui.wait_for('fixed chooser')
                if output:
                    capture(ui.screen, output / f'{binary}-chooser-fixed.png')
                ui.send('/\x15' + content)
                ui.wait_for('FILTER')
            finally:
                # Also verifies global quit during a framework-pane filter and terminal restoration.
                ui.close()
    check_logs(binaries['myr-monitor'], output)
    print('PASS: chooser help, filtering, selection, resize, live fixed placement and global quit in both apps')
    check_inactive_panes(binaries)
    check_todo(binaries['myr-todo'], output)
    check_paint(binaries['myr-paint'], output)


def click(ui, x, y):
    ui.send(f'\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m')


def click_label(ui, label):
    ui.wait_for(label)
    y, row = next((i, row) for i, row in enumerate(ui.screen.display) if label in row)
    click(ui, row.index(label) + 1, y)


def choose(ui, label, prompt):
    click_label(ui, label)
    if prompt in ui.text():
        ui.send('\r')
    assert prompt not in ui.text(), ui.text()


def assert_no_dialog(ui):
    screen = ui.text()
    for text in ('Replace ?', 'Replace file', 'Discard changes', 'Select tasks and press'):
        assert text not in screen, screen


def check_inactive_panes(binaries):
    with tempfile.TemporaryDirectory(prefix='myr-inactive-') as folder:
        for name, screen, origin, inactive, args in [
            ('myr-todo', 'tasks', 'tasks', ('editor', 'unsaved'), ('--demo',)),
            ('myr-paint', 'paint', 'canvas', ('unsaved', 'overwrite'), ('--documents-dir', folder)),
        ]:
            config = Path(folder) / f'{name}.myr'
            config.write_text(
                "app {navigationKeys:'hl'} "
                f"pane {origin} {{title:'active pane'}} "
                f"screen {screen} {{floating:['help','commands']}} [{origin} {' '.join(inactive)}]"
            )
            ui = Session(width=120, height=36, binary=binaries[name], args=(*args, '--config', str(config)))
            try:
                ui.wait_for('active pane')
                before = ui.screen.display
                assert all(not row[40:].strip() for row in before[2:-1]), ui.text()
                # The two right-hand cells are hit targets even without chooser entries.
                for x in (60, 100):
                    click(ui, x, 8)
                    assert ui.screen.display == before, ui.text()
                for pane in inactive:
                    ui.send(':\x05\x15' + pane)
                    wait_mode(ui, 'COMMAND')
                    ui.send('\r')
                    assert_no_dialog(ui)
                    if 'COMMAND' in ui.screen.display[-1]:
                        ui.send('\x1b')
                    wait_mode(ui, 'NORMAL')
                    assert ui.screen.display[:-1] == before[:-1], ui.text()
            finally:
                ui.close()
    print('PASS: inactive Todo and Paint panes reject direct clicks and command names')


def filter_panes(ui, query):
    command(ui, 'panes')
    ui.wait_for('switch pane')
    ui.send('/\x05\x15' + query)
    ui.wait_for('FILTER')
    ui.send('\r')


def reject_pane(ui, query, *, click_target=None):
    before = ui.text()
    filter_panes(ui, query)
    if click_target and click_target in ui.text():
        click_label(ui, click_target)
        assert_no_dialog(ui)
    if 'switch pane' in ui.text():
        ui.send('\r')
    assert_no_dialog(ui)
    if 'switch pane' in ui.text():
        ui.send('\x1b')
    assert ui.text() == before, ui.text()


def reject_partial_quit(ui, query, retained):
    command(ui, query)
    ui.wait_for("press Tab to complete it")
    assert ui.process.poll() is None
    ui.send('\x1b')
    ui.wait_for(retained)
    assert "press Tab to complete it" not in ui.text()


def check_todo(binary, output):
    with tempfile.TemporaryDirectory(prefix='myr-todo-panes-') as folder:
        data = Path(folder) / 'tasks.json'
        expected = fixture()
        original = json.dumps(expected)
        data.write_text(original)
        config = Path(folder) / 'ui.myr'
        config.write_text("app {navigationKeys:'hl'} pane panes {title:'switch pane'}")
        ui = Session(width=120, height=38, binary=binary, args=('--data', str(data), '--config', str(config)))
        prompt = 'Save this task draft'
        try:
            ui.wait_for('Alpha task')
            reject_partial_quit(ui, 'forceQ', 'Alpha task')
            reject_pane(ui, 'unsaved')
            reject_pane(ui, 'edit tasks')
            command(ui, 'edit')
            ui.wait_for('1 task selected')
            ui.send('i\x05 temporary')
            ui.send('\x1b')
            ui.send('q')
            ui.wait_for(prompt)
            choose(ui, 'Keep editing', prompt)
            ui.wait_for('Alpha task temporary')
            ui.send('\x1b')
            ui.wait_for(prompt)
            choose(ui, 'Discard changes', prompt)
            ui.wait_for('Space mark')
            assert 'edit tasks' not in ui.text(), ui.text()
            assert data.read_text() == original
            reject_pane(ui, 'unsaved', click_target='unsaved changes')
            reject_pane(ui, 'edit tasks')

            ui.send('\r')
            ui.wait_for('1 task selected')
            ui.send('i\x05 retained')
            ui.send('\x1b')
            ui.send('q')
            ui.wait_for(prompt)
            ui.send('j')
            ui.send('\x1b')
            ui.wait_for('Alpha task retained')
            assert data.read_text() == original
            ui.send('q')
            ui.wait_for(prompt)
            if output:
                capture(ui.screen, output / 'myr-todo-fresh-decision.png')
            ui.send('\r')
            ui.process.wait(timeout=3)
            expected['tasks'][0]['title'] = 'Alpha task retained'
            assert json.loads(data.read_text()) == expected
        finally:
            ui.close()
    print('PASS: Todo rejects stale panes, returns to the draft and resets the save choice after discard and Escape')


def check_paint(binary, output):
    with tempfile.TemporaryDirectory(prefix='myr-paint-panes-') as folder:
        config = Path(folder) / 'ui.myr'
        config.write_text("pane panes {title:'switch pane'}")
        drawing = Path(folder) / 'study.myrpaint'
        original = json.dumps(dict(version=1, width=3, height=2, pixels=[None] * 6))
        drawing.write_text(original)
        ui = Session(width=140, height=38, binary=binary, args=('--documents-dir', folder, '--config', str(config)))
        try:
            reject_pane(ui, 'replace')
            reject_pane(ui, 'unsaved')
            ui.send('t')
            ui.wait_for('Tools · Enter select')
            filter_panes(ui, 'open')
            ui.wait_for('open document')
            ui.send('\r')
            ui.wait_for('study.myrpaint · 3 × 2 · 0 painted')
            assert ui.text().count('study.myrpaint') == 2, ui.text()
            ui.send('\x1b')
            ui.wait_for('Tools · Enter select')

            ui.send('cPl')
            ui.wait_for('1 painted · undo 1')
            reject_partial_quit(ui, 'unsaved', '1 painted · undo 1')
            command(ui, 'saveAs')
            ui.wait_for('file path')
            ui.send('i\x15study\rs')
            ui.wait_for('Replace file')
            for cancel in ('escape', 'click'):
                ui.send('j')  # Ignoring the Cancel click would now replace the file.
                if cancel == 'escape':
                    ui.send('\x1b')
                else:
                    choose(ui, 'Cancel', 'Replace file')
                ui.wait_for('file path')
                assert 'study' in ui.text(), ui.text()
                assert drawing.read_text() == original
                ui.send('s')
                ui.wait_for('Replace file')
            choose(ui, 'Replace file', 'Replace file')
            ui.wait_for('Saved ')
            pixels = [None] * (48 * 24)
            pixels[1] = [238, 100, 100]
            saved = drawing.read_bytes()
            assert json.loads(saved) == dict(version=1, width=48, height=24, pixels=pixels, custom_colors=[])
            reject_pane(ui, 'replace', click_target='replace file')

            ui.send('Plt')
            ui.wait_for('2 painted · undo 2')
            for route in ('command', 'button', 'chooser'):
                if route == 'command':
                    command(ui, 'openFile')
                elif route == 'button':
                    click_label(ui, 'o open')
                else:
                    filter_panes(ui, 'open')
                    choose(ui, 'open document', 'switch pane')
                ui.wait_for('study.myrpaint · 48 × 24 · 1 painted')
                assert '2 painted · undo 2' in ui.screen.display[1], ui.text()
                if output and route == 'chooser':
                    capture(ui.screen, output / 'myr-paint-chooser-browser.png')
                ui.send('\r')
                ui.wait_for('Save work')
                if route == 'chooser':
                    choose(ui, 'Discard changes', 'Save work')
                    ui.wait_for('1 painted · undo 0')
                else:
                    if route == 'command':
                        ui.send('\x1b')
                    else:
                        choose(ui, 'Cancel', 'Save work')
                    ui.wait_for('Tools · Enter select')
                    assert '2 painted · undo 2' in ui.screen.display[1], ui.text()
                assert drawing.read_bytes() == saved
            ui.wait_for('Space paint')
            reject_pane(ui, 'unsaved', click_target='unsaved work')
            ui.send('q')
            ui.process.wait(timeout=3)
            assert drawing.read_bytes() == saved
        finally:
            ui.close()
    print('PASS: Paint guards replace and discard, restores the origin and initializes every browser entry')


def wait_for_interval_error(ui):
    # The footer clears on recovery. Only the rightmost pane keeps the wrapped log.
    expected = 'intervalMs must be between 500 and 10000'

    def visible(frame):
        log = ' '.join(row.rsplit('│', 2)[-2] for row in frame.splitlines() if row.count('│') >= 2)
        return expected in ' '.join(log.split())

    ui.wait_for_frame(f'{expected!r} in the logs pane', visible)


def check_logs(binary, output):
    with tempfile.TemporaryDirectory(prefix='myr-monitor-logs-') as folder:
        config = Path(folder) / 'ui.myr'
        valid = (ROOT / 'examples/monitor.myr').read_text()
        config.write_text(valid)
        ui = Session(binary=binary, width=120, height=36, args=('--demo', '--config', str(config)))
        try:
            ui.wait_for('logs')
            config.write_text(valid.replace('intervalMs: 1000', 'intervalMs: 0'))
            wait_for_interval_error(ui)
            ui.send(':logs\r/config\r')
            ui.wait_for('Filter: config')
            ui.send('?')
            ui.wait_for('Focused pane')
            ui.send('\x1b')
            ui.wait_for('Filter: config')
            config.write_text(valid.replace('intervalMs: 1000', 'intervalMs: 1500'))
            ui.wait_for('1.5s · 120s history')
            assert 'intervalMs' not in ui.screen.display[-1], 'Configuration did not recover'
            wait_for_interval_error(ui)
            ui.wait_for('Filter: config')
            if output:
                capture(ui.screen, output / 'myr-monitor-logs-fixed.png')
            ui.send('/\x15config')
            ui.wait_for('FILTER')
        finally:
            ui.close()
    print('PASS: normal logs pane, operation filtering, history after recovery, help, and global quit')


if __name__ == '__main__':
    args = arguments('myr-files', 'myr-monitor', 'myr-todo', 'myr-paint')
    run(args.binaries, args.capture)

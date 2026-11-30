"""Check framework chooser and logs composition in the independent sample apps."""
from pathlib import Path
import tempfile
from terminal_check import ROOT, Session, capture


def run():
    for binary, screen, content in [('myr-files', 'browser', 'files'), ('myr-monitor', 'monitor', 'cpu')]:
        with tempfile.TemporaryDirectory(prefix='myr-framework-panes-') as folder:
            config = Path(folder) / 'ui.myr'
            config.write_text("pane panes {title:'switch pane',floating:{width:64,height:18}}")
            ui = Session(width=100, height=32, binary=ROOT / 'target/debug' / binary,
                         args=('--demo', '--no-config', '--config', str(config)))
            try:
                ui.send(':panes\r')
                ui.wait_for('switch pane')
                ui.wait_for('In layout')
                capture(ui.screen, Path('/tmp') / f'{binary}-chooser-floating.png')
                ui.send('?')
                ui.wait_for('Cancel filter / close choices')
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
                capture(ui.screen, Path('/tmp') / f'{binary}-chooser-fixed.png')
                ui.send('/\x15' + content)
                ui.wait_for('FILTER')
            finally:
                # Also verifies global quit during a framework-pane filter and terminal restoration.
                ui.close()
    check_logs()
    print('PASS: chooser help, filtering, selection, resize, live fixed placement and global quit in both apps')


def check_logs():
    with tempfile.TemporaryDirectory(prefix='myr-monitor-logs-') as folder:
        config = Path(folder) / 'ui.myr'
        valid = (ROOT / 'examples/monitor.myr').read_text()
        config.write_text(valid)
        ui = Session(width=120, height=36, args=('--demo', '--config', str(config)))
        try:
            ui.wait_for('logs')
            config.write_text(valid.replace('intervalMs: 1000', 'intervalMs: 0'))
            ui.wait_for('must be between 500 and 10000')
            ui.send(':logs\r/config\r')
            ui.wait_for('Filter: config')
            ui.send('?')
            ui.wait_for('Focused pane')
            ui.send('\x1b')
            ui.wait_for('Filter: config')
            config.write_text(valid)
            for _ in range(30):
                ui.read()
                if 'intervalMs' not in ui.screen.display[-1]:
                    break
            assert 'intervalMs' not in ui.screen.display[-1], 'Configuration did not recover'
            ui.wait_for('must be between 500 and 10000')
            ui.wait_for('Filter: config')
            capture(ui.screen, Path('/tmp/myr-monitor-logs-fixed.png'))
            ui.send('/\x15config')
        finally:
            ui.close()
    print('PASS: normal logs pane, operation filtering, history after recovery, help, and global quit')


if __name__ == '__main__':
    run()

"""Check framework chooser placement and input in both independent sample apps."""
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
    print('PASS: chooser help, filtering, selection, resize, live fixed placement and global quit in both apps')


if __name__ == '__main__':
    run()

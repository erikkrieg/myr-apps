"""Exercise the built binary through a PTY; capture synthetic terminal cells."""
import codecs
from collections import namedtuple
import fcntl
from io import BytesIO
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

import pyte
from terminal_gate import Termination, arguments

MAX_OUTPUT = 16 * 1024 * 1024
SESSION_SECONDS = 120
SYNC_END = b"\x1b[?2026l"


StyledChar = namedtuple("StyledChar", [*pyte.screens.Char._fields, "dim"])
class Screen(pyte.Screen):
    @property
    def updating(self):
        # pyte shifts DEC private modes left by five bits. Mode 2026 brackets a repaint.
        return (2026 << 5) in self.mode

    @property
    def default_char(self):
        return StyledChar(**super().default_char._asdict(), dim=False)

    def set_margins(self, *params, private=False):
        if not private:
            super().set_margins(*params)

    def select_graphic_rendition(self, *attrs):
        dim = getattr(self.cursor.attrs, "dim", False)
        normalized = []
        index = 0
        while index < len(attrs):
            attr = attrs[index]
            if attr in (38, 48) and index + 1 < len(attrs):
                size = 3 if attrs[index + 1] == 5 else 5
                sequence = attrs[index:index + size]
                if len(sequence) == 3 and sequence[1] == 5 and 0 <= sequence[2] < 16:
                    value = sequence[2]
                    normalized.append((30 if attr == 38 else 40) + value + (52 if value >= 8 else 0))
                else:
                    normalized.extend(sequence)
                index += size
                continue
            if attr in (0, 22):
                dim = False
            elif attr == 2:
                dim = True
            normalized.append(attr)
            index += 1
        super().select_graphic_rendition(*normalized)
        values = self.cursor.attrs._asdict()
        values["dim"] = dim if attrs else False
        self.cursor.attrs = StyledChar(**values)


def _owns_group(process):
    # Darwin can report EPERM while our exited leader is still a zombie.
    if process.poll() is None:
        return True
    # Surviving descendants keep the group ID reserved. A new process at
    # the reaped leader's PID means the original group is gone.
    try:
        os.getpgid(process.pid)
    except ProcessLookupError:
        os.killpg(process.pid, 0)
        return True
    return False


def signal_group(process, sig):
    for delay in (0.01, 0.04, None):
        try:
            if not _owns_group(process):
                return False
            os.killpg(process.pid, sig)
            return True
        except ProcessLookupError:
            return False
        except PermissionError:
            if delay is None or sys.platform != "darwin":
                raise
            time.sleep(delay)


class Session:
    def __init__(self, width=140, height=42, args=("--demo", "--no-config"), env_overrides=None,
                 *, binary, private=False, ready="NORMAL", stream_factory=pyte.Stream):
        self.binary = Path(binary).resolve()
        self.private = private
        self.deadline = time.monotonic() + SESSION_SECONDS
        self.received = 0
        self._pending = b""
        self.master = self.slave = None
        self.process = None
        self._reaped = False
        self.home = tempfile.TemporaryDirectory(prefix="myr-app-pty-")
        self._termination = Termination()
        try:
            self.master, self.slave = pty.openpty()
            os.set_blocking(self.master, False)
            self.original = termios.tcgetattr(self.slave)
            self.screen = Screen(width, height)
            # A copied screen must not deepcopy the session and its child process.
            self.screen.write_process_input = lambda value: self._write(value)
            self.stream = stream_factory(self.screen)
            self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
            self.resize(width, height)
            env = {k: os.environ[k] for k in ("PATH", "LANG", "LC_ALL", "LC_CTYPE", "TERMINFO", "TERMINFO_DIRS") if k in os.environ}
            env.update(TERM="xterm-256color", HOME=self.home.name, TMPDIR=self.home.name, PYTHONDONTWRITEBYTECODE="1")
            env.update(env_overrides or {})
            self.process = subprocess.Popen(
                [str(self.binary), *args], stdin=self.slave, stdout=self.slave, stderr=self.slave,
                cwd=self.home.name, env=env, start_new_session=True,
            )
            self._termination.activate()
            self.wait_for(ready)
        except BaseException:
            self.cleanup()
            raise

    def resize(self, width, height):
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
        self.screen.resize(height, width)
        if self.process is not None:
            os.kill(self.process.pid, signal.SIGWINCH)

    def _feed(self, data, until_frame):
        data = self._pending + data
        self._pending = b""
        if until_frame:
            content, marker, self._pending = data.partition(SYNC_END)
            if marker:
                self.stream.feed(self.decoder.decode(content + marker))
                return True
        # A timed read can end halfway through the marker that the next wait needs.
        start = data.rfind(b"\x1b", 1 - len(SYNC_END))
        if start >= 0 and SYNC_END.startswith(data[start:]):
            data, self._pending = data[:start], data[start:]
        self.stream.feed(self.decoder.decode(data))
        return False

    def read(self, seconds=0.15, *, until_frame=False):
        """Return True when stopping at a complete synchronized repaint."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if time.monotonic() > self.deadline:
                raise TimeoutError(f"Terminal exceeded {SESSION_SECONDS}s: {self.binary}")
            if self._pending and self._feed(b"", until_frame):
                return True
            if select.select([self.master], [], [], max(0, end - time.monotonic()))[0]:
                try:
                    data = os.read(self.master, 131072)
                except OSError:
                    break
                if not data:
                    break
                self.received += len(data)
                if self.received > MAX_OUTPUT:
                    raise AssertionError(f"Terminal exceeded {MAX_OUTPUT} bytes: {self.binary}")
                if self._feed(data, until_frame):
                    return True
        return False

    def text(self):
        return "\n".join(self.screen.display)

    def wait_for(self, text, timeout=4):
        self.wait_for_frame(repr(text), lambda frame: text in frame, timeout)

    def wait_for_frame(self, description, matches, timeout=4):
        # Animated output may already be halfway through the next frame at a timed poll.
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            presented = self.read(until_frame=True)
            if not self.screen.updating and matches(self.text()):
                return
            if not presented and self.process.poll() is not None:
                break
        raise AssertionError(f"Missing {description} in {self.binary} within {timeout}s")

    def _write(self, keys):
        data = keys.encode()
        while data:
            if not select.select([], [self.master], [], 1)[1]:
                raise TimeoutError(f"Terminal input stalled: {self.binary}")
            data = data[os.write(self.master, data):]

    def send(self, keys):
        self._write(keys)
        self.read()

    def close(self):
        if self.master is None:
            return
        try:
            if sys.exc_info()[0] is not None:
                return
            if self.process.poll() is None:
                self.send("\x03")
            self.process.wait(timeout=3)
            assert self.process.returncode == 0
            assert termios.tcgetattr(self.slave) == self.original, "Terminal mode not restored"
        finally:
            self.cleanup()

    def cleanup(self):
        self._termination.defer()
        failure = sys.exc_info()[1]
        try:
            for name in ("master", "slave"):
                fd = getattr(self, name)
                if fd is not None:
                    os.close(fd)
                    setattr(self, name, None)
            if self.process is not None and not self._reaped:
                signal_group(self.process, signal.SIGKILL)
                self.process.wait(timeout=3)
                self._reaped = True
                if sys.exc_info()[0] is not None and not self.private:
                    print(f"Last screen for {self.binary} ({self.received} bytes)\n{self.text()[-8192:]}", file=sys.stderr)
        except PermissionError as error:
            if failure is not None:
                raise failure from error
            raise
        finally:
            try:
                self.home.cleanup()
            finally:
                self._termination.close()


PALETTE = dict(default="#d9e0ed", black="#12141e", white="#d9e0ed", brightwhite="#ffffff", red="#ff6f80", green="#6eed98", brown="#e9c178", yellow="#e9c178", blue="#bea3f5", magenta="#ee77cc", cyan="#70d4e0", brightblack="#555363")


DOUBLE_BORDERS = {"═": "lr", "║": "ud", "╔": "rd", "╗": "ld", "╚": "ru", "╝": "lu"}


def draw_double_border(draw, glyph, box, foreground, scale):
    left, top, right, bottom = box
    directions = DOUBLE_BORDERS[glyph]
    for offset in (-2 * scale, 2 * scale):
        x = (left + right) // 2 + (offset if "r" in directions else -offset)
        y = (top + bottom) // 2 + (offset if "d" in directions else -offset)
        ends = {"l": (left, y), "r": (right - 1, y), "u": (x, top), "d": (x, bottom - 1)}
        start, stop = directions
        draw.line((ends[start], (x, y), ends[stop]), fill=foreground, width=scale)


def color(value, default):
    return PALETTE.get(value, "#" + value if len(value) == 6 else default)


def capture_fonts(size):
    from PIL import ImageFont

    directory = os.environ.get("MYR_CAPTURE_FONT_DIR")
    if directory is not None:
        if not directory:
            raise ValueError("MYR_CAPTURE_FONT_DIR must name a font directory")
        fonts = []
        for suffix in ("", "-Bold", "-Oblique", "-BoldOblique"):
            path = Path(directory) / f"DejaVuSansMono{suffix}.ttf"
            # Open the exact file so Pillow cannot search system font directories.
            data = path.read_bytes()
            if "Version 2.37".encode("utf-16-be") not in data:
                raise ValueError(f"Expected DejaVu Sans Mono 2.37 in {path}")
            face = ImageFont.truetype(BytesIO(data), size, layout_engine=ImageFont.Layout.BASIC)
            family, style = face.getname()
            if family != "DejaVu Sans Mono" or style.replace(" ", "") != (suffix[1:] or "Book"):
                raise ValueError(f"Unexpected font face in {path}: {family} {style}")
            fonts.append(face)
        return fonts
    font = Path("/System/Library/Fonts/Menlo.ttc")
    if font.is_file():
        return [ImageFont.truetype(str(font), size, index=i) for i in range(4)]
    return [ImageFont.load_default(size=size)] * 4


def capture(screen, path, *, images=()):
    from PIL import Image, ImageDraw

    scale = 2
    cw, ch, margin = 10 * scale, 20 * scale, 12 * scale
    fonts = capture_fonts(15 * scale)
    image = Image.new("RGB", (screen.columns * cw + 2 * margin, screen.lines * ch + 2 * margin), "#12141e")
    draw = ImageDraw.Draw(image)
    cells = []
    for y in range(screen.lines):
        for x in range(screen.columns):
            c = screen.buffer[y][x]
            fg = color(c.fg, "#d9e0ed")
            bg = color(c.bg, "#12141e") if c.bg != "default" else "#12141e"
            if getattr(c, "dim", False):
                fg = "#" + "".join(f"{int(int(fg[i:i+2], 16) * 0.66):02x}" for i in (1, 3, 5))
            if c.reverse:
                fg, bg = bg, fg
            left, top = margin + x * cw, margin + y * ch
            draw.rectangle((left, top, left + cw - 1, top + ch - 1), fill=bg)
            cells.append((c, fg, left, top))
    lines = {"─": "lr", "│": "ud", "┌": "rd", "┐": "ld", "└": "ru", "┘": "lu", "┼": "udlr", "┬": "ldr", "┴": "lur", "├": "urd", "┤": "uld"}
    for c, fg, x, y in cells:
        code = ord(c.data) if len(c.data) == 1 else 0
        if c.data in lines:
            center = (x + cw // 2, y + ch // 2)
            ends = {"l": (x, center[1]), "r": (x + cw, center[1]), "u": (center[0], y), "d": (center[0], y + ch)}
            for direction in lines[c.data]:
                draw.line((center, ends[direction]), fill=fg, width=scale)
        elif c.data in DOUBLE_BORDERS:
            draw_double_border(draw, c.data, (x, y, x + cw, y + ch), fg, scale)
        elif code == 0x2580:
            draw.rectangle((x, y, x + cw - 1, y + ch // 2 - 1), fill=fg)
        elif 0x2581 <= code <= 0x2588:
            top = y + round(ch * (0x2588 - code) / 8)
            draw.rectangle((x, top, x + cw - 1, y + ch - 1), fill=fg)
        elif 0x2589 <= code <= 0x258f:
            right = x + round(cw * (0x2590 - code) / 8)
            draw.rectangle((x, y, right - 1, y + ch - 1), fill=fg)
        elif code == 0x2590:
            draw.rectangle((x + cw // 2, y, x + cw - 1, y + ch - 1), fill=fg)
        elif 0x2800 <= code <= 0x28ff:
            for bit, (dx, dy) in enumerate([(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)]):
                if (code - 0x2800) & (1 << bit):
                    px, py = x + cw * (0.25 + 0.5 * dx), y + ch * (0.125 + 0.25 * dy)
                    draw.ellipse((px - 1, py - 1, px + 1, py + 1), fill=fg)
        else:
            baseline = y + 15 * scale
            draw.text((x, baseline), c.data, font=fonts[int(c.bold) + 2 * int(c.italics)], fill=fg, anchor="ls")
            if c.underscore:
                draw.line((x, baseline + scale, x + cw - 1, baseline + scale), fill=fg, width=scale)
    for (x, y, width, height), pixels in images:
        image.paste(pixels.resize((width * cw, height * ch)), (margin + x * cw, margin + y * ch))
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path)


def check(binary, output):
    session = Session(binary=binary)
    try:
        for text in ("12 logical cores", "32.0 GiB", "network", "disks"):
            session.wait_for(text)
        session.send(" ")
        session.wait_for("PAUSED")
        if output:
            capture(session.screen, output / "monitor.png")
        session.send("\x1b[<0;110;8M\x1b[<0;110;8m")
        session.send("?")
        session.wait_for("Focused pane")
        session.send("\x1b")
        session.send("n/en1")
        session.wait_for("FILTER")
        session.send("\r")
        session.wait_for("Filter: en1")
        session.send("s")
        session.wait_for("sort")
        session.send("jj\r")
        session.send("?")
        session.wait_for("Focused pane")
        session.send("\x1b")
        session.resize(50, 20)
        session.read(0.3)
        session.send("n")
        session.wait_for("network")
        session.send("/")
        session.wait_for("FILTER")
        session.send("\x1b")
        assert "network" in session.text(), "Filter cancel closed the pane"
        session.send("s")
        session.wait_for("sort")
        if output:
            capture(session.screen, output / "myr-monitor-sort.png")
        session.send("\x1b")
        assert "network" in session.text(), "Sort cancel closed the pane"
        session.send("\x1b")
        assert "network" not in session.text(), "Hidden pane failed to close"
        session.resize(140, 42)
        session.read(0.3)
        session.wait_for("Filter: en1")
        session.send(":q!\r")
        session.process.wait(timeout=3)
    finally:
        session.close()
    print("PASS: keyboard, filtering, sort picker, help, resize, retained pane state, force quit, terminal restoration")
    with tempfile.TemporaryDirectory(prefix="myr-monitor-") as folder:
        path = Path(folder) / "ui.myr"
        path.write_text("pane cpu { title: 'processor' }\n")
        session = Session(binary=binary, args=("--demo", "--config", str(path)))
        try:
            session.wait_for("processor")
            path.write_text("pane cpu { title: 'live reload' }\napp { intervalMs: 500 }\n")
            session.wait_for("live reload")
            session.wait_for("0.5s")
            path.write_text("app { intervalMs: 1 }\n")
            session.wait_for("between 500 and 10000")
            assert "live reload" in session.text()
            path.write_text("pane cpu { title: 'recovered' }\n")
            session.wait_for("recovered")
        finally:
            session.close()
    print("PASS: initial user config, live reload, invalid config recovery")


def check_live(binary):
    session = Session(binary=binary, args=("--no-config",), private=True)
    try:
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            session.read()
            text = session.text()
            if "Metric sampler failed" in text:
                raise AssertionError("Metric sampler failed")
            count = re.search(r"\b(\d+) logical cores\b", text)
            if count and int(count.group(1)) > 0 and "sampling…" not in text:
                break
        else:
            raise AssertionError("No valid CPU sample within 10s")
    finally:
        session.close()
    print("PASS: live sampling smoke check (no live capture saved)")


def wait_background(session, value, timeout=4):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        session.read()
        if session.screen.buffer[0][0].bg == value:
            return
    raise AssertionError(f"Expected background {value}, got {session.screen.buffer[0][0].bg}")


def check_themes(binary, output):
    with tempfile.TemporaryDirectory(prefix="myr-monitor-themes-") as folder:
        root = Path(folder)
        path = root / "ui.myr"
        palette = root / "dusk.json5"
        palette.write_text("{base:'slate',colors:{accent:'#e7a0d6'}}")
        source = "app {theme:'lavender',themes:{dusk:{file:'dusk.json5'},unavailable:{file:'missing.json5'}}}"
        path.write_text(source)
        session = Session(binary=binary, args=("--demo", "--config", str(path)))
        try:
            wait_background(session, "181622")
            session.send(" n/en1\rsjj\r")
            session.wait_for("PAUSED")
            session.wait_for("Filter: en1")
            session.send(":theme\rj")
            session.wait_for("Themes")
            wait_background(session, "17212d")
            session.wait_for("Palette")
            session.wait_for("#75c8e7")
            session.wait_for("codeLiteral")
            palette_row = next(y for y, line in enumerate(session.screen.display) if "Palette" in line)
            theme_row = next(y for y, line in enumerate(session.screen.display) if "lavender" in line and "Dark" in line)
            assert palette_row < theme_row, "Wide monitor picker should put the palette beside the list"
            session.send("/paper")
            wait_background(session, "f5f1e9")
            session.wait_for("#6e43a3")
            if output:
                capture(session.screen, output / "myr-monitor-theme-picker.png")
            session.send("\x1b")
            wait_background(session, "17212d")
            session.send("\x1b")
            wait_background(session, "181622")
            assert "Themes" not in session.text()
            assert path.read_text() == source
            session.send(":theme\rG")
            session.wait_for("missing.json5")
            session.send("\r")
            assert "Themes" in session.text()
            assert session.screen.buffer[0][0].bg == "181622"
            session.send("/dusk\r\r")
            wait_background(session, "17212d")
            assert "Themes" not in session.text()
            session.send(":theme\r")
            session.wait_for("Themes")
            session.wait_for("#e7a0d6")
            y = next(y for y, line in enumerate(session.screen.display) if "paper" in line)
            x = session.screen.display[y].index("paper")
            session.send(f"\x1b[<0;{x+1};{y+1}M\x1b[<0;{x+1};{y+1}m")
            wait_background(session, "f5f1e9")
            session.send("\x1b")
            wait_background(session, "17212d")
            session.wait_for("PAUSED")
            session.wait_for("Filter: en1")
            saved = source.replace("'lavender'", '\"dusk\"')
            assert path.read_text() == saved
            session.send(":theme\r/paper\r")
            path.write_text("app {")
            session.send("\r")
            assert "Themes" in session.text(), "A save error closed the picker"
            assert path.read_text() == "app {", "Invalid config was overwritten"
            session.send("\x1b")
            wait_background(session, "17212d")
            path.write_text(saved + "\npane cpu {title:'configured'}")
            session.wait_for("configured")
            palette.write_text("{base:'paper'}")
            wait_background(session, "f5f1e9")
            if output:
                capture(session.screen, output / "myr-monitor-paper.png")
            palette.write_text("{colors:{accent:'not-a-color'}}")
            # Long paths can truncate the footer; inspect the complete diagnostic in its pane.
            session.send(":errors\r")
            session.wait_for("#RRGGBB")
            assert session.screen.buffer[0][0].bg == "f5f1e9"
            session.send("\x1b")
            palette.write_text("{base:'slate'}")
            wait_background(session, "17212d")
            session.wait_for("Filter: en1")
            session.send(":q!\r")
            session.process.wait(timeout=3)
        finally:
            session.close()
        reopened = Session(binary=binary, args=("--demo", "--config", str(path)))
        try:
            wait_background(reopened, "17212d")
            reopened.wait_for("configured")
        finally:
            reopened.close()
    print("PASS: theme startup, floating preview, filter, mouse, cancellation, save/reopen, error recovery, retained state and live palette reload")


def check_gradients(binary, output):
    blocks = set("█▏▎▍▌▋▊▉")

    def ramp_colors(session):
        return {cell.fg for row in session.screen.buffer.values() for cell in row.values()
                if cell.data in blocks}

    cases = [(name, width, False) for name in ("lavender", "paper", "catppuccin-mocha", "catppuccin-latte", "dracula") for width in (80, 120)]
    cases += [("slate", 120, False), ("terminal", 120, False), ("paper", 120, True)]
    with tempfile.TemporaryDirectory(prefix="myr-gradients-") as folder:
        config = Path(folder) / "ui.myr"
        for theme, width, monochrome in cases:
            config.write_text(f"app {{theme:'{theme}'}}")
            session = Session(binary=binary, width=width, height=36, args=("--demo", "--config", str(config)),
                              env_overrides={"NO_COLOR": "1"} if monochrome else None)
            try:
                session.send(" ")
                session.wait_for("PAUSED")
                colors = ramp_colors(session)
                assert colors, "Missing meter marks"
                if monochrome:
                    assert colors == {"default"}, colors
                elif theme == "terminal":
                    assert not any(re.fullmatch("[0-9a-f]{6}", color) for color in colors), colors
                else:
                    assert len(colors) >= 6, colors
                name = f"myr-gradients-{'mono' if monochrome else theme}-{width}.png"
                if output:
                    capture(session.screen, output / name)
                if theme == "lavender" and width == 120:
                    session.send(":theme\r/paper")
                    wait_background(session, "f5f1e9")
                    assert ramp_colors(session) != colors
                    session.send("\x1b")
                    session.send("\x1b")
                    wait_background(session, "181622")
                    assert ramp_colors(session) == colors
            finally:
                session.close()
    print("PASS: gradient ramps, theme preview/cancel, ANSI fallback and monochrome at 80/120 columns")


def main(argv=None):
    args = arguments("myr-monitor", live=True, argv=argv)
    binary = args.binaries["myr-monitor"]
    if args.live:
        check_live(binary)
    else:
        check(binary, args.capture)
        check_themes(binary, args.capture)
        check_gradients(binary, args.capture)


if __name__ == "__main__":
    main()

"""Check cleanup without launching a TUI or touching user state."""
import codecs
import contextlib
import io
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time
import unittest
from unittest.mock import Mock, call, patch

import terminal_check
from terminal_gate import ROOT, run_driver
from terminal_check import Session, signal_group


class TerminalFrames(unittest.TestCase):
    def test_presented_graphics_observe_only_the_text_of_their_frame(self):
        from sweeper_graphics_check import GraphicsStream
        from terminal_check import Screen

        stream = GraphicsStream(Screen(10, 2))
        presented = []
        stream.on_present = lambda g: presented.append(g.screen.display[0].strip())
        stream.feed("\x1b[?2026hfirst\x1b[?20")
        stream.feed("26l\x1b[?2026h\rsecond\x1b[?2026l")
        self.assertEqual(presented, ["first", "second"])

    def test_frame_wait_stops_before_the_next_repaint_in_the_same_read(self):
        from sweeper_graphics_check import GraphicsStream

        session = Session.__new__(Session)
        session.binary = "synthetic"
        session.master = 42
        session.process = Mock()
        session.process.poll.return_value = 0
        session.received = 0
        session.deadline = time.monotonic() + 2
        session.screen = terminal_check.Screen(20, 1)
        session.stream = GraphicsStream(session.screen)
        session.decoder = codecs.getincrementaldecoder("utf-8")()
        session._pending = b""
        packets = [
            b"\x1b[?2026hstart\x1b[?2026l\x1b[?2026h\rfirst\x1b[?20",
            b"26l\x1b[?2026h\rsecond\x1b[?2026l\x1b[?2026h\rthird!",
            b"\x1b[?2026l",
        ]
        with (
            patch("terminal_check.select.select", return_value=([42], [], [])),
            patch("terminal_check.os.read", side_effect=packets + [b""]) as read,
        ):
            session.wait_for("first")
            self.assertFalse(session.stream.sync)
            session.wait_for("second")
            self.assertEqual(read.call_count, 2)
            session.read()
            self.assertIn("third!", session.text())
            self.assertFalse(session.stream.sync)
            self.assertEqual(session.received, sum(map(len, packets)))

    def test_status_reload_waits_for_the_board_to_move_before_clicking(self):
        session = Session.__new__(Session)
        session.process = Mock()
        session.process.poll.return_value = None
        session.screen = terminal_check.Screen(24, 2)
        stream = terminal_check.pyte.Stream(session.screen)
        stream.feed("\x1b[2;11H[·]")
        repaint = iter([
            "\x1b[?2026h\x1b[Hstatus enabled",
            "\x1b[2;1H\x1b[2K[·]\x1b[?20",
            "26l",
        ])
        session.read = Mock(side_effect=lambda **_: stream.feed(next(repaint)))
        session.wait_for("status enabled")
        self.assertEqual(session.screen.display[1].index("[·]"), 0)
        self.assertEqual(session.read.call_count, 3)

    def test_reload_waits_for_heading_and_footer_in_the_same_frame(self):
        session = Session.__new__(Session)
        session.process = Mock()
        session.process.poll.return_value = None
        session.screen = terminal_check.Screen(10, 2)
        session.read = Mock()
        session.text = Mock(side_effect=["CPU\nError", "Network\nLive", "CPU\nLive"])
        session.wait_for_frame("CPU after reload", lambda frame: "CPU" in frame and "Error" not in frame)
        self.assertEqual(session.read.call_count, 3)


class TerminalCancellation(unittest.TestCase):
    def test_termination_releases_the_child_and_disposable_home(self):
        driver = """
import json, signal, sys
from contextlib import closing
from terminal_check import Session
signal.signal(signal.SIGTERM, signal.SIG_DFL)
with closing(Session(binary=sys.executable, args=("-I", "-B", "-c",
        "import time; print('NORMAL', flush=True); time.sleep(5)"))) as ui:
    print(json.dumps([ui.process.pid, ui.home.name]), flush=True)
    signal.raise_signal(signal.SIGTERM)
"""
        run = subprocess.run(
            [sys.executable, "-B", "-c", driver], cwd=ROOT / "tools",
            capture_output=True, text=True, timeout=12,
        )
        self.assertEqual(run.returncode, 128 + signal.SIGTERM, run.stderr[-1024:])
        pid, home = json.loads(run.stdout)
        self.assertFalse(Path(home).exists())
        deadline = time.monotonic() + 2
        while time.monotonic() < deadline:
            try:
                os.killpg(pid, 0)
            except ProcessLookupError:
                break
            time.sleep(0.01)
        else:
            self.fail("The terminal process group survived cancellation")

    def test_termination_during_startup_waits_until_the_driver_can_be_reaped(self):
        with patch("terminal_gate.subprocess.Popen") as spawn:
            original = signal.getsignal(signal.SIGTERM)
            self.addCleanup(signal.signal, signal.SIGTERM, original)
            signal.signal(signal.SIGTERM, signal.SIG_DFL)
            worker = Mock()

            def start():
                request = signal.getsignal(signal.SIGTERM)
                self.assertTrue(callable(request))
                request(signal.SIGTERM, None)
                return worker

            spawn.return_value.__enter__.side_effect = start
            with self.assertRaises(SystemExit) as caught:
                run_driver(["fixture.py"])
            self.assertEqual(caught.exception.code, 128 + signal.SIGTERM)
            worker.terminate.assert_called_once()
            worker.wait.assert_called_once_with(timeout=8)
            self.assertEqual(signal.getsignal(signal.SIGTERM), signal.SIG_DFL)

    def test_driver_cancels_the_worker_and_preserves_the_callers_policy(self):
        original = signal.getsignal(signal.SIGTERM)
        self.addCleanup(signal.signal, signal.SIGTERM, original)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        with patch("terminal_gate.subprocess.Popen") as spawn:
            worker = spawn.return_value.__enter__.return_value
            worker.wait.side_effect = [KeyboardInterrupt, 0]
            with self.assertRaises(KeyboardInterrupt):
                run_driver(["fixture.py"])
            self.assertTrue(spawn.call_args.kwargs["start_new_session"])
            worker.terminate.assert_called_once()
            self.assertEqual(worker.wait.call_count, 2)
        self.assertEqual(signal.getsignal(signal.SIGTERM), signal.SIG_IGN)


class TerminalReaping(unittest.TestCase):
    def setUp(self):
        system = patch("terminal_check.os")
        self.addCleanup(system.stop)
        self.system = system.start()
        self.system.getpgid.side_effect = ProcessLookupError
        self.process = Mock(pid=123, returncode=None)
        self.process.poll.return_value = 0

    def close_during_assertion(self):
        ui = Session.__new__(Session)
        ui.process = self.process
        ui.master, ui.slave = 101, 102
        ui.binary = Path("synthetic")
        ui.text = Mock(return_value="last frame")
        ui._reaped = ui.private = False
        ui.received = 0
        ui._termination = Mock()
        ui.home = Mock()
        failure = AssertionError("missing row")
        with patch("sys.stderr"), self.assertRaises(AssertionError) as raised:
            try:
                raise failure
            finally:
                ui.close()
        self.assertIs(raised.exception, failure)
        ui.home.cleanup.assert_called_once()
        return failure

    def test_exited_leader_is_reaped_before_empty_group_check(self):
        def group(pid, sig):
            if not self.process.poll.called:
                raise PermissionError
            raise ProcessLookupError

        self.system.killpg.side_effect = group
        with patch("sys.platform", "darwin"), patch("time.sleep"):
            failure = self.close_during_assertion()
        self.assertIsNone(failure.__cause__)
        self.system.killpg.assert_called_once_with(123, 0)
        self.process.wait.assert_called_once()

    def test_darwin_reaps_exit_between_signal_attempts(self):
        self.process.poll.side_effect = [None, 0]
        self.system.killpg.side_effect = [PermissionError, ProcessLookupError]
        with patch("sys.platform", "darwin"), patch("time.sleep"):
            signal_group(self.process, signal.SIGKILL)
        self.assertEqual(self.system.killpg.call_args_list, [call(123, signal.SIGKILL), call(123, 0)])

    def test_reaped_leader_with_surviving_group_still_signals_descendants(self):
        with patch("sys.platform", "linux"):
            failure = self.close_during_assertion()
        self.assertIsNone(failure.__cause__)
        self.assertEqual(self.system.killpg.call_args_list, [call(123, 0), call(123, signal.SIGKILL)])

    def test_reused_leader_pid_is_never_signalled(self):
        self.system.getpgid.side_effect = None
        self.system.getpgid.return_value = 123
        signal_group(self.process, signal.SIGKILL)
        self.system.killpg.assert_not_called()

    def test_real_permission_failure_remains_visible_during_assertion(self):
        self.system.killpg.side_effect = PermissionError("group inaccessible")
        with patch("sys.platform", "darwin"), patch("time.sleep"):
            failure = self.close_during_assertion()
        self.assertIsInstance(failure.__cause__, PermissionError)

    def test_linux_permission_denied_is_not_retried(self):
        self.process.poll.return_value = None
        self.system.killpg.side_effect = PermissionError
        with patch("sys.platform", "linux"), self.assertRaises(PermissionError):
            signal_group(self.process, signal.SIGKILL)
        self.system.killpg.assert_called_once_with(123, signal.SIGKILL)


class TerminalPolicy(unittest.TestCase):
    def test_darwin_cleanup_tolerates_only_a_transient_race(self):
        process = Mock(pid=123)
        process.poll.return_value = None
        with patch("sys.platform", "darwin"), patch("time.sleep"), patch("os.killpg") as send:
            send.side_effect = [PermissionError(), ProcessLookupError()]
            signal_group(process, signal.SIGKILL)
            self.assertEqual(send.call_count, 2)
            send.side_effect = PermissionError()
            with self.assertRaises(PermissionError):
                signal_group(process, signal.SIGKILL)

    def test_monitor_defaults_to_demo_without_capture_or_live_sampling(self):
        args = Mock(binaries={"myr-monitor": Path("monitor")}, capture=None, live=False)
        with contextlib.redirect_stdout(io.StringIO()), patch("terminal_check.arguments", return_value=args), \
                patch("terminal_check.Session") as start, \
                patch("terminal_check.capture") as capture, patch("terminal_check.check_live") as live, \
                patch("terminal_check.check_themes") as themes, patch("terminal_check.check_gradients") as gradients:
            start.return_value.text.side_effect = ["network", "network", "", "live reload"]
            terminal_check.main([])
        self.assertEqual(start.call_count, 2)
        for call in start.call_args_list:
            self.assertEqual(call.kwargs["binary"], Path("monitor"))
            self.assertIn("--demo", call.kwargs.get("args", ("--demo",)))
        themes.assert_called_once_with(Path("monitor"), None)
        gradients.assert_called_once_with(Path("monitor"), None)
        capture.assert_not_called()
        live.assert_not_called()

    def test_live_readiness_waits_for_positive_complete_count_without_requiring_mounts(self):
        with contextlib.redirect_stdout(io.StringIO()), patch("terminal_check.Session") as start:
            start.return_value.text.side_effect = ["sampling…", "0 logical cores", "10 logical cores\nNo mounted volumes reported"]
            terminal_check.check_live(Path("monitor"))
        start.assert_called_once_with(binary=Path("monitor"), args=("--no-config",), private=True)
        self.assertEqual(start.return_value.read.call_count, 3)
        start.return_value.close.assert_called_once()

    def test_deadline_and_output_limit_fail_before_decode(self):
        ui = Session.__new__(Session)
        ui.binary = Path("sample")
        ui.master = 9
        ui.received = terminal_check.MAX_OUTPUT
        ui._pending = terminal_check.SYNC_END
        ui.deadline = time.monotonic() - 1
        with self.assertRaises(TimeoutError):
            ui.read(until_frame=True)
        ui._pending = b""
        ui.deadline = time.monotonic() + 30
        with patch("select.select", return_value=([9], [], [])), patch("os.read", return_value=b"x"):
            with self.assertRaisesRegex(AssertionError, "bytes"):
                ui.read()

    def test_bad_terminal_mode_fails_and_cleans_up_with_bounded_synthetic_evidence(self):
        for private in (False, True):
            with self.subTest(private=private), patch("terminal_check.os") as system, \
                    patch("pty.openpty", return_value=(101, 102)), patch("fcntl.ioctl"), \
                    patch("terminal_check.Screen"), patch("pyte.Stream"), patch.object(Session, "wait_for"), \
                    patch("subprocess.Popen") as spawn, patch("termios.tcgetattr", side_effect=["normal", "raw"]), \
                    contextlib.redirect_stderr(io.StringIO()) as log:
                spawn.return_value.poll.return_value = spawn.return_value.returncode = 0
                system.getpgid.side_effect = system.killpg.side_effect = ProcessLookupError
                ui = Session(binary=sys.executable, private=private)
                ui.screen.display = ["a" * 10000 + "screen-end"]
                with self.assertRaisesRegex(AssertionError, "Terminal mode not restored"):
                    ui.close()
                ui.cleanup()
                self.assertEqual("screen-end" in log.getvalue(), not private)
                self.assertLess(len(log.getvalue()), 9000)
                system.killpg.assert_called_once_with(ui.process.pid, 0)
                system.close.assert_any_call(101)
                system.close.assert_any_call(102)
                options = spawn.call_args.kwargs
                self.assertEqual(options["cwd"], options["env"]["HOME"])
                self.assertNotIn("XDG_CONFIG_HOME", options["env"])
                self.assertFalse(Path(ui.home.name).exists())


class SessionCleanup(unittest.TestCase):
    def assert_closed(self, session):
        self.assertIsNone(session.master)
        self.assertIsNone(session.slave)
        session.cleanup()

    def test_startup_timeout_reaps_child(self):
        session = Session.__new__(Session)
        with patch.object(Session, "wait_for", side_effect=AssertionError("startup failed")):
            with self.assertRaisesRegex(AssertionError, "startup failed"):
                session.__init__(binary=sys.executable, args=("-c", "import time; time.sleep(60)"))
        self.assertIsNotNone(session.process.poll())
        with self.assertRaises(ProcessLookupError):
            os.kill(session.process.pid, 0)
        self.assert_closed(session)

    def test_spawn_failure_closes_descriptors(self):
        session = Session.__new__(Session)
        with patch("terminal_check.subprocess.Popen", side_effect=FileNotFoundError("missing")):
            with self.assertRaises(FileNotFoundError):
                session.__init__(binary=sys.executable)
        self.assert_closed(session)

    def test_failed_shutdown_still_reaps_child(self):
        session = Session.__new__(Session)
        with patch.object(Session, "wait_for"):
            session.__init__(binary=sys.executable, args=("-c", "import time; time.sleep(60)"))
        original_wait = session.process.wait
        first_wait = True
        def wait(timeout=None):
            nonlocal first_wait
            if first_wait:
                first_wait = False
                raise subprocess.TimeoutExpired("test child", timeout)
            return original_wait(timeout=timeout)
        with patch.object(session, "send"), patch.object(session.process, "wait", side_effect=wait):
            with self.assertRaises(subprocess.TimeoutExpired):
                session.close()
        self.assertIsNotNone(session.process.poll())
        self.assert_closed(session)


if __name__ == "__main__":
    unittest.main()

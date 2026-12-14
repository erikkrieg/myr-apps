"""Check cleanup without launching a TUI or touching user state."""
import contextlib
import io
import os
from pathlib import Path
import signal
import subprocess
import sys
import time
import unittest
from unittest.mock import Mock, patch

import terminal_check
from terminal_check import Session, signal_group


class TerminalPolicy(unittest.TestCase):
    def test_darwin_cleanup_tolerates_only_a_transient_race(self):
        with patch("sys.platform", "darwin"), patch("time.sleep"), patch("os.killpg") as send:
            send.side_effect = [PermissionError(), ProcessLookupError()]
            signal_group(123, signal.SIGKILL)
            self.assertEqual(send.call_count, 2)
            send.side_effect = PermissionError()
            with self.assertRaises(PermissionError):
                signal_group(123, signal.SIGKILL)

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
        ui.deadline = time.monotonic() - 1
        with self.assertRaises(TimeoutError):
            ui.read()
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
                ui = Session(binary=sys.executable, private=private)
                ui.screen.display = ["a" * 10000 + "screen-end"]
                with self.assertRaisesRegex(AssertionError, "Terminal mode not restored"):
                    ui.close()
                ui.cleanup()
                self.assertEqual("screen-end" in log.getvalue(), not private)
                self.assertLess(len(log.getvalue()), 9000)
                system.killpg.assert_called_once_with(ui.process.pid, signal.SIGKILL)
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

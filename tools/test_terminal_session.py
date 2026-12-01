"""Check cleanup without launching a TUI or touching user state."""
import os
import subprocess
import sys
import unittest
from unittest.mock import patch

from terminal_check import Session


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
                session.__init__()
        self.assert_closed(session)

    def test_failed_shutdown_still_reaps_child(self):
        session = Session.__new__(Session)
        with patch.object(Session, "wait_for"):
            session.__init__(binary=sys.executable, args=("-c", "import time; time.sleep(60)"))
        original_wait = session.process.wait
        def wait(timeout=None):
            if timeout is not None:
                raise subprocess.TimeoutExpired("test child", timeout)
            return original_wait()
        with patch.object(session, "send"), patch.object(session.process, "wait", side_effect=wait):
            with self.assertRaises(subprocess.TimeoutExpired):
                session.close()
        self.assertIsNotNone(session.process.poll())
        self.assert_closed(session)


if __name__ == "__main__":
    unittest.main()

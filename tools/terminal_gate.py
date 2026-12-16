"""Resolve only the named sample binaries and opt in to disposable captures."""
import argparse
from contextlib import closing
import hashlib
import os
from pathlib import Path
import signal
import subprocess
import sys
import threading

if not __debug__:
    raise SystemExit("Enable Python assertions for the terminal tests")

ROOT = Path(__file__).resolve().parents[1]


def capture_directory(path):
    destination = Path(path).resolve()
    if destination.is_relative_to(ROOT):
        raise argparse.ArgumentTypeError("Choose a disposable output directory outside the checkout")
    if destination.exists() and (not destination.is_dir() or any(destination.iterdir())):
        raise argparse.ArgumentTypeError("Choose a new or empty directory for captures")
    return destination


def arguments(*names, checks=None, live=False, argv=None):
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary-dir", type=Path, required=True, help="Directory of prebuilt app executables")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--capture", type=capture_directory, help="New or empty directory outside the checkout")
    if live:
        mode.add_argument("--live", action="store_true", help="Run only the private live sampler check")
    if checks:
        parser.add_argument("--only", choices=checks, action="append")
    args = parser.parse_args(argv)
    args.binaries = {}
    for name in names:
        binary = (args.binary_dir / name).resolve()
        if not binary.is_file() or not os.access(binary, os.X_OK):
            parser.error(f"Expected an executable file: {binary}")
        digest = hashlib.sha256()
        with binary.open("rb") as stream:
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
        print(f"PTY {name} {binary} sha256={digest.hexdigest()}", file=sys.stderr, flush=True)
        args.binaries[name] = binary
    return args


class Termination:
    """Defer SIGTERM until a newly spawned process has a known owner."""

    def __init__(self):
        self._active = False
        self._pending = False
        if (threading.current_thread() is threading.main_thread()
                and signal.getsignal(signal.SIGTERM) == signal.SIG_DFL):
            signal.signal(signal.SIGTERM, self._request)

    def _request(self, signum, frame):
        if self._active:
            self._active = False
            raise SystemExit(128 + signum)
        self._pending = True

    def activate(self):
        self._active = True
        if self._pending:
            self._pending = False
            self._request(signal.SIGTERM, None)

    def defer(self):
        self._active = False

    def close(self):
        if signal.getsignal(signal.SIGTERM) == self._request:
            signal.signal(signal.SIGTERM, signal.SIG_DFL)
        if self._pending and sys.exc_info()[0] is None:
            raise SystemExit(128 + signal.SIGTERM)


def run_driver(arguments):
    command = [sys.executable, "-B", *arguments]
    print(f"PTY driver {arguments[0]}", file=sys.stderr, flush=True)
    with closing(Termination()) as stop, subprocess.Popen(
        command, cwd=ROOT, start_new_session=True,
    ) as child:
        try:
            stop.activate()
            status = child.wait()
        except (KeyboardInterrupt, SystemExit):
            stop.defer()
            child.terminate()
            try:
                child.wait(timeout=8)
            except subprocess.TimeoutExpired:
                child.kill()
            raise
        if status:
            raise subprocess.CalledProcessError(status, command)

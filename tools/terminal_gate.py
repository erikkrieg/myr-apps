"""Resolve only the named sample binaries and opt in to disposable captures."""
import argparse
import hashlib
import os
from pathlib import Path
import sys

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

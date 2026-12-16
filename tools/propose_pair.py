"""Prepare both Myr locks for review in a new, disposable copy of committed apps."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

from check_pair import ROOT, locked_input, locked_myr


def prepare(destination):
    if destination.is_relative_to(ROOT):
        raise ValueError("choose a new directory outside the checkout")
    destination.mkdir(mode=0o700)

    def run(*args):
        subprocess.run(args, cwd=destination, check=True, env=dict(os.environ, GIT_TERMINAL_PROMPT="0"))

    run("git", "init", "--quiet")
    run("git", "fetch", "--quiet", "--no-tags", "--depth=1", ROOT, "HEAD")
    run("git", "checkout", "--quiet", "--detach", "FETCH_HEAD")
    run("nix", "flake", "update", "myr", "--refresh")
    revision = locked_input(destination)["rev"]
    run("cargo", "update", "-p", "myr", "--precise", revision)
    if locked_myr(destination)["rev"] != revision:
        raise ValueError("lock refresh produced different revisions")
    print(f"Prepared Myr {revision} in {destination}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    try:
        prepare(parser.parse_args().destination.resolve())
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Cannot prepare proposed pair: {error}")

"""Run the complete synthetic terminal matrix with one set of binaries."""
import argparse
import os
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
DRIVERS = (
    "files_terminal_check", "terminal_check", "framework_panes_check",
    "sweeper_terminal_check", "paint_terminal_check", "todo_terminal_check",
    "read_terminal_check", "navigation_terminal_check", "monitor_terminal_check",
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, default=Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")) / "debug")
    args = parser.parse_args()
    if not __debug__:
        parser.error("Enable Python assertions for the terminal tests")
    subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", "tools",
                    "-p", "test_terminal*.py"], cwd=ROOT, check=True)
    for driver in DRIVERS:
        subprocess.run([sys.executable, "-B", ROOT / "tools" / (driver + ".py"),
                        "--binary-dir", args.binary_dir.resolve()], cwd=ROOT, check=True)


if __name__ == "__main__":
    main()

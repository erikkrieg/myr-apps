"""Exercise the two explicit exporters and the production catalog reader."""
import argparse
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile


LIMIT = 4 * 1024 * 1024
ROOT = Path(__file__).resolve().parents[1]


def read_output(path):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW), "rb") as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise ValueError("Expected a new regular file")
        data = stream.read(LIMIT + 1)
        if not 0 < len(data) <= LIMIT:
            raise ValueError("Invalid catalog size")
        return data


def check(root, binaries, config):
    env = {"HOME": str(root), "XDG_CONFIG_HOME": str(root), "TMPDIR": str(root)}

    def run(exe, *args, reject=False):
        result = subprocess.run(
            [exe, *args], cwd=root, env=env, stdin=subprocess.DEVNULL,
            capture_output=True, timeout=5, check=False,
        )
        assert (result.returncode > 0 if reject else result.returncode == 0), (
            exe.name, args, result.returncode
        )
        return result.stderr if reject else result.stdout

    export = "--export-catalog"
    for app, screen, pane, key, other in [
        ("myr-monitor", "monitor", "cpu", "showHistory", "preview"),
        ("myr-files", "browser", "preview", "wrap", "cpu"),
    ]:
        binary = binaries / app
        state = root / app
        state.mkdir()
        os.mkfifo(state / "ui.myr")
        if app == "myr-files":
            os.mkfifo(state / "bookmarks.json")
        output = root / f"{app} catalog.json"
        run(binary, export, reject=True)
        run(binary, export, "--demo", reject=True)
        run(binary, export, output, "--demo", reject=True)
        assert not os.path.lexists(output)
        run(binary, export, output)
        original = read_output(output)
        catalog = json.loads(original)
        panes = {p["definition"]["name"]["value"]: p for p in catalog["panes"]}
        assert pane in panes and other not in panes
        assert any(s["path"] == [key] and s["kind"] == "boolean" and s["description"]
                   for s in panes[pane]["settings"])
        link = state / "output"
        link.symlink_to(output)
        dangling = state / "dangling"
        dangling.symlink_to(state / "absent")
        for unsafe in (output, link, dangling, state, state / "ui.myr"):
            run(binary, export, unsafe, reject=True)
        assert link.is_symlink() and read_output(output) == original
        assert dangling.is_symlink() and not dangling.exists()

        source = root / f"{app}.myr"
        source.write_text(f"app {{startScreen:'{screen}'}}\npane {pane} {{{key}:false}}\n")
        run(config, "check", source, "--catalog", output)
        info = json.loads(run(config, "explain", source, "--catalog", output,
                              "--screen", screen, "--pane", pane, "--setting", "/" + key))
        assert info["value"] == "false" and info["layer"] == "UserPane" and info["description"]
        invalid = root / "invalid.myr"
        invalid.write_text(f"pane {pane} {{{key}:1}}\n")
        assert b"Expected Boolean" in run(config, "check", invalid, "--catalog", output, reject=True)
        if app == "myr-monitor":
            invalid.write_text("app {intervalMs:false}\n")
            error = run(config, "check", invalid, "--catalog", output, reject=True)
            assert b"Expected Number for intervalMs" in error

    for app, other in [("myr-monitor", "myr-files"), ("myr-files", "myr-monitor")]:
        run(config, "check", root / f"{app}.myr", "--catalog", root / f"{other} catalog.json",
            reject=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    target = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target"))
    parser.add_argument("--binary-dir", type=Path, default=target / "debug")
    parser.add_argument("--myr-config", type=Path, required=True)
    args = parser.parse_args()
    if not __debug__:
        parser.error("Enable Python assertions")
    with tempfile.TemporaryDirectory() as temp:
        check(Path(temp).resolve(), args.binary_dir.absolute(), args.myr_config.absolute())
    print("Monitor and Files exported separate catalogs without loading user files")


if __name__ == "__main__":
    main()

"""Verify the Myr locks and a separate local clone without fetching anything."""

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib
from urllib.parse import quote


ROOT = Path(__file__).resolve().parents[1]
URL = "https://github.com/erikkrieg/myr.git"
BRANCH = "codex/kitty-graphics"
ORIGIN = {"type": "git", "ref": BRANCH, "url": URL}


def toml(path):
    with path.open("rb") as file:
        return tomllib.load(file)


def unique_keys(items):
    result = dict(items)
    if len(items) != len(result):
        raise ValueError("duplicate key in flake.lock")
    return result


def locked_input(apps):
    flake = json.loads((apps / "flake.lock").read_bytes(), object_pairs_hook=unique_keys)
    nodes = flake["nodes"]
    myr = nodes[nodes[flake["root"]]["inputs"]["myr"]]
    lock = myr["locked"]
    fields = {"rev", "narHash", "lastModified", "revCount"}
    origin = {k: v for k, v in lock.items() if k not in fields}
    if myr["original"] != ORIGIN or origin != ORIGIN:
        raise ValueError(f"flake.lock must use the Myr Git URL and {BRANCH} ref")
    if not re.fullmatch("[0-9a-f]{40}", lock["rev"]):
        raise ValueError("invalid Myr revision in flake.lock")
    if any(type(lock[k]) is not int or lock[k] < 1 for k in ("lastModified", "revCount")):
        raise ValueError("invalid lastModified or revCount in flake.lock")
    digest = base64.b64decode(lock["narHash"].removeprefix("sha256-"), validate=True)
    if len(digest) != 32 or lock["narHash"] != "sha256-" + base64.b64encode(digest).decode():
        raise ValueError("invalid Myr narHash in flake.lock")

    return lock


def locked_myr(apps):
    lock = locked_input(apps)
    expected = f"git+{URL}?branch={quote(BRANCH, safe='')}#{lock['rev']}"
    packages = toml(apps / "Cargo.lock")["package"]
    if not any(pkg["name"] == "myr" for pkg in packages):
        raise ValueError("Cargo.lock has no myr package")
    for pkg in packages:
        name, source = pkg["name"], pkg.get("source", "")
        framework = name == "myr" or ("source" in pkg and name.startswith("myr-"))
        if (framework or source.startswith(f"git+{URL}")) and source != expected:
            raise ValueError(f"Cargo.lock source for {name} disagrees with flake.lock")
    return lock


def toolchain(root):
    pin = toml(root / "rust-toolchain.toml")["toolchain"]
    pin["components"] = sorted(pin["components"])
    return pin


def check_compiler(apps, source):
    minimum = toml(source / "Cargo.toml")["workspace"]["package"]["rust-version"]
    workspace = toml(apps / "Cargo.toml")["workspace"]
    inherited = workspace.get("package", {}).get("rust-version")
    if inherited is not None and inherited != minimum:
        raise ValueError("workspace rust-version disagrees with Myr")
    for member in [".", *workspace["members"]]:
        path = apps / member / "Cargo.toml"
        if not path.resolve().is_relative_to(apps):
            raise ValueError("expected app manifests inside this workspace")
        version = toml(path)["package"]["rust-version"]
        if version == {"workspace": True}:
            version = inherited
        if version != minimum:
            raise ValueError(f"{path.relative_to(apps)} rust-version disagrees with Myr")
    if toolchain(apps) != toolchain(source):
        raise ValueError("rust-toolchain.toml disagrees with Myr")


def git(source, *args):
    env = dict(PATH=os.environ["PATH"], GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_ALLOW_PROTOCOL="", GIT_NO_LAZY_FETCH="1", GIT_OPTIONAL_LOCKS="0")
    return subprocess.check_output(
        ["git", "--no-replace-objects", "-c", "core.fsmonitor=false", *args],
        cwd=source, env=env, stdin=subprocess.DEVNULL, timeout=60,
    )


def check_clone(source, lock):
    admin = source / ".git"
    if (not admin.is_dir() or admin.is_symlink() or (admin / "commondir").exists()
            or (admin / "objects").is_symlink() or (admin / "objects/info/alternates").exists()
            or any(admin.glob("objects/pack/*.promisor"))):
        raise ValueError("--source must be a complete, independent Myr clone")
    repo = git(source, "rev-parse", "--show-toplevel", "--is-shallow-repository")
    if repo.splitlines() != [os.fsencode(source), b"false"]:
        raise ValueError("--source must be the root of a complete Myr clone")
    head, timestamp = git(source, "log", "-1", "--format=%H%n%ct").decode().splitlines()
    if head != lock["rev"]:
        raise ValueError("Myr HEAD disagrees with the locked revision")
    if int(timestamp) != lock["lastModified"]:
        raise ValueError("Myr commit date disagrees with lastModified")
    if int(git(source, "rev-list", "--count", "HEAD")) != lock["revCount"]:
        raise ValueError("Myr commit count disagrees with revCount")
    if git(source, "status", "--porcelain", "--untracked-files=normal"):
        raise ValueError("--source must have a clean working tree")
    git(source, "fsck", "--connectivity-only", "--no-dangling", "HEAD")


def snapshot(source, revision, dest):
    # Verify raw Git bytes even if a checkout filter or index flag hides a change.
    tree = git(source, "ls-tree", "-rz", revision)
    for entry in tree.rstrip(b"\0").split(b"\0"):
        meta, name = entry.split(b"\t", 1)
        mode, _, oid = meta.split()
        path = source / os.fsdecode(name)
        if (mode not in (b"100644", b"100755") or not path.is_relative_to(source)
                or path.resolve() != path or not path.is_file()):
            raise ValueError("expected regular tracked files inside the Myr clone")
        data = path.read_bytes()
        blob = b"blob %d\0" % len(data) + data
        if hashlib.sha1(blob).hexdigest().encode() != oid:
            raise ValueError("Myr checkout bytes differ from HEAD")
        target = dest / path.relative_to(source)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        target.chmod(int(mode, 8) & 0o777)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--source", type=Path, help="clean, full Myr clone at the locked revision")
    mode.add_argument("--print-revision", action="store_true", help="read only the two locks")
    args = cli.parse_args()
    lock = locked_myr(ROOT)
    if args.print_revision:
        print(lock["rev"])
        return
    source = args.source.resolve(strict=True)
    check_clone(source, lock)
    with TemporaryDirectory() as directory:
        tree = Path(directory)
        snapshot(source, lock["rev"], tree)
        digest = subprocess.check_output(
            ["nix", "--extra-experimental-features", "nix-command", "--offline",
             "hash", "path", "--type", "sha256", "--sri", tree],
            stdin=subprocess.DEVNULL, timeout=60, text=True,
        )
        if digest.strip() != lock["narHash"]:
            raise ValueError("Myr source hash disagrees with flake.lock narHash")
        check_compiler(ROOT, tree)
    print(f"Verified Myr {lock['rev']}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError, TypeError, AttributeError, subprocess.SubprocessError) as error:
        sys.exit(f"Cannot verify Myr pair: {error}")

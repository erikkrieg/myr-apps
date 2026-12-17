"""Synthetic lock pair and local command responses. No Git or Nix required."""

from contextlib import redirect_stdout
import hashlib
from io import StringIO
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import check_pair as pair


REV = "a" * 40
SRI = "sha256-" + "A" * 43 + "="
URL = "https://github.com/erikkrieg/myr.git"
CARGO = f'git+{URL}?branch=codex%2Fkitty-graphics#{REV}'
RUST = '[toolchain]\nchannel="1.90.0"\nprofile="minimal"\ncomponents=["clippy","rustfmt"]\n'


class CheckPair(unittest.TestCase):
    def setUp(self):
        temp = Path(self.enterContext(TemporaryDirectory())).resolve()
        root, self.source = temp / "apps", temp / "myr"
        (self.source / ".git").mkdir(parents=True)
        self.app = root / "apps/demo"
        self.app.mkdir(parents=True)
        self.enterContext(patch.object(pair, "ROOT", root))
        self.enterContext(patch.object(pair.subprocess, "check_output", side_effect=self.command))
        self.cargo = root / "Cargo.lock"
        self.cargo.write_text(f'[[package]]\nname="myr"\nsource="{CARGO}"\n'
                              f'[[package]]\nname="myr-layout"\nsource="{CARGO}"\n')
        origin = dict(type="git", url=URL, ref="codex/kitty-graphics")
        self.lock = dict(origin, rev=REV, narHash=SRI, lastModified=1700000000, revCount=12)
        self.node = dict(original=origin, locked=self.lock)
        self.write_flake()
        (root / "Cargo.toml").write_text('[workspace]\nmembers=["apps/demo"]\n'
                                         '[workspace.package]\nrust-version="1.90"\n'
                                         '[package]\nrust-version.workspace=true\n')
        (self.app / "Cargo.toml").write_text('[package]\nrust-version="1.90"\n')
        (root / "rust-toolchain.toml").write_text(RUST)
        files = {"tools/demo script": "example\n", "Cargo.toml": '[workspace.package]\nrust-version="1.90"\n',
                 "rust-toolchain.toml": RUST.replace('"clippy","rustfmt"', '"rustfmt","clippy"')}
        tree = b""
        for name, data in files.items():
            file = self.source / name
            file.parent.mkdir(exist_ok=True)
            file.write_text(data)
            mode = "100755" if name.startswith("tools/") else "100644"
            file.chmod(int(mode, 8) & 0o777)
            oid = hashlib.sha1(f"blob {len(data)}\0{data}".encode()).hexdigest()
            tree += f"{mode} blob {oid}\t{name}\0".encode()
        self.git = {"rev-parse": os.fsencode(self.source) + b"\nfalse",
                    "log": f"{REV}\n1700000000".encode(), "rev-list": b"12",
                    "status": b"", "fsck": b"", "ls-tree": tree}

    def write_flake(self):
        nodes = {"root": {"inputs": {"myr": "framework"}}, "framework": self.node}
        (pair.ROOT / "flake.lock").write_text(json.dumps(dict(root="root", nodes=nodes)))

    def command(self, args, **kwargs):
        if args[0] == "git":
            self.assertEqual(kwargs["cwd"], self.source)
            self.assertEqual(kwargs["env"]["GIT_ALLOW_PROTOCOL"], "")
            return self.git[args[4]]
        self.assertEqual(args[0], "nix")
        self.assertEqual(args[-6:-1], ["hash", "path", "--type", "sha256", "--sri"])
        tree = args[-1]
        self.assertEqual({p.name for p in tree.iterdir()}, {"Cargo.toml", "rust-toolchain.toml", "tools"})
        self.assertTrue((tree / "tools/demo script").stat().st_mode & 0o100)
        return SRI + "\n"

    def run_check(self, *args):
        with patch("sys.argv", ["check_pair", *args]), redirect_stdout(StringIO()) as output:
            pair.main()
        return output.getvalue()

    def verify(self):
        self.run_check("--source", str(self.source))

    def test_revision_without_commands_and_matching_clone(self):
        self.assertEqual(self.run_check("--print-revision"), REV + "\n")
        pair.subprocess.check_output.assert_not_called()
        (self.source / "ignored").write_text("not tracked")
        self.verify()

    def test_every_cargo_source_must_match(self):
        original = self.cargo.read_text()
        for changed in (CARGO.replace(REV, "b" * 40), CARGO.replace("codex%2Fkitty-graphics", "main"),
                        CARGO.replace(URL, "file:///other")):
            with self.subTest(changed=changed), self.assertRaisesRegex(ValueError, "myr-layout"):
                self.cargo.write_text(original.rsplit(CARGO, 1)[0] + changed + '"\n')
                self.run_check("--print-revision")

    def test_lock_origin_revision_and_metadata(self):
        for field, value in (("type", "path"), ("ref", "next"), ("url", "file:///other"),
                             ("rev", "abc"), ("narHash", "sha256-abc="), ("revCount", True)):
            with self.subTest(field=field), patch.dict(self.lock, {field: value}):
                self.write_flake()
                with self.assertRaises(ValueError):
                    self.run_check("--print-revision")
        self.node["original"]["ref"] = "other"
        self.write_flake()
        with self.assertRaises(ValueError):
            self.verify()

    def test_ambiguous_lock(self):
        path = pair.ROOT / "flake.lock"
        path.write_text(path.read_text().replace('"rev":', '"rev":"other","rev":'))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.run_check("--print-revision")

    def test_clone_metadata_and_hash(self):
        for command, reply, message in (
            ("log", b"other\n1700000000", "HEAD"),
            ("log", f"{REV}\n1700000001".encode(), "lastModified"),
            ("rev-list", b"13", "revCount"),
            ("rev-parse", os.fsencode(self.source) + b"\ntrue", "complete"),
            ("status", b" M Cargo.toml", "clean"),
        ):
            with self.subTest(message=message), patch.dict(self.git, {command: reply}):
                with self.assertRaisesRegex(ValueError, message):
                    self.verify()
        self.lock["narHash"] = "sha256-" + "B" * 42 + "A="
        self.write_flake()
        with self.assertRaisesRegex(ValueError, "narHash"):
            self.verify()

    def test_changed_checkout_or_shared_objects(self):
        (self.source / "Cargo.toml").write_text("changed")
        with self.assertRaisesRegex(ValueError, "HEAD"):
            self.verify()
        info = self.source / ".git/objects/info"
        info.mkdir(parents=True)
        (info / "alternates").touch()
        with self.assertRaisesRegex(ValueError, "independent"):
            self.verify()

    def test_workspace_app_and_toolchain_drift(self):
        for path in (pair.ROOT / "Cargo.toml", self.app / "Cargo.toml", pair.ROOT / "rust-toolchain.toml"):
            original = path.read_text()
            with self.subTest(path=path), self.assertRaises(ValueError):
                path.write_text(original.replace("1.90", "1.91"))
                self.verify()
            path.write_text(original)
        (pair.ROOT / "rust-toolchain.toml").write_text(RUST.replace("clippy", "rust-src"))
        with self.assertRaisesRegex(ValueError, "toolchain"):
            self.verify()

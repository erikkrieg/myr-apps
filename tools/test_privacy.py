"""Synthetic preflight checks. Only GitIntegration invokes Git, in a disposable repo."""

from contextlib import contextmanager, redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import check_privacy as checker


MARK = "orchid[42]"
OID = b"1" * 40
MAIN = "refs/heads/main=" + OID.decode()


class Fixture(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parent)
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.repo = self.base / "snapshot"
        self.repo.mkdir()
        self.rules = self.base / "rules"
        self.rules.write_text("violet\n" + MARK + "\n", encoding="utf-8")
        self.root = self.base / "release"
        self.root.mkdir()
        (self.root / "file").write_bytes(b"orchid4")
        self.args = ["--repo", str(self.repo), "--rules", str(self.rules),
                     "--artifact", str(self.root)]

    def check(self, expected, *args):
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = checker.main([*self.args, *args])
        report = (out.getvalue() + err.getvalue()).lower()
        for value in (MARK, "violet", str(self.base), OID.decode(), "refs/"):
            self.assertNotIn(value.lower(), report)
        self.assertEqual(code, expected, err.getvalue())
        if code == 2:
            self.assertEqual(out.getvalue(), "")
        else:
            return json.loads(out.getvalue())


def record(oid, kind, data):
    return b"%s %s %d\n" % (oid, kind, len(data)) + data + b"\n"


class Preflight(Fixture):
    def setUp(self):
        super().setUp()
        self.tips = iter(())
        self.tree = b"100644 blob " + b"2" * 40 + b"\tfile\0"
        self.batch = (record(OID, b"commit", b"tip") + record(b"5" * 40, b"tree", b"tree")
                      + record(b"2" * 40, b"blob", b"data"))
        mock = patch.object(checker, "git", self.stream)
        mock.start()
        self.addCleanup(mock.stop)

    @contextmanager
    def stream(self, directory, command, *args, stdin=None):
        if command == "show-ref":
            data = next(self.tips, OID) + b"\n"
        elif command == "check-ref-format":
            data = b""
        elif command == "rev-parse":
            data = b"false\n"
        elif command == "rev-list":
            self.assertEqual(args, ("--objects", "--no-object-names", OID, "--"))
            data = b""
        elif command == "cat-file":
            data = self.batch if args == ("--batch",) else b""
        else:
            self.assertEqual(command, "ls-tree")
            data = self.tree
        yield io.BytesIO(data)

    def test_all_artifacts_paths_and_split_binary_matches(self):
        self.assertEqual(self.check(0, "--ref", MAIN)["hits"], {})
        extra = self.base / "extra"
        nested = extra / "nested"
        nested.mkdir(parents=True)
        self.rules.write_text(f"nested/{MARK}\nviolet\n", encoding="utf-8")
        for index, encoding in enumerate(("utf-8", "utf-16le", "utf-16be")):
            payload = b"\0" * (checker.CHUNK - 1) + "VIOLET".encode(encoding)
            (nested / f"{MARK.upper()}{index}").write_bytes(payload + b"\0violet")
        result = self.check(1, "--ref", MAIN, "--artifact", str(extra))
        self.assertEqual(result["checked"]["artifact_file"], 4)
        self.assertEqual(result["hits"], {"artifact_file": 3, "artifact_path": 3})

    def test_raw_history_and_odd_paths(self):
        self.tree = self.tree.replace(b"file", b"\xff\t\n" + MARK.encode())
        self.batch += record(b"3" * 40, b"commit", b"author violet\n\nbody")
        self.batch += record(b"4" * 40, b"blob", b"\xff\0" + MARK.upper().encode())
        result = self.check(1, "--ref", MAIN)
        self.assertEqual(result["hits"], {"commit": 1, "blob": 1, "git_path": 2})

    def test_reject_incomplete_streams_and_submodules(self):
        original = self.batch
        for batch in (original[:-1], original[:-3], OID + b" missing\n",
                      record(OID, b"commit", b"tip"), b""):
            self.batch = batch
            self.check(2, "--ref", MAIN)
        self.batch = original
        self.tree = self.tree[:-1]
        self.check(2, "--ref", MAIN)
        self.tree = b"160000 commit " + OID + b"\tchild\0"
        self.check(2, "--ref", MAIN)

    def test_require_exact_stable_allowlist(self):
        self.check(2)
        self.check(2, "--ref", MAIN, "--ref", MAIN)
        for spec in (MAIN[:-1], "main", "HEAD", "refs/remotes/demo/main=" + OID.decode()):
            self.check(2, "--ref", spec)
        self.check(2, "--" + MARK)
        for tips in ([b"9" * 40], [OID, b"9" * 40]):
            self.tips = iter(tips)
            self.check(2, "--ref", MAIN)

    def test_refuse_unsafe_or_missing_inputs(self):
        empty = self.base / "empty"
        empty.mkdir()
        self.check(2, "--ref", MAIN, "--artifact", str(empty))
        self.check(2, "--ref", MAIN, "--artifact", str(self.repo))
        self.check(2, "--ref", MAIN, "--rules", str(self.root / "file"))
        self.check(2, "--ref", MAIN, "--rules", str(self.base / MARK))
        link = self.root / MARK
        link.symlink_to(self.base)
        self.check(2, "--ref", MAIN)
        link.unlink()
        for data in (b"", b" \n", b"\xff", b"\0", b"a" * (checker.CHUNK + 1)):
            self.rules.write_bytes(data)
            self.check(2, "--ref", MAIN)


class GitIntegration(Fixture):
    def git(self, *args):
        env = dict(checker.GIT_ENV, HOME=str(self.base), TMPDIR=str(self.base),
                   GIT_AUTHOR_NAME="Example", GIT_AUTHOR_EMAIL="example@example.invalid",
                   GIT_COMMITTER_NAME="Example", GIT_COMMITTER_EMAIL="example@example.invalid")
        return subprocess.check_output(["git", *args], cwd=self.repo, env=env).strip().decode()

    def snapshot(self, message, *args):
        self.git("add", "-A")
        self.git("commit", "-qm", message, *args)

    def test_scope_deleted_history_tags_and_ref_pins(self):
        self.git("init", "-q", "--template=", "-b", "main")
        clean = self.repo / "plain"
        clean.write_bytes(b"same bytes")
        self.snapshot("base")
        main = "refs/heads/main=" + self.git("rev-parse", "HEAD")
        self.git("checkout", "-qb", "topic")
        alias = self.repo / ("line\n" + MARK)
        alias.write_bytes(clean.read_bytes())
        old = self.repo / "removed"
        old.write_bytes(b"\x00VIOLET")
        self.snapshot("change\n\n" + MARK)
        alias.unlink()
        old.unlink()
        self.snapshot("clean tip", "--author=Violet <person@example.invalid>")
        self.git("tag", "-a", "preview", "-m", MARK)
        tag = "refs/tags/preview=" + self.git("rev-parse", "refs/tags/preview")
        self.git("branch", "violet")
        hidden = self.git("rev-parse", "HEAD^:removed")
        self.git("update-ref", "refs/replace/" + hidden, self.git("rev-parse", "HEAD:plain"))
        branch = "refs/heads/violet=" + self.git("rev-parse", "HEAD")

        self.assertEqual(self.check(0, "--ref", main)["hits"], {})
        hits = self.check(1, "--ref", main, "--ref", tag, "--ref", branch)["hits"]
        for category, count in (("git_path", 1), ("blob", 1), ("commit", 2),
                                ("tag", 1), ("ref", 1)):
            self.assertEqual(hits[category], count)
        self.check(2, "--ref", tag.split("=")[0] + "=" + self.git("rev-parse", "HEAD"))
        self.git("branch", "-f", "main", "HEAD")
        self.check(2, "--ref", main)
        (self.repo / ".git/shallow").write_text(self.git("rev-parse", "HEAD") + "\n")
        self.check(2, "--ref", branch)


if __name__ == "__main__":
    unittest.main()

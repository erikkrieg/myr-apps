"""Check pinned local history and frozen, extracted releases against private literals.

Use a complete, trusted snapshot. Keep the rules file outside all repositories.
Exit 0 means no literal hits, 1 means review hits, 2 means incomplete. Review
images, encoded content and credentials independently before any release.
"""

import argparse
from collections import Counter
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys


CHUNK = 64 * 1024
OID = rb"(?:[0-9a-f]{40}|[0-9a-f]{64})"
HEADER = re.compile(rb"(" + OID + rb") (blob|commit|tag|tree) ([0-9]+)\n")
GIT_ENV = dict(
    PATH=os.environ.get("PATH", os.defpath), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
    GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="",
    GIT_TERMINAL_PROMPT="0",
)


def require(condition):
    if not condition:
        raise ValueError


class Scan:
    def __init__(self, rules):
        info = rules.lstat()
        require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1)
        with rules.open("rb") as source:
            data = source.read(CHUNK + 1)
        require(0 < len(data) <= CHUNK and b"\0" not in data)
        lines = data.decode("utf-8-sig").splitlines()
        require(lines and all(line.strip() for line in lines))
        self.terms = {line.encode(encoding).lower() for line in lines
                      for encoding in ("utf-8", "utf-16le", "utf-16be")}
        self.overlap = max(map(len, self.terms)) - 1
        self.checked = Counter()
        self.hits = Counter()

    def record(self, category, matched):
        self.checked[category] += 1
        if matched:
            self.hits[category] += 1

    def matches(self, data):
        return any(term in data for term in self.terms)

    def name(self, category, value):
        self.record(category, self.matches(value.lower()))

    def content(self, category, source, size):
        tail = b""
        matched = False
        while size:
            block = source.read(min(CHUNK, size))
            require(block)
            size -= len(block)
            if not matched:
                window = tail + block.lower()
                matched = self.matches(window)
                tail = window[-self.overlap:]
        self.record(category, matched)


def artifact(scan, root):
    def visit(directory, prefix):
        with os.scandir(directory) as entries:
            for entry in entries:
                name = os.fsencode(entry.name)
                require(name.lower() != b".git")
                path = prefix + name
                scan.name("artifact_path", path)
                info = entry.stat(follow_symlinks=False)
                if stat.S_ISDIR(info.st_mode):
                    visit(entry.path, path + b"/")
                else:
                    require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1)
                    with open(entry.path, "rb") as source:
                        scan.content("artifact_file", source, info.st_size)
                        require(not source.read(1))

    before = scan.checked["artifact_file"]
    visit(root, b"")
    require(scan.checked["artifact_file"] > before)


@contextmanager
def git(directory, *args, stdin=subprocess.DEVNULL):
    command = ["git", "--git-dir=.", "-c", "core.commitGraph=false", *args]
    with subprocess.Popen(command, cwd=directory, env=GIT_ENV, stdin=stdin,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as child:
        try:
            yield child.stdout
            require(not child.stdout.read(1) and child.wait() == 0)
        finally:
            if child.poll() is None:
                child.kill()


def pins(specs):
    expected = {}
    for spec in specs:
        name, _, oid = os.fsencode(spec).rpartition(b"=")
        require(name.startswith((b"refs/heads/", b"refs/tags/")))
        require(name not in expected and re.fullmatch(OID, oid))
        expected[name] = oid
    require(expected)
    return expected


def verify(directory, expected):
    for name, oid in expected.items():
        with git(directory, "show-ref", "--verify", "--hash", name) as output:
            require(output.read(66) == oid + b"\n")


def paths(scan, output):
    pending = b""
    while block := output.read(CHUNK):
        *entries, pending = (pending + block).split(b"\0")
        require(len(pending) <= CHUNK)
        for entry in entries:
            header, _, path = entry.partition(b"\t")
            mode, kind, oid = header.split()
            require(path and re.fullmatch(OID, oid))
            # A gitlink would leave another repository outside this scan.
            require((kind == b"tree" and mode == b"040000") or
                    (kind == b"blob" and mode in (b"100644", b"100755", b"120000")))
            scan.name("git_path", path)
    require(not pending)


def history(scan, directory, expected):
    require(directory.is_dir() and not directory.is_symlink())
    for special in ("commondir", "info/grafts", "objects/info/alternates"):
        require(not os.path.lexists(directory / special))
    with git(directory, "rev-parse", "--is-shallow-repository") as output:
        require(output.read(8) == b"false\n")
    for name in expected:
        with git(directory, "check-ref-format", name):
            scan.name("ref", name)
    verify(directory, expected)
    for oid in expected.values():
        with git(directory, "cat-file", "-e", oid + b"^{commit}"):
            pass

    # Walk pinned objects once. Object enumeration alone loses alternate names
    # for identical content, so also inspect every commit's complete tree.
    missing = set(expected.values())
    with git(directory, "rev-list", "--objects", "--no-object-names",
             *expected.values(), "--") as objects, \
            git(directory, "cat-file", "--batch", stdin=objects) as batch:
        while line := batch.readline(128):
            header = HEADER.fullmatch(line)
            require(header)
            oid, kind, size = header.groups()
            missing.discard(oid)
            scan.content(kind.decode("ascii"), batch, int(size))
            require(batch.read(1) == b"\n")
            if kind == b"commit":
                with git(directory, "ls-tree", "-rzt", "--full-tree", oid) as tree:
                    paths(scan, tree)
    require(not missing and all(scan.checked[key] for key in ("commit", "tree", "blob", "git_path")))


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise ValueError


def main(argv=None):
    cli = Parser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--repo", type=Path, required=True, help="bare repository or checkout root")
    cli.add_argument("--ref", action="append", required=True, metavar="REF=OID",
                     help="repeat for each refs/heads/... or refs/tags/... and full unpeeled ID")
    cli.add_argument("--artifact", type=Path, action="append", required=True,
                     help="repeat for each disjoint extracted directory with regular files")
    cli.add_argument("--rules", type=Path, required=True,
                     help="external UTF-8 file, one literal per line, 64 KiB maximum. "
                          "Checks UTF-8 and UTF-16 bytes ignoring ASCII case")
    stage = "inputs"
    try:
        args = cli.parse_args(argv)
        expected = pins(args.ref)
        rules = args.rules.resolve(strict=True)
        roots = []
        for path in [args.repo, *args.artifact]:
            require(not path.is_symlink() and path.is_dir())
            root = path.resolve(strict=True)
            require(root not in rules.parents)
            require(all(not root.is_relative_to(other) and not other.is_relative_to(root)
                        for other in roots))
            roots.append(root)
        scan = Scan(args.rules)
        stage = "history"
        repo, *artifacts = roots
        directory = repo / ".git" if (repo / ".git").exists() else repo
        history(scan, directory, expected)
        stage = "artifacts"
        for root in artifacts:
            artifact(scan, root)
        stage = "final ref check"
        verify(directory, expected)
    except (ValueError, OSError, RuntimeError, subprocess.SubprocessError):
        print(f"Privacy check incomplete ({stage}).", file=sys.stderr)
        return 2

    print(json.dumps({"checked": scan.checked, "hits": scan.hits}, sort_keys=True))
    print("Literal scan only. Review images, encoded content and credentials separately.",
          file=sys.stderr)
    return int(bool(scan.hits))


if __name__ == "__main__":
    sys.exit(main())

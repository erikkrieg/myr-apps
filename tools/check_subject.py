#!/usr/bin/env python3
"""Check a proposed title, a commit message or the subjects in a Git history."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import unicodedata


TYPES = ("feat", "fix", "perf", "refactor", "docs", "test", "build", "ci",
         "chore", "revert", "style")
LIMIT = 72
PATTERN = re.compile(
    r"(?:" + "|".join(TYPES) + r")"
    r"(?:\([a-z][a-z0-9]*(?:-[a-z0-9]+)*\))?!?: "
    r"\S(?:.*\S)?"
)


def problem(title, *, landed=False):
    if not isinstance(title, str) or not title:
        return "Supply a title."
    if any(unicodedata.category(c) in {"Cc", "Cf", "Zl", "Zp", "Cs"} for c in title):
        return "Use one visible line without control or formatting characters."
    for key in re.findall(r"\b([A-Z][A-Z0-9]+)-[0-9]+\b", title):
        if key not in {"UTF", "ISO", "RFC", "ANSI", "ECMA", "SHA", "CVE", "CWE", "RUSTSEC"}:
            return "Move issue references to the body and omit private identifiers."
    if landed:
        title = re.sub(r" \(#[1-9][0-9]*\)\Z", "", title)
    if title.startswith("Merge "):
        return "Replace the generated merge title. Squash topic work with a conventional subject."
    if len(title) > LIMIT:
        return f"Shorten the title to {LIMIT} characters. It currently has {len(title)}."
    if not PATTERN.fullmatch(title):
        return "Use type(scope): summary or type: summary."
    return None


def report(title, *, landed=False):
    issue = problem(title, landed=landed)
    if issue:
        print(issue, file=sys.stderr)
        print("Example: fix(table): copy the focused row", file=sys.stderr)
        print("Allowed types: " + ", ".join(TYPES), file=sys.stderr)
    return int(bool(issue))


def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])


def audit(repo, tip, after):
    if git(repo, "rev-parse", "--is-shallow-repository").strip() != b"false":
        sys.exit("Fetch the complete history before auditing commit subjects.")

    def resolve(name):
        return git(repo, "rev-parse", "--verify", "--end-of-options",
                   name + "^{commit}").decode("ascii").strip()

    finish = resolve(tip)
    revision = finish
    if after is not None:
        start = resolve(after)
        git(repo, "merge-base", "--is-ancestor", start, finish)
        revision = start + ".." + finish

    count = rejected = 0
    for oid in git(repo, "rev-list", revision).decode("ascii").splitlines():
        # Git's %s folds the first paragraph and can hide invalid whitespace.
        message = git(repo, "cat-file", "commit", oid).partition(b"\n\n")[2]
        subject = message.partition(b"\n")[0].decode("utf-8", "surrogateescape")
        issue = problem(subject, landed=True)
        count += 1
        if issue:
            rejected += 1
            print(f"{oid[:12]}  {issue}", file=sys.stderr)
    print(f"{count} checked, {rejected} rejected")
    return int(rejected > 0)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    modes = cli.add_subparsers(dest="mode", required=True)
    modes.add_parser("title", help="read a proposed title on standard input")
    event = modes.add_parser("event", help="check a pull request event JSON file")
    event.add_argument("file", type=Path)
    hook = modes.add_parser("commit-msg", help="check a Git commit message file")
    hook.add_argument("file", type=Path)
    history = modes.add_parser("audit", help="check every reachable commit subject")
    history.add_argument("repo", type=Path)
    history.add_argument("--tip", default="HEAD")
    history.add_argument("--after", help="exclude this ancestor and its history")
    args = cli.parse_args()
    if args.mode == "title":
        return report(sys.stdin.buffer.read().removesuffix(b"\n").decode("utf-8"))
    if args.mode == "event":
        event = json.loads(args.file.read_bytes())
        return report(event["pull_request"]["title"])
    if args.mode == "commit-msg":
        subject = args.file.read_bytes().partition(b"\n")[0]
        return report(subject.decode("utf-8"), landed=True)
    return audit(args.repo, args.tip, args.after)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, KeyError, ValueError, TypeError, subprocess.CalledProcessError):
        sys.exit("The input or Git range could not be verified.")

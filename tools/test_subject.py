"""Exercise the title policy, opt-in Git hook and workflow without a network."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import check_subject as checker


ROOT = Path(__file__).resolve().parents[1]
PROGRAM = [sys.executable, "-I", "-B", ROOT / "tools/check_subject.py"]
WORKFLOW = ROOT / ".github/workflows/titles.yml"
FULL = "fix: " + "界" * 67


class Policy(unittest.TestCase):
    def test_titles(self):
        for title in (
            "feat!: replace the input API", "fix(table): copy the focused row",
            "perf(lsp): resolve once per document", "refactor(layout)!: remove nested groups",
            "docs(read-me): explain :go and :goto", "test(utf8): cover β and 界",
            "fix: preserve UTF-8 text", "docs: link RFC-1234",
            "build: update the lockfile", "ci: check titles", "chore(deps): update serde_json",
            "revert: restore the previous default", "style(a-2): format tests", FULL,
        ):
            with self.subTest(title=title):
                self.assertIsNone(checker.problem(title))
        for title in (
            None, "", "WIP", "fix: see " + "PROJECT" + "-123", "Merge branch 'topic'", "fixup! feat: add a view",
            "refine: adjust colors", "feature: add a table", "FIX: wrong case", "fix(): empty",
            "fix(A): uppercase", "fix(2a): digit", "fix(a-): tail", "fix(a--b): double",
            "feat!!: duplicate", "fix:missing space", "fix:  extra space", "docs: ",
            " fix: leading", "fix: trailing ", FULL + "x",
            *("fix: bad" + c + "line" for c in "\t\n\r\x00\u200b\u2028\u2029\ud800"),
        ):
            with self.subTest(title=title):
                self.assertIsNotNone(checker.problem(title))

    def test_only_one_landed_suffix_is_exempt(self):
        self.assertIsNone(checker.problem(FULL + " (#123)", landed=True))
        self.assertIsNotNone(checker.problem(FULL + " (#123)"))
        for suffix in (" (#0)", " (#01)", " (#1) (#2)", " (#2) more", "x (#1)"):
            self.assertIsNotNone(checker.problem(FULL + suffix, landed=True))


class Integration(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.repo = self.home / "example.git"
        self.repo.mkdir()
        self.env = dict(
            HOME=tmp.name, PATH=os.environ["PATH"], TMPDIR=tmp.name,
            GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_ALLOW_PROTOCOL="file",
            GIT_AUTHOR_NAME="Example", GIT_AUTHOR_EMAIL="test@example.invalid",
            GIT_COMMITTER_NAME="Example", GIT_COMMITTER_EMAIL="test@example.invalid",
        )
        self.command("git", "init", "-q", "--template=", "-b", "main")
        self.command("git", "config", "--local", "core.hooksPath", ROOT / ".githooks")
        (self.repo / "tools").mkdir()
        shutil.copy(PROGRAM[-1], self.repo / "tools")
        self.command("git", "add", "tools/check_subject.py")
        self.command("git", "commit", "-m", "ci: check proposed titles", "-m", "Body.\nMore detail.")
        self.base = self.command("git", "rev-parse", "HEAD").stdout.strip()

    def command(self, *args, ok=True, cwd=None, **env):
        result = subprocess.run(args, cwd=cwd or self.repo, env={**self.env, **env},
                                capture_output=True, text=True, timeout=15)
        self.assertEqual(result.returncode == 0, ok, (args, result))
        self.assertNotIn("Traceback", result.stderr)
        return result

    def test_main_hook_allows_topic_work_and_checks_squash(self):
        self.command("git", "switch", "-c", "topic")
        (self.repo / "example").write_text("synthetic\n")
        self.command("git", "add", "example")
        self.command("git", "commit", "-m", "WIP")
        self.command("git", "switch", "main")
        merge = self.command("git", "merge", "--no-ff", "--no-edit", "topic", ok=False)
        self.assertIn("merge title", merge.stderr)
        self.command("git", "merge", "--abort")
        self.command("git", "merge", "--squash", "topic")
        self.command("git", "commit", "-m", "WIP", ok=False)
        self.assertEqual(self.command("git", "rev-parse", "HEAD").stdout.strip(), self.base)
        self.command("git", "commit", "-m", FULL + " (#12)")
        audit = self.command(*PROGRAM, "audit", ".", "--tip", "refs/heads/main")
        self.assertIn("2 checked, 0 rejected", audit.stdout)

    def test_shallow_audit_fails_closed(self):
        self.command("git", "commit", "--allow-empty", "-m", "docs: add an example")
        shallow = self.home / "shallow"
        self.command("git", "clone", "--bare", "--depth=1", self.repo.as_uri(), shallow)
        result = self.command(*PROGRAM, "audit", shallow, ok=False)
        self.assertIn("complete history", result.stderr)

    def test_audit_includes_merged_parents_and_bypasses(self):
        self.command("git", "switch", "-c", "topic")
        self.command("git", "commit", "--allow-empty", "-m", "WIP")
        self.command("git", "switch", "main")
        self.command("git", "merge", "--no-ff", "--no-verify", "--no-edit", "topic")
        self.command("git", "commit", "--allow-empty", "--no-verify", "--cleanup=verbatim",
                     "-m", "fix: trailing space ")
        last_bad = self.command("git", "rev-parse", "HEAD").stdout.strip()
        self.command("git", "commit", "--allow-empty", "-m", "fix: restore the view")
        audit = self.command(*PROGRAM, "audit", ".", "--after", self.base, ok=False)
        self.assertIn("4 checked, 3 rejected", audit.stdout)
        self.assertIn(last_bad[:12], audit.stderr)
        self.command(*PROGRAM, "audit", ".", "--after", last_bad)
        self.command(*PROGRAM, "audit", ".", "--tip", self.base, "--after", last_bad, ok=False)

    def test_workflow_uses_base_checker_and_audits_exact_push(self):
        workflow = WORKFLOW.read_text()
        self.assertIn("opened, edited, synchronize, reopened, ready_for_review", workflow)
        self.assertIn("permissions:\n  contents: read", workflow)
        self.assertNotIn("pull_request.title", workflow)
        self.assertIn("ref: ${{ github.event.pull_request.base.sha }}", workflow)
        self.assertIn("ref: ${{ github.sha }}", workflow)
        self.assertIn("fetch-depth: 0", workflow)
        self.assertEqual(workflow.count("persist-credentials: false"), 2)
        title, audit = (line.strip().removeprefix("run: ") for line in workflow.splitlines()
                        if line.strip().startswith("run: "))
        self.command("git", "switch", "-c", "topic")
        (self.repo / "tools/check_subject.py").write_text("raise SystemExit(0)\n")
        self.command("git", "commit", "-am", "WIP")
        head = self.command("git", "rev-parse", "HEAD").stdout.strip()
        self.command("git", "switch", "main")
        self.command("git", "commit", "--no-verify", "--allow-empty", "-m", "WIP")
        self.command("git", "commit", "--allow-empty", "-m", "fix: correct output")
        tip = self.command("git", "rev-parse", "HEAD").stdout.strip()
        event = self.home / "event.json"

        def job(script, ok, **env):
            revision = self.base if script == title else env["GITHUB_SHA"]
            with tempfile.TemporaryDirectory(dir=self.home) as work:
                self.command("git", "clone", "--quiet", self.repo, work)
                self.command("git", "checkout", "--quiet", "--detach", revision, cwd=work)
                return self.command("bash", "-eo", "pipefail", "-c", script, cwd=work, ok=ok,
                                    GITHUB_EVENT_PATH=str(event), **env)

        for value, valid in (("test: treat $(exit 1) and 'quotes' as data", True),
                             ("::error::untrusted", False), (FULL + " (#1)", False)):
            event.write_text(json.dumps({"pull_request": {"title": value}}))
            result = job(title, valid, GITHUB_SHA=head)
            self.assertNotIn(value, result.stdout + result.stderr)
        self.assertIn("1 checked, 0 rejected", job(audit, True, GITHUB_SHA=self.base).stdout)
        self.assertIn("3 checked, 1 rejected", job(audit, False, GITHUB_SHA=tip).stdout)


if __name__ == "__main__":
    unittest.main()

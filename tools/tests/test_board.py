"""tools/board.py: who is working on what, where open branches collide, and it writes nothing to the repository."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "board.py"


@unittest.skipIf(os.environ.get("KOHBOR_TOOL_TESTS_SKIP_GIT"), "git tests skipped")
class BoardTests(unittest.TestCase):
    def setUp(self):
        root = Path(tempfile.mkdtemp(prefix="kohbor-board-"))
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        self.repo, self.coord = root / "repo", root / "coord"
        self.repo.mkdir()
        (self.coord / "claims").mkdir(parents=True)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "t@example.invalid")
        self.git("config", "user.name", "t")
        self.git("config", "core.autocrlf", "false")
        self.put("shared.txt", "base\n")
        self.commit("base")
        for branch, text, own in (("feat/a", "from a\n", "a.txt"), ("feat/b", "from b\n", "b.txt")):
            self.git("switch", "-q", "-c", branch, "main")
            self.put("shared.txt", text)
            self.put(own, "x\n")
            self.commit(branch)
        self.git("switch", "-q", "main")
        self.claim("alpha", "feat/a", "active")
        self.claim("bravo", "feat/b", "active")

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout

    def put(self, name, text):
        (self.repo / name).write_bytes(text.encode("utf-8"))

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", message)

    def claim(self, task, branch, status):
        record = {"domain": "d", "task": task, "branch": branch, "status": status,
                  "write_area": ["shared.txt"], "session": {"name": "session-" + task}}
        (self.coord / "claims" / f"d__{task}.json").write_text(json.dumps(record), encoding="utf-8")

    def board(self, *args):
        done = subprocess.run(
            [sys.executable, "-I", "-B", str(SCRIPT), "--repo", str(self.repo), "--coord", str(self.coord),
             "--no-github", *args],
            capture_output=True, text=True, encoding="utf-8",
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout

    def section(self, text, title):
        return text.split(f"## {title}\n", 1)[1].split("\n## ", 1)[0]

    def test_lists_each_open_branch_with_the_session_that_claimed_it(self):
        lanes = self.section(self.board(), "Work in flight")
        self.assertRegex(lanes, r"feat/a .*session-alpha")
        self.assertRegex(lanes, r"feat/b .*session-bravo")

    def test_names_files_two_branches_both_change(self):
        self.assertIn("feat/a + feat/b: shared.txt", self.section(self.board(), "Same files"))

    def test_forecasts_a_conflict_between_open_branches(self):
        self.assertIn("feat/a + feat/b: shared.txt", self.section(self.board(), "Conflict forecast"))

    def test_forecasts_a_conflict_with_main(self):
        self.put("shared.txt", "from main\n")
        self.commit("main moved")
        self.assertIn("main + feat/a: shared.txt", self.section(self.board(), "Conflict forecast"))

    def test_the_manifest_is_counted_once_and_not_listed_per_pair(self):
        for branch in ("feat/a", "feat/b"):
            self.git("switch", "-q", branch)
            self.put("package-manifest.json", branch + "\n")
            self.commit("manifest")
        self.git("switch", "-q", "main")
        text = self.board()
        self.assertNotIn("package-manifest.json", self.section(text, "Same files"))
        self.assertNotIn("package-manifest.json", self.section(text, "Conflict forecast"))
        self.assertIn("2 branches still change package-manifest.json: feat/a, feat/b", self.section(text, "Notes"))

    def test_a_branch_nobody_holds_is_listed_apart_and_not_compared(self):
        self.claim("bravo", "feat/b", "done")
        text = self.board()
        self.assertNotIn("feat/b", self.section(text, "Work in flight"))
        self.assertNotIn("feat/b", self.section(text, "Same files"))
        self.assertIn("feat/b", self.section(text, "Recent branches with no claim and no pull request"))

    def test_writes_no_object_into_the_repository(self):
        def objects():
            return sorted(p.name for p in (self.repo / ".git" / "objects").rglob("*") if p.is_file())
        before = objects()
        self.board()
        self.assertEqual(objects(), before)

    def test_out_writes_the_file_outside_the_repository(self):
        out = self.coord / "board" / "board.md"
        self.board("--out", str(out))
        self.assertIn("## Work in flight", out.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()

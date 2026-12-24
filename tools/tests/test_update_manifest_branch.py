"""On a feature branch package-manifest.json is left alone; on main it is checked and refreshed as before.

Each test builds a scratch repository that carries a copy of tools/update_manifest.py, because the script
only works on the repository it belongs to.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "update_manifest.py"


@unittest.skipIf(os.environ.get("KOHBOR_TOOL_TESTS_SKIP_GIT"), "git tests skipped")
class BranchManifestTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="kohbor-manifest-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "t@example.invalid")
        self.git("config", "user.name", "t")
        self.git("config", "core.autocrlf", "false")
        (self.tmp / "tools").mkdir()
        shutil.copyfile(SCRIPT, self.tmp / "tools" / "update_manifest.py")
        self.put("package-manifest.json", json.dumps({"files": []}, indent=2) + "\n")
        self.put("a.txt", "one\n")
        self.git("add", "-A")
        self.run_tool("--apply")
        self.commit("base")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.tmp, check=True, capture_output=True)

    def put(self, name, text):
        (self.tmp / name).write_bytes(text.encode("utf-8"))

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", message)

    def manifest(self):
        return (self.tmp / "package-manifest.json").read_bytes()

    def run_tool(self, *args):
        return subprocess.run(
            [sys.executable, "-I", "-B", "tools/update_manifest.py", *args],
            cwd=self.tmp, capture_output=True, text=True, encoding="utf-8",
        )

    def test_check_passes_on_a_branch_that_left_the_manifest_alone(self):
        self.git("switch", "-q", "-c", "feature")
        self.put("a.txt", "two\n")
        self.commit("change")
        done = self.run_tool("--check")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("refreshed on main", done.stdout)

    def test_check_fails_on_a_branch_that_changed_the_manifest(self):
        self.git("switch", "-q", "-c", "feature")
        self.put("a.txt", "two\n")
        self.run_tool("--apply", "--full")
        self.commit("change with manifest")
        done = self.run_tool("--check")
        self.assertEqual(done.returncode, 1)
        self.assertIn("git restore --source=", done.stderr)

    def test_apply_on_a_branch_writes_nothing(self):
        self.git("switch", "-q", "-c", "feature")
        self.put("a.txt", "two\n")
        before = self.manifest()
        done = self.run_tool("--apply")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.manifest(), before)
        self.assertIn("not written", done.stdout)

    def test_full_apply_refreshes_on_a_branch(self):
        self.git("switch", "-q", "-c", "manifest-refresh")
        self.put("a.txt", "two\n")
        before = self.manifest()
        done = self.run_tool("--apply", "--full")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertNotEqual(self.manifest(), before)

    def test_main_is_still_compared_in_full(self):
        self.put("a.txt", "two\n")
        self.commit("unrefreshed")
        self.assertEqual(self.run_tool("--check").returncode, 1)

    def test_detached_head_is_compared_in_full(self):
        self.put("a.txt", "two\n")
        self.commit("unrefreshed")
        self.git("switch", "-q", "--detach")
        self.assertEqual(self.run_tool("--check").returncode, 1)

    def test_merging_a_refreshed_main_into_the_branch_is_not_a_branch_change(self):
        self.git("switch", "-q", "-c", "feature")
        self.put("b.txt", "branch\n")
        self.commit("branch work")
        self.git("switch", "-q", "main")
        self.put("a.txt", "two\n")
        self.git("add", "-A")
        self.run_tool("--apply")
        self.commit("main work")
        self.git("switch", "-q", "feature")
        self.git("merge", "-q", "--no-edit", "main")
        done = self.run_tool("--check")
        self.assertEqual(done.returncode, 0, done.stderr)


if __name__ == "__main__":
    unittest.main()

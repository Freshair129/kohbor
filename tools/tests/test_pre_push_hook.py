"""The pre-push hook blocks a push of Rust changes unless the Rust gate passes on exactly that commit.

Each test pushes from a scratch repository to a scratch bare remote; tools/gate.py is a stand-in that records
that it ran and exits with the status the test asks for, so nothing is built.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HOOK = Path(__file__).resolve().parents[1] / "hooks" / "pre-push.sample"

FAKE_GATE = """import os, sys
from pathlib import Path
assert sys.argv[1:] == ["--rust-only"]
Path(os.environ["FAKE_GATE_MARKER"]).write_text("ran")
sys.exit(int(os.environ.get("FAKE_GATE_EXIT", "0")))
"""


@unittest.skipIf(os.environ.get("KOHBOR_TOOL_TESTS_SKIP_GIT") or shutil.which("git") is None, "git tests skipped")
class PrePushRustGateTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(temp.cleanup)
        base = Path(temp.name)
        self.repo = base / "repo"
        self.marker = base / "gate-ran"
        self.env = {key: value for key, value in os.environ.items() if not key.startswith(("GIT_", "KOHBOR_"))}
        self.env.update(
            GIT_AUTHOR_NAME="t",
            GIT_AUTHOR_EMAIL="t@example.invalid",
            GIT_COMMITTER_NAME="t",
            GIT_COMMITTER_EMAIL="t@example.invalid",
            GIT_CONFIG_GLOBAL=os.devnull,
            FAKE_GATE_MARKER=str(self.marker),
        )
        self.git("init", "--bare", "-q", str(base / "remote.git"), cwd=base)
        self.git("init", "-q", "-b", "main", str(self.repo), cwd=base)
        self.git("remote", "add", "origin", str(base / "remote.git"))
        self.commit("tools/gate.py", FAKE_GATE)
        self.git("push", "-q", "origin", "main")
        hook = self.repo / ".git" / "hooks" / "pre-push"
        hook.parent.mkdir(exist_ok=True)
        hook.write_bytes(HOOK.read_bytes().replace(b"\r\n", b"\n"))
        hook.chmod(0o755)
        self.git("checkout", "-q", "-b", "feature")

    def git(self, *args: str, cwd: Path | None = None, check: bool = True) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["git", *args], cwd=cwd or self.repo, env=self.env, check=check, capture_output=True, text=True
        )

    def commit(self, path: str, text: str) -> None:
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
        self.git("add", path)
        self.git("commit", "-q", "-m", path)

    def push(self, ref: str = "feature") -> subprocess.CompletedProcess[str]:
        return self.git("push", "origin", ref, check=False)

    def test_no_rust_change_does_not_run_the_gate(self) -> None:
        self.commit("docs/note.md", "text")
        self.assertEqual(self.push().returncode, 0)
        self.assertFalse(self.marker.exists())

    def test_rust_change_with_a_passing_gate_is_pushed(self) -> None:
        self.commit("crates/a/src/lib.rs", "")
        result = self.push()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(self.marker.exists())

    def test_rust_change_with_a_failing_gate_is_stopped(self) -> None:
        self.commit("crates/a/src/lib.rs", "")
        self.env["FAKE_GATE_EXIT"] = "1"
        self.assertNotEqual(self.push().returncode, 0)
        self.assertTrue(self.marker.exists())

    def test_a_later_document_push_does_not_run_the_gate_again(self) -> None:
        self.commit("crates/a/src/lib.rs", "")
        self.push()
        self.marker.unlink()
        self.commit("docs/note.md", "text")
        self.assertEqual(self.push().returncode, 0)
        self.assertFalse(self.marker.exists())

    def test_an_uncommitted_rust_input_stops_the_push(self) -> None:
        self.commit("crates/a/src/lib.rs", "")
        (self.repo / "crates" / "a" / "src" / "new.rs").write_text("")
        result = self.push()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("uncommitted Rust inputs", result.stderr)
        self.assertFalse(self.marker.exists())

    def test_pushing_a_rust_branch_that_is_not_checked_out_is_stopped(self) -> None:
        self.commit("crates/a/src/lib.rs", "")
        self.git("checkout", "-q", "main")
        result = self.push()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("is not HEAD", result.stderr)
        self.assertFalse(self.marker.exists())


if __name__ == "__main__":
    unittest.main()

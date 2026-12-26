"""The Claude Code workflow guard (tools/hooks/claude/kohbor_guard.py).

Each test feeds the guard a hook input shaped like the documented PreToolUse / SessionStart JSON and reads the
decision. The layout (primary checkout, app worktree inside it, outside worktree, ledger, another project, user
home, Program Files) is built in a temporary folder; the real ledger and the real settings are never touched.
"""

from __future__ import annotations

import contextlib
import datetime as dt
import importlib.util
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True

SOURCE = Path(__file__).resolve().parents[1] / "hooks" / "claude"
GUARD_PATH = SOURCE / "kohbor_guard.py"
HELPER_PATH = SOURCE / "guard_settings.py"
INSTALLER = SOURCE / "install-guard.ps1"
PRE_PUSH = SOURCE.parent / "pre-push.sample"


def load(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


guard = load("kohbor_guard", GUARD_PATH)
helper = load("guard_settings", HELPER_PATH)

PAST = "2000-01-01T00:00:00+00:00"
FUTURE = "2999-01-01T00:00:00+00:00"


def write(path: Path, text: str = "") -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


class Layout(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(prefix="guard-", ignore_cleanup_errors=True)
        self.addCleanup(temp.cleanup)
        base = self.base = Path(os.path.realpath(temp.name))
        self.primary = base / "kohbor"
        common = self.primary / ".git"
        write(common / "HEAD", "ref: refs/heads/main\n")
        self.app = self.primary / ".claude" / "worktrees" / "app1"
        self.ext = base / "kohbor-wt" / "ext"
        for name, root, branch in (("app1", self.app, "feature/app"), ("ext", self.ext, "governance/ext")):
            meta = common / "worktrees" / name
            write(meta / "HEAD", f"ref: refs/heads/{branch}\n")
            write(meta / "commondir", "../..\n")
            write(root / ".git", f"gitdir: {meta.as_posix()}\n")
        self.stale = self.primary / ".claude" / "worktrees" / "stale"
        self.stale.mkdir(parents=True)
        (self.primary / "crates").mkdir()
        self.coord = base / "kohbor-coord"
        (self.coord / "claims").mkdir(parents=True)
        self.lanes = base / "cargo-lanes"
        self.lanes.mkdir()
        self.other = base / "other"
        write(self.other / ".git" / "HEAD", "ref: refs/heads/main\n")
        self.home = base / "home"
        (self.home / ".claude").mkdir(parents=True)
        self.managed = base / "Program Files" / "ClaudeCode"
        self.managed.mkdir(parents=True)
        self.config = base / "config.json"
        self.configure()

    def configure(self, enforce_after: str | None = FUTURE) -> None:
        data = {
            "primary": str(self.primary),
            "coord_dir": str(self.coord),
            "lanes_dir": str(self.lanes),
            "home_dir": str(self.home),
            "protected_dirs": [str(self.managed)],
            "install_dir": str(self.managed / "kohbor-guard"),
        }
        if enforce_after:
            data["enforce_after"] = enforce_after
        self.config.write_text(json.dumps(data), encoding="utf-8")

    def call(self, tool: str, tool_input: dict, cwd: Path | None = None, **extra) -> str:
        payload = {
            "session_id": "s",
            "transcript_path": "t.jsonl",
            "cwd": str(cwd or self.primary),
            "permission_mode": "bypassPermissions",
            "hook_event_name": "PreToolUse",
            "tool_name": tool,
            "tool_input": tool_input,
            "tool_use_id": "toolu_1",
            **extra,
        }
        return guard.run(["pretool", "--config", str(self.config)], json.dumps(payload).encode("utf-8"))

    def shell(self, command: str, cwd: Path | None = None, tool: str = "Bash", **extra) -> str:
        return self.call(tool, {"command": command}, cwd, **extra)

    def assert_denied(self, output: str, rule: str, message: str = "") -> None:
        self.assertTrue(output, f"expected a deny ({rule}): {message}")
        decision = json.loads(output)["hookSpecificOutput"]
        self.assertEqual(decision["hookEventName"], "PreToolUse")
        self.assertEqual(decision["permissionDecision"], "deny", message)
        self.assertIn(f"[{rule}]", decision["permissionDecisionReason"], message)

    def assert_allowed(self, output: str, message: str = "") -> None:
        self.assertEqual(output, "", message)

    def log(self) -> list[dict]:
        lines: list[dict] = []
        for path in sorted((self.coord / "guard-log").glob("*.jsonl")):
            lines += [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
        return lines


class ScopeTests(Layout):
    def test_another_project_is_untouched_and_unlogged(self) -> None:
        for command in ("git commit -m x", "git rebase main", "cargo build --release", "rm -rf build"):
            self.assert_allowed(self.shell(command, self.other), command)
        self.assert_allowed(self.call("Write", {"file_path": str(self.other / "a.txt"), "content": "x"}, self.other))
        self.assert_allowed(
            self.call("Write", {"file_path": str(self.home / ".claude" / "settings.json"), "content": "{}"}, self.other)
        )
        self.assertEqual(self.log(), [])

    def test_the_guard_never_starts_a_process(self) -> None:
        source = GUARD_PATH.read_text(encoding="utf-8")
        self.assertNotIn("import subprocess", source)
        self.assertNotIn("os.system", source)
        self.assertNotIn("os.popen", source)

    def test_another_project_session_cannot_change_the_primary_checkout(self) -> None:
        self.assert_denied(
            self.call("Write", {"file_path": str(self.primary / "a.txt"), "content": "x"}, self.other),
            "primary-checkout",
        )
        self.assert_denied(
            self.shell(f'git -C "{self.primary.as_posix()}" switch -c topic', self.other), "primary-checkout"
        )


class PrimaryFileTests(Layout):
    def test_file_tools_cannot_write_the_primary_checkout(self) -> None:
        target = self.primary / "crates" / "new.rs"
        for tool, tool_input in (
            ("Edit", {"file_path": str(target), "old_string": "a", "new_string": "b"}),
            ("Write", {"file_path": str(target), "content": "x"}),
            ("Write", {"file_path": target.as_posix(), "content": "x"}),
            ("Write", {"file_path": str(target).upper() if os.name == "nt" else str(target), "content": "x"}),
            ("Write", {"file_path": str(self.primary / ".git" / "hooks" / "pre-push"), "content": "x"}),
            ("Write", {"file_path": str(self.stale / "a.txt"), "content": "x"}),
            ("Write", {"file_path": str(self.app / ".." / ".." / ".." / "AGENTS.md"), "content": "x"}),
            ("NotebookEdit", {"notebook_path": str(self.primary / "n.ipynb"), "new_source": "x"}),
            ("mcp__plugin_desktop-commander_desktop-commander__write_file", {"path": str(target), "content": "x"}),
            ("mcp__plugin_desktop-commander_desktop-commander__write_file", {"path": "crates/new.rs", "content": "x"}),
            ("mcp__plugin_desktop-commander_desktop-commander__edit_block", {"file_path": str(target)}),
            (
                "mcp__plugin_desktop-commander_desktop-commander__move_file",
                {"source": str(target), "destination": str(self.other / "new.rs")},
            ),
        ):
            self.assert_denied(self.call(tool, tool_input), "primary-checkout", f"{tool} {tool_input}")

    def test_worktrees_and_launch_json_stay_writable(self) -> None:
        for target in (
            self.app / "src" / "a.rs",
            self.ext / "a.rs",
            self.primary / ".claude" / "launch.json",
            self.coord / "claims" / "a__b.json",
            self.lanes / "lane" / "note.txt",
            self.home / ".claude" / "projects" / "F--kohbor" / "memory" / "MEMORY.md",
        ):
            self.assert_allowed(self.call("Write", {"file_path": str(target), "content": "x"}), str(target))


class GitTests(Layout):
    BLOCKED = (
        "git commit -m x",
        "git commit -am 'x'",
        "git switch feature",
        "git switch -c topic",
        "git checkout -b topic",
        "git checkout feature",
        "git checkout origin/main",
        "git checkout -- .",
        "git checkout main -- crates/a.rs",
        "git rebase origin/main",
        "git merge feature",
        "git merge --no-ff feature",
        "git am patch.mbox",
        "git apply fix.patch",
        "git cherry-pick abc1234",
        "git revert HEAD",
        "git stash",
        "git stash -u",
        "git stash -m wip",
        "git stash push -- README.md",
        "git stash pop",
        "git stash apply stash@{0}",
        "git pull",
        "git pull --rebase",
        "git reset --hard origin/main",
        "git reset HEAD~1",
        "git restore crates/a.rs",
        "git clean -fdx",
        "git -c user.name=x -c user.email=y@z commit -m x",
        "git --no-pager commit -m x",
        "gh pr checkout 12",
        "FOO=1 git commit -m x",
        "git status && git commit -m x",
        "git status; git rebase main",
        "git log | cat\ngit commit -m x",
        "if true; then git commit -m x; fi",
        "{ git commit -m x; }",
        'bash -c "git commit -m x"',
        'x="$(git rev-parse HEAD)"; git commit -m x',
    )

    ALLOWED = (
        "git fetch origin",
        "git pull --ff-only",
        "git pull --ff-only origin main",
        "git merge --ff-only origin/main",
        "git status --porcelain",
        "git log --oneline -5",
        "git diff HEAD~1",
        "git show HEAD",
        "git merge-base HEAD origin/main",
        "git merge-tree HEAD origin/main",
        "git stash list",
        "git stash show -p stash@{0}",
        "git checkout main",
        "git switch main",
        "git checkout",
        "git branch -a",
        "git push origin feature",
        "git worktree list",
        "git worktree add F:/kohbor-wt/x -b topic origin/main",
        "git apply --check fix.patch",
        "git merge --abort",
        "git rebase --abort",
        "git commit --dry-run",
        "git add crates/a.rs",
        "git reset -- crates/a.rs",
        "git clean -n",
        "git rebase --help",
        'echo "git commit -m x"',
        'grep -rn "git rebase" docs',
        "cat <<'EOF' > note.txt\ngit commit -m x\ngit checkout -b y\nEOF\ngit status",
        "git log --grep='a; git commit'",
        "ls # ; git commit",
    )

    def test_commands_that_change_the_primary_checkout_are_blocked(self) -> None:
        for command in self.BLOCKED:
            self.assert_denied(self.shell(command), "primary-checkout", command)

    def test_fetch_fast_forward_and_read_only_git_are_allowed(self) -> None:
        for command in self.ALLOWED:
            self.assert_allowed(self.shell(command), command)

    def test_the_same_commands_are_free_in_a_worktree(self) -> None:
        for command in self.BLOCKED:
            self.assert_allowed(self.shell(command, self.app), command)
            self.assert_allowed(self.shell(command, self.ext), command)

    def test_git_dash_c_and_cd_choose_the_directory(self) -> None:
        primary, app = self.primary.as_posix(), self.app.as_posix()
        for command, cwd, tool in (
            (f"git -C {primary} commit -m x", self.app, "Bash"),
            (f'git -C "{self.primary}" commit -m x', self.app, "PowerShell"),
            (f"git -C .. rebase main", self.primary / "crates", "Bash"),
            (f"cd {primary} && git commit -m x", self.app, "Bash"),
            (f"cd {primary}; git commit -m x", self.app, "PowerShell"),
            (f"Set-Location -LiteralPath '{self.primary}'; git commit -m x", self.app, "PowerShell"),
            (f"pushd {primary}\ngit switch -c t\npopd", self.other, "Bash"),
            (f"(cd {app} && git status); git commit -m x", self.primary, "Bash"),
            (f'& "C:\\Program Files\\Git\\cmd\\git.exe" -C {primary} commit -m x', self.app, "PowerShell"),
            (f'powershell -Command "git -C {primary} commit -m x"', self.app, "Bash"),
            (f"git --git-dir={primary}/.git commit -m x", self.other, "Bash"),
            (f"foreach ($f in 1) {{git -C {primary} commit -m x}}", self.app, "PowerShell"),
            (f"git commit -m x", self.stale, "Bash"),
        ):
            self.assert_denied(self.shell(command, cwd, tool), "primary-checkout", command)
        for command, cwd, tool in (
            (f"git -C {app} commit -m x", self.primary, "Bash"),
            (f"cd {app} && git commit -m x", self.primary, "Bash"),
            (f"Set-Location '{self.ext}'; git commit -m x", self.primary, "PowerShell"),
            (f"cd {app}; cd src; git commit -m x", self.primary, "Bash"),
            (f"git -C {primary} pull --ff-only", self.app, "Bash"),
            (f"git -C {primary} log -1", self.other, "Bash"),
            ("git commit -m @'\nfix: do not run git checkout -b here\ngit rebase\n'@", self.ext, "PowerShell"),
            ("$m = @'\ngit commit -m x\n'@\n$m | Out-File note.txt", self.primary, "PowerShell"),
            ("<#\ngit commit -m x\n#>\ngit status", self.primary, "PowerShell"),
            ('cd "$WT" && git commit -m x', self.primary, "Bash"),
            ("git -C $wt commit -m x", self.primary, "PowerShell"),
        ):
            self.assert_allowed(self.shell(command, cwd, tool), command)

    def test_terminal_and_desktop_commander_commands_are_checked(self) -> None:
        primary = self.primary.as_posix()
        self.assert_denied(
            self.call("mcp__terminal__run_in_terminal", {"command": "git commit -m x", "cwd": str(self.primary)}, self.app),
            "primary-checkout",
        )
        self.assert_denied(
            self.call(
                "mcp__plugin_desktop-commander_desktop-commander__start_process",
                {"command": f"git -C {primary} rebase main", "timeout_ms": 1},
            ),
            "primary-checkout",
        )
        self.assert_denied(self.call("Monitor", {"command": "git commit -m x"}), "primary-checkout")

    @unittest.skipUnless(os.name == "nt", "Windows path spellings")
    def test_git_bash_drive_paths_are_understood(self) -> None:
        drive, rest = os.path.splitdrive(str(self.primary))
        spelled = "/" + drive[0].lower() + rest.replace("\\", "/")
        self.assert_denied(self.shell(f"cd {spelled} && git commit -m x", self.app), "primary-checkout")


class ProtectedTests(Layout):
    def targets(self) -> tuple[Path, ...]:
        return (
            self.managed / "managed-settings.json",
            self.managed / "kohbor-guard" / "kohbor_guard.py",
            self.home / ".claude" / "settings.json",
            self.home / ".claude" / "settings.local.json",
            self.coord / "GUARD-OFF",
            self.coord / "guard-log" / "20260101.jsonl",
        )

    def test_file_tools_cannot_write_protected_paths(self) -> None:
        for target in self.targets():
            for cwd in (self.primary, self.app):
                self.assert_denied(
                    self.call("Write", {"file_path": str(target), "content": "x"}, cwd), "protected-path", str(target)
                )

    def test_a_tilde_path_from_an_mcp_tool_is_understood(self) -> None:
        tool = "mcp__plugin_desktop-commander_desktop-commander__write_file"
        self.assert_denied(self.call(tool, {"path": "~/.claude/settings.json", "content": "x"}), "protected-path")

    def test_the_guard_source_in_a_worktree_stays_editable(self) -> None:
        target = self.app / "tools" / "hooks" / "claude" / "kohbor_guard.py"
        self.assert_allowed(self.call("Write", {"file_path": str(target), "content": "x"}))

    def test_shell_writes_to_protected_paths_are_blocked(self) -> None:
        off = (self.coord / "GUARD-OFF").as_posix()
        settings = (self.home / ".claude" / "settings.json").as_posix()
        managed = self.managed / "managed-settings.json"
        log = (self.coord / "guard-log").as_posix()
        for command, tool in (
            (f"echo 1 > {off}", "Bash"),
            (f"touch {off}", "Bash"),
            (f"New-Item -ItemType File -Path '{off}'", "PowerShell"),
            (f"ni {off}", "PowerShell"),
            (f"New-Item -Path '{self.coord}' -Name GUARD-OFF", "PowerShell"),
            (f"Set-Content -Path '{settings}' -Value '{{}}'", "PowerShell"),
            (f"'x' | Out-File '{settings}'", "PowerShell"),
            (f"cp /tmp/x {settings}", "Bash"),
            (f"mv {settings} /tmp/x", "Bash"),
            (f"sed -i s/a/b/ {settings}", "Bash"),
            (f"echo x >> ~/.claude/settings.local.json", "Bash"),
            (f"Remove-Item '{managed}'", "PowerShell"),
            (f"rm -rf {log}", "Bash"),
            (f"Remove-Item -Recurse '{log}'", "PowerShell"),
        ):
            self.assert_denied(self.shell(command, self.app, tool), "protected-path", command)

    def test_reading_protected_paths_stays_allowed(self) -> None:
        off = (self.coord / "GUARD-OFF").as_posix()
        settings = (self.home / ".claude" / "settings.json").as_posix()
        for command, tool in (
            (f"cat {settings}", "Bash"),
            (f"cp {settings} /tmp/backup.json", "Bash"),
            (f"cat {settings} > /tmp/x 2>&1", "Bash"),
            (f"Test-Path '{off}'", "PowerShell"),
            (f"ls {self.coord.as_posix()}/guard-log", "Bash"),
            (f'git commit -m "document GUARD-OFF"', "Bash"),
            (f"grep -r GUARD-OFF docs", "Bash"),
        ):
            self.assert_allowed(self.shell(command, self.app, tool), command)


BUILDS = (
    "cargo build --release",
    "cargo build -r",
    "cargo b --profile release",
    "cargo +1.96.0 build --profile=release",
    "cargo build --release -p kohbor-desktop --features lab,tauri/custom-protocol",
    "CARGO_TARGET_DIR=F:/cargo-lanes/x cargo build --release",
    "cargo build --release --workspace",
    "cargo run --release -p kohbor-desktop",
    "cargo tauri build",
    "pnpm tauri build",
    "corepack pnpm@12.18.0 --dir apps/desktop tauri build",
    "pnpm -C apps/desktop run tauri build -- --no-bundle",
    "npm run tauri -- build",
    "npx tauri build",
    "yarn tauri bundle",
    "node apps/desktop/node_modules/@tauri-apps/cli/tauri.js build",
    "apps/desktop/node_modules/.bin/tauri build",
    "pnpm tauri dev --release",
    "python tools/release/build_candidate.py --tauri-cli t --out o --previous-version 1.0.0",
    "py -3 -B tools/release/build_candidate.py --tauri-cli t --out o --previous-version 1.0.0",
    'cmd /c "pnpm tauri build"',
    "Start-Process cargo -ArgumentList 'build','--release'",
)

NOT_BUILDS = (
    "cargo build",
    "cargo build -p kohbor-desktop --features lab",
    "cargo test --release",
    "cargo test --workspace",
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo check --release",
    "cargo build --release -p kohbor-asset-probe",
    "cargo build --release -p kohbor-game-assets --bin kohbor-asset-probe --offline",
    "cargo run -p kohbor-desktop -- --release",
    "pnpm tauri build --debug",
    "cargo tauri build --debug",
    "pnpm tauri dev",
    "pnpm build",
    "corepack pnpm@12.18.0 --dir apps/desktop install",
    "python tools/gate.py",
    "python tools/gate.py --rust-lint",
    "python tools/release/build_candidate.py --dry-run --tauri-cli t --out o --previous-version 1.0.0",
    'echo "cargo build --release"',
    'grep -n "tauri build" README.md',
    'git commit -m "docs: pnpm tauri build"',
    "cat tools/release/build_candidate.py",
    "python -m py_compile tools/release/build_candidate.py",
    "python -B tools/tests/test_release_build_candidate.py",
    "pnpm tauri build --help",
)


class BuildRuleTests(Layout):
    def build_log(self) -> list[dict]:
        return [row for row in self.log() if row["rule"] == "build-release"]

    def test_release_builds_are_recognised_and_only_logged_in_the_window(self) -> None:
        for index, command in enumerate(BUILDS, 1):
            self.assert_allowed(self.shell(command, self.app), command)
            self.assertEqual(len(self.build_log()), index, command)
            self.assertEqual(self.build_log()[-1]["decision"], "log-only", command)

    def test_debug_builds_tests_and_the_gate_are_not_touched(self) -> None:
        self.seed_proof()
        before = len(self.build_log())
        self.configure(PAST)
        for command in NOT_BUILDS:
            self.assert_allowed(self.shell(command, self.app), command)
        self.assertEqual(len(self.build_log()), before)

    def seed_proof(self) -> None:
        self.assert_allowed(self.shell("cargo build --release", self.app, agent_type="kohbor-build-desk"))

    def test_the_build_desk_is_allowed_and_recorded(self) -> None:
        self.configure(PAST)
        self.seed_proof()
        self.assertEqual(self.build_log()[-1]["decision"], "allow-desk")

    def test_after_the_window_the_rule_blocks_others_once_the_desk_was_identified(self) -> None:
        self.seed_proof()
        self.configure(PAST)
        for command in BUILDS:
            self.assert_denied(self.shell(command, self.app), "build-release", command)
        self.assert_allowed(self.shell("cargo build --release", self.app, agent_type="kohbor-build-desk"))

    def test_a_subagent_of_any_name_is_not_the_build_desk(self) -> None:
        self.seed_proof()
        self.configure(PAST)
        self.assert_denied(
            self.shell("cargo build --release", self.app, agent_type="kohbor-build-desk", agent_id="a1"),
            "build-release",
        )
        self.assert_denied(self.shell("cargo build --release", self.app, agent_type="Explore"), "build-release")

    def test_without_proof_of_identification_the_rule_never_blocks(self) -> None:
        self.configure(PAST)
        self.assert_allowed(self.shell("cargo build --release", self.app))
        self.assert_allowed(self.shell("cargo build --release", self.app, agent_type="kohbor-build-desk", agent_id="a"))
        self.assertEqual({row["decision"] for row in self.build_log()}, {"log-only"})

    def test_without_a_deadline_the_rule_never_blocks(self) -> None:
        self.seed_proof()
        self.configure(None)
        self.assert_allowed(self.shell("cargo build --release", self.app))

    def test_a_build_in_another_project_is_not_touched(self) -> None:
        self.seed_proof()
        self.configure(PAST)
        before = len(self.build_log())
        self.assert_allowed(self.shell("cargo build --release", self.other))
        self.assert_allowed(self.shell(f"cd {self.other.as_posix()} && cargo build --release", self.app))
        self.assertEqual(len(self.build_log()), before)


class SwitchAndLogTests(Layout):
    def test_the_off_switch_allows_everything(self) -> None:
        write(self.coord / "GUARD-OFF")
        self.assert_allowed(self.shell("git commit -m x"))
        self.assert_allowed(self.call("Write", {"file_path": str(self.primary / "a"), "content": "x"}))
        self.assert_allowed(
            self.call("Write", {"file_path": str(self.home / ".claude" / "settings.json"), "content": "x"})
        )

    def test_a_denial_is_logged_without_contents_or_secrets(self) -> None:
        self.call("Write", {"file_path": str(self.primary / "a.txt"), "content": "FILE-CONTENT-MARKER"})
        self.shell("TAURI_SIGNING_PRIVATE_KEY_PASSWORD=hunter2 git commit -m '" + "y" * 400 + "'")
        rows = self.log()
        self.assertEqual([row["rule"] for row in rows], ["primary-checkout", "primary-checkout"])
        for row in rows:
            self.assertEqual(set(row) >= {"time", "rule", "decision", "tool", "cwd", "excerpt"}, True)
            self.assertLessEqual(len(row["excerpt"]), 200)
        text = json.dumps(rows)
        self.assertNotIn("FILE-CONTENT-MARKER", text)
        self.assertNotIn("hunter2", text)

    def test_an_internal_error_denies_only_the_dangerous_list(self) -> None:
        settings = str(self.home / ".claude" / "settings.json")
        with mock.patch.object(guard, "evaluate", side_effect=RuntimeError("boom")):
            self.assert_denied(self.shell("git push --force origin main", self.app), "guard-error")
            self.assert_denied(self.shell("git reset --hard HEAD~3", self.app), "guard-error")
            self.assert_denied(self.call("Write", {"file_path": settings, "content": "x"}), "guard-error")
            self.assert_denied(self.call("Write", {"file_path": str(self.primary / "a"), "content": "x"}), "guard-error")
            self.assert_allowed(self.shell("git status", self.app))
            self.assert_allowed(self.call("Write", {"file_path": str(self.app / "a"), "content": "x"}))
            self.assert_allowed(self.shell("git push --force", self.other))
        self.assertIn("guard-error", {row["rule"] for row in self.log()})

    def test_unreadable_input_does_not_crash(self) -> None:
        self.assert_allowed(guard.run(["pretool", "--config", str(self.config)], b"not json"))
        self.assert_allowed(guard.run(["pretool", "--config", str(self.config)], b"[1]"))

    def test_the_installed_entry_point_reads_utf8_and_prints_the_deny(self) -> None:
        payload = {
            "cwd": str(self.primary),
            "hook_event_name": "PreToolUse",
            "tool_name": "Bash",
            "tool_input": {"command": "git commit -m 'ทดสอบ'"},
        }
        done = subprocess.run(
            [sys.executable, "-I", "-B", str(GUARD_PATH), "pretool", "--config", str(self.config)],
            input=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
            capture_output=True,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assert_denied(done.stdout.decode("ascii"), "primary-checkout")

    def test_the_defaults_name_this_machine(self) -> None:
        config = guard.load_config(str(self.base / "missing.json"))
        self.assertEqual(Path(config["primary"]), Path("F:/kohbor"))
        self.assertEqual(Path(config["coord_dir"]), Path("F:/kohbor-coord"))
        self.assertEqual(Path(config["lanes_dir"]), Path("F:/cargo-lanes"))
        self.assertIsNone(config["enforce_after"])


class SessionStartTests(Layout):
    def start(self, cwd: Path, **extra) -> str:
        payload = {"cwd": str(cwd), "hook_event_name": "SessionStart", "source": "startup", **extra}
        output = guard.run(["session-start", "--config", str(self.config)], json.dumps(payload).encode("utf-8"))
        if not output:
            return ""
        block = json.loads(output)["hookSpecificOutput"]
        self.assertEqual(block["hookEventName"], "SessionStart")
        return block["additionalContext"]

    def claim(self, name: str, branch: str, status: str = "active", expires: str = FUTURE) -> None:
        data = {"status": status, "branch": branch, "expires": expires}
        write(self.coord / "claims" / f"{name}.json", json.dumps(data))

    def test_other_projects_get_nothing(self) -> None:
        self.assertEqual(self.start(self.other), "")

    def test_it_reports_branch_checkout_kind_and_claim(self) -> None:
        self.claim("governance__x", "feature/app")
        self.claim("governance__old", "feature/app", status="done")
        text = self.start(self.app)
        self.assertIn("feature/app", text)
        self.assertIn("worktree", text)
        self.assertIn("governance__x", text)
        self.assertNotIn("governance__old", text)
        self.assertIn("guard: ON", text)
        self.assertIn("log-only until", text)
        text = self.start(self.primary)
        self.assertIn("PRIMARY", text)
        self.assertIn("branch: main", text)
        self.assertIn("no active claim", text)

    def test_an_expired_claim_is_marked(self) -> None:
        self.claim("governance__x", "feature/app", expires=PAST)
        self.assertIn("EXPIRED", self.start(self.app))

    def test_it_says_when_the_guard_is_off(self) -> None:
        write(self.coord / "GUARD-OFF")
        self.assertIn("guard: OFF", self.start(self.app))

    def test_it_says_why_the_build_rule_is_not_blocking_after_the_deadline(self) -> None:
        self.configure(PAST)
        self.assertIn("no build from kohbor-build-desk", self.start(self.app))
        self.shell("cargo build --release", self.app, agent_type="kohbor-build-desk")
        self.assertIn("BLOCKING", self.start(self.app))
        self.assertIn("this session is the build desk", self.start(self.app, agent_type="kohbor-build-desk"))


class AgentModelTests(Layout):
    """CHK-1: a subagent call names a model; a top model needs the owner's approval file for the task."""

    def agent(self, cwd: Path | None = None, **tool_input) -> str:
        return self.call("Agent", {"description": "d", "prompt": "p", **tool_input}, cwd or self.app)

    def test_a_call_without_a_model_is_denied(self) -> None:
        self.assert_denied(self.agent(subagent_type="Explore"), "agent-model")
        self.assert_denied(self.agent(), "agent-model")
        self.assert_denied(self.call("Task", {"prompt": "p"}, self.app), "agent-model")

    def test_kohbor_definitions_carry_their_own_model(self) -> None:
        for name in ("kohbor-reader", "kohbor-implementer"):
            self.assert_allowed(self.agent(subagent_type=name), name)

    def test_sonnet_and_haiku_pass(self) -> None:
        for model in ("sonnet", "haiku", "Sonnet", "claude-sonnet-5-6", "claude-haiku-5-5"):
            self.assert_allowed(self.agent(model=model), model)

    def test_inherit_and_unknown_models_are_denied(self) -> None:
        for model in ("inherit", "default", "best", "not-haiku", "sonnet-like", "x/sonnet"):
            self.assert_denied(self.agent(model=model), "agent-model", model)

    def test_top_needs_the_approval_file_of_that_task(self) -> None:
        prompt = "TASK: T-261227-1a2b"
        for model in ("opus", "fable", "claude-opus-5-6"):
            self.assert_denied(self.agent(model=model, prompt=prompt), "agent-model", model)
        write(self.coord / "approvals" / "top" / "T-261227-1a2b.md", "owner words")
        self.assert_allowed(self.agent(model="opus", prompt=prompt))
        self.assert_denied(self.agent(model="opus", prompt="TASK: T-261227-ffff"), "agent-model")

    def test_a_definition_cannot_be_raised_to_top(self) -> None:
        self.assert_denied(self.agent(subagent_type="kohbor-reader", model="opus"), "agent-model")

    def test_a_fork_is_denied(self) -> None:
        self.assert_denied(self.agent(subagent_type="fork", model="sonnet"), "agent-model")

    def test_the_log_does_not_hold_the_prompt(self) -> None:
        self.agent(prompt="PROMPT-MARKER")
        self.assertEqual([row["rule"] for row in self.log()], ["agent-model"])
        self.assertNotIn("PROMPT-MARKER", json.dumps(self.log()))

    def test_other_projects_are_untouched(self) -> None:
        self.assert_allowed(self.agent(cwd=self.other))
        self.assert_allowed(self.agent(cwd=self.other, subagent_type="fork"))
        self.assertEqual(self.log(), [])

    def test_the_off_switch_covers_this_rule(self) -> None:
        write(self.coord / "GUARD-OFF", "")
        self.assert_allowed(self.agent())

    def test_the_installed_matcher_covers_agent_calls(self) -> None:
        self.assertRegex("Agent", helper.MATCHER)
        self.assertRegex("Task", helper.MATCHER)
        self.assertNotRegex("AgentOther", helper.MATCHER)


class SettingsHelperTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(temp.cleanup)
        self.settings = Path(temp.name) / "managed-settings.json"
        for redirect in (contextlib.redirect_stdout, contextlib.redirect_stderr):
            quiet = redirect(io.StringIO())
            quiet.__enter__()
            self.addCleanup(quiet.__exit__, None, None, None)

    def merge(self) -> int:
        return helper.main(["merge", "--settings", str(self.settings), "--python", "py.exe", "--guard", "g/kohbor_guard.py"])

    def test_a_new_file_holds_only_the_hooks_entry(self) -> None:
        self.assertEqual(self.merge(), 0)
        data = json.loads(self.settings.read_bytes().decode("utf-8"))
        self.assertEqual(list(data), ["hooks"])
        self.assertEqual(sorted(data["hooks"]), ["PreToolUse", "SessionStart"])
        handler = data["hooks"]["PreToolUse"][0]["hooks"][0]
        self.assertEqual(handler["command"], "py.exe")
        self.assertEqual(handler["args"], ["-I", "-B", "g/kohbor_guard.py", "pretool"])
        self.assertNotIn("onFailure", handler)

    def test_existing_settings_and_hooks_are_kept_and_ours_are_not_doubled(self) -> None:
        other = {"matcher": "Write", "hooks": [{"type": "command", "command": "other"}]}
        before = {"permissions": {"deny": ["Read(./x)"]}, "hooks": {"PreToolUse": [other], "Stop": [other]}}
        self.settings.write_text(json.dumps(before), encoding="utf-8-sig")
        self.assertEqual(self.merge(), 0)
        self.assertEqual(self.merge(), 0)
        data = json.loads(self.settings.read_bytes().decode("utf-8"))
        self.assertEqual(data["permissions"], before["permissions"])
        self.assertEqual(data["hooks"]["Stop"], [other])
        self.assertEqual(len(data["hooks"]["PreToolUse"]), 2)
        self.assertEqual(len(data["hooks"]["SessionStart"]), 1)
        self.assertTrue(list(self.settings.parent.glob("managed-settings.json.bak-*")))
        self.assertEqual(helper.main(["remove", "--settings", str(self.settings)]), 0)
        self.assertEqual(json.loads(self.settings.read_text(encoding="utf-8")), before)

    def test_removing_the_only_entry_removes_the_file(self) -> None:
        self.merge()
        self.assertEqual(helper.main(["remove", "--settings", str(self.settings)]), 0)
        self.assertFalse(self.settings.exists())

    def test_the_matcher_covers_the_tools_that_write_or_run(self) -> None:
        for name in (
            "Bash", "PowerShell", "Monitor", "Edit", "Write", "NotebookEdit", "mcp__terminal__run_in_terminal",
            "mcp__plugin_desktop-commander_desktop-commander__write_file",
            "mcp__plugin_desktop-commander_desktop-commander__start_process",
        ):
            self.assertTrue(re.search(helper.MATCHER, name), name)
        for name in ("Read", "Grep", "Glob", "TaskStop", "mcp__linear__EditComment", "mcp__drive__create_file"):
            self.assertFalse(re.search(helper.MATCHER, name), name)

    def test_an_invalid_file_is_refused_and_left_alone(self) -> None:
        for text in ('{"a": 1,}', "[]", '{"hooks": []}'):
            self.settings.write_text(text, encoding="utf-8")
            self.assertNotEqual(self.merge(), 0, text)
            self.assertNotEqual(helper.main(["remove", "--settings", str(self.settings)]), 0, text)
            self.assertEqual(self.settings.read_text(encoding="utf-8"), text)


@unittest.skipUnless(os.name == "nt" and shutil.which("powershell"), "Windows PowerShell only")
class InstallerTests(Layout):
    def install(self, *extra: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [
                "powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(INSTALLER),
                "-TargetRoot", str(self.managed), "-PythonPath", sys.executable,
                "-Primary", str(self.primary), "-CoordDir", str(self.coord), "-LanesDir", str(self.lanes),
                "-UserProfileDir", str(self.home), *extra,
            ],
            capture_output=True,
            text=True,
            errors="replace",
        )

    def test_the_installer_is_ascii_or_has_a_bom(self) -> None:
        data = INSTALLER.read_bytes()
        self.assertTrue(data.startswith(b"\xef\xbb\xbf") or all(byte < 128 for byte in data))

    def test_what_if_writes_nothing(self) -> None:
        done = self.install("-WhatIf")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(list(self.managed.iterdir()), [])

    def test_install_update_and_uninstall_in_a_temporary_root(self) -> None:
        done = self.install()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        installed = self.managed / "kohbor-guard" / "kohbor_guard.py"
        self.assertEqual(installed.read_bytes(), GUARD_PATH.read_bytes())
        self.assertIn("SHA-256", done.stdout)
        config = json.loads((self.managed / "kohbor-guard" / "kohbor_guard_config.json").read_text(encoding="utf-8"))
        deadline = dt.datetime.fromisoformat(config["enforce_after"])
        hours = (deadline - dt.datetime.now(dt.timezone.utc)).total_seconds() / 3600
        self.assertTrue(47 < hours <= 48, hours)
        settings = json.loads((self.managed / "managed-settings.json").read_text(encoding="utf-8"))
        self.assertEqual(list(settings), ["hooks"])
        self.assertEqual(settings["hooks"]["PreToolUse"][0]["hooks"][0]["args"][2], str(installed))
        self.assertFalse((self.coord / "guard-log").exists(), "the self-test must not write the ledger")

        again = self.install()
        self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
        kept = json.loads((self.managed / "kohbor-guard" / "kohbor_guard_config.json").read_text(encoding="utf-8"))
        self.assertEqual(kept["enforce_after"], config["enforce_after"], "an update keeps the deadline")

        removed = self.install("-Uninstall")
        self.assertEqual(removed.returncode, 0, removed.stdout + removed.stderr)
        self.assertFalse((self.managed / "managed-settings.json").exists())
        self.assertFalse((self.managed / "kohbor-guard").exists())

    def test_an_invalid_managed_settings_file_stops_the_install(self) -> None:
        write(self.managed / "managed-settings.json", "{broken")
        done = self.install()
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual((self.managed / "managed-settings.json").read_text(encoding="utf-8"), "{broken")
        self.assertFalse((self.managed / "kohbor-guard").exists())


@unittest.skipIf(os.environ.get("KOHBOR_TOOL_TESTS_SKIP_GIT") or shutil.which("git") is None, "git tests skipped")
class PrePushTripwireTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(temp.cleanup)
        base = Path(temp.name)
        self.repo = base / "repo"
        self.root = base / "ClaudeCode"
        self.env = {key: value for key, value in os.environ.items() if not key.startswith(("GIT_", "KOHBOR_"))}
        self.env.update(
            GIT_AUTHOR_NAME="t",
            GIT_AUTHOR_EMAIL="t@example.invalid",
            GIT_COMMITTER_NAME="t",
            GIT_COMMITTER_EMAIL="t@example.invalid",
            GIT_CONFIG_GLOBAL=os.devnull,
            KOHBOR_GUARD_ROOT=str(self.root),
            KOHBOR_PYTHON=Path(sys.executable).as_posix(),
        )
        self.git("init", "--bare", "-q", str(base / "remote.git"), cwd=base)
        self.git("init", "-q", "-b", "main", str(self.repo), cwd=base)
        self.git("remote", "add", "origin", str(base / "remote.git"))
        write(self.repo / "tools" / "hooks" / "claude" / "kohbor_guard.py", "print(1)\n")
        self.git("add", "tools")
        self.git("commit", "-q", "-m", "guard")
        hook = self.repo / ".git" / "hooks" / "pre-push"
        hook.parent.mkdir(exist_ok=True)
        hook.write_bytes(PRE_PUSH.read_bytes().replace(b"\r\n", b"\n"))
        hook.chmod(0o755)

    def git(self, *args: str, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["git", *args], cwd=cwd or self.repo, env=self.env, check=True, capture_output=True, text=True,
            errors="replace",
        )

    def push(self) -> str:
        return self.git("push", "origin", "main").stderr

    def installed(self, settings: str | None, text: bytes = b"print(1)\r\n") -> None:
        (self.root / "kohbor-guard").mkdir(parents=True)
        (self.root / "kohbor-guard" / "kohbor_guard.py").write_bytes(text)
        if settings is not None:
            write(self.root / "managed-settings.json", settings)

    def test_nothing_is_said_when_the_guard_is_not_installed(self) -> None:
        self.assertNotIn("guard", self.push())

    def test_a_current_install_is_silent(self) -> None:
        self.installed('{"hooks": {"x": "kohbor_guard.py"}}')
        self.assertNotIn("warning", self.push())

    def test_broken_settings_warn_and_do_not_block(self) -> None:
        self.installed("{broken")
        self.assertIn("does not parse", self.push())

    def test_missing_settings_warn(self) -> None:
        self.installed(None)
        self.assertIn("is not called", self.push())

    def test_a_different_installed_guard_warns(self) -> None:
        self.installed('{"hooks": {"x": "kohbor_guard.py"}}', b"print(2)\n")
        self.assertIn("differs", self.push())


if __name__ == "__main__":
    unittest.main()

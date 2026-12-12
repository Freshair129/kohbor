"""Tests for tools/claim.py and validate_agents.py --who. Temporary ledgers only; nothing touches the real ledger."""

from __future__ import annotations

import contextlib
import io
import json
import shutil
import socket
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import claim as cl  # noqa: E402
import validate_agents as va  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]


class ClaimTests(unittest.TestCase):
    def setUp(self) -> None:
        self.dir = Path(tempfile.mkdtemp(prefix="claim-test-"))
        self.addCleanup(shutil.rmtree, self.dir, True)
        (self.dir / "claims").mkdir()

    def run_cli(self, *args: str):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cl.main(["--coord", str(self.dir), "--repo", str(REPO_ROOT), *args])
        return code, out.getvalue(), err.getvalue()

    def open(self, task="t1", area="docs/x/**", branch="b", **extra) -> tuple[int, str, str]:
        args = ["open", "--domain", "governance", "--task", task, "--write-area", area, "--branch", branch, "--session", "s",
                "--role", "lead", "--profile", "sonnet55-high", "--model", "claude-sonnet-5-5", "--effort", "high"]
        for k, v in extra.items():
            args += [f"--{k.replace('_', '-')}", v]
        return self.run_cli(*args)

    def test_open_writes_valid_json_with_structured_fields(self) -> None:
        code, out, _ = self.open(task_type="governance-change")
        self.assertEqual(code, 0, out)
        data = json.loads((self.dir / "claims" / "governance__t1.json").read_text(encoding="utf-8"))
        self.assertEqual(data["status"], "active")
        holder = dict(data["holder"])
        self.assertEqual(holder.pop("host"), socket.gethostname())
        self.assertIn("session_id", holder)  # null when the app did not give one: unknown is a real state
        self.assertIs(holder.pop("registry_checked"), True)
        holder.pop("session_id")
        self.assertEqual(holder, {"role": "lead", "profile": "sonnet55-high", "model": "claude-sonnet-5-5", "effort": "high", "session": "s", "task_type": "governance-change"})
        self.assertEqual(data["workers"], [])
        self.assertTrue(data["base_commit"])
        self.assertTrue(data["expires"] > data["started"])

    def test_open_stores_the_session_id_when_given(self) -> None:
        self.assertEqual(self.open(session_id="local_abc")[0], 0)
        data = json.loads((self.dir / "claims" / "governance__t1.json").read_text(encoding="utf-8"))
        self.assertEqual(data["holder"]["session_id"], "local_abc")

    def test_unknown_role_or_profile_is_refused_naming_the_valid_values_and_nothing_is_written(self) -> None:
        for args, needle in ((("--role", "ghost-role"), "role 'ghost-role' is not in"), (("--profile", "ghost-profile"), "profile 'ghost-profile' is not in")):
            argv = ["open", "--domain", "governance", "--task", "t1", "--write-area", "docs/x/**", "--branch", "b", "--session", "s",
                    "--role", "lead", "--profile", "sonnet55-high", "--model", "m"]
            argv[argv.index(args[0]) + 1] = args[1]
            code, _, err = self.run_cli(*argv)
            self.assertEqual(code, 2, err)
            self.assertIn(needle, err)
            self.assertIn("valid " + args[0][2:] + "s:", err)
            self.assertEqual(list((self.dir / "claims").iterdir()), [])

    def test_an_unreadable_registry_fails_closed(self) -> None:
        fake = Path(tempfile.mkdtemp(prefix="noreg-"))
        self.addCleanup(shutil.rmtree, fake, True)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cl.main(["--coord", str(self.dir), "--repo", str(fake), "open", "--domain", "governance", "--task", "t1", "--write-area", "x/y.py", "--branch", "b",
                            "--session", "s", "--role", "lead", "--profile", "sonnet55-high", "--model", "m"])
        self.assertEqual(code, 2)
        self.assertIn("cannot read", err.getvalue())
        self.assertEqual(list((self.dir / "claims").iterdir()), [])

    def test_old_claims_stay_readable_and_are_not_rewritten_by_list(self) -> None:
        old = self.dir / "claims" / "old__x.json"
        old.write_text(json.dumps({"status": "active", "branch": "b", "model": "Claude Opus 5.5", "expires": "2999-01-01T00:00:00+00:00"}), encoding="utf-8")
        before = old.read_text(encoding="utf-8")
        code, out, _ = self.run_cli("list")
        self.assertEqual(code, 0)
        self.assertIn("unstructured: Claude Opus 5.5", out)
        self.assertEqual(old.read_text(encoding="utf-8"), before)

    def test_parent_scope_child_inside_is_accepted_and_recorded(self) -> None:
        self.assertEqual(self.open(task="parent", area="tools/**")[0], 0)
        code, out, err = self.open(task="child", area="tools/tests/test_x.py", parent="governance__parent")
        self.assertEqual(code, 0, err)
        data = json.loads((self.dir / "claims" / "governance__child.json").read_text(encoding="utf-8"))
        self.assertEqual(data["parent"], {"claim": "governance__parent", "session": "s"})
        self.assertEqual(self.open(task="child2", area="tools/tests/", parent="governance__parent")[0], 0)
        self.assertEqual(self.open(task="child3", area="tools/*.py", parent="governance__parent")[0], 0)

    def test_parent_scope_wider_child_is_refused_and_nothing_is_written(self) -> None:
        self.assertEqual(self.open(task="parent", area="tools/tests/**")[0], 0)
        for i, area in enumerate(("tools/**", "tools/claim.py", "docs/x.md")):
            code, _, err = self.open(task=f"c{i}", area=area, parent="governance__parent")
            self.assertEqual(code, 2, (area, err))
            self.assertIn("not inside the write area of parent governance__parent", err)
            self.assertFalse((self.dir / "claims" / f"governance__c{i}.json").exists())

    def test_the_error_for_a_bad_role_lists_the_registry_roles(self) -> None:
        code, _, err = self.run_cli("open", "--domain", "governance", "--task", "t1", "--write-area", "x/y.py", "--branch", "b", "--session", "s",
                                    "--role", "nope", "--profile", "sonnet55-high", "--model", "m")
        self.assertEqual(code, 2)
        self.assertIn("general-worker", err)
        self.assertNotIn("profile 'sonnet55-high'", err)

    def test_open_applies_the_same_registry_check_as_who_and_a_compliant_claim_round_trips(self) -> None:
        argv = ["open", "--domain", "governance", "--task", "e", "--write-area", "tools/**", "--branch", "feat/x", "--session", "agent-enforcement",
                "--model", "claude-sonnet-5-5", "--effort", "high"]
        # the claim as first opened for the enforcement task (general-worker, sonnet55-high, implementation) is not a registry route: refused
        code, _, err = self.run_cli(*argv, "--role", "general-worker", "--profile", "sonnet55-high", "--task-type", "implementation")
        self.assertEqual(code, 2)
        self.assertIn("is not a registry route in domain governance", err)
        self.assertEqual(list((self.dir / "claims").iterdir()), [])
        # the compliant equivalent opens, and validate_agents accepts exactly what open wrote
        code, _, err = self.run_cli(*argv, "--role", "lead", "--profile", "sonnet55-high", "--task-type", "governance-change")
        self.assertEqual(code, 0, err)
        data = json.loads((self.dir / "claims" / "governance__e.json").read_text(encoding="utf-8"))
        reg, domains = va.load(REPO_ROOT), va.domain_info(REPO_ROOT)
        self.assertEqual(va.marked_claim_problems(reg, domains, [("governance__e", data)], "feat/x"), [])

    def test_open_refuses_an_unknown_domain_a_wrong_model_and_a_wrong_effort(self) -> None:
        for extra, needle in ((("--domain", "ghost"), "domain 'ghost' is not a registry domain"), (("--model", "gpt-6-luna"), "model gpt-6-luna differs"), (("--effort", "low"), "effort low differs")):
            argv = {"--domain": "governance", "--task": "t", "--write-area": "x/y.py", "--branch": "b", "--session": "s", "--role": "lead", "--profile": "sonnet55-high",
                    "--model": "claude-sonnet-5-5", "--effort": "high"}
            argv[extra[0]] = extra[1]
            code, _, err = self.run_cli("open", *[x for kv in argv.items() for x in kv])
            self.assertEqual(code, 2, err)
            self.assertIn(needle, err)
            self.assertEqual(list((self.dir / "claims").iterdir()), [])

    def test_a_branch_that_is_not_checked_out_gets_a_loud_warning_but_the_claim_is_written(self) -> None:
        code, _, err = self.open(branch="not-the-checked-out-branch")
        self.assertEqual(code, 0, err)
        self.assertIn("WARNING !!!", err)
        self.assertIn("NOT the branch checked out here", err)
        self.assertTrue((self.dir / "claims" / "governance__t1.json").is_file())
        real = va.current_branch(REPO_ROOT)
        if real:
            code, _, err = self.open(task="t2", branch=real)
            self.assertNotIn("WARNING", err)

    def test_an_unmarked_parent_is_refused(self) -> None:
        (self.dir / "claims" / "governance__old.json").write_text(json.dumps({"status": "active", "branch": "b", "write_area": ["tools/**"], "holder": {"role": "lead"}}), encoding="utf-8")
        code, _, err = self.open(task="c", area="tools/x.py", parent="governance__old")
        self.assertEqual(code, 2)
        self.assertIn("not opened with the registry check", err)

    def test_pattern_within_is_segment_wise_and_refuses_every_known_widening(self) -> None:
        pw = cl.pattern_within
        wider = [("tools/**", "tools/*"), ("a/b*", "a/b/**"), ("to*/x", "to/**"), ("tools/../apps/**", "tools/**"), ("tools/a*.py", "tools/*.py"),
                 ("tools/claim.py", "tools/tests/**"), ("tools/sub/x.py", "tools/*"), ("tool", "tools/**"), ("tools/x*", "tools/y/**"), ("../x", "**/x"), ("tools/./x", "tools/**")]
        for child, parent in wider:
            self.assertFalse(pw(child, parent), (child, parent))
        inside = [(".github/workflows/**", ".github/**"), ("./tools/x.py", "tools/**"), ("tools/tests/x.py", "tools/**"), ("tools/*.py", "tools/**"), ("tools/a.py", "tools/*.py"),
                  ("tools/tests/", "tools/tests/**"), ("tools/**", "tools/**"), ("tools/tests/**", "tools"), ("tools/x.py", "tools/*"), ("docs/a*/x.md", "docs/**")]
        for child, parent in inside:
            self.assertTrue(pw(child, parent), (child, parent))
        self.assertEqual(cl.strip_dot_slash("./.github/x"), ".github/x")
        self.assertEqual(cl.static_prefix(".github/workflows/**"), ".github/workflows")

    def test_a_wider_child_is_refused_by_open_for_each_example(self) -> None:
        for i, (child, parent) in enumerate((("tools/**", "tools/*"), ("a/b*", "a/b/**"), ("to*/x", "to/**"), ("tools/../apps/**", "tools/**"))):
            self.assertEqual(self.open(task=f"p{i}", area=parent)[0], 0)
            code, _, err = self.open(task=f"k{i}", area=child, parent=f"governance__p{i}")
            self.assertEqual(code, 2, (child, parent, err))
        self.assertEqual(self.open(task="pg", area=".github/**")[0], 0)
        self.assertEqual(self.open(task="kg", area=".github/workflows/**", parent="governance__pg")[0], 0)

    def test_parent_must_exist_and_be_active(self) -> None:
        code, _, err = self.open(task="c", area="tools/x.py", parent="governance__ghost")
        self.assertEqual(code, 2)
        self.assertIn("no claim file governance__ghost.json", err)
        self.open(task="parent", area="tools/**")
        self.run_cli("close", "governance__parent", "--last-commit", "abc")
        code, _, err = self.open(task="c", area="tools/x.py", parent="governance__parent")
        self.assertEqual(code, 2)
        self.assertIn("is not active", err)

    def test_whole_checkout_child_needs_a_whole_checkout_parent(self) -> None:
        self.open(task="parent", area="tools/**")
        code, _, err = self.open(task="c", area=str(REPO_ROOT), parent="governance__parent")
        self.assertEqual(code, 2, err)

    def test_open_twice_with_one_name_fails_the_second_time_and_keeps_the_first(self) -> None:
        self.assertEqual(self.open(note="first")[0], 0)
        before = (self.dir / "claims" / "governance__t1.json").read_text(encoding="utf-8")
        code, _, err = self.open(area="other/**", note="second")
        self.assertEqual(code, 1)
        self.assertIn("already exists", err)
        self.assertEqual((self.dir / "claims" / "governance__t1.json").read_text(encoding="utf-8"), before)

    def test_overlapping_active_claim_on_the_same_branch_is_listed_not_refused(self) -> None:
        self.open(task="t1", area="docs/x/**")
        code, out, _ = self.open(task="t2", area="docs/x/y.md")
        self.assertEqual(code, 0)
        self.assertIn("OVERLAP with active claim governance__t1.json", out)
        code, out, _ = self.open(task="t3", area="docs/x/z.md", branch="other-branch")
        self.assertNotIn("OVERLAP", out)
        code, out, _ = self.open(task="t4", area="crates/**")
        self.assertNotIn("OVERLAP", out)

    def test_overlap_sees_absolute_write_areas_and_whole_checkout_claims(self) -> None:
        repo = str(REPO_ROOT)
        self.open(task="t1", area=repo + " (whole checkout)")
        code, out, _ = self.open(task="t2", area="docs/x.md")
        self.assertIn("OVERLAP with active claim governance__t1.json", out)
        self.open(task="t3", area=repo + "/docs/**", branch="other")
        code, out, _ = self.open(task="t4", area="docs/y.md", branch="other")
        self.assertIn("OVERLAP with active claim governance__t3.json", out)

    def test_bad_names_are_refused_and_nothing_is_written(self) -> None:
        code, _, err = self.run_cli("open", "--domain", "../evil", "--task", "t", "--write-area", "x", "--branch", "b", "--session", "s", "--role", "lead", "--profile", "p", "--model", "m")
        self.assertEqual(code, 2)
        self.assertEqual(list((self.dir / "claims").iterdir()), [])

    def test_close_sets_status_and_keeps_the_file(self) -> None:
        self.open()
        code, out, _ = self.run_cli("close", "governance__t1", "--last-commit", "abc1234", "--note", "finished")
        self.assertEqual(code, 0, out)
        data = json.loads((self.dir / "claims" / "governance__t1.json").read_text(encoding="utf-8"))
        self.assertEqual((data["status"], data["last_commit"]), ("done", "abc1234"))
        self.assertIn("finished", data["note"])
        self.assertTrue(data["finished"])
        self.assertEqual(self.run_cli("close", "governance__missing")[0], 1)

    def test_close_rewrites_a_legacy_claim_as_valid_json(self) -> None:
        (self.dir / "claims" / "old__x.json").write_text('{"status": "active", "worktree": "F:\\kohbor"}', encoding="utf-8")
        self.assertEqual(self.run_cli("close", "old__x", "--last-commit", "abc")[0], 0)
        json.loads((self.dir / "claims" / "old__x.json").read_text(encoding="utf-8"))

    def test_list_shows_active_claims_and_all_with_the_flag(self) -> None:
        self.open(task="t1")
        self.open(task="t2")
        self.run_cli("close", "governance__t1", "--last-commit", "abc")
        self.assertIn("1 claim(s) listed", self.run_cli("list")[1])
        self.assertIn("2 claim(s) listed", self.run_cli("list", "--all")[1])

    def test_close_does_not_touch_an_existing_tmp_file_and_leaves_none_behind(self) -> None:
        self.open()
        stale = self.dir / "claims" / "governance__t1.json.tmp"
        stale.write_text("not mine", encoding="utf-8")
        self.assertEqual(self.run_cli("close", "governance__t1", "--last-commit", "abc")[0], 0)
        self.assertEqual(stale.read_text(encoding="utf-8"), "not mine")
        self.assertEqual(sorted(p.name for p in (self.dir / "claims").iterdir()), ["governance__t1.json", "governance__t1.json.tmp"])

    def test_missing_ledger_is_not_created(self) -> None:
        with self.assertRaises(SystemExit):
            cl.main(["--coord", str(self.dir / "nowhere"), "list"])
        self.assertFalse((self.dir / "nowhere").exists())

    def test_tool_writes_only_inside_the_ledger(self) -> None:
        def snapshot() -> dict:
            return {str(p.relative_to(REPO_ROOT)): (p.stat().st_size, p.stat().st_mtime_ns) for p in REPO_ROOT.rglob("*")
                    if p.is_file() and not {".git", "__pycache__", "node_modules", "target"} & set(p.relative_to(REPO_ROOT).parts)}

        before = snapshot()
        self.open()
        self.assertEqual(snapshot(), before)
        # the assertion must be able to fail: a write below an existing directory changes the snapshot
        probe = REPO_ROOT / "tools" / "tests" / "fixtures" / "_probe.tmp"
        probe.write_text("x", encoding="utf-8")
        try:
            self.assertNotEqual(snapshot(), before)
        finally:
            probe.unlink()


class WhoTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.reg = va.load(REPO_ROOT)
        cls.domains = va.domain_info(REPO_ROOT)

    def who(self, *claims: dict):
        return va.who(self.reg, self.domains, [(f"c{i}", c) for i, c in enumerate(claims)])

    GOOD = {"status": "active", "domain": "packs", "task": "S9", "branch": "b", "expires": "2999-01-01T00:00:00+00:00",
            "holder": {"role": "lead", "profile": "claude-session", "model": "x", "task_type": "integrate"},
            "workers": [{"role": "general-worker", "profile": "luna-max", "model": "gpt-6-luna", "effort": "max", "task_type": "implement"}]}

    def test_counts_active_claims_and_workers_and_stationed_agents(self) -> None:
        lines, problems, _ = self.who(self.GOOD, dict(self.GOOD, task="S10", workers=[]), dict(self.GOOD, status="done"))
        self.assertEqual(problems, [])
        self.assertEqual(lines[-1], "2 active claim(s), 1 worker(s), 0 stationed agent(s)")
        self.assertTrue(lines[0].startswith("packs | S9 | lead x"))

    def test_a_profile_or_role_that_is_not_in_the_registry_is_a_problem(self) -> None:
        bad = dict(self.GOOD, workers=[{"role": "ghost", "profile": "luna-max", "task_type": "implement"},
                                       {"role": "general-worker", "profile": "ghost", "task_type": "implement"}])
        _, problems, _ = self.who(bad)
        self.assertTrue(any("role 'ghost' is not a registry role" in p for p in problems), problems)
        self.assertTrue(any("profile 'ghost' is not a registry profile" in p for p in problems), problems)

    def test_a_worker_that_is_not_the_route_is_a_problem(self) -> None:
        bad = dict(self.GOOD, workers=[{"role": "test-worker", "profile": "sol-xhigh", "task_type": "implement"}])
        _, problems, _ = self.who(bad)
        self.assertTrue(any("is not a registry route in domain packs" in p for p in problems), problems)

    def test_model_effort_and_task_type_must_match(self) -> None:
        bad = dict(self.GOOD, workers=[{"role": "general-worker", "profile": "luna-max", "model": "gpt-6.1-terra", "effort": "high", "task_type": "implement"},
                                       {"role": "general-worker", "profile": "luna-max"}])
        _, problems, _ = self.who(bad)
        self.assertTrue(any("model gpt-6.1-terra differs from gpt-6-luna" in p for p in problems), problems)
        self.assertTrue(any("effort high differs from max" in p for p in problems), problems)
        self.assertTrue(any("a worker needs a task_type" in p for p in problems), problems)

    def test_unstructured_legacy_claims_are_a_note_not_a_problem(self) -> None:
        lines, problems, notes = self.who({"status": "active", "domain": "x", "task": "t", "model": "claude (session)", "branch": "b"})
        self.assertEqual(problems, [])
        self.assertTrue(any("holder is unstructured" in n for n in notes))
        self.assertIn("unstructured: claude (session)", lines[0])

    def test_a_claim_for_an_unknown_domain_is_a_problem(self) -> None:
        _, problems, _ = self.who(dict(self.GOOD, domain="ghost"))
        self.assertTrue(any("domain 'ghost' is not a registry domain" in p for p in problems), problems)

    def test_cli_who_reads_a_ledger_and_enforce_exits_1_on_a_problem(self) -> None:
        d = Path(tempfile.mkdtemp(prefix="who-"))
        self.addCleanup(shutil.rmtree, d, True)
        (d / "claims").mkdir()
        (d / "claims" / "a.json").write_text(json.dumps(self.GOOD), encoding="utf-8")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--who", "--coord", str(d), "--enforce"]), 0)
        self.assertIn("1 active claim(s), 1 worker(s)", out.getvalue())
        bad = dict(self.GOOD, workers=[{"role": "ghost", "profile": "luna-max", "task_type": "implement"}])
        (d / "claims" / "a.json").write_text(json.dumps(bad), encoding="utf-8")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--who", "--coord", str(d), "--enforce"]), 1)
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--who", "--coord", str(d)]), 0)


class MarkedClaimTests(unittest.TestCase):
    """E2: only claims that carry holder.registry_checked are enforced; old claims stay report-only."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.reg = va.load(REPO_ROOT)
        cls.domains = va.domain_info(REPO_ROOT)

    HOLDER = {"role": "general-worker", "profile": "sonnet55-high", "model": "claude-sonnet-5-5", "effort": "high", "session": "s",
              "session_id": None, "host": "h", "registry_checked": True}
    CLAIM = {"status": "active", "domain": "packs", "task": "t", "branch": "feat/x", "holder": HOLDER, "workers": []}

    def problems(self, *claims: dict, branch="feat/x"):
        return va.marked_claim_problems(self.reg, self.domains, [(f"c{i}", c) for i, c in enumerate(claims)], branch)

    def test_a_good_marked_claim_has_no_problem(self) -> None:
        self.assertEqual(self.problems(self.CLAIM), [])

    def test_a_marked_claim_for_an_unknown_domain_or_a_wrong_model_is_a_problem(self) -> None:
        self.assertTrue(any("domain 'ghost' is not a registry domain" in p for p in self.problems(dict(self.CLAIM, domain="ghost"))))
        bad = dict(self.CLAIM, holder=dict(self.HOLDER, model="gpt-6-luna"))
        self.assertTrue(any("model gpt-6-luna differs" in p for p in self.problems(bad)))
        no_host = dict(self.HOLDER)
        del no_host["host"]
        self.assertTrue(any("no host" in p for p in self.problems(dict(self.CLAIM, holder=no_host))))

    def test_an_unmarked_claim_with_the_same_defects_is_not_judged_here(self) -> None:
        old = dict(self.CLAIM, domain="ghost", holder={k: v for k, v in dict(self.HOLDER, role="ghost").items() if k != "registry_checked"})
        self.assertEqual(self.problems(old), [])
        self.assertEqual(self.problems(dict(self.CLAIM, domain="ghost", holder=dict(self.HOLDER, registry_checked=False))), [])

    def test_only_the_current_branch_and_active_claims_count(self) -> None:
        bad = dict(self.CLAIM, domain="ghost")
        self.assertEqual(self.problems(dict(bad, branch="other")), [])
        self.assertEqual(self.problems(dict(bad, status="done")), [])
        self.assertTrue(va.marked_claim_problems(self.reg, self.domains, [("c", dict(bad, branch="other"))], None))

    def test_current_branch_is_read_without_a_process_for_a_folder_a_worktree_file_and_a_detached_head(self) -> None:
        d = Path(tempfile.mkdtemp(prefix="branch-"))
        self.addCleanup(shutil.rmtree, d, True)
        (d / "plain" / ".git").mkdir(parents=True)
        (d / "plain" / ".git" / "HEAD").write_text("ref: refs/heads/feat/a\n", encoding="utf-8")
        self.assertEqual(va.current_branch(d / "plain"), "feat/a")
        (d / "gitdirs" / "wt").mkdir(parents=True)
        (d / "gitdirs" / "wt" / "HEAD").write_text("ref: refs/heads/fix/b\n", encoding="utf-8")
        (d / "wt").mkdir()
        (d / "wt" / ".git").write_text("gitdir: " + str(d / "gitdirs" / "wt") + "\n", encoding="utf-8")
        self.assertEqual(va.current_branch(d / "wt"), "fix/b")
        (d / "gitdirs" / "wt" / "HEAD").write_text("0123456789abcdef\n", encoding="utf-8")
        self.assertEqual(va.current_branch(d / "wt"), "")
        self.assertEqual(va.current_branch(d / "nowhere"), "")

    def test_a_null_session_id_is_a_note_not_a_problem(self) -> None:
        self.assertEqual(self.problems(self.CLAIM), [])
        notes = va.marked_claim_notes([("c", self.CLAIM)], "feat/x")
        self.assertEqual(len(notes), 1)
        self.assertIn("null session_id", notes[0])
        self.assertEqual(va.marked_claim_notes([("c", dict(self.CLAIM, holder=dict(self.HOLDER, session_id="local_x")))], "feat/x"), [])

    def test_a_missing_ledger_is_loud_but_does_not_fail(self) -> None:
        nowhere = Path(tempfile.mkdtemp(prefix="gone-")) / "missing"
        problems, notes = va.ledger_claim_problems(REPO_ROOT, nowhere)
        self.assertEqual(problems, [])
        self.assertTrue(any(n.startswith("PROBLEM coordination ledger or its claims folder not found") for n in notes))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--coord", str(nowhere)]), 0)
        self.assertIn("NOTE PROBLEM coordination ledger", out.getvalue())

    def test_a_crash_fails_when_the_branch_has_a_marked_claim_and_not_otherwise(self) -> None:
        branch = va.current_branch(REPO_ROOT)
        if not branch:
            self.skipTest("no current branch")
        d = Path(tempfile.mkdtemp(prefix="crash-"))
        self.addCleanup(shutil.rmtree, d, True)
        (d / "claims").mkdir()
        original = va.check
        va.check = lambda root: (_ for _ in ()).throw(RuntimeError("boom"))
        self.addCleanup(setattr, va, "check", original)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--coord", str(d)]), 0)  # no marked claim: report-only, as before
            (d / "claims" / "m.json").write_text(json.dumps(dict(self.CLAIM, branch=branch)), encoding="utf-8")
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--coord", str(d)]), 1)
        self.assertIn("crashed while the branch has a registry-checked claim", out.getvalue())

    def test_the_default_run_fails_for_a_marked_problem_without_enforce(self) -> None:
        d = Path(tempfile.mkdtemp(prefix="marked-"))
        self.addCleanup(shutil.rmtree, d, True)
        (d / "claims").mkdir()
        branch = va.current_branch(REPO_ROOT)
        if not branch:
            self.skipTest("no current branch to attach the claim to")
        (d / "claims" / "m.json").write_text(json.dumps(dict(self.CLAIM, domain="ghost", branch=branch)), encoding="utf-8")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--coord", str(d)]), 1)
        self.assertIn("domain 'ghost' is not a registry domain", out.getvalue())
        (d / "claims" / "m.json").write_text(json.dumps(dict(self.CLAIM, domain="ghost", branch=branch, holder={k: v for k, v in self.HOLDER.items() if k != "registry_checked"})), encoding="utf-8")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(va.main(["--root", str(REPO_ROOT), "--coord", str(d)]), 0)  # the same claim without the marker stays report-only


if __name__ == "__main__":
    unittest.main()

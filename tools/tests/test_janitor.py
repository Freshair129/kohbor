"""Tests for tools/janitor.py: classification and the guarantee that it only reports. Synthetic repos in temp folders."""

from __future__ import annotations

import contextlib
import datetime as dt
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

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import janitor  # noqa: E402

GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"]


@unittest.skipIf(shutil.which("git") is None or os.environ.get("KOHBOR_TOOL_TESTS_SKIP_GIT") == "1", "git is not available or the git tests are skipped (gate --quick)")
class JanitorTests(unittest.TestCase):
    def setUp(self) -> None:
        self.dir = Path(tempfile.mkdtemp(prefix="janitor-test-"))
        self.addCleanup(shutil.rmtree, self.dir, True)
        self.origin = self.dir / "origin.git"
        self.repo = self.dir / "repo"
        self.coord = self.dir / "coord"
        (self.coord / "claims").mkdir(parents=True)
        (self.coord / "registry").mkdir(parents=True)
        self.run_git(self.dir, "init", "-q", "--bare", str(self.origin))
        self.run_git(self.dir, "init", "-q", "-b", "main", str(self.repo))
        self.run_git(self.repo, "remote", "add", "origin", str(self.origin))
        self.commit("base")
        self.run_git(self.repo, "push", "-q", "origin", "main")
        # merged into main and pushed
        self.run_git(self.repo, "checkout", "-q", "-b", "done-merged")
        self.commit("done work")
        self.run_git(self.repo, "checkout", "-q", "main")
        self.run_git(self.repo, "merge", "-q", "--ff-only", "done-merged")
        self.run_git(self.repo, "push", "-q", "origin", "main")
        # unmerged
        self.run_git(self.repo, "checkout", "-q", "-b", "wip-unmerged")
        self.commit("wip")
        self.run_git(self.repo, "checkout", "-q", "main")
        # merged but held by a claim
        self.run_git(self.repo, "branch", "held-by-claim", "main")
        (self.coord / "claims" / "x__y.json").write_text(json.dumps({"status": "active", "branch": "held-by-claim", "expires": "2999-01-01T00:00:00+00:00"}), encoding="utf-8")
        (self.coord / "registry" / "branches.json").write_text(json.dumps({"repo_F_kohbor": {"worktrees": []}}), encoding="utf-8")

    def run_git(self, cwd: Path, *args: str) -> str:
        return subprocess.run([*GIT, *args], cwd=cwd, capture_output=True, text=True, check=True).stdout

    def commit(self, msg: str) -> None:
        (self.repo / f"{msg.replace(' ', '_')}.txt").write_text(msg, encoding="utf-8")
        self.run_git(self.repo, "add", "-A")
        self.run_git(self.repo, "commit", "-q", "-m", msg)

    def collect(self, min_age: int = 0) -> dict:
        return janitor.collect(self.repo, self.coord, "main", min_age, dt.datetime.now(dt.timezone.utc))

    def by_name(self, rep: dict) -> dict:
        return {b["name"]: b for b in rep["branches"]}

    def snapshot(self) -> tuple[str, str, str]:
        return (self.run_git(self.repo, "for-each-ref"), self.run_git(self.repo, "worktree", "list"), self.run_git(self.repo, "stash", "list"))

    def test_classification(self) -> None:
        b = self.by_name(self.collect())
        self.assertEqual(b["main"]["class"], "BASE")
        self.assertEqual(b["done-merged"]["class"], "PROPOSE-TO-OWNER")
        self.assertEqual(b["wip-unmerged"]["class"], "REPORT")
        self.assertIn("not merged into main", b["wip-unmerged"]["reasons"])
        self.assertEqual(b["held-by-claim"]["class"], "REPORT")
        self.assertTrue(any("active claim x__y.json" in r for r in b["held-by-claim"]["reasons"]))

    def test_current_branch_and_worktree_are_never_proposed(self) -> None:
        self.run_git(self.repo, "checkout", "-q", "done-merged")
        b = self.by_name(self.collect())
        self.assertEqual(b["done-merged"]["class"], "REPORT")
        self.assertTrue(any("checked out" in r for r in b["done-merged"]["reasons"]))
        self.run_git(self.repo, "checkout", "-q", "main")
        wt = self.dir / "wt"
        self.run_git(self.repo, "worktree", "add", "-q", str(wt), "-b", "in-worktree")
        rep = self.collect()
        self.assertEqual(self.by_name(rep)["in-worktree"]["class"], "REPORT")
        unregistered = [w for w in rep["worktrees"] if "unregistered worktree" in w["reasons"]]
        self.assertTrue(unregistered)
        self.assertTrue(any("unregistered" in f for f in rep["red_flags"]))

    def test_unpushed_work_blocks_a_proposal(self) -> None:
        self.run_git(self.repo, "checkout", "-q", "done-merged")
        self.run_git(self.repo, "push", "-q", "-u", "origin", "done-merged")
        self.commit("more after push")
        self.run_git(self.repo, "checkout", "-q", "main")
        self.run_git(self.repo, "merge", "-q", "--ff-only", "done-merged")
        b = self.by_name(self.collect())["done-merged"]
        self.assertEqual(b["class"], "REPORT")
        self.assertTrue(any("unpushed" in r or "not in origin/main" in r for r in b["reasons"]))

    def test_local_only_merge_is_not_proposed(self) -> None:
        self.run_git(self.repo, "checkout", "-q", "-b", "local-merged")
        self.commit("local only")
        self.run_git(self.repo, "checkout", "-q", "main")
        self.run_git(self.repo, "merge", "-q", "--ff-only", "local-merged")  # main is now ahead of origin/main
        b = self.by_name(self.collect())["local-merged"]
        self.assertEqual(b["class"], "REPORT")
        self.assertTrue(any("not in origin/main" in r for r in b["reasons"]))

    def test_age_only_controls_the_auto_eligible_flag(self) -> None:
        young = self.by_name(self.collect(min_age=7))["done-merged"]
        self.assertEqual(young["class"], "PROPOSE-TO-OWNER")
        self.assertFalse(young["auto_eligible"])
        self.assertTrue(self.by_name(self.collect(min_age=0))["done-merged"]["auto_eligible"])

    def test_report_changes_nothing(self) -> None:
        before = self.snapshot()
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = janitor.main(["--repo", str(self.repo), "--coord", str(self.coord), "--out", str(self.dir / "report.md")])
        self.assertEqual(code, 0)
        self.assertEqual(before, self.snapshot())
        text = out.getvalue()
        self.assertIn("report only: nothing was deleted", text)
        self.assertIn("git branch -d done-merged", text)  # shown, never run
        self.assertIn("done-merged", self.run_git(self.repo, "branch"))
        self.assertTrue((self.dir / "report.md").is_file())

    def tip(self, branch: str) -> str:
        return self.run_git(self.repo, "rev-parse", branch).strip()

    def collect_pr(self, prs, lanes=None, min_age: int = 0) -> dict:
        return janitor.collect(self.repo, self.coord, "main", min_age, dt.datetime.now(dt.timezone.utc), prs, "", lanes)

    def orphan_names(self, rep: dict) -> dict:
        return {b["name"]: b["pr_class"] for b in rep["orphans"]["branches"]}

    def test_orphan_branches_need_no_claim_and_no_open_pr(self) -> None:
        prs = {"wip-unmerged": [{"number": 7, "state": "OPEN", "headRefOid": self.tip("wip-unmerged")}],
               "done-merged": [{"number": 5, "state": "MERGED", "headRefOid": self.tip("done-merged")}]}
        names = self.orphan_names(self.collect_pr(prs))
        self.assertNotIn("main", names)
        self.assertNotIn("held-by-claim", names)  # active claim
        self.assertNotIn("wip-unmerged", names)  # open PR
        self.assertEqual(names["done-merged"], "merged-same")

    def test_merged_same_needs_the_local_tip_to_equal_the_pr_head(self) -> None:
        stale = {"done-merged": [{"number": 5, "state": "MERGED", "headRefOid": "0" * 40}]}
        self.assertEqual(self.orphan_names(self.collect_pr(stale))["done-merged"], "merged-diverged")
        newest_closed = {"wip-unmerged": [{"number": 9, "state": "CLOSED", "headRefOid": self.tip("wip-unmerged")},
                                          {"number": 3, "state": "MERGED", "headRefOid": self.tip("wip-unmerged")}]}
        self.assertEqual(self.orphan_names(self.collect_pr(newest_closed))["wip-unmerged"], "closed-unmerged")  # the newest PR decides
        self.assertEqual(self.orphan_names(self.collect_pr({}))["wip-unmerged"], "no-pr")

    def test_without_pr_data_the_report_says_so_and_does_not_hide_anything(self) -> None:
        rep = self.collect_pr(None)
        self.assertEqual(rep["orphans"]["pr_data"], "unavailable")
        self.assertTrue(any("open-PR exemption was NOT applied" in n for n in rep["notes"]))
        self.assertEqual(set(self.orphan_names(rep).values()), {"pr-unknown"})

    def test_orphan_worktrees_skip_the_primary_checkout_claims_and_open_prs(self) -> None:
        for name in ("w-orphan", "w-claimed", "w-pr"):
            self.run_git(self.repo, "worktree", "add", "-q", str(self.dir / name), "-b", f"br-{name}")
        (self.coord / "claims" / "c__w.json").write_text(json.dumps({"status": "active", "branch": "br-w-claimed"}), encoding="utf-8")
        prs = {"br-w-pr": [{"number": 11, "state": "OPEN", "headRefOid": self.tip("br-w-pr")}]}
        rep = self.collect_pr(prs)
        self.assertEqual([Path(w["path"]).name for w in rep["orphans"]["worktrees"]], ["w-orphan"])
        # a claim that names the worktree path but another branch also covers it
        (self.coord / "claims" / "c__p.json").write_text(json.dumps({"status": "active", "branch": "other", "worktree": str(self.dir / "w-orphan")}), encoding="utf-8")
        self.assertEqual(self.collect_pr(prs)["orphans"]["worktrees"], [])
        # an expired but still active claim keeps the item out of the list: it does not free the area
        (self.coord / "claims" / "c__p.json").write_text(json.dumps({"status": "active", "branch": "other", "worktree": str(self.dir / "w-orphan"), "expires": "2000-01-01T00:00:00+00:00"}), encoding="utf-8")
        self.assertEqual(self.collect_pr(prs)["orphans"]["worktrees"], [])
        # a closed claim does not
        (self.coord / "claims" / "c__p.json").write_text(json.dumps({"status": "done", "branch": "other", "worktree": str(self.dir / "w-orphan")}), encoding="utf-8")
        self.assertEqual(len(self.collect_pr(prs)["orphans"]["worktrees"]), 1)

    def test_cargo_lanes_without_a_live_worktree_are_listed(self) -> None:
        self.run_git(self.repo, "worktree", "add", "-q", str(self.dir / "live-feature"), "-b", "feat/live-feature")
        lanes = self.dir / "lanes"
        for name in ("live-feature", "live-feature-release", "gone-feature", "main-abc123"):
            (lanes / name).mkdir(parents=True)
        (lanes / "gone-feature.log").write_text("log", encoding="utf-8")  # a file is not a lane
        rep = self.collect_pr({}, lanes)
        self.assertEqual(sorted(x["lane"] for x in rep["orphans"]["lanes"]), ["gone-feature", "main-abc123"])
        self.assertTrue(all("name match only" in x["reasons"][0] for x in rep["orphans"]["lanes"]))
        missing = self.collect_pr({}, self.dir / "no-lanes")
        self.assertEqual(missing["orphans"]["lanes"], [])
        self.assertTrue(any("is not present on this machine" in n for n in missing["notes"]))

    def test_lane_matching_is_exact_or_delimited_not_a_bare_prefix(self) -> None:
        keys = {"live-feature", "abcd"}
        self.assertTrue(janitor.lane_matches("live-feature", keys))
        self.assertTrue(janitor.lane_matches("Live-Feature-release", keys))
        self.assertTrue(janitor.lane_matches("abcd_r2", keys))
        self.assertTrue(janitor.lane_matches("abcd.old", keys))
        self.assertFalse(janitor.lane_matches("abcdef", keys))  # a longer unrelated name is not hidden by a short key
        self.assertFalse(janitor.lane_matches("live", keys))  # nor is a short lane name hidden by a longer key (the old reverse prefix)
        self.assertFalse(janitor.lane_matches("live-feat", keys))

    def test_a_full_page_of_pull_requests_is_noted_as_probably_truncated(self) -> None:
        rows = [{"number": i, "state": "MERGED", "headRefName": f"b{i}", "headRefOid": "0"} for i in range(janitor.PR_LIMIT)]
        real = janitor.subprocess.run
        fake = lambda *a, **k: subprocess.CompletedProcess(a, 0, json.dumps(rows), "")  # noqa: E731
        janitor.subprocess.run = fake
        try:
            prs, note = janitor.fetch_prs(self.repo)
            rep = self.collect_pr(prs)
            rep2 = janitor.collect(self.repo, self.coord, "main", 0, dt.datetime.now(dt.timezone.utc), prs, note)
            janitor.subprocess.run = lambda *a, **k: subprocess.CompletedProcess(a, 0, json.dumps(rows[:5]), "")
            _, small = janitor.fetch_prs(self.repo)
        finally:
            janitor.subprocess.run = real
        self.assertIn("probably truncated", note)
        self.assertTrue(any("probably truncated" in n for n in rep2["notes"]))
        self.assertEqual(small, "")

    def test_claim_exposure_lists_orphaned_children_stale_unmarked_claims_and_null_session_ids(self) -> None:
        (self.repo / "tools").mkdir(exist_ok=True)
        (self.repo / "tools" / "claim.py").write_text("registry_checked = True\n", encoding="utf-8")
        self.run_git(self.repo, "add", "-A")
        self.run_git(self.repo, "commit", "-q", "-m", "E1 lands")
        landing = janitor.e1_landing_date(self.repo)
        self.assertTrue(landing)
        later, earlier = "2999-01-01T00:00:00+00:00", "2000-01-01T00:00:00+00:00"
        marked = {"role": "lead", "registry_checked": True, "session_id": None}
        claims = [
            {"_file": "g__parent.json", "status": "done", "started": later, "holder": marked},
            {"_file": "g__child.json", "status": "active", "started": later, "holder": dict(marked, session_id="s"), "parent": {"claim": "g__parent"}},
            {"_file": "g__orphan.json", "status": "active", "started": later, "holder": dict(marked, session_id="s"), "parent": {"claim": "g__ghost"}},
            {"_file": "g__stale.json", "status": "active", "started": later, "holder": {"role": "lead"}},
            {"_file": "g__oldstyle.json", "status": "active", "started": earlier, "model": "free text"},
            {"_file": "g__nullsid.json", "status": "active", "started": later, "holder": marked},
        ]
        exp = janitor.claim_exposure(self.repo, claims, dt.datetime.now(dt.timezone.utc))
        self.assertEqual(exp["e1_landing_date"], landing)
        self.assertEqual(sorted(x.split(" ")[0] for x in exp["parent_not_active"]), ["g__child.json", "g__orphan.json"])
        self.assertEqual([x.split(" ")[0] for x in exp["unmarked_after_e1"]], ["g__stale.json"])  # the pre-E1 claim is not listed
        self.assertEqual(exp["marked_null_session_id"], ["g__nullsid.json"])
        none = janitor.claim_exposure(self.repo.parent, claims, dt.datetime.now(dt.timezone.utc))
        self.assertIsNone(none["e1_landing_date"])
        self.assertEqual(none["unmarked_after_e1"], [])

    def test_the_orphan_report_is_read_only_and_rendered(self) -> None:
        lanes = self.dir / "lanes"
        (lanes / "gone-lane").mkdir(parents=True)
        before = (self.snapshot(), sorted(p.name for p in lanes.iterdir()))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = janitor.main(["--repo", str(self.repo), "--coord", str(self.coord), "--lanes", str(lanes), "--no-gh"])
        self.assertEqual(code, 0)
        self.assertEqual(before, (self.snapshot(), sorted(p.name for p in lanes.iterdir())))
        text = out.getvalue()
        self.assertIn("## Orphans: no active claim and no open pull request", text)
        self.assertIn("cargo lane `gone-lane`", text)
        self.assertIn("branch `wip-unmerged` [pr-unknown]", text)

    def test_register_missing_only_appends(self) -> None:
        reg = self.coord / "registry" / "branches.json"
        reg.write_text(json.dumps({"keep": "this", "local_branches": [{"name": "done-merged", "state": "parked", "note": "hand-written"}]}), encoding="utf-8")
        rep = self.collect()
        self.assertEqual(janitor.register_missing(self.coord, rep), 0)
        data = json.loads(reg.read_text(encoding="utf-8"))
        self.assertEqual(data["keep"], "this")
        names = {b["name"]: b for b in data["local_branches"]}
        self.assertEqual(names["done-merged"]["state"], "parked")
        self.assertEqual(names["done-merged"]["note"], "hand-written")
        self.assertEqual(names["wip-unmerged"]["state"], "active")
        self.assertNotIn("main", names)

    def test_registry_with_unescaped_backslashes_is_read(self) -> None:
        (self.coord / "registry" / "branches.json").write_text('{"repo_F_kohbor": {"worktrees": [{"path": "F:\\kohbor", "branch": "main"}]}}', encoding="utf-8")
        rep = self.collect()
        self.assertEqual(self.by_name(rep)["main"]["class"], "BASE")

    def test_red_flag_for_too_many_worktrees(self) -> None:
        for i in range(4):
            self.run_git(self.repo, "worktree", "add", "-q", str(self.dir / f"w{i}"), "-b", f"wt-branch-{i}")
        rep = self.collect()
        self.assertTrue(any("worktrees (limit 3)" in f for f in rep["red_flags"]))

    def test_missing_origin_blocks_a_proposal_but_is_not_an_error(self) -> None:
        self.run_git(self.repo, "remote", "remove", "origin")
        rep = self.collect()
        b = self.by_name(rep)["done-merged"]
        self.assertEqual(b["class"], "REPORT")
        self.assertFalse(b["auto_eligible"])
        self.assertTrue(any("cannot show that the work is pushed" in r for r in b["reasons"]))

    def test_unparsable_age_is_never_auto_eligible(self) -> None:
        rep = janitor.collect(self.repo, self.coord, "main", 7, dt.datetime.now(dt.timezone.utc) - dt.timedelta(days=400))
        # a "now" far in the past makes every age negative: unknown or future ages must not be eligible
        self.assertTrue(all(b["age_days"] < 0 for b in rep["branches"]))
        self.assertFalse(any(b.get("auto_eligible") for b in rep["branches"]))

    def test_registry_lock_blocks_a_concurrent_writer_and_keeps_a_backup(self) -> None:
        reg = self.coord / "registry" / "branches.json"
        reg.write_text(json.dumps({"keep": "this"}), encoding="utf-8")
        lock = reg.with_name(reg.name + ".lock")
        lock.write_text("held", encoding="utf-8")
        rep = self.collect()
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            self.assertEqual(janitor.register_missing(self.coord, rep), 1)
        self.assertIn("another session is writing", err.getvalue())
        self.assertEqual(json.loads(reg.read_text(encoding="utf-8")), {"keep": "this"})
        lock.unlink()
        self.assertEqual(janitor.register_missing(self.coord, rep), 0)
        self.assertFalse(lock.exists())
        self.assertEqual(json.loads(reg.with_name(reg.name + ".bak").read_text(encoding="utf-8")), {"keep": "this"})

    def test_out_inside_the_repository_is_refused(self) -> None:
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = janitor.main(["--repo", str(self.repo), "--coord", str(self.coord), "--out", str(self.repo / "report.md")])
        self.assertEqual(code, 1)
        self.assertFalse((self.repo / "report.md").exists())


class JanitorSourceGuardTests(unittest.TestCase):
    """Static guard: runs in every gate mode, including --quick, because it needs no git."""

    def test_the_tool_contains_no_delete_command(self) -> None:
        import ast

        source = (Path(__file__).resolve().parents[1] / "janitor.py").read_text(encoding="utf-8")
        tree = ast.parse(source)
        forbidden = {"-d", "-D", "remove", "prune", "reset", "push", "clean", "checkout", "gc", "rm", "update-ref", "worktree-remove", "stash-drop", "--force"}
        git_calls = 0
        gh_calls = 0
        for node in ast.walk(tree):
            if isinstance(node, ast.Call):
                name = getattr(node.func, "id", getattr(node.func, "attr", ""))
                strings = {c.value for c in ast.walk(node) if isinstance(c, ast.Constant) and isinstance(c.value, str)}
                if name == "git":
                    git_calls += 1
                    self.assertFalse(forbidden & strings, ast.dump(node))
                    # the only worktree/stash/branch sub-commands allowed are the read-only ones
                    if "worktree" in strings:
                        self.assertEqual(strings & {"list", "add"}, {"list"})
                    if "stash" in strings:
                        self.assertEqual(strings & {"list", "drop", "pop", "apply", "clear"}, {"list"})
                if name in {"rmtree", "remove", "rmdir", "removedirs"}:
                    self.fail("deletion call in janitor.py: " + name)
                if name == "unlink":
                    # only the janitor's own lock file may be unlinked
                    self.assertEqual(ast.unparse(node.func), "lock.unlink")
                if name == "run" and getattr(node.func, "value", None) is not None and getattr(node.func.value, "id", "") == "subprocess":
                    if "gh" in strings:  # the one non-git call: read-only `gh pr list`, nothing that changes a pull request
                        gh_calls += 1
                        self.assertTrue({"pr", "list"} <= strings, ast.dump(node))
                        self.assertFalse({"merge", "close", "edit", "create", "delete", "comment", "review", "ready", "reopen"} & strings, ast.dump(node))
                    else:
                        self.assertIn("--no-optional-locks", ast.unparse(node))
        self.assertEqual(gh_calls, 1)
        self.assertGreater(git_calls, 5)
        self.assertIn("--no-optional-locks", source)


if __name__ == "__main__":
    unittest.main()

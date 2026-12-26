"""Tests for tools/check_workflow.py (ledger work files and procedures). Synthetic fixtures only."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import check_workflow as cw  # noqa: E402

TASK = "T-261227-1a2b"


def work(
    status: str = "planned",
    id_: str = TASK,
    state: str = "next: write the failing test\nopen:\n",
    route: str = "TYPE: code / CONTEXT: x",
    cause: str = "",
) -> str:
    return (
        f'---\nid: {id_}           # equals the file name\ntitle: "P01 #1"\nstatus: {status}   # planned | merged\n'
        "relations:\n  - { type: part_of, target: \"F-261227-0001\" }\n---\n\n"
        f"# name\n\n## ROUTE\n{route}\n\n{cause}## STATE\n{state}"
    )


def procedure(doc_id: str = "PROC-READER", status: str = "draft", approved_by: str = "none") -> str:
    return (
        f"---\ndoc_id: {doc_id}   # permanent\nstatus: {status}   # draft | active\n"
        f"approved_by: {approved_by}   # only a real owner approval\n---\n\n# Procedure\n\n## Steps\n1. x\n"
    )


class Ledger(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(prefix="cw-", ignore_cleanup_errors=True)
        self.addCleanup(temp.cleanup)
        self.coord = Path(temp.name) / "coord"
        (self.coord / "work").mkdir(parents=True)
        (self.coord / "procedures").mkdir()

    def put(self, rel: str, text: str, encoding: str = "utf-8", newline: str = "\n") -> Path:
        path = self.coord / rel
        path.write_text(text, encoding=encoding, newline=newline)
        return path

    def work_problems(self, **changes) -> list[str]:
        self.put(f"work/{TASK}.md", work(**changes))
        return cw.check_work_files(self.coord)

    def assert_one(self, problems: list[str], message: str) -> None:
        self.assertEqual(len(problems), 1, problems)
        self.assertIn(message, problems[0])


class WorkFileTests(Ledger):
    def test_a_correct_file_has_no_problem(self) -> None:
        self.assertEqual(self.work_problems(status="in-progress"), [])

    def test_every_known_status_is_accepted(self) -> None:
        state = "next: x\nopen: waits for P01\n"
        for status in ("planned", "in-progress", "blocked", "in-test", "accepted", "merged", "dropped"):
            with self.subTest(status=status):
                self.assertEqual(self.work_problems(status=status, state=state), [])

    def test_id_must_match_the_file_name(self) -> None:
        self.assert_one(self.work_problems(id_="T-261227-ffff"), "id does not match")

    def test_unknown_status(self) -> None:
        self.assert_one(self.work_problems(status="done"), "unknown status")

    def test_running_work_needs_a_next_step(self) -> None:
        for status in ("in-progress", "in-test"):
            for state in ("done: a\nnext:\nverify: gate passed\n", "done: a\n"):
                with self.subTest(status=status, state=state):
                    self.assert_one(self.work_problems(status=status, state=state), "no next step")

    def test_next_may_be_on_the_following_lines(self) -> None:
        self.assertEqual(self.work_problems(status="in-progress", state="next:\n  - hand off\nopen:\n"), [])

    def test_planned_may_have_an_empty_next(self) -> None:
        self.assertEqual(self.work_problems(status="planned", state="next:\n"), [])

    def test_blocked_needs_a_reason(self) -> None:
        self.assert_one(self.work_problems(status="blocked", state="next:\nopen:\n"), "no reason for blocked")

    def test_dropped_needs_a_reason(self) -> None:
        self.assert_one(self.work_problems(status="dropped", state="next:\nopen:\n"), "no reason for dropped")
        self.assertEqual(self.work_problems(status="dropped", state="next:\nopen: the owner chose P03 instead\n"), [])

    def test_a_defect_in_test_needs_a_confirmed_cause(self) -> None:
        for status in ("in-test", "accepted", "merged"):
            for cause in (
                "",
                "## CAUSE\n",
                "## CAUSE\nCause + evidence:       (confirmed | hypothesis = do not fix yet) or RCA link\n",
                "## CAUSE\nSymptom: x\nCause + evidence: hypothesis: a race\nWhy not caught earlier: y\n",
                "## CAUSE\nSymptom: x\nCause + evidence:\nWhy not caught earlier: y\n",
            ):
                with self.subTest(status=status, cause=cause):
                    problems = self.work_problems(status=status, route="TYPE: defect / CONTEXT: x", cause=cause)
                    self.assert_one(problems, "cause not confirmed")

    def test_a_negated_or_unstated_cause_is_not_confirmed(self) -> None:
        for text in ("hypothesis, not confirmed yet", "unconfirmed", "not classified; a source read only"):
            with self.subTest(text=text):
                cause = f"## CAUSE\nSymptom: x\nCause + evidence: {text}\n"
                self.assert_one(self.work_problems(status="in-test", route="TYPE: defect", cause=cause), "cause not confirmed")

    def test_a_link_to_an_rca_counts_as_a_cause(self) -> None:
        cause = "## CAUSE\nSymptom: x\nCause + evidence: docs/rca/2026-12-27-freeze.md\n"
        self.assertEqual(self.work_problems(status="in-test", route="TYPE: defect", cause=cause), [])

    def test_a_confirmed_cause_or_an_earlier_status_passes(self) -> None:
        cause = "## CAUSE\nSymptom: x\nCause + evidence: confirmed, the first hypothesis was wrong; log line 3\n"
        self.assertEqual(self.work_problems(status="in-test", route="TYPE: defect", cause=cause), [])
        self.assertEqual(self.work_problems(status="in-progress", route="TYPE: defect"), [])

    def test_the_ledger_overview_files_are_skipped(self) -> None:
        self.put("work/DELIVERY.md", "# x\n")
        self.put("work/IMPROVEMENTS.md", "# x\n")
        self.assertEqual(cw.check_work_files(self.coord), [])

    def test_bom_crlf_and_thai_are_read(self) -> None:
        text = work(status="in-progress", state="done: ทำแล้ว\nnext: ส่งให้ผู้ทดสอบ\n")
        path = self.put(f"work/{TASK}.md", text, encoding="utf-8-sig", newline="\r\n")
        self.assertTrue(path.read_bytes().startswith(b"\xef\xbb\xbf"))
        self.assertIn(b"\r\n", path.read_bytes())
        self.assertEqual(cw.check_work_files(self.coord), [])
        front, sections = cw.read_doc(path)
        self.assertEqual((front["id"], front["status"], front["title"]), (TASK, "in-progress", "P01 #1"))
        self.assertIn("ส่งให้ผู้ทดสอบ", sections["STATE"])

    def test_a_file_that_is_not_utf8_is_reported_not_raised(self) -> None:
        (self.coord / "work" / f"{TASK}.md").write_bytes(b"\xff\xfe\x00bad")
        self.assert_one(cw.check_work_files(self.coord), "cannot read")


class ProcedureTests(Ledger):
    def test_draft_and_approved_active_pass(self) -> None:
        self.put("procedures/reader.md", procedure())
        self.put("procedures/manager.md", procedure("PROC-MANAGER", "active", "owner, records/x.md"))
        self.assertEqual(cw.check_procedures(self.coord), [])

    def test_active_without_approval(self) -> None:
        for approved_by in ("none", ""):
            with self.subTest(approved_by=approved_by):
                self.put("procedures/reader.md", procedure(status="active", approved_by=approved_by))
                self.assert_one(cw.check_procedures(self.coord), "active without approval")

    def test_duplicate_doc_id(self) -> None:
        self.put("procedures/reader.md", procedure())
        self.put("procedures/manager.md", procedure())
        self.assert_one(cw.check_procedures(self.coord), "duplicate doc_id")


class CliTests(Ledger):
    def run_main(self, *argv: str) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = cw.main(["--coord", str(self.coord), *argv])
        return code, out.getvalue()

    def test_enforce_fails_only_with_a_problem(self) -> None:
        self.assertEqual(self.run_main("--enforce")[0], 0)
        self.put(f"work/{TASK}.md", work(status="done"))
        code, out = self.run_main()
        self.assertEqual(code, 0)
        self.assertIn("unknown status", out)
        self.assertIn("1 problem(s)", out)
        self.assertEqual(self.run_main("--enforce")[0], 1)

    def test_a_missing_ledger_is_not_run(self) -> None:
        self.coord = self.coord / "nowhere"
        code, out = self.run_main("--enforce")
        self.assertEqual(code, 0)
        self.assertIn("NOT_RUN", out)


if __name__ == "__main__":
    unittest.main()

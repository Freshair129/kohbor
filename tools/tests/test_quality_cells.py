"""Tests for the QUALITY-008 cell evidence checker. All receipts here are SYNTHETIC FIXTURES generated in a
temporary directory; they are not evidence for any real cell and prove the checker only."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import quality_cells as qc  # noqa: E402

REV = "a" * 40
SHA = "b" * 64


_N = [0]


def receipt(cls="live", status="PASS", rev=REV, sha=SHA, rid=None):
    _N[0] += 1
    rid = rid or f"fixture-{_N[0]}"
    return {"schema_version": "1.0.0", "receipt_id": rid, "evidence_class": cls, "status": status,
            "source_revision": rev, "artifact_sha256": sha, "requirement_ids": ["QUALITY-008"]}


class Base(unittest.TestCase):
    def setUp(self):
        self._t = tempfile.TemporaryDirectory()
        self.root = Path(self._t.name)
        self.addCleanup(self._t.cleanup)

    def build(self, cells: dict[str, list[dict | str]]) -> Path:
        """cells: id -> list of receipt dicts (written) or raw strings (path of a missing file)."""
        out = []
        n = 0
        for cid, items in cells.items():
            paths = []
            for it in items:
                n += 1
                p = f"r{n}.receipt.json"
                if isinstance(it, dict):
                    (self.root / p).write_text(json.dumps(it), encoding="utf-8")
                else:
                    p = it
                paths.append(p)
            out.append({"id": cid, "receipts": paths})
        m = self.root / "matrix.json"
        m.write_text(json.dumps({"schema": qc.MATRIX_SCHEMA, "cells": out}), encoding="utf-8")
        return m


class Evaluate(Base):
    def test_counts_each_class_separately_and_never_converts(self):
        m = self.build({"c1": [receipt("synthetic"), receipt("source"), receipt("native"), receipt("live")]})
        rep = qc.evaluate(m, self.root)
        c = rep["cells"][0]
        for cls in ("synthetic", "source", "native", "live"):
            self.assertEqual(c["classes"][cls]["pass"], 1, cls)
        self.assertEqual(c["gate"], "UNSATISFIED")  # 1 live < 10

    def test_synthetic_receipts_never_count_as_live(self):
        m = self.build({"c1": [receipt("synthetic", rid=str(i)) for i in range(12)] + [receipt("native")]})
        c = qc.evaluate(m, self.root)["cells"][0]
        self.assertEqual(c["classes"]["live"]["pass"], 0)
        self.assertEqual(c["gate"], "UNSATISFIED")

    def test_ten_live_and_native_pass_satisfies(self):
        m = self.build({"c1": [receipt("live") for _ in range(10)] + [receipt("native")]})
        rep = qc.evaluate(m, self.root)
        self.assertEqual(rep["cells"][0]["gate"], "SATISFIED")
        self.assertTrue(rep["satisfied"])

    def test_nine_live_is_not_enough(self):
        m = self.build({"c1": [receipt("live") for _ in range(9)] + [receipt("native")]})
        self.assertEqual(qc.evaluate(m, self.root)["cells"][0]["gate"], "UNSATISFIED")

    def test_ten_live_without_native_unsatisfied(self):
        m = self.build({"c1": [receipt("live") for _ in range(10)]})
        self.assertEqual(qc.evaluate(m, self.root)["cells"][0]["gate"], "UNSATISFIED")

    def test_skip_not_run_indeterminate_fail_never_pass(self):
        rs = [receipt("live", s) for _ in range(3) for s in ("SKIP", "NOT_RUN", "INDETERMINATE", "FAIL")]
        m = self.build({"c1": rs + [receipt("native")]})
        c = qc.evaluate(m, self.root)["cells"][0]
        self.assertEqual(c["classes"]["live"]["pass"], 0)
        self.assertEqual(c["classes"]["live"]["skip"], 3)
        self.assertEqual(c["classes"]["live"]["not_run"], 3)
        self.assertEqual(c["classes"]["live"]["indeterminate"], 3)
        self.assertEqual(c["classes"]["live"]["fail"], 3)
        self.assertEqual(c["gate"], "UNSATISFIED")

    def test_empty_cell_is_unsatisfied_not_error(self):
        rep = qc.evaluate(self.build({"c1": []}), self.root)
        self.assertEqual(rep["cells"][0]["gate"], "UNSATISFIED")
        self.assertEqual(rep["binding_errors"], [])

    def test_missing_binding_is_error_and_not_counted(self):
        bad = [receipt("live", rev=None), receipt("live", sha=None), receipt("live", rev="xyz"),
               receipt("live", sha="12")]
        m = self.build({"c1": bad + [receipt("live")]})
        rep = qc.evaluate(m, self.root)
        self.assertEqual(len(rep["binding_errors"]), 4)
        self.assertEqual(rep["cells"][0]["classes"]["live"]["pass"], 1)
        self.assertFalse(rep["satisfied"])

    def test_unbound_non_pass_receipt_also_reported(self):
        m = self.build({"c1": [receipt("live", "SKIP", rev=None, sha=None)]})
        rep = qc.evaluate(m, self.root)
        self.assertEqual(len(rep["binding_errors"]), 1)

    def test_missing_file_unparseable_and_unknown_class_or_status_are_errors(self):
        (self.root / "junk.json").write_text("{nope", encoding="utf-8")
        m = self.build({"c1": ["absent.json", "junk.json", receipt("acoustic-ish"), receipt("live", "MAYBE")]})
        rep = qc.evaluate(m, self.root)
        self.assertEqual(len(rep["binding_errors"]), 4)

    def test_duplicate_receipt_is_counted_once(self):
        r = receipt("live")
        (self.root / "same.receipt.json").write_text(json.dumps(r), encoding="utf-8")
        m = self.root / "matrix.json"
        m.write_text(json.dumps({"schema": qc.MATRIX_SCHEMA, "cells": [
            {"id": "c1", "receipts": ["same.receipt.json"] * 10}]}), encoding="utf-8")
        c = qc.evaluate(m, self.root)["cells"][0]
        self.assertEqual(c["classes"]["live"]["pass"], 1)

    def test_same_artifact_hash_reuse_is_counted_per_receipt_id(self):
        m = self.build({"c1": [receipt("live", rid="x"), receipt("live", rid="x")]})
        c = qc.evaluate(m, self.root)["cells"][0]
        self.assertEqual(c["classes"]["live"]["pass"], 1)  # same receipt_id is one session

    def test_bad_matrix_raises(self):
        m = self.root / "matrix.json"
        m.write_text(json.dumps({"schema": "other", "cells": []}), encoding="utf-8")
        with self.assertRaises(qc.MatrixError):
            qc.evaluate(m, self.root)
        m.write_text(json.dumps({"schema": qc.MATRIX_SCHEMA, "cells": [{"id": "a", "receipts": []},
                                                                      {"id": "a", "receipts": []}]}), encoding="utf-8")
        with self.assertRaises(qc.MatrixError):
            qc.evaluate(m, self.root)


class Cli(Base):
    def run_cli(self, m):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = qc.main(["--matrix", str(m), "--root", str(self.root)])
        return code, out.getvalue()

    def test_exit_codes(self):
        code, text = self.run_cli(self.build({"c1": [receipt("live") for _ in range(10)] + [receipt("native")]}))
        self.assertEqual(code, 0)
        code, text = self.run_cli(self.build({"c1": [receipt("synthetic")]}))
        self.assertEqual(code, 2)
        self.assertIn("UNSATISFIED", text)
        self.assertNotIn("SATISFIED\n", text.replace("UNSATISFIED", ""))
        code, _ = self.run_cli(self.build({"c1": [receipt("live", rev=None)]}))
        self.assertEqual(code, 1)

    def test_output_labels_assumption_receipt_equals_session(self):
        _, text = self.run_cli(self.build({"c1": [receipt("live")]}))
        self.assertIn("OPEN QUESTION", text)


if __name__ == "__main__":
    unittest.main()

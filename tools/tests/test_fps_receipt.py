"""Synthetic tests for the S7-6 FPS receipt validator (QUALITY-003). They prove the validator only."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import fps_receipt as fr  # noqa: E402


def frame_csv(path: Path, ms: float, seconds: float = 61.0, extra_rows: list[str] | None = None) -> None:
    rows = ["Application,TimeInSeconds,MsBetweenPresents,Dropped"]
    t = 0.0
    while t <= seconds:
        rows.append(f"dota2.exe,{t:.4f},{ms},0")
        t += ms / 1000.0
    rows.extend(extra_rows or [])
    path.write_text("\n".join(rows) + "\n", encoding="utf-8")


def manifest(pairs: list[dict], **extra) -> dict:
    return {"schema": fr.MANIFEST_SCHEMA, "frame_time_source": "synthetic fixture", "application": "dota2.exe",
            "device": "synthetic", "game_segment": "synthetic", "settings": "synthetic", "recording_active": False,
            "operator_confirmed_matched_conditions": True, "pairs": pairs, **extra}


class FpsReceiptTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def write_pairs(self, overlay_ms: list[float], baseline_ms: float = 10.0, seconds: float = 61.0) -> list[dict]:
        pairs = []
        for index, ms in enumerate(overlay_ms, start=1):
            frame_csv(self.dir / f"off-{index}.csv", baseline_ms, seconds)
            frame_csv(self.dir / f"on-{index}.csv", ms, seconds)
            pairs.append({"pair_id": f"p{index}", "phase": "laning", "baseline_csv": f"off-{index}.csv", "overlay_csv": f"on-{index}.csv"})
        return pairs

    def run_manifest(self, data: dict) -> dict:
        path = self.dir / "run.json"
        path.write_text(json.dumps(data), encoding="utf-8")
        return fr.run(path)

    def test_missing_input_reports_not_run_never_pass(self) -> None:
        self.assertEqual(fr.run(None)["status"], "NOT_RUN")
        self.assertEqual(fr.run(self.dir / "absent.json")["status"], "NOT_RUN")
        report = self.run_manifest(manifest([{"pair_id": "p1", "baseline_csv": "nope.csv", "overlay_csv": "nope2.csv"}]))
        self.assertEqual(report["status"], "NOT_RUN")
        self.assertFalse(report["criteria_met"])
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(fr.main([str(self.dir / "absent.json")]), 1)

    def test_loss_formula_matches_the_nfr(self) -> None:
        self.assertAlmostEqual(fr.fps_loss_percent(100.0, 97.0), 3.0)
        self.assertEqual(fr.fps_loss_percent(100.0, 105.0), 0.0)

    def test_three_passing_pairs_meet_criteria_but_status_is_not_pass(self) -> None:
        report = self.run_manifest(manifest(self.write_pairs([10.2, 10.1, 10.3])))
        self.assertEqual(report["status"], "INDETERMINATE")
        self.assertTrue(report["criteria_met"], report["problems"])
        self.assertTrue(all(pair["pair_ok"] for pair in report["pairs"]))
        self.assertNotIn('"PASS"', json.dumps(report), "no field ever carries the value PASS")

    def test_one_failing_pair_fails_even_when_the_pooled_mean_passes(self) -> None:
        # 10.0 ms vs 10.5 ms is a 4.76 % loss; the other two pairs are lossless, so the pooled mean is ~1.6 %.
        report = self.run_manifest(manifest(self.write_pairs([10.0, 10.0, 10.5])))
        self.assertEqual(report["status"], "FAIL")
        self.assertEqual(report["failed_pairs"], ["p3"])
        self.assertLess(report["pooled_mean_loss_percent_informational"], 3.0)
        self.assertFalse(report["criteria_met"])

    def test_short_runs_too_few_pairs_and_unrecorded_conditions_are_indeterminate(self) -> None:
        report = self.run_manifest(manifest(self.write_pairs([10.0, 10.0], seconds=30.0), frame_time_source=None,
                                            recording_active=None, operator_confirmed_matched_conditions=False))
        self.assertEqual(report["status"], "INDETERMINATE")
        self.assertFalse(report["criteria_met"])
        text = "\n".join(report["problems"])
        for expected in ("< 60 s", "at least 3 are required", "frame_time_source is not recorded",
                         "has not confirmed", "recording_active is unknown"):
            self.assertIn(expected, text)

    def test_csv_exclusions_are_counted_by_reason(self) -> None:
        path = self.dir / "mixed.csv"
        frame_csv(path, 10.0, seconds=1.0, extra_rows=["other.exe,2.0,5.0,0", "dota2.exe,2.1,abc,0",
                                                          "dota2.exe,2.2,-1,0", "dota2.exe,2.3,10,1"])
        run = fr.read_frame_times(path, "dota2.exe")
        self.assertEqual(run["excluded"], {"other_application": 1, "unparseable": 1, "invalid_frame_time": 1, "dropped_present": 1})
        self.assertAlmostEqual(run["fps"], 100.0)

    def test_missing_required_column_is_rejected(self) -> None:
        path = self.dir / "bad.csv"
        path.write_text("Application,FrameTime\ndota2.exe,10\n", encoding="utf-8")
        with self.assertRaises(fr.InputError):
            fr.read_frame_times(path)


if __name__ == "__main__":
    unittest.main()

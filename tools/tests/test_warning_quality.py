"""Synthetic tests for the S6-5 warning-quality scorer (QUALITY-005). Source class only."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import warning_quality as wq  # noqa: E402


def log_line(event: str, clock: float | None, module: str = "capture_host") -> str:
    return json.dumps({
        "ts": "2026-11-30T10:00:00.000Z", "level": "info", "module": module, "event": event,
        "msg": "risk event emitted", "v": "0.4.0", "commit": "abc1234",
        "fields": {"meter": 3, "game_clock_s": clock, "gsi_age_ms": 40, "visible": 2, "baseline": 4},
    })


def labels(threats: list[dict], window: tuple[float, float] = (0.0, 1800.0), **extra) -> dict:
    return {"schema": wq.LABEL_SCHEMA, "session_id": "s1", "labelled_before_tuning": True,
            "annotators": ["a1"], "scored_window_s": list(window), "threats": threats, **extra}


class WarningQualityTests(unittest.TestCase):
    def test_reads_only_risk_event_lines_of_the_626cbc8e_format(self) -> None:
        lines = [
            log_line("risk_alert", 100.0),
            log_line("risk_sources", 100.0),
            log_line("risk_alert", 101.0, module="audio"),
            "not json",
            log_line("enemy_missing", None),
        ]
        found = wq.read_log_warnings(lines)
        self.assertEqual([w["event"] for w in found], ["risk_alert", "enemy_missing"])
        self.assertEqual(found[0]["t_s"], 100.0)
        self.assertIsNone(found[1]["t_s"], "a missing clock stays unknown, never 0")

    def test_window_is_inclusive_at_8_s_and_excludes_beyond(self) -> None:
        threats = [{"id": "t1", "t_s": 200.0, "actionable": True}, {"id": "t2", "t_s": 600.0, "actionable": True}]
        result = wq.score_session([log_line("risk_alert", 208.0), log_line("risk_alert", 591.9)], labels(threats))
        self.assertEqual(result["true_positives"], 1)
        self.assertEqual(result["false_alarms"], 1)
        self.assertEqual(result["missed_threats"], 1)
        self.assertEqual(result["precision"], 0.5)
        self.assertEqual(result["recall"], 0.5)

    def test_matching_is_one_to_one_nearest_first(self) -> None:
        threats = [{"id": "t1", "t_s": 100.0, "actionable": True}]
        result = wq.score_session([log_line("risk_alert", 97.0), log_line("risk_alert", 101.0)], labels(threats))
        self.assertEqual(result["true_positives"], 1)
        self.assertEqual(result["false_alarms"], 1, "a second warning on the same threat is a false alarm")
        self.assertEqual(result["matches"][0]["warning_t_s"], 101.0)

    def test_false_alarms_per_30_min_and_non_actionable_labels(self) -> None:
        threats = [{"id": "t1", "t_s": 100.0, "actionable": False}]
        result = wq.score_session([log_line("risk_alert", 100.0), log_line("risk_alert", 900.0)], labels(threats, (0.0, 3600.0)))
        self.assertEqual(result["false_alarms"], 2)
        self.assertEqual(result["false_alarms_per_30_min"], 1.0)
        self.assertIsNone(result["recall"], "no actionable threat: recall is unknown, not 0 or 1")
        checks = wq.threshold_checks(result)
        self.assertTrue(checks["false_alarms_per_30_min_le_1"])
        self.assertIsNone(checks["recall_ge_0_90"])

    def test_unattributed_warning_counts_as_false_alarm(self) -> None:
        result = wq.score_session([log_line("risk_alert", None)], labels([]))
        self.assertEqual(result["unattributed_warnings"], 1)
        self.assertEqual(result["false_alarms"], 1)
        self.assertEqual(result["precision"], 0.0)

    def test_only_selected_events_are_warnings(self) -> None:
        threats = [{"id": "t1", "t_s": 50.0, "actionable": True}]
        lines = [log_line("enemy_missing", 50.0)]
        self.assertEqual(wq.score_session(lines, labels(threats))["true_positives"], 0)
        self.assertEqual(wq.score_session(lines, labels(threats), warning_events=("enemy_missing",))["true_positives"], 1)

    def test_false_safe_is_null_without_a_safe_event_and_counted_with_one(self) -> None:
        threats = [{"id": "t1", "t_s": 50.0, "actionable": True}]
        lines = [log_line("risk_revision", 55.0)]
        none = wq.score_session(lines, labels(threats))
        self.assertIsNone(none["false_safe"])
        self.assertIsNotNone(none["false_safe_reason"])
        self.assertEqual(wq.score_session(lines, labels(threats), safe_events=("risk_revision",))["false_safe"], 1)

    def test_malformed_label_file_is_rejected(self) -> None:
        with self.assertRaises(wq.InputError):
            wq.read_labels({"schema": "other"})
        with self.assertRaises(wq.InputError):
            wq.read_labels(labels([{"id": "t1", "t_s": 1.0, "actionable": True}], (10.0, 5.0)))

    def test_missing_inputs_report_not_run_and_never_pass(self) -> None:
        self.assertEqual(wq.run([])["status"], "NOT_RUN")
        self.assertEqual(wq.run([(Path("missing.log"), Path("missing.json"))])["status"], "NOT_RUN")
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "app.log"
            label = Path(tmp) / "labels.json"
            log.write_text(log_line("risk_alert", 10.0) + "\n", encoding="utf-8")
            label.write_text(json.dumps(labels([{"id": "t1", "t_s": 12.0, "actionable": True}])), encoding="utf-8")
            report = wq.run([(log, label)])
            self.assertEqual(report["status"], "INDETERMINATE")
            self.assertEqual(report["sessions"][0]["recall"], 1.0)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = wq.main(["--session", str(log), str(label)])
            self.assertEqual(code, 0)
            self.assertNotIn('"PASS"', out.getvalue())


if __name__ == "__main__":
    unittest.main()

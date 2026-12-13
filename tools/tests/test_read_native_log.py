"""Synthetic tests for the read-only native log report tool."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import read_native_log as reader  # noqa: E402


def row(event: str, module: str = "mixer", fields: dict | None = None, ts: str = "2026-12-13T10:00:00Z",
        msg: str = "synthetic message") -> dict:
    return {"ts": ts, "level": "INFO", "module": module, "event": event, "msg": msg,
            "fields": fields or {}, "v": "synthetic-build", "commit": "synthetic-commit"}


def start(request_id, **extra) -> dict:
    return row("apply_start", fields={"request_id": request_id, "slot": "synthetic-slot",
                                      "target": "synthetic-target", **extra})


def done(request_id, **extra) -> dict:
    fields = {"request_id": request_id, "slot": "synthetic-slot", "target": "synthetic-target",
              "outcome": "ok", "reason": "none", "elapsed_ms": 24, "sessions": 1}
    fields.update(extra)
    return row("apply_done", fields=fields)


def rendered(rows: list[dict]) -> tuple[str, dict, dict, dict, dict]:
    for number, item in enumerate(rows, 1):
        item["_line"] = number
    out: list[str] = []
    apply = reader.apply_section(rows, out)
    ui = reader.ui_section(rows, out)
    probe = reader.probe_section(rows, out)
    mixer = reader.mixer_section(rows, out)
    return "\n".join(out), apply, ui, probe, mixer


class ApplySectionTests(unittest.TestCase):
    def test_paired_start_done_reports_elapsed_and_pair(self) -> None:
        report, apply, *_ = rendered([start("alpha"), done("alpha")])
        self.assertIn("| alpha | synthetic-slot | synthetic-target | ok | none | 24 | 1 |", report)
        self.assertIn("paired: 1", report)
        self.assertIn("elapsed_ms (host call to Core Audio only): min 24", report)
        self.assertTrue(apply["pairs"][0]["paired"])

    def test_failed_apply_is_counted(self) -> None:
        report, *_ = rendered([start("alpha"), done("alpha"), start("beta"),
                               done("beta", outcome="failed", reason="device_changed")])
        self.assertIn("Applies: 2; paired: 2; failed: 1.", report)
        self.assertIn("device_changed", report)

    def test_successful_applies_report_zero_failures(self) -> None:
        report, *_ = rendered([start("alpha"), done("alpha")])
        self.assertIn("Applies: 1; paired: 1; failed: 0.", report)

    def test_elapsed_statistics_are_exact(self) -> None:
        rows = []
        for request_id, elapsed in zip(("a", "b", "c", "d", "e"), (10, 20, 30, 40, 150)):
            rows.extend((start(request_id), done(request_id, elapsed_ms=elapsed)))
        report, *_ = rendered(rows)
        self.assertIn("elapsed_ms (host call to Core Audio only): min 10, median 30, p95 150, max 150; above 100 ms: 1", report)

    def test_missing_done_field_names_elapsed_ms(self) -> None:
        fields = {"request_id": "alpha", "slot": "synthetic-slot", "target": "synthetic-target",
                  "outcome": "ok", "reason": "none", "sessions": 1}
        _, apply, *_ = rendered([row("apply_done", fields=fields)])
        self.assertTrue(any("apply_done: missing fields: ['elapsed_ms']" in problem
                            for problem in apply["problems"]))

    def test_apply_events_under_other_module_are_ignored(self) -> None:
        foreign = [row("apply_start", "other", {"request_id": "foreign", "slot": "x", "target": "y"}),
                   row("apply_done", "other", {"request_id": "foreign", "slot": "x", "target": "y"})]
        report, apply, ui, *_ = rendered(foreign + [row("frontend", "other", {"ui_event": "dialog.escape"})])
        self.assertEqual(apply["pairs"], [])
        self.assertIn("No apply_start or apply_done lines found.", report)
        self.assertEqual(ui["counts"], {})

    def test_unpaired_start_and_done_are_findings(self) -> None:
        _, start_result, *_ = rendered([start("lonely-start")])
        _, done_result, *_ = rendered([done("lonely-done")])
        self.assertTrue(any("apply_start without apply_done" in p for p in start_result["problems"]))
        self.assertTrue(any("apply_done without apply_start" in p for p in done_result["problems"]))

    def test_duplicate_request_id_is_reported(self) -> None:
        _, apply, *_ = rendered([start("same"), start("same")])
        self.assertTrue(any("duplicate request_id same" in p for p in apply["problems"]))

    def test_extra_and_missing_fields_are_reported(self) -> None:
        _, extra, *_ = rendered([start("alpha", extra_field="example.exe")])
        _, missing, *_ = rendered([row("apply_start", fields={"request_id": "alpha"})])
        self.assertTrue(any("extra_field" in p for p in extra["problems"]))
        self.assertTrue(any("missing fields" in p for p in missing["problems"]))

    def test_overlapping_requests_pair_without_findings(self) -> None:
        _, apply, *_ = rendered([start("one"), start("two"), done("two"), done("one")])
        self.assertEqual([p["paired"] for p in apply["pairs"]], [True, True])
        self.assertEqual(apply["problems"], [])

    def test_mixed_request_ids_sort_numbers_then_strings(self) -> None:
        _, apply, *_ = rendered([start(None), start("zeta"), start(12), start("alpha"), start(3)])
        self.assertEqual([p["request_id"] for p in apply["pairs"]], [3, 12, "alpha", "zeta"])

    def test_invalid_request_ids_are_findings_and_never_pair(self) -> None:
        bad_ids = [None, True, 1.5, [], {}]
        rows = [start(value) for value in bad_ids] + [done(value) for value in bad_ids]
        _, apply, *_ = rendered(rows)
        self.assertEqual(len(apply["pairs"]), 0)
        self.assertEqual(sum("request_id is missing or not a whole number or text" in p
                             for p in apply["problems"]), 10)

    def test_boolean_request_id_does_not_collide_with_integer_one(self) -> None:
        _, apply, *_ = rendered([start(True), start(1), done(1)])
        self.assertEqual([(p["request_id"], p["paired"]) for p in apply["pairs"]], [(1, True)])
        self.assertTrue(any("request_id is missing or not a whole number or text" in p
                            for p in apply["problems"]))

    def test_no_apply_lines_has_explicit_report(self) -> None:
        report, *_ = rendered([])
        self.assertIn("No apply_start or apply_done lines found.", report)


class OtherSectionsTests(unittest.TestCase):
    def test_redaction_in_message_field_value_and_field_key_reports_line(self) -> None:
        clean = row("frontend", "ui", {"ui_event": "dialog.escape"})
        cases = [row("frontend", "ui", {"ui_event": "dialog.escape"}, msg="[redacted] message"),
                 row("frontend", "ui", {"ui_event": "dialog.escape", "detail": "[redacted]"}),
                 row("frontend", "ui", {"ui_event": "dialog.escape", "[redacted] key": "value"})]
        for item in cases:
            with self.subTest(msg=item["msg"], fields=item["fields"]):
                _, _, ui, *_ = rendered([clean.copy(), item])
                self.assertTrue(any("lines [2]" in problem for problem in ui["problems"]))

    def test_clean_ui_line_has_no_redaction_finding(self) -> None:
        _, _, ui, *_ = rendered([row("frontend", "ui", {"ui_event": "dialog.escape"}, msg="dialog.escape")])
        self.assertFalse(any("redacted" in problem for problem in ui["problems"]))

    def test_ui_redaction_known_unknown_and_absent_events(self) -> None:
        lines = [row("frontend", "ui", {"ui_event": "[redacted]"}, msg="[redacted]"),
                 row("frontend", "ui", {"ui_event": "invented.event"}, msg="invented.event"),
                 row("frontend", "ui", {"ui_event": "dialog.escape"}, msg="dialog.escape")]
        report, _, ui, *_ = rendered(lines)
        self.assertTrue(any("redacted" in p for p in ui["problems"]))
        self.assertIn("(not seen)", report)
        self.assertIn("| dialog.escape | G1-07 | 1 |", report)
        self.assertIn("Other ui events seen: ['[redacted]', 'invented.event']", report)
        for name, steps in reader.UI_EVENTS:
            with self.subTest(ui_event=name):
                expected = "1" if name == "dialog.escape" else "0 (not seen)"
                self.assertIn(f"| {name} | {steps} | {expected} |", report)

    def test_renderer_drop_and_rate_limit_findings(self) -> None:
        rows = [row("frontend", "ui", {"ui_event": "ui.log_dropped", "dropped": 3}),
                row("frontend_rate_limited", "logging")]
        report, _, ui, *_ = rendered(rows)
        self.assertIn("3 renderer lines were dropped", "\n".join(ui["problems"]))
        self.assertTrue(any("rate limit" in p for p in ui["problems"]))
        self.assertIn("Host renderer rate-limit warnings: 1", report)

    def test_non_text_ui_event_is_a_finding_without_crashing(self) -> None:
        rows = [row("frontend", "ui", {"ui_event": ["unknown"]}, msg="safe"),
                row("frontend", "ui", {"ui_event": None}, msg=["unknown"])]
        _, _, ui, *_ = rendered(rows)
        self.assertEqual(sum("ui event name is not text" in p for p in ui["problems"]), 2)

    def test_non_text_mixer_event_is_ignored(self) -> None:
        _, _, _, _, mixer = rendered([row(["odd"], "mixer")])
        self.assertEqual(mixer["counts"], {})

    def test_unusable_dropped_counts_add_findings_and_count_as_zero(self) -> None:
        rows = [row("frontend", "ui", {"ui_event": "ui.log_dropped", "dropped": value})
                for value in ("3", [3], True, 1.5, None)]
        report, _, ui, *_ = rendered(rows)
        self.assertEqual(sum("ui.log_dropped has no usable dropped count" in p
                             for p in ui["problems"]), 5)
        self.assertIn("lines the renderer dropped to stay under its cap: 0", report)

    def test_monitor_lines_and_absence_message(self) -> None:
        rows = [row("monitor_snapshot", "windowstyle", {"display_count": 2}),
                row("monitor_snapshot_failed", "windowstyle", {"reason": "synthetic"})]
        report, _, _, probe, _ = rendered(rows)
        self.assertEqual(probe["monitor_lines"], 2)
        self.assertIn("monitor_snapshot", report)
        self.assertIn("monitor_snapshot_failed", report)
        absent, _, _, absent_probe, _ = rendered([])
        self.assertEqual(absent_probe["monitor_lines"], 0)
        self.assertIn("No windowstyle monitor lines found", absent)


class CliTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory(prefix="native-log-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.cwd = self.root / "cwd"
        self.cwd.mkdir()
        self.appdata = self.root / "appdata"
        self.appdata.mkdir()
        self.env = os.environ.copy()
        self.env["APPDATA"] = str(self.appdata)
        self.script = Path(reader.__file__).resolve()

    def write_log(self, path: Path, lines: list[str] | list[dict]) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        content = "".join((json.dumps(item) if isinstance(item, dict) else item) + "\n" for item in lines)
        path.write_text(content, encoding="utf-8")

    def run_cli(self, *args: str) -> subprocess.CompletedProcess:
        return subprocess.run([sys.executable, str(self.script), *args], capture_output=True, text=True,
                              env=self.env, check=False, cwd=self.cwd)

    def test_unreadable_and_non_object_lines_are_counted(self) -> None:
        path = self.root / "synthetic.log"
        self.write_log(path, ["not json", json.dumps(["not", "an", "object"]), row("other", "synthetic")])
        result = self.run_cli("--file", str(path))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Lines read: 1; unreadable lines: 2", result.stdout)

    def test_since_boundary_and_missing_timestamp_behavior(self) -> None:
        path = self.root / "synthetic.log"
        boundary = "2026-12-13T00:00:00Z"
        without_ts = row("no-ts", "synthetic")
        without_ts.pop("ts")
        self.write_log(path, [row("earlier", "synthetic", ts="2026-12-12T23:59:59Z"),
                              row("boundary", "synthetic", ts=boundary), without_ts])
        result = self.run_cli("--file", str(path), "--since", boundary)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Lines read: 1; unreadable lines: 0; lines without a usable timestamp skipped by --since: 1", result.stdout)
        result = self.run_cli("--file", str(path))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Lines read: 3; unreadable lines: 0", result.stdout)

    def test_since_compares_fractional_and_offset_instants(self) -> None:
        path = self.root / "synthetic.log"
        self.write_log(path, [row("fraction", "synthetic", ts="2026-12-13T09:30:00.123Z"),
                              row("offset", "synthetic", ts="2026-12-13T16:30:00+07:00")])
        result = self.run_cli("--file", str(path), "--since", "2026-12-13T09:30:00Z")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Lines read: 2; unreadable lines: 0", result.stdout)

    def test_invalid_since_exits_before_reading_log(self) -> None:
        result = self.run_cli("--file", str(self.root / "missing.log"), "--since", "not-a-time")
        self.assertEqual(result.returncode, 2)
        self.assertIn("Invalid --since", result.stderr)
        self.assertNotIn("No log file found", result.stderr)

    def test_unusable_timestamps_are_skipped_and_counted(self) -> None:
        path = self.root / "synthetic.log"
        self.write_log(path, [row("number", "synthetic", ts=7), row("list", "synthetic", ts=["bad"]),
                              row("bad-text", "synthetic", ts="not-a-time")])
        result = self.run_cli("--file", str(path), "--since", "2026-12-13T00:00:00Z")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Lines read: 0; unreadable lines: 0; lines without a usable timestamp skipped by --since: 3",
                      result.stdout)

    def test_bom_first_line_is_read(self) -> None:
        path = self.root / "synthetic.log"
        path.write_text("\ufeff" + json.dumps(row("first", "synthetic")) + "\n", encoding="utf-8")
        result = self.run_cli("--file", str(path))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Lines read: 1; unreadable lines: 0", result.stdout)

    def test_missing_output_parent_exits_before_report_or_write(self) -> None:
        path = self.root / "synthetic.log"
        self.write_log(path, [row("safe", "synthetic")])
        for option, output in (("--md", self.root / "missing" / "report.md"),
                               ("--json", self.root / "missing" / "report.json")):
            with self.subTest(option=option):
                result = self.run_cli("--file", str(path), option, str(output))
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, "")
                self.assertIn("parent folder", result.stderr)
                self.assertFalse(output.exists())

    def test_output_cannot_be_the_log_file(self) -> None:
        path = self.root / "synthetic.log"
        self.write_log(path, [row("safe", "synthetic")])
        before = path.read_bytes()
        result = self.run_cli("--file", str(path), "--json", str(path))
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, "")
        self.assertIn("cannot be the log file", result.stderr)
        self.assertEqual(path.read_bytes(), before)

    def test_file_option_reads_given_file(self) -> None:
        path = self.root / "chosen.log"
        self.write_log(path, [row("chosen-event", "synthetic")])
        result = self.run_cli("--file", str(path))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"File: {path}", result.stdout)

    def test_dir_selects_newest_by_mtime_not_filename(self) -> None:
        directory = self.root / "logs"
        older_name = directory / "kohbor-20991231-235959.log"
        newer_name = directory / "kohbor-20000101-000000.log"
        self.write_log(older_name, [row("mtime-newer", "synthetic")])
        self.write_log(newer_name, [row("mtime-older", "synthetic")])
        os.utime(older_name, (200, 200))
        os.utime(newer_name, (100, 100))
        result = self.run_cli("--dir", str(directory))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"File: {older_name}", result.stdout)
        self.assertNotIn(f"File: {newer_name}", result.stdout)

    def test_missing_dir_log_and_default_dir_return_two(self) -> None:
        empty = self.root / "empty"
        empty.mkdir()
        result = self.run_cli("--dir", str(empty))
        self.assertEqual(result.returncode, 2)
        self.assertIn("No log file found", result.stderr)
        result = self.run_cli()
        self.assertEqual(result.returncode, 2)
        self.assertIn("No log file found", result.stderr)

    def test_missing_file_option_returns_two_with_stderr_message(self) -> None:
        result = self.run_cli("--file", str(self.root / "missing.log"))
        self.assertEqual(result.returncode, 2)
        self.assertIn("No log file found", result.stderr)

    def test_outputs_are_only_requested_paths_and_log_is_unchanged(self) -> None:
        logs = self.root / "logs"
        log = logs / "synthetic.log"
        md = self.root / "report.md"
        output_json = self.root / "report.json"
        self.write_log(log, [start("alpha"), done("alpha")])
        before_cwd_files = {p for p in self.cwd.rglob("*") if p.is_file()}
        before_log_files = {p for p in logs.rglob("*") if p.is_file()}
        before_bytes, before_mtime = log.read_bytes(), log.stat().st_mtime_ns
        result = self.run_cli("--file", str(log), "--md", str(md), "--json", str(output_json))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual({p for p in self.cwd.rglob("*") if p.is_file()}, before_cwd_files)
        after_log_files = {p for p in logs.rglob("*") if p.is_file()}
        self.assertEqual(after_log_files, before_log_files)
        self.assertEqual(md.read_text(encoding="utf-8").rstrip("\n"), result.stdout.rstrip("\n"))
        data = json.loads(output_json.read_text(encoding="utf-8"))
        self.assertEqual([p["request_id"] for p in data["apply"]["pairs"]], ["alpha"])
        self.assertEqual((log.read_bytes(), log.stat().st_mtime_ns), (before_bytes, before_mtime))

    def test_report_states_it_does_not_decide_pass_or_fail(self) -> None:
        log = self.root / "synthetic.log"
        self.write_log(log, [row("other", "synthetic")])
        result = self.run_cli("--file", str(log))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("It does not decide pass or fail", result.stdout)


if __name__ == "__main__":
    unittest.main()

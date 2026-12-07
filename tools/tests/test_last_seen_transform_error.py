"""Tests for tools/last_seen_transform_error.py (UI-027 AC-5 tool). Synthetic only."""

from __future__ import annotations

import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).resolve().parent.parent / "last_seen_transform_error.py"
spec = importlib.util.spec_from_file_location("last_seen_transform_error", TOOL)
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


def rows(count, dx=0.0, dy=0.0):
    calibration = tool.load_calibration(tool.DEFAULT_CALIBRATION)
    out = []
    for i in range(count):
        x, y = -5000 + 300 * i, 4000 - 250 * i
        fx, fy = tool.project(calibration, x, y)
        out.append({"gsi_x": x, "gsi_y": y, "icon_x": fx * 300 + dx, "icon_y": fy * 300 + dy, "width": 300, "height": 300})
    return out


class TransformErrorTool(unittest.TestCase):
    def test_self_test_runs_and_is_marked_synthetic(self):
        result = tool.self_test()
        self.assertEqual(result["evidence_class"], "synthetic_self_test")
        self.assertEqual(result["median_px"], 5.0)

    def test_calibration_file_is_the_one_the_host_embeds(self):
        calibration = tool.load_calibration(tool.DEFAULT_CALIBRATION)
        self.assertTrue(calibration["verified"], "the active captured-minimap record passed AC-5")
        self.assertEqual(calibration["map_size"], 1024.0)

    def test_median_and_max(self):
        data = rows(20)
        data[3]["icon_x"] += 12
        summary = tool.summarize(tool.load_calibration(tool.DEFAULT_CALIBRATION), tool.parse_samples(json.dumps(r) for r in data), "x")
        self.assertEqual(summary["median_px"], 0.0)
        self.assertEqual(summary["max_px"], 12.0)
        self.assertTrue(summary["enough_samples"])

    def test_fewer_than_twenty_samples_fail_the_exit_status(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "s.jsonl"
            path.write_text("\n".join(json.dumps(r) for r in rows(5)), encoding="utf-8")
            self.assertEqual(tool.main([str(path)]), 1)
            path.write_text("\n".join(json.dumps(r) for r in rows(20)), encoding="utf-8")
            self.assertEqual(tool.main([str(path)]), 0)
            self.assertEqual(tool.main([str(path), "--gate-median-px", "4"]), 0)
            path.write_text("\n".join(json.dumps(r) for r in rows(20, dx=6)), encoding="utf-8")
            self.assertEqual(tool.main([str(path), "--gate-median-px", "4"]), 1)
            self.assertEqual(tool.main([str(Path(directory) / "missing.jsonl")]), 2)

    def test_malformed_input_is_rejected(self):
        for bad in ("{}", "[1]", "nope", json.dumps({**rows(1)[0], "width": 0}), json.dumps({**rows(1)[0], "icon_x": float("nan")})):
            with self.assertRaises(tool.InputError):
                tool.parse_samples([bad])


if __name__ == "__main__":
    unittest.main()

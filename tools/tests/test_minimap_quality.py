"""Synthetic tests for the S5-2 minimap label format and scorer (QUALITY-004). Source class only."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import minimap_quality as mq  # noqa: E402

AXE = "npc_dota_hero_axe"
LION = "npc_dota_hero_lion"


def marker(x: int, y: int, cls: str | None, episode: str | None = None) -> dict:
    item = {"x_milli": x, "y_milli": y, "class": cls}
    if episode:
        item["episode"] = episode
    return item


def label_file(match_id: str, frames: list[dict], annotators=("a1",)) -> dict:
    return {"schema": mq.LABEL_SCHEMA, "match_id": match_id, "annotators": list(annotators), "frames": frames}


def prediction_file(match_id: str, frames: dict[str, list[dict]]) -> dict:
    return {"schema": mq.PREDICTION_SCHEMA, "match_id": match_id,
            "frames": [{"frame_id": fid, "detections": dets} for fid, dets in frames.items()]}


SPLIT = {"schema": mq.SPLIT_SCHEMA, "train": ["m-train"], "tune": [], "holdout": ["m1"]}


class MinimapQualityTests(unittest.TestCase):
    def test_label_format_rejects_out_of_range_and_unknown_annotators(self) -> None:
        good = label_file("m1", [{"frame_id": "f1", "coverage": "valid", "markers": {"a1": [marker(10, 20, None)]}}])
        mq.validate_labels(good)
        for bad_marker in ({"x_milli": 1001, "y_milli": 0, "class": None}, {"x_milli": 1, "y_milli": 2}):
            with self.assertRaises(mq.InputError):
                mq.validate_labels(label_file("m1", [{"frame_id": "f1", "coverage": "valid", "markers": {"a1": [bad_marker]}}]))
        with self.assertRaises(mq.InputError):
            mq.validate_labels(label_file("m1", [{"frame_id": "f1", "coverage": "valid", "markers": {"zz": []}}]))

    def test_schema_file_is_valid_json_and_names_the_format(self) -> None:
        schema = json.loads((Path(__file__).resolve().parents[1] / "minimap_labels.schema.json").read_text(encoding="utf-8"))
        self.assertEqual(schema["properties"]["schema"]["const"], mq.LABEL_SCHEMA)

    def test_whole_match_split_rejects_leakage_and_is_deterministic(self) -> None:
        with self.assertRaises(mq.InputError):
            mq.assign_splits(["m1"], {"schema": mq.SPLIT_SCHEMA, "train": ["m1"], "holdout": ["m1"]})
        with self.assertRaises(mq.InputError):
            mq.assign_splits(["m1", "m2"], {"schema": mq.SPLIT_SCHEMA, "holdout": ["m1"]})
        first = mq.assign_splits([f"m{i}" for i in range(50)], None)
        self.assertEqual(first, mq.assign_splits([f"m{i}" for i in range(50)], None))
        self.assertTrue(set(first.values()) <= set(mq.SPLITS))

    def test_presence_and_per_class_identity_on_holdout_only(self) -> None:
        holdout = label_file("m1", [
            {"frame_id": "f1", "coverage": "valid", "markers": {"a1": [marker(100, 100, AXE, "e1"), marker(500, 500, LION, "e2")]}},
            {"frame_id": "f2", "coverage": "valid", "markers": {"a1": [marker(300, 300, AXE, "e1")]}},
            {"frame_id": "f3", "coverage": "invalid", "markers": {"a1": [marker(1, 1, AXE, "e3")]}},
        ])
        train = label_file("m-train", [{"frame_id": "f1", "coverage": "valid", "markers": {"a1": [marker(5, 5, AXE, "x")]}}])
        predictions = {
            "m1": prediction_file("m1", {
                "f1": [marker(104, 98, AXE), marker(503, 505, AXE), marker(900, 900, None)],
                "f2": [],
            }),
            "m-train": prediction_file("m-train", {"f1": []}),
        }
        report = mq.score([holdout, train], predictions, radius=10.0, split_file=SPLIT)
        self.assertEqual(report["holdout_matches_scored"], 1)
        self.assertEqual(report["excluded_invalid_coverage_frames"], 1)
        presence = report["presence"]
        self.assertEqual((presence["tp"], presence["fp"], presence["fn"]), (2, 1, 1))
        self.assertAlmostEqual(presence["precision"]["value"], 2 / 3)
        axe = report["identity_per_class"][AXE]
        self.assertEqual(axe["precision"]["n"], 2)  # one right, one wrong-class detection
        self.assertAlmostEqual(axe["precision"]["value"], 0.5)
        self.assertAlmostEqual(axe["recall"]["value"], 0.5)
        self.assertEqual(axe["episodes"], 1)
        lion = report["identity_per_class"][LION]
        self.assertEqual(lion["recall"]["value"], 0.0)
        self.assertIsNone(lion["precision"]["value"], "no Lion detections: precision is unknown, not 0")
        self.assertFalse(report["sufficiency"]["holdout_matches_ge_20"])

    def test_adjudicated_reference_and_annotator_disagreement(self) -> None:
        frame = {"frame_id": "f1", "coverage": "valid", "markers": {
            "a1": [marker(100, 100, AXE)], "a2": [marker(400, 400, AXE)], "adjudicated": [marker(400, 400, AXE)]}}
        report = mq.score([label_file("m1", [frame], ("a1", "a2"))],
                          {"m1": prediction_file("m1", {"f1": [marker(401, 401, AXE)]})}, 10.0, SPLIT | {"train": []})
        self.assertEqual(report["presence"]["tp"], 1)
        self.assertEqual(report["annotator_disagreement"], 1.0)

    def test_wilson_interval_bounds(self) -> None:
        self.assertIsNone(mq.wilson(0, 0))
        low, high = mq.wilson(95, 100)
        self.assertTrue(0.88 < low < 0.95 < high < 0.99)

    def test_missing_inputs_and_radius_report_not_run(self) -> None:
        self.assertEqual(mq.run([], [], 10.0, None)["status"], "NOT_RUN")
        with tempfile.TemporaryDirectory() as tmp:
            labels = Path(tmp) / "m1.labels.json"
            labels.write_text(json.dumps(label_file("m1", [])), encoding="utf-8")
            self.assertEqual(mq.run([labels], [], None, None)["status"], "NOT_RUN")
            split = Path(tmp) / "split.json"
            split.write_text(json.dumps(SPLIT | {"train": []}), encoding="utf-8")
            self.assertEqual(mq.run([labels], [], 10.0, split)["status"], "NOT_RUN", "holdout without predictions")
            predictions = Path(tmp) / "m1.pred.json"
            predictions.write_text(json.dumps(prediction_file("m1", {})), encoding="utf-8")
            report = mq.run([labels], [predictions], 10.0, split)
            self.assertEqual(report["status"], "INDETERMINATE")
            self.assertNotIn('"PASS"', json.dumps(report), "no field ever carries the value PASS")


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Minimap labelling format and vision-quality scorer (S5-2; QUALITY-004). Standard library only.

Label format (``kohbor.minimap-labels/1``; JSON Schema in ``tools/minimap_labels.schema.json``)
--------------------------------------------------------------------------------------------
One file per recorded match. Positions are integer thousandths (0..1000) of the calibrated minimap
rect, the same unit as ``kohbor_vision::MapPoint``. ``class`` is a hero class key or null when the
annotator cannot tell; null is "unknown", never a guess::

    {
      "schema": "kohbor.minimap-labels/1",
      "match_id": "local opaque id (never a public match id unless the owner chooses)",
      "recording": {"source": "LAB-001 recorder", "game_patch": null, "capture_profile": null},
      "annotators": ["a1", "a2"],
      "frames": [
        {
          "frame_id": "000123",
          "t_ms": 41200,
          "coverage": "valid",                       # "valid" | "invalid"; invalid frames are not scored
          "markers": {                               # per annotator, and optionally "adjudicated"
            "a1": [{"x_milli": 412, "y_milli": 655, "class": "npc_dota_hero_axe", "episode": "e7"}],
            "a2": [{"x_milli": 415, "y_milli": 650, "class": "npc_dota_hero_axe", "episode": "e7"}]
          }
        }
      ]
    }

``episode`` names one independent appearance episode of one enemy (the NFR counts episodes, not
frames); it is optional, and episode counts are reported as null when absent.

Prediction format (``kohbor.minimap-predictions/1``): ``{"schema", "match_id", "frames": [{"frame_id",
"detections": [{"x_milli", "y_milli", "class"}]}]}``.

Scoring rules
-------------
* Whole-match split: every match goes to exactly one of train / tune / holdout, from a split file
  (``kohbor.minimap-split/1``: ``{"schema", "train": [...], "tune": [...], "holdout": [...]}``) or
  deterministically from SHA-256 of the match id. A match listed twice is an error (leakage).
  Only holdout matches are scored.
* Reference markers: ``adjudicated`` when present, else the first annotator.
* A detection matches a reference marker within ``--radius-milli`` (no default: the radius is a
  measurement decision, not something this tool invents), one-to-one, nearest first.
* Presence: matched pairs are TP regardless of class. Identity per class c: TP when both classes are
  c; FP for detections of class c not matched to a reference of class c; FN for references of
  class c not matched by a detection of class c. Classes are reported one by one; there is no
  pooled identity figure.
* 95% Wilson intervals; annotator disagreement as the share of markers without a counterpart in the
  other annotator's set at the same radius.

The scorer never issues PASS: ``status`` is NOT_RUN without labelled holdout data, otherwise
INDETERMINATE with sufficiency checks (>=20 holdout matches; >=50 episodes per class across >=5
holdout matches) and per-class numbers.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import sys
from pathlib import Path
from typing import Any

LABEL_SCHEMA = "kohbor.minimap-labels/1"
PREDICTION_SCHEMA = "kohbor.minimap-predictions/1"
SPLIT_SCHEMA = "kohbor.minimap-split/1"
SPLITS = ("train", "tune", "holdout")
MIN_HOLDOUT_MATCHES = 20
MIN_EPISODES_PER_CLASS = 50
MIN_MATCHES_PER_CLASS = 5


class InputError(ValueError):
    """A malformed input file."""


def _point_ok(marker: Any) -> bool:
    return (isinstance(marker, dict)
            and all(isinstance(marker.get(k), int) and not isinstance(marker.get(k), bool) and 0 <= marker[k] <= 1000
                    for k in ("x_milli", "y_milli"))
            and "class" in marker
            and (marker["class"] is None or isinstance(marker["class"], str)))


def validate_labels(data: Any) -> dict[str, Any]:
    if not isinstance(data, dict) or data.get("schema") != LABEL_SCHEMA:
        raise InputError(f"label file must have schema {LABEL_SCHEMA!r}")
    if not isinstance(data.get("match_id"), str) or not data["match_id"]:
        raise InputError("match_id must be a non-empty string")
    annotators = data.get("annotators")
    if not isinstance(annotators, list) or not annotators or not all(isinstance(a, str) for a in annotators):
        raise InputError("annotators must be a non-empty list of names")
    seen: set[str] = set()
    for frame in data.get("frames", []):
        if not isinstance(frame, dict) or not isinstance(frame.get("frame_id"), str):
            raise InputError("each frame needs a frame_id")
        if frame["frame_id"] in seen:
            raise InputError(f"duplicate frame_id {frame['frame_id']!r}")
        seen.add(frame["frame_id"])
        if frame.get("coverage") not in ("valid", "invalid"):
            raise InputError("coverage must be 'valid' or 'invalid'")
        markers = frame.get("markers")
        if not isinstance(markers, dict):
            raise InputError("markers must map annotator to a list")
        for who, items in markers.items():
            if who != "adjudicated" and who not in annotators:
                raise InputError(f"unknown annotator {who!r}")
            if not isinstance(items, list) or not all(_point_ok(m) for m in items):
                raise InputError("markers need integer x_milli/y_milli in 0..1000 and a string or null class")
    if not isinstance(data.get("frames"), list):
        raise InputError("frames must be a list")
    return data


def validate_predictions(data: Any) -> dict[str, Any]:
    if not isinstance(data, dict) or data.get("schema") != PREDICTION_SCHEMA:
        raise InputError(f"prediction file must have schema {PREDICTION_SCHEMA!r}")
    for frame in data.get("frames", []):
        if not isinstance(frame, dict) or not isinstance(frame.get("frame_id"), str):
            raise InputError("each prediction frame needs a frame_id")
        if not isinstance(frame.get("detections"), list) or not all(_point_ok(d) for d in frame["detections"]):
            raise InputError("detections need integer x_milli/y_milli in 0..1000 and a string or null class")
    return data


def hash_split(match_id: str, fractions: tuple[float, float, float] = (0.6, 0.1, 0.3)) -> str:
    """Deterministic whole-match assignment from the SHA-256 of the match id."""
    bucket = int.from_bytes(hashlib.sha256(match_id.encode("utf-8")).digest()[:8], "big") / 2**64
    if bucket < fractions[0]:
        return "train"
    if bucket < fractions[0] + fractions[1]:
        return "tune"
    return "holdout"


def assign_splits(match_ids: list[str], split_file: dict[str, Any] | None) -> dict[str, str]:
    if split_file is None:
        return {match_id: hash_split(match_id) for match_id in match_ids}
    if split_file.get("schema") != SPLIT_SCHEMA:
        raise InputError(f"split file must have schema {SPLIT_SCHEMA!r}")
    assignment: dict[str, str] = {}
    for split in SPLITS:
        for match_id in split_file.get(split, []):
            if match_id in assignment:
                raise InputError(f"match {match_id!r} is in both {assignment[match_id]} and {split}: whole-match split leaked")
            assignment[match_id] = split
    unassigned = [m for m in match_ids if m not in assignment]
    if unassigned:
        raise InputError(f"matches missing from the split file: {', '.join(sorted(unassigned))}")
    return assignment


def match_points(left: list[dict[str, Any]], right: list[dict[str, Any]], radius: float) -> list[tuple[int, int]]:
    candidates = sorted(
        (math.dist((a["x_milli"], a["y_milli"]), (b["x_milli"], b["y_milli"])), i, j)
        for i, a in enumerate(left)
        for j, b in enumerate(right)
    )
    used_l: set[int] = set()
    used_r: set[int] = set()
    pairs = []
    for distance, i, j in candidates:
        if distance > radius:
            break
        if i in used_l or j in used_r:
            continue
        used_l.add(i)
        used_r.add(j)
        pairs.append((i, j))
    return pairs


def wilson(successes: int, total: int, z: float = 1.959964) -> list[float] | None:
    if total == 0:
        return None
    p = successes / total
    denominator = 1 + z * z / total
    centre = (p + z * z / (2 * total)) / denominator
    half = z * math.sqrt(p * (1 - p) / total + z * z / (4 * total * total)) / denominator
    return [max(0.0, centre - half), min(1.0, centre + half)]


def _rate(tp: int, other: int) -> dict[str, Any]:
    total = tp + other
    return {"value": None if total == 0 else tp / total, "ci95": wilson(tp, total), "n": total}


def reference_markers(frame: dict[str, Any], annotators: list[str]) -> list[dict[str, Any]]:
    markers = frame["markers"]
    if "adjudicated" in markers:
        return markers["adjudicated"]
    return markers.get(annotators[0], [])


def score(labels: list[dict[str, Any]], predictions: dict[str, dict[str, Any]], radius: float,
          split_file: dict[str, Any] | None = None) -> dict[str, Any]:
    ids = [label["match_id"] for label in labels]
    if len(set(ids)) != len(ids):
        raise InputError("two label files share a match_id")
    assignment = assign_splits(ids, split_file)
    holdout = [label for label in labels if assignment[label["match_id"]] == "holdout"]
    presence = {"tp": 0, "fp": 0, "fn": 0}
    classes: dict[str, dict[str, Any]] = {}
    disagreement = {"unmatched": 0, "markers": 0}
    excluded_frames = 0
    unscored = []

    def cls(name: str) -> dict[str, Any]:
        return classes.setdefault(name, {"tp": 0, "fp": 0, "fn": 0, "episodes": set(), "matches": set(), "episodes_known": True})

    for label in holdout:
        match_id = label["match_id"]
        prediction = predictions.get(match_id)
        if prediction is None:
            unscored.append(match_id)
            continue
        detected = {frame["frame_id"]: frame["detections"] for frame in prediction.get("frames", [])}
        for frame in label["frames"]:
            if frame["coverage"] != "valid":
                excluded_frames += 1
                continue
            refs = reference_markers(frame, label["annotators"])
            dets = detected.get(frame["frame_id"], [])
            pairs = match_points(refs, dets, radius)
            presence["tp"] += len(pairs)
            presence["fp"] += len(dets) - len(pairs)
            presence["fn"] += len(refs) - len(pairs)
            matched_ref = {i: j for i, j in pairs}
            matched_det = {j: i for i, j in pairs}
            for i, ref in enumerate(refs):
                if ref["class"] is None:
                    continue
                entry = cls(ref["class"])
                entry["matches"].add(match_id)
                if "episode" in ref:
                    entry["episodes"].add((match_id, ref["episode"]))
                else:
                    entry["episodes_known"] = False
                j = matched_ref.get(i)
                if j is not None and dets[j]["class"] == ref["class"]:
                    entry["tp"] += 1
                else:
                    entry["fn"] += 1
            for j, det in enumerate(dets):
                if det["class"] is None:
                    continue
                i = matched_det.get(j)
                if i is None or refs[i]["class"] != det["class"]:
                    cls(det["class"])["fp"] += 1
            if len(label["annotators"]) >= 2:
                first = frame["markers"].get(label["annotators"][0], [])
                second = frame["markers"].get(label["annotators"][1], [])
                agreed = len(match_points(first, second, radius))
                disagreement["unmatched"] += len(first) + len(second) - 2 * agreed
                disagreement["markers"] += len(first) + len(second)

    per_class = {}
    for name, entry in sorted(classes.items()):
        episodes = len(entry["episodes"]) if entry["episodes_known"] else None
        per_class[name] = {
            "precision": _rate(entry["tp"], entry["fp"]),
            "recall": _rate(entry["tp"], entry["fn"]),
            "episodes": episodes,
            "holdout_matches": len(entry["matches"]),
            "sufficient": None if episodes is None else (episodes >= MIN_EPISODES_PER_CLASS and len(entry["matches"]) >= MIN_MATCHES_PER_CLASS),
        }
    scored_matches = len(holdout) - len(unscored)
    return {
        "split": {split: sorted(m for m, s in assignment.items() if s == split) for split in SPLITS},
        "radius_milli": radius,
        "holdout_matches_scored": scored_matches,
        "holdout_matches_without_predictions": sorted(unscored),
        "excluded_invalid_coverage_frames": excluded_frames,
        "presence": {"precision": _rate(presence["tp"], presence["fp"]), "recall": _rate(presence["tp"], presence["fn"]), **presence},
        "identity_per_class": per_class,
        "annotator_disagreement": None if disagreement["markers"] == 0 else disagreement["unmatched"] / disagreement["markers"],
        "sufficiency": {"holdout_matches_ge_20": scored_matches >= MIN_HOLDOUT_MATCHES},
    }


def run(label_paths: list[Path], prediction_paths: list[Path], radius: float | None, split_path: Path | None) -> dict[str, Any]:
    missing = [str(p) for p in [*label_paths, *prediction_paths, *([split_path] if split_path else [])] if not p.is_file()]
    if not label_paths or missing:
        return {"status": "NOT_RUN", "reason": "no label files" if not label_paths else "input file missing", "missing": missing}
    if radius is None:
        return {"status": "NOT_RUN", "reason": "--radius-milli is required (a measurement decision; no default is assumed)"}
    labels = [validate_labels(json.loads(p.read_text(encoding="utf-8"))) for p in label_paths]
    predictions = {}
    for path in prediction_paths:
        data = validate_predictions(json.loads(path.read_text(encoding="utf-8")))
        predictions[data["match_id"]] = data
    split_file = json.loads(split_path.read_text(encoding="utf-8")) if split_path else None
    report = score(labels, predictions, radius, split_file)
    if report["holdout_matches_scored"] == 0:
        return {"status": "NOT_RUN", "reason": "no holdout match has predictions", **report}
    return {"status": "INDETERMINATE", "note": "the scorer never issues PASS; thresholds are compared per certified class by the reviewer", **report}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--labels", nargs="*", default=[], type=Path)
    parser.add_argument("--predictions", nargs="*", default=[], type=Path)
    parser.add_argument("--split", type=Path)
    parser.add_argument("--radius-milli", type=float)
    parser.add_argument("--validate-only", action="store_true", help="only check the label files' format")
    args = parser.parse_args(argv)
    try:
        if args.validate_only:
            for path in args.labels:
                validate_labels(json.loads(path.read_text(encoding="utf-8")))
            print(json.dumps({"status": "VALID" if args.labels else "NOT_RUN", "files": [str(p) for p in args.labels]}))
            return 0 if args.labels else 1
        report = run(args.labels, args.predictions, args.radius_milli, args.split)
    except (InputError, json.JSONDecodeError, OSError) as error:
        print(json.dumps({"status": "NOT_RUN", "reason": f"invalid input: {error}"}, indent=2))
        return 2
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report["status"] != "NOT_RUN" else 1


if __name__ == "__main__":
    sys.exit(main())

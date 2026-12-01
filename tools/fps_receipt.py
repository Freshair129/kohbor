#!/usr/bin/env python3
"""FPS measurement receipt validator (S7-6; QUALITY-003). Standard library only.

Computes the NFR FPS metric from frame-time CSVs of paired overlay-off / overlay-on runs and
validates the run manifest. It proves the validator, not real FPS behaviour (docs/quality/NFR.md
"Resource and FPS protocol"). No frame-time tool is installed on the owner machine today, so the
expected input is defined here.

Frame-time CSV (PresentMon-style)
---------------------------------
Required columns (header names are matched case-insensitively):

* ``TimeInSeconds``    - present time in seconds from the start of the capture
* ``MsBetweenPresents`` - frame time in milliseconds

Optional: ``Application`` (rows of other processes are excluded when ``application`` is set in the
manifest), ``Dropped`` (``1`` marks a dropped present; excluded with a reason). Rows with a
non-numeric, non-finite or non-positive frame time are excluded with a reason. Exclusions are
counted per reason, never silently.

Run manifest (``kohbor.fps-run/1``)::

    {
      "schema": "kohbor.fps-run/1",
      "frame_time_source": "PresentMon 2.x" | null,
      "application": "dota2.exe" | null,
      "device": "...", "game_segment": "...", "settings": "...",
      "recording_active": false | true | null,
      "operator_confirmed_matched_conditions": true | false,
      "pairs": [{"pair_id": "p1", "phase": "laning", "baseline_csv": "off-1.csv", "overlay_csv": "on-1.csv"}]
    }

CSV paths are relative to the manifest.

Metric (NFR): per run ``fps = 1000 / mean(MsBetweenPresents)`` over kept frames;
``fps_loss_percent = max(0, (baseline_fps - overlay_fps) / baseline_fps * 100)``; every pair must be
<= 3 %; at least 3 pairs; every run at least 60 s. A pooled mean is reported but never decides.

Status (evidence-schema values only, and never PASS from this tool):

* NOT_RUN - no manifest or a frame-time file is missing
* FAIL - a pair loses more than 3 %
* INDETERMINATE - otherwise; ``criteria_met`` says whether every rule held. An evidence PASS needs a
  benchmark receipt bound to the exact source revision and artifact hash and reviewed by the owner.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import sys
from pathlib import Path
from typing import Any

MANIFEST_SCHEMA = "kohbor.fps-run/1"
MAX_LOSS_PERCENT = 3.0
MIN_PAIRS = 3
MIN_RUN_SECONDS = 60.0
REQUIRED_COLUMNS = ("timeinseconds", "msbetweenpresents")


class InputError(ValueError):
    """A malformed input file."""


def read_frame_times(path: Path, application: str | None = None) -> dict[str, Any]:
    with path.open(newline="", encoding="utf-8-sig") as handle:
        reader = csv.reader(handle)
        try:
            header = next(reader)
        except StopIteration:
            raise InputError(f"{path.name}: empty file") from None
        columns = {name.strip().lower(): index for index, name in enumerate(header)}
        missing = [name for name in REQUIRED_COLUMNS if name not in columns]
        if missing:
            raise InputError(f"{path.name}: missing column(s) {', '.join(missing)}")
        excluded: dict[str, int] = {}
        times: list[float] = []
        frames: list[float] = []

        def exclude(reason: str) -> None:
            excluded[reason] = excluded.get(reason, 0) + 1

        for row in reader:
            if not row or all(not cell.strip() for cell in row):
                continue
            if application and "application" in columns:
                if row[columns["application"]].strip().lower() != application.lower():
                    exclude("other_application")
                    continue
            if "dropped" in columns and row[columns["dropped"]].strip() == "1":
                exclude("dropped_present")
                continue
            try:
                at = float(row[columns["timeinseconds"]])
                ms = float(row[columns["msbetweenpresents"]])
            except (ValueError, IndexError):
                exclude("unparseable")
                continue
            if not (math.isfinite(at) and math.isfinite(ms)) or ms <= 0:
                exclude("invalid_frame_time")
                continue
            times.append(at)
            frames.append(ms)
    duration = (max(times) - min(times)) if len(times) >= 2 else 0.0
    fps = 1000.0 / (sum(frames) / len(frames)) if frames else None
    ordered = sorted(frames)
    p99 = ordered[min(len(ordered) - 1, math.ceil(0.99 * len(ordered)) - 1)] if ordered else None
    return {"file": path.name, "frames": len(frames), "duration_s": duration, "fps": fps,
            "frame_time_p99_ms": p99, "excluded": excluded}


def fps_loss_percent(baseline_fps: float, overlay_fps: float) -> float:
    return max(0.0, (baseline_fps - overlay_fps) / baseline_fps * 100.0)


def validate(manifest: Any, base: Path) -> dict[str, Any]:
    if not isinstance(manifest, dict) or manifest.get("schema") != MANIFEST_SCHEMA:
        raise InputError(f"manifest must have schema {MANIFEST_SCHEMA!r}")
    pairs = manifest.get("pairs")
    if not isinstance(pairs, list):
        raise InputError("manifest needs a 'pairs' list")
    missing = [str(base / pair.get(key, "")) for pair in pairs for key in ("baseline_csv", "overlay_csv")
               if not isinstance(pair.get(key), str) or not (base / pair[key]).is_file()]
    if not pairs or missing:
        return {"status": "NOT_RUN", "reason": "no paired runs" if not pairs else "frame-time file missing",
                "missing": missing, "criteria_met": False}

    application = manifest.get("application")
    results = []
    problems: list[str] = []
    for pair in pairs:
        baseline = read_frame_times(base / pair["baseline_csv"], application)
        overlay = read_frame_times(base / pair["overlay_csv"], application)
        loss = None
        if baseline["fps"] and overlay["fps"] is not None:
            loss = fps_loss_percent(baseline["fps"], overlay["fps"])
        for label, run in (("baseline", baseline), ("overlay", overlay)):
            if run["duration_s"] < MIN_RUN_SECONDS:
                problems.append(f"{pair.get('pair_id')}: {label} run is {run['duration_s']:.1f} s (< {MIN_RUN_SECONDS:.0f} s)")
        if loss is None:
            problems.append(f"{pair.get('pair_id')}: no usable frames")
        results.append({"pair_id": pair.get("pair_id"), "phase": pair.get("phase"), "baseline": baseline,
                        "overlay": overlay, "fps_loss_percent": loss,
                        "pair_ok": None if loss is None else loss <= MAX_LOSS_PERCENT})
    if len(pairs) < MIN_PAIRS:
        problems.append(f"{len(pairs)} pair(s); at least {MIN_PAIRS} are required")
    for key in ("frame_time_source", "device", "game_segment", "settings"):
        if not isinstance(manifest.get(key), str) or not manifest[key].strip():
            problems.append(f"{key} is not recorded")
    if manifest.get("operator_confirmed_matched_conditions") is not True:
        problems.append("the operator has not confirmed matched device, segment and settings")
    if not isinstance(manifest.get("recording_active"), bool):
        problems.append("recording_active is unknown")

    failed = [r["pair_id"] for r in results if r["pair_ok"] is False]
    usable = [r for r in results if r["fps_loss_percent"] is not None]
    pooled = (sum(r["fps_loss_percent"] for r in usable) / len(usable)) if usable else None
    status = "FAIL" if failed else "INDETERMINATE"
    return {
        "status": status,
        "criteria_met": not failed and not problems,
        "failed_pairs": failed,
        "problems": problems,
        "pairs": results,
        "pooled_mean_loss_percent_informational": pooled,
        "recording_active": manifest.get("recording_active"),
        "note": "this validator never issues PASS; a pooled mean never decides",
    }


def run(manifest_path: Path | None) -> dict[str, Any]:
    if manifest_path is None or not manifest_path.is_file():
        return {"status": "NOT_RUN", "reason": "run manifest missing", "criteria_met": False}
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    return validate(manifest, manifest_path.parent)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("manifest", nargs="?", type=Path, help="kohbor.fps-run/1 manifest")
    args = parser.parse_args(argv)
    try:
        report = run(args.manifest)
    except (InputError, json.JSONDecodeError, OSError) as error:
        report = {"status": "NOT_RUN", "reason": f"invalid input: {error}", "criteria_met": False}
    print(json.dumps(report, indent=2))
    return {"NOT_RUN": 1, "FAIL": 3}.get(report["status"], 0)


if __name__ == "__main__":
    sys.exit(main())

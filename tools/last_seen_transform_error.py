#!/usr/bin/env python3
"""UI-027 AC-5: pixel error of the world-to-minimap transform, own hero against its captured icon.

For each sample the own hero's GSI position (`hero.xpos`, `hero.ypos`, world units) is transformed with the
calibration record of the last-seen marks and compared with the pixel position of the own hero's icon in the
captured minimap image. The tool reports the median and the maximum pixel error and the sample count.

It does not find the icon. The icon positions come from saved native frames, read by hand or by another tool,
and are passed in as samples. The result is Windows native evidence only when the samples come from real captured
frames of the real game; the self-test below is synthetic and says so.

Input (JSON Lines, one sample per line; pixels are in the captured image, origin top left):
  {"gsi_x": -288, "gsi_y": 480, "icon_x": 140.5, "icon_y": 150.2, "width": 280, "height": 280}

Usage:
  python -I -B tools/last_seen_transform_error.py samples.jsonl [--calibration FILE] [--gate-median-px N] [--gate-max-px N]
  python -I -B tools/last_seen_transform_error.py --self-test

Exit status: 0 computed (and the gates, if given, hold); 1 a gate failed or fewer than 20 samples; 2 bad input.
The gates are supplied by the caller and must be fixed before measuring; the tool has no default gate.
No frame, no position and no player identifier is written anywhere; the output holds counts and pixel errors only.
"""

from __future__ import annotations

import argparse
import json
import math
import statistics
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CALIBRATION = ROOT / "crates/kohbor-gsi/src/last_seen_calibration.json"
MIN_SAMPLES = 20
SAMPLE_KEYS = ("gsi_x", "gsi_y", "icon_x", "icon_y", "width", "height")


class InputError(Exception):
    """A sanitized input failure."""


def load_calibration(path: Path) -> dict:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        active = data["active"]
        record = next(r for r in data["records"] if r["id"] == active)
        return {
            "id": record["id"],
            "verified": bool(record["verified"]),
            "map_size": float(record["map_size"]),
            "x": (float(record["x"]["scale"]), float(record["x"]["offset"])),
            "y": (float(record["y"]["scale"]), float(record["y"]["offset"])),
        }
    except (OSError, ValueError, KeyError, StopIteration, TypeError) as error:
        raise InputError(f"calibration file unreadable or malformed: {type(error).__name__}") from None


def project(calibration: dict, gsi_x: float, gsi_y: float) -> tuple[float, float]:
    """Image fraction (0..1) of a world point; the same formula as Calibration::project in last_seen.rs."""
    size = calibration["map_size"]
    return ((calibration["x"][0] * gsi_x + calibration["x"][1]) / size,
            (calibration["y"][0] * gsi_y + calibration["y"][1]) / size)


def parse_samples(lines) -> list[dict]:
    samples = []
    for number, line in enumerate(lines, 1):
        if not line.strip():
            continue
        try:
            row = json.loads(line)
        except ValueError:
            raise InputError(f"line {number}: not JSON") from None
        if not isinstance(row, dict) or any(
            key not in row or isinstance(row[key], bool) or not isinstance(row[key], (int, float))
            or not math.isfinite(row[key]) for key in SAMPLE_KEYS
        ):
            raise InputError(f"line {number}: needs the numeric fields {', '.join(SAMPLE_KEYS)}")
        if row["width"] <= 0 or row["height"] <= 0:
            raise InputError(f"line {number}: width and height must be positive")
        samples.append({key: float(row[key]) for key in SAMPLE_KEYS})
    return samples


def errors_px(calibration: dict, samples: list[dict]) -> list[float]:
    out = []
    for s in samples:
        fx, fy = project(calibration, s["gsi_x"], s["gsi_y"])
        out.append(math.hypot(fx * s["width"] - s["icon_x"], fy * s["height"] - s["icon_y"]))
    return out


def summarize(calibration: dict, samples: list[dict], evidence: str) -> dict:
    errors = errors_px(calibration, samples)
    n = len(errors)
    ordered = sorted(errors)
    summary = {
        "evidence_class": evidence,
        "calibration_id": calibration["id"],
        "calibration_verified_in_file": calibration["verified"],
        "samples": n,
        "enough_samples": n >= MIN_SAMPLES,
        "min_samples_required": MIN_SAMPLES,
        "median_px": round(statistics.median(errors), 3) if n else None,
        "max_px": round(max(errors), 3) if n else None,
        "mean_px": round(statistics.fmean(errors), 3) if n else None,
        "p90_px": round(ordered[min(n - 1, math.ceil(0.9 * n) - 1)], 3) if n else None,
        "image_sizes": sorted({f"{int(s['width'])}x{int(s['height'])}" for s in samples}),
    }
    return summary


def self_test() -> dict:
    """Synthetic: icons placed from the calibration plus a known offset; proves the arithmetic, not the calibration."""
    calibration = load_calibration(DEFAULT_CALIBRATION)
    rows = []
    for i in range(24):
        gsi_x, gsi_y = -6000 + 500 * i, 5000 - 400 * i
        fx, fy = project(calibration, gsi_x, gsi_y)
        rows.append({"gsi_x": gsi_x, "gsi_y": gsi_y, "icon_x": fx * 280 + 3, "icon_y": fy * 280 + 4, "width": 280, "height": 280})
    result = summarize(calibration, parse_samples(json.dumps(r) for r in rows), "synthetic_self_test")
    assert result["samples"] == 24 and result["enough_samples"]
    assert result["median_px"] == 5.0 and result["max_px"] == 5.0, result  # a 3-4-5 offset
    rows[-1]["icon_x"] += 20
    assert summarize(calibration, parse_samples(json.dumps(r) for r in rows), "synthetic_self_test")["max_px"] > 20
    assert summarize(calibration, parse_samples(json.dumps(r) for r in rows[:5]), "synthetic_self_test")["enough_samples"] is False
    for bad in ('{"gsi_x": 1}', "not json", '{"gsi_x": true, "gsi_y": 1, "icon_x": 1, "icon_y": 1, "width": 1, "height": 1}'):
        try:
            parse_samples([bad])
        except InputError:
            continue
        raise AssertionError(f"accepted {bad}")
    return result


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("samples", nargs="?", help="JSON Lines file of samples")
    parser.add_argument("--calibration", type=Path, default=DEFAULT_CALIBRATION)
    parser.add_argument("--gate-median-px", type=float)
    parser.add_argument("--gate-max-px", type=float)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.self_test:
            print(json.dumps(self_test(), indent=1))
            print("self-test passed (synthetic); the native measurement is NOT_RUN")
            return 0
        if not args.samples:
            parser.error("a samples file is required unless --self-test is given")
        calibration = load_calibration(args.calibration)
        samples = parse_samples(Path(args.samples).read_text(encoding="utf-8").splitlines())
    except (InputError, OSError) as error:
        print(f"last_seen_transform_error: {error}", file=sys.stderr)
        return 2
    result = summarize(calibration, samples, "native_samples_supplied_by_caller")
    failed = not result["enough_samples"]
    gates = {}
    if args.gate_median_px is not None:
        gates["median_px"] = {"gate": args.gate_median_px, "pass": result["median_px"] is not None and result["median_px"] <= args.gate_median_px}
    if args.gate_max_px is not None:
        gates["max_px"] = {"gate": args.gate_max_px, "pass": result["max_px"] is not None and result["max_px"] <= args.gate_max_px}
    result["gates_supplied_by_caller"] = gates
    failed = failed or any(not g["pass"] for g in gates.values())
    print(json.dumps(result, indent=1))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Create UI-027 AC-5 samples from one local Lab minimap recording.

The sample rule is fixed before any pixel error is computed:
a) A run of at least two consecutive frames is static when every frame has an own-hero position,
   the hero is alive, the game is not paused, and every pair of positions is at most 20 world
   units apart. The run position is the arithmetic mean of its GSI positions.
b) The own-hero icon is located with normalized cross-correlation (NCC) inside +/-25 px of the
   position predicted by the ACTIVE calibration record. The 13x13 RGB template is copied from
   the first frame of the first usable static run, centered on that run's predicted position.
   The seed frame is excluded from measurement to prevent a template self-match. Frames scoring
   below 0.85 are dropped; each kept run's icon position is the coordinate-wise median of its
   kept frames. A run with no kept frame is dropped.
c) A contact sheet shows one representative frame for every kept sample for human review, and
   this tool reports the kept sample counts in the four calibrated map quadrants.

The tool reads only frames.jsonl and the minimap PNGs from the supplied recording folder. Older
recordings without an own_hero field remain readable and simply cannot supply position samples.
No identity fields are copied to the samples. --self-test uses synthetic frames and is not native
or live-game evidence.

Usage:
  python -I -B tools/last_seen_ac5_from_recording.py RECORDING_FOLDER
  python -I -B tools/last_seen_ac5_from_recording.py --self-test
"""

from __future__ import annotations

import argparse
import json
import math
import statistics
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont


ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CALIBRATION = ROOT / "crates/kohbor-gsi/src/last_seen_calibration.json"
SAMPLE_RADIUS = 6
SEARCH_RADIUS_PX = 25
MIN_NCC_SCORE = 0.85
MAX_FRAME_SIDE = 4096
SAMPLE_FILENAME = "last-seen-ac5-samples.jsonl"
CONTACT_SHEET_FILENAME = "last-seen-ac5-contact-sheet.png"


class InputError(Exception):
    """A sanitized recording or calibration input error."""


@dataclass(frozen=True)
class PositionFrame:
    frame_file: str
    x: float
    y: float


def load_calibration(path: Path) -> dict:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        active = data["active"]
        record = next(item for item in data["records"] if item["id"] == active)
        size = float(record["map_size"])
        x = (float(record["x"]["scale"]), float(record["x"]["offset"]))
        y = (float(record["y"]["scale"]), float(record["y"]["offset"]))
        values = (size, *x, *y)
        if size <= 0 or not all(math.isfinite(value) for value in values):
            raise ValueError("invalid calibration numbers")
        return {"id": active, "map_size": size, "x": x, "y": y}
    except (OSError, ValueError, KeyError, StopIteration, TypeError) as error:
        raise InputError(f"calibration unreadable or malformed: {type(error).__name__}") from None


def project(calibration: dict, gsi_x: float, gsi_y: float) -> tuple[float, float]:
    size = calibration["map_size"]
    return (
        (calibration["x"][0] * gsi_x + calibration["x"][1]) / size,
        (calibration["y"][0] * gsi_y + calibration["y"][1]) / size,
    )


def _number(value) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    number = float(value)
    return number if math.isfinite(number) else None


def _safe_frame_name(value) -> str | None:
    if not isinstance(value, str):
        return None
    name = Path(value)
    if name.name != value or name.suffix.lower() != ".png" or value in (".", ".."):
        return None
    return value


def read_static_runs(recording_dir: Path) -> tuple[list[list[PositionFrame]], dict]:
    index_path = recording_dir / "frames.jsonl"
    try:
        if index_path.is_symlink() or index_path.resolve(strict=True).parent != recording_dir.resolve(strict=True):
            raise InputError("frames.jsonl is not a regular recording child")
        lines = index_path.read_text(encoding="utf-8").splitlines()
    except InputError:
        raise
    except OSError as error:
        raise InputError(f"frames.jsonl unreadable: {type(error).__name__}") from None

    runs: list[list[PositionFrame]] = []
    current: list[PositionFrame] = []
    frames_total = 0
    eligible_frames = 0
    singleton_runs = 0

    def finish_run() -> None:
        nonlocal current, singleton_runs
        if len(current) >= 2:
            runs.append(current)
        elif current:
            singleton_runs += 1
        current = []

    for line_number, line in enumerate(lines, 1):
        if not line.strip():
            continue
        frames_total += 1
        try:
            row = json.loads(line)
        except ValueError:
            raise InputError(f"frames.jsonl line {line_number} is not JSON") from None
        if not isinstance(row, dict):
            raise InputError(f"frames.jsonl line {line_number} is not an object")

        own = row.get("own_hero")
        x = _number(own.get("x")) if isinstance(own, dict) else None
        y = _number(own.get("y")) if isinstance(own, dict) else None
        eligible = (
            x is not None
            and y is not None
            and own.get("alive") is True
            and own.get("paused") is False
        ) if isinstance(own, dict) else False
        if not eligible:
            finish_run()
            continue

        frame_file = _safe_frame_name(row.get("frame_file"))
        if frame_file is None:
            raise InputError(f"frames.jsonl line {line_number} has an invalid frame_file")
        eligible_frames += 1
        candidate = PositionFrame(frame_file=frame_file, x=x, y=y)
        if current and any(
            math.hypot(candidate.x - previous.x, candidate.y - previous.y) > 20.0
            for previous in current
        ):
            finish_run()
        current.append(candidate)

    finish_run()
    return runs, {
        "frames_total": frames_total,
        "eligible_position_frames": eligible_frames,
        "static_runs": len(runs),
        "singleton_runs_dropped": singleton_runs,
    }


def load_frame(recording_dir: Path, frame_file: str) -> np.ndarray:
    path = recording_dir / frame_file
    try:
        if path.is_symlink() or path.resolve(strict=True).parent != recording_dir.resolve(strict=True):
            raise InputError("frame path is not a regular recording child")
        with Image.open(path) as source:
            image = source.convert("RGB")
            if image.width > MAX_FRAME_SIDE or image.height > MAX_FRAME_SIDE:
                raise InputError("frame dimensions exceed the 4096 px tool limit")
            return np.asarray(image, dtype=np.float64)
    except InputError:
        raise
    except (OSError, ValueError) as error:
        raise InputError(f"frame unreadable: {type(error).__name__}") from None


def run_position(run: list[PositionFrame]) -> tuple[float, float]:
    return (
        statistics.fmean(frame.x for frame in run),
        statistics.fmean(frame.y for frame in run),
    )


def seed_template(image: np.ndarray, calibration: dict, position: tuple[float, float]) -> np.ndarray | None:
    height, width, _ = image.shape
    fraction_x, fraction_y = project(calibration, *position)
    center_x = int(round(fraction_x * width))
    center_y = int(round(fraction_y * height))
    radius = SAMPLE_RADIUS
    if center_x < radius or center_y < radius or center_x + radius >= width or center_y + radius >= height:
        return None
    template = image[
        center_y - radius : center_y + radius + 1,
        center_x - radius : center_x + radius + 1,
    ].copy()
    if float(np.std(template)) <= 1e-9:
        return None
    return template


def _subpixel(scores: np.ndarray, index: int) -> float:
    if index <= 0 or index >= len(scores) - 1:
        return float(index)
    before = float(scores[index - 1])
    current = float(scores[index])
    after = float(scores[index + 1])
    denominator = before - 2.0 * current + after
    if denominator == 0.0:
        return float(index)
    return float(index) + 0.5 * (before - after) / denominator


def locate_icon(
    image: np.ndarray,
    template: np.ndarray,
    calibration: dict,
    position: tuple[float, float],
) -> tuple[float, float, float] | None:
    height, width, _ = image.shape
    radius = SAMPLE_RADIUS
    fraction_x, fraction_y = project(calibration, *position)
    predicted_x = int(round(fraction_x * width))
    predicted_y = int(round(fraction_y * height))
    min_x = max(radius, predicted_x - SEARCH_RADIUS_PX)
    max_x = min(width - radius - 1, predicted_x + SEARCH_RADIUS_PX)
    min_y = max(radius, predicted_y - SEARCH_RADIUS_PX)
    max_y = min(height - radius - 1, predicted_y + SEARCH_RADIUS_PX)
    if min_x > max_x or min_y > max_y:
        return None

    # The ROI includes the template border, so the sliding-window result represents
    # precisely the candidate icon centres within the fixed +/-25 px search box.
    roi = image[
        min_y - radius : max_y + radius + 1,
        min_x - radius : max_x + radius + 1,
    ]
    windows = np.lib.stride_tricks.sliding_window_view(roi, (2 * radius + 1, 2 * radius + 1), axis=(0, 1))
    windows = windows.transpose(0, 1, 3, 4, 2)
    template_centered = template - template.mean()
    template_norm = float(np.sqrt(np.sum(template_centered * template_centered)))
    if template_norm <= 1e-9:
        return None
    centered = windows - windows.mean(axis=(2, 3, 4), keepdims=True)
    numerator = np.sum(centered * template_centered, axis=(2, 3, 4))
    denominator = np.sqrt(np.sum(centered * centered, axis=(2, 3, 4))) * template_norm
    scores = np.divide(
        numerator,
        denominator,
        out=np.zeros_like(numerator, dtype=np.float64),
        where=denominator > 1e-9,
    )
    if scores.size == 0:
        return None
    best_y, best_x = np.unravel_index(int(np.argmax(scores)), scores.shape)
    score = float(scores[best_y, best_x])
    icon_x = min_x + _subpixel(scores[best_y, :], best_x)
    icon_y = min_y + _subpixel(scores[:, best_x], best_y)
    return icon_x, icon_y, score


def map_quadrant(calibration: dict, position: tuple[float, float]) -> str:
    x, y = project(calibration, *position)
    vertical = "north" if y < 0.5 else "south"
    horizontal = "west" if x < 0.5 else "east"
    return vertical + horizontal


def evaluate_runs(recording_dir: Path, calibration: dict) -> tuple[list[dict], dict, list[tuple[np.ndarray, dict]]]:
    runs, counts = read_static_runs(recording_dir)
    template = None
    template_seed_frame = None
    samples = []
    review_frames = []
    low_score_frames = 0
    no_match_runs = 0
    template_seed_frames_excluded = 0

    for run in runs:
        position = run_position(run)
        first_image = load_frame(recording_dir, run[0].frame_file)
        if template is None:
            template = seed_template(first_image, calibration, position)
            if template is None:
                no_match_runs += 1
                continue
            template_seed_frame = run[0]

        kept = []
        for frame in run:
            if frame is template_seed_frame:
                template_seed_frames_excluded += 1
                continue
            image = first_image if frame is run[0] else load_frame(recording_dir, frame.frame_file)
            located = locate_icon(image, template, calibration, position)
            if located is None or located[2] < MIN_NCC_SCORE:
                low_score_frames += 1
                continue
            kept.append((image, located))
        if not kept:
            no_match_runs += 1
            continue

        reference_image = kept[0][0]
        reference_height, reference_width, _ = reference_image.shape
        normalized_x = statistics.median(
            icon[0] / image.shape[1] for image, icon in kept
        )
        normalized_y = statistics.median(
            icon[1] / image.shape[0] for image, icon in kept
        )
        icon_x = normalized_x * reference_width
        icon_y = normalized_y * reference_height
        scores = [located[2] for _, located in kept]
        sample = {
            "gsi_x": round(position[0], 3),
            "gsi_y": round(position[1], 3),
            "icon_x": round(icon_x, 3),
            "icon_y": round(icon_y, 3),
            "width": reference_width,
            "height": reference_height,
            "frame_count": len(kept),
            "score_min": round(min(scores), 6),
            "map_quadrant": map_quadrant(calibration, position),
        }
        samples.append(sample)
        review_frames.append((reference_image, sample))

    counts.update(
        {
            "frames_dropped_below_ncc": low_score_frames,
            "runs_dropped_without_kept_frame": no_match_runs,
            "template_seed_frames_excluded": template_seed_frames_excluded,
            "samples_kept": len(samples),
        }
    )
    return samples, counts, review_frames


def write_contact_sheet(path: Path, review_frames: list[tuple[np.ndarray, dict]]) -> None:
    tile_width = 244
    label_height = 28
    crop_radius = 20
    scale = 6
    image_size = (crop_radius * 2 * scale, crop_radius * 2 * scale)
    columns = 4
    if not review_frames:
        sheet = Image.new("RGB", (420, 64), "white")
        ImageDraw.Draw(sheet).text((12, 22), "No kept AC-5 samples", fill="black", font=ImageFont.load_default())
        sheet.save(path)
        return

    rows = math.ceil(len(review_frames) / columns)
    sheet = Image.new("RGB", (columns * tile_width, rows * (image_size[1] + label_height)), "#20242a")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default()
    for index, (pixels, sample) in enumerate(review_frames):
        image = Image.fromarray(np.clip(pixels, 0, 255).astype(np.uint8))
        center_x = float(sample["icon_x"])
        center_y = float(sample["icon_y"])
        left = int(round(center_x)) - crop_radius
        top = int(round(center_y)) - crop_radius
        tile = image.crop((left, top, left + crop_radius * 2, top + crop_radius * 2)).resize(
            image_size, Image.Resampling.NEAREST
        )
        x_offset = (index % columns) * tile_width
        y_offset = (index // columns) * (image_size[1] + label_height)
        sheet.paste(tile, (x_offset, y_offset))
        marker_x = x_offset + (center_x - left) * scale
        marker_y = y_offset + (center_y - top) * scale
        draw.line((marker_x - 8, marker_y, marker_x + 8, marker_y), fill=(255, 0, 255), width=2)
        draw.line((marker_x, marker_y - 8, marker_x, marker_y + 8), fill=(255, 0, 255), width=2)
        label = (
            f"{index + 1}: {sample['map_quadrant']} "
            f"score>={sample['score_min']:.3f} frames={sample['frame_count']}"
        )
        draw.text((x_offset + 4, y_offset + image_size[1] + 6), label, fill="white", font=font)
    sheet.save(path)


def output_path(recording_dir: Path, filename: str) -> Path:
    path = recording_dir / filename
    try:
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise InputError(f"output is not a regular file: {filename}")
        if path.resolve(strict=False).parent != recording_dir.resolve(strict=True):
            raise InputError(f"output is outside the recording folder: {filename}")
    except OSError as error:
        raise InputError(f"output path invalid: {type(error).__name__}") from None
    return path


def write_samples(recording_dir: Path, samples: list[dict]) -> Path:
    path = output_path(recording_dir, SAMPLE_FILENAME)
    content = "".join(json.dumps(sample, separators=(",", ":"), allow_nan=False) + "\n" for sample in samples)
    try:
        path.write_text(content, encoding="utf-8", newline="\n")
    except OSError as error:
        raise InputError(f"could not write sample file: {type(error).__name__}") from None
    return path


def create_synthetic_recording(recording_dir: Path, calibration: dict) -> None:
    recording_dir.mkdir(parents=True)
    hero_patch = Image.new("RGB", (2 * SAMPLE_RADIUS + 1, 2 * SAMPLE_RADIUS + 1), "#292929")
    patch_draw = ImageDraw.Draw(hero_patch)
    patch_draw.ellipse((1, 1, 11, 11), fill="#db455b", outline="#f8f8f8", width=2)
    patch_draw.point((6, 6), fill="#ffffff")
    patch = np.asarray(hero_patch, dtype=np.uint8)

    rows = []
    positions = [(-5000, -5000), (-4998, -5000), (0, 0), (5000, 5000), (5002, 5000)]
    frame_kinds = ["icon", "icon", "occluded", "old", "dead", "paused", "single", "unknown", "icon", "icon"]
    position_for = [0, 1, 1, None, 0, 0, 2, None, 3, 4]
    for index, (kind, position_index) in enumerate(zip(frame_kinds, position_for), 1):
        name = f"frame-{index:06}.png"
        image = Image.new("RGB", (280, 280), "#373737")
        if kind == "icon" and position_index is not None:
            position = positions[position_index]
            fx, fy = project(calibration, *position)
            center_x = int(round(fx * image.width))
            center_y = int(round(fy * image.height))
            image.paste(Image.fromarray(patch), (center_x - SAMPLE_RADIUS, center_y - SAMPLE_RADIUS))
        image.save(recording_dir / name)
        row = {"frame_file": name, "game_clock_seconds": 100 + index}
        if kind in ("icon", "occluded", "single", "dead", "paused") and position_index is not None:
            x, y = positions[position_index]
            alive = kind != "dead"
            paused = kind == "paused"
            row["own_hero"] = {"x": x, "y": y, "alive": alive, "paused": paused}
        elif kind == "old":
            # Version-1 frame rows have no own_hero field.
            pass
        else:
            row["own_hero"] = None
        rows.append(row)
    (recording_dir / "frames.jsonl").write_text(
        "".join(json.dumps(row, separators=(",", ":")) + "\n" for row in rows),
        encoding="utf-8",
    )


def self_test() -> dict:
    calibration = load_calibration(DEFAULT_CALIBRATION)
    with tempfile.TemporaryDirectory(prefix="last-seen-ac5-synthetic-", dir=ROOT) as temp_dir:
        recording_dir = Path(temp_dir) / "synthetic-recording"
        create_synthetic_recording(recording_dir, calibration)
        samples, counts, review_frames = evaluate_runs(recording_dir, calibration)
        if len(samples) != 2:
            raise AssertionError(f"expected two synthetic static samples, got {len(samples)}")
        if counts["frames_dropped_below_ncc"] < 1:
            raise AssertionError("the low-NCC synthetic frame was not dropped")
        if counts["template_seed_frames_excluded"] != 1:
            raise AssertionError("the template seed frame was included in measurement")
        if counts["singleton_runs_dropped"] != 1:
            raise AssertionError("the single-frame run was not dropped")
        quadrants = {sample["map_quadrant"] for sample in samples}
        if quadrants != {"southwest", "northeast"}:
            raise AssertionError(f"unexpected synthetic quadrants: {sorted(quadrants)}")
        sample_path = write_samples(recording_dir, samples)
        sheet_path = output_path(recording_dir, CONTACT_SHEET_FILENAME)
        write_contact_sheet(sheet_path, review_frames)
        with Image.open(sheet_path) as sheet:
            sheet.verify()
        rows = [json.loads(line) for line in sample_path.read_text(encoding="utf-8").splitlines()]
        required = {"gsi_x", "gsi_y", "icon_x", "icon_y", "width", "height"}
        if len(rows) != 2 or any(not required.issubset(row) for row in rows):
            raise AssertionError("synthetic output is not in last_seen_transform_error input format")
        return {
            "evidence_class": "synthetic",
            "native_measurement": "NOT_RUN",
            "samples": len(rows),
            "quadrants": {name: sum(row["map_quadrant"] == name for row in rows) for name in (
                "northwest", "northeast", "southwest", "southeast"
            )},
            "frames_dropped_below_ncc": counts["frames_dropped_below_ncc"],
            "older_frames_without_own_hero": "read and skipped",
            "contact_sheet": "written and reopened",
        }


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("recording_folder", nargs="?", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.self_test:
            print(json.dumps(self_test(), indent=1))
            print("self-test passed (synthetic); native/live AC-5 measurement is NOT_RUN")
            return 0
        if args.recording_folder is None:
            parser.error("recording_folder is required unless --self-test is given")
        recording_dir = args.recording_folder.resolve(strict=True)
        if not recording_dir.is_dir():
            raise InputError("recording_folder is not a directory")
        calibration = load_calibration(DEFAULT_CALIBRATION)
        samples, counts, review_frames = evaluate_runs(recording_dir, calibration)
        samples_path = write_samples(recording_dir, samples)
        sheet_path = output_path(recording_dir, CONTACT_SHEET_FILENAME)
        try:
            write_contact_sheet(sheet_path, review_frames)
        except OSError as error:
            raise InputError(f"could not write contact sheet: {type(error).__name__}") from None
        quadrants = {
            name: sum(sample["map_quadrant"] == name for sample in samples)
            for name in ("northwest", "northeast", "southwest", "southeast")
        }
        print(json.dumps({
            "evidence_class": "recording_samples_pending_human_review",
            "calibration_id": calibration["id"],
            "counts": counts,
            "samples_per_quadrant": quadrants,
            "samples_file": str(samples_path),
            "contact_sheet": str(sheet_path),
            "transform_error_computed": False,
            "native_measurement": "NOT_RUN",
        }, indent=1))
        return 0 if samples else 1
    except (InputError, OSError) as error:
        print(f"last_seen_ac5_from_recording: {error}", file=sys.stderr)
        return 2
    except AssertionError as error:
        print(f"last_seen_ac5_from_recording self-test failed: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())

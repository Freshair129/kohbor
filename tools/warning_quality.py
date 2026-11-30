#!/usr/bin/env python3
"""Warning-quality scorer (S6-5; QUALITY-005). Standard library only.

Matches the risk warnings an app log emitted against independently labelled ground-truth threat
episodes, within the predefined +/-8 s attribution window (docs/quality/NFR.md "Vision and warning
quality"), and reports precision, recall and false alarms per session.

Inputs
------
App log: the JSON-lines log the desktop app writes (one object per line with ``ts``, ``level``,
``module``, ``event``, ``msg``, ``fields``, ``v``, ``commit``). Since 626cbc8e every risk event
occurrence writes one line with ``module == "capture_host"``, ``event`` in
``enemy_missing | risk_alert | risk_revision | risk_unavailable`` and ``fields`` holding
``meter``, ``game_clock_s``, ``gsi_age_ms``, ``visible``, ``baseline``. Other lines are ignored.

Label file (``kohbor.warning-labels/1``)::

    {
      "schema": "kohbor.warning-labels/1",
      "session_id": "local opaque id",
      "labelled_before_tuning": true,
      "annotators": ["a1"],
      "scored_window_s": [start_game_clock_s, end_game_clock_s],   # the labelled span
      "threats": [{"id": "t1", "t_s": 412.0, "actionable": true, "note": "..."}]
    }

``t_s`` is the game clock in seconds (the same base as ``game_clock_s``; negative before the horn).
Only ``actionable: true`` threats are recall targets; a death is not a label by itself.

Rules
-----
* Warnings counted are the events named by ``--warning-events`` (default ``risk_alert``, the
  high-danger warning). The engine already deduplicates; each logged line is one warning.
* Matching is one-to-one and greedy by smallest absolute time difference, ties to the earlier
  warning, within ``--window-s`` (default 8; the NFR window).
* A warning without a game clock cannot be attributed: it is reported as ``unattributed`` and
  counted as a false alarm (an unscorable warning is not silently dropped).
* False-safe calls need an explicit safe-assertion event (``--safe-events``); the app emits none
  today, so the count is reported as null with a reason instead of 0.
* Ratios with an empty denominator are null, never 0 or 1.

The scorer never issues an evidence PASS. ``status`` is NOT_RUN when an input is missing, otherwise
INDETERMINATE with per-threshold comparisons; acceptance needs labelled real sessions and a
benchmark receipt bound to a source revision and artifact hash.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any, Iterable

LABEL_SCHEMA = "kohbor.warning-labels/1"
RISK_EVENTS = ("enemy_missing", "risk_alert", "risk_revision", "risk_unavailable")
WINDOW_S = 8.0
# NFR thresholds, quoted for comparison only; this tool never changes or applies them as a PASS.
MAX_FALSE_ALARMS_PER_30_MIN = 1.0
MIN_RECALL = 0.90
MAX_FALSE_SAFE = 0


class InputError(ValueError):
    """A malformed input file."""


def read_log_warnings(lines: Iterable[str]) -> list[dict[str, Any]]:
    """Returns every risk event line of the app log, in file order."""
    found: list[dict[str, Any]] = []
    for number, raw in enumerate(lines, start=1):
        raw = raw.strip()
        if not raw:
            continue
        try:
            entry = json.loads(raw)
        except json.JSONDecodeError:
            continue  # other writers and truncated rotation tails are not risk lines
        if not isinstance(entry, dict) or entry.get("module") != "capture_host" or entry.get("event") not in RISK_EVENTS:
            continue
        fields = entry.get("fields") if isinstance(entry.get("fields"), dict) else {}
        clock = fields.get("game_clock_s")
        found.append({
            "line": number,
            "event": entry["event"],
            "t_s": float(clock) if isinstance(clock, (int, float)) and not isinstance(clock, bool) else None,
            "meter": fields.get("meter"),
            "commit": entry.get("commit"),
        })
    return found


def read_labels(data: Any) -> dict[str, Any]:
    if not isinstance(data, dict) or data.get("schema") != LABEL_SCHEMA:
        raise InputError(f"label file must have schema {LABEL_SCHEMA!r}")
    threats = data.get("threats")
    if not isinstance(threats, list):
        raise InputError("label file needs a 'threats' list")
    window = data.get("scored_window_s")
    if not (isinstance(window, list) and len(window) == 2 and all(isinstance(v, (int, float)) for v in window) and window[1] > window[0]):
        raise InputError("scored_window_s must be [start, end] game-clock seconds with end > start")
    ids = set()
    for threat in threats:
        if not isinstance(threat, dict) or not isinstance(threat.get("t_s"), (int, float)) or not isinstance(threat.get("actionable"), bool):
            raise InputError("each threat needs numeric t_s and boolean actionable")
        if threat.get("id") in ids:
            raise InputError(f"duplicate threat id {threat.get('id')!r}")
        ids.add(threat.get("id"))
    return data


def match_one_to_one(warnings: list[float], targets: list[float], window_s: float) -> list[tuple[int, int]]:
    """Greedy one-to-one matching by smallest |dt| within the window. Returns (warning, target) index pairs."""
    candidates = sorted(
        (abs(w - t), wi, ti)
        for wi, w in enumerate(warnings)
        for ti, t in enumerate(targets)
        if abs(w - t) <= window_s
    )
    used_w: set[int] = set()
    used_t: set[int] = set()
    pairs: list[tuple[int, int]] = []
    for _, wi, ti in candidates:
        if wi in used_w or ti in used_t:
            continue
        used_w.add(wi)
        used_t.add(ti)
        pairs.append((wi, ti))
    return sorted(pairs)


def ratio(numerator: int, denominator: int) -> float | None:
    return None if denominator == 0 else numerator / denominator


def score_session(log_lines: Iterable[str], labels: dict[str, Any], *, warning_events: tuple[str, ...] = ("risk_alert",),
                  safe_events: tuple[str, ...] = (), window_s: float = WINDOW_S) -> dict[str, Any]:
    start, end = labels["scored_window_s"]
    every = read_log_warnings(log_lines)
    in_scope = [w for w in every if w["event"] in warning_events]
    unattributed = [w for w in in_scope if w["t_s"] is None]
    timed = [w for w in in_scope if w["t_s"] is not None and start - window_s <= w["t_s"] <= end + window_s]
    actionable = [t for t in labels["threats"] if t["actionable"]]
    pairs = match_one_to_one([w["t_s"] for w in timed], [float(t["t_s"]) for t in actionable], window_s)
    matched_w = {wi for wi, _ in pairs}
    matched_t = {ti for _, ti in pairs}
    true_positive = len(pairs)
    false_alarms = (len(timed) - len(matched_w)) + len(unattributed)
    missed = len(actionable) - len(matched_t)
    duration_s = float(end - start)
    per_30 = false_alarms / duration_s * 1800.0

    if safe_events:
        safe = [w for w in every if w["event"] in safe_events and w["t_s"] is not None]
        false_safe: int | None = sum(
            1 for s in safe if any(abs(s["t_s"] - float(t["t_s"])) <= window_s for t in actionable)
        )
        false_safe_reason = None
    else:
        false_safe, false_safe_reason = None, "no safe-assertion event is configured; the app emits none today"

    recall = ratio(true_positive, len(actionable))
    return {
        "session_id": labels.get("session_id"),
        "labelled_before_tuning": labels.get("labelled_before_tuning") is True,
        "window_s": window_s,
        "scored_duration_s": duration_s,
        "warning_events": list(warning_events),
        "warnings": len(timed) + len(unattributed),
        "unattributed_warnings": len(unattributed),
        "actionable_threats": len(actionable),
        "true_positives": true_positive,
        "false_alarms": false_alarms,
        "missed_threats": missed,
        "precision": ratio(true_positive, len(timed) + len(unattributed)),
        "recall": recall,
        "false_alarms_per_30_min": per_30,
        "false_safe": false_safe,
        "false_safe_reason": false_safe_reason,
        "matches": [
            {"warning_line": timed[wi]["line"], "warning_t_s": timed[wi]["t_s"], "threat_id": actionable[ti].get("id"),
             "threat_t_s": float(actionable[ti]["t_s"])}
            for wi, ti in pairs
        ],
        "commits": sorted({w["commit"] for w in in_scope if isinstance(w["commit"], str)}),
    }


def threshold_checks(session: dict[str, Any]) -> dict[str, bool | None]:
    recall = session["recall"]
    return {
        "false_alarms_per_30_min_le_1": session["false_alarms_per_30_min"] <= MAX_FALSE_ALARMS_PER_30_MIN,
        "recall_ge_0_90": None if recall is None else recall >= MIN_RECALL,
        "false_safe_eq_0": None if session["false_safe"] is None else session["false_safe"] <= MAX_FALSE_SAFE,
    }


def run(sessions: list[tuple[Path, Path]], **options: Any) -> dict[str, Any]:
    if not sessions:
        return {"status": "NOT_RUN", "reason": "no labelled session was given", "sessions": []}
    missing = [str(path) for pair in sessions for path in pair if not path.is_file()]
    if missing:
        return {"status": "NOT_RUN", "reason": "input file missing", "missing": missing, "sessions": []}
    results = []
    for log_path, label_path in sessions:
        labels = read_labels(json.loads(label_path.read_text(encoding="utf-8")))
        with log_path.open(encoding="utf-8", errors="replace") as handle:
            session = score_session(handle, labels, **options)
        session["checks"] = threshold_checks(session)
        session["log"] = str(log_path)
        session["labels"] = str(label_path)
        results.append(session)
    notes = ["the scorer never issues PASS; each session is reported on its own so a pooled figure cannot hide one"]
    if any(not s["labelled_before_tuning"] for s in results):
        notes.append("a label file does not state labelled_before_tuning: true")
    return {"status": "INDETERMINATE", "sessions": results, "notes": notes}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--session", nargs=2, action="append", metavar=("LOG", "LABELS"), default=[],
                        help="an app log (JSON lines) and its label file; repeat per session")
    parser.add_argument("--warning-events", default="risk_alert", help="comma-separated risk events scored as warnings")
    parser.add_argument("--safe-events", default="", help="comma-separated events that assert safety (none by default)")
    parser.add_argument("--window-s", type=float, default=WINDOW_S)
    args = parser.parse_args(argv)
    split = lambda text: tuple(item for item in (part.strip() for part in text.split(",")) if item)  # noqa: E731
    unknown = [e for e in split(args.warning_events) + split(args.safe_events) if e not in RISK_EVENTS]
    if unknown:
        parser.error(f"unknown risk event(s): {', '.join(unknown)}")
    try:
        report = run([(Path(a), Path(b)) for a, b in args.session], warning_events=split(args.warning_events),
                     safe_events=split(args.safe_events), window_s=args.window_s)
    except (InputError, json.JSONDecodeError) as error:
        print(json.dumps({"status": "NOT_RUN", "reason": f"invalid input: {error}"}, indent=2))
        return 2
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report["status"] != "NOT_RUN" else 1


if __name__ == "__main__":
    sys.exit(main())

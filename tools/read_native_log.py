#!/usr/bin/env python3
"""Read a Kohbor app log (JSON lines) after a native session and print the evidence the new log lines give.

Read-only. It never writes to the log directory and does not decide pass or fail: it lists what the lines say and
flags what is odd (unpaired, redacted, over the rate cap). The bound definitions and thresholds belong to the owner.

Usage:
  python read_native_log.py                 newest log in %APPDATA%\\io.github.freshair129.kohbor\\logs
  python read_native_log.py --file PATH     one log file
  python read_native_log.py --dir DIR       newest log in DIR
  python read_native_log.py --since 2026-12-14T09:30:00Z   only lines at or after this UTC time
  python read_native_log.py --md OUT.md     also write the report as Markdown
  python read_native_log.py --json OUT.json also write the parsed result as JSON

--since accepts ISO-8601 timestamps with fractional seconds and explicit UTC offsets.
"""
import argparse
import json
import os
import statistics
import sys
from datetime import datetime, timezone
from pathlib import Path

DEFAULT_DIR = Path(os.environ.get("APPDATA", "")) / "io.github.freshair129.kohbor" / "logs"

# The 13 renderer event names (module "ui", event "frontend", msg and fields.ui_event hold the name).
UI_EVENTS = [
    ("dialog.escape", "G1-07"),
    ("control.route", "G1-06"),
    ("second_monitor.setting", "G2-02"),
    ("second_monitor.layout", "G2-03, G2-05, G2-10"),
    ("second_monitor.roster", "G2-04"),
    ("map.objective", "G2-06"),
    ("map.field", "G2-07"),
    ("draft.board", "G2-08"),
    ("agent.orb", "G2-09"),
    ("orb.slots", "G3-13"),
    ("orb.keyboard", "G3-14"),
    ("objective.lead_time", "G6-08"),
    ("layout.clamp", "G6-12"),
]
APPLY_START_FIELDS = {"request_id", "slot", "target"}
APPLY_DONE_FIELDS = {"request_id", "slot", "target", "outcome", "reason", "elapsed_ms", "sessions"}
REDACTED = "[redacted]"


def newest_log(directory: Path):
    logs = sorted(directory.glob("kohbor-*.log"), key=lambda p: p.stat().st_mtime, reverse=True)
    return logs[0] if logs else None


def parse_timestamp(value):
    """Return an ISO-8601 instant, treating timestamps without offsets as UTC."""
    if not isinstance(value, str):
        return None
    normalized = value[:-1] + "+00:00" if value.endswith("Z") else value
    try:
        parsed = datetime.fromisoformat(normalized)
    except ValueError:
        return None
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed.astimezone(timezone.utc)


def load(path: Path, since):
    rows, bad, no_timestamp = [], 0, 0
    with path.open(encoding="utf-8-sig", errors="replace") as handle:
        for number, line in enumerate(handle, 1):
            line = line.strip()
            if not line:
                continue
            try:
                row = json.loads(line)
            except ValueError:
                bad += 1
                continue
            if not isinstance(row, dict):
                bad += 1
                continue
            if since is not None:
                timestamp = parse_timestamp(row.get("ts"))
                if timestamp is None:
                    no_timestamp += 1
                    continue
                if timestamp < since:
                    continue
            row["_line"] = number
            rows.append(row)
    return rows, bad, no_timestamp


def fields_of(row):
    value = row.get("fields")
    return value if isinstance(value, dict) else {}


def has_redaction(row):
    if REDACTED in str(row.get("msg", "")):
        return True
    for key, value in fields_of(row).items():
        if (isinstance(key, str) and REDACTED in key) or (isinstance(value, str) and REDACTED in value):
            return True
    return False


def short(fields, skip=()):
    parts = [f"{k}={fields[k]}" for k in fields if k not in skip]
    return " ".join(parts)


def apply_section(rows, out):
    starts, dones, problems = {}, {}, []
    for row in rows:
        if row.get("module") != "mixer" or row.get("event") not in ("apply_start", "apply_done"):
            continue
        fields = fields_of(row)
        request_id = fields.get("request_id")
        allowed = APPLY_START_FIELDS if row["event"] == "apply_start" else APPLY_DONE_FIELDS
        extra = sorted(set(fields) - allowed)
        missing = sorted(allowed - set(fields))
        if extra:
            problems.append(f"line {row['_line']} {row['event']}: fields outside the allowed list: {extra}")
        if missing:
            problems.append(f"line {row['_line']} {row['event']}: missing fields: {missing}")
        if not (isinstance(request_id, int) and not isinstance(request_id, bool)) and not isinstance(request_id, str):
            problems.append(f"line {row['_line']} {row['event']}: request_id is missing or not a whole number or text")
            continue
        bucket = starts if row["event"] == "apply_start" else dones
        if request_id in bucket:
            problems.append(f"line {row['_line']} {row['event']}: duplicate request_id {request_id}")
        bucket[request_id] = row
    out.append("## Mixer apply pairs (G4-02, G4-10)")
    if not starts and not dones:
        out.append("No apply_start or apply_done lines found.")
        return {"pairs": [], "problems": problems}
    pairs = []
    for request_id in sorted(set(starts) | set(dones), key=lambda x: (0, x) if isinstance(x, int) else (1, x) if isinstance(x, str) else (2, "")):
        start, done = starts.get(request_id), dones.get(request_id)
        f = fields_of(done) if done else {}
        pairs.append({
            "request_id": request_id,
            "slot": fields_of(start or done).get("slot"),
            "target": fields_of(start or done).get("target"),
            "outcome": f.get("outcome"),
            "reason": f.get("reason"),
            "elapsed_ms": f.get("elapsed_ms"),
            "sessions": f.get("sessions"),
            "start_ts": start.get("ts") if start else None,
            "done_ts": done.get("ts") if done else None,
            "paired": bool(start and done),
        })
    out.append("| request_id | slot | target | outcome | reason | elapsed_ms | sessions | start (UTC) | paired |")
    out.append("| --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    for p in pairs:
        out.append(
            f"| {p['request_id']} | {p['slot']} | {p['target']} | {p['outcome']} | {p['reason']} | "
            f"{p['elapsed_ms']} | {p['sessions']} | {p['start_ts']} | {'yes' if p['paired'] else 'NO'} |"
        )
    unpaired = [p for p in pairs if not p["paired"]]
    for p in unpaired:
        which = "apply_done without apply_start" if p["start_ts"] is None else "apply_start without apply_done"
        problems.append(f"request_id {p['request_id']}: {which}")
    times = [p["elapsed_ms"] for p in pairs if isinstance(p["elapsed_ms"], (int, float))]
    out.append("")
    out.append(f"Applies: {len(pairs)}; paired: {len(pairs) - len(unpaired)}; "
               f"failed: {sum(1 for p in pairs if p['outcome'] == 'failed')}.")
    if times:
        ordered = sorted(times)
        p95 = ordered[min(len(ordered) - 1, int(0.95 * len(ordered)))]
        out.append(f"elapsed_ms (host call to Core Audio only): min {min(times)}, median {statistics.median(times)}, "
                   f"p95 {p95}, max {max(times)}; above 100 ms: {sum(1 for t in times if t > 100)} "
                   "(informational: whether the 100 ms bound is the call or the whole click path is the owner's definition).")
    return {"pairs": pairs, "problems": problems}


def ui_section(rows, out):
    out.append("## Renderer events (module ui)")
    ui_rows = [r for r in rows if r.get("module") == "ui" and r.get("event") == "frontend"]
    by_name = {}
    redacted = []
    problems = []
    for row in ui_rows:
        fields = fields_of(row)
        raw_name = fields.get("ui_event")
        name = raw_name if raw_name is not None and not isinstance(raw_name, str) else (raw_name or row.get("msg"))
        if has_redaction(row):
            redacted.append(row["_line"])
        if not isinstance(name, str):
            problems.append(f"line {row['_line']}: ui event name is not text")
            continue
        by_name.setdefault(name, []).append(row)
    out.append("| ui_event | steps | lines |")
    out.append("| --- | --- | --- |")
    for name, steps in UI_EVENTS:
        out.append(f"| {name} | {steps} | {len(by_name.get(name, []))}{'' if by_name.get(name) else ' (not seen)'} |")
    unknown = sorted(k for k in by_name if k not in {n for n, _ in UI_EVENTS} and k != "ui.log_dropped")
    if unknown:
        out.append(f"Other ui events seen: {unknown}")
    dropped = by_name.get("ui.log_dropped", [])
    total_dropped = 0
    for row in dropped:
        count = fields_of(row).get("dropped")
        if isinstance(count, int) and not isinstance(count, bool):
            total_dropped += count
        else:
            problems.append(f"line {row['_line']}: ui.log_dropped has no usable dropped count")
    out.append("")
    out.append(f"ui.log_dropped lines: {len(dropped)}, lines the renderer dropped to stay under its cap: {total_dropped}.")
    limited = [r for r in rows if r.get("module") == "logging" and r.get("event") == "frontend_rate_limited"]
    out.append(f"Host renderer rate-limit warnings: {len(limited)}.")
    if redacted:
        problems.append(f"ui lines containing {REDACTED} (name or value was redacted by the host): lines {redacted[:20]}")
    if limited:
        problems.append("the host rate limit (20 renderer lines per second) was hit; some lines may be missing")
    if total_dropped:
        problems.append(f"{total_dropped} renderer lines were dropped by the app cap (see ui.log_dropped)")
    for name in ("second_monitor.layout", "dialog.escape", "orb.keyboard", "layout.clamp"):
        if name in by_name:
            out.append("")
            out.append(f"### {name}")
            for row in by_name[name]:
                out.append(f"- {row.get('ts')} {short(fields_of(row), skip=('ui_event',))}")
    return {"counts": {k: len(v) for k, v in by_name.items()}, "problems": problems}


def probe_section(rows, out):
    out.append("## Window and monitor probes (Lab/debug builds)")
    wanted = [r for r in rows if r.get("module") == "windowstyle"
              and r.get("event") in ("monitor_snapshot", "monitor_snapshot_failed")]
    if not wanted:
        out.append("No windowstyle monitor lines found (a release build or an old exe writes none).")
        return {"monitor_lines": 0}
    for row in wanted:
        out.append(f"- {row.get('ts')} {row.get('event')} {short(fields_of(row))}")
    return {"monitor_lines": len(wanted)}


def mixer_section(rows, out):
    out.append("## Other mixer lines")
    counts = {}
    for row in rows:
        event = row.get("event")
        if row.get("module") == "mixer" and isinstance(event, str) and event not in ("apply_start", "apply_done"):
            counts[event] = counts.get(event, 0) + 1
    if not counts:
        out.append("None.")
    for event, count in sorted(counts.items()):
        out.append(f"- {event}: {count}")
    return {"counts": counts}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--file")
    parser.add_argument("--dir")
    parser.add_argument("--since")
    parser.add_argument("--md")
    parser.add_argument("--json")
    args = parser.parse_args()
    since = None
    if args.since is not None:
        since = parse_timestamp(args.since)
        if since is None:
            print("Invalid --since value: expected an ISO-8601 timestamp.", file=sys.stderr)
            return 2
    for output in (args.md, args.json):
        if output and not Path(output).parent.is_dir():
            print(f"Output parent folder does not exist: {Path(output).parent}", file=sys.stderr)
            return 2
    path = Path(args.file) if args.file else newest_log(Path(args.dir) if args.dir else DEFAULT_DIR)
    if not path or not path.is_file():
        print("No log file found. Use --file or --dir.", file=sys.stderr)
        return 2
    for output in (args.md, args.json):
        if output:
            output_path = Path(output)
            same_file = (os.path.samefile(output_path, path) if output_path.exists()
                         else output_path.resolve() == path.resolve())
            if same_file:
                print("An output path cannot be the log file.", file=sys.stderr)
                return 2
    rows, bad, no_timestamp = load(path, since)
    header = f"Lines read: {len(rows)}; unreadable lines: {bad}"
    if since is not None and no_timestamp:
        header += f"; lines without a usable timestamp skipped by --since: {no_timestamp}"
    out = [f"# Native log report", "", f"File: {path}", header]
    if rows:
        out.append(f"First: {rows[0].get('ts')}; last: {rows[-1].get('ts')}; build: {rows[0].get('v')} {rows[0].get('commit')}")
    out.append("")
    apply = apply_section(rows, out)
    out.append("")
    ui = ui_section(rows, out)
    out.append("")
    probe = probe_section(rows, out)
    out.append("")
    mixer = mixer_section(rows, out)
    problems = apply["problems"] + ui["problems"]
    out.append("")
    out.append("## Findings to look at")
    out.extend([f"- {p}" for p in problems] or ["- None found by this script."])
    out.append("")
    out.append("This report lists what the log says. It does not decide pass or fail and it is not native acceptance.")
    text = "\n".join(out)
    print(text)
    if args.md:
        Path(args.md).write_text(text + "\n", encoding="utf-8")
    if args.json:
        Path(args.json).write_text(json.dumps(
            {"file": str(path), "apply": apply, "ui": ui, "probe": probe, "mixer": mixer},
            ensure_ascii=False, indent=2), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Publish gate and diff report for the enemy-timer cooldown tables (``cooldowns-bNNNN.numbers.json``).

Standard library only; runs under ``python -I -B``. Reads files, writes only the ``--out`` report files. No network.

  python -I -B tools/gamedata/check_cooldown_tables.py check [DIR_OR_FILE ...] [--json] [--fail-on-warning]
  python -I -B tools/gamedata/check_cooldown_tables.py diff OLD.json NEW.json [--json] [--out PATH_WITHOUT_EXT]

``check`` validates every table (default: the bundled ``apps/desktop/src/assets/game-data/7.42`` folder). Exit 1 when
any table has an ERROR (or a WARNING with ``--fail-on-warning``), else 0. ``diff`` prints a markdown report to stdout
(``--json`` for JSON); ``--out P`` writes ``P.md`` and ``P.json`` instead.

Evidence class: source checks over the table files. A pass says the file is well formed and plausible; it does not say
the numbers match the game (that needs a native read of the same build) or that Kohbor may redistribute them (Q1).
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from pathlib import Path

SCHEMA = "kohbor.enemy-timer-cooldowns/1"
PROFILE = "numbers"
FILE_RE = re.compile(r"^cooldowns-b(\d+)\.numbers\.json$")
HERO_ID_RE = re.compile(r"^npc_dota_hero_[a-z0-9_]+$")
# Same rule as enemy_timers.rs `ult_icon` filter: an ability id outside it loses its icon in the app.
ABILITY_ID_RE = re.compile(r"^[a-z0-9_]{1,64}$")
STATUSES = {"known", "unknown"}
HERO_KEYS = {"hero_id", "ultimate", "bkb", "tp", "source"}
TOP_KEYS = {"schema", "profile", "build", "patch", "source", "sources", "heroes"}
# The most bytes a numbers file may have to be delivered (MAX_NUMBERS_BYTES in crates/kohbor-gamedata; a governance
# test keeps the two equal). A larger table is rejected by the app, so it must not pass the publish gate.
DELIVERY_MAX_BYTES = 256 * 1024
ULT_LEVELS = 3

# Entries the extractor reads from scripts/npc/heroes that are not draftable heroes. Reported, not rejected: the app
# looks heroes up by the GSI hero name, so these rows are inert, but they inflate the hero count.
NON_PLAYABLE_HERO_IDS = {"npc_dota_hero_base", "npc_dota_hero_target_dummy"}

# Plausibility bands (seconds). These are Kohbor's sanity bands, not Valve facts: a value outside its band is a
# WARNING for the reviewer, because it is more likely a parser slip (wrong key, a duration or charge-restore time read
# as a cooldown, a list misread) than a balance change. A reviewer who accepts such a value says so in the diff review.
# - BKB: every table so far (builds 7014-7022) reads 95 s; BKB has stayed within tens of seconds of that for many
#   patches. 50-150 s leaves room for a balance change and still catches a duration (single-digit) or a ms value.
BKB_PLAUSIBLE_S = (50.0, 150.0)
# - TP scroll: every table so far reads 80 s. 40-150 s, same reasoning as BKB.
TP_PLAUSIBLE_S = (40.0, 150.0)
# - Ultimate: real ultimates in 7.42 range from a few seconds (Invoker's Invoke, Tinker's Rearm) to 180 s
#   (Enigma, Wraith King). Below 2 s the number is a toggle or a charge-restore time, not a timer worth starting; above
#   300 s nothing in recent patches comes close.
ULT_PLAUSIBLE_S = (2.0, 300.0)


def is_number(value) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def table_files(paths: list[Path]) -> list[Path]:
    out: list[Path] = []
    for path in paths:
        if path.is_dir():
            out.extend(sorted(p for p in path.iterdir() if FILE_RE.match(p.name)))
        else:
            out.append(path)
    return sorted(out, key=lambda p: (int(FILE_RE.match(p.name).group(1)) if FILE_RE.match(p.name) else 0, p.name))


class Findings:
    def __init__(self) -> None:
        self.errors: list[str] = []
        self.warnings: list[str] = []

    def error(self, where: str, message: str) -> None:
        self.errors.append(f"{where}: {message}")

    def warn(self, where: str, message: str) -> None:
        self.warnings.append(f"{where}: {message}")


def check_seconds(f: Findings, where: str, values: list, band: tuple[float, float]) -> bool:
    """Known numbers: finite, > 0 (zero is never a stand-in for unknown) -> else ERROR; outside the band or not whole ->
    one WARNING each for the whole list. Returns True when every value is a finite number."""
    ok = True
    for value in values:
        if not is_number(value):
            f.error(where, f"known value is not a number: {value!r}")
            ok = False
        elif not math.isfinite(value):
            f.error(where, f"known value is not finite: {value!r}")
            ok = False
        elif value < 0:
            f.error(where, f"negative seconds: {value}")
        elif value == 0:
            f.error(where, "zero seconds on a known value (zero must not stand in for unknown)")
    if not ok:
        return False
    shown = "/".join(f"{v:g}" for v in values)
    if any(v > 0 and not band[0] <= v <= band[1] for v in values):
        f.warn(where, f"{shown} s outside the plausible band {band[0]:g}-{band[1]:g} s")
    if any(float(v) != int(v) for v in values):
        f.warn(where, f"{shown} s not whole: the app (enemy_timers.rs whole_seconds) reads it as unknown")
    return True


def check_slot(f: Findings, where: str, slot, kind: str) -> str | None:
    """Validate a status object; return its status or None when malformed."""
    if not isinstance(slot, dict):
        f.error(where, f"{kind} is not an object")
        return None
    status = slot.get("status")
    if status not in STATUSES:
        f.error(where, f"{kind}.status {status!r} not in {sorted(STATUSES)}")
        return None
    if status == "unknown":
        if not isinstance(slot.get("reason"), str) or not slot["reason"]:
            f.error(where, f"{kind} is unknown without a reason")
        stray = {"seconds", "seconds_by_level"} & set(slot)
        if stray:
            f.error(where, f"{kind} is unknown but carries {sorted(stray)} (unknown must stay unknown)")
        return status
    if kind == "ultimate":
        levels = slot.get("seconds_by_level")
        if not isinstance(levels, list) or len(levels) != ULT_LEVELS:
            f.error(where, f"ultimate.seconds_by_level must be a list of {ULT_LEVELS}: {levels!r}")
        elif check_seconds(f, f"{where} ultimate", levels, ULT_PLAUSIBLE_S):
            if any(levels[i] < levels[i + 1] for i in range(ULT_LEVELS - 1)):
                f.error(where, f"ultimate cooldown rises with level: {levels}")
        ability = slot.get("ability_id")
        if not isinstance(ability, str) or not ABILITY_ID_RE.match(ability):
            f.warn(where, f"ultimate.ability_id {ability!r} does not match {ABILITY_ID_RE.pattern}: the app shows no icon")
    else:
        band = BKB_PLAUSIBLE_S if kind == "bkb" else TP_PLAUSIBLE_S
        check_seconds(f, f"{where} {kind}", [slot.get("seconds")], band)
    return status


def check_table(path: Path) -> dict:
    """Validate one table. Returns {file, build, errors, warnings, counts, hero_count}."""
    f = Findings()
    name = path.name
    report = {"file": name, "build": None, "hero_count": 0, "counts": {}, "errors": f.errors, "warnings": f.warnings}
    match = FILE_RE.match(name)
    if not match:
        f.error(name, "file name is not cooldowns-b<build>.numbers.json")
    try:
        raw = path.read_bytes()
        if b"\r\n" in raw:
            f.warn(name, "CRLF line endings: the repository's .gitattributes (eol=lf) changes these bytes on commit, "
                         "so a hash taken now will not match the shipped file; index from a clean checkout")
        doc = json.loads(raw.decode("utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        f.error(name, f"unreadable JSON: {exc}")
        return report
    if len(raw) > DELIVERY_MAX_BYTES:
        f.error(name, f"{len(raw)} bytes is over the {DELIVERY_MAX_BYTES}-byte delivery cap; the app would reject it "
                      "(fold the per-hero source lists with tools/gamedata/slim_cooldown_table.py)")
    if not isinstance(doc, dict):
        f.error(name, "top level is not an object")
        return report
    if doc.get("schema") != SCHEMA:
        f.error(name, f"schema {doc.get('schema')!r} != {SCHEMA!r}")
    if doc.get("profile") != PROFILE:
        f.error(name, f"profile {doc.get('profile')!r} != {PROFILE!r}")
    build = doc.get("build")
    if not isinstance(build, int) or isinstance(build, bool) or build <= 0:
        f.error(name, f"build {build!r} is not a positive integer")
    elif match and int(match.group(1)) != build:
        f.error(name, f"build {build} does not match the file name")
    report["build"] = build if isinstance(build, int) else None
    if not isinstance(doc.get("patch"), str) or not doc.get("patch"):
        f.error(name, "patch label missing")
    elif path.parent.name != doc["patch"] and path.parent.name.count(".") == 1:
        f.warn(name, f"patch {doc['patch']!r} differs from its folder {path.parent.name!r}")
    extra = set(doc) - TOP_KEYS
    if extra:
        f.warn(name, f"unexpected top-level keys {sorted(extra)}")
    sources = doc.get("sources")
    if sources is not None and (not isinstance(sources, list) or not all(isinstance(s, str) for s in sources)):
        f.error(name, "sources is not a list of strings")
    heroes = doc.get("heroes")
    if not isinstance(heroes, list) or not heroes:
        f.error(name, "heroes is not a non-empty list")
        return report
    seen: set[str] = set()
    counts = {f"{kind}_{status}": 0 for kind in ("ultimate", "bkb", "tp") for status in sorted(STATUSES)}
    for index, hero in enumerate(heroes):
        where = f"{name} heroes[{index}]"
        if not isinstance(hero, dict):
            f.error(where, "hero row is not an object")
            continue
        hero_id = hero.get("hero_id")
        if not isinstance(hero_id, str) or not HERO_ID_RE.match(hero_id):
            f.error(where, f"hero_id {hero_id!r} does not match {HERO_ID_RE.pattern}")
        else:
            where = f"{name} {hero_id}"
            if hero_id in seen:
                f.error(where, "duplicate hero_id")
            seen.add(hero_id)
            if hero_id in NON_PLAYABLE_HERO_IDS:
                f.warn(where, "not a draftable hero (inert row)")
        missing = {"hero_id", "ultimate", "bkb", "tp"} - set(hero)
        if missing:
            f.error(where, f"missing fields {sorted(missing)}")
        extra = set(hero) - HERO_KEYS
        if extra:
            f.warn(where, f"unexpected fields {sorted(extra)}")
        source = hero.get("source")
        if source is not None and (not isinstance(source, list) or not all(isinstance(s, str) for s in source)):
            f.error(where, "source is not a list of strings")
        for kind in ("ultimate", "bkb", "tp"):
            if kind in hero:
                status = check_slot(f, where, hero[kind], kind)
                if status:
                    counts[f"{kind}_{status}"] += 1
    report["hero_count"] = len(heroes)
    report["counts"] = counts
    return report


def check_sequence(reports: list[dict]) -> list[str]:
    """Across builds in ascending order: a fall in known values is a WARNING (DESIGN 5.6 'rise in unknown')."""
    warnings = []
    ordered = [r for r in reports if isinstance(r["build"], int) and r["counts"]]
    for prev, cur in zip(ordered, ordered[1:]):
        for kind in ("ultimate", "bkb", "tp"):
            before, after = prev["counts"][f"{kind}_unknown"], cur["counts"][f"{kind}_unknown"]
            if after > before:
                warnings.append(f"{cur['file']}: {kind} unknown rose {before} -> {after} since build {prev['build']}")
    return warnings


# ---------------------------------------------------------------- diff

def _slot_value(slot) -> dict:
    if not isinstance(slot, dict):
        return {"status": "missing"}
    out = {"status": slot.get("status")}
    for key in ("seconds", "seconds_by_level", "ability_id", "reason"):
        if key in slot:
            out[key] = slot[key]
    return out


def _render(value: dict) -> str:
    if value.get("status") == "known":
        if "seconds_by_level" in value:
            nums = "/".join(f"{v:g}" if is_number(v) else repr(v) for v in value["seconds_by_level"])
            return f"{nums} ({value.get('ability_id')})"
        return f"{value['seconds']:g}" if is_number(value.get("seconds")) else repr(value.get("seconds"))
    return f"unknown ({value.get('reason', value.get('status'))})"


def diff_tables(old_path: Path, new_path: Path) -> dict:
    old = json.loads(old_path.read_bytes().decode("utf-8"))
    new = json.loads(new_path.read_bytes().decode("utf-8"))
    old_h = {h["hero_id"]: h for h in old.get("heroes", []) if isinstance(h, dict) and "hero_id" in h}
    new_h = {h["hero_id"]: h for h in new.get("heroes", []) if isinstance(h, dict) and "hero_id" in h}
    changed = []
    for hero_id in sorted(set(old_h) & set(new_h)):
        fields = {}
        for kind in ("ultimate", "bkb", "tp"):
            a, b = _slot_value(old_h[hero_id].get(kind)), _slot_value(new_h[hero_id].get(kind))
            if a != b:
                fields[kind] = {"old": a, "new": b}
        if fields:
            changed.append({"hero_id": hero_id, "changes": fields})
    by_kind = {k: sum(1 for c in changed if k in c["changes"]) for k in ("ultimate", "bkb", "tp")}
    return {
        "schema": "kohbor.cooldown-table-diff/1",
        "old": {"file": old_path.name, "build": old.get("build"), "hero_count": len(old_h)},
        "new": {"file": new_path.name, "build": new.get("build"), "hero_count": len(new_h)},
        "added": [{"hero_id": h, "ultimate": _slot_value(new_h[h].get("ultimate")), "bkb": _slot_value(new_h[h].get("bkb")),
                   "tp": _slot_value(new_h[h].get("tp"))} for h in sorted(set(new_h) - set(old_h))],
        "removed": sorted(set(old_h) - set(new_h)),
        "changed": changed,
        "summary": {"added": len(set(new_h) - set(old_h)), "removed": len(set(old_h) - set(new_h)),
                    "changed_heroes": len(changed), "changed_by_field": by_kind},
        "evidence_class": "source (table files only; not checked against the game or patch notes)",
    }


def diff_markdown(d: dict) -> str:
    s = d["summary"]
    lines = [
        f"# Cooldown table diff: build {d['old']['build']} -> {d['new']['build']}",
        "",
        f"Files: `{d['old']['file']}` ({d['old']['hero_count']} rows) -> `{d['new']['file']}` ({d['new']['hero_count']} rows).",
        f"Generated by `tools/gamedata/check_cooldown_tables.py diff`. Evidence class: {d['evidence_class']}.",
        "",
        f"**Summary:** {s['added']} added, {s['removed']} removed, {s['changed_heroes']} heroes changed "
        f"(ultimate {s['changed_by_field']['ultimate']}, BKB {s['changed_by_field']['bkb']}, TP {s['changed_by_field']['tp']}).",
        "",
    ]
    if d["added"]:
        lines += ["## Added", "", "| hero | ultimate | BKB | TP |", "|---|---|---|---|"]
        lines += [f"| {a['hero_id']} | {_render(a['ultimate'])} | {_render(a['bkb'])} | {_render(a['tp'])} |" for a in d["added"]]
        lines.append("")
    if d["removed"]:
        lines += ["## Removed", ""] + [f"- {h}" for h in d["removed"]] + [""]
    if d["changed"]:
        lines += ["## Changed", "", "| hero | field | old | new |", "|---|---|---|---|"]
        for c in d["changed"]:
            for kind, v in c["changes"].items():
                lines.append(f"| {c['hero_id']} | {kind} | {_render(v['old'])} | {_render(v['new'])} |")
        lines.append("")
    if not (d["added"] or d["removed"] or d["changed"]):
        lines += ["No hero row differs in ultimate, BKB or TP.", ""]
    lines += ["Reviewer: confirm each change against the patch notes before the table is accepted (DESIGN 5.6).", ""]
    return "\n".join(lines)


# ---------------------------------------------------------------- CLI

def default_dir() -> Path:
    return Path(__file__).resolve().parents[2] / "apps/desktop/src/assets/game-data/7.42"


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check")
    c.add_argument("paths", nargs="*", type=Path)
    c.add_argument("--json", action="store_true")
    c.add_argument("--fail-on-warning", action="store_true")
    d = sub.add_parser("diff")
    d.add_argument("old", type=Path)
    d.add_argument("new", type=Path)
    d.add_argument("--json", action="store_true")
    d.add_argument("--out", type=Path, help="write <out>.md and <out>.json instead of printing")
    args = parser.parse_args(argv)

    if args.cmd == "diff":
        result = diff_tables(args.old, args.new)
        md = diff_markdown(result)
        if args.out:
            base = args.out.with_suffix("") if args.out.suffix in (".md", ".json") else args.out
            base.parent.mkdir(parents=True, exist_ok=True)
            Path(f"{base}.md").write_text(md, encoding="utf-8", newline="\n")
            Path(f"{base}.json").write_text(json.dumps(result, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
            print(f"wrote {base}.md and {base}.json")
        else:
            sys.stdout.write(json.dumps(result, indent=1, ensure_ascii=False) + "\n" if args.json else md)
        return 0

    files = table_files(args.paths or [default_dir()])
    if not files:
        print("no cooldowns-b<build>.numbers.json found", file=sys.stderr)
        return 1
    reports = [check_table(p) for p in files]
    sequence = check_sequence(reports)
    errors = sum(len(r["errors"]) for r in reports)
    warnings = sum(len(r["warnings"]) for r in reports) + len(sequence)
    if args.json:
        print(json.dumps({"tables": reports, "sequence_warnings": sequence, "errors": errors, "warnings": warnings}, indent=1))
    else:
        for r in reports:
            known = ", ".join(f"{k} {r['counts'][k + '_known']}/{r['hero_count']}" for k in ("ultimate", "bkb", "tp")) if r["counts"] else "-"
            verdict = "FAIL" if r["errors"] else ("WARN" if r["warnings"] else "PASS")
            print(f"{verdict} {r['file']} build {r['build']}: {r['hero_count']} rows; known {known}; "
                  f"{len(r['errors'])} errors, {len(r['warnings'])} warnings")
            for e in r["errors"]:
                print(f"  ERROR {e}")
            for w in r["warnings"]:
                print(f"  WARN  {w}")
        for w in sequence:
            print(f"  WARN  {w}")
        print(f"cooldown tables: {len(reports)} checked, {errors} errors, {warnings} warnings")
    return 1 if errors or (args.fail_on_warning and warnings) else 0


if __name__ == "__main__":
    sys.exit(main())

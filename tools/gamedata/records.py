"""Field records, statuses and the provenance/unknown rules (DESIGN.md 5.3-5.4, DATA-MODEL.md 1.5).

A curated value is a small record ``{"v": value, "st": status, "src": source key, ...}``:
- ``st`` is one of STATUSES.
- ``unknown`` always has ``v`` None and a ``reason`` from REASONS; nothing else may have ``v`` None.
- ``needs_check`` carries a ``reason`` and, when another source disagrees, ``alt`` with that value and source.
- ``derived`` carries a ``method``.
- ``src`` names an entry of the bundle's ``sources`` table (every non-unknown record must have one).
A value is never filled with 0 because the input had none: see ``validate_record`` and ``check_no_zero_fill``.
"""

from __future__ import annotations

import math

STATUSES = ("known", "needs_check", "derived", "assumed", "unknown")
REASONS = {
    "NO_SOURCE": "No input file states this value.",
    "NOT_IN_SOURCE": "The input file has no such key for this entity, and no default applies.",
    "SOURCE_UNREADABLE": "The key exists but its text is not a number.",
    "NOT_IN_BUILD": "The entity does not exist in this build.",
    "TOKEN_MISSING": "The localization file for this language has no token for this text.",
    "INHERITED_FROM_UNITS_BASE": "Absent on the unit; the value is the npc_dota_units_base default. The game's inheritance rule is not verified from the files.",
    "SOURCES_DISAGREE": "Another named source gives a different value.",
    "RIVER_REFERENCE_NOT_IN_MAP_ENTITIES": "The map entity data has no entity that marks where a lane meets the river.",
    "WAVE_MEETS_ENEMY_BEFORE_RIVER": "In every measured replay wave this side's creeps met the enemy wave before the river point, so no travel time to it was observed.",
    "RIVER_BAND_NOT_CLOSED": "The replay creeps did not cover the river on both banks along this route, so its extent is not measured.",
    "NO_RIVER_DEPRESSION": "The replay creep heights along this route show no river level below the lane level.",
    "NO_SAMPLES": "The measured replays hold no usable creep samples for this lane and side.",
}


class RecordError(ValueError):
    pass


def known(value, src: str) -> dict:
    return {"v": value, "st": "known", "src": src}


def unknown(reason: str) -> dict:
    if reason not in REASONS:
        raise RecordError(f"unknown reason code {reason}")
    return {"v": None, "st": "unknown", "reason": reason}


def needs_check(value, src: str, reason: str, alt: list[dict] | None = None) -> dict:
    if reason not in REASONS:
        raise RecordError(f"unknown reason code {reason}")
    rec = {"v": value, "st": "needs_check", "src": src, "reason": reason}
    if alt:
        rec["alt"] = alt
    return rec


def derived(value, src: str, method: str) -> dict:
    return {"v": value, "st": "derived", "src": src, "method": method}


def validate_record(rec: dict, sources: dict) -> None:
    if not isinstance(rec, dict) or "st" not in rec or "v" not in rec:
        raise RecordError(f"not a field record: {rec!r}")
    st, v = rec["st"], rec["v"]
    if st not in STATUSES:
        raise RecordError(f"bad status {st}")
    if st == "unknown":
        if v is not None:
            raise RecordError("unknown record carries a value")
        if rec.get("reason") not in REASONS:
            raise RecordError("unknown record without a valid reason")
        return
    if v is None:
        raise RecordError(f"{st} record without a value (null needs status unknown and a reason)")
    if isinstance(v, float) and not math.isfinite(v):
        raise RecordError("non-finite value")
    if rec.get("src") not in sources:
        raise RecordError(f"record source {rec.get('src')!r} is not in the sources table")
    if st == "needs_check" and rec.get("reason") not in REASONS:
        raise RecordError("needs_check record without a valid reason")
    if st == "derived" and not rec.get("method"):
        raise RecordError("derived record without a method")


def walk_records(node, path=()):
    """Yield (path, record) for every field record inside a bundle fragment."""
    if isinstance(node, dict):
        if "st" in node and "v" in node:
            yield path, node
            return
        for key, value in node.items():
            yield from walk_records(value, path + (key,))
    elif isinstance(node, list):
        for index, value in enumerate(node):
            yield from walk_records(value, path + (index,))


def validate_bundle(bundle: dict) -> dict:
    """Validate every record; return counts by status."""
    sources = bundle.get("sources", {})
    counts = {s: 0 for s in STATUSES}
    for path, rec in walk_records({k: v for k, v in bundle.items() if k not in ("sources", "counts")}):
        try:
            validate_record(rec, sources)
        except RecordError as exc:
            raise RecordError(f"{'/'.join(map(str, path))}: {exc}") from exc
        counts[rec["st"]] += 1
    return counts


def check_no_zero_fill(raw_has_value: bool, rec: dict) -> None:
    """A record whose raw input had no value must not hold a number (in particular not 0)."""
    if not raw_has_value and rec.get("st") in ("known", "derived") :
        raise RecordError("a value was produced although the raw input had none")

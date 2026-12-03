"""Per-build coverage block (DATA-006): how many heroes, abilities, items and curated entities have every required
field known, and how many do not. Counts are computed from the data given; nothing here is a measurement of the
game and nothing is certified (DEC-GAME-DATA is open: unknown stays unsupported, no damage claim).

``known`` means every required field is present and not null (curated records: status known or derived).
``unknown`` is everything else, including needs_check records.
"""

from __future__ import annotations

import json
from pathlib import Path

import records as R

CERTIFICATION = ("not certified: DEC-GAME-DATA is open; unknown fields stay unsupported and no ability or "
                 "action formula is claimed")

_ATTRS = ("strength", "agility", "intelligence")
_ATTACK = ("type", "baseAttackTime", "damageMin", "damageMax", "range")


def _present(v) -> bool:
    return v is not None


def hero_known(h: dict) -> bool:
    attrs = h.get("attributes") or {}
    attack = h.get("attack") or {}
    health, mana = h.get("health") or {}, h.get("mana") or {}
    if not _present(h.get("primaryAttribute")):
        return False
    if not all(_present((attrs.get(a) or {}).get("base")) and _present((attrs.get(a) or {}).get("gain")) for a in _ATTRS):
        return False
    if not all(_present(attack.get(k)) for k in _ATTACK):
        return False
    if not all(_present(h.get(k)) for k in ("armor", "moveSpeed", "magicResistance")):
        return False
    if not all(_present(health.get(k)) and _present(mana.get(k)) for k in ("base", "regen")):
        return False
    return bool(h.get("abilities"))


def ability_known(a: dict) -> bool:
    return _present(a.get("name")) and bool(a.get("behavior"))


def item_known(i: dict) -> bool:
    groups = [i.get("attributes"), i.get("effects")]
    return all(isinstance(g, dict) and all(_present(v) for v in g.values()) for g in groups)


def _tally(flags: list[bool]) -> dict:
    known = sum(1 for f in flags if f)
    return {"total": len(flags), "known": known, "unknown": len(flags) - known}


def stats_coverage(stats: dict) -> dict:
    """Counts for a stats.json document (heroes, the abilities listed under them, items)."""
    heroes = stats.get("heroes") or {}
    items = stats.get("items") or {}
    abilities = [ability_known(a) for h in heroes.values() for a in (h.get("abilities") or [])]
    return {"heroes": _tally([hero_known(h) for h in heroes.values()]),
            "abilities": _tally(abilities),
            "items": _tally([item_known(i) for i in items.values()])}


def _all_known(records) -> bool:
    found = list(R.walk_records(records))
    return bool(found) and all(rec["st"] in ("known", "derived") for _, rec in found)


def bundle_coverage(bundle: dict) -> dict:
    """Counts for a curated numbers bundle: units (lane/neutral scope) and their abilities."""
    return {"units": _tally([_all_known(u.get("fields")) for u in (bundle.get("units") or {}).values()]),
            "abilities": _tally([_all_known(a) for a in (bundle.get("abilities") or {}).values()])}


def coverage_block(stats: dict, source_sha256: str | None = None) -> dict:
    """Coverage of a stats.json plus its recorded patch and source hashes; the patch is copied, never upgraded."""
    prov = stats.get("provenance") or {}
    return {"build": stats.get("build"), "patch": stats.get("patch"),
            "patch_evidence": prov.get("patchEvidence"),
            "source_sha256": [v.get("sha256") for v in prov.get("vpk") or []],
            "stats_file_sha256": source_sha256,
            **stats_coverage(stats), "certified": False, "certification": CERTIFICATION}


def attach(manifest: dict, curated_dir: Path, stats_path: Path | None) -> None:
    """Add ``manifest['coverage']`` and rewrite curated/manifest.json. The stats block is None when no stats.json
    of the same build is given."""
    import hashlib

    build = manifest["build"]
    bundle = json.loads((curated_dir / "numbers" / f"gamedata-b{build}.numbers.json").read_text(encoding="utf-8"))
    stats_block = None
    if stats_path is not None and Path(stats_path).is_file():
        raw = Path(stats_path).read_bytes()
        stats = json.loads(raw.decode("utf-8"))
        if stats.get("build") == build:
            stats_block = coverage_block(stats, hashlib.sha256(raw).hexdigest())
    manifest["coverage"] = {"bundle": {"patch": manifest.get("patch"),
                                       "patch_confidence": manifest.get("patch_confidence"),
                                       **bundle_coverage(bundle)},
                            "stats": stats_block, "certified": False, "certification": CERTIFICATION}
    (curated_dir / "manifest.json").write_bytes(
        (json.dumps(manifest, ensure_ascii=False, indent=1, sort_keys=True) + "\n").encode("utf-8"))

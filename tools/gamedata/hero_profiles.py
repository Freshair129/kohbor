"""Hero profiles and per-build change logs from a build's local game files.

Two commands, standard library only:

  profiles --raw <dir with scripts/npc> --build N --out <dir>
      One JSON profile per hero: gameplay stats and the numeric/behavioural keys of each of its abilities, flattened to
      ``dotted.path -> text``. Cosmetic keys (models, sounds, particles, items) are skipped. Nothing is guessed: a key
      that is absent from the source is absent from the profile.

  diff --old <profiles dir> --new <profiles dir> --out <dir>
      One change log per hero that changed, plus index.json and CHANGELOG.md. Every entry is old value -> new value as
      written in the game files; the tool never interprets whether a change is a buff or a nerf.

Outputs hold Valve data and belong outside git (the coordination datasets folder), like the other gamedata runs.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import keyvalues  # noqa: E402

SKIP_KEY = re.compile(
    r"(model|sound|particle|effect|gib|portrait|anim|voice|pick|ban|glow|color|colour|persona|workshop|scale|"
    r"loadout|spectator|alias|items?$|^items$|icon|image|vcd|hero_?select|bot_|adjectives|similar|"
    r"lasthitchallenge|cmenabled|new_player|nocombine|attachment|bonesetup|ragdoll|footstep|ambient|"
    r"ability_?effects|slotname|slottype|itemslots|attack_?sound|override_?sound)",
    re.I,
)
STAT_KEYS_ROOT = "stats"


def flatten(obj: keyvalues.KvObject, prefix: str = "") -> dict[str, str]:
    out: dict[str, str] = {}
    counts: dict[str, int] = {}
    for key, value in obj.entries:
        if SKIP_KEY.search(key):
            continue
        counts[key.lower()] = counts.get(key.lower(), 0) + 1
        suffix = "" if counts[key.lower()] == 1 else f"#{counts[key.lower()]}"
        path = f"{prefix}.{key}{suffix}" if prefix else f"{key}{suffix}"
        if isinstance(value, keyvalues.KvObject):
            out.update(flatten(value, path))
        else:
            out[path] = " ".join(value.split())
    return out


def _parse(path: Path) -> keyvalues.KvObject:
    return keyvalues.parse(path.read_text(encoding="utf-8"))


def build_profiles(raw: Path, build: int, out: Path) -> int:
    npc = raw / "scripts" / "npc"
    generic_root = _parse(npc / "npc_abilities.txt")
    generic = {
        name.lower(): value
        for name, value in (generic_root.object("DOTAAbilities") or generic_root).entries
        if isinstance(value, keyvalues.KvObject)
    }
    out.mkdir(parents=True, exist_ok=True)
    written = 0
    for hero_file in sorted((npc / "heroes").glob("npc_dota_hero_*.txt")):
        root = _parse(hero_file)
        for hero_id, hero in (root.object("DOTAHeroes") or root).entries:
            if not hero_id.startswith("npc_dota_hero_") or not isinstance(hero, keyvalues.KvObject):
                continue
            if hero_id in ("npc_dota_hero_base", "npc_dota_hero_target_dummy"):
                continue
            inline = hero.object("AbilityDefinitions")
            local = {n.lower(): v for n, v in (inline.entries if inline else []) if isinstance(v, keyvalues.KvObject)}
            hero_flat = flatten(
                keyvalues.KvObject([(k, v) for k, v in hero.entries if k.lower() not in ("abilitydefinitions",)])
            )
            slots = {k: v for k, v in hero_flat.items() if re.fullmatch(r"Ability\d+", k)}
            abilities: dict[str, dict[str, str]] = {}
            for ability_id in dict.fromkeys(slots.values()):
                if ability_id in ("generic_hidden", ""):
                    continue
                definition = local.get(ability_id.lower()) or generic.get(ability_id.lower())
                abilities[ability_id] = flatten(definition) if definition else {}
            profile = {
                "schema": "kohbor.hero-profile/1",
                "hero_id": hero_id,
                "build": build,
                "stats": {k: v for k, v in hero_flat.items() if not re.fullmatch(r"Ability\d+", k)},
                "ability_slots": slots,
                "abilities": abilities,
                "source": f"scripts/npc/heroes/{hero_file.name}",
            }
            (out / f"{hero_id}.json").write_text(json.dumps(profile, indent=1, sort_keys=True), encoding="utf-8")
            written += 1
    return written


def _changes(old: dict[str, str], new: dict[str, str]) -> list[dict]:
    rows = []
    for key in sorted(set(old) | set(new)):
        if old.get(key) != new.get(key):
            rows.append({"key": key, "old": old.get(key), "new": new.get(key)})
    return rows


def diff_profiles(old_dir: Path, new_dir: Path, out: Path) -> dict:
    out.mkdir(parents=True, exist_ok=True)
    old = {p.stem: json.loads(p.read_text(encoding="utf-8")) for p in old_dir.glob("npc_dota_hero_*.json")}
    new = {p.stem: json.loads(p.read_text(encoding="utf-8")) for p in new_dir.glob("npc_dota_hero_*.json")}
    index, lines = [], []
    old_build = next(iter(old.values()))["build"] if old else None
    new_build = next(iter(new.values()))["build"] if new else None
    for hero_id in sorted(set(old) | set(new)):
        a, b = old.get(hero_id), new.get(hero_id)
        if a is None or b is None:
            entry = {"hero_id": hero_id, "status": "added" if a is None else "removed", "changes": []}
        else:
            entry = {"hero_id": hero_id, "status": "changed", "stats": _changes(a["stats"], b["stats"]),
                     "abilities": {}}
            for ability_id in sorted(set(a["abilities"]) | set(b["abilities"])):
                rows = _changes(a["abilities"].get(ability_id, {}), b["abilities"].get(ability_id, {}))
                if ability_id not in a["abilities"] or ability_id not in b["abilities"]:
                    rows.insert(0, {"key": "(ability)", "old": None if ability_id not in a["abilities"] else "present",
                                    "new": None if ability_id not in b["abilities"] else "present"})
                if rows:
                    entry["abilities"][ability_id] = rows
            if not entry["stats"] and not entry["abilities"]:
                continue
        entry.update({"old_build": old_build, "new_build": new_build})
        (out / f"{hero_id}.changes.json").write_text(json.dumps(entry, indent=1), encoding="utf-8")
        total = len(entry.get("stats", [])) + sum(len(v) for v in entry.get("abilities", {}).values())
        index.append({"hero_id": hero_id, "status": entry["status"], "change_count": total})
        lines.append(f"## {hero_id[len('npc_dota_hero_'):]}")
        for row in entry.get("stats", []):
            lines.append(f"- {row['key']}: {row['old']} -> {row['new']}")
        for ability_id, rows in entry.get("abilities", {}).items():
            lines.append(f"- **{ability_id}**")
            lines.extend(f"  - {r['key']}: {r['old']} -> {r['new']}" for r in rows)
        lines.append("")
    summary = {"old_build": old_build, "new_build": new_build, "heroes_changed": len(index), "heroes": index}
    (out / "index.json").write_text(json.dumps(summary, indent=1), encoding="utf-8")
    (out / "CHANGELOG.md").write_text(
        f"# Hero changes, build {old_build} -> {new_build}\n\nValues are copied from the game files; "
        f"no buff/nerf judgement.\n\n" + "\n".join(lines), encoding="utf-8")
    return summary


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("profiles")
    p.add_argument("--raw", required=True, type=Path)
    p.add_argument("--build", required=True, type=int)
    p.add_argument("--out", required=True, type=Path)
    d = sub.add_parser("diff")
    d.add_argument("--old", required=True, type=Path)
    d.add_argument("--new", required=True, type=Path)
    d.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    if args.cmd == "profiles":
        print(f"profiles written: {build_profiles(args.raw, args.build, args.out)}")
    else:
        s = diff_profiles(args.old, args.new, args.out)
        print(f"heroes changed: {s['heroes_changed']} ({s['old_build']} -> {s['new_build']})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

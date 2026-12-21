"""T, second half: normalized tables -> the curated bundles the app ships.

Two profiles, split by where they may live:
- ``numbers``: ids, numbers, internal enum strings, lane geometry. No localized text and no image (DESIGN.md 3.3);
  small enough to commit under ``apps/desktop/src/assets/game-data/<patch>/``.
- ``text+images``: Thai and English names, descriptions, notes and labels, plus decoded portraits. Never committed
  (AGENTS.md; DEC-GAME-ASSETS-20261129 item 2); copied to a gitignored folder that an installer build can include.
Scope: the lane and neutral units that ``rules.json`` uses, resolved the way ``gameDataModel.mjs`` resolves ids.
"""

from __future__ import annotations

import hashlib
import json
import re
import shutil
from pathlib import Path

import records as R
import slim_cooldown_table

SCHEMA = 1


def _load(table_dir: Path, name: str):
    return json.loads((table_dir / f"{name}.json").read_text(encoding="utf-8"))


def scope_ids(rules: dict) -> list[str]:
    """The unit ids rules.json names (same walk as gameDataUnitIds in gameDataViewModel.mjs)."""
    ids = set((rules.get("fallback_bounty") or {}).get("units", {}).keys())
    groups = rules.get("groups") or {}
    for side in ("radiant", "dire"):
        for size_groups in (groups.get(side) or {}).values():
            for group in size_groups or []:
                ids.update(pair[0] for pair in group.get("units") or [] if isinstance(pair[0], str))
    for group in groups.get("ancient") or []:
        ids.update(pair[0] for pair in group.get("units") or [] if isinstance(pair[0], str))
    for parent, children in (rules.get("summons") or {}).items():
        ids.add(parent)
        ids.update(c for c in children or [] if isinstance(c, str))
    for mapping in ((rules.get("lane") or {}).get("unit_ids") or {}).values():
        if isinstance(mapping, dict):
            ids.update(v for v in mapping.values() if isinstance(v, str))
    return sorted(ids)


def kinds_for(rules: dict) -> dict[str, str]:
    """Full unit name -> kind, for names rules.json uses (lane / summon / neutral)."""
    kinds: dict[str, str] = {}
    for mapping in ((rules.get("lane") or {}).get("unit_ids") or {}).values():
        if isinstance(mapping, dict):
            for v in mapping.values():
                kinds[v] = "lane"
    for parent, children in (rules.get("summons") or {}).items():
        for child in children or []:
            kinds.setdefault(child, "summon")
    for short in scope_ids(rules):
        name = short if short.startswith("npc_dota_") else f"npc_dota_neutral_{short}"
        kinds.setdefault(name, "neutral")
    return kinds


def resolve(short: str, names: set[str]) -> str | None:
    if short in names:
        return short
    for prefix in ("npc_dota_neutral_", "npc_dota_"):
        if f"{prefix}{short}" in names:
            return f"{prefix}{short}"
    return None


def render(body: str, values: dict[str, list]) -> str:
    """Display text: markup removed, <br> as a newline, %key% from ability values, %% as %; unknown keys as '—'."""
    def tag(m):
        return "\n" if m.group(1).strip().lower().startswith("br") else ""
    text = re.sub(r"<([^>]*)>", tag, body)

    def var(m):
        key = m.group(1)
        if key == "":
            return "%"
        found = values.get(key) or values.get(key.lower())
        return " / ".join(_fmt(v) for v in found) if found else "—"
    return re.sub(r"%([A-Za-z0-9_]*)%", var, text)


def _fmt(v) -> str:
    return str(int(v)) if isinstance(v, float) and v.is_integer() else str(v)


def curate(norm: Path, out: Path, rules: dict, rules_path: str, rules_sha256: str, run: dict) -> dict:
    builds = _load(norm, "game_builds")[0]
    build = builds["build_id"]
    inputs = {r["source_path"]: r for r in _load(norm, "run_inputs")}
    unit_versions = {u["unit_name"]: u for u in _load(norm, "unit_versions")}
    unit_kind = {u["unit_name"]: u["kind"] for u in _load(norm, "units")}
    unit_abilities = _load(norm, "unit_abilities")
    ability_versions = {a["ability_name"]: a for a in _load(norm, "ability_versions")}
    ability_values = _load(norm, "ability_values")
    texts = _load(norm, "texts")
    entity_assets = _load(norm, "entity_assets")
    assets = {a["sha256"]: a for a in _load(norm, "assets")}
    conflicts = _load(norm, "value_conflicts")
    lane_paths = _load(norm, "lane_paths")

    def source_entry(path: str) -> dict:
        row = inputs[path]
        return {"source": "valve.install", "path": path, "sha256": row["sha256"], "build": build}

    sources = {
        "npc_units": source_entry("game/dota/pak01_dir.vpk:scripts/npc/npc_units.txt"),
        "npc_abilities": source_entry("game/dota/pak01_dir.vpk:scripts/npc/npc_abilities.txt"),
        "npc_ability_ids": source_entry("game/dota/pak01_dir.vpk:scripts/npc/npc_ability_ids.txt"),
        "map_entities": source_entry("game/dota/maps/dota.vpk:maps/dota/entities/default_ents.vents_c"),
        "steam_inf": source_entry("install:game/dota/steam.inf"),
        "rules_json": {"source": "kohbor.rules", "path": rules_path, "sha256": rules_sha256, "build": None},
    }
    text_sources = {}
    for row in texts:
        key = Path(row["source_path"].split(":", 1)[1]).stem
        text_sources.setdefault(key, source_entry(row["source_path"]))
    portrait_sources = {}

    names = set(unit_versions)
    scope = {}
    unresolved = []
    for short in scope_ids(rules):
        full = resolve(short, names)
        if full is None:
            unresolved.append(short)
        else:
            scope.setdefault(full, set()).add(short)

    conflict_map: dict[tuple[str, str], list[dict]] = {}
    for c in conflicts:
        conflict_map.setdefault((c["row_key"]["unit_name"], c["field"]), []).extend(
            {"v": v["value"], "src_label": v["source"]} for v in c["values"] if v["source"] != "game_file")

    units_out = {}
    for name in sorted(scope):
        row = unit_versions[name]
        fields = {}
        for column, meta in row["field_meta"].items():
            if meta["status"] == "known":
                rec = R.known(row[column], "npc_units")
            elif meta["status"] == "needs_check":
                rec = R.needs_check(row[column], "npc_units", meta["reason"])
                rec["inherited_from"] = meta.get("inherited_from")
            else:
                rec = R.unknown(meta["reason"])
            alts = conflict_map.get((name, column))
            if alts and rec["st"] != "unknown":
                rec = R.needs_check(rec["v"], "npc_units", "SOURCES_DISAGREE",
                                    [{"v": a["v"], "src": "rules_json", "note": a["src_label"]} for a in alts])
            fields[column] = rec
        slots = sorted((ua for ua in unit_abilities if ua["unit_name"] == name), key=lambda ua: ua["slot"])
        units_out[name] = {"kind": unit_kind.get(name, "other"), "aliases": sorted(scope[name] - {name}),
                           "fields": fields, "abilities": [ua["ability_name"] for ua in slots]}

    ability_names = sorted({a for u in units_out.values() for a in u["abilities"]})
    values_by_ability: dict[str, dict[str, list[dict]]] = {}
    for v in ability_values:
        if v["ability_name"] in ability_names:
            values_by_ability.setdefault(v["ability_name"], {}).setdefault(v["key"], []).append(v)
    abilities_out = {}
    for name in ability_names:
        version = ability_versions.get(name)
        if version is None:
            abilities_out[name] = {"defined": R.unknown("NOT_IN_SOURCE")}
            continue
        src_key = Path(version["source_path"].split(":", 1)[1]).stem
        sources.setdefault(src_key, source_entry(version["source_path"]))
        vals = {}
        for key, rows in sorted(values_by_ability.get(name, {}).items()):
            if any(r["status"] != "known" for r in rows):
                rec = R.unknown("SOURCE_UNREADABLE")
                rec["raw"] = rows[0]["raw"]
            else:
                rec = R.known([r["value"] for r in sorted(rows, key=lambda r: r["level"])], src_key)
            rec["origin"] = rows[0]["origin"]
            vals[key] = rec
        abilities_out[name] = {
            "ability_id": R.known(version["ability_id"], "npc_ability_ids") if version["ability_id"] is not None
            else R.unknown("NOT_IN_SOURCE"),
            "max_level": R.known(version["max_level"], src_key) if version["max_level"] is not None
            else R.unknown("NOT_IN_SOURCE"),
            "behavior": R.known(version["behavior"], src_key) if version["behavior"] else R.unknown("NOT_IN_SOURCE"),
            "damage_type": R.known(version["damage_type"], src_key) if version["damage_type"]
            else R.unknown("NOT_IN_SOURCE"),
            "values": vals,
        }

    lanes_out: dict = {"reference_point": "river_midpoint_of_lane"}
    replay_inputs = run.get("lane_replay_inputs") or []
    if replay_inputs:
        sources["lane_replays"] = {"source": "replay.measurement", "build": build,
                                   "replays": [{k: r[k] for k in ("match_id", "dem_sha256", "game_build", "samples_sha256")}
                                               for r in replay_inputs],
                                   "parser": replay_inputs[0]["parser"], "collector_version": replay_inputs[0]["collector_version"]}
    for p in lane_paths:
        entry = {"length_to_river": R.unknown("RIVER_REFERENCE_NOT_IN_MAP_ENTITIES")}
        obs = p.get("observation")
        if obs and replay_inputs:
            method = obs["method"]
            n = obs["replay_count"]
            if p.get("length_to_river") is not None:
                entry["length_to_river"] = R.derived(p["length_to_river"], "lane_replays", method["river"])
                entry["river_entry_route_distance"] = R.derived(p["river_entry_route_distance"], "lane_replays", method["river"])
                entry["river_exit_route_distance"] = R.derived(p["river_exit_route_distance"], "lane_replays", method["river"])
                entry["river_mid_point"] = R.derived(p["river_mid_point"], "lane_replays", method["river"])
            else:
                entry["length_to_river"] = R.unknown(p["reason"])
            note = f"median over waves {p['observed_waves']} of {n} replay(s)"
            if p.get("observed_travel_s") is not None:
                entry["observed_travel_s"] = R.derived(p["observed_travel_s"], "lane_replays", f"{method['reach']}; {note}")
                entry["observed_travel_s"]["n"] = p["observed_travel_n"]
            else:
                entry["observed_travel_s"] = R.unknown(p["observed_travel_reason"])
            if p.get("river_entry_travel_s") is not None:
                entry["river_entry_travel_s"] = R.derived(p["river_entry_travel_s"], "lane_replays", f"{method['reach']}; {note}")
                entry["river_entry_travel_s"]["n"] = p["river_entry_travel_n"]
            else:
                entry["river_entry_travel_s"] = R.unknown("WAVE_MEETS_ENEMY_BEFORE_RIVER")
            speeds = {str(w): v for w, v in p["sustained_speed_by_wave"].items() if v is not None}
            entry["sustained_speed_by_wave"] = (R.derived(speeds, "lane_replays", method["speed"]) if speeds
                                                else R.unknown("NO_SAMPLES"))
            clash = p.get("clash") or {}
            if clash.get("after_spawn_s") is not None:
                entry["clash_after_spawn_s"] = R.derived(clash["after_spawn_s"], "lane_replays", f"{method['clash']}; {note}")
                entry["clash_after_spawn_s"].update({"n": clash["n"], "min": clash["min_s"], "max": clash["max_s"]})
                entry["clash_position"] = R.derived(clash["position"], "lane_replays", method["clash"])
                entry["clash_route_distance"] = R.derived(clash["route_distance"], "lane_replays", method["clash"])
            else:
                entry["clash_after_spawn_s"] = R.unknown("NO_SAMPLES")
        if p["route_length_2d"] is not None:
            entry["route_length_2d"] = R.derived(p["route_length_2d"], "map_entities", p["route_method"])
            entry["polyline"] = R.known(p["polyline"], "map_entities")
            entry["waypoints"] = R.known(p["waypoints"], "map_entities")
        else:
            entry["route_length_2d"] = R.unknown(p["reason"])
        lanes_out.setdefault(p["lane"], {})[p["side"]] = entry

    numbers = {
        "schema": SCHEMA, "bundle_id": f"gamedata-b{build}-r1", "profile": "numbers", "build": build,
        "patch": builds["patch_label"], "patch_confidence": builds["patch_confidence"],
        "patch_source": builds["patch_label_source"], "run_id": run["run_id"], "tool_commit": run["tool_commit"],
        "sources": sources, "units": units_out, "abilities": abilities_out, "lane_paths": lanes_out,
        "unresolved_scope_ids": unresolved,
    }
    numbers["counts"] = R.validate_bundle(numbers)
    lint_numbers_profile(numbers)

    timer_numbers = {
        "schema": "kohbor.enemy-timer-cooldowns/1", "profile": "numbers", "build": build,
        "patch": builds["patch_label"], "source": "Valve local game files extracted by tools/gamedata",
        "heroes": _load(norm, "enemy_timer_cooldowns"),
    }
    # One list of source files at the top instead of a copy on every hero: the delivery cap is 256 KiB.
    timer_numbers = slim_cooldown_table.slim(timer_numbers)
    lint_numbers_profile(timer_numbers)

    # text + images profile
    value_lists = {n: {k: (r["v"] if r["st"] == "known" else None) for k, r in a.get("values", {}).items()}
                   for n, a in abilities_out.items()}
    by_entity: dict[tuple[str, str], dict] = {}
    for row in texts:
        by_entity.setdefault((row["entity_type"], row["entity_key"]), {}).setdefault(row["field"], {})[row["lang"]] = row

    def text_record(entity_type, key, field, values=None):
        out = {}
        for lang in ("th", "en"):
            row = by_entity.get((entity_type, key), {}).get(field, {}).get(lang)
            if row is None:
                out[lang] = R.unknown("TOKEN_MISSING")
            else:
                src = Path(row["source_path"].split(":", 1)[1]).stem
                out[lang] = {"v": render(row["body"], values or {}), "st": "known", "src": src, "raw": row["body"],
                             "token": row["token"]}
        return out

    text_units = {n: {"name": text_record("unit", n, "name")} for n in units_out}
    text_abilities = {}
    for n in ability_names:
        vals = {k: v for k, v in (value_lists.get(n) or {}).items() if v}
        fields = {f for (et, ek), fs in by_entity.items() if et == "ability" and ek == n for f in fs}
        entry = {"name": text_record("ability", n, "name", vals), "description": text_record("ability", n, "description", vals)}
        if "lore" in fields:
            entry["lore"] = text_record("ability", n, "lore", vals)
        entry["notes"] = [text_record("ability", n, f"note_{i}", vals) for i in range(16) if f"note_{i}" in fields]
        entry["labels"] = {f.split(":", 1)[1]: text_record("ability", n, f, vals) for f in sorted(fields) if f.startswith("label:")}
        text_abilities[n] = entry

    images_dir = out / "text_images" / "images"
    images_dir.mkdir(parents=True, exist_ok=True)
    image_index: dict = {}
    for ea in entity_assets:
        if ea["entity_key"] not in units_out:
            continue
        asset = assets[ea["sha256"]]
        file_name = f"{ea['entity_key']}__{ea['kind']}.png"
        shutil.copyfile(norm / asset["storage_path"], images_dir / file_name)
        key = f"portrait:{ea['entity_key']}:{ea['kind']}"
        portrait_sources[key] = {"source": "valve.install", "path": ea["source_path"], "sha256": ea["source_sha256"],
                                 "build": build}
        image_index.setdefault(ea["entity_key"], {})[ea["kind"]] = {
            "v": f"images/{file_name}", "st": "known", "src": key, "sha256": ea["sha256"],
            "width": asset["width"], "height": asset["height"], "format_code": ea["format_code"],
            "ycocg_converted": ea["ycocg_converted"]}
    for n in units_out:
        image_index.setdefault(n, {"any": R.unknown("NOT_IN_SOURCE")})

    text_bundle = {
        "schema": SCHEMA, "bundle_id": f"gamedata-b{build}-r1-text", "profile": "text+images", "build": build,
        "patch": builds["patch_label"], "run_id": run["run_id"], "tool_commit": run["tool_commit"],
        "sources": {**text_sources, **portrait_sources}, "units": text_units, "abilities": text_abilities,
        "images": image_index,
    }
    text_bundle["counts"] = R.validate_bundle(text_bundle)

    out.mkdir(parents=True, exist_ok=True)
    numbers_bytes = dump(numbers)
    text_bytes = dump(text_bundle)
    (out / "numbers").mkdir(exist_ok=True)
    (out / "numbers" / f"gamedata-b{build}.numbers.json").write_bytes(numbers_bytes)
    (out / "numbers" / f"cooldowns-b{build}.numbers.json").write_bytes(dump(timer_numbers))
    (out / "text_images" / f"gamedata-b{build}.text.json").write_bytes(text_bytes)
    files = {}
    for path in sorted(p for p in out.rglob("*") if p.is_file() and p.name != "manifest.json"):
        files[path.relative_to(out).as_posix()] = hashlib.sha256(path.read_bytes()).hexdigest()
    manifest = {"layer": "curated", "schema": SCHEMA, "build": build, "patch": builds["patch_label"],
                "patch_confidence": builds["patch_confidence"], "run_id": run["run_id"],
                "tool_commit": run["tool_commit"], "counts": {"numbers": numbers["counts"], "text_images": text_bundle["counts"]},
                "units": len(units_out), "abilities": len(abilities_out),
                "images": sum(1 for u in image_index.values() for k in u if k != "any"), "files": files}
    (out / "manifest.json").write_bytes(dump(manifest))
    return manifest


def dump(obj) -> bytes:
    return (json.dumps(obj, ensure_ascii=False, indent=1, sort_keys=True) + "\n").encode("utf-8")


def lint_numbers_profile(bundle: dict) -> None:
    """The numbers profile may hold no localized string and no image path."""
    raw = json.dumps(bundle, ensure_ascii=False)
    if any(ord(ch) > 127 for ch in raw):
        raise R.RecordError("numbers profile contains non-ASCII text (localized text is not allowed)")
    if ".png" in raw or "DOTA_Tooltip" in raw:
        raise R.RecordError("numbers profile references images or localization tokens")

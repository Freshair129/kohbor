"""T, first half: raw files -> typed tables shaped like DATA-MODEL.md sections 2-3 (one JSON file per table).

Parsing only: no merging between sources and no judgement, except two recorded rules:
- a typed unit field absent on the unit but present on ``npc_dota_units_base`` keeps the base value with status
  ``needs_check`` / ``INHERITED_FROM_UNITS_BASE``; absent on both is NULL / ``unknown`` / ``NOT_IN_SOURCE``;
- a key whose text is not a number is NULL / ``unknown`` / ``SOURCE_UNREADABLE`` with the raw text kept.
"""

from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path

import keyvalues
import kv3
import s2resource
import texture
from extract import MAP_VPK, PAK, STEAM_INF, raw_file

UNIT_FIELDS = {
    "level": "Level", "hp": "StatusHealth", "mana": "StatusMana", "armor": "ArmorPhysical",
    "magic_resist": "MagicalResistance", "damage_min": "AttackDamageMin", "damage_max": "AttackDamageMax",
    "attack_rate": "AttackRate", "attack_range": "AttackRange", "move_speed": "MovementSpeed",
    "vision_day": "VisionDaytimeRange", "vision_night": "VisionNighttimeRange",
    "bounty_gold_min": "BountyGoldMin", "bounty_gold_max": "BountyGoldMax", "bounty_xp": "BountyXP",
}
UNITS_BASE = "npc_dota_units_base"
ABILITY_FIELDS = ["AbilityCooldown", "AbilityManaCost", "AbilityCastRange", "AbilityCastPoint", "AbilityDuration",
                  "AbilityDamage", "AbilityChannelTime"]
LOC_FILES = {
    "th": ["resource/localization/abilities_thai.txt", "resource/localization/dota_thai.txt"],
    "en": ["resource/localization/abilities_english.txt", "resource/localization/dota_english.txt"],
}
LANES = ("top", "mid", "bot")
SIDES = {"radiant": "good", "dire": "bad"}


def parse_number(text: str | None) -> float | int | None:
    if text is None:
        return None
    raw = text.strip()
    try:
        value = float(raw)
    except ValueError:
        return None
    if not math.isfinite(value):
        return None
    return int(value) if value.is_integer() and "." not in raw and "e" not in raw.lower() else value


def parse_number_list(text: str) -> list | None:
    parts = text.split()
    if not parts:
        return None
    out = []
    for part in parts:
        value = parse_number(part[:-1] if part.endswith("%") else part)
        if value is None:
            return None
        out.append(value)
    return out


def _ability_ids(text: str) -> dict[str, int]:
    root = keyvalues.parse(text)
    ids: dict[str, int] = {}

    def walk(obj):
        for key, value in obj.entries:
            if isinstance(value, keyvalues.KvObject):
                walk(value)
            else:
                number = parse_number(value)
                if isinstance(number, int) and key.lower() != "version":
                    ids.setdefault(key.lower(), number)

    walk(root.object("DOTAAbilityIDs") or root)
    return ids


def _units(text: str, build: int, run_id: str, kinds: dict[str, str]):
    root = keyvalues.parse(text)
    units_obj = root.object("DOTAUnits") or root
    base = units_obj.object(UNITS_BASE) or keyvalues.KvObject()
    src = f"{PAK}:scripts/npc/npc_units.txt"
    identities, versions, unit_abilities = [], [], []
    for name, unit in units_obj.entries:
        if not isinstance(unit, keyvalues.KvObject):
            continue
        identities.append({"unit_name": name, "kind": kinds.get(name, "other"), "added_in_build": None,
                           "removed_in_build": None})
        row = {"unit_name": name, "valid_from_build": build, "valid_to_build": None, "run_id": run_id,
               "source_path": src, "status": "known", "reason": None}
        meta = {}
        for column, key in UNIT_FIELDS.items():
            own = unit.scalar(key)
            if own is not None:
                value = parse_number(own)
                if value is None:
                    row[column], meta[column] = None, {"status": "unknown", "reason": "SOURCE_UNREADABLE", "raw": own}
                else:
                    row[column], meta[column] = value, {"status": "known", "key": key}
            elif name != UNITS_BASE and base.scalar(key) is not None and parse_number(base.scalar(key)) is not None:
                row[column] = parse_number(base.scalar(key))
                meta[column] = {"status": "needs_check", "reason": "INHERITED_FROM_UNITS_BASE", "key": key,
                                "inherited_from": UNITS_BASE}
            else:
                row[column], meta[column] = None, {"status": "unknown", "reason": "NOT_IN_SOURCE", "key": key}
        if any(m["status"] != "known" for m in meta.values()):
            row["status"], row["reason"] = "needs_check", "FIELD_STATUS_MIXED"
        typed_keys = {k.lower() for k in UNIT_FIELDS.values()}
        row["attrs"] = {k: v for k, v in unit.to_plain().items()
                        if isinstance(v, str) and k.lower() not in typed_keys and not k.lower().startswith("ability")}
        row["field_meta"] = meta
        versions.append(row)
        for slot in range(1, 33):
            ability = (unit.scalar(f"Ability{slot}") or "").strip()
            if ability:
                unit_abilities.append({"unit_name": name, "ability_name": ability, "slot": slot,
                                       "valid_from_build": build, "valid_to_build": None, "run_id": run_id})
    return identities, versions, unit_abilities


def ability_sources(raw_dir: Path, manifest: dict) -> list[tuple[str, keyvalues.KvObject]]:
    """(source path, ability object) in precedence order: npc_abilities.txt, then each hero file's
    DOTAHeroes/<hero>/AbilityDefinitions block (sorted by path)."""
    out = []
    root = keyvalues.parse(raw_file(raw_dir, PAK, "scripts/npc/npc_abilities.txt").decode("utf-8"))
    for name, ability in (root.object("DOTAAbilities") or root).entries:
        if isinstance(ability, keyvalues.KvObject):
            out.append((f"{PAK}:scripts/npc/npc_abilities.txt", name, ability))
    heroes = sorted(r["path"] for r in manifest["files"] if r["path"].startswith("scripts/npc/heroes/"))
    for path in heroes:
        root = keyvalues.parse(raw_file(raw_dir, PAK, path).decode("utf-8"))
        for _, hero in (root.object("DOTAHeroes") or root).entries:
            defs = hero.object("AbilityDefinitions") if isinstance(hero, keyvalues.KvObject) else None
            for name, ability in (defs.entries if defs else []):
                if isinstance(ability, keyvalues.KvObject):
                    out.append((f"{PAK}:{path}", name, ability))
    return out


def _abilities(defs, ids: dict[str, int], build: int, run_id: str):
    identities, versions, values = [], [], []
    seen_names: dict[str, dict] = {}
    for src, name, ability in defs:
        if name.lower() in seen_names:
            seen_names[name.lower()].setdefault("also_defined_in", []).append(src)
            continue
        ability_id = ids.get(name.lower())
        identities.append({"ability_id": ability_id, "name": name, "id_reason": None if ability_id is not None
                           else "NOT_IN_SOURCE", "added_in_build": None, "removed_in_build": None})
        behavior = ability.scalar("AbilityBehavior")
        seen_names[name.lower()] = identities[-1]
        versions.append({
            "ability_id": ability_id, "ability_name": name, "valid_from_build": build, "valid_to_build": None,
            "behavior": [p.strip() for p in behavior.split("|")] if behavior else None,
            "damage_type": ability.scalar("AbilityUnitDamageType"),
            "max_level": parse_number(ability.scalar("MaxLevel")) if ability.scalar("MaxLevel") else None,
            "attrs": {k: v for k, v in ability.to_plain().items() if isinstance(v, str)
                      and k not in ("AbilityBehavior", "AbilityUnitDamageType", "MaxLevel") and k not in ABILITY_FIELDS},
            "run_id": run_id, "source_path": src, "status": "known", "reason": None,
        })

        def add(key: str, raw: str, origin: str, extra: dict | None = None):
            numbers = parse_number_list(raw)
            base = {"ability_id": ability_id, "ability_name": name, "valid_from_build": build, "key": key,
                    "origin": origin, "raw": raw, "source_path": src, "run_id": run_id}
            if extra:
                base["value_attrs"] = extra
            if numbers is None:
                values.append({**base, "level": None, "value": None, "status": "unknown", "reason": "SOURCE_UNREADABLE"})
                return
            for level, number in enumerate(numbers, start=1):
                values.append({**base, "level": level, "value": number, "status": "known", "reason": None})

        for key in ABILITY_FIELDS:
            raw = ability.scalar(key)
            if raw is not None:
                add(key, raw, "ability_field")
        seen = set()
        fields = ability.object("AbilityValues")
        if fields is not None:
            for key, value in fields.to_plain().items():
                if isinstance(value, dict):
                    raw = value.get("value")
                    extra = {k: v for k, v in value.items() if k != "value"}
                    if raw is None:
                        continue
                else:
                    raw, extra = value, None
                if isinstance(raw, str):
                    add(key, raw, "AbilityValues", extra or None)
                    seen.add(key.lower())
        specials = ability.object("AbilitySpecial")
        if specials is not None:
            for _, special in specials.entries:
                if not isinstance(special, keyvalues.KvObject):
                    continue
                for key, raw in special.to_plain().items():
                    if key.lower() in ("var_type", "linkedspecialbonus") or not isinstance(raw, str):
                        continue
                    if key.lower() not in seen:
                        add(key, raw, "AbilitySpecial")
                        seen.add(key.lower())
    return identities, versions, values


def enemy_timer_cooldowns(raw_dir: Path, manifest: dict) -> list[dict]:
    """Read ultimate, BKB and TP cooldown numbers from this build's local scripts."""
    hero_files = sorted(row["path"] for row in manifest["files"]
                        if row["path"].startswith("scripts/npc/heroes/npc_dota_hero_"))
    ability_root = keyvalues.parse(raw_file(raw_dir, PAK, "scripts/npc/npc_abilities.txt").decode("utf-8"))
    definitions = {name.lower(): value for name, value in (ability_root.object("DOTAAbilities") or ability_root).entries
                   if isinstance(value, keyvalues.KvObject)}
    for path in hero_files:
        root = keyvalues.parse(raw_file(raw_dir, PAK, path).decode("utf-8"))
        for _, hero in (root.object("DOTAHeroes") or root).entries:
            defs = hero.object("AbilityDefinitions") if isinstance(hero, keyvalues.KvObject) else None
            for name, value in (defs.entries if defs else []):
                if isinstance(value, keyvalues.KvObject):
                    definitions.setdefault(name.lower(), value)

    def cooldown(value):
        raw = None
        if isinstance(value, keyvalues.KvObject):
            raw = value.scalar("AbilityCooldown")
            if raw is None:  # newer format: AbilityValues > AbilityCooldown > value
                block = (value.object("AbilityValues") or keyvalues.KvObject([])).object("AbilityCooldown")
                raw = block.scalar("value") if block else (value.object("AbilityValues") or keyvalues.KvObject([])).scalar("AbilityCooldown")
        values = parse_number_list(raw or "")
        return values if values and all(isinstance(v, (int, float)) and v > 0 for v in values) else None

    heroes_out = []
    for path in hero_files:
        root = keyvalues.parse(raw_file(raw_dir, PAK, path).decode("utf-8"))
        for hero_id, hero in (root.object("DOTAHeroes") or root).entries:
            if not hero_id.startswith("npc_dota_hero_") or not isinstance(hero, keyvalues.KvObject):
                continue
            ultimate = None
            for slot in range(1, 10):
                ability_id = hero.scalar(f"Ability{slot}")
                ability = definitions.get((ability_id or "").lower())
                if ability and ability.scalar("AbilityType") == "ABILITY_TYPE_ULTIMATE":
                    values = cooldown(ability)
                    if values and len(values) == 1:  # flat cooldown at every level
                        ultimate = {"status": "known", "ability_id": ability_id, "seconds_by_level": values * 3}
                    elif values and len(values) >= 3:
                        ultimate = {"status": "known", "ability_id": ability_id, "seconds_by_level": values[:3]}
                    break
            heroes_out.append({"hero_id": hero_id, "ultimate": ultimate or {"status": "unknown", "reason": "NOT_IN_SOURCE"}})

    item_root = keyvalues.parse(raw_file(raw_dir, PAK, "scripts/npc/items.txt").decode("utf-8"))
    items = item_root.object("DOTAAbilities") or item_root
    def item_cooldown(item_id):
        values = cooldown(items.object(item_id))
        return {"status": "known", "seconds": values[0]} if values else {"status": "unknown", "reason": "NOT_IN_SOURCE"}
    bkb, tp = item_cooldown("item_black_king_bar"), item_cooldown("item_tpscroll")
    return [{"hero_id": row["hero_id"], "ultimate": row["ultimate"], "bkb": bkb, "tp": tp,
             "source": ["scripts/npc/items.txt", "scripts/npc/npc_abilities.txt", *hero_files]}
            for row in sorted(heroes_out, key=lambda item: item["hero_id"])]


def load_localization(raw_dir: Path) -> dict[str, dict[str, tuple[str, str]]]:
    """locale -> lowercased token -> (text, source path). First file wins, as in game_data.rs."""
    out: dict[str, dict[str, tuple[str, str]]] = {}
    for locale, paths in LOC_FILES.items():
        tokens: dict[str, tuple[str, str]] = {}
        for path in paths:
            root = keyvalues.parse(raw_file(raw_dir, PAK, path).decode("utf-8"))
            lang = root.object("lang") or root
            table = lang.object("Tokens") or lang
            for key, value in table.entries:
                if isinstance(value, str):
                    tokens.setdefault(key.lower(), (value, f"{PAK}:{path}"))
        out[locale] = tokens
    return out


def _texts(loc, unit_names, ability_values_keys, ability_names, build, run_id):
    rows = []

    def emit(entity_type, entity_key, field, token):
        for lang, tokens in loc.items():
            hit = tokens.get(token.lower())
            if hit is not None:
                rows.append({"entity_type": entity_type, "entity_key": entity_key, "field": field, "lang": lang,
                             "valid_from_build": build, "valid_to_build": None, "body": hit[0], "token": token,
                             "source_path": hit[1], "run_id": run_id})

    for unit in unit_names:
        emit("unit", unit, "name", unit)
    for name in ability_names:
        prefix = f"DOTA_Tooltip_ability_{name}"
        emit("ability", name, "name", prefix)
        emit("ability", name, "description", f"{prefix}_Description")
        emit("ability", name, "lore", f"{prefix}_Lore")
        for index in range(16):
            emit("ability", name, f"note_{index}", f"{prefix}_Note{index}")
        for key in sorted(ability_values_keys.get(name, ())):
            emit("ability", name, f"label:{key}", f"{prefix}_{key}")
    return rows


def lane_entities(raw_dir: Path) -> list[dict]:
    data = raw_file(raw_dir, MAP_VPK, "maps/dota/entities/default_ents.vents_c")
    root = kv3.loads(s2resource.block_bytes(data, "DATA"))
    rows = []
    for index, entity in enumerate(root.get("m_entityKeyValues", [])):
        values = (entity.get("keyValues3Data") or {}).get("values") or {}
        classname = values.get("classname")
        if classname == "path_corner" or (isinstance(classname, str) and classname.startswith("npc_dota_spawner_")):
            origin = values.get("origin")
            rows.append({"entity_index": index, "classname": classname, "targetname": values.get("targetname"),
                         "target": values.get("target"), "first_waypoint": values.get("NPCFirstWaypoint"),
                         "origin": [float(c) for c in origin] if isinstance(origin, list) else None,
                         "hammer_unique_id": values.get("hammerUniqueId"),
                         "source_path": f"{MAP_VPK}:maps/dota/entities/default_ents.vents_c"})
    return rows


def lane_paths(entities: list[dict], build: int, run_id: str) -> list[dict]:
    corners = {e["targetname"]: e for e in entities if e["classname"] == "path_corner" and e["targetname"]}
    out = []
    for lane in LANES:
        for side, short in SIDES.items():
            spawner = next((e for e in entities if e["classname"] == f"npc_dota_spawner_{short}_{lane}"), None)
            row = {"lane": lane, "side": side, "valid_from_build": build, "valid_to_build": None, "run_id": run_id,
                   "length_to_river": None, "observed_travel_s": None,
                   "source": f"{MAP_VPK}:maps/dota/entities/default_ents.vents_c"}
            if spawner is None or spawner["origin"] is None or not spawner["first_waypoint"]:
                out.append({**row, "polyline": None, "waypoints": None, "route_length_2d": None,
                            "status": "unknown", "reason": "NO_SOURCE"})
                continue
            points, names, seen = [spawner["origin"]], [spawner["targetname"]], set()
            current = spawner["first_waypoint"]
            broken = False
            while current and current not in seen:
                seen.add(current)
                corner = corners.get(current)
                if corner is None or corner["origin"] is None:
                    broken = True
                    break
                points.append(corner["origin"])
                names.append(current)
                nxt = corner["target"]
                current = None if nxt == current else nxt
            if broken:
                out.append({**row, "polyline": None, "waypoints": names, "route_length_2d": None,
                            "status": "unknown", "reason": "SOURCE_UNREADABLE"})
                continue
            length = sum(math.dist(a[:2], b[:2]) for a, b in zip(points, points[1:]))
            out.append({**row, "polyline": points, "waypoints": names, "route_length_2d": round(length, 3),
                        "route_method": "sum of horizontal (x, y) segment lengths, spawner origin then path_corner "
                                        "chain via NPCFirstWaypoint/target to the last corner",
                        "status": "derived", "reason": "RIVER_REFERENCE_NOT_IN_MAP_ENTITIES"})
    return out


def portraits(raw_dir: Path, manifest: dict, assets_dir: Path, build: int, run_id: str):
    assets, entity_assets, failures = {}, [], []
    hashes = {(r["container"], r["path"]): r["sha256"] for r in manifest["files"]}
    assets_dir.mkdir(parents=True, exist_ok=True)
    for item in manifest.get("portraits", []):
        data = raw_file(raw_dir, PAK, item["path"])
        try:
            decoded = texture.decode_vtex_c(data)
        except texture.TextureError as exc:
            failures.append({"unit_name": item["unit_name"], "kind": item["kind"], "path": item["path"],
                             "status": "unknown", "reason": "SOURCE_UNREADABLE", "detail": str(exc)})
            continue
        digest = hashlib.sha256(decoded.png).hexdigest()
        (assets_dir / f"{digest}.png").write_bytes(decoded.png)
        assets[digest] = {"sha256": digest, "mime": "image/png", "width": decoded.width, "height": decoded.height,
                          "storage_path": f"assets/{digest}.png", "bytes": len(decoded.png)}
        entity_assets.append({"entity_type": "unit", "entity_key": item["unit_name"], "kind": f"portrait_{item['kind']}",
                              "valid_from_build": build, "valid_to_build": None, "sha256": digest, "run_id": run_id,
                              "source_path": f"{PAK}:{item['path']}", "source_sha256": hashes[(PAK, item["path"])],
                              "format_code": decoded.format_code, "ycocg_converted": decoded.ycocg})
    return sorted(assets.values(), key=lambda a: a["sha256"]), entity_assets, failures


def conflicts(unit_versions: list[dict], rules: dict) -> list[dict]:
    """Rows where rules.json (Kohbor's hand-kept file) and the game file disagree on a unit field."""
    by_name = {u["unit_name"]: u for u in unit_versions}
    out = []
    fallback = (rules.get("fallback_bounty") or {}).get("units") or {}
    for short, triple in sorted(fallback.items()):
        unit = by_name.get(short) or by_name.get(f"npc_dota_neutral_{short}") or by_name.get(f"npc_dota_{short}")
        if unit is None or not isinstance(triple, list) or len(triple) != 3:
            continue
        for column, value in zip(("bounty_gold_min", "bounty_gold_max", "bounty_xp"), triple):
            if unit[column] is not None and value != unit[column]:
                out.append({"table_name": "unit_versions", "row_key": {"unit_name": unit["unit_name"]},
                            "field": column, "values": [
                                {"source": "game_file", "value": unit[column]},
                                {"source": "rules.json fallback_bounty", "value": value}],
                            "resolution": None})
    for entry in rules.get("needs_check") or []:
        if entry.get("field") == "flagbearer_xp":
            for name in ("npc_dota_creep_goodguys_flagbearer", "npc_dota_creep_badguys_flagbearer"):
                unit = by_name.get(name)
                if unit and unit["bounty_xp"] == entry.get("game_value"):
                    out.append({"table_name": "unit_versions", "row_key": {"unit_name": name}, "field": "bounty_xp",
                                "values": [{"source": "game_file", "value": unit["bounty_xp"]},
                                           {"source": entry.get("conflicting_source"), "value": entry.get("conflicting_value")}],
                                "resolution": None, "origin": "rules.json needs_check"})
        if entry.get("field") == "dire_mega_siege_bounty":
            unit = by_name.get("npc_dota_badguys_siege_upgraded_mega")
            if unit:
                game = [unit["bounty_gold_min"], unit["bounty_gold_max"], unit["bounty_xp"]]
                for column, mine, other in zip(("bounty_gold_min", "bounty_gold_max", "bounty_xp"), game,
                                               entry.get("conflicting_value") or []):
                    if mine != other:
                        out.append({"table_name": "unit_versions", "row_key": {"unit_name": unit["unit_name"]},
                                    "field": column, "values": [{"source": "game_file", "value": mine},
                                                                {"source": entry.get("conflicting_source"), "value": other}],
                                    "resolution": None, "origin": "rules.json needs_check"})
    return out


def write_table(out_dir: Path, name: str, rows) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / f"{name}.json").write_text(json.dumps(rows, ensure_ascii=False, indent=0, sort_keys=True) + "\n",
                                          encoding="utf-8")


def normalize(raw_dir: Path, out_dir: Path, run: dict, rules: dict, kinds: dict[str, str]) -> dict:
    manifest = json.loads((raw_dir / "manifest.json").read_text(encoding="utf-8"))
    build, run_id = manifest["build"], run["run_id"]
    text = lambda path: raw_file(raw_dir, PAK, path).decode("utf-8")  # noqa: E731

    ids = _ability_ids(text("scripts/npc/npc_ability_ids.txt"))
    units, unit_versions, unit_abilities = _units(text("scripts/npc/npc_units.txt"), build, run_id, kinds)
    abilities, ability_versions, ability_values = _abilities(ability_sources(raw_dir, manifest), ids, build, run_id)
    by_ability = {a["name"].lower(): a["ability_id"] for a in abilities}
    for row in unit_abilities:
        row["ability_id"] = by_ability.get(row["ability_name"].lower())
        row["ability_defined"] = row["ability_name"].lower() in by_ability
    loc = load_localization(raw_dir)
    value_keys: dict[str, set] = {}
    for row in ability_values:
        if row["origin"] != "ability_field":
            value_keys.setdefault(row["ability_name"], set()).add(row["key"])
    texts = _texts(loc, [u["unit_name"] for u in units], value_keys, [a["name"] for a in abilities], build, run_id)
    entities = lane_entities(raw_dir)
    paths = lane_paths(entities, build, run_id)
    assets, entity_assets, asset_failures = portraits(raw_dir, manifest, out_dir / "assets", build, run_id)

    steam = manifest["steam_inf"]
    tables = {
        "game_builds": [{"build_id": build, "patch_label": run["patch_label"], "patch_label_source": run["patch_label_source"],
                         "patch_confidence": run["patch_confidence"], "first_seen": manifest["extracted_at"],
                         "steam_inf": steam, "steam_inf_path": f"install:{STEAM_INF}"}],
        "pipeline_runs": [{**run, "build_id": build, "raw_prefix": f"raw/{build}/{run_id}/"}],
        "run_inputs": [{"run_id": run_id, "source_path": f"{r['container']}:{r['path']}", "sha256": r["sha256"],
                        "bytes": r["bytes"]} for r in manifest["files"]]
                      + [{"run_id": run_id, "source_path": f"install:{c['path']}", "sha256": c["sha256"],
                          "bytes": c["bytes"], "role": c["role"]} for c in manifest["containers"]],
        "units": units, "unit_versions": unit_versions, "unit_abilities": unit_abilities,
        "enemy_timer_cooldowns": enemy_timer_cooldowns(raw_dir, manifest),
        "abilities": abilities, "ability_versions": ability_versions, "ability_values": ability_values,
        "texts": texts, "assets": assets, "entity_assets": entity_assets, "asset_failures": asset_failures,
        "lane_entities": entities, "lane_paths": paths, "value_conflicts": conflicts(unit_versions, rules),
    }
    for name, rows in tables.items():
        write_table(out_dir, name, rows)
    return {name: len(rows) for name, rows in tables.items()}

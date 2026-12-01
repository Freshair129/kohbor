#!/usr/bin/env python3
"""Load one game dataset pipeline run into the Supabase ``game`` schema (supabase/sql/20261129200000_game_dataset.sql).

  python tools/gamedata/load_supabase.py RUN_DIR [--dry-run]            # default: map + validate + report, no network
  python tools/gamedata/load_supabase.py RUN_DIR --emit-sql DIR          # also write ordered, idempotent SQL files
  uv run --with "psycopg[binary]==3.3.8" python tools/gamedata/load_supabase.py RUN_DIR --emit-sql DIR --dsn-env VAR

RUN_DIR is ``<out-root>/<build>/<run-id>/`` with ``run.json`` and ``normalized/*.json`` (tools/gamedata/build.py).
Camps come from ``--rules`` (default apps/desktop/src/assets/game-data/<patch>/rules.json).

Dry run and SQL emission use the standard library only. ``--dsn-env VAR`` reads a Postgres DSN from the environment
variable VAR (the value is never printed or written) and runs the emitted files in order; psycopg (v3) is imported only
then. Every emitted file is one transaction, smaller than 1.5 MB, and safe to run again: identity and versioned rows
use ``insert ... on conflict do nothing`` and the conflict log is replaced for this run_id only. The last file checks
the row counts of this run and then calls ``game.refresh_all()``; a count mismatch (for example rows of another run
already holding the same keys) raises and rolls that file back.

Every mapping decision, dropped column and rejected row is written to the report (``--report``, default
``RUN_DIR/load_report.json``). Emission and loading are refused while any row is rejected.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import sys
import uuid
from collections import Counter, defaultdict
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MAX_FILE_BYTES = 1_500_000
PSYCOPG_PIN = "psycopg[binary]==3.3.8"

STATUSES = ("known", "needs_check", "derived", "assumed", "unknown")
DAMAGE_TYPES = {"DAMAGE_TYPE_PHYSICAL": "physical", "DAMAGE_TYPE_MAGICAL": "magical", "DAMAGE_TYPE_PURE": "pure",
                "DAMAGE_TYPE_HP_REMOVAL": "hp_removal"}
ASSET_KIND_MAP = {"portrait_selection": "portrait"}    # vertical hero-select portrait (panorama/images/heroes/selection)
UNIT_CHECKED_COLS = ("hp", "mana", "attack_rate", "attack_range", "move_speed")
SHA_RE = re.compile(r"^[0-9a-f]{64}$")
INT32 = (-2**31, 2**31 - 1)
INT16 = (-2**15, 2**15 - 1)
INT64 = (-2**63, 2**63 - 1)


# ---------------------------------------------------------------- schema model (mirror of the SQL file)

class Col:
    def __init__(self, name, typ, nullable=True, check=None, check_text=None):
        self.name, self.typ, self.nullable, self.check, self.check_text = name, typ, nullable, check, check_text


def _c(name, typ, nullable=True, check=None, text=None):
    return Col(name, typ, nullable, check, text)


def _ge0(v):
    return v >= 0


def _gt0(v):
    return v > 0


def _version_cols():
    return [_c("valid_from_build", "int", False), _c("valid_to_build", "int")]


def _status_cols():
    return [_c("status", "value_status", False), _c("reason", "text")]


class Table:
    def __init__(self, name, cols, pk, fks=(), uniques=(), exclude=None, row_checks=(), versioned=False,
                 run_scoped=False):
        self.name, self.cols, self.pk, self.fks, self.uniques = name, cols, pk, list(fks), list(uniques)
        self.exclude, self.row_checks, self.versioned, self.run_scoped = exclude, list(row_checks), versioned, run_scoped
        self.colmap = {c.name: c for c in cols}


def _known_or_reason(r):
    return r.get("status") == "known" or r.get("reason") is not None


def _range_ok(r):
    return r.get("valid_to_build") is None or r["valid_to_build"] > r["valid_from_build"]


def _removed_ok(r):
    return r.get("removed_in_build") is None or r["removed_in_build"] > r["added_in_build"]


def _minmax(lo, hi):
    return lambda r: r.get(lo) is None or r.get(hi) is None or r[lo] <= r[hi]


STATUS_RULE = ("status = 'known' or reason is not null", _known_or_reason)
RANGE_RULE = ("valid_to_build is null or valid_to_build > valid_from_build", _range_ok)
BUILD_FK = lambda col: (col, "game_builds", "build_id")  # noqa: E731

TABLES: dict[str, Table] = {}


def _t(*a, **k):
    t = Table(*a, **k)
    TABLES[t.name] = t
    return t


_t("game_builds", [
    _c("build_id", "int", False, _gt0, "build_id > 0"), _c("patch_label", "text"),
    _c("patch_confidence", "text", False, lambda v: v in ("known", "inferred", "unknown"), "patch_confidence in (...)"),
    _c("first_seen", "timestamptz", False)], pk=("build_id",))
_t("pipeline_runs", [
    _c("run_id", "uuid", False), _c("build_id", "int", False), _c("tool_commit", "text", False),
    _c("started_at", "timestamptz", False), _c("finished_at", "timestamptz"),
    _c("state", "text", False, lambda v: v in ("running", "failed", "review", "accepted", "published"), "state in (...)"),
    _c("raw_prefix", "text", False)], pk=("run_id",), fks=[(("build_id",), "game_builds", ("build_id",))],
    row_checks=[("(state = 'running') = (finished_at is null)", lambda r: (r["state"] == "running") == (r.get("finished_at") is None))])
_t("run_inputs", [
    _c("run_id", "uuid", False), _c("source_path", "text", False),
    _c("sha256", "text", False, lambda v: bool(SHA_RE.match(v)), "sha256 ~ '^[0-9a-f]{64}$'"),
    _c("size_bytes", "bigint", True, _ge0, "size_bytes >= 0")], pk=("run_id", "source_path"),
    fks=[(("run_id",), "pipeline_runs", ("run_id",))], run_scoped=True)
_t("entities", [
    _c("entity_type", "text", False, lambda v: v in ("hero", "ability", "item", "unit"), "entity_type in (...)"),
    _c("entity_key", "text", False)], pk=("entity_type", "entity_key"))
_IDENT_TAIL = lambda et: [  # noqa: E731
    _c("entity_type", "text", False, lambda v: v == et, f"entity_type = '{et}'"),
    _c("added_in_build", "int", False), _c("removed_in_build", "int")]
_IDENT_FKS = lambda key: [(("added_in_build",), "game_builds", ("build_id",)), (("removed_in_build",), "game_builds", ("build_id",)),  # noqa: E731
                          (("entity_type", key), "entities", ("entity_type", "entity_key"))]
_t("units", [_c("unit_name", "text", False),
             _c("kind", "text", False, lambda v: v in ("lane", "neutral", "summon", "building", "other"), "kind in (...)"),
             *_IDENT_TAIL("unit")], pk=("unit_name",), fks=_IDENT_FKS("unit_name"),
   row_checks=[("removed_in_build > added_in_build", _removed_ok)])
_t("abilities", [_c("ability_id", "int", False), _c("name", "text", False), *_IDENT_TAIL("ability")],
   pk=("ability_id",), uniques=[("name",)], fks=_IDENT_FKS("name"),
   row_checks=[("removed_in_build > added_in_build", _removed_ok)])
_t("unit_versions", [
    _c("unit_name", "text", False), *_version_cols(),
    _c("hp", "int", True, _ge0, "hp >= 0"), _c("mana", "int", True, _ge0, "mana >= 0"),
    _c("armor", "numeric"), _c("magic_resist", "numeric"), _c("damage_min", "int"), _c("damage_max", "int"),
    _c("attack_rate", "numeric", True, _gt0, "attack_rate > 0"),
    _c("attack_range", "int", True, _ge0, "attack_range >= 0"), _c("move_speed", "int", True, _ge0, "move_speed >= 0"),
    _c("vision_day", "int"), _c("vision_night", "int"), _c("bounty_gold_min", "int"), _c("bounty_gold_max", "int"),
    _c("bounty_xp", "int"), _c("attrs", "jsonb", False), _c("field_status", "jsonb", False),
    _c("run_id", "uuid", False), _c("source_path", "text"), *_status_cols()],
    pk=("unit_name", "valid_from_build"),
    fks=[(("unit_name",), "units", ("unit_name",)), (("valid_from_build",), "game_builds", ("build_id",)),
         (("valid_to_build",), "game_builds", ("build_id",)), (("run_id",), "pipeline_runs", ("run_id",))],
    exclude=("unit_name",), versioned=True, run_scoped=True,
    row_checks=[RANGE_RULE, STATUS_RULE, ("damage_min <= damage_max", _minmax("damage_min", "damage_max")),
                ("bounty_gold_min <= bounty_gold_max", _minmax("bounty_gold_min", "bounty_gold_max"))])
_t("ability_versions", [
    _c("ability_id", "int", False), *_version_cols(), _c("behavior", "text[]"),
    _c("damage_type", "text", True, lambda v: v in ("physical", "magical", "pure", "hp_removal"), "damage_type in (...)"),
    _c("max_level", "smallint", True, _gt0, "max_level > 0"),
    _c("attrs", "jsonb", False), _c("field_status", "jsonb", False),
    _c("run_id", "uuid", False), _c("source_path", "text"), *_status_cols()],
    pk=("ability_id", "valid_from_build"),
    fks=[(("ability_id",), "abilities", ("ability_id",)), (("valid_from_build",), "game_builds", ("build_id",)),
         (("valid_to_build",), "game_builds", ("build_id",)), (("run_id",), "pipeline_runs", ("run_id",))],
    exclude=("ability_id",), versioned=True, run_scoped=True, row_checks=[RANGE_RULE, STATUS_RULE])
_t("ability_values", [
    _c("ability_id", "int", False), _c("valid_from_build", "int", False), _c("key", "text", False),
    _c("level", "smallint", False, lambda v: v >= 1, "level >= 1"), _c("value", "numeric"), *_status_cols()],
    pk=("ability_id", "valid_from_build", "key", "level"),
    fks=[(("ability_id", "valid_from_build"), "ability_versions", ("ability_id", "valid_from_build"))],
    row_checks=[STATUS_RULE, ("value is not null or status in ('unknown','needs_check')",
                              lambda r: r.get("value") is not None or r["status"] in ("unknown", "needs_check"))])
_t("unit_abilities", [
    _c("unit_name", "text", False), _c("ability_id", "int", False), _c("slot", "smallint", False, _ge0, "slot >= 0"),
    *_version_cols(), _c("attrs", "jsonb", False), _c("run_id", "uuid", False)],
    pk=("unit_name", "slot", "valid_from_build"),
    fks=[(("unit_name",), "units", ("unit_name",)), (("ability_id",), "abilities", ("ability_id",)),
         (("valid_from_build",), "game_builds", ("build_id",)), (("valid_to_build",), "game_builds", ("build_id",)),
         (("run_id",), "pipeline_runs", ("run_id",))],
    exclude=("unit_name", "slot"), versioned=True, run_scoped=True, row_checks=[RANGE_RULE])
_t("texts", [
    _c("entity_type", "text", False), _c("entity_key", "text", False), _c("field", "text", False),
    _c("lang", "text", False, lambda v: v in ("th", "en"), "lang in ('th','en')"), *_version_cols(),
    _c("body", "text"), _c("run_id", "uuid", False), _c("source_path", "text"), *_status_cols()],
    pk=("entity_type", "entity_key", "field", "lang", "valid_from_build"),
    fks=[(("entity_type", "entity_key"), "entities", ("entity_type", "entity_key")),
         (("valid_from_build",), "game_builds", ("build_id",)), (("valid_to_build",), "game_builds", ("build_id",)),
         (("run_id",), "pipeline_runs", ("run_id",))],
    exclude=("entity_type", "entity_key", "field", "lang"), versioned=True, run_scoped=True,
    row_checks=[RANGE_RULE, STATUS_RULE, ("body is not null or status <> 'known'",
                                          lambda r: r.get("body") is not None or r["status"] != "known")])
_t("assets", [
    _c("sha256", "text", False, lambda v: bool(SHA_RE.match(v)), "sha256 ~ '^[0-9a-f]{64}$'"),
    _c("mime", "text", False, lambda v: v in ("image/png", "image/webp"), "mime in ('image/png','image/webp')"),
    _c("width", "int", True, _gt0, "width > 0"), _c("height", "int", True, _gt0, "height > 0"),
    _c("storage_path", "text", False)], pk=("sha256",), uniques=[("storage_path",)])
_t("entity_assets", [
    _c("entity_type", "text", False), _c("entity_key", "text", False),
    _c("kind", "text", False, lambda v: v in ("portrait", "portrait_landscape", "icon", "minimap"), "kind in (...)"),
    *_version_cols(), _c("sha256", "text"), _c("run_id", "uuid", False), _c("source_path", "text"), *_status_cols()],
    pk=("entity_type", "entity_key", "kind", "valid_from_build"),
    fks=[(("entity_type", "entity_key"), "entities", ("entity_type", "entity_key")), (("sha256",), "assets", ("sha256",)),
         (("valid_from_build",), "game_builds", ("build_id",)), (("valid_to_build",), "game_builds", ("build_id",)),
         (("run_id",), "pipeline_runs", ("run_id",))],
    exclude=("entity_type", "entity_key", "kind"), versioned=True, run_scoped=True,
    row_checks=[RANGE_RULE, STATUS_RULE, ("sha256 is not null or status <> 'known'",
                                          lambda r: r.get("sha256") is not None or r["status"] != "known")])
_t("lane_paths", [
    _c("lane", "text", False, lambda v: v in ("top", "mid", "bot"), "lane in (...)"),
    _c("side", "text", False, lambda v: v in ("radiant", "dire"), "side in (...)"), *_version_cols(),
    _c("route_length", "numeric", True, _gt0, "route_length > 0"),
    _c("length_to_river", "numeric", True, _gt0, "length_to_river > 0"),
    _c("observed_travel_s", "numeric", True, _gt0, "observed_travel_s > 0"),
    _c("clash", "jsonb"), _c("polyline", "jsonb"), _c("attrs", "jsonb", False), _c("source", "text"),
    _c("run_id", "uuid", False), *_status_cols()],
    pk=("lane", "side", "valid_from_build"),
    fks=[(("valid_from_build",), "game_builds", ("build_id",)), (("valid_to_build",), "game_builds", ("build_id",)),
         (("run_id",), "pipeline_runs", ("run_id",))],
    exclude=("lane", "side"), versioned=True, run_scoped=True, row_checks=[RANGE_RULE, STATUS_RULE])
_t("value_conflicts", [
    _c("run_id", "uuid", False), _c("table_name", "text", False), _c("row_key", "jsonb", False),
    _c("field", "text", False), _c("candidates", "jsonb", False), _c("resolution", "text"),
    _c("resolved_by", "text"), _c("resolved_at", "timestamptz")], pk=(),
    fks=[(("run_id",), "pipeline_runs", ("run_id",))], run_scoped=True,
    row_checks=[("resolution is null or (resolved_by and resolved_at not null)",
                 lambda r: r.get("resolution") is None or (r.get("resolved_by") is not None and r.get("resolved_at") is not None))])
_t("camp_ids", [_c("camp_id", "text", False)], pk=("camp_id",))
_t("camps", [
    _c("camp_id", "text", False), *_version_cols(), _c("zone", "text", False),
    _c("size", "text", False, lambda v: v in ("small", "medium", "large", "ancient", "river"), "size in (...)"),
    _c("x", "numeric", False), _c("y", "numeric", False), _c("source", "text", False),
    _c("run_id", "uuid", False), *_status_cols(), _c("ordinal", "smallint", False, _gt0, "ordinal > 0")],
    pk=("camp_id", "valid_from_build"),
    fks=[(("camp_id",), "camp_ids", ("camp_id",)), (("valid_from_build",), "game_builds", ("build_id",)),
         (("valid_to_build",), "game_builds", ("build_id",)), (("run_id",), "pipeline_runs", ("run_id",))],
    exclude=("camp_id",), versioned=True, run_scoped=True, row_checks=[RANGE_RULE, STATUS_RULE])
# camps also carries exclude (zone, ordinal) over build_range; checked separately in validate().

# Load order (FK order). Tables of the schema that this run does not fill (heroes, items, hero_versions,
# item_versions, hero_abilities, rule_facts, unit_growth_rules, unit_sources, unit_tags) are reported as 0 rows.
LOAD_ORDER = ["game_builds", "pipeline_runs", "run_inputs", "entities", "units", "abilities", "unit_versions",
              "ability_versions", "ability_values", "unit_abilities", "texts", "assets", "entity_assets", "lane_paths",
              "value_conflicts", "camp_ids", "camps"]
UNFILLED = ["heroes", "items", "hero_versions", "item_versions", "hero_abilities", "rule_facts", "unit_growth_rules",
            "unit_sources", "unit_tags"]


# ---------------------------------------------------------------- mapping

class Mapping:
    def __init__(self):
        self.rows: dict[str, list[dict]] = {t: [] for t in LOAD_ORDER}
        self.decisions: list[dict] = []
        self.dropped: dict[str, dict] = {}
        self.rejected: list[dict] = []
        self.inputs: dict = {}

    def decide(self, code: str, text: str, count: int | None = None, examples=None):
        d = {"code": code, "decision": text}
        if count is not None:
            d["rows"] = count
        if examples:
            d["examples"] = examples[:10]
        self.decisions.append(d)

    def drop(self, table: str, column: str, why: str, count: int):
        if count:
            self.dropped.setdefault(table, {})[column] = {"rows": count, "why": why}

    def reject(self, table: str, row: dict, why: str):
        self.rejected.append({"table": table, "why": why, "row": _short(row)})


def _short(row: dict) -> dict:
    out = {}
    for k, v in row.items():
        s = json.dumps(v, ensure_ascii=False, default=str)
        out[k] = v if len(s) <= 200 else s[:200] + "..."
    return out


def _load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def _sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _count_extra(rows: list[dict], allowed: set[str]) -> Counter:
    c = Counter()
    for r in rows:
        for k in r:
            if k not in allowed:
                c[k] += 1
    return c


def _drop_extras(m: Mapping, table: str, rows: list[dict], used: set[str], why: dict[str, str]):
    for col, n in sorted(_count_extra(rows, used).items()):
        m.drop(table, col, why.get(col, "no column in the schema and the table has no attrs"), n)


def _add_attr(m: Mapping, table: str, row: dict, attrs: dict, key: str, value) -> bool:
    if key in attrs:
        m.reject(table, row, f"attrs already holds key {key!r}; the loader would overwrite source data")
        return False
    attrs[key] = value
    return True


def map_run(run_dir: Path, rules_path: Path | None) -> Mapping:
    m = Mapping()
    norm = run_dir / "normalized"
    run = _load_json(run_dir / "run.json")
    m.inputs["run_json_sha256"] = _sha256_file(run_dir / "run.json")
    m.inputs["normalized"] = {p.name: _sha256_file(p) for p in sorted(norm.glob("*.json"))}

    def table(name):
        p = norm / f"{name}.json"
        return _load_json(p) if p.exists() else []

    run_id = run["run_id"]
    build = run["build_id"]

    # game_builds
    gb = table("game_builds")
    for r in gb:
        m.rows["game_builds"].append({k: r.get(k) for k in ("build_id", "patch_label", "patch_confidence", "first_seen")})
    _drop_extras(m, "game_builds", gb, {"build_id", "patch_label", "patch_confidence", "first_seen"},
                 {"patch_label_source": "provenance note; the schema has no column (kept in run.json)",
                  "steam_inf": "raw steam.inf fields; kept in the raw layer and run_inputs",
                  "steam_inf_path": "kept as a run_inputs source_path"})

    # pipeline_runs: state and finished_at from run.json (the normalized row is written while the run is running)
    pr = table("pipeline_runs")
    for r in pr:
        row = {"run_id": r["run_id"], "build_id": r["build_id"], "tool_commit": r["tool_commit"],
               "started_at": run.get("started_at", r["started_at"]), "finished_at": run.get("finished_at"),
               "state": run.get("state"), "raw_prefix": r["raw_prefix"]}
        if r.get("state") != row["state"] or r.get("finished_at") != row["finished_at"]:
            m.decide("RUN_STATE_FROM_RUN_JSON",
                     f"pipeline_runs.state/finished_at taken from run.json ({row['state']!r}, {row['finished_at']!r}); "
                     f"normalized/pipeline_runs.json was written mid-run ({r.get('state')!r}, {r.get('finished_at')!r})")
        m.rows["pipeline_runs"].append(row)
    _drop_extras(m, "pipeline_runs", pr, {"run_id", "build_id", "tool_commit", "started_at", "finished_at", "state",
                                          "raw_prefix"},
                 {"patch_label": "stored on game_builds", "patch_confidence": "stored on game_builds",
                  "patch_label_source": "kept in run.json", "raw_manifest_sha256": "kept in run.json and the raw layer"})

    # run_inputs
    ri = table("run_inputs")
    for r in ri:
        m.rows["run_inputs"].append({"run_id": r["run_id"], "source_path": r["source_path"], "sha256": r["sha256"],
                                     "size_bytes": r.get("bytes")})
    m.decide("RUN_INPUTS_BYTES", "run_inputs.bytes -> size_bytes", len(ri))
    _drop_extras(m, "run_inputs", ri, {"run_id", "source_path", "sha256", "bytes"},
                 {"role": "label of the two VPK directory inputs; no column"})

    # units + entities
    units = table("units")
    added_default = 0
    for r in units:
        added = r.get("added_in_build")
        if added is None:
            added, added_default = build, added_default + 1
        m.rows["units"].append({"unit_name": r["unit_name"], "kind": r["kind"], "entity_type": "unit",
                                "added_in_build": added, "removed_in_build": r.get("removed_in_build")})
        m.rows["entities"].append({"entity_type": "unit", "entity_key": r["unit_name"]})

    # abilities: resolve id collisions and missing ids
    abilities = table("abilities")
    versions = table("ability_versions")
    values = table("ability_values")
    version_by_name = {v["ability_name"]: v for v in versions}
    value_count = Counter(v["ability_name"] for v in values)
    by_id: dict[int, list[dict]] = defaultdict(list)
    unresolved: dict[str, str] = {}                          # ability name -> reason (no abilities row)
    for r in abilities:
        m.rows["entities"].append({"entity_type": "ability", "entity_key": r["name"]})
        if r.get("ability_id") is None:
            unresolved[r["name"]] = r.get("id_reason") or "ID_NOT_IN_SOURCE"
        else:
            by_id[r["ability_id"]].append(r)
    for aid, group in sorted(by_id.items()):
        if len(group) < 2:
            continue

        def weight(a):
            v = version_by_name.get(a["name"], {})
            return (len(v.get("attrs") or {}) + value_count[a["name"]] + (1 if v.get("behavior") else 0))

        ranked = sorted(group, key=lambda a: -weight(a))     # stable: file order breaks ties
        keep = ranked[0]
        for loser in ranked[1:]:
            unresolved[loser["name"]] = "ABILITY_ID_COLLISION"
        m.decide("ABILITY_ID_COLLISION",
                 f"ability_id {aid} is shared by {[a['name'] for a in group]} (ids come from npc_ability_ids.txt). "
                 f"Kept {keep['name']!r} (the definition with the most fields/values; file order breaks ties); "
                 f"{[a['name'] for a in ranked[1:]]} keep their game.entities row (texts/assets may reference them) "
                 f"but get no abilities/ability_versions/ability_values rows until a unique id is sourced",
                 len(group) - 1, [a["name"] for a in ranked[1:]])
    for name, why in unresolved.items():
        if why != "ABILITY_ID_COLLISION":
            m.decide("ABILITY_ID_UNKNOWN", f"{name!r} has no ability id ({why}); entity row only", 1, [name])
    ab_added_default = 0
    id_by_name: dict[str, int] = {}
    for r in abilities:
        if r["name"] in unresolved:
            continue
        added = r.get("added_in_build")
        if added is None:
            added, ab_added_default = build, ab_added_default + 1
        id_by_name[r["name"]] = r["ability_id"]
        m.rows["abilities"].append({"ability_id": r["ability_id"], "name": r["name"], "entity_type": "ability",
                                    "added_in_build": added, "removed_in_build": r.get("removed_in_build")})
    m.decide("ADDED_IN_BUILD_DEFAULT",
             f"added_in_build null -> {build} (the first ingested build that contains the entity, as the schema "
             f"documents; not the real release)", added_default + ab_added_default)
    also_defined = {r["name"]: r["also_defined_in"] for r in abilities if r.get("also_defined_in")}
    _drop_extras(m, "abilities", abilities, {"ability_id", "name", "added_in_build", "removed_in_build", "id_reason",
                                             "also_defined_in"}, {})
    m.drop("abilities", "id_reason", "no column; a non-null id_reason means no id, reported as ABILITY_ID_UNKNOWN", sum(
        1 for r in abilities if "id_reason" in r))

    # ability_values: level, duplicates, value_attrs
    value_attrs: dict[str, dict] = defaultdict(dict)          # ability name -> key -> attrs (or level -> attrs)
    levelless: dict[str, list] = defaultdict(list)
    grouped: dict[tuple, list[dict]] = defaultdict(list)
    skipped_unresolved = 0
    level_defaulted = []
    for v in values:
        name = v["ability_name"]
        if name in unresolved:
            skipped_unresolved += 1
            continue
        level = v.get("level")
        if level is None:
            level = 1
            levelless[name].append(v["key"])
            level_defaulted.append(f"{name}.{v['key']}")
        if v.get("value_attrs"):
            value_attrs[name].setdefault(v["key"], {})[str(level)] = v["value_attrs"]
        grouped[(id_by_name.get(name, v["ability_id"]), v["valid_from_build"], v["key"], level)].append(v)
    if skipped_unresolved:
        m.decide("ABILITY_VALUES_OF_UNRESOLVED", "ability_values of abilities without a unique id are not loaded",
                 skipped_unresolved)
    m.decide("ABILITY_VALUE_LEVEL_ABSENT",
             "ability_values with level null (value not readable per level) -> level 1; the key is listed in "
             "ability_versions.attrs.value_level_absent so level 1 is not read as a real per-level value",
             len(level_defaulted), level_defaulted)
    conflicts_extra = []
    dup_examples = []
    for pk, rows in sorted(grouped.items(), key=lambda kv: (kv[0][0], kv[0][1], kv[0][2], kv[0][3])):
        chosen = rows[0]
        if len(rows) > 1:
            pref = [r for r in rows if r.get("origin") == "AbilityValues"] or rows
            chosen = pref[0]
            distinct = {json.dumps(r.get("value")) for r in rows}
            dup_examples.append(f"{chosen['ability_name']}.{pk[2]}[{pk[3]}]={[r.get('value') for r in rows]}")
            if len(distinct) > 1:
                conflicts_extra.append({
                    "run_id": run_id, "table_name": "ability_values",
                    "row_key": {"ability_id": pk[0], "valid_from_build": pk[1], "key": pk[2], "level": pk[3]},
                    "field": "value",
                    "candidates": [{"source": f"{r.get('origin')} {r.get('source_path')}", "value": r.get("value"),
                                    "raw": r.get("raw")} for r in rows],
                    "resolution": None, "resolved_by": None, "resolved_at": None})
                chosen = {**chosen, "status": "needs_check", "reason": "CONFLICTING_SOURCES"}
        m.rows["ability_values"].append({"ability_id": pk[0], "valid_from_build": pk[1], "key": pk[2], "level": pk[3],
                                         "value": chosen.get("value"), "status": chosen["status"],
                                         "reason": chosen.get("reason")})
    if dup_examples:
        m.decide("ABILITY_VALUE_DUPLICATE_KEY",
                 "the same key is defined both as an ability field and in AbilityValues: keep the AbilityValues row "
                 "(it overrides the field in game); equal values -> status unchanged; different values -> "
                 "status needs_check, reason CONFLICTING_SOURCES and a value_conflicts row with both candidates",
                 len(dup_examples), dup_examples)
    _drop_extras(m, "ability_values", values, {"ability_id", "valid_from_build", "key", "level", "value", "status",
                                               "reason", "value_attrs"},
                 {"ability_name": "redundant with abilities.name", "origin": "AbilityValues vs ability_field; used to "
                  "resolve duplicates", "raw": "source text; reproducible from the raw layer",
                  "run_id": "no column; the row belongs to its ability_versions row (run_id there)",
                  "source_path": "no column; same file as ability_versions.source_path"})
    m.decide("ABILITY_VALUE_ATTRS", "ability_values.value_attrs (talent/facet modifiers) -> "
             "ability_versions.attrs.value_attrs[key][level] (ability_values has no attrs column)",
             sum(1 for v in values if v.get("value_attrs") and v["ability_name"] not in unresolved))

    # ability_versions
    dt_none, dt_absent, dt_unmapped, ml_zero = [], [], [], []
    for v in versions:
        name = v["ability_name"]
        if name in unresolved:
            continue
        attrs = dict(v.get("attrs") or {})
        fs: dict = {}
        ok = True
        if name in also_defined:
            ok &= _add_attr(m, "ability_versions", v, attrs, "also_defined_in", also_defined[name])
        if name in value_attrs:
            ok &= _add_attr(m, "ability_versions", v, attrs, "value_attrs", value_attrs[name])
        if name in levelless:
            ok &= _add_attr(m, "ability_versions", v, attrs, "value_level_absent", sorted(set(levelless[name])))
        raw_dt = v.get("damage_type")
        if raw_dt is None:
            dt = None
            fs["damage_type"] = {"status": "unknown", "reason": "ABSENT_IN_SOURCE"}
            dt_absent.append(name)
        elif raw_dt == "DAMAGE_TYPE_NONE":
            dt = None
            fs["damage_type"] = {"status": "known", "reason": "SOURCE_DECLARES_NONE", "raw": raw_dt}
            dt_none.append(name)
        elif raw_dt in DAMAGE_TYPES:
            dt = DAMAGE_TYPES[raw_dt]
        else:
            dt = None
            fs["damage_type"] = {"status": "needs_check", "reason": "UNMAPPED_DAMAGE_TYPE", "raw": raw_dt}
            dt_unmapped.append(f"{name}:{raw_dt}")
        max_level = v.get("max_level")
        if max_level is not None and max_level <= 0:
            fs["max_level"] = {"status": "needs_check", "reason": "SOURCE_VALUE_NOT_POSITIVE", "raw": max_level}
            ml_zero.append(name)
            max_level = None
        if not ok:
            continue
        m.rows["ability_versions"].append({
            "ability_id": id_by_name[name], "valid_from_build": v["valid_from_build"],
            "valid_to_build": v.get("valid_to_build"), "behavior": v.get("behavior"), "damage_type": dt,
            "max_level": max_level, "attrs": attrs, "field_status": fs, "run_id": v["run_id"],
            "source_path": v.get("source_path"), "status": v["status"], "reason": v.get("reason")})
    m.decide("DAMAGE_TYPE_MAP", "DAMAGE_TYPE_PHYSICAL/MAGICAL/PURE/HP_REMOVAL -> physical/magical/pure/hp_removal",
             sum(1 for v in versions if v.get("damage_type") in DAMAGE_TYPES and v["ability_name"] not in unresolved))
    m.decide("DAMAGE_TYPE_NONE", "DAMAGE_TYPE_NONE -> NULL, field_status.damage_type = {status: known, reason: "
             "SOURCE_DECLARES_NONE, raw}", len(dt_none), dt_none)
    m.decide("DAMAGE_TYPE_ABSENT", "no AbilityUnitDamageType -> NULL, field_status.damage_type = "
             "{status: unknown, reason: ABSENT_IN_SOURCE}", len(dt_absent))
    if dt_unmapped:
        m.decide("DAMAGE_TYPE_UNMAPPED", "damage type outside the schema check -> NULL with field_status needs_check; "
                 "needs migration M-DAMAGE-TYPE (see recommended_migrations)", len(dt_unmapped), dt_unmapped)
    m.decide("MAX_LEVEL_NOT_POSITIVE", "MaxLevel <= 0 (schema: max_level > 0) -> NULL, field_status.max_level = "
             "{status: needs_check, reason: SOURCE_VALUE_NOT_POSITIVE, raw}", len(ml_zero), ml_zero)
    if also_defined:
        m.decide("ABILITY_ALSO_DEFINED_IN", "abilities.also_defined_in (a second definition, first one kept) -> "
                 "ability_versions.attrs.also_defined_in", len(also_defined), list(also_defined))
    _drop_extras(m, "ability_versions", versions, set(TABLES["ability_versions"].colmap) | {"ability_name"}, {})
    m.drop("ability_versions", "ability_name", "redundant with abilities.name", len(versions))

    # unit_abilities (unresolved ability ids -> unit_versions.attrs.unresolved_abilities)
    ua = table("unit_abilities")
    unresolved_ua: dict[str, list] = defaultdict(list)
    for r in ua:
        name = r["ability_name"]
        if r.get("ability_id") is None or name in unresolved or name not in id_by_name:
            unresolved_ua[r["unit_name"]].append({"slot": r["slot"], "ability_name": name,
                                                  "ability_defined": r.get("ability_defined"),
                                                  "reason": unresolved.get(name) or
                                                  ("ABILITY_NOT_DEFINED" if not r.get("ability_defined") else
                                                   "ABILITY_ID_UNKNOWN")})
            continue
        m.rows["unit_abilities"].append({
            "unit_name": r["unit_name"], "ability_id": id_by_name[name], "slot": r["slot"],
            "valid_from_build": r["valid_from_build"], "valid_to_build": r.get("valid_to_build"),
            "attrs": {"ability_name": name, "ability_defined": r.get("ability_defined")}, "run_id": r["run_id"]})
    m.decide("UNIT_ABILITY_ATTRS", "unit_abilities.ability_name/ability_defined -> attrs", len(m.rows["unit_abilities"]))
    n_unres = sum(len(v) for v in unresolved_ua.values())
    m.decide("UNIT_ABILITY_UNRESOLVED", "unit ability slots whose ability has no id (ability_id is NOT NULL) -> "
             "unit_versions.attrs.unresolved_abilities [{slot, ability_name, ability_defined, reason}]", n_unres,
             [f"{u}:{a['slot']}:{a['ability_name']}" for u, lst in unresolved_ua.items() for a in lst])

    # unit_versions
    uv = table("unit_versions")
    known_meta_dropped = 0
    out_of_range: list[str] = []
    for r in uv:
        attrs = dict(r.get("attrs") or {})
        ok = True
        if "level" in r:
            ok &= _add_attr(m, "unit_versions", r, attrs, "level", r["level"])
        if r["unit_name"] in unresolved_ua:
            ok &= _add_attr(m, "unit_versions", r, attrs, "unresolved_abilities", unresolved_ua[r["unit_name"]])
        fs = {}
        for col, meta in (r.get("field_meta") or {}).items():
            if isinstance(meta, dict) and meta.get("status") == "known":
                known_meta_dropped += 1
                continue
            fs[col] = meta
        if not ok:
            continue
        row = {c: r.get(c) for c in TABLES["unit_versions"].colmap if c not in ("attrs", "field_status")}
        for col in UNIT_CHECKED_COLS:
            c = TABLES["unit_versions"].colmap[col]
            v = row.get(col)
            if v is not None and _type_ok(c, v) is None and not c.check(v):
                prior = fs.get(col) if isinstance(fs.get(col), dict) else {}
                fs[col] = {**prior, "status": "needs_check", "reason": "SOURCE_VALUE_OUTSIDE_SCHEMA_CHECK", "raw": v,
                           "check": c.check_text}
                out_of_range.append(f"{r['unit_name']}.{col}={v}")
                row[col] = None
        row.update(attrs=attrs, field_status=fs)
        m.rows["unit_versions"].append(row)
    m.decide("UNIT_FIELD_META", "unit_versions.field_meta -> field_status, keeping only entries whose status is not "
             "'known' (the schema stores per-column status where not known)", len(uv))
    m.drop("unit_versions", "field_meta[status=known]", "known entries only repeat the KV key name", known_meta_dropped)
    m.decide("UNIT_VALUE_OUTSIDE_CHECK", "unit_versions values the schema check refuses (e.g. attack_rate 0 for units "
             "that cannot attack) -> NULL, field_status[col] = {status: needs_check, reason: "
             "SOURCE_VALUE_OUTSIDE_SCHEMA_CHECK, raw, check}", len(out_of_range), out_of_range)
    m.decide("UNIT_LEVEL_ATTR", "unit_versions.level -> attrs.level (no column)", sum(1 for r in uv if "level" in r))
    _drop_extras(m, "unit_versions", uv, set(TABLES["unit_versions"].colmap) | {"field_meta", "level"}, {})

    # texts
    tx = table("texts")
    t_empty, t_null = [], []
    for r in tx:
        body = r.get("body")
        if body is None:
            status, reason = "unknown", "ABSENT_IN_SOURCE"
            t_null.append(r)
        elif body == "":
            body, status, reason = None, "unknown", "EMPTY_IN_SOURCE"
            t_empty.append(f"{r['entity_key']}.{r['field']}.{r['lang']}")
        else:
            status, reason = "known", None
        m.rows["texts"].append({
            "entity_type": r["entity_type"], "entity_key": r["entity_key"], "field": r["field"], "lang": r["lang"],
            "valid_from_build": r["valid_from_build"], "valid_to_build": r.get("valid_to_build"), "body": body,
            "run_id": r["run_id"], "source_path": r.get("source_path"), "status": status, "reason": reason})
    m.decide("TEXT_STATUS", "texts carry no status: body non-empty -> known; body null -> unknown/ABSENT_IN_SOURCE; "
             "body '' -> body NULL, unknown/EMPTY_IN_SOURCE", len(tx), t_empty)
    _drop_extras(m, "texts", tx, set(TABLES["texts"].colmap),
                 {"token": "localization token; reproducible from entity_key/field and the raw layer"})

    # assets / entity_assets
    assets = table("assets")
    for r in assets:
        m.rows["assets"].append({k: r.get(k) for k in ("sha256", "mime", "width", "height", "storage_path")})
    _drop_extras(m, "assets", assets, {"sha256", "mime", "width", "height", "storage_path"},
                 {"bytes": "file size; no column (the file is addressed by sha256)"})
    ea = table("entity_assets")
    kind_mapped = []
    for r in ea:
        kind = ASSET_KIND_MAP.get(r["kind"], r["kind"])
        if kind != r["kind"]:
            kind_mapped.append(f"{r['entity_key']}:{r['kind']}->{kind}")
        status = r.get("status") or ("known" if r.get("sha256") else "unknown")
        reason = r.get("reason") if r.get("status") else (None if r.get("sha256") else "ASSET_NOT_DECODED")
        m.rows["entity_assets"].append({
            "entity_type": r["entity_type"], "entity_key": r["entity_key"], "kind": kind,
            "valid_from_build": r["valid_from_build"], "valid_to_build": r.get("valid_to_build"),
            "sha256": r.get("sha256"), "run_id": r["run_id"], "source_path": r.get("source_path"),
            "status": status, "reason": reason})
    m.decide("ENTITY_ASSET_STATUS", "entity_assets carry no status: sha256 present -> known, else unknown/"
             "ASSET_NOT_DECODED", len(ea))
    if kind_mapped:
        m.decide("ASSET_KIND_PORTRAIT_SELECTION", "kind portrait_selection (panorama/images/heroes/selection, the "
                 "vertical portrait) -> 'portrait' (schema set portrait/portrait_landscape/icon/minimap); the "
                 "original folder stays visible in source_path. Optional migration M-ASSET-KIND keeps the game name.",
                 len(kind_mapped), kind_mapped)
    _drop_extras(m, "entity_assets", ea, set(TABLES["entity_assets"].colmap),
                 {"format_code": "texture decoder format; no column", "source_sha256": "hash of the .vtex_c source; "
                  "no column (see M-ATTRS)", "ycocg_converted": "decoder flag; no column"})

    # lane_paths
    lp = table("lane_paths")
    lane_known = {"lane", "side", "valid_from_build", "valid_to_build", "route_length", "route_length_2d",
                  "length_to_river", "observed_travel_s", "clash", "polyline", "source", "run_id", "status", "reason"}
    for r in lp:
        reason = r.get("reason")
        if r["status"] != "known" and not reason and r.get("observation"):
            reason = "REPLAY_MEASURED: %s replay(s); method and replays in attrs.observation" % (
                r["observation"].get("replay_count", "?"))
        attrs = {k: v for k, v in r.items() if k not in lane_known and v is not None}
        m.rows["lane_paths"].append({
            "attrs": attrs,
            "lane": r["lane"], "side": r["side"], "valid_from_build": r["valid_from_build"],
            "valid_to_build": r.get("valid_to_build"), "route_length": r.get("route_length", r.get("route_length_2d")),
            "length_to_river": r.get("length_to_river"), "observed_travel_s": r.get("observed_travel_s"),
            "clash": r.get("clash"), "polyline": r.get("polyline"), "source": r.get("source"), "run_id": r["run_id"],
            "status": r["status"], "reason": reason})
    m.decide("LANE_REPLAY_REASON", "derived lane rows without a reason get REPLAY_MEASURED; all other "
             "lane fields (observation, route_method, waypoints, ...) go to lane_paths.attrs",
             sum(1 for r in lp if r["status"] != "known" and not r.get("reason") and r.get("observation")))
    m.decide("LANE_ROUTE_LENGTH", "lane_paths.route_length_2d -> route_length (horizontal length, see route_method)",
             sum(1 for r in lp if "route_length_2d" in r))
    _drop_extras(m, "lane_paths", lp, set(TABLES["lane_paths"].colmap) | {"route_length_2d"},
                 {"route_method": "how route_length was measured; no column (see M-ATTRS)",
                  "waypoints": "path_corner names; reproducible from the map entities (see M-ATTRS)"})

    # value_conflicts
    vc = table("value_conflicts")
    for r in vc:
        m.rows["value_conflicts"].append({
            "run_id": r.get("run_id", run_id), "table_name": r["table_name"], "row_key": r["row_key"],
            "field": r["field"], "candidates": r.get("candidates", r.get("values")), "resolution": r.get("resolution"),
            "resolved_by": r.get("resolved_by"), "resolved_at": r.get("resolved_at")})
    m.rows["value_conflicts"].extend(conflicts_extra)
    m.decide("VALUE_CONFLICTS_CANDIDATES", "value_conflicts.values -> candidates; run_id from run.json; plus the "
             "ability_values duplicates with different values", len(vc) + len(conflicts_extra))
    _drop_extras(m, "value_conflicts", vc, set(TABLES["value_conflicts"].colmap) | {"values"},
                 {"origin": "where the conflict was found (e.g. 'rules.json needs_check'); no column"})

    # lane_entities: no table
    le = table("lane_entities")
    if le:
        m.drop("lane_entities", "*", "no table in the schema; the lane geometry is in lane_paths", len(le))
    af = table("asset_failures")
    if af:
        m.drop("asset_failures", "*", "no table; failures are visible as entity_assets with status unknown", len(af))

    # camps from rules.json
    if rules_path is None:
        patch = run.get("patch_label")
        rules_path = ROOT / "apps" / "desktop" / "src" / "assets" / "game-data" / str(patch) / "rules.json"
    if rules_path.exists():
        m.inputs["rules_json"] = {"path": str(rules_path), "sha256": _sha256_file(rules_path)}
        rules = _load_json(rules_path)
        rule_builds = (rules.get("builds") or [])
        camps = rules.get("camps") or []
        if rule_builds and build not in rule_builds:
            m.decide("CAMPS_SKIPPED", f"rules.json builds {rule_builds} do not include {build}; camps not loaded",
                     len(camps))
            camps = []
        by_zone: dict[str, list] = defaultdict(list)
        for c in camps:
            by_zone[c["zone"]].append(int(c["id"]))
        code_mismatch = []
        for c in sorted(camps, key=lambda c: int(c["id"])):
            ordinal = sorted(by_zone[c["zone"]]).index(int(c["id"])) + 1
            if c.get("code") and c["code"] != f"{c['zone']}-{ordinal}":
                code_mismatch.append(f"{c['id']}:{c['code']}!={c['zone']}-{ordinal}")
            cid = str(c["id"])
            m.rows["camp_ids"].append({"camp_id": cid})
            m.rows["camps"].append({
                "camp_id": cid, "valid_from_build": build, "valid_to_build": None, "zone": c["zone"],
                "size": c["size"], "x": c["x"], "y": c["y"],
                "source": f"rules.json camps ({c.get('source')}); zone: {c.get('zone_source')}",
                "run_id": run_id, "status": "derived",
                "reason": "FROM_KOHBOR_RULES_REPLAY_POSITIONS: positions/size observed in a parsed 7.42 replay, "
                          "zone assigned by a Kohbor decision; not read from this run's game files",
                "ordinal": ordinal})
        m.decide("CAMPS_FROM_RULES", f"camps + camp_ids from {rules_path.name} (camp_id = str(id)); ordinal = 1-based "
                 "order of the numeric id inside its zone; status derived with reason (positions come from a "
                 "replay, zones from DEC-REPLAY-UX-20261128)", len(camps))
        if code_mismatch:
            m.decide("CAMP_CODE_MISMATCH", "rules.json code differs from zone-ordinal; the schema code column is "
                     "generated from zone and ordinal", len(code_mismatch), code_mismatch)
    else:
        m.decide("CAMPS_SKIPPED", f"rules file not found: {rules_path}; camps not loaded", 0)

    # expected counts from run.json, for the report
    m.inputs["run_json_normalized_counts"] = run.get("normalized_counts")
    for t in m.rows:
        m.rows[t].sort(key=lambda r, t=t: _sort_key(t, r))
    return m


def _sort_key(table: str, row: dict):
    t = TABLES[table]
    cols = t.pk or tuple(c.name for c in t.cols if c.typ != "jsonb")
    out = []
    for c in cols:
        v = row.get(c)
        out.append((v is None, json.dumps(v, sort_keys=True, ensure_ascii=False, default=str) if not isinstance(v, int)
                    else f"{v:+021d}"))
    if not t.pk:
        out.append(json.dumps(row, sort_keys=True, ensure_ascii=False, default=str))
    return out


# ---------------------------------------------------------------- validation

def _type_ok(col: Col, v) -> str | None:
    t = col.typ
    if t in ("int", "smallint", "bigint"):
        if isinstance(v, bool) or not isinstance(v, int):
            return f"{col.name}: expected {t}, got {type(v).__name__}"
        lo, hi = {"int": INT32, "smallint": INT16, "bigint": INT64}[t]
        if not lo <= v <= hi:
            return f"{col.name}: {v} out of {t} range"
    elif t == "numeric":
        if isinstance(v, bool) or not isinstance(v, (int, float)) or (isinstance(v, float) and not math.isfinite(v)):
            return f"{col.name}: expected finite number, got {v!r}"
    elif t in ("text", "value_status"):
        if not isinstance(v, str):
            return f"{col.name}: expected text, got {type(v).__name__}"
        if "\x00" in v:
            return f"{col.name}: NUL character"
        if t == "value_status" and v not in STATUSES:
            return f"{col.name}: {v!r} is not a game.value_status"
    elif t == "uuid":
        try:
            uuid.UUID(str(v))
        except ValueError:
            return f"{col.name}: {v!r} is not a uuid"
    elif t == "timestamptz":
        try:
            datetime.fromisoformat(str(v).replace("Z", "+00:00"))
        except ValueError:
            return f"{col.name}: {v!r} is not an ISO timestamp"
    elif t == "jsonb":
        try:
            s = json.dumps(v, allow_nan=False)
        except (TypeError, ValueError) as e:
            return f"{col.name}: not JSON ({e})"
        if "\\u0000" in s:
            return f"{col.name}: NUL in JSON"
    elif t == "text[]":
        if not isinstance(v, list) or not all(isinstance(x, str) and "\x00" not in x for x in v):
            return f"{col.name}: expected a list of text"
    elif t == "boolean":
        if not isinstance(v, bool):
            return f"{col.name}: expected boolean"
    return None


def _ranges_overlap(a_from, a_to, b_from, b_to) -> bool:
    a_to = math.inf if a_to is None else a_to
    b_to = math.inf if b_to is None else b_to
    return a_from < b_to and b_from < a_to


def validate(m: Mapping) -> dict[str, int]:
    """Check every row against the schema. Rejected rows are removed from m.rows and listed in m.rejected."""
    keysets: dict[str, set] = {}
    for name in LOAD_ORDER:
        t = TABLES[name]
        good = []
        seen_pk: set = set()
        seen_uq: dict = {u: set() for u in t.uniques}
        for row in m.rows[name]:
            errs = []
            extra = set(row) - set(t.colmap)
            if extra:
                errs.append(f"unknown columns {sorted(extra)}")
            for col in t.cols:
                v = row.get(col.name)
                if v is None:
                    if not col.nullable:
                        errs.append(f"{col.name}: null in a not null column")
                    continue
                e = _type_ok(col, v)
                if e:
                    errs.append(e)
                elif col.check and not col.check(v):
                    errs.append(f"{col.name}: check failed ({col.check_text}) for {v!r}")
            if not errs:
                for text, fn in t.row_checks:
                    if not fn(row):
                        errs.append(f"check failed: {text}")
                if "field_status" in t.colmap:
                    for k, meta in (row.get("field_status") or {}).items():
                        if not isinstance(meta, dict) or meta.get("status") not in STATUSES:
                            errs.append(f"field_status.{k}: needs a dict with a value_status")
                        elif meta["status"] != "known" and not meta.get("reason"):
                            errs.append(f"field_status.{k}: status {meta['status']} without a reason")
            if not errs:
                for (cols, ref, refcols) in t.fks:
                    vals = tuple(row.get(c) for c in cols)
                    if any(v is None for v in vals):
                        continue                                    # MATCH SIMPLE: a null skips the FK
                    if vals not in keysets.get((ref, refcols), set()):
                        errs.append(f"FK {cols} -> {ref}{refcols}: {vals} not present")
            if not errs and t.pk:
                pk = tuple(row[c] for c in t.pk)
                if pk in seen_pk:
                    errs.append(f"duplicate primary key {pk}")
            if not errs:
                for u in t.uniques:
                    uk = tuple(row[c] for c in u)
                    if uk in seen_uq[u]:
                        errs.append(f"duplicate unique {u} {uk}")
            if errs:
                m.reject(name, row, "; ".join(errs))
                continue
            if t.pk:
                seen_pk.add(tuple(row[c] for c in t.pk))
            for u in t.uniques:
                seen_uq[u].add(tuple(row[c] for c in u))
            good.append(row)
        # exclusion by key over [valid_from, valid_to)
        exclusions = [t.exclude] if t.exclude else []
        if name == "camps":
            exclusions.append(("zone", "ordinal"))
        for ex in exclusions:
            by_key: dict[tuple, list] = defaultdict(list)
            for row in good:
                by_key[tuple(row[c] for c in ex)].append(row)
            bad_ids = set()
            for key, rows in by_key.items():
                rows.sort(key=lambda r: r["valid_from_build"])
                for i, a in enumerate(rows):
                    for b in rows[i + 1:]:
                        if _ranges_overlap(a["valid_from_build"], a.get("valid_to_build"), b["valid_from_build"],
                                           b.get("valid_to_build")):
                            bad_ids.add(id(b))
                            m.reject(name, b, f"exclusion: {ex}={key} overlaps another row's build range")
            good = [r for r in good if id(r) not in bad_ids]
        m.rows[name] = good
        if t.pk:
            keysets[(name, t.pk)] = {tuple(r[c] for c in t.pk) for r in good}
        # FK targets that are not the primary key
        for other in TABLES.values():
            for (_cols, ref, refcols) in other.fks:
                if ref == name and (ref, refcols) not in keysets:
                    keysets[(ref, refcols)] = {tuple(r[c] for c in refcols) for r in good}
    return {t: len(m.rows[t]) for t in LOAD_ORDER}


# ---------------------------------------------------------------- SQL emission

def _q(s: str) -> str:
    return "'" + s.replace("'", "''") + "'"


def sql_literal(typ: str, v) -> str:
    if v is None:
        return "null"
    if typ in ("int", "smallint", "bigint"):
        return str(int(v))
    if typ == "numeric":
        return str(v) if isinstance(v, int) else repr(float(v))
    if typ == "text":
        return _q(v)
    if typ == "value_status":
        return _q(v) + "::game.value_status"
    if typ == "uuid":
        return _q(str(v)) + "::uuid"
    if typ == "timestamptz":
        return _q(str(v)) + "::timestamptz"
    if typ == "jsonb":
        return _q(json.dumps(v, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False)) + "::jsonb"
    if typ == "text[]":
        return ("array[" + ",".join(_q(x) for x in v) + "]::text[]") if v else "'{}'::text[]"
    if typ == "boolean":
        return "true" if v else "false"
    raise ValueError(f"no literal for type {typ}")


def _row_sql(t: Table, cols: list[str], row: dict) -> str:
    return "(" + ",".join(sql_literal(t.colmap[c].typ, row.get(c)) for c in cols) + ")"


def _file_text(header: str, body: str) -> str:
    return f"{header}begin;\nset local standard_conforming_strings = on;\n{body}commit;\n"


def emit_sql(m: Mapping, run_id: str, build: int, out_dir: Path, max_bytes: int = MAX_FILE_BYTES) -> list[dict]:
    out_dir.mkdir(parents=True, exist_ok=True)
    for old in out_dir.glob("*.sql"):
        old.unlink()
    plans: list[tuple[str, str, int]] = []                  # (label, body, rows)
    for name in LOAD_ORDER:
        rows = m.rows[name]
        if not rows:
            continue
        t = TABLES[name]
        cols = [c.name for c in t.cols]
        if name == "value_conflicts":
            body = (f"delete from game.value_conflicts where run_id = {sql_literal('uuid', run_id)};\n"
                    f"insert into game.value_conflicts ({', '.join(cols)}) values\n"
                    + ",\n".join(_row_sql(t, cols, r) for r in rows) + ";\n")
            plans.append((name, body, len(rows)))
            continue
        head = f"insert into game.{name} ({', '.join(cols)}) values\n"
        tail = "\non conflict do nothing;\n"
        budget = max_bytes - len(_file_text(_header(run_id, build, "x" * 40, 99999, 99999), "").encode()) \
            - len(head.encode()) - len(tail.encode())
        chunk, size = [], 0
        parts = []
        for r in rows:
            line = _row_sql(t, cols, r)
            n = len(line.encode()) + 2
            if n > budget:
                raise ValueError(f"{name}: one row is larger than the file size cap")
            if chunk and size + n > budget:
                parts.append(chunk)
                chunk, size = [], 0
            chunk.append(line)
            size += n
        if chunk:
            parts.append(chunk)
        for i, part in enumerate(parts, 1):
            label = name if len(parts) == 1 else f"{name}_part{i:02d}"
            plans.append((label, head + ",\n".join(part) + tail, len(part)))
    plans.append(("verify_and_refresh", _verify_body(m, run_id), 0))

    files = []
    for idx, (label, body, rows) in enumerate(plans, 1):
        fname = f"{idx:03d}_{label}.sql"
        text = _file_text(_header(run_id, build, label, idx, len(plans)), body)
        data = text.encode("utf-8")
        if len(data) >= max_bytes:
            raise ValueError(f"{fname} is {len(data)} bytes, cap {max_bytes}")
        (out_dir / fname).write_bytes(data)
        files.append({"file": fname, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(), "label": label,
                      "rows": rows})
    manifest = {"run_id": run_id, "build_id": build, "max_file_bytes": max_bytes, "files": files,
                "expected_counts": _expected_counts(m)}
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    return files


def _header(run_id: str, build: int, label: str, idx: int, total: int) -> str:
    return (f"-- Kohbor game dataset load: run {run_id}, build {build}; file {idx} of {total}: {label}\n"
            f"-- Generated by tools/gamedata/load_supabase.py. One transaction; safe to run again.\n")


def _expected_counts(m: Mapping) -> dict[str, int]:
    return {t: len(m.rows[t]) for t in LOAD_ORDER}


def _verify_body(m: Mapping, run_id: str) -> str:
    rid = sql_literal("uuid", run_id)
    checks = []
    for name in LOAD_ORDER:
        t = TABLES[name]
        n = len(m.rows[name])
        if t.run_scoped:
            checks.append((name, f"select count(*) from game.{name} where run_id = {rid}", n))
    checks.append(("ability_values", "select count(*) from game.ability_values av join game.ability_versions v "
                   f"using (ability_id, valid_from_build) where v.run_id = {rid}", len(m.rows["ability_values"])))
    checks.append(("pipeline_runs", f"select count(*) from game.pipeline_runs where run_id = {rid}",
                   len(m.rows["pipeline_runs"])))
    lines = ["do $$\ndeclare n bigint;\nbegin"]
    for name, q, n in checks:
        lines.append(f"  {q} into n;\n  if n <> {n} then raise exception "
                     f"'game load verify: {name} has % rows for this run, expected {n}', n; end if;")
    lines.append("end $$;\nselect game.refresh_all();\n")
    return "\n".join(lines)


# ---------------------------------------------------------------- execution

def execute_sql(sql_dir: Path, dsn_env: str) -> None:
    dsn = os.environ.get(dsn_env)
    if not dsn:
        raise SystemExit(f"environment variable {dsn_env} is not set")
    try:
        import psycopg  # noqa: PLC0415  (lazy: dry run and emit need the standard library only)
    except ImportError:
        raise SystemExit(f'psycopg is not installed; run with: uv run --with "{PSYCOPG_PIN}" python {__file__} ...')
    manifest = json.loads((sql_dir / "manifest.json").read_text(encoding="utf-8"))
    try:
        conn = psycopg.connect(dsn, autocommit=True)
    except Exception as e:  # noqa: BLE001  never echo the DSN, which a connection error may contain
        raise SystemExit(f"could not connect using ${dsn_env} ({type(e).__name__})") from None
    with conn:
        for f in manifest["files"]:
            path = sql_dir / f["file"]
            data = path.read_bytes()
            if hashlib.sha256(data).hexdigest() != f["sha256"]:
                raise SystemExit(f"{f['file']} changed after emission; emit again")
            try:
                conn.execute(data.decode("utf-8"))
            except Exception as e:  # noqa: BLE001
                try:
                    conn.execute("rollback")
                except Exception:  # noqa: BLE001
                    pass
                diag = getattr(e, "diag", None)
                msg = diag.message_primary if diag is not None and diag.message_primary else str(e)
                raise SystemExit(f"{f['file']} failed: {type(e).__name__}: {msg}") from None
            print(f"applied {f['file']} ({f['rows']} rows)")


# ---------------------------------------------------------------- report / CLI

RECOMMENDED_MIGRATIONS = {
    "M-ATTRS": {
        "why": "entity_assets, lane_paths, run_inputs, texts and value_conflicts have no attrs column, so the loader "
               "drops provenance (source_sha256, format_code, route_method, waypoints, role, token, origin).",
        "sql": "alter table game.entity_assets  add column attrs jsonb not null default '{}';\n"
               "alter table game.lane_paths     add column attrs jsonb not null default '{}';\n"
               "alter table game.run_inputs     add column attrs jsonb not null default '{}';\n"
               "alter table game.value_conflicts add column attrs jsonb not null default '{}';",
    },
    "M-ABILITY-VALUE-ATTRS": {
        "why": "ability_values has no attrs: talent/facet modifiers and 'no per-level value' flags are folded into "
               "ability_versions.attrs.value_attrs / value_level_absent instead of the value row.",
        "sql": "alter table game.ability_values add column attrs jsonb not null default '{}';",
    },
    "M-ASSET-KIND": {
        "why": "optional: keep the game's 'portrait_selection' name instead of mapping it to 'portrait'.",
        "sql": "alter table game.entity_assets drop constraint entity_assets_kind_check,\n"
               "  add constraint entity_assets_kind_check check (kind in "
               "('portrait','portrait_landscape','portrait_selection','icon','minimap'));",
    },
}


def build_report(m: Mapping, counts: dict, files: list[dict] | None, run_dir: Path) -> dict:
    rej = Counter(r["table"] for r in m.rejected)
    dt_unmapped = any(d["code"] == "DAMAGE_TYPE_UNMAPPED" for d in m.decisions)
    migrations = dict(RECOMMENDED_MIGRATIONS)
    if dt_unmapped:
        migrations["M-DAMAGE-TYPE"] = {"why": "damage types outside physical/magical/pure/hp_removal were seen",
                                       "sql": "-- widen ability_versions_damage_type_check with the reported values"}
    return {
        "run_dir": str(run_dir), "inputs": m.inputs,
        "counts": {**counts, **{t: 0 for t in UNFILLED}},
        "rejected_total": len(m.rejected), "rejected_by_table": dict(rej), "rejected": m.rejected,
        "decisions": m.decisions, "dropped_columns": m.dropped,
        "emitted_files": files, "recommended_migrations": migrations,
    }


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("run_dir", type=Path)
    ap.add_argument("--dry-run", action="store_true", help="map, validate and report only (the default)")
    ap.add_argument("--emit-sql", type=Path, metavar="DIR", help="write ordered SQL files into DIR")
    ap.add_argument("--dsn-env", metavar="VAR", help="run the emitted SQL; the DSN is read from this env variable")
    ap.add_argument("--rules", type=Path, help="rules.json with camps (default: the app's rules for the run's patch)")
    ap.add_argument("--report", type=Path, help="report path (default RUN_DIR/load_report.json)")
    a = ap.parse_args(argv)
    if a.dsn_env and not a.emit_sql:
        ap.error("--dsn-env needs --emit-sql DIR (the files that are run are the ones written there)")
    if a.dry_run and (a.emit_sql or a.dsn_env):
        ap.error("--dry-run cannot be combined with --emit-sql or --dsn-env")

    run = _load_json(a.run_dir / "run.json")
    m = map_run(a.run_dir, a.rules)
    counts = validate(m)
    files = None
    if a.emit_sql and not m.rejected:
        files = emit_sql(m, run["run_id"], run["build_id"], a.emit_sql)
    report = build_report(m, counts, files, a.run_dir)
    report_path = a.report or (a.run_dir / "load_report.json")
    report_path.write_text(json.dumps(report, indent=1, ensure_ascii=False, default=str) + "\n", encoding="utf-8")

    print(f"run {run['run_id']} build {run['build_id']}")
    for t in LOAD_ORDER:
        print(f"  {t:18s} {counts[t]:7d}")
    print(f"rejected rows: {len(m.rejected)}  decisions: {len(m.decisions)}  report: {report_path}")
    if m.rejected:
        for r in m.rejected[:20]:
            print(f"  REJECT {r['table']}: {r['why']}")
        if a.emit_sql:
            print("not emitting SQL while rows are rejected")
        return 1
    if files:
        total = sum(f["bytes"] for f in files)
        print(f"emitted {len(files)} files ({total} bytes) to {a.emit_sql}")
    if a.dsn_env:
        execute_sql(a.emit_sql, a.dsn_env)
    return 0


if __name__ == "__main__":
    sys.exit(main())

"""Tests for tools/gamedata/load_supabase.py (Supabase game-schema loader). Standard library only, synthetic fixtures only.

No test reads a real run or connects to a database. Evidence class: source/synthetic.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import re
import sys
import tempfile
import types
import unittest
import unittest.mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "gamedata"))
import load_supabase as L  # noqa: E402

sys.path.remove(str(ROOT / "tools" / "gamedata"))
sys.modules.pop("load_supabase", None)

RUN_ID = "11111111-2222-4333-8444-555555555555"
BUILD = 7000
SHA_A = "a" * 64
SHA_B = "b" * 64


def ability(aid, name, **extra):
    return {"ability_id": aid, "name": name, "added_in_build": None, "removed_in_build": None, "id_reason": None,
            **extra}


def version(aid, name, attrs=None, damage_type=None, max_level=None, behavior=None):
    return {"ability_id": aid, "ability_name": name, "attrs": attrs or {}, "behavior": behavior,
            "damage_type": damage_type, "max_level": max_level, "reason": None, "run_id": RUN_ID,
            "source_path": "pak:scripts/npc/npc_abilities.txt", "status": "known", "valid_from_build": BUILD,
            "valid_to_build": None}


def value(aid, name, key, level, val, origin="AbilityValues", **extra):
    row = {"ability_id": aid, "ability_name": name, "key": key, "level": level, "origin": origin, "raw": str(val),
           "reason": None, "run_id": RUN_ID, "source_path": "pak:x.txt", "status": "known",
           "valid_from_build": BUILD, "value": val}
    if val is None:
        row.update(status="unknown", reason="SOURCE_UNREADABLE")
    row.update(extra)
    return row


def unit_version(name, **over):
    row = {"unit_name": name, "valid_from_build": BUILD, "valid_to_build": None, "hp": 550, "mana": 0, "armor": 2,
           "magic_resist": 0, "damage_min": 19, "damage_max": 23, "attack_rate": 1, "attack_range": 100,
           "move_speed": 325, "vision_day": 750, "vision_night": 750, "bounty_gold_min": 34, "bounty_gold_max": 39,
           "bounty_xp": 57, "attrs": {"AttackCapabilities": "DOTA_UNIT_CAP_MELEE_ATTACK"},
           "field_meta": {"hp": {"key": "StatusHealth", "status": "known"},
                          "armor": {"key": "ArmorPhysical", "status": "needs_check",
                                    "reason": "INHERITED_FROM_UNITS_BASE"}},
           "level": 1, "reason": None, "run_id": RUN_ID, "source_path": "pak:scripts/npc/npc_units.txt",
           "status": "known"}
    row.update(over)
    return row


def text(etype, key, field, lang, body):
    return {"body": body, "entity_key": key, "entity_type": etype, "field": field, "lang": lang, "run_id": RUN_ID,
            "source_path": "pak:resource/localization/x.txt", "token": key, "valid_from_build": BUILD,
            "valid_to_build": None}


def base_tables():
    abilities = [ability(0, "ability_base"), ability(0, "dota_base_ability"), ability(10, "fire"),
                 ability(11, "ice", also_defined_in=["pak:scripts/npc/heroes/x.txt"]), ability(12, "rock"),
                 ability(13, "wind")]
    versions = [version(0, "ability_base", attrs={"AbilityType": "ABILITY_TYPE_BASIC"}),
                version(0, "dota_base_ability"),
                version(10, "fire", damage_type="DAMAGE_TYPE_MAGICAL", max_level=4),
                version(11, "ice", damage_type="DAMAGE_TYPE_NONE", max_level=0),
                version(12, "rock", damage_type="DAMAGE_TYPE_PHYSICAL", behavior=["DOTA_ABILITY_BEHAVIOR_PASSIVE"]),
                version(13, "wind", damage_type="DAMAGE_TYPE_SPIRIT")]
    values = [value(0, "ability_base", "AbilityCooldown", 1, 0, origin="ability_field"),
              value(10, "fire", "damage", 1, 100), value(10, "fire", "damage", 2, 200,
                                                         value_attrs={"special_bonus_x": "+50"}),
              value(10, "fire", "AbilityCooldown", 1, 0, origin="ability_field"),
              value(10, "fire", "AbilityCooldown", 1, 12),
              value(10, "fire", "AbilityManaCost", 1, 90, origin="ability_field"),
              value(10, "fire", "AbilityManaCost", 1, 90),
              value(12, "rock", "AbilityCharges", None, None)]
    units = [{"unit_name": "creep", "kind": "lane", "added_in_build": None, "removed_in_build": None},
             {"unit_name": "tower", "kind": "building", "added_in_build": None, "removed_in_build": None}]
    uvs = [unit_version("creep"), unit_version("tower", attack_rate=0, level=3)]
    ua = [{"ability_defined": True, "ability_id": 10, "ability_name": "fire", "run_id": RUN_ID, "slot": 0,
           "unit_name": "creep", "valid_from_build": BUILD, "valid_to_build": None},
          {"ability_defined": True, "ability_id": 0, "ability_name": "dota_base_ability", "run_id": RUN_ID,
           "slot": 1, "unit_name": "creep", "valid_from_build": BUILD, "valid_to_build": None},
          {"ability_defined": False, "ability_id": None, "ability_name": "special_bonus_missing", "run_id": RUN_ID,
           "slot": 2, "unit_name": "creep", "valid_from_build": BUILD, "valid_to_build": None}]
    texts = [text("ability", "fire", "name", "en", "Fire O'Brien"), text("ability", "fire", "name", "th", ""),
             text("unit", "creep", "name", "en", "Creep"), text("ability", "dota_base_ability", "name", "en", "")]
    assets = [{"bytes": 10, "height": 94, "mime": "image/png", "sha256": SHA_A, "storage_path": f"assets/{SHA_A}.png",
               "width": 71}]
    entity_assets = [{"entity_key": "creep", "entity_type": "unit", "format_code": 2, "kind": "portrait_selection",
                      "run_id": RUN_ID, "sha256": SHA_A, "source_path": "pak:panorama/images/heroes/selection/c",
                      "source_sha256": SHA_B, "valid_from_build": BUILD, "valid_to_build": None,
                      "ycocg_converted": True}]
    lane_paths = [{"lane": "mid", "side": "radiant", "length_to_river": None, "observed_travel_s": None,
                   "polyline": [[0, 0, 0], [10, 10, 0]], "reason": "RIVER_REFERENCE_NOT_IN_MAP_ENTITIES",
                   "route_length_2d": 14.1, "route_method": "2d", "run_id": RUN_ID, "side_": None,
                   "source": "map", "status": "derived", "valid_from_build": BUILD, "valid_to_build": None,
                   "waypoints": ["a", "b"]}]
    del lane_paths[0]["side_"]
    return {
        "game_builds": [{"build_id": BUILD, "first_seen": "2026-11-29T15:52:20Z", "patch_confidence": "unknown",
                         "patch_label": "7.42", "patch_label_source": "x", "steam_inf": {"ClientVersion": "7000"},
                         "steam_inf_path": "install:steam.inf"}],
        "pipeline_runs": [{"build_id": BUILD, "finished_at": None, "patch_confidence": "unknown", "patch_label": "7.42",
                           "raw_manifest_sha256": SHA_B, "raw_prefix": f"raw/{BUILD}/{RUN_ID}/", "run_id": RUN_ID,
                           "started_at": "2026-11-29T15:52:20Z", "state": "running", "tool_commit": "abc"}],
        "run_inputs": [{"bytes": 5, "run_id": RUN_ID, "sha256": SHA_A, "source_path": "install:steam.inf"},
                       {"bytes": 6, "role": "vpk_directory", "run_id": RUN_ID, "sha256": SHA_B,
                        "source_path": "install:pak01_dir.vpk"}],
        "abilities": abilities, "ability_versions": versions, "ability_values": values, "units": units,
        "unit_versions": uvs, "unit_abilities": ua, "texts": texts, "assets": assets, "entity_assets": entity_assets,
        "lane_paths": lane_paths, "lane_entities": [{"classname": "npc_dota_spawner"}],
        "value_conflicts": [{"field": "bounty_xp", "origin": "rules.json needs_check", "resolution": None,
                             "row_key": {"unit_name": "creep"}, "table_name": "unit_versions",
                             "values": [{"source": "game_file", "value": 57}, {"source": "notes", "value": 60}]}],
        "asset_failures": [],
    }


RULES = {"patch": "7.42", "builds": [BUILD], "camps": [
    {"id": 10, "zone": "R1", "size": "large", "x": 1, "y": 2, "source": "replay", "zone_source": "DEC-X", "code": "R1-2"},
    {"id": 9, "zone": "R1", "size": "small", "x": 3, "y": 4, "source": "replay", "zone_source": "DEC-X", "code": "R1-1"},
    {"id": 2, "zone": "D1", "size": "ancient", "x": 5.5, "y": 6, "source": "replay", "zone_source": "DEC-X"}]}


def write_run(root: Path, tables=None, run_over=None, rules=RULES) -> tuple[Path, Path]:
    run_dir = root / str(BUILD) / RUN_ID
    (run_dir / "normalized").mkdir(parents=True)
    run = {"run_id": RUN_ID, "build_id": BUILD, "tool_commit": "abc", "started_at": "2026-11-29T15:52:20Z",
           "finished_at": "2026-11-29T15:52:31Z", "state": "review", "patch_label": "7.42"}
    run.update(run_over or {})
    (run_dir / "run.json").write_text(json.dumps(run), encoding="utf-8")
    for name, rows in (tables or base_tables()).items():
        (run_dir / "normalized" / f"{name}.json").write_text(json.dumps(rows), encoding="utf-8")
    rules_path = root / "rules.json"
    rules_path.write_text(json.dumps(rules), encoding="utf-8")
    return run_dir, rules_path


class LoaderCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def load(self, tables=None, run_over=None):
        run_dir, rules = write_run(self.root, tables, run_over)
        m = L.map_run(run_dir, rules)
        counts = L.validate(m)
        return m, counts, run_dir, rules

    @staticmethod
    def by(m, table, **match):
        return [r for r in m.rows[table] if all(r.get(k) == v for k, v in match.items())]

    @staticmethod
    def codes(m):
        return {d["code"]: d for d in m.decisions}


class MappingTests(LoaderCase):
    def test_valid_fixture_has_no_rejects(self):
        m, counts, *_ = self.load()
        self.assertEqual(m.rejected, [], m.rejected)
        self.assertEqual(counts["units"], 2)

    def test_duplicate_ability_id_keeps_richer_definition(self):
        m, *_ = self.load()
        self.assertEqual([r["name"] for r in self.by(m, "abilities", ability_id=0)], ["ability_base"])
        self.assertIn({"entity_type": "ability", "entity_key": "dota_base_ability"}, m.rows["entities"])
        self.assertEqual(len(self.by(m, "ability_versions", ability_id=0)), 1)
        self.assertEqual(self.codes(m)["ABILITY_ID_COLLISION"]["examples"], ["dota_base_ability"])
        # texts of the loser still load (entity row exists)
        self.assertEqual(len(self.by(m, "texts", entity_key="dota_base_ability")), 1)

    def test_unresolved_unit_abilities_move_to_unit_attrs(self):
        m, *_ = self.load()
        self.assertEqual([r["slot"] for r in self.by(m, "unit_abilities", unit_name="creep")], [0])
        ua = self.by(m, "unit_abilities", unit_name="creep")[0]
        self.assertEqual(ua["attrs"], {"ability_name": "fire", "ability_defined": True})
        unresolved = self.by(m, "unit_versions", unit_name="creep")[0]["attrs"]["unresolved_abilities"]
        self.assertEqual({(u["slot"], u["reason"]) for u in unresolved},
                         {(1, "ABILITY_ID_COLLISION"), (2, "ABILITY_NOT_DEFINED")})

    def test_damage_type_mapping(self):
        m, *_ = self.load()
        v = {r["ability_id"]: r for r in m.rows["ability_versions"]}
        self.assertEqual(v[10]["damage_type"], "magical")
        self.assertEqual(v[12]["damage_type"], "physical")
        self.assertIsNone(v[11]["damage_type"])
        self.assertEqual(v[11]["field_status"]["damage_type"]["reason"], "SOURCE_DECLARES_NONE")
        self.assertEqual(v[0]["field_status"]["damage_type"], {"status": "unknown", "reason": "ABSENT_IN_SOURCE"})
        self.assertIsNone(v[13]["damage_type"])
        self.assertEqual(v[13]["field_status"]["damage_type"]["status"], "needs_check")
        self.assertIn("DAMAGE_TYPE_UNMAPPED", self.codes(m))
        self.assertNotIn("damage_type", v[10]["field_status"])           # no 'known' noise for mapped values

    def test_max_level_zero_and_also_defined(self):
        m, *_ = self.load()
        ice = self.by(m, "ability_versions", ability_id=11)[0]
        self.assertIsNone(ice["max_level"])
        self.assertEqual(ice["field_status"]["max_level"]["raw"], 0)
        self.assertEqual(ice["attrs"]["also_defined_in"], ["pak:scripts/npc/heroes/x.txt"])

    def test_level_null_values_become_level_one_with_flag(self):
        m, *_ = self.load()
        row = self.by(m, "ability_values", ability_id=12, key="AbilityCharges")[0]
        self.assertEqual((row["level"], row["value"], row["status"]), (1, None, "unknown"))
        rock = self.by(m, "ability_versions", ability_id=12)[0]
        self.assertEqual(rock["attrs"]["value_level_absent"], ["AbilityCharges"])

    def test_value_attrs_fold_into_version_attrs(self):
        m, *_ = self.load()
        fire = self.by(m, "ability_versions", ability_id=10)[0]
        self.assertEqual(fire["attrs"]["value_attrs"], {"damage": {"2": {"special_bonus_x": "+50"}}})
        self.assertNotIn("value_attrs", self.by(m, "ability_values", ability_id=10, key="damage", level=2)[0])

    def test_duplicate_value_keys(self):
        m, *_ = self.load()
        cd = self.by(m, "ability_values", ability_id=10, key="AbilityCooldown")
        self.assertEqual(len(cd), 1)
        self.assertEqual((cd[0]["value"], cd[0]["status"], cd[0]["reason"]), (12, "needs_check", "CONFLICTING_SOURCES"))
        mc = self.by(m, "ability_values", ability_id=10, key="AbilityManaCost")
        self.assertEqual((len(mc), mc[0]["status"]), (1, "known"))
        conflicts = [c for c in m.rows["value_conflicts"] if c["table_name"] == "ability_values"]
        self.assertEqual(len(conflicts), 1)
        self.assertEqual(conflicts[0]["row_key"]["key"], "AbilityCooldown")
        self.assertEqual([c["value"] for c in conflicts[0]["candidates"]], [0, 12])

    def test_added_in_build_defaults_to_run_build(self):
        m, *_ = self.load()
        self.assertTrue(all(r["added_in_build"] == BUILD for r in m.rows["units"] + m.rows["abilities"]))

    def test_texts_status(self):
        m, *_ = self.load()
        t = {(r["entity_key"], r["lang"]): r for r in m.rows["texts"]}
        self.assertEqual((t[("fire", "en")]["status"], t[("fire", "en")]["reason"]), ("known", None))
        self.assertEqual((t[("fire", "th")]["body"], t[("fire", "th")]["status"], t[("fire", "th")]["reason"]),
                         (None, "unknown", "EMPTY_IN_SOURCE"))
        self.assertNotIn("token", t[("fire", "en")])
        self.assertIn("token", m.dropped["texts"])

    def test_pipeline_run_state_from_run_json(self):
        m, *_ = self.load()
        pr = m.rows["pipeline_runs"][0]
        self.assertEqual((pr["state"], pr["finished_at"]), ("review", "2026-11-29T15:52:31Z"))
        self.assertIn("RUN_STATE_FROM_RUN_JSON", self.codes(m))

    def test_running_with_finished_at_is_rejected(self):
        m, *_ = self.load(run_over={"state": "running"})
        self.assertTrue(any(r["table"] == "pipeline_runs" and "finished_at" in r["why"] for r in m.rejected))

    def test_unit_versions_mapping(self):
        m, *_ = self.load()
        creep = self.by(m, "unit_versions", unit_name="creep")[0]
        self.assertEqual(creep["field_status"], {"armor": {"key": "ArmorPhysical", "status": "needs_check",
                                                           "reason": "INHERITED_FROM_UNITS_BASE"}})
        self.assertEqual(creep["attrs"]["level"], 1)
        tower = self.by(m, "unit_versions", unit_name="tower")[0]
        self.assertIsNone(tower["attack_rate"])
        self.assertEqual(tower["field_status"]["attack_rate"]["raw"], 0)

    def test_extra_columns_dropped_or_moved(self):
        m, *_ = self.load()
        self.assertEqual({r["source_path"]: r["size_bytes"] for r in m.rows["run_inputs"]}["install:steam.inf"], 5)
        self.assertIn("role", m.dropped["run_inputs"])
        self.assertIn("source_sha256", m.dropped["entity_assets"])
        self.assertIn("waypoints", m.dropped["lane_paths"])
        self.assertIn("*", m.dropped["lane_entities"])
        self.assertEqual(m.rows["lane_paths"][0]["route_length"], 14.1)
        self.assertEqual(m.rows["entity_assets"][0]["kind"], "portrait")
        vc = [c for c in m.rows["value_conflicts"] if c["table_name"] == "unit_versions"][0]
        self.assertEqual(vc["run_id"], RUN_ID)
        self.assertEqual(vc["candidates"][1]["value"], 60)

    def test_camps_ordinal_by_numeric_id(self):
        m, *_ = self.load()
        camps = {r["camp_id"]: r for r in m.rows["camps"]}
        self.assertEqual((camps["9"]["ordinal"], camps["10"]["ordinal"], camps["2"]["ordinal"]), (1, 2, 1))
        self.assertEqual(camps["9"]["status"], "derived")
        self.assertEqual(sorted(r["camp_id"] for r in m.rows["camp_ids"]), ["10", "2", "9"])
        self.assertNotIn("CAMP_CODE_MISMATCH", self.codes(m))


class ValidationTests(LoaderCase):
    def test_fk_pk_and_exclusion_rejects(self):
        tables = base_tables()
        tables["texts"].append(text("ability", "nobody", "name", "en", "x"))               # missing entity
        tables["texts"].append(text("ability", "fire", "name", "en", "dup"))               # duplicate pk
        tables["lane_paths"].append({**tables["lane_paths"][0], "valid_from_build": BUILD - 1})  # overlaps
        tables["game_builds"].append({**tables["game_builds"][0], "build_id": BUILD - 1})
        m, *_ = self.load(tables)
        whys = [(r["table"], r["why"]) for r in m.rejected]
        self.assertTrue(any(t == "texts" and "FK" in w for t, w in whys), whys)
        self.assertTrue(any(t == "texts" and "duplicate primary key" in w for t, w in whys), whys)
        self.assertTrue(any(t == "lane_paths" and "exclusion" in w for t, w in whys), whys)

    def test_status_rules(self):
        tables = base_tables()
        tables["unit_versions"][0]["status"] = "needs_check"                               # no reason
        tables["unit_versions"][1]["status"] = "guessed"                                   # not an enum value
        m, *_ = self.load(tables)
        whys = " | ".join(r["why"] for r in m.rejected if r["table"] == "unit_versions")
        self.assertIn("status = 'known' or reason is not null", whys)
        self.assertIn("not a game.value_status", whys)

    def test_type_checks(self):
        tables = base_tables()
        tables["units"][0]["kind"] = "hero"
        tables["run_inputs"][0]["sha256"] = "XYZ"
        tables["unit_versions"][0]["hp"] = 1.5
        m, *_ = self.load(tables)
        tables_rejected = {r["table"] for r in m.rejected}
        self.assertTrue({"units", "run_inputs", "unit_versions"} <= tables_rejected, m.rejected)


class EmitTests(LoaderCase):
    def emit(self, max_bytes=L.MAX_FILE_BYTES, tables=None):
        m, _counts, run_dir, _ = self.load(tables)
        self.assertEqual(m.rejected, [])
        out = self.root / "sql"
        files = L.emit_sql(m, RUN_ID, BUILD, out, max_bytes=max_bytes)
        return m, files, out

    def test_order_and_transactions(self):
        m, files, out = self.emit()
        labels = [f["label"] for f in files]
        expected = [t for t in L.LOAD_ORDER if m.rows[t]] + ["verify_and_refresh"]
        self.assertEqual(labels, expected)
        self.assertEqual([f["file"] for f in files], sorted(f["file"] for f in files))
        for f in files:
            text = (out / f["file"]).read_text(encoding="utf-8")
            self.assertEqual(text.count("begin;"), 1)
            self.assertTrue(text.rstrip().endswith("commit;"))
            if f["label"] not in ("value_conflicts", "verify_and_refresh"):
                self.assertIn("on conflict do nothing;", text)
        vc = (out / next(f["file"] for f in files if f["label"] == "value_conflicts")).read_text(encoding="utf-8")
        self.assertLess(vc.index("delete from game.value_conflicts where run_id"), vc.index("insert into"))
        last = (out / files[-1]["file"]).read_text(encoding="utf-8")
        self.assertIn("select game.refresh_all();", last)
        self.assertIn("raise exception", last)
        manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual([f["file"] for f in manifest["files"]], [f["file"] for f in files])

    def test_literals(self):
        _m, files, out = self.emit()
        texts = (out / next(f["file"] for f in files if f["label"] == "texts")).read_text(encoding="utf-8")
        self.assertIn("'Fire O''Brien'", texts)
        self.assertIn("'known'::game.value_status", texts)
        av = (out / next(f["file"] for f in files if f["label"] == "ability_versions")).read_text(encoding="utf-8")
        self.assertIn("array['DOTA_ABILITY_BEHAVIOR_PASSIVE']::text[]", av)
        self.assertIn("::jsonb", av)
        self.assertEqual(L.sql_literal("numeric", 1.7), "1.7")
        self.assertEqual(L.sql_literal("text[]", []), "'{}'::text[]")
        self.assertEqual(L.sql_literal("int", None), "null")

    def test_size_cap_splits_tables(self):
        cap = 3200
        tables = base_tables()
        tables["texts"] += [text("ability", "fire", f"note_{i}", "en", f"note body {i} " * 5) for i in range(40)]
        m, files, out = self.emit(max_bytes=cap, tables=tables)
        for f in files:
            self.assertLess((out / f["file"]).stat().st_size, cap)
        split = [f["label"] for f in files if "_part" in f["label"]]
        self.assertTrue(split, "expected at least one table to be split")
        rows_by_table = {}
        for f in files:
            base = re.sub(r"_part\d+$", "", f["label"])
            rows_by_table[base] = rows_by_table.get(base, 0) + f["rows"]
        for t in L.LOAD_ORDER:
            if m.rows[t]:
                self.assertEqual(rows_by_table[t], len(m.rows[t]), t)

    def test_row_larger_than_cap_fails(self):
        m, *_ = self.load()
        with self.assertRaises(ValueError):
            L.emit_sql(m, RUN_ID, BUILD, self.root / "sql", max_bytes=600)

    def test_main_refuses_emit_with_rejects(self):
        tables = base_tables()
        tables["units"][0]["kind"] = "hero"
        run_dir, rules = write_run(self.root, tables)
        out = self.root / "sql"
        with contextlib.redirect_stdout(io.StringIO()):
            rc = L.main([str(run_dir), "--rules", str(rules), "--emit-sql", str(out)])
        self.assertEqual(rc, 1)
        self.assertFalse(list(out.glob("*.sql")) if out.exists() else [])
        report = json.loads((run_dir / "load_report.json").read_text(encoding="utf-8"))
        self.assertGreater(report["rejected_total"], 0)

    def test_main_dry_run_writes_report_only(self):
        run_dir, rules = write_run(self.root)
        with contextlib.redirect_stdout(io.StringIO()):
            rc = L.main([str(run_dir), "--rules", str(rules)])
        self.assertEqual(rc, 0)
        report = json.loads((run_dir / "load_report.json").read_text(encoding="utf-8"))
        self.assertEqual(report["rejected_total"], 0)
        self.assertIsNone(report["emitted_files"])
        self.assertEqual(report["counts"]["heroes"], 0)


class ExecuteTests(LoaderCase):
    def test_execute_with_fake_psycopg(self):
        m, *_ = self.load()
        out = self.root / "sql"
        files = L.emit_sql(m, RUN_ID, BUILD, out)
        executed = []

        class Conn:
            def __init__(self, dsn, autocommit):
                assert autocommit is True
                self.dsn = dsn

            def execute(self, sql):
                executed.append(sql)

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

        fake = types.ModuleType("psycopg")
        fake.connect = lambda dsn, autocommit=False: Conn(dsn, autocommit)
        secret = "postgresql://user:s3cret-pw@example.invalid/db"
        buf = io.StringIO()
        with unittest.mock.patch.dict(sys.modules, {"psycopg": fake}), \
                unittest.mock.patch.dict(os.environ, {"KOHBOR_TEST_DSN": secret}), contextlib.redirect_stdout(buf):
            L.execute_sql(out, "KOHBOR_TEST_DSN")
        self.assertEqual(len(executed), len(files))
        self.assertIn("insert into game.game_builds", executed[0])
        self.assertIn("refresh_all", executed[-1])
        self.assertNotIn("s3cret", buf.getvalue())

    def test_execute_missing_env(self):
        with unittest.mock.patch.dict(os.environ, {}, clear=True), self.assertRaises(SystemExit) as cm:
            L.execute_sql(self.root, "KOHBOR_NOT_SET")
        self.assertIn("KOHBOR_NOT_SET", str(cm.exception))

    def test_connect_error_hides_dsn(self):
        fake = types.ModuleType("psycopg")

        def boom(dsn, autocommit=False):
            raise RuntimeError(f"cannot reach {dsn}")

        fake.connect = boom
        m, *_ = self.load()
        out = self.root / "sql"
        L.emit_sql(m, RUN_ID, BUILD, out)
        with unittest.mock.patch.dict(sys.modules, {"psycopg": fake}), \
                unittest.mock.patch.dict(os.environ, {"KOHBOR_TEST_DSN": "postgresql://u:pw-xyz@h/db"}), \
                self.assertRaises(SystemExit) as cm:
            L.execute_sql(out, "KOHBOR_TEST_DSN")
        self.assertNotIn("pw-xyz", str(cm.exception))


if __name__ == "__main__":
    unittest.main()

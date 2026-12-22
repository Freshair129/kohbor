"""Tests for the cooldown-table publish gate, diff and index (tools/gamedata/check_cooldown_tables.py, make_index.py).

Standard library only, synthetic tables in a temporary folder. Only ``BundledTablesTests`` reads files of the
repository (the bundled tables and one Rust constant); no test reads the installed game or the network.
Evidence class: source/synthetic.
"""

from __future__ import annotations

import copy
import io
import json
import re
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "gamedata"))

import check_cooldown_tables as gate  # noqa: E402
import make_index  # noqa: E402
import slim_cooldown_table as slimmer  # noqa: E402

sys.path.remove(str(ROOT / "tools" / "gamedata"))
for _name in ("check_cooldown_tables", "make_index", "slim_cooldown_table"):
    sys.modules.pop(_name, None)


def hero(hero_id="npc_dota_hero_axe", ult=(75, 65, 55), bkb=95, tp=80):
    return {
        "hero_id": hero_id,
        "ultimate": ({"status": "known", "ability_id": "axe_culling_blade", "seconds_by_level": list(ult)}
                     if ult is not None else {"status": "unknown", "reason": "NOT_IN_SOURCE"}),
        "bkb": {"status": "known", "seconds": bkb} if bkb is not None else {"status": "unknown", "reason": "NOT_IN_SOURCE"},
        "tp": {"status": "known", "seconds": tp} if tp is not None else {"status": "unknown", "reason": "NOT_IN_SOURCE"},
        "source": ["scripts/npc/items.txt"],
    }


def table(build=7022, heroes=None):
    return {"schema": gate.SCHEMA, "profile": "numbers", "build": build, "patch": "7.42",
            "source": "synthetic", "heroes": heroes if heroes is not None else [hero(), hero("npc_dota_hero_lina", (110, 90, 70))]}


class TempTables:
    def __init__(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name) / "7.42"
        self.dir.mkdir()

    def write(self, doc, name=None, raw: bytes | None = None) -> Path:
        path = self.dir / (name or f"cooldowns-b{doc['build']}.numbers.json")
        path.write_bytes(raw if raw is not None else json.dumps(doc, indent=1).encode("utf-8"))
        return path


class GateTests(unittest.TestCase):
    def setUp(self):
        self.t = TempTables()
        self.addCleanup(self.t.tmp.cleanup)

    def check(self, doc, **kw):
        return gate.check_table(self.t.write(doc, **kw))

    def test_valid_table_passes_with_counts(self):
        r = self.check(table(heroes=[hero(), hero("npc_dota_hero_riki", ult=None)]))
        self.assertEqual(r["errors"], [])
        self.assertEqual(r["warnings"], [])
        self.assertEqual(r["counts"]["ultimate_known"], 1)
        self.assertEqual(r["counts"]["ultimate_unknown"], 1)
        self.assertEqual(r["counts"]["bkb_known"], 2)

    def test_schema_profile_and_build_name_mismatch_are_errors(self):
        doc = table()
        doc["schema"] = "kohbor.enemy-timer-cooldowns/2"
        doc["profile"] = "text_images"
        errors = self.check(doc, name="cooldowns-b7021.numbers.json")["errors"]
        self.assertTrue(any("schema" in e for e in errors))
        self.assertTrue(any("profile" in e for e in errors))
        self.assertTrue(any("does not match the file name" in e for e in errors))

    def test_duplicate_hero_and_bad_hero_id(self):
        errors = self.check(table(heroes=[hero(), hero(), hero("Axe")]))["errors"]
        self.assertTrue(any("duplicate hero_id" in e for e in errors))
        self.assertTrue(any("does not match" in e for e in errors))

    def test_negative_zero_nonfinite_and_wrong_type_are_errors(self):
        bad = [hero("npc_dota_hero_a", bkb=-1), hero("npc_dota_hero_b", tp=0), hero("npc_dota_hero_c", ult=(60, float("inf"), 40)),
               hero("npc_dota_hero_d", bkb="95"), hero("npc_dota_hero_e", tp=True)]
        raw = json.dumps(table(heroes=bad), indent=1, allow_nan=True).encode()
        errors = self.check(table(), raw=raw)["errors"]
        self.assertTrue(any("negative" in e for e in errors))
        self.assertTrue(any("zero seconds" in e for e in errors))
        self.assertTrue(any("not finite" in e for e in errors))
        self.assertEqual(sum("not a number" in e for e in errors), 2)

    def test_ultimate_length_and_rising_levels(self):
        errors = self.check(table(heroes=[hero("npc_dota_hero_a", ult=(60, 50)), hero("npc_dota_hero_b", ult=(60, 70, 50))]))["errors"]
        self.assertTrue(any("list of 3" in e for e in errors))
        self.assertTrue(any("rises with level" in e for e in errors))

    def test_unknown_must_stay_unknown(self):
        h = hero(ult=None)
        h["ultimate"]["seconds_by_level"] = [0, 0, 0]
        h["bkb"] = {"status": "unknown"}
        h["tp"] = {"status": "maybe", "seconds": 80}
        errors = self.check(table(heroes=[h]))["errors"]
        self.assertTrue(any("unknown but carries" in e for e in errors))
        self.assertTrue(any("without a reason" in e for e in errors))
        self.assertTrue(any("tp.status" in e for e in errors))

    def test_plausibility_bands_non_whole_and_non_playable_are_warnings(self):
        r = self.check(table(heroes=[hero("npc_dota_hero_a", ult=(0.5, 0.5, 0.5), bkb=9, tp=800),
                                     hero("npc_dota_hero_target_dummy")]))
        self.assertEqual(r["errors"], [])
        text = "\n".join(r["warnings"])
        self.assertIn("ultimate: 0.5/0.5/0.5 s outside", text)
        self.assertIn("not whole", text)
        self.assertIn("bkb: 9 s outside", text)
        self.assertIn("tp: 800 s outside", text)
        self.assertIn("not a draftable hero", text)

    def test_crlf_bytes_warn(self):
        raw = json.dumps(table(), indent=1).replace("\n", "\r\n").encode()
        self.assertTrue(any("CRLF" in w for w in self.check(table(), raw=raw)["warnings"]))

    def test_unknown_rise_across_builds_warns(self):
        a = gate.check_table(self.t.write(table(7021)))
        b = gate.check_table(self.t.write(table(7022, heroes=[hero(ult=None), hero("npc_dota_hero_lina")])))
        self.assertEqual(len(gate.check_sequence([a, b])), 1)

    def test_cli_exit_codes(self):
        self.t.write(table(7021))
        with redirect_stdout(io.StringIO()):
            self.assertEqual(gate.main(["check", str(self.t.dir)]), 0)
            self.t.write(table(7022, heroes=[hero(bkb=-5)]))
            self.assertEqual(gate.main(["check", str(self.t.dir)]), 1)


class DiffTests(unittest.TestCase):
    def test_added_removed_and_changed(self):
        t = TempTables()
        self.addCleanup(t.tmp.cleanup)
        old = t.write(table(7021, heroes=[hero(), hero("npc_dota_hero_lina", (110, 90, 70)), hero("npc_dota_hero_gone")]))
        new_heroes = [hero(bkb=90), hero("npc_dota_hero_lina", (100, 90, 70)), hero("npc_dota_hero_bex")]
        new = t.write(table(7022, heroes=new_heroes))
        d = gate.diff_tables(old, new)
        self.assertEqual([a["hero_id"] for a in d["added"]], ["npc_dota_hero_bex"])
        self.assertEqual(d["removed"], ["npc_dota_hero_gone"])
        self.assertEqual(d["summary"]["changed_by_field"], {"ultimate": 1, "bkb": 1, "tp": 0})
        md = gate.diff_markdown(d)
        self.assertIn("| npc_dota_hero_axe | bkb | 95 | 90 |", md)
        self.assertIn("110/90/70 (axe_culling_blade) | 100/90/70 (axe_culling_blade)", md)
        out = Path(t.tmp.name) / "reports" / "diff"
        with redirect_stdout(io.StringIO()):
            gate.main(["diff", str(old), str(new), "--out", str(out)])
        self.assertEqual(json.loads(Path(f"{out}.json").read_text(encoding="utf-8"))["summary"]["added"], 1)
        self.assertTrue(Path(f"{out}.md").read_text(encoding="utf-8").startswith("# Cooldown table diff: build 7021 -> 7022"))

    def test_identical_tables_report_no_change(self):
        t = TempTables()
        self.addCleanup(t.tmp.cleanup)
        d = gate.diff_tables(t.write(table(7021)), t.write(table(7022)))
        self.assertEqual(d["summary"]["changed_heroes"], 0)
        self.assertIn("No hero row differs", gate.diff_markdown(d))


class IndexTests(unittest.TestCase):
    def setUp(self):
        self.t = TempTables()
        self.addCleanup(self.t.tmp.cleanup)
        self.t.write(table(7021))
        self.t.write(table(7022))

    def test_deterministic_unsigned_index(self):
        a, _ = make_index.build_index(self.t.dir, {})
        b, _ = make_index.build_index(self.t.dir, {})
        self.assertEqual(json.dumps(a), json.dumps(b))
        self.assertIsNone(a["signature"])
        self.assertEqual(a["signing"], "pending-D5-separate-key")
        e = a["entries"][1]
        self.assertEqual((e["build"], e["dataset_rev"], e["bundle_id"], e["supersedes"]), (7022, 1, "cooldowns-b7022-r1", None))
        self.assertEqual(e["bytes"], (self.t.dir / "cooldowns-b7022.numbers.json").stat().st_size)
        self.assertIsNone(e["min_app_version"])

    def test_revision_kept_for_same_bytes_and_bumped_for_new_bytes_never_lowered(self):
        first, _ = make_index.build_index(self.t.dir, {})
        prev = {e["build"]: e for e in first["entries"]}
        same, notes = make_index.build_index(self.t.dir, prev)
        self.assertEqual([e["dataset_rev"] for e in same["entries"]], [1, 1])
        self.assertEqual(notes, [])
        self.t.write(table(7022, heroes=[hero(bkb=90)]))
        bumped, notes = make_index.build_index(self.t.dir, {e["build"]: e for e in same["entries"]})
        e = bumped["entries"][1]
        self.assertEqual((e["dataset_rev"], e["supersedes"]), (2, "cooldowns-b7022-r1"))
        self.assertTrue(any("dataset_rev 1 -> 2" in n for n in notes))
        prev2 = copy.deepcopy({x["build"]: x for x in bumped["entries"]})
        again, _ = make_index.build_index(self.t.dir, prev2)
        self.assertEqual(again["entries"][1]["dataset_rev"], 2)

    def test_gate_error_blocks_the_index(self):
        self.t.write(table(7022, heroes=[hero(tp=0)]))
        with self.assertRaises(SystemExit):
            make_index.build_index(self.t.dir, {})

    def test_refuses_to_write_inside_the_repository(self):
        with redirect_stdout(io.StringIO()), redirect_stdout(io.StringIO()):
            code = make_index.main(["--tables", str(self.t.dir), "--out", str(ROOT / "apps" / "gamedata-index.json")])
        self.assertEqual(code, 2)
        self.assertFalse((ROOT / "apps" / "gamedata-index.json").exists())


class SizeAndSlimTests(unittest.TestCase):
    """The delivery cap (256 KiB for a numbers file) and the slim form that fits under it."""

    def setUp(self):
        self.t = TempTables()
        self.addCleanup(self.t.tmp.cleanup)

    def fat_table(self, count=140):
        files = [f"scripts/npc/heroes/npc_dota_hero_{n}.txt" for n in range(count)]
        heroes = []
        for n in range(count):
            row = hero(f"npc_dota_hero_h{n}")
            row["source"] = ["scripts/npc/items.txt", "scripts/npc/npc_abilities.txt", *files]
            heroes.append(row)
        return table(7050, heroes=heroes)

    def test_a_table_over_the_delivery_cap_is_an_error(self):
        doc = self.fat_table(count=900)
        path = self.t.write(doc)
        self.assertGreater(path.stat().st_size, gate.DELIVERY_MAX_BYTES)
        errors = gate.check_table(path)["errors"]
        self.assertTrue(any("delivery cap" in e for e in errors), errors)

    def test_the_slim_form_of_the_same_table_passes_and_is_much_smaller(self):
        fat = self.fat_table()
        slim_doc = slimmer.slim(fat)
        fat_path = self.t.write(fat, name="cooldowns-b7050.numbers.json")
        slim_path = self.t.write(slim_doc, raw=slimmer.dump(slim_doc), name="cooldowns-b7050.numbers.json")
        self.assertLess(slim_path.stat().st_size, gate.DELIVERY_MAX_BYTES)
        self.assertLess(slim_path.stat().st_size * 4, len(json.dumps(fat, indent=1)))
        report = gate.check_table(slim_path)
        self.assertEqual(report["errors"], [])
        self.assertEqual(report["warnings"], [])
        self.assertNotEqual(fat_path, None)

    def test_slim_keeps_every_number_and_the_source_files_once_in_first_use_order(self):
        fat = self.fat_table(count=3)
        out = slimmer.slim(fat)
        self.assertTrue(all("source" not in row for row in out["heroes"]))
        self.assertEqual(out["sources"][:2], ["scripts/npc/items.txt", "scripts/npc/npc_abilities.txt"])
        self.assertEqual(len(out["sources"]), 5)
        stripped = copy.deepcopy(fat)
        for row in stripped["heroes"]:
            row.pop("source")
        expected = {**stripped, "sources": out["sources"]}
        self.assertEqual(out, expected)
        self.assertEqual(fat["heroes"][0]["source"][0], "scripts/npc/items.txt", "the input is not changed")

    def test_slim_is_idempotent_and_keeps_rows_without_sources(self):
        once = slimmer.slim(self.fat_table(count=3))
        self.assertEqual(slimmer.slim(once), once)
        plain = table(7051, heroes=[{k: v for k, v in hero().items() if k != "source"}])
        self.assertNotIn("sources", slimmer.slim(plain))

    def test_slim_merges_different_lists_without_losing_a_file(self):
        a, b = hero(), hero("npc_dota_hero_lina")
        a["source"], b["source"] = ["x.txt", "y.txt"], ["y.txt", "z.txt"]
        self.assertEqual(slimmer.slim(table(heroes=[a, b]))["sources"], ["x.txt", "y.txt", "z.txt"])

    def test_dump_is_the_curate_byte_form(self):
        raw = slimmer.dump({"b": 1, "a": [1, 2]})
        self.assertEqual(raw, b'{\n "a": [\n  1,\n  2\n ],\n "b": 1\n}\n')

    def test_sources_must_be_a_list_of_strings(self):
        doc = table()
        doc["sources"] = "scripts/npc/items.txt"
        self.assertTrue(any("sources is not a list" in e for e in gate.check_table(self.t.write(doc))["errors"]))
        doc["sources"] = ["scripts/npc/items.txt"]
        self.assertEqual(gate.check_table(self.t.write(doc))["errors"], [])

    def test_command_line_reports_without_writing_and_rewrites_with_write(self):
        path = self.t.write(self.fat_table(count=3), name="cooldowns-b7050.numbers.json")
        before = path.read_bytes()
        with redirect_stdout(io.StringIO()):
            self.assertEqual(slimmer.main([str(path)]), 1)
        self.assertEqual(path.read_bytes(), before)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(slimmer.main([str(path), "--write"]), 0)
        self.assertNotEqual(path.read_bytes(), before)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(slimmer.main([str(path)]), 0)


class BundledTablesTests(unittest.TestCase):
    """The tables shipped in the app are the files a publish would send: they must fit the delivery cap."""

    TABLES = ROOT / "apps" / "desktop" / "src" / "assets" / "game-data" / "7.42"

    def test_the_cap_equals_the_one_in_the_delivery_crate(self):
        text = (ROOT / "crates" / "kohbor-gamedata" / "src" / "lib.rs").read_text(encoding="utf-8")
        match = re.search(r"pub const MAX_NUMBERS_BYTES: u64 = (\d+) \* 1024;", text)
        self.assertIsNotNone(match, "MAX_NUMBERS_BYTES not found in crates/kohbor-gamedata/src/lib.rs")
        self.assertEqual(int(match.group(1)) * 1024, gate.DELIVERY_MAX_BYTES)

    def test_every_bundled_table_is_slim_and_under_the_cap(self):
        files = sorted(self.TABLES.glob("cooldowns-b*.numbers.json"))
        self.assertTrue(files)
        for path in files:
            raw = path.read_bytes()
            self.assertLess(len(raw), gate.DELIVERY_MAX_BYTES, path.name)
            self.assertEqual(slimmer.dump(slimmer.slim(json.loads(raw.decode("utf-8")))), raw, f"{path.name} is not in slim form")


if __name__ == "__main__":
    unittest.main()

"""Tests for the game dataset pipeline (tools/gamedata), standard library only, synthetic fixtures only.

No test reads the installed game. Evidence class: source/synthetic.
"""

from __future__ import annotations

import json
import struct
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "gamedata"))

import coverage  # noqa: E402
import curate  # noqa: E402
import keyvalues  # noqa: E402
import kv3  # noqa: E402
import normalize  # noqa: E402
import records as R  # noqa: E402
import texture  # noqa: E402
import vpk  # noqa: E402
from extract import find_game, parse_steam_inf  # noqa: E402

# The pipeline's module names (extract, normalize, ...) are generic; drop them so other tool tests that import
# their own modules of the same name are not handed these.
sys.path.remove(str(ROOT / "tools" / "gamedata"))
for _name in ("coverage", "curate", "keyvalues", "kv3", "normalize", "records", "texture", "vpk", "extract", "s2resource"):
    sys.modules.pop(_name, None)


# ---------------------------------------------------------------- builders

def make_vpk(files: dict[str, bytes], bad_crc: str | None = None) -> bytes:
    """VPK v2 with every entry stored after the tree (archive index 0x7fff)."""
    tree = bytearray()
    data = bytearray()
    by_ext: dict[str, dict[str, list]] = {}
    for path, body in files.items():
        folder, _, leaf = path.rpartition("/")
        name, _, ext = leaf.rpartition(".")
        by_ext.setdefault(ext, {}).setdefault(folder or " ", []).append((name, body, path))
    for ext, folders in by_ext.items():
        tree += ext.encode() + b"\0"
        for folder, items in folders.items():
            tree += folder.encode() + b"\0"
            for name, body, path in items:
                crc = zlib.crc32(body) & 0xFFFFFFFF
                if path == bad_crc:
                    crc ^= 1
                tree += name.encode() + b"\0" + struct.pack("<IHHIIH", crc, 0, 0x7FFF, len(data), len(body), 0xFFFF)
                data += body
            tree += b"\0"
        tree += b"\0"
    tree += b"\0"
    header = struct.pack("<IIIIIII", 0x55AA1234, 2, len(tree), len(data), 0, 0, 0)
    return header + bytes(tree) + bytes(data)


def make_resource(blocks: list[tuple[bytes, bytes]], payload: bytes = b"") -> bytes:
    """Resource header v12 with the given blocks; ``payload`` follows the metadata (texture pixels)."""
    count = len(blocks)
    table_start = 16
    data_start = table_start + 12 * count
    body = bytearray()
    entries = bytearray()
    for index, (tag, content) in enumerate(blocks):
        entry_at = table_start + 12 * index
        offset = data_start + len(body)
        entries += tag + struct.pack("<II", offset - (entry_at + 4), len(content))
        body += content
    total = data_start + len(body)
    head = struct.pack("<IHHII", total, 12, 0, table_start - 8, count)
    return head + bytes(entries) + bytes(body) + payload


def make_vtex(width: int, height: int, fmt: int, payload: bytes, red2: bytes = b"") -> bytes:
    vtex = struct.pack("<H", 1) + b"\0" * 18 + struct.pack("<HHHBB", width, height, 1, fmt, 1)
    blocks = [(b"DATA", vtex)]
    if red2:
        blocks.insert(0, (b"RED2", red2))
    return make_resource(blocks, payload)


class Kv3Builder:
    """Tiny encoder for the KV3 version 5 layout read by tools/gamedata/kv3.py (compression 0)."""

    def __init__(self):
        self.strings: list[str] = []
        self.objs, self.bytes_, self.ints, self.eight, self.types = [], bytearray(), [], bytearray(), bytearray()
        self.aux_ints, self.aux_eight, self.blocks = [], bytearray(), []

    def sid(self, s):
        if s not in self.strings:
            self.strings.append(s)
        return self.strings.index(s)

    def put(self, v):
        if isinstance(v, kv3.Unresolved):
            self.types.append(v.type_code)
        elif v is None:
            self.types.append(1)
        elif v is True:
            self.types.append(13)
        elif v is False:
            self.types.append(14)
        elif isinstance(v, int):
            self.types.append(11)
            self.ints.append(v)
        elif isinstance(v, float):
            self.types.append(5)
            self.eight += struct.pack("<d", v)
        elif isinstance(v, str):
            self.types += bytes([0x86, 0])  # string with a flag byte
            self.ints.append(self.sid(v))
        elif isinstance(v, bytes):
            self.types.append(7)
            self.blocks.append(0)
        elif isinstance(v, tuple):  # aux double array
            self.types += bytes([25, 5])
            self.bytes_.append(len(v))
            for x in v:
                self.aux_eight += struct.pack("<d", x)
        elif isinstance(v, list):
            self.types.append(8)
            self.ints.append(len(v))
            for x in v:
                self.put(x)
        elif isinstance(v, dict):
            self.types.append(9)
            self.objs.append(len(v))
            for k, x in v.items():
                self.ints.append(self.sid(k))
                self.put(x)

    def build(self, root) -> bytes:
        self.put(root)
        strings = b"".join(s.encode() + b"\0" for s in self.strings)
        aux_ints = [len(self.strings)] + self.aux_ints
        buf1 = bytearray(strings)
        buf1 += b"\0" * (-len(buf1) % 4)
        buf1 += struct.pack(f"<{len(aux_ints)}i", *aux_ints)
        buf1 += b"\0" * (-len(buf1) % 8)
        buf1 += self.aux_eight
        buf2 = bytearray(struct.pack(f"<{len(self.objs)}i", *self.objs))
        buf2 += self.bytes_
        buf2 += b"\0" * (-len(buf2) % 4)
        buf2 += struct.pack(f"<{len(self.ints)}i", *self.ints)
        buf2 += b"\0" * (-len(buf2) % 8)
        buf2 += self.eight + self.types + struct.pack(f"<{len(self.blocks)}I", *self.blocks)
        buf2 += struct.pack("<I", kv3.TRAILER)
        h = bytearray(120)
        h[0:4] = kv3.MAGIC_V5
        put = lambda off, v: struct.pack_into("<I", h, off, v)  # noqa: E731
        put(20, 0)
        put(28, len(strings))
        put(32, len(aux_ints))
        put(36, len(self.aux_eight) // 8)
        put(40, len(self.types))
        put(48, len(buf1) + len(buf2))
        put(56, len(self.blocks))
        put(72, len(buf1))
        put(80, len(buf2))
        put(88, len(self.bytes_))
        put(96, len(self.ints))
        put(100, len(self.eight) // 8)
        put(108, len(self.objs))
        return bytes(h) + bytes(buf1) + bytes(buf2)


# ---------------------------------------------------------------- tests

class VpkTests(unittest.TestCase):
    def test_reads_entries_case_insensitively_and_checks_crc(self):
        blob = make_vpk({"scripts/npc/a.txt": b"hello", "maps/x.vents_c": b"\x01\x02"})
        v = vpk.Vpk(blob)
        self.assertEqual(v.read_path("Scripts/NPC/A.txt"), b"hello")
        self.assertEqual([e.path for e in v.list_prefix("scripts/npc", "txt")], ["scripts/npc/a.txt"])
        self.assertIsNone(v.find("missing.txt"))

    def test_crc_mismatch_and_bad_signature_fail(self):
        v = vpk.Vpk(make_vpk({"a/b.txt": b"x"}, bad_crc="a/b.txt"))
        with self.assertRaises(vpk.VpkError):
            v.read(v.find("a/b.txt"))
        with self.assertRaises(vpk.VpkError):
            vpk.Vpk(b"\0" * 40)

    def test_reads_from_disk_without_writing(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "test_dir.vpk"
            path.write_bytes(make_vpk({"x/y.txt": b"abc"}))
            before = path.stat().st_mtime_ns
            self.assertEqual(vpk.Vpk(path).read_path("x/y.txt"), b"abc")
            self.assertEqual(path.stat().st_mtime_ns, before)


class KeyValuesTests(unittest.TestCase):
    def test_comments_nesting_duplicates_and_escapes(self):
        root = keyvalues.parse('﻿// c\n"A" // x\n{ "k" "1" "K" "2" /* b */ "n" { "q" "a\\"b" } u v }')
        a = root.object("a")
        self.assertEqual(a.scalar("k"), "2")  # last wins, case-insensitive
        self.assertEqual(a.object("N").scalar("q"), 'a"b')
        self.assertEqual(a.scalar("u"), "v")

    def test_errors(self):
        for bad in ('"a" {', '"a"', '}', '"a" "b', '/* x'):
            with self.assertRaises(keyvalues.KvParseError):
                keyvalues.parse(bad)


class Kv3Tests(unittest.TestCase):
    def sample(self):
        return {"m_name": "lump", "list": [1, "two", None, True], "n": 2.5,
                "pos": (1.0, -2.0, 3.5), "blob": b"", "flag": kv3.Unresolved(27), "f": False}

    def test_round_trip_of_the_supported_types(self):
        out = kv3.loads(Kv3Builder().build(self.sample()))
        self.assertEqual(out["m_name"], "lump")
        self.assertEqual(out["list"], [1, "two", None, True])
        self.assertEqual(out["n"], 2.5)
        self.assertEqual(out["pos"], [1.0, -2.0, 3.5])
        self.assertIsInstance(out["blob"], kv3.Blob)
        self.assertEqual(out["flag"], kv3.Unresolved(27))
        self.assertIs(out["f"], False)

    def test_count_mismatch_and_unknown_type_fail_closed(self):
        data = bytearray(Kv3Builder().build({"a": 1}))
        struct.pack_into("<I", data, 96, 99)  # declare more ints than present
        with self.assertRaises(Exception):
            kv3.loads(bytes(data))
        b = Kv3Builder()
        raw = bytearray(b.build({"a": 1}))
        # the type stream ends right before the block sizes and trailer: change the int type 11 to 22
        idx = raw.rfind(bytes([11]))
        raw[idx] = 22
        with self.assertRaises(kv3.Kv3Error):
            kv3.loads(bytes(raw))
        with self.assertRaises(kv3.Kv3Error):
            kv3.loads(b"VKV\x03" + b"\0" * 200)


class TextureTests(unittest.TestCase):
    def png_pixels(self, png: bytes):
        pos, idat, width = 8, b"", None
        while pos < len(png):
            length = struct.unpack_from(">I", png, pos)[0]
            kind = png[pos + 4:pos + 8]
            body = png[pos + 8:pos + 8 + length]
            if kind == b"IHDR":
                width = struct.unpack(">I", body[:4])[0]
            if kind == b"IDAT":
                idat += body
            pos += 12 + length
        raw = zlib.decompress(idat)
        stride = width * 4 + 1
        return [raw[i * stride + 1:(i + 1) * stride] for i in range(len(raw) // stride)]

    def test_dxt1_known_block(self):
        block = struct.pack("<HHI", 0xF800, 0x001F, 0b01)  # pixel 0 -> color1 (blue), rest color0 (red)
        decoded = texture.decode_vtex_c(make_vtex(4, 4, 1, block))
        rows = self.png_pixels(decoded.png)
        self.assertEqual(rows[0][0:4], bytes([0, 0, 255, 255]))
        self.assertEqual(rows[0][4:8], bytes([255, 0, 0, 255]))

    def test_dxt5_alpha_and_partial_edge(self):
        alpha = bytes([255, 0]) + (0b001).to_bytes(6, "little")  # pixel 0 uses alpha1 = 0
        color = struct.pack("<HHI", 0xFFFF, 0x0000, 0)
        decoded = texture.decode_vtex_c(make_vtex(3, 2, 2, alpha + color))
        rows = self.png_pixels(decoded.png)
        self.assertEqual(len(rows), 2)
        self.assertEqual(rows[0][0:4], bytes([255, 255, 255, 0]))
        self.assertEqual(rows[0][4:8], bytes([255, 255, 255, 255]))

    def test_bgra_and_embedded_png(self):
        decoded = texture.decode_vtex_c(make_vtex(1, 1, 28, bytes([1, 2, 3, 4])))
        self.assertEqual(self.png_pixels(decoded.png)[0], bytes([3, 2, 1, 4]))
        png = texture.encode_png(1, 1, bytes([9, 8, 7, 6]))
        decoded = texture.decode_vtex_c(make_vtex(1, 1, 16, png + b"trailing"))
        self.assertEqual(decoded.png, png)

    def test_ycocg_flag_and_unsupported(self):
        alpha = bytes([200, 200]) + b"\0" * 6
        color = struct.pack("<HHI", 0x8410, 0x8410, 0)
        decoded = texture.decode_vtex_c(make_vtex(4, 4, 2, alpha + color, red2=b"..YCoCg Conv.."))
        self.assertTrue(decoded.ycocg)
        with self.assertRaises(texture.TextureError):
            texture.decode_vtex_c(make_vtex(4, 4, 7, b"\0" * 64))
        with self.assertRaises(texture.TextureError):
            texture.decode_vtex_c(make_vtex(8, 8, 1, b"\0" * 8))


class RecordRuleTests(unittest.TestCase):
    SOURCES = {"s": {}}

    def test_unknown_needs_reason_and_null_needs_unknown(self):
        R.validate_record(R.unknown("NO_SOURCE"), self.SOURCES)
        with self.assertRaises(R.RecordError):
            R.validate_record({"v": None, "st": "unknown"}, self.SOURCES)
        with self.assertRaises(R.RecordError):
            R.validate_record({"v": None, "st": "known", "src": "s"}, self.SOURCES)
        with self.assertRaises(R.RecordError):
            R.validate_record({"v": 0, "st": "unknown", "reason": "NO_SOURCE"}, self.SOURCES)
        with self.assertRaises(R.RecordError):
            R.unknown("MADE_UP")

    def test_source_method_and_counts(self):
        with self.assertRaises(R.RecordError):
            R.validate_record(R.known(1, "nope"), self.SOURCES)
        with self.assertRaises(R.RecordError):
            R.validate_record({"v": 1, "st": "derived", "src": "s"}, self.SOURCES)
        bundle = {"sources": self.SOURCES, "a": {"x": R.known(1, "s"), "y": [R.unknown("NO_SOURCE")]},
                  "b": R.needs_check(2, "s", "SOURCES_DISAGREE", [{"v": 3, "src": "s"}])}
        counts = R.validate_bundle(bundle)
        self.assertEqual((counts["known"], counts["unknown"], counts["needs_check"]), (1, 1, 1))

    def test_zero_fill_is_rejected(self):
        with self.assertRaises(R.RecordError):
            R.check_no_zero_fill(False, R.known(0, "s"))
        R.check_no_zero_fill(False, R.unknown("NOT_IN_SOURCE"))

    def test_numbers_profile_lint(self):
        curate.lint_numbers_profile({"a": "abc"})
        with self.assertRaises(R.RecordError):
            curate.lint_numbers_profile({"a": "โกลด์"})
        with self.assertRaises(R.RecordError):
            curate.lint_numbers_profile({"a": "images/x.png"})


UNITS_TXT = """
"DOTAUnits"
{
  "npc_dota_units_base" { "MagicalResistance" "0" "ArmorPhysical" "0" }
  "npc_dota_neutral_a" { "StatusHealth" "300" "ArmorPhysical" "2" "MovementSpeed" "fast" "Ability1" "x_ab" "Ability2" "" }
}
"""


class NormalizeTests(unittest.TestCase):
    def test_enemy_timer_cooldowns_are_taken_only_from_source_and_missing_stays_unknown(self):
        with tempfile.TemporaryDirectory() as folder:
            raw = Path(folder) / "raw"
            (raw / "pak01" / "scripts/npc/heroes").mkdir(parents=True)
            (raw / "pak01" / "scripts/npc/npc_abilities.txt").write_text(
                '"DOTAAbilities" { "hero_ult" { "AbilityType" "ABILITY_TYPE_ULTIMATE" "AbilityCooldown" "100 80 60" } }', encoding="utf-8")
            (raw / "pak01" / "scripts/npc/items.txt").write_text(
                '"DOTAAbilities" { "item_black_king_bar" { "AbilityCooldown" "95" } "item_tpscroll" { "AbilityCooldown" "80" } }', encoding="utf-8")
            hero_path = "scripts/npc/heroes/npc_dota_hero_test.txt"
            (raw / "pak01" / hero_path).write_text(
                '"DOTAHeroes" { "npc_dota_hero_test" { "Ability6" "hero_ult" } }', encoding="utf-8")
            unknown_path = "scripts/npc/heroes/npc_dota_hero_unknown.txt"
            (raw / "pak01" / unknown_path).write_text(
                '"DOTAHeroes" { "npc_dota_hero_unknown" { "Ability6" "missing_ult" } }', encoding="utf-8")
            rows = normalize.enemy_timer_cooldowns(raw, {"files": [{"path": hero_path}, {"path": unknown_path}]})
            self.assertEqual(rows[0]["ultimate"], {"status": "known", "ability_id": "hero_ult", "seconds_by_level": [100, 80, 60]})
            self.assertEqual((rows[0]["bkb"]["seconds"], rows[0]["tp"]["seconds"]), (95, 80))
            self.assertEqual(rows[1]["ultimate"], {"status": "unknown", "reason": "NOT_IN_SOURCE"})

    def test_unit_field_statuses_never_zero_fill(self):
        _, versions, abilities = normalize._units(UNITS_TXT, 1, "run", {})
        unit = next(v for v in versions if v["unit_name"] == "npc_dota_neutral_a")
        meta = unit["field_meta"]
        self.assertEqual((unit["hp"], meta["hp"]["status"]), (300, "known"))
        self.assertEqual((unit["magic_resist"], meta["magic_resist"]["reason"]), (0, "INHERITED_FROM_UNITS_BASE"))
        self.assertEqual(meta["magic_resist"]["status"], "needs_check")
        self.assertEqual((unit["move_speed"], meta["move_speed"]["reason"]), (None, "SOURCE_UNREADABLE"))
        self.assertEqual((unit["bounty_xp"], meta["bounty_xp"]["reason"]), (None, "NOT_IN_SOURCE"))
        self.assertEqual([a["ability_name"] for a in abilities], ["x_ab"])

    def test_ability_values_per_level(self):
        obj = keyvalues.parse('"x_ab" { "MaxLevel" "2" "AbilityCooldown" "10 8" '
                              '"AbilityValues" { "r" { "value" "100 200" "affected_by_aoe_increase" "1" } "s" "x" } }')
        defs = [("p:f.txt", "x_ab", obj.object("x_ab"))]
        ids, versions, values = normalize._abilities(defs, {"x_ab": 7}, 1, "run")
        self.assertEqual(ids[0]["ability_id"], 7)
        r_rows = [v for v in values if v["key"] == "r"]
        self.assertEqual([(v["level"], v["value"]) for v in r_rows], [(1, 100), (2, 200)])
        s_row = next(v for v in values if v["key"] == "s")
        self.assertEqual((s_row["value"], s_row["status"], s_row["reason"]), (None, "unknown", "SOURCE_UNREADABLE"))
        self.assertEqual([v["value"] for v in values if v["key"] == "AbilityCooldown"], [10, 8])

    def test_lane_path_chain_and_broken_chain(self):
        ents = [
            {"classname": "npc_dota_spawner_good_mid", "targetname": "sp", "first_waypoint": "c1", "origin": [0, 0, 0]},
            {"classname": "path_corner", "targetname": "c1", "target": "c2", "origin": [3, 4, 0]},
            {"classname": "path_corner", "targetname": "c2", "target": "c2", "origin": [3, 10, 50]},
            {"classname": "npc_dota_spawner_bad_mid", "targetname": "sp2", "first_waypoint": "missing", "origin": [1, 1, 1]},
        ]
        rows = {(r["lane"], r["side"]): r for r in normalize.lane_paths(ents, 1, "run")}
        mid = rows[("mid", "radiant")]
        self.assertEqual(mid["route_length_2d"], 11.0)
        self.assertEqual(mid["waypoints"], ["sp", "c1", "c2"])
        self.assertIsNone(mid["length_to_river"])
        self.assertEqual(rows[("mid", "dire")]["status"], "unknown")
        self.assertEqual(rows[("top", "radiant")]["reason"], "NO_SOURCE")

    def test_numbers(self):
        self.assertEqual(normalize.parse_number("2"), 2)
        self.assertEqual(normalize.parse_number(".9"), 0.9)
        self.assertIsNone(normalize.parse_number("nan"))
        self.assertEqual(normalize.parse_number_list("10% 20%"), [10, 20])
        self.assertIsNone(normalize.parse_number_list("1 x"))


class CurateTests(unittest.TestCase):
    def test_scope_resolution_matches_the_app(self):
        rules = {"fallback_bounty": {"units": {"kobold": [1, 2, 3]}}, "summons": {"npc_dota_neutral_b": ["npc_dota_c"]},
                 "groups": {"radiant": {"small": [{"units": [["d", 1]]}]}},
                 "lane": {"unit_ids": {"melee": {"radiant": "npc_dota_creep_goodguys_melee"}}}}
        self.assertEqual(curate.scope_ids(rules), ["d", "kobold", "npc_dota_c", "npc_dota_creep_goodguys_melee", "npc_dota_neutral_b"])
        names = {"npc_dota_neutral_kobold", "npc_dota_d"}
        self.assertEqual(curate.resolve("kobold", names), "npc_dota_neutral_kobold")
        self.assertEqual(curate.resolve("d", names), "npc_dota_d")
        self.assertIsNone(curate.resolve("zzz", names))
        self.assertEqual(curate.kinds_for(rules)["npc_dota_creep_goodguys_melee"], "lane")

    def test_render(self):
        self.assertEqual(curate.render("Deals %dmg% damage<br>%%x <font color='r'>%missing%</font>", {"dmg": [10, 20.5]}),
                         "Deals 10 / 20.5 damage\n%x —")


class CoverageTests(unittest.TestCase):
    """DATA-006: per-build coverage counts come from the data; patch stays as recorded; nothing is certified."""

    @staticmethod
    def hero(**over):
        h = {"primaryAttribute": "strength",
             "attributes": {a: {"base": 20, "gain": 2.0} for a in ("strength", "agility", "intelligence")},
             "armor": 1, "moveSpeed": 300, "magicResistance": 25,
             "attack": {"type": "melee", "baseAttackTime": 1.7, "damageMin": 20, "damageMax": 24, "range": 150},
             "health": {"base": 200, "regen": 1}, "mana": {"base": 75, "regen": 0},
             "abilities": [{"slot": 1, "name": "a_one", "ultimate": None, "behavior": ["X"], "modifiers": []}]}
        h.update(over)
        return h

    STATS = {"build": 6989, "patch": "unverified", "provenance": {"vpk": [{"path": "p.vpk", "sha256": "ab" * 32}]},
             "heroes": {}, "items": {}}

    def stats(self):
        s = json.loads(json.dumps(self.STATS))
        s["heroes"] = {"full": self.hero(), "no_armor": self.hero(armor=None),
                       "no_attack_range": self.hero(attack={"type": "melee", "baseAttackTime": 1.7, "damageMin": 20,
                                                            "damageMax": 24, "range": None}),
                       "no_abilities": self.hero(abilities=[]),
                       "bad_ability": self.hero(abilities=[{"slot": 1, "name": "b", "ultimate": None, "behavior": [],
                                                            "modifiers": []}])}
        s["items"] = {"ok": {"attributes": {"strength": 1}, "effects": {"armor": 2}, "unknown": {}},
                      "null_effect": {"attributes": {"strength": 1}, "effects": {"armor": None}, "unknown": {}}}
        return s

    def test_stats_counts_come_from_the_data(self):
        c = coverage.stats_coverage(self.stats())
        self.assertEqual(c["heroes"], {"total": 5, "known": 2, "unknown": 3})
        self.assertEqual(c["abilities"], {"total": 4, "known": 3, "unknown": 1})
        self.assertEqual(c["items"], {"total": 2, "known": 1, "unknown": 1})
        for part in c.values():
            if isinstance(part, dict) and "total" in part:
                self.assertEqual(part["known"] + part["unknown"], part["total"])

    def test_empty_data_counts_zero_not_invented(self):
        c = coverage.stats_coverage({"heroes": {}, "items": {}})
        self.assertEqual(c["heroes"], {"total": 0, "known": 0, "unknown": 0})

    def test_block_keeps_patch_unverified_and_claims_nothing(self):
        block = coverage.coverage_block(self.stats(), source_sha256="cd" * 32)
        self.assertEqual(block["patch"], "unverified")
        self.assertEqual(block["build"], 6989)
        self.assertEqual(block["source_sha256"], ["ab" * 32])
        self.assertEqual(block["certified"], False)
        self.assertIn("DEC-GAME-DATA", block["certification"])
        self.assertNotIn("damage", json.dumps(block).lower())
        self.assertEqual(block["stats_file_sha256"], "cd" * 32)

    def test_bundle_counts_units_and_abilities(self):
        k = R.known(1, "s")
        u = R.unknown("NOT_IN_SOURCE")
        bundle = {"units": {"u1": {"fields": {"a": k, "b": k}}, "u2": {"fields": {"a": k, "b": u}}},
                  "abilities": {"x": {"defined": u}, "y": {"max_level": k, "values": {"v": k}}}}
        c = coverage.bundle_coverage(bundle)
        self.assertEqual(c["units"], {"total": 2, "known": 1, "unknown": 1})
        self.assertEqual(c["abilities"], {"total": 2, "known": 1, "unknown": 1})

    def test_attach_writes_manifest_block(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            (out / "numbers").mkdir()
            bundle = {"units": {}, "abilities": {}}
            (out / "numbers" / "gamedata-b6989.numbers.json").write_text(json.dumps(bundle), encoding="utf-8")
            stats_path = out / "stats.json"
            stats_path.write_text(json.dumps(self.stats()), encoding="utf-8")
            manifest = {"build": 6989, "patch": "7.42", "patch_confidence": "unknown", "files": {}}
            coverage.attach(manifest, out, stats_path)
            self.assertEqual(manifest["coverage"]["bundle"]["units"]["total"], 0)
            self.assertEqual(manifest["coverage"]["stats"]["heroes"]["total"], 5)
            on_disk = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(on_disk["coverage"], manifest["coverage"])
            # a stats file of another build is not counted for this one
            other = self.stats()
            other["build"] = 7000
            stats_path.write_text(json.dumps(other), encoding="utf-8")
            coverage.attach(manifest, out, stats_path)
            self.assertIsNone(manifest["coverage"]["stats"])
            coverage.attach(manifest, out, None)
            self.assertIsNone(manifest["coverage"]["stats"])


class ExtractHelperTests(unittest.TestCase):
    def test_steam_inf_and_find_game(self):
        self.assertEqual(parse_steam_inf("ClientVersion=6997\nX=y\n")["ClientVersion"], "6997")
        with tempfile.TemporaryDirectory() as tmp:
            lib = Path(tmp)
            (lib / "steamapps/common/dota 2 beta/game/dota/cfg").mkdir(parents=True)
            (lib / "steamapps/appmanifest_570.acf").write_text('"AppState"\n{\n "installdir" "dota 2 beta"\n}\n')
            self.assertEqual(find_game([lib]), (lib / "steamapps/common/dota 2 beta").resolve())
            (lib / "steamapps/appmanifest_570.acf").write_text('"installdir" "../evil"\n')
            self.assertIsNone(find_game([lib]))


if __name__ == "__main__":
    unittest.main()

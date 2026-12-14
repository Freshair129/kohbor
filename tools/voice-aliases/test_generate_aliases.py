from __future__ import annotations

import contextlib
import io
import json
import sys
import unittest
import uuid
from pathlib import Path


TOOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOL_DIR.parents[1]
if str(TOOL_DIR) not in sys.path:
    sys.path.insert(0, str(TOOL_DIR))

import generate_aliases as generator


EARTHSHAKER = "npc_dota_hero_earthshaker"
EARTH_SPIRIT = "npc_dota_hero_earth_spirit"
AXE = "npc_dota_hero_axe"
ZUUS = "npc_dota_hero_zuus"
BASE = "npc_dota_hero_base"
TARGET_DUMMY = "npc_dota_hero_target_dummy"
NON_PLAYABLE = [BASE, TARGET_DUMMY]
HERO_IDS = [AXE, ZUUS, EARTHSHAKER, EARTH_SPIRIT]

EXCEPTIONS = {"nevermore": "Shadow Fiend", "antimage": "Anti-Mage", "zuus": "Zeus"}
HAND = {"es": [EARTHSHAKER, EARTH_SPIRIT]}
TEAM = {
    EARTHSHAKER: ["ชนซ้ำ", "ผู้ตี", "shaker", "ES", "!!!", " "],
    EARTH_SPIRIT: ["ชนซ้ำ", "จิต"],
    AXE: ["ผู้ขวาน"],
}
GENERATED_FROM = {
    "cooldown_table": "apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json",
    "hero_name_ts": "apps/desktop/src/deck/heroName.ts (UNVERIFIED against the current patch)",
    "hand_list": "tools/voice-aliases/hand_aliases.json",
    "team_list": "tools/voice-aliases/thai_aliases.json",
}
EXPECTED_SOURCE_ORDER = {name: index for index, name in enumerate(generator.SOURCES)}


def fixture_document() -> dict:
    return generator.build_document(
        build=742,
        hero_ids=HERO_IDS,
        exceptions=EXCEPTIONS,
        hand=HAND,
        team=TEAM,
        generated_from=GENERATED_FROM,
    )


def aliases_by_hero(document: dict) -> dict[str, list[dict]]:
    return {
        row.get("hero_id"): row.get("aliases", [])
        for row in document.get("entries", [])
        if isinstance(row, dict)
    }


def alias_document(entries: list[tuple[str, list[tuple[str, str]]]]) -> dict:
    return {
        "entries": [
            {
                "hero_id": hero_id,
                "aliases": [
                    {"text": text, "source": source, "reviewed": False}
                    for text, source in aliases
                ],
            }
            for hero_id, aliases in entries
        ]
    }


class NormalizeTests(unittest.TestCase):
    def test_normalize_matches_canonical_thai_cases_and_is_idempotent(self) -> None:
        cases = [
            ("A Z ๑๒๓", "az123"),
            ("๐๑๒๓๔๕๖๗๘๙", "0123456789"),
            (" A,!?\u200bB\u200cC\u200dD\ufeffE 😀 Ж", "abcde"),
            ("abcฯๆ", "abc"),
            # Visible: นํา -> นำ (decomposed sara am fold).
            ("\u0E19\u0E4D\u0E32", "\u0E19\u0E33"),
            # Visible: ขี้ stays ขี้.
            ("\u0E02\u0E35\u0E49", "\u0E02\u0E35\u0E49"),
            # Visible: เลี้ยง stays เลี้ยง.
            ("เ\u0E25\u0E35\u0E49\u0E22\u0E07", "เ\u0E25\u0E35\u0E49\u0E22\u0E07"),
            # Visible: ที่ stays ที่.
            ("\u0E17\u0E35\u0E48", "\u0E17\u0E35\u0E48"),
            # Visible: ก็ stays ก็.
            ("\u0E01\u0E47", "\u0E01\u0E47"),
            # Visible: กุ่ stays กุ่.
            ("\u0E01\u0E38\u0E48", "\u0E01\u0E38\u0E48"),
            # Visible: กุ่ -> กุ่ (nonzero ccc marks reorder canonically).
            ("\u0E01\u0E48\u0E38", "\u0E01\u0E38\u0E48"),
            # Visible: กฺุ่ -> กฺุ่ (stable sort across the complete nonzero ccc run).
            ("\u0E01\u0E48\u0E38\u0E3A", "\u0E01\u0E3A\u0E38\u0E48"),
            # Visible: ก์ุ stays ก์ุ (U+0E4C has ccc 0 and is never moved).
            ("\u0E01\u0E4C\u0E38", "\u0E01\u0E4C\u0E38"),
            # Visible: ก่์ิ stays ก่์ิ (ccc-0 marks break the run).
            ("\u0E01\u0E48\u0E4C\u0E34", "\u0E01\u0E48\u0E4C\u0E34"),
            # Visible: ข้ี stays ข้ี; normalization does not repair tone/vowel order.
            ("\u0E02\u0E49\u0E35", "\u0E02\u0E49\u0E35"),
            # Visible: น้ํา stays น้ํา (tone before sara am is preserved).
            ("\u0E19\u0E49\u0E33", "\u0E19\u0E49\u0E33"),
        ]

        for value, expected in cases:
            with self.subTest(value=value):
                actual = generator.normalize(value)
                self.assertEqual(actual, expected)
                self.assertEqual(generator.normalize(actual), actual)


class SourcesTests(unittest.TestCase):
    def test_only_display_hand_and_team_sources_exist(self) -> None:
        self.assertEqual(generator.SOURCES, ("spoken_en", "hand", "team"))
        for removed in ("parse_localization", "split_name_alias", "LOCALIZATION_FILES"):
            self.assertFalse(hasattr(generator, removed), removed)


class DisplayNameTests(unittest.TestCase):
    def test_exception_parser_and_display_name_rules(self) -> None:
        source = '''
const PREFIX = "npc_dota_hero_";
const EXCEPTIONS: Readonly<Record<string, string>> = {
  nevermore: "Shadow Fiend", antimage: "Anti-Mage", zuus: "Zeus",
};
'''
        exceptions = generator.english_display_names(source)
        self.assertEqual(
            exceptions,
            {"nevermore": "Shadow Fiend", "antimage": "Anti-Mage", "zuus": "Zeus"},
        )
        self.assertEqual(
            (
                generator.display_name("npc_dota_hero_storm_spirit", exceptions),
                generator.display_name("npc_dota_hero_antimage", exceptions),
                generator.display_name("npc_dota_hero_nevermore", exceptions),
            ),
            ("Storm Spirit", "Anti-Mage", "Shadow Fiend"),
        )


def display_names(document: dict) -> dict[str, str]:
    return {row["hero_id"]: row.get("display_name") for row in document["entries"]}


class SpokenDisplayNameTests(unittest.TestCase):
    """The name a reply speaks is kept apart from the normalized aliases used for matching."""

    def build(self, hero_ids, team, hand=None, exceptions=None) -> dict:
        return generator.build_document(
            build=742,
            hero_ids=hero_ids,
            exceptions=EXCEPTIONS if exceptions is None else exceptions,
            hand=HAND if hand is None else hand,
            team=team,
            generated_from=GENERATED_FROM,
        )

    def test_a_hero_with_a_team_thai_spelling_is_named_by_the_first_one_as_written(self) -> None:
        raw = "แอ็กซ์ๆ ฯ"
        document = self.build([AXE, EARTHSHAKER], {AXE: ["axe", raw, "แอกซ์"], EARTHSHAKER: ["shaker"]})
        names = display_names(document)
        self.assertEqual(names[AXE], "แอ็กซ์ๆ ฯ")
        # The matching alias is still the normalized spelling; the spoken text is not.
        self.assertNotEqual(generator.normalize(raw), raw)
        self.assertIn(
            generator.normalize(raw),
            [row["text"] for row in aliases_by_hero(document)[AXE]],
        )

    def test_the_first_thai_spelling_follows_the_team_lists_order_not_the_sorted_aliases(self) -> None:
        first = self.build([AXE], {AXE: ["ผ", "ก"]})
        second = self.build([AXE], {AXE: ["ก", "ผ"]})
        self.assertEqual(display_names(first)[AXE], "ผ")
        self.assertEqual(display_names(second)[AXE], "ก")
        # Reordering the list changes the spoken name and nothing used for matching.
        self.assertEqual(aliases_by_hero(first), aliases_by_hero(second))

    def test_a_hero_without_a_thai_spelling_is_named_by_its_spoken_english_name_with_spaces(self) -> None:
        nevermore = "npc_dota_hero_nevermore"
        death_prophet = "npc_dota_hero_death_prophet"
        document = self.build(
            [nevermore, death_prophet, AXE],
            {nevermore: ["sf"], AXE: ["ax"]},
        )
        names = display_names(document)
        self.assertEqual(names[nevermore], "Shadow Fiend")
        self.assertEqual(names[death_prophet], "Death Prophet")
        self.assertEqual(names[AXE], "Axe")
        for hero_id in (nevermore, death_prophet):
            self.assertIn(" ", names[hero_id])

    def test_a_non_playable_id_is_named_by_its_id_without_the_prefix_and_with_spaces(self) -> None:
        team = {BASE: ["ชื่อ"], TARGET_DUMMY: ["dummy"]}
        document = self.build([BASE, TARGET_DUMMY, AXE], team)
        names = display_names(document)
        self.assertEqual((names[BASE], names[TARGET_DUMMY]), ("base", "target dummy"))
        self.assertEqual(aliases_by_hero(document)[BASE], [])

    def test_the_spoken_name_never_changes_the_matching_aliases(self) -> None:
        with_names = fixture_document()
        stripped = {
            **with_names,
            "entries": [
                {key: value for key, value in row.items() if key != "display_name"}
                for row in with_names["entries"]
            ],
        }
        self.assertEqual(aliases_by_hero(with_names), aliases_by_hero(stripped))
        for row in with_names["entries"]:
            self.assertEqual(list(row), ["hero_id", "display_name", "aliases"])
            self.assertEqual(row["display_name"], row["display_name"].strip())
            self.assertTrue(row["display_name"])

    def test_surrounding_and_repeated_white_space_in_a_team_spelling_is_tidied(self) -> None:
        document = self.build([AXE], {AXE: ["  แอก ซ์\t"]})
        self.assertEqual(display_names(document)[AXE], "แอก ซ์")


class BuildDocumentTests(unittest.TestCase):
    def test_document_has_schema_provenance_and_one_sorted_entry_per_input_hero(self) -> None:
        document = fixture_document()
        entries = document.get("entries", [])
        self.assertEqual(
            (
                document.get("schema"),
                document.get("build"),
                document.get("generated_from"),
                [row.get("hero_id") for row in entries],
            ),
            (
                "kohbor.voice-hero-aliases/2",
                742,
                GENERATED_FROM,
                sorted(HERO_IDS),
            ),
        )

    def test_non_playable_ids_keep_entries_but_always_have_empty_aliases(self) -> None:
        team = dict(TEAM)
        for hero_id in NON_PLAYABLE:
            team[hero_id] = ["ชื่อภาษาไทย", "dummy"]

        document = generator.build_document(
            build=742,
            hero_ids=[*HERO_IDS, *NON_PLAYABLE],
            exceptions=EXCEPTIONS,
            hand={**HAND, "extra alias": NON_PLAYABLE},
            team=team,
            generated_from=GENERATED_FROM,
        )
        aliases = aliases_by_hero(document)

        self.assertEqual(
            {hero_id: aliases.get(hero_id) for hero_id in NON_PLAYABLE},
            {BASE: [], TARGET_DUMMY: []},
        )
        self.assertEqual(
            {hero_id: aliases[hero_id] for hero_id in HERO_IDS},
            aliases_by_hero(fixture_document()),
        )

    def test_aliases_are_normalized_ordered_deduplicated_and_source_ranked(self) -> None:
        document = fixture_document()
        aliases = aliases_by_hero(document)
        actual = {
            hero_id: [(row.get("text"), row.get("source")) for row in aliases.get(hero_id, [])]
            for hero_id in sorted(HERO_IDS)
        }
        expected = {
            EARTH_SPIRIT: [
                ("earthspirit", "spoken_en"),
                ("es", "hand"),
                ("จิต", "team"),
                ("ชนซ้ำ", "team"),
            ],
            # "ES" in the team list normalizes to "es", which the hand list already supplies.
            EARTHSHAKER: [
                ("earthshaker", "spoken_en"),
                ("es", "hand"),
                ("shaker", "team"),
                ("ชนซ้ำ", "team"),
                ("ผู้ตี", "team"),
            ],
            AXE: [("axe", "spoken_en"), ("ผู้ขวาน", "team")],
            ZUUS: [("zeus", "spoken_en")],
        }
        self.assertEqual(actual, expected)

        for hero_aliases in aliases.values():
            order = [
                (EXPECTED_SOURCE_ORDER.get(row.get("source"), -1), row.get("text", ""))
                for row in hero_aliases
            ]
            self.assertEqual(order, sorted(order))
            self.assertTrue(
                all(row.get("text") == generator.normalize(row.get("text", "")) for row in hero_aliases)
            )

    def test_every_alias_is_unreviewed_and_has_an_allowed_source(self) -> None:
        document = fixture_document()
        all_aliases = [row for rows in aliases_by_hero(document).values() for row in rows]
        self.assertEqual(len(all_aliases), 12)
        self.assertTrue(all(row["reviewed"] is False for row in all_aliases))
        self.assertTrue(all(row["source"] in ("spoken_en", "hand", "team") for row in all_aliases))
        self.assertFalse(any(row["source"].startswith("game_loc") for row in all_aliases))

    def test_empty_normalized_aliases_are_dropped(self) -> None:
        document = fixture_document()
        all_text = [
            row.get("text", "")
            for entry in document.get("entries", [])
            for row in entry.get("aliases", [])
        ]
        self.assertEqual(("" not in all_text, "!!!" not in all_text, len(all_text)), (True, True, 12))

    def test_colliding_aliases_are_kept_for_all_heroes(self) -> None:
        document = fixture_document()
        aliases = aliases_by_hero(document)
        collision_map = generator.find_collisions(document)
        expected_ids = sorted([EARTHSHAKER, EARTH_SPIRIT])
        self.assertEqual(collision_map, {"es": expected_ids, "ชนซ้ำ": expected_ids})
        for hero_id in expected_ids:
            texts = [row["text"] for row in aliases[hero_id]]
            self.assertIn("es", texts)
            self.assertIn("ชนซ้ำ", texts)

    def test_a_team_alias_may_name_a_hero_only_through_its_own_entry(self) -> None:
        document = generator.build_document(
            build=742,
            hero_ids=[AXE, ZUUS],
            exceptions=EXCEPTIONS,
            hand={},
            team={AXE: ["bigaxe"], "npc_dota_hero_not_listed": ["ghost"]},
            generated_from=GENERATED_FROM,
        )
        aliases = aliases_by_hero(document)
        self.assertEqual([row["text"] for row in aliases[AXE]], ["axe", "bigaxe"])
        self.assertNotIn("ghost", [row["text"] for rows in aliases.values() for row in rows])


class RenderingTests(unittest.TestCase):
    def test_render_json_is_deterministic_valid_utf8_json_and_exactly_formatted(self) -> None:
        document = fixture_document()
        first = generator.render_json(document)
        second = generator.render_json(fixture_document())
        try:
            parsed = json.loads(first)
        except (json.JSONDecodeError, TypeError):
            parsed = None

        alias_key_orders = [
            list(alias.keys())
            for entry in (parsed or {}).get("entries", [])
            for alias in entry.get("aliases", [])
        ]
        self.assertEqual(
            (
                first == second,
                parsed == document,
                first == json.dumps(document, ensure_ascii=False, indent=2) + "\n",
                first.endswith("\n") and not first.endswith("\n\n"),
                "\r" not in first,
                "\\u0e" not in first.lower(),
                alias_key_orders,
            ),
            (True, True, True, True, True, True, [["text", "source", "reviewed"]] * 12),
        )

    def test_review_sheet_has_rows_sections_collisions_and_no_absolute_paths(self) -> None:
        document = fixture_document()
        display = {
            EARTHSHAKER: "Earthshaker",
            EARTH_SPIRIT: "Earth Spirit",
            AXE: "Axe",
            ZUUS: "Zeus",
        }
        sheet = generator.render_review_sheet(document, display)
        rows = [line for line in sheet.splitlines() if line.startswith("| npc_dota_hero_")]
        required_text = [
            "| hero_id | English | Thai (team) | other aliases | collisions |",
            "no team-written Thai alias yet",
            "reviewed: false for every row",
            "ชนซ้ำ",
            "es",
            "Earthshaker",
            "Earth Spirit",
            "Axe",
            "Zeus",
        ]
        self.assertEqual(len(rows), 4)
        self.assertTrue(all(value in sheet for value in required_text))
        self.assertFalse(any(marker in sheet for marker in ("F:\\", "C:\\", "/Users/", "/home/")))

    def test_review_sheet_has_pair_warning_and_non_playable_sections(self) -> None:
        display = {hero_id: hero_id for hero_id in HERO_IDS}
        clean_sheet = generator.render_review_sheet(fixture_document(), display)
        expected_headings = (
            "## Near pairs across heroes",
            "## Warnings: team aliases with a leading or trailing Latin run",
            "## Not a playable hero",
        )
        self.assertTrue(all(heading in clean_sheet for heading in expected_headings))

        near_section = clean_sheet.split(expected_headings[0], 1)[1].split("\n## ", 1)[0]
        warning_section = clean_sheet.split(expected_headings[1], 1)[1].split("\n## ", 1)[0]
        self.assertIn(
            "Includes normalized edit distance 1 or equality after Thai ร/ล mapping; minimum normalized length: 4.",
            near_section,
        )
        self.assertIn("Count: 0", near_section)
        self.assertIn("| hero A | spelling A | hero B | spelling B |", near_section)
        self.assertIn("Count: 0", warning_section)

        warning_document = alias_document(
            [("npc_dota_hero_offender", [("rสตอร์ม", "team")])]
        )
        warning_sheet = generator.render_review_sheet(
            warning_document,
            {"npc_dota_hero_offender": "Offender"},
        )
        warning_section = warning_sheet.split(expected_headings[1], 1)[1].split("\n## ", 1)[0]
        self.assertIn("Count: 1", warning_section)
        self.assertIn("| hero_id | spelling |", warning_section)
        self.assertIn("npc_dota_hero_offender", warning_section)
        self.assertIn("rสตอร์ม", warning_section)

        not_playable_section = clean_sheet.split(expected_headings[2], 1)[1]
        self.assertIn(BASE, not_playable_section)
        self.assertIn(TARGET_DUMMY, not_playable_section)
        self.assertIn("alias list is intentionally empty", not_playable_section)


class ReviewDetectionTests(unittest.TestCase):
    def test_find_latin_run_aliases_returns_only_game_thai_edge_runs(self) -> None:
        document = alias_document(
            [
                ("hero_a", [("rสตอร์ม", "team")]),
                ("hero_b", [("สตอร์ม9", "team")]),
                ("hero_c", [("rStorm", "team")]),
                ("hero_d", [("rสตอร์ม", "spoken_en")]),
            ]
        )

        self.assertEqual(
            generator.find_latin_run_aliases(document),
            [("hero_a", "rสตอร์ม"), ("hero_b", "สตอร์ม9")],
        )

    def test_find_near_pairs_lists_requested_cross_hero_spellings(self) -> None:
        examples = [
            ("hero_a", "เลเซอร์", "hero_b", "เรเซอร์"),
            ("hero_c", "ปั๊ก", "hero_d", "ปั๊ด"),
            ("hero_e", "แอ็กซ์", "hero_f", "แน็กซ์"),
            ("hero_g", "ลลล์ก", "hero_h", "รรร์ก"),
        ]

        for hero_a, alias_a, hero_b, alias_b in examples:
            with self.subTest(alias_a=alias_a, alias_b=alias_b):
                document = alias_document(
                    [
                        (hero_a, [(alias_a, "team")]),
                        (hero_b, [(alias_b, "team")]),
                    ]
                )
                self.assertEqual(
                    generator.find_near_pairs(document),
                    [(hero_a, alias_a, hero_b, alias_b)],
                )

    def test_find_near_pairs_omits_distance_two_same_hero_short_and_identical_aliases(self) -> None:
        documents = [
            alias_document(
                [
                    ("hero_a", [("abcd", "spoken_en")]),
                    ("hero_b", [("abxy", "spoken_en")]),
                ]
            ),
            alias_document([("hero_a", [("เลเซอร์", "team"), ("เรเซอร์", "team")])]),
            alias_document(
                [
                    ("hero_a", [("ab", "spoken_en")]),
                    ("hero_b", [("ac", "spoken_en")]),
                ]
            ),
            alias_document(
                [
                    ("hero_a", [("same", "spoken_en")]),
                    ("hero_b", [("same", "spoken_en")]),
                ]
            ),
        ]

        for document in documents:
            with self.subTest(document=document):
                self.assertEqual(generator.find_near_pairs(document), [])

    def test_find_near_pairs_returns_each_unordered_pair_once_in_sorted_order(self) -> None:
        document = alias_document(
            [
                ("hero_c", [("ปั๊ด", "team")]),
                ("hero_b", [("เรเซอร์", "team")]),
                (
                    "hero_a",
                    [("เลเซอร์", "team"), ("ปั๊ก", "team")],
                ),
            ]
        )

        expected = [
            ("hero_a", "ปั๊ก", "hero_c", "ปั๊ด"),
            ("hero_a", "เลเซอร์", "hero_b", "เรเซอร์"),
        ]
        actual = generator.find_near_pairs(document)
        self.assertEqual(actual, expected)
        self.assertEqual(actual.count(expected[1]), 1)


class InputDataTests(unittest.TestCase):
    def test_hand_list_is_normalized_and_uses_only_cooldown_table_hero_ids(self) -> None:
        hand_path = TOOL_DIR / "hand_aliases.json"
        hand = json.loads(hand_path.read_text(encoding="utf-8"))
        cooldown_path = (
            REPO_ROOT
            / "apps"
            / "desktop"
            / "src"
            / "assets"
            / "game-data"
            / "7.42"
            / "cooldowns-b7024.numbers.json"
        )
        cooldown_table = json.loads(cooldown_path.read_text(encoding="utf-8"))
        available_ids = {row["hero_id"] for row in cooldown_table["heroes"]}
        named_ids = [hero_id for hero_ids in hand.values() for hero_id in hero_ids]
        ambiguous = {key: value for key, value in hand.items() if len(value) > 1}

        self.assertEqual(len(available_ids), 130)
        self.assertTrue(hand)
        self.assertEqual(
            (
                all(key == generator.normalize(key) for key in hand),
                all(isinstance(value, list) and value for value in hand.values()),
                all(hero_id in available_ids for hero_id in named_ids),
                ambiguous.get("es"),
                ambiguous.get("ss"),
            ),
            (
                True,
                True,
                True,
                ["npc_dota_hero_earthshaker", "npc_dota_hero_earth_spirit"],
                ["npc_dota_hero_shadow_shaman", "npc_dota_hero_storm_spirit"],
            ),
        )

    def test_team_list_is_team_written_text_keyed_by_cooldown_table_heroes(self) -> None:
        team = json.loads((TOOL_DIR / "thai_aliases.json").read_text(encoding="utf-8"))
        cooldown_path = (
            REPO_ROOT / "apps" / "desktop" / "src" / "assets" / "game-data" / "7.42"
            / "cooldowns-b7024.numbers.json"
        )
        available_ids = {
            row["hero_id"] for row in json.loads(cooldown_path.read_text(encoding="utf-8"))["heroes"]
        }

        self.assertTrue(set(team) <= available_ids, sorted(set(team) - available_ids))
        self.assertFalse(set(team) & set(NON_PLAYABLE))
        for hero_id, spellings in team.items():
            with self.subTest(hero_id=hero_id):
                self.assertIsInstance(spellings, list)
                self.assertTrue(spellings)
                self.assertTrue(all(isinstance(text, str) and generator.normalize(text) for text in spellings))
        with_thai = [
            hero_id
            for hero_id, spellings in team.items()
            if any(generator._has_thai_char(text) for text in spellings)
        ]
        self.assertGreaterEqual(len(with_thai), 120)

    def test_team_list_rejects_malformed_input(self) -> None:
        for label, value in {
            "not an object": [],
            "list is not a list": {AXE: "axe"},
            "non-string spelling": {AXE: [1]},
            "empty list": {AXE: []},
        }.items():
            with self.subTest(label=label), self.assertRaises(ValueError):
                generator.validate_team_list(value)
        self.assertEqual(generator.validate_team_list({AXE: ["x"]}), {AXE: ["x"]})


class CliTests(unittest.TestCase):
    def run_cli(self, args: list[str]) -> tuple[int, str]:
        stdout = io.StringIO()
        stderr = io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            result = generator.main(args)
        return result, stdout.getvalue() + stderr.getvalue()

    def test_cli_success_and_missing_input_are_bounded_and_do_not_leak_parent_paths(self) -> None:
        token = uuid.uuid4().hex
        candidate_root = TOOL_DIR / f".cli-fixtures-{token}"
        try:
            candidate_root.mkdir()
            root = candidate_root
        except PermissionError:
            root = TOOL_DIR
        created: list[Path] = []
        cooldown = root / f".cli-{token}-cooldowns.json"
        hero_name = root / f".cli-{token}-heroName.ts"
        hand = root / f".cli-{token}-hand.json"
        team = root / f".cli-{token}-team.json"
        missing_team = root / f".cli-{token}-missing-team.json"
        output_json = root / f".cli-{token}-aliases.out.json"
        review_sheet = root / f".cli-{token}-review.out.md"
        second_json = root / f".cli-{token}-aliases.second.json"
        second_sheet = root / f".cli-{token}-review.second.md"
        missing_json = root / f".cli-{token}-aliases.missing.json"
        missing_sheet = root / f".cli-{token}-review.missing.md"
        output_paths = [output_json, review_sheet, second_json, second_sheet, missing_json, missing_sheet]
        for path in output_paths:
            self.assertFalse(path.exists(), f"refusing to replace an existing output path: {path.name}")
        created.extend(output_paths)

        def write_fixture(path: Path, content: str) -> None:
            self.assertFalse(path.exists(), f"refusing to replace an existing fixture path: {path.name}")
            path.write_text(content, encoding="utf-8")
            created.append(path)

        def arguments(team_path: Path, out: Path, sheet: Path) -> list[str]:
            return [
                "--cooldown-table", str(cooldown),
                "--hero-name-ts", str(hero_name),
                "--hand", str(hand),
                "--team", str(team_path),
                "--build", "742",
                "--out-json", str(out),
                "--review-sheet", str(sheet),
            ]

        try:
            write_fixture(
                cooldown,
                json.dumps(
                    {
                        "heroes": [
                            {"hero_id": AXE},
                            {"hero_id": ZUUS},
                            {"hero_id": "npc_dota_hero_phantom_assassin"},
                        ]
                    }
                ),
            )
            write_fixture(hero_name, 'const EXCEPTIONS: Record<string, string> = { zuus: "Zeus" };')
            write_fixture(hand, json.dumps({"pa": ["npc_dota_hero_phantom_assassin"]}))
            write_fixture(team, json.dumps({AXE: ["ขวาน", "chopper"]}, ensure_ascii=False))

            good_result, good_output = self.run_cli(arguments(team, output_json, review_sheet))
            again_result, _ = self.run_cli(arguments(team, second_json, second_sheet))
            missing_result, missing_output = self.run_cli(
                arguments(missing_team, missing_json, missing_sheet)
            )
            combined_output = good_output + missing_output

            self.assertEqual(
                (
                    good_result,
                    again_result,
                    output_json.is_file(),
                    review_sheet.is_file(),
                    missing_result,
                    missing_json.exists(),
                    missing_sheet.exists(),
                    str(root) not in combined_output,
                ),
                (0, 0, True, True, 2, False, False, True),
            )
            self.assertEqual(output_json.read_bytes(), second_json.read_bytes())
            self.assertEqual(review_sheet.read_bytes(), second_sheet.read_bytes())
            document = json.loads(output_json.read_text(encoding="utf-8"))
            self.assertEqual(
                set(document["generated_from"]),
                {"cooldown_table", "hero_name_ts", "hand_list", "team_list"},
            )
            self.assertEqual(
                {row["text"]: row["source"] for row in aliases_by_hero(document)[AXE]},
                {"axe": "spoken_en", "chopper": "team", "ขวาน": "team"},
            )
            self.assertNotIn("localization", output_json.read_text(encoding="utf-8").lower())
        finally:
            for path in created:
                if path.exists():
                    path.unlink()
            if root == candidate_root and root.exists():
                try:
                    root.rmdir()
                except OSError:
                    pass

    def test_a_team_list_naming_a_hero_outside_the_cooldown_table_is_refused(self) -> None:
        token = uuid.uuid4().hex
        paths = {
            name: TOOL_DIR / f".cli-{token}-{name}"
            for name in ("cooldowns.json", "heroName.ts", "hand.json", "team.json", "out.json", "sheet.md")
        }
        try:
            paths["cooldowns.json"].write_text(json.dumps({"heroes": [{"hero_id": AXE}]}), encoding="utf-8")
            paths["heroName.ts"].write_text("const EXCEPTIONS = {};", encoding="utf-8")
            paths["hand.json"].write_text("{}", encoding="utf-8")
            paths["team.json"].write_text(json.dumps({ZUUS: ["ซุส"]}, ensure_ascii=False), encoding="utf-8")
            result, output = self.run_cli(
                [
                    "--cooldown-table", str(paths["cooldowns.json"]),
                    "--hero-name-ts", str(paths["heroName.ts"]),
                    "--hand", str(paths["hand.json"]),
                    "--team", str(paths["team.json"]),
                    "--build", "742",
                    "--out-json", str(paths["out.json"]),
                    "--review-sheet", str(paths["sheet.md"]),
                ]
            )
            self.assertEqual(result, 2)
            self.assertFalse(paths["out.json"].exists() or paths["sheet.md"].exists())
            self.assertNotIn(str(TOOL_DIR), output)
        finally:
            for path in paths.values():
                path.unlink(missing_ok=True)

    def test_the_localization_directory_option_is_gone(self) -> None:
        result, output = self.run_cli(
            ["--loc-dir", "anywhere", "--cooldown-table", "x", "--hero-name-ts", "x",
             "--hand", "x", "--team", "x", "--build", "1", "--out-json", "x", "--review-sheet", "y"]
        )
        self.assertEqual(result, 2)
        self.assertNotIn("anywhere", output.replace("--loc-dir anywhere", ""))


class SourceBoundaryTests(unittest.TestCase):
    def test_generator_source_has_no_forbidden_import_or_media_access_markers(self) -> None:
        source = Path(generator.__file__).read_text(encoding="utf-8")
        forbidden = (
            "urllib",
            "socket",
            "http",
            "requests",
            "subprocess",
            "os.system",
            ".png",
            ".jpg",
            ".vtex",
            "PIL",
            "ctypes",
            "winreg",
            "G:\\\\",
            "F:\\\\Steam",
            "%APPDATA%",
            "AppData",
        )
        self.assertFalse([marker for marker in forbidden if marker.casefold() in source.casefold()])

    def test_generator_no_longer_names_or_reads_the_game_localization(self) -> None:
        source = Path(generator.__file__).read_text(encoding="utf-8").casefold()
        for marker in ("dota_thai", "dota_english", "game_loc", "loc-dir", "loc_dir", "localization"):
            with self.subTest(marker=marker):
                self.assertNotIn(marker, source)


if __name__ == "__main__":
    unittest.main()

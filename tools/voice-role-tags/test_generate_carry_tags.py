"""Synthetic tests for the Valve role-tag generator; no game files are read."""

from __future__ import annotations

import ast
import contextlib
import hashlib
import io
import json
import re
import sys
import unittest
import uuid
from pathlib import Path
from unittest import mock


SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import generate_carry_tags as generator  # noqa: E402


ABADDON = "npc_dota_hero_abaddon"
ANTIMAGE = "npc_dota_hero_antimage"
AXE = "npc_dota_hero_axe"
BANE = "npc_dota_hero_bane"
BEASTMASTER = "npc_dota_hero_beastmaster"
CHEN = "npc_dota_hero_chen"
CLINKZ = "npc_dota_hero_clinkz"
MEDUSA = "npc_dota_hero_medusa"


def role_data() -> dict[str, dict[str, object] | None]:
    return {
        ABADDON: {"roles": ["Carry", "Escape"], "levels": [1, 3]},
        ANTIMAGE: {"roles": ["Carry", "Escape"], "levels": [2, 3]},
        AXE: {"roles": ["Carry", "Escape"], "levels": [3, 1]},
        BANE: {"roles": ["Support", "Carry"], "levels": [3, 1]},
        BEASTMASTER: {"roles": ["Carry2", "Nuker"], "levels": [3, 1]},
        CHEN: {"roles": ["Support", "Nuker"], "levels": [3, 2]},
        CLINKZ: None,
        MEDUSA: {"roles": ["Carry", "Support"], "levels": [3, 1]},
    }


def provenance(hero_ids: list[str]) -> dict[str, object]:
    return {
        "cooldown_table": "apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json",
        "hero_scripts": "owner's extracted dataset, outside the repository",
        "files": [
            {"file": f"{hero_id}.txt", "sha256": hashlib.sha256(hero_id.encode()).hexdigest()}
            for hero_id in sorted(hero_ids)
        ],
        "note": "UNREVIEWED by the owner; Valve-derived tag only; rights review is the owner's",
    }


class WorkspaceFixture:
    """Unique task-local files; avoid OS temp paths that may be outside the sandbox."""

    def __init__(self) -> None:
        self.root = SCRIPT_DIR / f".synthetic-{uuid.uuid4().hex}"
        self.root.mkdir()
        self.directories = [self.root]
        self.files: list[Path] = []

    def __enter__(self) -> WorkspaceFixture:
        return self

    def __exit__(self, *_: object) -> None:
        for path in reversed(self.files):
            if path.exists():
                path.unlink()
        for path in reversed(self.directories):
            if path.exists():
                path.rmdir()

    def mkdir(self, relative: str) -> Path:
        path = self.root / relative
        path.mkdir()
        self.directories.append(path)
        return path

    def reserve(self, relative: str) -> Path:
        path = self.root / relative
        self.files.append(path)
        return path

    def write_text(self, relative: str, value: str) -> Path:
        path = self.reserve(relative)
        path.write_text(value, encoding="utf-8")
        return path

    def write_bytes(self, relative: str, value: bytes) -> Path:
        path = self.reserve(relative)
        path.write_bytes(value)
        return path


class ParseHeroScriptTests(unittest.TestCase):
    def test_parses_role_and_parallel_levels(self) -> None:
        parsed = generator.parse_hero_script(
            '"Role" "Carry,Escape,Nuker"\n"Rolelevels" "3,1,1"\n'
        )
        self.assertEqual(
            parsed,
            {"roles": ["Carry", "Escape", "Nuker"], "levels": [3, 1, 1]},
        )

    def test_uses_first_role_and_rolelevels_lines(self) -> None:
        parsed = generator.parse_hero_script(
            '"Role" "Carry"\n"Role" "Support"\n'
            '"Rolelevels" "3"\n"Rolelevels" "1"\n'
        )
        self.assertEqual(parsed, {"roles": ["Carry"], "levels": [3]})

    def test_tolerates_tabs_crlf_bom_and_comments(self) -> None:
        parsed = generator.parse_hero_script(
            '\ufeff"Hero" { // header comment\r\n'
            '\t"Role"\t"Carry, Support" // role comment\r\n'
            '\t"Rolelevels"\t"3, 1"\r\n}\r\n'
        )
        self.assertEqual(parsed, {"roles": ["Carry", "Support"], "levels": [3, 1]})

    def test_no_role_field_returns_none(self) -> None:
        self.assertIsNone(generator.parse_hero_script('"name" "npc_dota_hero_base"\n'))

    def test_parallel_list_length_mismatch_raises(self) -> None:
        with self.assertRaises(ValueError):
            generator.parse_hero_script('"Role" "Carry,Escape"\n"Rolelevels" "3"\n')

    def test_non_integer_level_raises(self) -> None:
        with self.assertRaises(ValueError):
            generator.parse_hero_script('"Role" "Carry"\n"Rolelevels" "high"\n')


class BuildDocumentTests(unittest.TestCase):
    def test_min_level_controls_carry_tag_and_rule(self) -> None:
        scripts = role_data()
        hero_ids = list(scripts)
        for min_level, expected in (
            (3, {AXE, MEDUSA}),
            (2, {ANTIMAGE, AXE, MEDUSA}),
            (1, {ABADDON, ANTIMAGE, AXE, BANE, MEDUSA}),
        ):
            with self.subTest(min_level=min_level):
                document = generator.build_document(
                    build=7024,
                    hero_ids=hero_ids,
                    scripts=scripts,
                    min_level=min_level,
                    generated_from=provenance(hero_ids),
                )
                entries = document.get("entries", [])
                self.assertEqual(
                    {entry["hero_id"] for entry in entries if entry["carry"]}, expected
                )
                self.assertEqual(
                    document.get("rule"),
                    "carry = the hero's Role list contains Carry at Rolelevels "
                    f">= {min_level} (Valve's own levels, not tuned)",
                )

    def test_carry_match_is_case_sensitive_and_not_a_substring(self) -> None:
        scripts = {BEASTMASTER: {"roles": ["Carry2"], "levels": [3]}}
        document = generator.build_document(
            build=7024,
            hero_ids=[BEASTMASTER],
            scripts=scripts,
            min_level=3,
            generated_from=provenance([BEASTMASTER]),
        )
        self.assertEqual(document.get("entries"), [
            {"hero_id": BEASTMASTER, "carry": False, "source": "valve_role", "reviewed": False}
        ])

    def test_carry_role_name_is_case_sensitive(self) -> None:
        document = generator.build_document(
            build=7024,
            hero_ids=[BEASTMASTER],
            scripts={BEASTMASTER: {"roles": ["carry"], "levels": [3]}},
            min_level=3,
            generated_from=provenance([BEASTMASTER]),
        )
        self.assertEqual(document.get("entries"), [
            {"hero_id": BEASTMASTER, "carry": False, "source": "valve_role", "reviewed": False}
        ])

    def test_base_without_role_has_no_role_source(self) -> None:
        document = generator.build_document(
            build=7024,
            hero_ids=[CLINKZ],
            scripts={CLINKZ: None},
            min_level=3,
            generated_from=provenance([CLINKZ]),
        )
        self.assertEqual(document.get("entries"), [
            {"hero_id": CLINKZ, "carry": False, "source": "no_role_field", "reviewed": False}
        ])

    def test_missing_script_for_cooldown_hero_is_an_error(self) -> None:
        with self.assertRaises(ValueError):
            generator.build_document(
                build=7024,
                hero_ids=[ABADDON],
                scripts={},
                min_level=3,
                generated_from=provenance([ABADDON]),
            )

    def test_document_shape_sorting_hashes_and_no_role_levels_are_stored(self) -> None:
        scripts = role_data()
        hero_ids = list(reversed(list(scripts)))
        document = generator.build_document(
            build=7024,
            hero_ids=hero_ids,
            scripts=scripts,
            min_level=3,
            generated_from=provenance(hero_ids),
        )

        self.assertEqual(document.get("schema"), "kohbor.voice-carry-tags/1")
        self.assertEqual(document.get("build"), 7024)
        self.assertEqual(
            set(document), {"schema", "build", "min_level", "rule_counts", "rule", "generated_from", "entries"}
        )
        self.assertEqual(
            [entry["hero_id"] for entry in document.get("entries", [])], sorted(hero_ids)
        )
        for entry in document.get("entries", []):
            self.assertEqual(set(entry), {"hero_id", "carry", "source", "reviewed"})
        self.assertEqual(
            [item["file"] for item in document.get("generated_from", {}).get("files", [])],
            [f"{hero_id}.txt" for hero_id in sorted(hero_ids)],
        )
        for item in document.get("generated_from", {}).get("files", []):
            self.assertRegex(item["sha256"], re.compile(r"^[0-9a-f]{64}$"))

        numbers: list[int | float] = []

        def collect_numbers(value: object) -> None:
            if isinstance(value, bool):
                return
            if isinstance(value, (int, float)):
                numbers.append(value)
            elif isinstance(value, dict):
                for child in value.values():
                    collect_numbers(child)
            elif isinstance(value, list):
                for child in value:
                    collect_numbers(child)

        collect_numbers(document)
        self.assertEqual(numbers, [7024, 3, 2, 3, 5], "build, chosen level and level counts are stored")
        self.assertNotIn(str(Path.cwd()), json.dumps(document, ensure_ascii=False))


class RenderingTests(unittest.TestCase):
    def test_json_is_pretty_deterministic_utf8_and_has_one_key_per_line(self) -> None:
        document = {
            "schema": "kohbor.voice-carry-tags/1",
            "build": 7024,
            "min_level": 3,
            "rule_counts": {"level_3": 2, "level_ge_2": 3, "any_level": 5},
            "rule": "carry = the hero's Role list contains Carry at Rolelevels >= 3 (Valve's own levels, not tuned)",
            "generated_from": provenance([ABADDON]),
            "entries": [],
        }
        expected = json.dumps(document, ensure_ascii=False, indent=2) + "\n"
        rendered = generator.render_json(document)

        self.assertEqual(rendered, expected)
        self.assertTrue(rendered.endswith("\n"))
        self.assertNotIn("\\u0e", rendered.lower())
        self.assertEqual(generator.render_json(document), rendered)
        self.assertEqual(json.loads(rendered), document)
        self.assertIn('"schema":', rendered)
        self.assertIn('"entries": []', rendered)

    def test_review_sheet_sections_counts_and_borderline_lists(self) -> None:
        scripts = role_data()
        hero_ids = list(scripts)
        document = {
            "schema": "kohbor.voice-carry-tags/1",
            "build": 7024,
            "rule": "carry = the hero's Role list contains Carry at Rolelevels >= 3 (Valve's own levels, not tuned)",
            "entries": [
                {
                    "hero_id": hero_id,
                    "carry": bool(
                        scripts[hero_id]
                        and "Carry" in scripts[hero_id]["roles"]
                        and scripts[hero_id]["levels"][scripts[hero_id]["roles"].index("Carry")] >= 3
                    ),
                    "source": "no_role_field" if scripts[hero_id] is None else "valve_role",
                    "reviewed": False,
                }
                for hero_id in sorted(hero_ids)
            ],
        }
        details = {
            hero_id: None
            if values is None
            else {"roles": values["roles"], "levels": values["levels"]}
            for hero_id, values in scripts.items()
        }
        sheet = generator.render_review_sheet(document, details)

        for heading in (
            "# Carry tag review (build 7024)",
            "## Rule",
            "## Carry (2)",
            "## Not carry (6)",
            "## Borderline: Carry at a lower level than the rule",
            "## Borderline: tagged carry that also has Support in Valve roles",
            "## Position evidence in the repository",
            "## No Role data",
        ):
            with self.subTest(heading=heading):
                self.assertIn(heading, sheet)
        for count in ("Count: 2", "Count: 6", "Count: 3", "Count: 1"):
            with self.subTest(count=count):
                self.assertIn(count, sheet)
        self.assertIn(f"{AXE}", sheet)
        self.assertIn(f"{BANE}", sheet)
        self.assertIn(f"{MEDUSA}", sheet)
        self.assertIn(f"{ABADDON}", sheet)
        self.assertIn(f"{ANTIMAGE}", sheet)
        self.assertIn("Carry", sheet)
        self.assertIn("Support", sheet)
        self.assertIn("Alchemist", sheet)
        self.assertIn("Wraith King", sheet)
        self.assertIn("seven others", sheet)
        self.assertIn("the generator does not invent position data", sheet)
        for option in (
            "A (level 3 only)",
            "B (level >= 2)",
            "C (any level)",
            "Rule choice A/B/C is the owner's to confirm or change.",
        ):
            self.assertIn(option, sheet)
        self.assertIn("A", sheet)
        self.assertIn("B", sheet)
        self.assertIn("C", sheet)
        self.assertIn(f"{ANTIMAGE} (level 2)", sheet)


class CliHelpers:
    def write_inputs(self, workspace: WorkspaceFixture, hero_ids: list[str]) -> tuple[Path, Path]:
        heroes_dir = workspace.mkdir("heroes")
        table = workspace.write_text(
            "cooldowns.json",
            json.dumps({"build": 7024, "heroes": [{"hero_id": hero_id} for hero_id in hero_ids]}),
        )
        for hero_id in hero_ids:
            workspace.write_bytes(
                f"heroes/{hero_id}.txt",
                f'"Role" "Carry,Support"\n"Rolelevels" "3,1"\n'.encode("utf-8"),
            )
        return table, heroes_dir

    def arguments(self, table: Path, heroes_dir: Path, out: Path, sheet: Path, min_level: str | None = None) -> list[str]:
        args = [
            "--cooldown-table", str(table),
            "--heroes-dir", str(heroes_dir),
            "--build", "7024",
            "--out-json", str(out),
            "--review-sheet", str(sheet),
        ]
        if min_level is not None:
            args.extend(["--min-level", min_level])
        return args


class CliTests(CliHelpers, unittest.TestCase):
    def test_min_level_cli_accepts_two_and_rejects_out_of_range_or_non_integer(self) -> None:
        with WorkspaceFixture() as workspace:
            table, heroes = self.write_inputs(workspace, [ABADDON])
            for value in ("2",):
                with self.subTest(value=value):
                    out, sheet = workspace.reserve(f"tags-{value}.json"), workspace.reserve(f"review-{value}.md")
                    self.assertEqual(generator.main(self.arguments(table, heroes, out, sheet, value)), 0)
            for value in ("0", "4", "two"):
                with self.subTest(value=value):
                    output = io.StringIO()
                    with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                        code = generator.main(self.arguments(table, heroes, workspace.root / f"bad-{value}.json", workspace.root / f"bad-{value}.md", value))
                    self.assertEqual(code, 2)
                    self.assertIn("level", output.getvalue().lower())
                    self.assertNotIn(str(workspace.root), output.getvalue())

    def test_lower_min_levels_change_only_carry_outputs_and_rule_fields(self) -> None:
        scripts = role_data()
        hero_ids = list(scripts)
        docs = [generator.build_document(build=7024, hero_ids=hero_ids, scripts=scripts,
                min_level=level, generated_from=provenance(hero_ids)) for level in (3, 2, 1)]
        carry_sets = [{entry["hero_id"] for entry in doc.get("entries", []) if entry.get("carry")} for doc in docs]
        self.assertEqual(carry_sets, [{AXE, MEDUSA}, {ANTIMAGE, AXE, MEDUSA}, {ABADDON, ANTIMAGE, AXE, BANE, MEDUSA}])
        self.assertEqual([sum(entry["carry"] for entry in doc.get("entries", [])) for doc in docs], [2, 3, 5])
        self.assertEqual(docs[0].get("rule_counts"), docs[1].get("rule_counts"))
        self.assertEqual(docs[1].get("rule_counts"), docs[2].get("rule_counts"))
        self.assertEqual(docs[0].get("rule_counts"), {
            "level_3": 2,
            "level_ge_2": 3,
            "any_level": 5,
        })

        def comparable(doc: dict) -> dict:
            return {**doc, "min_level": 3, "rule": docs[0].get("rule"),
                    "entries": [{**entry, "carry": False} for entry in doc.get("entries", [])]}

        self.assertEqual(comparable(docs[0]), comparable(docs[1]), "diff may contain only min_level, rule, and entry carry booleans")
        self.assertEqual(comparable(docs[1]), comparable(docs[2]), "diff may contain only min_level, rule, and entry carry booleans")

    def test_cli_success_is_deterministic_across_directories_and_ignores_extras(self) -> None:
        hero_ids = [ABADDON, AXE]
        with WorkspaceFixture() as first, WorkspaceFixture() as second:
            first_table, first_heroes = self.write_inputs(first, hero_ids)
            second_table, second_heroes = self.write_inputs(second, hero_ids)
            first.write_text("heroes/extra-must-not-be-read.txt", "not a hero")
            first_json, first_sheet = first.reserve("tags.json"), first.reserve("review.md")
            second_json, second_sheet = second.reserve("tags.json"), second.reserve("review.md")

            self.assertEqual(
                generator.main(self.arguments(first_table, first_heroes, first_json, first_sheet)), 0
            )
            self.assertEqual(
                generator.main(self.arguments(second_table, second_heroes, second_json, second_sheet)), 0
            )
            self.assertEqual(first_json.read_bytes(), second_json.read_bytes())
            self.assertEqual(first_sheet.read_bytes(), second_sheet.read_bytes())
            self.assertNotIn(str(first.root), first_json.read_text(encoding="utf-8"))

    def test_cli_refuses_to_overwrite_existing_outputs(self) -> None:
        with WorkspaceFixture() as workspace:
            table, heroes = self.write_inputs(workspace, [ABADDON])
            out = workspace.write_text("tags.json", "keep this")
            sheet = workspace.reserve("review.md")

            self.assertEqual(generator.main(self.arguments(table, heroes, out, sheet)), 2)
            self.assertEqual(out.read_text(encoding="utf-8"), "keep this")
            self.assertFalse(sheet.exists())

    def test_missing_hero_file_returns_two_without_directory_leak(self) -> None:
        with WorkspaceFixture() as workspace:
            root = workspace.root
            table = workspace.write_text(
                "cooldowns.json", json.dumps({"build": 7024, "heroes": [{"hero_id": ABADDON}]})
            )
            heroes = workspace.mkdir("heroes")
            out, sheet = workspace.reserve("tags.json"), workspace.reserve("review.md")
            output = io.StringIO()
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                code = generator.main(self.arguments(table, heroes, out, sheet))
            self.assertEqual(code, 2)
            self.assertNotIn(str(root), output.getvalue())

    def test_cli_opens_only_fixed_hero_id_filenames(self) -> None:
        hero_ids = [ABADDON, AXE]
        with WorkspaceFixture() as workspace:
            table, heroes = self.write_inputs(workspace, hero_ids)
            workspace.write_text("heroes/unlisted.txt", "must not be opened")
            out, sheet = workspace.reserve("tags.json"), workspace.reserve("review.md")
            opened: list[Path] = []
            original_open = Path.open

            def tracked_open(path: Path, *args: object, **kwargs: object):
                opened.append(path)
                return original_open(path, *args, **kwargs)

            with mock.patch.object(Path, "open", tracked_open):
                code = generator.main(self.arguments(table, heroes, out, sheet))

            self.assertEqual(code, 0)
            hero_files = {path.name for path in opened if path.parent == heroes}
            self.assertEqual(hero_files, {f"{hero_id}.txt" for hero_id in hero_ids})
            self.assertNotIn("unlisted.txt", hero_files)


def owner_review(carry_ids: list[str], *, build: int = 7024) -> dict[str, object]:
    return {
        "schema": "kohbor.voice-carry-owner-review/1",
        "build": build,
        "reviewed_on": "2026-12-15",
        "reviewer": "owner",
        "rule": "A",
        "min_level": 3,
        "carry_hero_ids": sorted(carry_ids),
    }


def build_reviewed(min_level: int, review: dict | None, hero_ids: list[str] | None = None):
    scripts = role_data()
    ids = hero_ids if hero_ids is not None else list(scripts)
    return generator.build_document_with_warnings(
        build=7024,
        hero_ids=ids,
        scripts={hero_id: scripts[hero_id] for hero_id in ids},
        min_level=min_level,
        generated_from=provenance(ids),
        owner_review=review,
    )


class OwnerReviewTests(unittest.TestCase):
    def reviewed_ids(self, document: dict) -> set[str]:
        return {entry["hero_id"] for entry in document["entries"] if entry["reviewed"]}

    def test_matching_review_marks_every_entry_reviewed_without_warnings(self) -> None:
        document, warnings = build_reviewed(3, owner_review([AXE, MEDUSA]))
        self.assertEqual(warnings, [])
        self.assertTrue(all(entry["reviewed"] is True for entry in document["entries"]))
        self.assertEqual(
            {entry["hero_id"] for entry in document["entries"] if entry["carry"]}, {AXE, MEDUSA}
        )
        note = document["generated_from"]["note"]
        self.assertNotIn("UNREVIEWED", note)
        self.assertIn("2026-12-15", note)
        self.assertIn("rights review", note)
        self.assertIn("owner", note)
        self.assertIn("open", note)

    def test_no_review_input_keeps_everything_unreviewed(self) -> None:
        document, warnings = build_reviewed(3, None)
        self.assertEqual(warnings, [])
        self.assertEqual(self.reviewed_ids(document), set())
        self.assertIn("UNREVIEWED", document["generated_from"]["note"])

    def test_build_document_accepts_the_review_and_returns_the_same_document(self) -> None:
        scripts = role_data()
        ids = list(scripts)
        plain = generator.build_document(
            build=7024, hero_ids=ids, scripts=scripts, min_level=3,
            generated_from=provenance(ids), owner_review=owner_review([AXE, MEDUSA]),
        )
        document, _ = build_reviewed(3, owner_review([AXE, MEDUSA]))
        self.assertEqual(plain, document)

    def test_a_hero_added_to_the_carry_set_stays_unreviewed_and_warns(self) -> None:
        # min_level 2 adds ANTIMAGE to the carry set the owner reviewed.
        document, warnings = build_reviewed(2, owner_review([AXE, MEDUSA]))
        entries = {entry["hero_id"]: entry for entry in document["entries"]}
        self.assertTrue(entries[ANTIMAGE]["carry"])
        self.assertFalse(entries[ANTIMAGE]["reviewed"])
        self.assertTrue(entries[AXE]["reviewed"] and entries[MEDUSA]["reviewed"])
        self.assertFalse(
            any(entry["reviewed"] for entry in document["entries"] if not entry["carry"]),
            "carry:false entries are reviewed only when the carry set matches exactly",
        )
        self.assertEqual(len(warnings), 1)
        self.assertIn("warning", warnings[0].lower())
        self.assertIn(ANTIMAGE, warnings[0])
        self.assertIn("does not match", document["generated_from"]["note"])

    def test_a_hero_dropped_from_the_carry_set_stays_unreviewed_and_warns(self) -> None:
        # The owner also listed BANE, which this generation does not tag carry.
        document, warnings = build_reviewed(3, owner_review([AXE, BANE, MEDUSA]))
        entries = {entry["hero_id"]: entry for entry in document["entries"]}
        self.assertFalse(entries[BANE]["carry"])
        self.assertFalse(entries[BANE]["reviewed"])
        self.assertTrue(entries[AXE]["reviewed"] and entries[MEDUSA]["reviewed"])
        self.assertFalse(
            any(entry["reviewed"] for entry in document["entries"] if not entry["carry"])
        )
        self.assertEqual(len(warnings), 1)
        self.assertIn(BANE, warnings[0])

    def test_a_changed_carry_set_drops_the_flags_it_cannot_vouch_for(self) -> None:
        document, warnings = build_reviewed(1, owner_review([AXE, MEDUSA]))
        self.assertEqual(self.reviewed_ids(document), {AXE, MEDUSA})
        carry = {entry["hero_id"] for entry in document["entries"] if entry["carry"]}
        self.assertEqual(carry, {ABADDON, ANTIMAGE, AXE, BANE, MEDUSA})
        self.assertTrue(warnings)
        for hero_id in (ABADDON, ANTIMAGE, BANE):
            self.assertIn(hero_id, warnings[0])

    def test_review_for_a_different_build_applies_to_nothing(self) -> None:
        document, warnings = build_reviewed(3, owner_review([AXE, MEDUSA], build=7025))
        self.assertEqual(self.reviewed_ids(document), set())
        self.assertEqual(len(warnings), 1)
        self.assertIn("build", warnings[0])

    def test_review_input_is_validated(self) -> None:
        good = owner_review([AXE, MEDUSA])
        self.assertEqual(generator.parse_owner_review(good)["carry_hero_ids"], [AXE, MEDUSA])
        bad_cases = {
            "wrong schema": {**good, "schema": "kohbor.voice-carry-owner-review/2"},
            "bad date": {**good, "reviewed_on": "15/12/2026"},
            "bad build": {**good, "build": "7024"},
            "unknown rule": {**good, "rule": "Z"},
            "rule and level disagree": {**good, "min_level": 2},
            "unsorted ids": {**good, "carry_hero_ids": [MEDUSA, AXE]},
            "duplicate ids": {**good, "carry_hero_ids": [AXE, AXE]},
            "invalid id": {**good, "carry_hero_ids": ["../axe"]},
            "empty list": {**good, "carry_hero_ids": []},
            "extra key": {**good, "notes": "free text"},
            "not an object": [AXE],
        }
        for label, value in bad_cases.items():
            with self.subTest(label=label), self.assertRaises(ValueError):
                generator.parse_owner_review(value)

    def test_the_checked_in_review_matches_the_bundled_table(self) -> None:
        review = generator.parse_owner_review(
            json.loads((SCRIPT_DIR / "owner-review.b7024.json").read_text(encoding="utf-8"))
        )
        self.assertEqual(review["build"], 7024)
        self.assertEqual(review["reviewed_on"], "2026-12-15")
        self.assertEqual(review["rule"], "A")
        self.assertEqual(len(review["carry_hero_ids"]), 15)

        data_path = SCRIPT_DIR.parents[1] / "crates" / "kohbor-voice" / "data" / "hero-carry-tags.b7024.json"
        data = json.loads(data_path.read_text(encoding="utf-8"))
        self.assertEqual(
            [entry["hero_id"] for entry in data["entries"] if entry["carry"]],
            review["carry_hero_ids"],
        )
        self.assertTrue(all(entry["reviewed"] is True for entry in data["entries"]))
        note = data["generated_from"]["note"]
        self.assertNotIn("UNREVIEWED", note)
        self.assertIn("rights review", note)
        self.assertIn("owner", note)


class OwnerReviewCliTests(CliHelpers, unittest.TestCase):
    def test_cli_with_review_is_reviewed_deterministic_and_prints_no_warning(self) -> None:
        hero_ids = [ABADDON, AXE]
        with WorkspaceFixture() as first, WorkspaceFixture() as second:
            outputs = []
            for workspace in (first, second):
                table, heroes = self.write_inputs(workspace, hero_ids)
                review = workspace.write_text(
                    "review.json", json.dumps(owner_review(hero_ids))
                )
                out, sheet = workspace.reserve("tags.json"), workspace.reserve("review.md")
                captured = io.StringIO()
                with contextlib.redirect_stdout(captured), contextlib.redirect_stderr(captured):
                    code = generator.main(
                        self.arguments(table, heroes, out, sheet) + ["--owner-review", str(review)]
                    )
                self.assertEqual(code, 0)
                self.assertEqual(captured.getvalue(), "")
                outputs.append(out.read_bytes())
            self.assertEqual(outputs[0], outputs[1])
            document = json.loads(outputs[0].decode("utf-8"))
            self.assertTrue(all(entry["reviewed"] for entry in document["entries"]))
            self.assertNotIn(str(first.root), outputs[0].decode("utf-8"))

    def test_cli_with_a_mismatching_review_warns_on_stderr_and_still_succeeds(self) -> None:
        hero_ids = [ABADDON, AXE]
        with WorkspaceFixture() as workspace:
            table, heroes = self.write_inputs(workspace, hero_ids)
            review = workspace.write_text("review.json", json.dumps(owner_review([ABADDON])))
            out, sheet = workspace.reserve("tags.json"), workspace.reserve("review.md")
            captured = io.StringIO()
            with contextlib.redirect_stderr(captured):
                code = generator.main(
                    self.arguments(table, heroes, out, sheet) + ["--owner-review", str(review)]
                )
            self.assertEqual(code, 0)
            self.assertIn("warning", captured.getvalue().lower())
            self.assertIn(AXE, captured.getvalue())
            self.assertNotIn(str(workspace.root), captured.getvalue())
            entries = {
                entry["hero_id"]: entry
                for entry in json.loads(out.read_text(encoding="utf-8"))["entries"]
            }
            self.assertFalse(entries[AXE]["reviewed"])

    def test_cli_with_an_unreadable_review_fails_without_leaking_the_path(self) -> None:
        with WorkspaceFixture() as workspace:
            table, heroes = self.write_inputs(workspace, [ABADDON])
            out, sheet = workspace.reserve("tags.json"), workspace.reserve("review.md")
            captured = io.StringIO()
            with contextlib.redirect_stdout(captured), contextlib.redirect_stderr(captured):
                code = generator.main(
                    self.arguments(table, heroes, out, sheet)
                    + ["--owner-review", str(workspace.root / "missing.json")]
                )
            self.assertEqual(code, 2)
            self.assertNotIn(str(workspace.root), captured.getvalue())
            self.assertFalse(out.exists())


class SourceBoundaryTests(unittest.TestCase):
    def test_generator_has_no_network_subprocess_or_image_dependencies(self) -> None:
        source = (SCRIPT_DIR / "generate_carry_tags.py").read_text(encoding="utf-8")
        tree = ast.parse(source)
        forbidden = {"urllib", "requests", "http", "socket", "subprocess", "PIL", "cv2", "imageio"}
        imports: set[str] = set()
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                imports.update(alias.name.split(".", 1)[0] for alias in node.names)
            elif isinstance(node, ast.ImportFrom) and node.module:
                imports.add(node.module.split(".", 1)[0])
        self.assertTrue(forbidden.isdisjoint(imports), sorted(forbidden & imports))
        self.assertIsNone(re.search(r"\b(?:Image\.open|imread|requests\.)", source))


if __name__ == "__main__":
    unittest.main()

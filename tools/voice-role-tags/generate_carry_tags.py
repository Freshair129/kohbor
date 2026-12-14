"""Build a deterministic, per-build table of reviewed carry role tags."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path, PureWindowsPath


SCHEMA = "kohbor.voice-carry-tags/1"
RULE_TEMPLATE = (
    "carry = the hero's Role list contains Carry at Rolelevels >= {min_level} "
    "(Valve's own levels, not tuned)"
)
COOLDOWN_TABLE_NAME = "cooldowns-b7024.numbers.json"
HERO_SCRIPT_NOTE = "owner's extracted dataset, outside the repository"
REVIEW_NOTE = "UNREVIEWED by the owner; Valve-derived tag only; rights review is the owner's"
POSITION_EVIDENCE = (
    "The only committed position evidence is "
    "`apps/desktop/src-tauri/src/hero_stats/position-overrides.json`, which adds "
    "position 1 for Alchemist and Wraith King and removes it for seven others; "
    "the generator does not invent position data."
)

_ROLE_LINE = re.compile(r'^\s*"Role"\s+"([^"]*)"\s*$')
_ROLE_LEVELS_LINE = re.compile(r'^\s*"Rolelevels"\s+"([^"]*)"\s*$')
_HERO_ID = re.compile(r"^npc_dota_hero_[a-z0-9_]+$")
_SHA256 = re.compile(r"^[0-9a-f]{64}$")
_MIN_LEVEL_IN_RULE = re.compile(r"Rolelevels\s*>=\s*([1-3])")


def _min_level(value: object) -> int:
    if type(value) is not int or value not in (1, 2, 3):
        raise ValueError("min_level must be 1, 2, or 3")
    return value


def parse_hero_script(text: str) -> dict | None:
    """Read the first Role and Rolelevels lines, ignoring comments and layout."""
    if not isinstance(text, str):
        raise ValueError("hero script must be text")

    role_value: str | None = None
    levels_value: str | None = None
    for original_line in text.removeprefix("\ufeff").splitlines():
        line = original_line.split("//", 1)[0].strip()
        if role_value is None:
            match = _ROLE_LINE.fullmatch(line)
            if match:
                role_value = match.group(1)
                continue
        if levels_value is None:
            match = _ROLE_LEVELS_LINE.fullmatch(line)
            if match:
                levels_value = match.group(1)

    if role_value is None:
        return None
    if levels_value is None:
        raise ValueError("Rolelevels is missing for Role")

    roles = [] if not role_value.strip() else [part.strip() for part in role_value.split(",")]
    level_tokens = [] if not levels_value.strip() else [part.strip() for part in levels_value.split(",")]
    try:
        levels = [int(token) for token in level_tokens]
    except ValueError as exc:
        raise ValueError("Rolelevels contains a non-integer level") from exc
    if len(roles) != len(levels):
        raise ValueError("Role and Rolelevels lengths differ")
    return {"roles": roles, "levels": levels}


def _role_level_pairs(script: dict | None) -> list[tuple[str, int]]:
    if script is None:
        return []
    if not isinstance(script, dict):
        raise ValueError("parsed hero script must be an object or None")
    roles = script.get("roles")
    levels = script.get("levels")
    if not isinstance(roles, list) or not isinstance(levels, list) or len(roles) != len(levels):
        raise ValueError("Role and Rolelevels must be parallel lists")
    if any(not isinstance(role, str) for role in roles):
        raise ValueError("Role names must be strings")
    if any(type(level) is not int for level in levels):
        raise ValueError("Rolelevels must be integers")
    return list(zip(roles, levels))


def _safe_filename(value: object) -> str:
    """Reduce a supplied provenance path to a filename on either path syntax."""
    text = str(value)
    return Path(PureWindowsPath(text).name).name


def _normalized_provenance(
    hero_ids: list[str], generated_from: dict[str, object]
) -> dict[str, object]:
    if not isinstance(generated_from, dict):
        raise ValueError("generated_from must be an object")
    file_items = generated_from.get("files")
    if not isinstance(file_items, list):
        raise ValueError("generated_from files are missing")
    cooldown_table = _safe_filename(
        generated_from.get("cooldown_table", COOLDOWN_TABLE_NAME)
    )
    if not cooldown_table:
        raise ValueError("generated_from cooldown table name is invalid")

    hashes: dict[str, str] = {}
    for item in file_items:
        if not isinstance(item, dict) or "file" not in item or "sha256" not in item:
            raise ValueError("generated_from file entry is invalid")
        filename = _safe_filename(item["file"])
        digest = item["sha256"]
        if not filename or not isinstance(digest, str) or not _SHA256.fullmatch(digest):
            raise ValueError("generated_from file hash is invalid")
        if filename in hashes:
            raise ValueError("generated_from file entry is duplicated")
        hashes[filename] = digest

    expected_files = [f"{hero_id}.txt" for hero_id in sorted(hero_ids)]
    if set(hashes) != set(expected_files):
        raise ValueError("generated_from files do not match hero ids")
    return {
        "cooldown_table": cooldown_table,
        "hero_scripts": HERO_SCRIPT_NOTE,
        "files": [{"file": name, "sha256": hashes[name]} for name in expected_files],
        "note": REVIEW_NOTE,
    }


def build_document(
    *,
    build: int,
    hero_ids: list[str],
    scripts: dict[str, dict | None],
    min_level: int,
    generated_from: dict,
) -> dict:
    """Build the sorted document; rule_counts always describe all three rules."""
    min_level = _min_level(min_level)
    if type(build) is not int:
        raise ValueError("build must be an integer")
    if not isinstance(hero_ids, list) or any(
        not isinstance(hero_id, str) or not _HERO_ID.fullmatch(hero_id) for hero_id in hero_ids
    ):
        raise ValueError("hero ids are invalid")
    if len(set(hero_ids)) != len(hero_ids):
        raise ValueError("hero ids are duplicated")
    if not isinstance(scripts, dict):
        raise ValueError("scripts must be an object")

    missing = sorted(set(hero_ids) - set(scripts))
    if missing:
        raise ValueError("a cooldown-table hero script is missing")

    counts = {"level_3": 0, "level_ge_2": 0, "any_level": 0}
    entries = []
    for hero_id in sorted(hero_ids):
        script = scripts[hero_id]
        pairs = _role_level_pairs(script)
        carry_levels = [level for role, level in pairs if role == "Carry"]
        if any(level == 3 for level in carry_levels):
            counts["level_3"] += 1
        if any(level >= 2 for level in carry_levels):
            counts["level_ge_2"] += 1
        if carry_levels:
            counts["any_level"] += 1
        entries.append(
            {
                "hero_id": hero_id,
                "carry": any(level >= min_level for level in carry_levels),
                "source": "no_role_field" if script is None else "valve_role",
                "reviewed": False,
            }
        )

    return {
        "schema": SCHEMA,
        "build": build,
        "min_level": min_level,
        "rule_counts": counts,
        "rule": RULE_TEMPLATE.format(min_level=min_level),
        "generated_from": _normalized_provenance(hero_ids, generated_from),
        "entries": entries,
    }


def render_json(document: dict) -> str:
    """Render stable UTF-8 JSON with LF line endings and a final newline."""
    return json.dumps(document, ensure_ascii=False, indent=2) + "\n"


def _rule_counts(document: dict, details: dict[str, dict | None]) -> dict[str, int]:
    counts = document.get("rule_counts")
    required = ("level_3", "level_ge_2", "any_level")
    if isinstance(counts, dict) and all(type(counts.get(key)) is int for key in required):
        return {key: counts[key] for key in required}

    derived = {"level_3": 0, "level_ge_2": 0, "any_level": 0}
    for item in document.get("entries", []):
        pairs = _role_level_pairs(details.get(item.get("hero_id")))
        levels = [level for role, level in pairs if role == "Carry"]
        derived["level_3"] += int(any(level == 3 for level in levels))
        derived["level_ge_2"] += int(any(level >= 2 for level in levels))
        derived["any_level"] += int(bool(levels))
    return derived


def _role_display(details: dict | None) -> str:
    if details is None:
        return "No Role field"
    pairs = _role_level_pairs(details)
    return ", ".join(f"{role} ({level})" for role, level in pairs) or "No roles"


def _markdown_table(entries: list[dict], details: dict[str, dict | None]) -> list[str]:
    lines = ["| Hero | Valve roles with levels |", "| --- | --- |"]
    for item in entries:
        hero_id = item["hero_id"]
        roles = _role_display(details.get(hero_id)).replace("|", "\\|")
        lines.append(f"| {hero_id} | {roles} |")
    return lines


def render_review_sheet(document: dict, details: dict[str, dict | None]) -> str:
    """Render the fixed owner-review sections without copying script text."""
    entries = sorted(document.get("entries", []), key=lambda item: item["hero_id"])
    entry_details = {item["hero_id"]: details.get(item["hero_id"]) for item in entries}
    min_level = document.get("min_level")
    if type(min_level) is not int:
        match = _MIN_LEVEL_IN_RULE.search(str(document.get("rule", "")))
        min_level = int(match.group(1)) if match else 3
    min_level = _min_level(min_level)
    counts = _rule_counts(document, entry_details)
    carry = [item for item in entries if item.get("carry") is True]
    not_carry = [item for item in entries if item.get("carry") is not True]
    lower_level: list[tuple[str, list[int]]] = []
    carry_with_support = []
    no_role = []
    for item in entries:
        hero_id = item["hero_id"]
        data = entry_details[hero_id]
        pairs = _role_level_pairs(data)
        carry_levels = [level for role, level in pairs if role == "Carry" and level < min_level]
        if carry_levels:
            lower_level.append((hero_id, carry_levels))
        if item.get("carry") is True and any(role == "Support" for role, _ in pairs):
            carry_with_support.append(item)
        if data is None or item.get("source") == "no_role_field":
            no_role.append(item)

    option, label = {3: ("A", "level 3 only"), 2: ("B", "level >= 2"), 1: ("C", "any level")}[min_level]
    lines = [
        f"# Carry tag review (build {document.get('build', '')})",
        "",
        "## Rule",
        "",
        f"This table uses option {option} ({label}).",
        f"Rule: {document.get('rule', RULE_TEMPLATE.format(min_level=min_level))}",
        f"Rule counts: level 3 only — Count: {counts['level_3']}; "
        f"level >= 2 — Count: {counts['level_ge_2']}; "
        f"any level — Count: {counts['any_level']}.",
        f"A (level 3 only) — Count: {counts['level_3']}",
        f"B (level >= 2) — Count: {counts['level_ge_2']}",
        f"C (any level) — Count: {counts['any_level']}",
        "Rule choice A/B/C is the owner's to confirm or change.",
        "",
        f"## Carry ({len(carry)})",
        "",
        f"Count: {len(carry)}",
        *_markdown_table(carry, entry_details),
        "",
        f"## Not carry ({len(not_carry)})",
        "",
        f"Count: {len(not_carry)}",
        *_markdown_table(not_carry, entry_details),
        "",
        "## Borderline: Carry at a lower level than the rule",
        "",
        f"Count: {len(lower_level)}",
    ]
    lines.extend(
        f"- {hero_id} (level {', '.join(str(level) for level in levels)})"
        for hero_id, levels in lower_level
    )
    lines.extend(
        [
            "",
            "## Borderline: tagged carry that also has Support in Valve roles",
            "",
            f"Count: {len(carry_with_support)}",
            *_markdown_table(carry_with_support, entry_details),
            "",
            "## Position evidence in the repository",
            "",
            POSITION_EVIDENCE,
            "",
            "## No Role data",
            "",
            f"Count: {len(no_role)}",
        ]
    )
    lines.extend(f"- {item['hero_id']}" for item in no_role)
    return "\n".join(lines) + "\n"


class _ShortArgumentParser(argparse.ArgumentParser):
    def error(self, message: str) -> None:
        raise ValueError("invalid command line")


def _parse_arguments(argv: list[str] | None) -> argparse.Namespace:
    parser = _ShortArgumentParser(add_help=True)
    parser.add_argument("--cooldown-table", required=True)
    parser.add_argument("--heroes-dir", required=True)
    parser.add_argument("--build", required=True)
    parser.add_argument("--min-level", default="3")
    parser.add_argument("--out-json", required=True)
    parser.add_argument("--review-sheet", required=True)
    return parser.parse_args(argv)


def _read_hero_ids(table_path: Path, build: int) -> list[str]:
    try:
        table_bytes = table_path.read_bytes()
        table = json.loads(table_bytes.decode("utf-8-sig"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise ValueError("could not read cooldown table") from exc
    if not isinstance(table, dict) or type(table.get("build")) is not int or table["build"] != build:
        raise ValueError("build does not match cooldown table")
    heroes = table.get("heroes")
    if not isinstance(heroes, list):
        raise ValueError("invalid cooldown table")
    hero_ids = []
    for hero in heroes:
        if not isinstance(hero, dict):
            raise ValueError("invalid cooldown table")
        hero_id = hero.get("hero_id")
        if not isinstance(hero_id, str) or not _HERO_ID.fullmatch(hero_id):
            raise ValueError("invalid cooldown table hero id")
        hero_ids.append(hero_id)
    if len(set(hero_ids)) != len(hero_ids):
        raise ValueError("duplicate cooldown table hero id")
    return sorted(hero_ids)


def _write_new_outputs(outputs: list[tuple[Path, str]]) -> None:
    created: list[Path] = []
    try:
        for path, content in outputs:
            with path.open("xb") as stream:
                created.append(path)
                stream.write(content.encode("utf-8"))
    except FileExistsError as exc:
        for path in reversed(created):
            try:
                path.unlink()
            except OSError:
                pass
        raise ValueError("refusing to overwrite output") from exc
    except OSError as exc:
        for path in reversed(created):
            try:
                path.unlink()
            except OSError:
                pass
        raise ValueError("could not write outputs") from exc


def main(argv: list[str] | None = None) -> int:
    """Generate the data and review sheet without exposing input directory paths."""
    try:
        try:
            args = _parse_arguments(argv)
        except SystemExit as exc:
            return int(exc.code or 0)

        try:
            build = int(args.build)
        except ValueError as exc:
            raise ValueError("build must be an integer") from exc
        try:
            min_level = _min_level(int(args.min_level))
        except ValueError as exc:
            raise ValueError("min-level must be an integer from 1 to 3") from exc

        output_path = Path(args.out_json)
        sheet_path = Path(args.review_sheet)
        try:
            if output_path.resolve() == sheet_path.resolve():
                raise ValueError("outputs must use different files")
            if output_path.exists() or sheet_path.exists():
                raise ValueError("refusing to overwrite output")
        except OSError as exc:
            raise ValueError("could not check outputs") from exc

        hero_ids = _read_hero_ids(Path(args.cooldown_table), build)
        heroes_dir = Path(args.heroes_dir)
        scripts: dict[str, dict | None] = {}
        details: dict[str, dict | None] = {}
        file_hashes: list[dict[str, str]] = []
        for hero_id in hero_ids:
            try:
                script_bytes = (heroes_dir / f"{hero_id}.txt").read_bytes()
                script_text = script_bytes.decode("utf-8")
            except FileNotFoundError as exc:
                raise ValueError("a cooldown-table hero script is missing") from exc
            except (OSError, UnicodeDecodeError) as exc:
                raise ValueError("could not read a hero script") from exc
            parsed = parse_hero_script(script_text)
            scripts[hero_id] = parsed
            details[hero_id] = parsed
            file_hashes.append(
                {
                    "file": f"{hero_id}.txt",
                    "sha256": hashlib.sha256(script_bytes).hexdigest(),
                }
            )

        document = build_document(
            build=build,
            hero_ids=hero_ids,
            scripts=scripts,
            min_level=min_level,
            generated_from={
                "cooldown_table": Path(args.cooldown_table).name,
                "files": file_hashes,
            },
        )
        _write_new_outputs(
            [
                (output_path, render_json(document)),
                (sheet_path, render_review_sheet(document, details)),
            ]
        )
        return 0
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    except OSError:
        print("error: could not complete generation", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())

"""Build a deterministic, owner-reviewable hero alias table for local voice."""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path


SOURCES = ("spoken_en", "hand", "team")
SCHEMA = "kohbor.voice-hero-aliases/2"
HERO_PREFIX = "npc_dota_hero_"
NON_PLAYABLE = ("npc_dota_hero_base", "npc_dota_hero_target_dummy")
REPO_ROOT = Path(__file__).resolve().parents[2]


def _is_kept_thai(char: str) -> bool:
    code = ord(char)
    return (0x0E01 <= code <= 0x0E3A or 0x0E40 <= code <= 0x0E4E) and code not in (0x0E2F, 0x0E46)


def _thai_ccc(char: str) -> int:
    code = ord(char)
    if code == 0x0E3A:
        return 9
    if 0x0E38 <= code <= 0x0E39:
        return 103
    if 0x0E48 <= code <= 0x0E4B:
        return 107
    return 0


def normalize(text: str) -> str:
    """Mirror ASCII folding and canonical ordering for the Thai subset in Rust normalize."""
    filtered: list[str] = []
    for char in text:
        code = ord(char)
        mapped = chr(ord("0") + code - 0x0E50) if 0x0E50 <= code <= 0x0E59 else char
        if mapped.isascii() and mapped.isalnum():
            filtered.append(mapped.lower())
        elif _is_kept_thai(mapped):
            filtered.append(mapped)

    folded: list[str] = []
    index = 0
    while index < len(filtered):
        if filtered[index] == "\u0e4d" and index + 1 < len(filtered) and filtered[index + 1] == "\u0e32":
            folded.append("\u0e33")
            index += 2
        else:
            folded.append(filtered[index])
            index += 1

    # These are Unicode ccc values (9, 103, 107), checked with unicodedata on
    # 2026-12-14. Every other Thai character has ccc 0 and breaks a run; no repair
    # is made when a tone appears before a vowel.
    ordered: list[str] = []
    index = 0
    while index < len(folded):
        if _thai_ccc(folded[index]) == 0:
            ordered.append(folded[index])
            index += 1
            continue

        start = index
        while index < len(folded) and _thai_ccc(folded[index]) > 0:
            index += 1
        ordered.extend(sorted(folded[start:index], key=_thai_ccc))

    return "".join(ordered)


def english_display_names(hero_name_ts: str) -> dict[str, str]:
    match = re.search(r"\bEXCEPTIONS\b[^=]*=\s*\{(.*?)\}", hero_name_ts, re.DOTALL)
    if match is None:
        return {}

    body = re.sub(r"(?m)^\s*//.*?$", "", match.group(1))
    pair_pattern = r"([A-Za-z0-9_]+)\s*:\s*(\"(?:\\.|[^\"\\])*\")"
    return {
        key: json.loads(value_literal)
        for key, value_literal in re.findall(pair_pattern, body)
    }


def display_name(hero_id: str, exceptions: dict[str, str]) -> str:
    internal = hero_id[len(HERO_PREFIX) :] if hero_id.startswith(HERO_PREFIX) else hero_id
    if internal in exceptions:
        return exceptions[internal]
    return " ".join(part[:1].upper() + part[1:].lower() for part in internal.split("_") if part)


def _has_thai_char(text: str) -> bool:
    return any(_is_kept_thai(char) for char in text)


def spoken_display_name(hero_id: str, exceptions: dict[str, str], team: dict[str, list[str]]) -> str:
    """The name a spoken reply uses for a hero. It is only spoken, never matched.

    Order: the team's first Thai spelling as written (white space tidied, no normalization);
    else the English display name with its spaces; else, for a hero that is not playable, the id
    without its prefix with underscores read as spaces. The input is the repository's own
    ``heroName.ts`` and the team list; nothing comes from the game's text.
    """
    if hero_id in NON_PLAYABLE:
        internal = hero_id[len(HERO_PREFIX) :] if hero_id.startswith(HERO_PREFIX) else hero_id
        return " ".join(part for part in internal.split("_") if part)
    for raw in team.get(hero_id, []):
        if _has_thai_char(raw):
            tidy = " ".join(raw.split())
            if tidy:
                return tidy
    return display_name(hero_id, exceptions)


def validate_team_list(value: object) -> dict[str, list[str]]:
    """Check the team-written list: hero id -> non-empty list of spoken spellings."""
    if not isinstance(value, dict):
        raise ValueError("team list must be an object")
    for hero_id, spellings in value.items():
        if not isinstance(hero_id, str) or not isinstance(spellings, list) or not spellings:
            raise ValueError("team list entries must be non-empty lists")
        if not all(isinstance(text, str) for text in spellings):
            raise ValueError("team list spellings must be text")
    return value


def build_document(
    *,
    build: int,
    hero_ids: list[str],
    exceptions: dict[str, str],
    hand: dict[str, list[str]],
    team: dict[str, list[str]],
    generated_from: dict,
) -> dict:
    source_order = {source: index for index, source in enumerate(SOURCES)}
    entries = []
    for hero_id in sorted(set(hero_ids)):
        candidates: list[tuple[str, str]] = []

        if hero_id not in NON_PLAYABLE:
            candidates.append((normalize(display_name(hero_id, exceptions)), "spoken_en"))
            for raw, named_heroes in hand.items():
                if hero_id in named_heroes:
                    candidates.append((normalize(raw), "hand"))
            for raw in team.get(hero_id, []):
                candidates.append((normalize(raw), "team"))

        selected: dict[str, str] = {}
        for text, source in sorted(candidates, key=lambda row: (source_order[row[1]], row[0])):
            if text:
                selected.setdefault(text, source)
        aliases = [
            {"text": text, "source": source, "reviewed": False}
            for text, source in sorted(selected.items(), key=lambda row: (source_order[row[1]], row[0]))
        ]
        entries.append(
            {
                "hero_id": hero_id,
                "display_name": spoken_display_name(hero_id, exceptions, team),
                "aliases": aliases,
            }
        )

    return {
        "schema": SCHEMA,
        "build": build,
        "generated_from": generated_from,
        "entries": entries,
    }


def find_collisions(doc: dict) -> dict[str, list[str]]:
    owners: dict[str, set[str]] = {}
    for entry in doc.get("entries", []):
        if not isinstance(entry, dict) or not isinstance(entry.get("hero_id"), str):
            continue
        hero_id = entry["hero_id"]
        for alias in entry.get("aliases", []):
            if not isinstance(alias, dict) or not isinstance(alias.get("text"), str):
                continue
            text = normalize(alias["text"])
            if text:
                owners.setdefault(text, set()).add(hero_id)
    return {text: sorted(hero_ids) for text, hero_ids in sorted(owners.items()) if len(hero_ids) > 1}


def find_latin_run_aliases(document: dict) -> list[tuple[str, str]]:
    """Return team Thai aliases with a Latin/digit edge run next to Thai."""
    def starts_with_latin_run(text: str) -> bool:
        index = 0
        while index < len(text) and text[index].isascii() and text[index].isalnum():
            index += 1
        return index > 0 and index < len(text) and _is_kept_thai(text[index])

    def ends_with_latin_run(text: str) -> bool:
        index = len(text)
        while index > 0 and text[index - 1].isascii() and text[index - 1].isalnum():
            index -= 1
        return index < len(text) and index > 0 and _is_kept_thai(text[index - 1])
    warnings: set[tuple[str, str]] = set()
    for entry in document.get("entries", []):
        if not isinstance(entry, dict) or not isinstance(entry.get("hero_id"), str):
            continue
        hero_id = entry["hero_id"]
        for alias in entry.get("aliases", []):
            if not isinstance(alias, dict) or alias.get("source") != "team":
                continue
            spelling = alias.get("text")
            if not isinstance(spelling, str):
                continue
            normalized = normalize(spelling)
            if _has_thai_char(normalized) and (
                starts_with_latin_run(normalized) or ends_with_latin_run(normalized)
            ):
                warnings.add((hero_id, spelling))
    return sorted(warnings)


def find_near_pairs(document: dict) -> list[tuple[str, str, str, str]]:
    """Find cross-hero near-spellings, comparing aliases in adjacent length buckets."""
    by_length: dict[int, list[tuple[str, str, str]]] = {}
    for entry in document.get("entries", []):
        if not isinstance(entry, dict) or not isinstance(entry.get("hero_id"), str):
            continue
        hero_id = entry["hero_id"]
        for alias in entry.get("aliases", []):
            if not isinstance(alias, dict) or not isinstance(alias.get("text"), str):
                continue
            spelling = alias["text"]
            normalized = normalize(spelling)
            if len(normalized) >= 4:
                by_length.setdefault(len(normalized), []).append((hero_id, spelling, normalized))

    pairs: set[tuple[str, str, str, str]] = set()
    rl_table = str.maketrans({"\u0e23": "\u0e25"})
    for length in sorted(by_length):
        left_rows = by_length[length]
        for other_length in (length, length + 1):
            right_rows = by_length.get(other_length, ())
            for left_index, left in enumerate(left_rows):
                start = left_index + 1 if other_length == length else 0
                for right in right_rows[start:]:
                    hero_a, spelling_a, text_a = left
                    hero_b, spelling_b, text_b = right
                    if hero_a == hero_b or text_a == text_b:
                        continue
                    edit_one = _edit_distance_one(text_a, text_b)
                    rl_equivalent = text_a.translate(rl_table) == text_b.translate(rl_table)
                    if not edit_one and not rl_equivalent:
                        continue
                    if (hero_b, spelling_b) < (hero_a, spelling_a):
                        hero_a, spelling_a, hero_b, spelling_b = hero_b, spelling_b, hero_a, spelling_a
                    pairs.add((hero_a, spelling_a, hero_b, spelling_b))
    return sorted(pairs)


def _edit_distance_one(left: str, right: str) -> bool:
    """Check whether strings have Levenshtein edit distance exactly one."""
    if abs(len(left) - len(right)) > 1:
        return False
    if len(left) > len(right):
        left, right = right, left
    short_index = long_index = differences = 0
    while short_index < len(left) and long_index < len(right):
        if left[short_index] == right[long_index]:
            short_index += 1
            long_index += 1
        else:
            differences += 1
            if differences > 1:
                return False
            if len(left) == len(right):
                short_index += 1
            long_index += 1
    differences += long_index < len(right) or short_index < len(left)
    return differences == 1


def render_json(doc: dict) -> str:
    return json.dumps(doc, ensure_ascii=False, indent=2) + "\n"


def _markdown_cell(value: str) -> str:
    return value.replace("|", "\\|").replace("\r", " ").replace("\n", " ")


def render_review_sheet(doc: dict, display: dict[str, str]) -> str:
    entries = sorted(doc.get("entries", []), key=lambda row: row.get("hero_id", ""))
    collisions = find_collisions(doc)
    lines = [
        f"# Hero alias review — build {doc.get('build', 'unknown')}",
        "",
        "Review status: reviewed: false for every row.",
        "Every alias is team-written or derived from the repository's own display names; none is copied from game text.",
        "Collisions are kept on purpose so the intent resolver can ask back.",
        "",
        "| hero_id | English | Thai (team) | other aliases | collisions |",
        "| --- | --- | --- | --- | --- |",
    ]
    without_thai: list[str] = []

    for entry in entries:
        hero_id = entry.get("hero_id", "")
        aliases = entry.get("aliases", [])
        thai = sorted({row["text"] for row in aliases if _has_thai_char(row["text"])})
        other = sorted({row["text"] for row in aliases if not _has_thai_char(row["text"])})
        if thai:
            thai_text = ", ".join(thai)
        else:
            thai_text = "no team-written Thai alias yet"
            without_thai.append(hero_id)

        collision_text = []
        for alias_text in sorted({row["text"] for row in aliases}):
            owners = collisions.get(alias_text, [])
            if owners:
                collision_text.append(f"{alias_text} ({', '.join(owners)})")

        english = display.get(hero_id, display_name(hero_id, {}))
        cells = (hero_id, english, thai_text, ", ".join(other) or "—", "; ".join(collision_text) or "—")
        lines.append("| " + " | ".join(_markdown_cell(str(cell)) for cell in cells) + " |")

    lines.extend(("", "## Heroes without a Thai alias", ""))
    if without_thai:
        lines.extend(f"- `{hero_id}` — no team-written Thai alias yet" for hero_id in without_thai)
    else:
        lines.append("- None in this build.")
    near_pairs = find_near_pairs(doc)
    lines.extend(
        (
            "",
            "## Near pairs across heroes",
            "",
            "Includes normalized edit distance 1 or equality after Thai ร/ล mapping; minimum normalized length: 4.",
            f"Count: {len(near_pairs)}",
            "",
            "| hero A | spelling A | hero B | spelling B |",
            "| --- | --- | --- | --- |",
        )
    )
    lines.extend("| " + " | ".join(_markdown_cell(cell) for cell in pair) + " |" for pair in near_pairs)

    latin_runs = find_latin_run_aliases(doc)
    lines.extend(("", "## Warnings: team aliases with a leading or trailing Latin run", "", f"Count: {len(latin_runs)}"))
    if latin_runs:
        lines.extend(("", "| hero_id | spelling |", "| --- | --- |"))
        lines.extend(f"| {_markdown_cell(hero_id)} | {_markdown_cell(text)} |" for hero_id, text in latin_runs)

    lines.extend(
        (
            "",
            "## Not a playable hero",
            "",
            "The alias list is intentionally empty for these ids:",
            "",
            "- `npc_dota_hero_base`",
            "- `npc_dota_hero_target_dummy`",
            "",
        )
    )
    return "\n".join(lines)


def _repo_reference(path: Path) -> str:
    try:
        return path.resolve().relative_to(REPO_ROOT).as_posix()
    except ValueError:
        return path.name


def _read_bytes(path: Path) -> bytes:
    try:
        return path.read_bytes()
    except OSError as exc:
        raise ValueError(path.name) from exc


def _load_json(path: Path) -> dict:
    try:
        value = json.loads(_read_bytes(path).decode("utf-8-sig"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise ValueError(path.name) from exc
    if not isinstance(value, dict):
        raise ValueError(path.name)
    return value


def _write_output(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8", newline="\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Build a local hero alias table and owner review sheet.")
    parser.add_argument("--cooldown-table", required=True)
    parser.add_argument("--hero-name-ts", required=True)
    parser.add_argument("--hand", required=True)
    parser.add_argument("--team", required=True)
    parser.add_argument("--build", required=True, type=int)
    parser.add_argument("--out-json", required=True)
    parser.add_argument("--review-sheet", required=True)
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        return int(exc.code)

    cooldown_path = Path(args.cooldown_table)
    hero_name_path = Path(args.hero_name_ts)
    hand_path = Path(args.hand)
    team_path = Path(args.team)
    out_path = Path(args.out_json)
    sheet_path = Path(args.review_sheet)

    try:
        cooldown = _load_json(cooldown_path)
        hero_name_bytes = _read_bytes(hero_name_path)
        hand = _load_json(hand_path)
        team = validate_team_list(_load_json(team_path))
        hero_name_ts = hero_name_bytes.decode("utf-8-sig")
        heroes = cooldown.get("heroes")
        if not isinstance(heroes, list) or not all(
            isinstance(row, dict) and isinstance(row.get("hero_id"), str) for row in heroes
        ):
            raise ValueError(cooldown_path.name)
        if not all(isinstance(key, str) and isinstance(value, list) for key, value in hand.items()):
            raise ValueError(hand_path.name)

        ids = [row["hero_id"] for row in heroes]
        if set(team) - set(ids):
            raise ValueError(team_path.name)
        exceptions = english_display_names(hero_name_ts)
        generated_from = {
            "cooldown_table": _repo_reference(cooldown_path),
            "hero_name_ts": f"{_repo_reference(hero_name_path)} (UNVERIFIED against the current patch)",
            "hand_list": _repo_reference(hand_path),
            "team_list": _repo_reference(team_path),
        }
        document = build_document(
            build=args.build,
            hero_ids=ids,
            exceptions=exceptions,
            hand=hand,
            team=team,
            generated_from=generated_from,
        )
        display = {hero_id: display_name(hero_id, exceptions) for hero_id in ids}
        json_text = render_json(document)
        sheet_text = render_review_sheet(document, display)
    except (OSError, UnicodeDecodeError, ValueError, TypeError, KeyError) as exc:
        filename = exc.args[0] if exc.args and isinstance(exc.args[0], str) else "input file"
        print(f"Unable to read or parse {filename}.", file=sys.stderr)
        return 2

    try:
        if out_path.resolve() == sheet_path.resolve():
            raise ValueError("output files")
        for path in (out_path, sheet_path):
            if path.exists() or not path.parent.is_dir():
                raise ValueError(path.name)
        _write_output(out_path, json_text)
        try:
            _write_output(sheet_path, sheet_text)
        except OSError:
            out_path.unlink(missing_ok=True)
            raise ValueError(sheet_path.name)
    except (OSError, ValueError) as exc:
        filename = exc.args[0] if exc.args and isinstance(exc.args[0], str) else "output files"
        print(f"Unable to write {filename}.", file=sys.stderr)
        return 2

    for filename in (out_path.name, sheet_path.name):
        print(filename)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Regenerate the GSI read-path data files in docs/data from the code and the capture data.

Single source for "which GSI path is read, and by whom":
  the constants ADMISSION, OBSERVED, NEVER_READ and NOT_READ_YET in
  crates/kohbor-gsi/tests/observed_extras.rs. That test fails when a field of the real fixture
  payload is in none of the four lists, and when a NOT_READ_YET path occurs in neither the
  fixture nor docs/data/gsi-captured-paths.json.

Inputs (read only):
  crates/kohbor-gsi/tests/observed_extras.rs   the four path lists (parsed, not copied)
  crates/kohbor-gsi/src/admission.rs            accepted ranges of the admission reader
  crates/kohbor-gsi/src/observed.rs             accepted ranges of the observed reader
  docs/data/gsi-captured-paths.json             paths seen in the 2026-12-01 six-block capture
  docs/data/gsi-read-paths.json (previous run)  hand-written `range`/`use` text that the code
                                                cannot provide, and rows marked `source`
                                                "code only" (paths the code reads that the
                                                test fixture does not contain)

Outputs (rewritten, LF, indent 1, UTF-8):
  docs/data/gsi-read-paths.json      one row per path: path, group, reader, source, range, use,
                                     captured, code_check
  docs/data/gsi-captured-paths.json  the `read` column and the `reader` column

Usage:
  python -I -B tools/spec_data_regen.py            rewrite the two files
  python -I -B tools/spec_data_regen.py --check    exit 1 if a file would change or a warning exists

Warnings (printed, and failing --check):
  - a path in the test constants whose key the named reader's source does not read
  - a "code only" row whose key the named reader's source does not read
  - a read path with no range from the code and no hand-written range
  - a captured path that no reader reads and that is not on NOT_READ_YET (an unlisted gap)
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEST = ROOT / "crates/kohbor-gsi/tests/observed_extras.rs"
ADMISSION_RS = ROOT / "crates/kohbor-gsi/src/admission.rs"
OBSERVED_RS = ROOT / "crates/kohbor-gsi/src/observed.rs"
CAPTURED = ROOT / "docs/data/gsi-captured-paths.json"
READ_PATHS = ROOT / "docs/data/gsi-read-paths.json"

ITEM_PREFIXES = ("slot", "stash", "teleport", "neutral", "preserved_neutral")
NUMBERED = ("ability", "slot", "stash", "teleport", "neutral", "preserved_neutral", "talent_", "victimid_")

READ = "อ่าน"
NOT_READ = "ไม่ได้อ่าน"
NEVER = "ไม่อ่านโดยตั้งใจ"
SOURCE_TEST = "test constant"
SOURCE_CODE_ONLY = "code only (not in the test fixture)"
GROUP = {
    "auth": "สิทธิ์และขอบเขต",
    "provider": "ผู้ส่ง (provider)",
    "player": "ผู้เล่น (player)",
    "hero": "ฮีโร่ (hero)",
    "map": "แมป (map)",
    "abilities": "ท่า (abilities)",
    "items": "ไอเทม (items)",
}
OBSERVED_USE = "own-snapshot observed (ในเครื่องเท่านั้น เมื่อยืนยันเจ้าของแล้ว)"
GAP_USE = "ยังไม่มีโค้ดอ่าน: ช่องว่าง ไม่ใช่การตัดสินใจ (NOT_READ_YET ใน observed_extras.rs)"


def dump(value) -> str:
    return json.dumps(value, indent=1, ensure_ascii=False) + "\n"


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


# --- test constants ---------------------------------------------------------------------------

def parse_constants(text: str) -> dict[str, list[str]]:
    out = {}
    for name in ("ADMISSION", "OBSERVED", "NEVER_READ", "NOT_READ_YET"):
        match = re.search(r"const %s: &\[&str\] = &\[(.*?)\];" % name, text, re.S)
        if not match:
            sys.exit(f"spec_data_regen: constant {name} not found in {TEST}")
        body = re.sub(r"//[^\n]*", "", match.group(1))  # comments may quote words
        out[name] = re.findall(r'"([^"]+)"', body)
    return out


def normalize(path: str) -> str:
    """Same normalization as `normalize` in observed_extras.rs."""
    parts = []
    for part in path.split("."):
        trimmed = part.rstrip("0123456789")
        parts.append(trimmed + "N" if trimmed != part and trimmed in NUMBERED else part)
    joined = ".".join(parts)
    prefix = "hero.permanent_buffs."
    if joined.startswith(prefix) and "." in joined[len(prefix):]:
        return prefix + "<modifier>." + joined.rsplit(".", 1)[1]
    return joined


# --- ranges from the Rust readers -------------------------------------------------------------

def fmt_int(text: str) -> str:
    return f"{int(text.replace('_', '')):,}"


CALLS = [
    (re.compile(r'\b(?:int|int_field|scalar_int_field)\((?:Some\()?(\w+)\)?, "(\w+)", (-?[\d_]+), (-?[\d_]+)\)'),
     lambda m: f"จำนวนเต็ม {fmt_int(m.group(3))} ถึง {fmt_int(m.group(4))}"),
    (re.compile(r'\b(?:boolean|bool_field|map_bool_field)\((\w+), "(\w+)"\)'), lambda m: "bool"),
    (re.compile(r'\btext\((\w+), "(\w+)", (\d+)\)'),
     lambda m: f"ข้อความ ASCII ไม่ว่าง ไม่เกิน {m.group(3)} ไบต์"),
    (re.compile(r'\bmap_string_field\((\w+), "(\w+)", (\d+)\)'),
     lambda m: f"ข้อความ ไม่เกิน {m.group(3)} ไบต์ (ตัวอักษร ตัวเลข _ -)"),
    (re.compile(r'\bcooldown_field\((\w+), "(\w+)"\)'),
     lambda m: "วินาที 0 ถึง 3,600 (ปัดขึ้น)"),
    (re.compile(r'\bidentifier_field\((\w+), "(\w+)"\)'),
     lambda m: "ตัวพิมพ์เล็ก ตัวเลข _ ยาว 1 ถึง 64"),
    (re.compile(r'\bboolean\(hero, &format!\("(talent)_\{\}"'), lambda m: "bool"),
]


def scope(var: str, function: str) -> str | None:
    if var in ("provider", "player", "hero", "map"):
        return var
    if var == "ability" or (var == "entry" and function == "ability_extras"):
        return "abilities.abilityN"
    if var == "item" or (var == "entry" and function == "item_extras"):
        return "items.*"
    if var == "entry" and function == "permanent_buffs":
        return "hero.permanent_buffs.<modifier>"
    return None


def extract(path: Path) -> dict[tuple[str, str], str]:
    """Map (scope, key) to an accepted-range text for every bounded call in one reader."""
    found: dict[tuple[str, str], str] = {}
    function = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.strip().startswith("#[cfg(test)]"):
            break
        header = re.match(r"\s*(?:pub(?:\([^)]*\))? )?fn (\w+)", line)
        if header:
            function = header.group(1)
        for pattern, describe in CALLS:
            for match in pattern.finditer(line):
                if match.group(1) == "talent":
                    found[("hero", "talent_N")] = describe(match)
                    continue
                where = scope(match.group(1), function)
                if where:
                    found.setdefault((where, match.group(2)), describe(match))
    # Keys read with a plain `get("key")`, `contains_key("key")` or a JSON pointer, without a
    # bound: used only to confirm that the reader touches the key at all.
    text = path.read_text(encoding="utf-8").split("#[cfg(test)]")[0]
    for key in re.findall(r'(?:get|contains_key)\("(\w+)"\)', text):
        found.setdefault(("*", key), "")
    for pointer in re.findall(r'pointer\("/([\w/]+)"\)', text):
        block, _, key = pointer.partition("/")
        found.setdefault((block, key), "")
    return found


def lookup(found: dict[tuple[str, str], str], path: str) -> tuple[bool, str]:
    """Return (key is read by this reader, range text or "")."""
    prefix, _, key = path.rpartition(".")
    if prefix.startswith("items."):
        prefix = "items.*"
    if prefix == "player.kill_list":
        prefix, key = "player", "kill_list"
    candidates = [(prefix, key), ("*", key)]
    if prefix == "items.*" and key == "name":
        candidates.append(("*", "name"))
    for candidate in candidates:
        if candidate in found:
            return True, found[candidate]
    return False, ""


# --- build ------------------------------------------------------------------------------------

def build(check: bool) -> int:
    constants = parse_constants(TEST.read_text(encoding="utf-8"))
    readers = {"admission": extract(ADMISSION_RS), "observed": extract(OBSERVED_RS)}
    reader_file = {"admission": "admission.rs", "observed": "observed.rs"}
    captured_rows = load_json(CAPTURED)
    captured_paths = {normalize(row["path"]) for row in captured_rows if not row["path"].endswith("{}")}
    previous = {row["path"]: row for row in load_json(READ_PATHS)} if READ_PATHS.exists() else {}

    warnings: list[str] = []
    rows: list[dict] = []

    def make_row(path: str, reader: str, source: str) -> dict:
        old = previous.get(path, {})
        if reader == "never read":
            known, code_range = True, ""
            check_text = "never read by observed; see the note in `use`" if path == "auth.token" else "not read"
        elif reader == "none":
            known, code_range = True, ""
            check_text = "gap: no code reads this path (NOT_READ_YET)"
        else:
            known, code_range = lookup(readers[reader], path)
            check_text = "ok" if known else f"key not read in {reader_file[reader]}"
            if not known:
                warnings.append(f"{path}: listed as {reader} ({source}) but {reader_file[reader]} does not read this key")
        range_text = code_range or old.get("range", "")
        if not range_text and reader not in ("never read", "none"):
            warnings.append(f"{path}: no range from the code and no hand-written range")
        if reader == "none":
            range_text = ""
            use = GAP_USE
        else:
            use = old.get("use") or (OBSERVED_USE if reader == "observed" else "")
        if path in captured_paths:
            seen = "พบ"
        else:
            seen = old.get("captured") or "ไม่พบใน capture 6 บล็อก"
        return {
            "path": path,
            "group": GROUP.get(path.split(".")[0], path.split(".")[0]),
            "reader": reader,
            "source": source,
            "range": range_text,
            "use": use,
            "captured": seen,
            "code_check": check_text,
        }

    for name, reader in (("ADMISSION", "admission"), ("OBSERVED", "observed")):
        for path in constants[name]:
            rows.append(make_row(path, reader, SOURCE_TEST))
    listed = {row["path"] for row in rows} | set(constants["NEVER_READ"])
    for path, old in previous.items():
        if old.get("source") == SOURCE_CODE_ONLY:
            if path in listed:
                warnings.append(f"{path}: now in the test constants; its code-only row was dropped")
                continue
            rows.append(make_row(path, old["reader"], SOURCE_CODE_ONLY))
    for path in constants["NEVER_READ"]:
        rows.append(make_row(path, "never read", SOURCE_TEST))
    for path in constants["NOT_READ_YET"]:
        rows.append(make_row(path, "none", SOURCE_TEST))

    order = list(GROUP)
    rows.sort(key=lambda r: (order.index(r["path"].split(".")[0]) if r["path"].split(".")[0] in order else 99,
                             {"admission": 0, "observed": 1, "never read": 2, "none": 3}[r["reader"]], r["path"]))

    # A path the test lists for a reader whose source does not read the key is reported as not
    # read in the captured-paths file (the warning above names it).
    reader_of = {row["path"]: (row["reader"] if not row["code_check"].startswith("key not read") else "none")
                 for row in rows}

    def captured_reader(raw: str) -> str:
        if raw.endswith("{}"):
            base = raw[:-2] + "."
            kinds = {reader_of[p] for p in reader_of if p.startswith(base) and reader_of[p] not in ("never read", "none")}
            return "admission" if "admission" in kinds else ("observed" if kinds else "none")
        return reader_of.get(normalize(raw), "none")

    gaps = set(constants["NOT_READ_YET"])
    for raw in sorted({normalize(r["path"]) for r in captured_rows if not r["path"].endswith("{}")}):
        if captured_reader(raw) == "none" and raw not in gaps:
            warnings.append(f"{raw}: captured, read by nobody and not on NOT_READ_YET")

    new_captured = []
    for row in captured_rows:
        reader = captured_reader(row["path"])
        read = {"admission": READ, "observed": READ, "never read": NEVER}.get(reader, NOT_READ)
        updated = {k: v for k, v in row.items() if k not in ("read", "reader")}
        updated["read"] = read
        updated["reader"] = reader
        new_captured.append(updated)

    outputs = {READ_PATHS: dump(rows), CAPTURED: dump(new_captured)}
    changed = [p for p, text in outputs.items()
               if not p.exists() or p.read_text(encoding="utf-8") != text]
    for warning in warnings:
        print(f"warning: {warning}")
    if check:
        for path in changed:
            print(f"out of date: {path.relative_to(ROOT).as_posix()}")
        return 1 if changed or warnings else 0
    for path in changed:
        path.write_bytes(outputs[path].encode("utf-8"))
        print(f"wrote {path.relative_to(ROOT).as_posix()}")
    if not changed:
        print("spec_data_regen: files already up to date")
    unread = sorted({normalize(r["path"]) for r in new_captured if r["reader"] == "none"})
    if unread:
        print("captured paths read by nobody (gap): " + ", ".join(unread))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="exit 1 if a file would change or a warning exists")
    return build(parser.parse_args().check)


if __name__ == "__main__":
    sys.exit(main())

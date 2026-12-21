#!/usr/bin/env python3
"""Fold the per-hero ``source`` lists of an enemy-timer cooldown table into one top-level ``sources`` list.

The extractor lists the same game files on every hero row, so a table carried about 130 copies of one list and
weighed ~940 KB. The game-data delivery cap for a numbers file is 256 KiB (``MAX_NUMBERS_BYTES`` in
``crates/kohbor-gamedata``), so such a table could never be delivered. The slim form keeps what the lists said (which
game files the numbers were read from) once, at the top, and drops the repeats. No number changes.

Standard library only; runs under ``python -I -B``. Reads and writes the table files you name, nothing else.

  python -I -B tools/gamedata/slim_cooldown_table.py FILE_OR_DIR ...            # report only
  python -I -B tools/gamedata/slim_cooldown_table.py FILE_OR_DIR ... --write    # rewrite in place
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path


def slim(doc: dict) -> dict:
    """Return the slim form of ``doc``: no per-hero ``source``, one top-level ``sources`` (order of first use)."""
    sources: list[str] = []
    for entry in doc.get("sources") or []:
        if entry not in sources:
            sources.append(entry)
    heroes = []
    for hero in doc.get("heroes") or []:
        row = dict(hero)
        for entry in row.pop("source", None) or []:
            if entry not in sources:
                sources.append(entry)
        heroes.append(row)
    out = dict(doc)
    out["heroes"] = heroes
    if sources:
        out["sources"] = sources
    return out


def dump(doc: dict) -> bytes:
    """The byte form ``curate.py`` writes: indent 1, sorted keys, UTF-8, one trailing newline (LF)."""
    return (json.dumps(doc, ensure_ascii=False, indent=1, sort_keys=True) + "\n").encode("utf-8")


def table_files(paths: list[Path]) -> list[Path]:
    out: list[Path] = []
    for path in paths:
        out.extend(sorted(path.glob("cooldowns-b*.numbers.json")) if path.is_dir() else [path])
    return out


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("paths", nargs="+", type=Path)
    parser.add_argument("--write", action="store_true", help="rewrite the files in place (default: report only)")
    args = parser.parse_args(argv)
    changed = 0
    for path in table_files(args.paths):
        raw = path.read_bytes()
        new = dump(slim(json.loads(raw.decode("utf-8"))))
        state = "already slim" if new == raw else "would change"
        if new != raw and args.write:
            path.write_bytes(new)
            state = "rewritten"
        changed += new != raw
        print(f"{path.name}: {len(raw)} -> {len(new)} bytes ({state})")
    return 0 if args.write or not changed else 1


if __name__ == "__main__":
    raise SystemExit(main())

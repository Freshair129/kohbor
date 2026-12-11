#!/usr/bin/env python3
"""Write the game-data index (``gamedata-index.json``) for the enemy-timer cooldown tables. Standard library only.

  python -I -B tools/gamedata/make_index.py [--tables DIR] [--out FILE] [--check-only]

Default ``--tables`` is the bundled ``apps/desktop/src/assets/game-data/7.42``; default ``--out`` is
``F:/kohbor-coord/datasets/index/gamedata-index.json`` (outside the repository; override with KOHBOR_GAMEDATA_INDEX).
Every table must pass ``check_cooldown_tables.py check`` with no ERROR, or nothing is written.

The index is deterministic (no clock): the same tables and the same previous index give the same bytes. It is NOT
signed: ``signature`` is null and ``signing`` says why (D5: a separate data key that does not exist yet). The client
verification algorithm and the revision rules are specified in
F:/kohbor-coord/design/game-data-pipeline-20261129/PHASE1-COOLDOWN-SLICE.md.

Revision rule (DESIGN 5.2/5.7): ``dataset_rev`` starts at 1 for a build. If the previous index (the ``--out`` file when
it exists) lists the same build with the same sha256, its revision is kept; with a different sha256 the revision is the
previous one plus one and ``supersedes`` names the previous bundle id. A revision never goes down, and a build that
disappears from the tables is kept out of the new index but reported.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check_cooldown_tables as gate  # noqa: E402

REPO = HERE.parents[1]
GAME_DATA_ROOT = REPO / "apps/desktop/src/assets/game-data"
DEFAULT_TABLES = GAME_DATA_ROOT / "7.42"
DEFAULT_OUT = Path(os.environ.get("KOHBOR_GAMEDATA_INDEX", "F:/kohbor-coord/datasets/index/gamedata-index.json"))
INDEX_SCHEMA = "kohbor.gamedata-index/1"
GENERATED_BY = "tools/gamedata/make_index.py (index/1)"
RULES = [
    "Verify bytes == entry.bytes and SHA-256 == entry.sha256 before parsing; reject the whole bundle on any mismatch.",
    "Verify the index signature with the embedded DATA public key (never the updater key) before trusting any entry.",
    "Never accept a lower dataset_rev for a build than the one already held; an equal rev with a different hash is rejected.",
    "Accept or reject a bundle whole; keep the last good bundle; never mix rows from two bundles.",
    "Never fetch or swap a bundle during draft, pregame or a live match (as UPDATE-002).",
    "A bundle whose schema is outside the app's supported range is not read.",
]


def bundle_id(build: int, rev: int) -> str:
    return f"cooldowns-b{build}-r{rev}"


def load_previous(path: Path) -> dict[int, dict]:
    if not path.is_file():
        return {}
    doc = json.loads(path.read_text(encoding="utf-8"))
    if doc.get("schema") != INDEX_SCHEMA:
        raise SystemExit(f"previous index {path} has schema {doc.get('schema')!r}; refusing to derive revisions from it")
    return {e["build"]: e for e in doc.get("entries", [])}


def build_index(tables: Path, previous: dict[int, dict]) -> tuple[dict, list[str]]:
    files = gate.table_files([tables])
    if not files:
        raise SystemExit(f"no cooldown tables in {tables}")
    notes: list[str] = []
    entries = []
    for path in files:
        report = gate.check_table(path)
        if report["errors"]:
            raise SystemExit(f"{path.name} fails the publish gate ({len(report['errors'])} errors); index not written")
        data = path.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        if b"\r\n" in data:
            notes.append(f"{path.name}: CRLF bytes hashed; .gitattributes eol=lf will change them on commit, so this "
                         "entry is valid only for these working-tree bytes (index a clean checkout before shipping)")
        doc = json.loads(data.decode("utf-8"))
        build = report["build"]
        old = previous.get(build)
        if old is None:
            rev, supersedes = 1, None
        elif old["sha256"] == digest:
            rev, supersedes = old["dataset_rev"], old.get("supersedes")
        else:
            rev, supersedes = old["dataset_rev"] + 1, old["bundle_id"]
            notes.append(f"build {build}: content changed, dataset_rev {old['dataset_rev']} -> {rev}")
        try:
            rel = path.resolve().relative_to(GAME_DATA_ROOT.resolve()).as_posix()
        except ValueError:
            rel = path.name
        entries.append({
            "bundle_id": bundle_id(build, rev),
            "build": build,
            "patch": doc.get("patch"),
            "file": rel,
            "sha256": digest,
            "bytes": len(data),
            "line_endings": "crlf" if b"\r\n" in data else "lf",
            "dataset_rev": rev,
            "schema": doc.get("schema"),
            "profile": doc.get("profile"),
            "hero_count": report["hero_count"],
            "known_counts": {k: report["counts"][f"{k}_known"] for k in ("ultimate", "bkb", "tp")},
            "gate_warnings": len(report["warnings"]),
            "min_app_version": None,
            "min_app_version_status": "unknown: no released app version is recorded as reading this table",
            "supersedes": supersedes,
        })
    for build in sorted(set(previous) - {e["build"] for e in entries}):
        notes.append(f"build {build}: in the previous index but no table now (left out; revisions are not reused)")
    index = {
        "schema": INDEX_SCHEMA,
        "generated_by": GENERATED_BY,
        "kind": "enemy-timer-cooldowns",
        "entries": entries,
        "rules": RULES,
        "signature": None,
        "signing": "pending-D5-separate-key",
        "distribution": "not published: rights question Q1 is open; this index is a local review artefact",
    }
    return index, notes


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--tables", type=Path, default=DEFAULT_TABLES)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--check-only", action="store_true", help="print the index; write nothing")
    args = parser.parse_args(argv)
    try:
        repo_out = args.out.resolve().relative_to(REPO.resolve())
    except ValueError:
        repo_out = None
    if repo_out is not None:
        print(f"refusing to write the index inside the repository ({repo_out})", file=sys.stderr)
        return 2
    index, notes = build_index(args.tables, load_previous(args.out))
    text = json.dumps(index, indent=1, ensure_ascii=False) + "\n"
    for note in notes:
        print(f"note: {note}")
    if args.check_only:
        sys.stdout.write(text)
        return 0
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.out} ({len(index['entries'])} entries, sha256 {hashlib.sha256(text.encode('utf-8')).hexdigest()})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

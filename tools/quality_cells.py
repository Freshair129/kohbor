#!/usr/bin/env python3
"""QUALITY-008 cell evidence checker (standard library only; source-class process tooling).

Reads a cell matrix file that lists, per OS/mode/geometry cell, the evidence receipt files bound to it
(receipts follow contracts/evidence.schema.json), and reports per cell how many receipts of each evidence class
exist with each status. It fails on a receipt without a source revision and artifact hash binding.

Rules (QUALITY-008, docs/quality/TEST-PLAN.md TP-13, AGENTS.md "Implementation and evidence"):
- Classes are never converted: a synthetic or source receipt is never counted as native or live.
- Only status PASS counts toward the gate. SKIP, NOT_RUN, INDETERMINATE and FAIL are reported as themselves.
- A receipt without a 40-64 hex source_revision and a 64 hex artifact_sha256 is a binding error and is not counted.
- A cell is SATISFIED only with at least MIN_LIVE bound live PASS receipts AND at least one bound native PASS receipt
  (requirement verification.required_evidence is native and live). Otherwise it is UNSATISFIED (SKIP/INDETERMINATE).

What the requirement does not define is listed in OPEN_QUESTIONS and printed with every report.

Matrix file (proposed here, not a contract): {"schema": "kohbor.quality-cells-matrix/0",
"cells": [{"id": "<cell id>", "receipts": ["<path relative to --root>", ...]}]}

Exit code: 0 all cells SATISFIED and no binding error; 1 binding or input error; 2 gate unsatisfied.
Usage: python tools/quality_cells.py --matrix MATRIX.json [--root DIR] [--json]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

MATRIX_SCHEMA = "kohbor.quality-cells-matrix/0"
MIN_LIVE = 10
CLASSES = ("source", "synthetic", "native", "live", "acoustic", "benchmark")
STATUSES = ("NOT_RUN", "PASS", "FAIL", "SKIP", "INDETERMINATE")
REV_RE = re.compile(r"^[a-f0-9]{40,64}$")
SHA_RE = re.compile(r"^[a-f0-9]{64}$")

OPEN_QUESTIONS = (
    "OPEN QUESTION: the cells (OS/mode/geometry) are not enumerated in the requirement or NFR ('Enumerate the cells before testing'); the matrix file lists them and this tool invents none.",
    "OPEN QUESTION: the receipt schema has no cell field; the matrix file binds receipt to cell. Whether to add one is a contract decision.",
    "OPEN QUESTION: what one 'live session' is is undefined; this tool counts one distinct receipt_id as one session (an assumption).",
    "OPEN QUESTION: whether native evidence must be counted per cell and how many native receipts are required is undefined; this tool requires at least one bound native PASS (DEC-NATIVE-EVIDENCE is open).",
    "OPEN QUESTION: whether a receipt must list QUALITY-008 in requirement_ids is undefined; not checked.",
)


class MatrixError(Exception):
    pass


def _load_matrix(path: Path) -> list[dict]:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise MatrixError(f"cannot read matrix {path}: {exc}") from exc
    if not isinstance(data, dict) or data.get("schema") != MATRIX_SCHEMA or not isinstance(data.get("cells"), list):
        raise MatrixError(f"matrix must be an object with schema {MATRIX_SCHEMA} and a cells list")
    seen = set()
    for c in data["cells"]:
        if (not isinstance(c, dict) or not isinstance(c.get("id"), str) or not c["id"]
                or not isinstance(c.get("receipts"), list) or not all(isinstance(r, str) for r in c["receipts"])):
            raise MatrixError("each cell needs a non-empty string id and a receipts list of paths")
        if c["id"] in seen:
            raise MatrixError(f"duplicate cell id {c['id']}")
        seen.add(c["id"])
    return data["cells"]


def _empty_counts() -> dict:
    return {s.lower(): 0 for s in STATUSES}


def evaluate(matrix_path: Path, root: Path, min_live: int = MIN_LIVE) -> dict:
    cells_out, errors = [], []
    for cell in _load_matrix(Path(matrix_path)):
        classes = {c: _empty_counts() for c in CLASSES}
        ids: set[str] = set()
        for rel in cell["receipts"]:
            where = f"{cell['id']}: {rel}"
            try:
                r = json.loads((Path(root) / rel).read_text(encoding="utf-8"))
            except (OSError, ValueError) as exc:
                errors.append(f"{where}: unreadable receipt ({exc.__class__.__name__})")
                continue
            if not isinstance(r, dict):
                errors.append(f"{where}: receipt is not an object")
                continue
            cls, status = r.get("evidence_class"), r.get("status")
            if cls not in CLASSES or status not in STATUSES:
                errors.append(f"{where}: unknown evidence_class {cls!r} or status {status!r}")
                continue
            rev, sha, rid = r.get("source_revision"), r.get("artifact_sha256"), r.get("receipt_id")
            if not (isinstance(rev, str) and REV_RE.match(rev)) or not (isinstance(sha, str) and SHA_RE.match(sha)):
                errors.append(f"{where}: missing or malformed source_revision/artifact_sha256 binding ({cls} {status})")
                continue
            if not isinstance(rid, str) or not rid:
                errors.append(f"{where}: missing receipt_id")
                continue
            if rid in ids:
                continue
            ids.add(rid)
            classes[cls][status.lower()] += 1
        ok = classes["live"]["pass"] >= min_live and classes["native"]["pass"] >= 1
        cells_out.append({"id": cell["id"], "classes": classes, "gate": "SATISFIED" if ok else "UNSATISFIED"})
    satisfied = bool(cells_out) and not errors and all(c["gate"] == "SATISFIED" for c in cells_out)
    return {"min_live": min_live, "cells": cells_out, "binding_errors": errors, "satisfied": satisfied}


def render(rep: dict) -> str:
    lines = [f"QUALITY-008 cell evidence (gate: >= {rep['min_live']} live PASS and >= 1 native PASS per cell; one receipt_id = one session, assumption)"]
    for c in rep["cells"]:
        parts = []
        for cls, n in c["classes"].items():
            if any(n.values()):
                parts.append(cls + "[" + " ".join(f"{k}={v}" for k, v in n.items() if v) + "]")
        lines.append(f"- {c['id']}: {c['gate']} " + (" ".join(parts) or "no bound receipts (SKIP/INDETERMINATE)"))
    if not rep["cells"]:
        lines.append("- no cells listed: gate UNSATISFIED")
    for e in rep["binding_errors"]:
        lines.append(f"ERROR {e}")
    lines.append("RESULT: " + ("SATISFIED" if rep["satisfied"] else "UNSATISFIED" if not rep["binding_errors"] else "BINDING/INPUT ERRORS"))
    lines.extend(OPEN_QUESTIONS)
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="QUALITY-008 cell evidence checker")
    ap.add_argument("--matrix", required=True, type=Path)
    ap.add_argument("--root", type=Path, default=Path.cwd(), help="receipt paths are relative to this directory")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args(argv)
    try:
        rep = evaluate(a.matrix, a.root)
    except MatrixError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    sys.stdout.write(json.dumps(rep, indent=1) + "\n" if a.json else render(rep))
    if rep["binding_errors"]:
        return 1
    return 0 if rep["satisfied"] else 2


if __name__ == "__main__":
    sys.exit(main())

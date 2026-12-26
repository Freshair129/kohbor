#!/usr/bin/env python3
"""Check the work files, procedures, loops, delivery rows and test queue of the coordination ledger (part of CHK-6).

REPORT-ONLY by default: one line per problem, then a count, exit 0. ``--enforce`` exits 1 on a problem. It reads
files only. It is not part of the gate: the Manager runs it before a build round and at the weekly review.

It checks the form of the files, not their truth: an ``approved_by`` text, a written cause or a success criterion is
not verified.

Usage:
  python -I tools/check_workflow.py [--coord DIR] [--enforce]
  (ledger: --coord, else KOHBOR_COORD_DIR, else F:\\kohbor-coord)
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

STATUSES = ("planned", "in-progress", "blocked", "in-test", "accepted", "merged", "dropped")
NOT_WORK_FILES = {"DELIVERY.md", "IMPROVEMENTS.md"}
STATE_KEYS = ("done", "doing", "next", "verify", "watch-out", "open")
CAUSE_KEYS = ("Symptom", "Cause + evidence", "Why not caught earlier")
NOT_STARTED = ("planned", "dropped")
TASK_ID = re.compile(r"\bT-\d{6}-[0-9a-f]{4}\b")
CAUSE_PLACEHOLDER = "(confirmed | hypothesis = do not fix yet) or RCA link"


def scalar(value: str) -> str:
    """A front-matter value without its quotes and its trailing ``# comment``."""
    value = value.strip()
    quoted = re.match(r"""(["'])(.*?)\1[ \t]*(?:#.*)?$""", value)
    if quoted:
        return quoted.group(2)
    return re.sub(r"(^|[ \t])#.*$", "", value).strip()


def read_doc(path: Path) -> tuple[dict[str, str], dict[str, str]]:
    """(top-level front-matter scalars, ``## `` sections by heading). Accepts a BOM and CRLF line ends."""
    lines = path.read_text(encoding="utf-8-sig").splitlines()
    front: dict[str, str] = {}
    if lines and lines[0].strip() == "---":
        for number, line in enumerate(lines[1:], 1):
            if line.strip() == "---":
                lines = lines[number + 1:]
                break
            found = re.match(r"([A-Za-z_][\w-]*):(.*)$", line)
            if found:
                front[found.group(1)] = scalar(found.group(2))
    sections: dict[str, list[str]] = {}
    current = None
    for line in lines:
        if line.startswith("## "):
            current = sections.setdefault(line[3:].strip(), [])
        elif current is not None:
            current.append(line)
    return front, {heading: "\n".join(body).strip() for heading, body in sections.items()}


def field(section: str, key: str, keys: tuple[str, ...]) -> str | None:
    """The text after ``key:``, including the lines below it up to the next known key; None without the key."""
    found: list[str] | None = None
    for line in section.splitlines():
        label = next((k for k in keys if re.match(rf"(?:- )?{re.escape(k)}:", line)), None)
        if label == key:
            found = [line.partition(":")[2]]
        elif label is not None:
            if found is not None:
                break
        elif found is not None:
            found.append(line)
    return None if found is None else "\n".join(found).strip()


def cause_confirmed(section: str) -> bool:
    text = field(section, "Cause + evidence", CAUSE_KEYS)
    text = (section if text is None else text).replace(CAUSE_PLACEHOLDER, "").strip()
    if re.search(r"\brca\b", text, re.IGNORECASE) and re.search(r"\.md\b", text):
        return True
    return bool(re.search(r"(?<!not )(?<!not yet )\bconfirmed\b", text, re.IGNORECASE))


def documents(folder: Path, problems: list[str]):
    """(name, front, sections) of each readable markdown file; an unreadable one becomes a problem."""
    for path in sorted(folder.glob("*.md")):
        name = f"{folder.name}/{path.name}"
        if folder.name == "work" and path.name in NOT_WORK_FILES:
            continue
        try:
            front, sections = read_doc(path)
        except (OSError, UnicodeError) as error:
            problems.append(f"{name}: cannot read ({type(error).__name__})")
            continue
        yield path, name, front, sections


def check_work_files(coord: Path) -> list[str]:
    problems: list[str] = []
    for path, name, front, sections in documents(coord / "work", problems):
        status = front.get("status", "")
        state = sections.get("STATE", "")
        if front.get("id") != path.stem:
            problems.append(f"{name}: id does not match the file name (id {front.get('id')!r})")
        if status not in STATUSES:
            problems.append(f"{name}: unknown status {status!r}")
        if status in ("in-progress", "in-test") and not field(state, "next", STATE_KEYS):
            problems.append(f"{name}: no next step in STATE (status {status})")
        if status in ("blocked", "dropped") and not field(state, "open", STATE_KEYS):
            problems.append(f"{name}: no reason for {status} after 'open:' in STATE")
        defect = re.search(r"\bTYPE:\s*defect\b", sections.get("ROUTE", ""))
        if defect and status in ("in-test", "accepted", "merged") and not cause_confirmed(sections.get("CAUSE", "")):
            problems.append(f"{name}: cause not confirmed (defect with status {status})")
    return problems


def check_procedures(coord: Path) -> list[str]:
    problems: list[str] = []
    seen: dict[str, str] = {}
    for _, name, front, _ in documents(coord / "procedures", problems):
        if front.get("status") == "active" and front.get("approved_by", "") in ("", "none"):
            problems.append(f"{name}: active without approval (approved_by is empty or none)")
        doc_id = front.get("doc_id")
        if doc_id in seen:
            problems.append(f"{name}: duplicate doc_id {doc_id} (also in {seen[doc_id]})")
        elif doc_id:
            seen[doc_id] = name
    return problems


def check_loops(coord: Path) -> list[str]:
    """Loop files name the procedures and loops they run, in order, in a one-line ``uses: [A, B]``."""
    problems: list[str] = []
    status: dict[str, str] = {}
    loops: dict[str, tuple[str, list[str]]] = {}
    for _, name, front, _ in documents(coord / "procedures", []):  # unreadable files: check_procedures reports them
        doc_id = front.get("doc_id", "")
        status[doc_id] = front.get("status", "")
        if doc_id.startswith("LOOP-"):
            loops[doc_id] = (name, re.findall(r"[A-Z][A-Z0-9-]+", front.get("uses", "")))
    for doc_id, (name, uses) in loops.items():
        if not uses:
            problems.append(f"{name}: names nothing in 'uses'")
        for target in uses:
            if target not in status:
                problems.append(f"{name}: uses unknown {target}")
            elif status[doc_id] == "active" and status[target] != "active":
                problems.append(f"{name}: active but uses {target}, which is {status[target] or 'without status'}")

    done: set[str] = set()

    def walk(doc_id: str, trail: list[str]) -> None:
        if doc_id in trail:
            cycle = [*trail[trail.index(doc_id):], doc_id]
            problems.append(f"{loops[doc_id][0]}: loops use each other: {' -> '.join(cycle)}")
        elif doc_id not in done:
            for target in dict.fromkeys(loops[doc_id][1]):
                if target in loops:
                    walk(target, [*trail, doc_id])
            done.add(doc_id)

    for doc_id in loops:
        walk(doc_id, [])
    return problems


def labelled(section: str, label: str) -> str:
    """The text after ``**label:**`` or ``**label** (...):`` in a delivery row, up to the next bold label."""
    found = re.search(rf"\*\*{re.escape(label)}(?::\*\*|\*\*[^:\n]*:)(.*?)(?=\*\*[^*\n]+\*\*|\Z)", section, re.DOTALL)
    return re.sub(r"[\s/-]+\Z", "", found.group(1)).strip() if found else ""


def check_delivery(coord: Path) -> list[str]:
    path = coord / "work" / "DELIVERY.md"
    if not path.is_file():
        return []
    try:
        _, sections = read_doc(path)
    except (OSError, UnicodeError) as error:
        return [f"work/{path.name}: cannot read ({type(error).__name__})"]
    problems: list[str] = []
    status = {file.stem: front.get("status", "") for file, _, front, _ in documents(coord / "work", [])}
    for heading, section in sections.items():
        if not heading.startswith("F-"):
            continue
        row = f"work/{path.name}: {heading.split()[0]}"
        started = False
        for task in dict.fromkeys(TASK_ID.findall(labelled(section, "Task"))):
            if task not in status:
                problems.append(f"{row}: {task} has no work file")
            elif status[task] not in NOT_STARTED:
                started = True
        for label, words in (("SC", "SC"), ("Exit gate", "exit gate")):
            value = labelled(section, label)
            if started and (not value or value.startswith("ยังไม่กำหนด")):
                problems.append(f"{row} has started work but no {words}")
    return problems


def check_queue(coord: Path) -> list[str]:
    """Each Task in-test has exactly one tester handoff with a ``- Task: <id>`` line. Combined sheets do not count."""
    problems: list[str] = []
    handoffs: dict[str, int] = {}
    for path in sorted((coord / "handoffs").glob("*-tester-handoff-*.md")):
        try:
            lines = path.read_text(encoding="utf-8-sig").splitlines()
        except (OSError, UnicodeError) as error:
            problems.append(f"handoffs/{path.name}: cannot read ({type(error).__name__})")
            continue
        for task in {task for line in lines if line.startswith("- Task:") for task in TASK_ID.findall(line)}:
            handoffs[task] = handoffs.get(task, 0) + 1
    for path, name, front, _ in documents(coord / "work", []):
        count = handoffs.get(path.stem, 0)
        if front.get("status") == "in-test" and count != 1:
            found = f"has {count} tester handoffs" if count else "is in-test without a tester handoff"
            problems.append(f"{name}: {path.stem} {found}")
    return problems


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--coord", type=Path, default=None, help="coordination ledger folder")
    parser.add_argument("--enforce", action="store_true", help="exit 1 on any problem")
    options = parser.parse_args(argv)
    coord = options.coord or Path(os.environ.get("KOHBOR_COORD_DIR") or "F:/kohbor-coord")
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="replace")  # a Thai value must not crash a cp1252 console
    if not (coord / "work").is_dir() and not (coord / "procedures").is_dir():
        print(f"check_workflow: NOT_RUN: no work/ or procedures/ folder under {coord}")
        return 0
    problems = [
        problem
        for check in (check_work_files, check_procedures, check_loops, check_delivery, check_queue)
        for problem in check(coord)
    ]
    for problem in problems:
        print("PROBLEM " + problem)
    works = sum(1 for path in (coord / "work").glob("*.md") if path.name not in NOT_WORK_FILES)
    procedures = sum(1 for _ in (coord / "procedures").glob("*.md"))
    print(f"check_workflow: {len(problems)} problem(s) in {works} work file(s), {procedures} procedure(s)")
    return 1 if problems and options.enforce else 0


if __name__ == "__main__":
    sys.exit(main())

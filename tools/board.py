#!/usr/bin/env python3
"""Write a read-only board of the work in flight: branches, who claimed them, and where they collide.

Sources: git (branches, worktrees), the coordination claims, and open pull requests through ``gh``.
Conflicts are forecast with ``git merge-tree``; its temporary objects go to a scratch folder, so the
repository is not written. Nothing is changed anywhere except the ``--out`` file.
"""

from __future__ import annotations

import argparse
import datetime as dt
import itertools
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path


# Refreshed on main only (tools/update_manifest.py): listed once in the notes, not for every pair.
GENERATED = "package-manifest.json"


def run(args: list[str], cwd: Path, env: dict[str, str] | None = None) -> tuple[int, str]:
    try:
        done = subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True,
                              encoding="utf-8", errors="replace", check=False)
    except OSError:
        return 127, ""
    return done.returncode, done.stdout


def git(repo: Path, *args: str, env: dict[str, str] | None = None) -> str:
    code, out = run(["git", "-c", "core.quotePath=false", *args], repo, env)
    if code != 0:
        raise RuntimeError(f"git {' '.join(args)} failed")
    return out


def main_ref(repo: Path) -> str:
    return "origin/main" if run(["git", "rev-parse", "-q", "--verify", "origin/main"], repo)[0] == 0 else "main"


def branches(repo: Path, base: str) -> dict[str, tuple[str, int]]:
    """name -> (ref, last commit time) for every branch with commits main does not have."""
    out = git(repo, "for-each-ref", f"--no-merged={base}", "--format=%(refname)%09%(committerdate:unix)",
              "refs/heads", "refs/remotes/origin")
    found: dict[str, tuple[str, int]] = {}
    for line in out.splitlines():
        ref, stamp = line.split("\t")
        if ref.startswith("refs/heads/"):
            found[ref[len("refs/heads/"):]] = (ref, int(stamp))
        else:
            name = ref[len("refs/remotes/origin/"):]
            if name != "HEAD":
                found.setdefault(name, (ref, int(stamp)))
    found.pop("main", None)
    return found


def active_claims(coord: Path) -> tuple[list[dict], list[str]]:
    claims, unreadable = [], []
    for path in sorted((coord / "claims").glob("*.json")):
        try:
            record = json.loads(path.read_text(encoding="utf-8-sig"))
        except (OSError, ValueError):
            unreadable.append(path.name)
            continue
        if isinstance(record, dict) and str(record.get("status", "")).lower() == "active":
            claims.append(record)
    return claims, unreadable


def open_pulls(repo: Path) -> dict[str, int] | None:
    code, out = run(["gh", "pr", "list", "--state", "open", "--limit", "200",
                     "--json", "number,headRefName"], repo)
    if code != 0:
        return None
    return {p["headRefName"]: p["number"] for p in json.loads(out)}


def worktrees(repo: Path) -> list[tuple[str, str]]:
    found, path = [], ""
    for line in git(repo, "worktree", "list", "--porcelain").splitlines():
        if line.startswith("worktree "):
            path = line[len("worktree "):]
        elif line.startswith("branch refs/heads/"):
            found.append((path, line[len("branch refs/heads/"):]))
    return found


def conflicts(repo: Path, left: str, right: str, env: dict[str, str]) -> list[str]:
    code, out = run(["git", "-c", "core.quotePath=false", "merge-tree", "--write-tree", "--name-only",
                     "--no-messages", left, right], repo, env)
    if code == 0:
        return []
    if code == 1:
        return [line for line in out.splitlines()[1:] if line]
    return ["(git could not merge these)"]


def who(claims: list[dict], branch: str) -> str:
    holders = []
    for claim in claims:
        if claim.get("branch") != branch:
            continue
        session = claim.get("session")
        name = session.get("name") if isinstance(session, dict) else session
        holders.append(f"{name} ({claim.get('domain')}: {claim.get('task')})")
    return "; ".join(holders) or "no claim"


def short(files: list[str], limit: int = 6) -> str:
    more = f" (+{len(files) - limit} more)" if len(files) > limit else ""
    return ", ".join(files[:limit]) + more


def bullets(lines: list[str]) -> str:
    return "\n".join(f"- {line}" for line in lines) if lines else "- none"


def build(repo: Path, coord: Path, days: float, github: bool) -> str:
    base = main_ref(repo)
    claims, unreadable = active_claims(coord)
    pulls = open_pulls(repo) if github else {}
    claimed = {c.get("branch") for c in claims}
    cutoff = time.time() - days * 86400
    unmerged = branches(repo, base)
    lanes = {name: ref for name, (ref, _) in unmerged.items() if name in claimed or name in (pulls or {})}
    loose = sorted(name for name, (_, stamp) in unmerged.items() if name not in lanes and stamp >= cutoff)
    files = {name: set(git(repo, "diff", "--name-only", f"{base}...{ref}").splitlines())
             for name, ref in lanes.items()}
    carriers = sorted(name for name in files if GENERATED in files[name])
    for name in carriers:
        files[name].discard(GENERATED)

    in_flight = [f"{name} | {len(files[name])} files | "
                 f"{'PR ' + str(pulls[name]) if pulls and name in pulls else 'no PR'} | {who(claims, name)}"
                 for name in sorted(lanes)]

    same, forecast = [], []
    objects = Path(git(repo, "rev-parse", "--path-format=absolute", "--git-path", "objects").strip())
    scratch = tempfile.mkdtemp(prefix="kohbor-board-objects-")
    env = dict(os.environ, GIT_OBJECT_DIRECTORY=scratch, GIT_ALTERNATE_OBJECT_DIRECTORIES=str(objects))
    try:
        for name in sorted(lanes):
            clash = [f for f in conflicts(repo, base, lanes[name], env) if f != GENERATED]
            if clash:
                forecast.append(f"main + {name}: {short(clash)}")
        for left, right in itertools.combinations(sorted(lanes), 2):
            both = sorted(files[left] & files[right])
            if not both:
                continue
            same.append(f"{left} + {right}: {short(both)}")
            clash = [f for f in conflicts(repo, lanes[left], lanes[right], env) if f != GENERATED]
            if clash:
                forecast.append(f"{left} + {right}: {short(clash)}")
    finally:
        shutil.rmtree(scratch, ignore_errors=True)

    unclaimed = [f"{branch} at {path}" for path, branch in worktrees(repo)
                 if branch != "main" and branch not in claimed]
    stray = [f"{c.get('domain')}: {c.get('task')} (branch {c.get('branch')})"
             for c in claims if c.get("branch") not in lanes]

    notes = []
    if carriers:
        notes.append(f"{len(carriers)} branches still change {GENERATED}: {short(carriers)}")
    if pulls is None:
        notes.append("open pull requests could not be read (gh)")
    if unreadable:
        notes.append(f"unreadable claim files: {short(unreadable)}")
    head = git(repo, "rev-parse", "--short", base).strip()
    stamp = dt.datetime.now().astimezone().isoformat(timespec="minutes")
    return (
        f"# Board\n\nGenerated {stamp} from {base} {head}. A forecast, not a lock: run it again before relying on it.\n"
        "Lanes: branches with an active claim or an open pull request. Only lanes are compared.\n"
        f"\n## Work in flight\n{bullets(in_flight)}\n"
        f"\n## Same files\n{bullets(same)}\n"
        f"\n## Conflict forecast\n{bullets(forecast)}\n"
        f"\n## Recent branches with no claim and no pull request\n{bullets(loose)}\n"
        f"Committed in the last {days:g} days; they may be finished work.\n"
        f"\n## Worktrees without an active claim\n{bullets(unclaimed)}\n"
        f"\n## Active claims with no open branch\n{bullets(stray)}\n"
        f"\n## Notes\n{bullets(notes)}\n"
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--coord", type=Path,
                        default=Path(os.environ.get("KOHBOR_COORD_DIR") or r"F:\kohbor-coord"))
    parser.add_argument("--days", type=float, default=2, help="also list unheld branches committed this recently")
    parser.add_argument("--no-github", action="store_true", help="do not ask gh for open pull requests")
    parser.add_argument("--out", type=Path, help="write the board here instead of printing it")
    args = parser.parse_args()
    if not (args.coord / "claims").is_dir():
        print(f"board: no claims folder under {args.coord}", file=sys.stderr)
        return 2
    try:
        text = build(args.repo.resolve(), args.coord, args.days, not args.no_github)
    except RuntimeError as exc:
        print(f"board: {exc}", file=sys.stderr)
        return 2
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8", newline="\n")
        print(f"board written to {args.out}")
    else:
        sys.stdout.reconfigure(encoding="utf-8")
        print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

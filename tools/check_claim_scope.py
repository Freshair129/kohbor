#!/usr/bin/env python3
"""Report whether the changed paths of a branch stay inside the write areas of its claim(s).

REPORT-ONLY by default (exit 0): making this a gate failure is reserved for the owner. ``--enforce`` exits 1 when a
changed path is outside every claimed write area, or when the branch has no active claim. Reads only: it runs
``git diff --name-only`` and ``git status --porcelain`` with ``--no-optional-locks`` and reads claim files.

Usage: ``python tools/check_claim_scope.py [--repo DIR] [--coord DIR] [--base REF] [--claim FILE ...] [--include-done] [--enforce] [--json]``
       ``python tools/check_claim_scope.py --brief FILE``   (a worker's uncommitted changes against the SCOPE of its brief; exit 1 on a path outside)

- Changed paths = commits on HEAD that are not on the base, plus uncommitted and untracked changes (read with ``-z``). The
  base is ``--base``, else ``KOHBOR_SCOPE_BASE``, else the ``base_commit`` of the earliest claim that has one, else ``main``
  (or ``origin/main``). A closed (``done``) claim counts only with ``--include-done`` and only while the tree is clean and HEAD is its ``last_commit``;
  otherwise it is reported as WORK AFTER CLOSE and covers nothing. A claim that covers the whole checkout makes the check vacuous and says so.
- A path that came with a merge of main is not this branch's work: with the claim's own base, a committed path is left out when HEAD has exactly
  what origin/main has at the merge base. A path changed in the merge, later, or in the working tree still counts (owner, 2026-12-27, board A-11).
- Claims = ``--claim`` files, or every claim file in the coordination ledger whose ``status`` is ``active`` (or ``done``
  when ``--include-done``) and whose ``branch`` is the current branch.
- A ``write_area`` entry counts as a pattern when it looks like a repository path or glob (``**``, ``*``, ``{a,b}``);
  the text after `` (`` is a comment. An entry that names the whole checkout (the repository root) matches everything.
  Other entries are listed as "not a path pattern" and ignored.
- Shared integration files are always allowed (docs/delivery/AGENT-WORKFLOW.md section 9.1 item 6).

Tags (Stage 0 of the progress chase, tools/tagpool.py): every run also reports T1 an active claim on the branch has no valid tag,
T2 a claim has a tag that is not in the pool, T3 the branch changes non-shared paths but no claim on it has a valid tag, and T4 a
tags_done evidence file is missing or its hash differs. They are REPORT-ONLY like the rest and fail only under ``--enforce`` (the
sprint-exit gate). A tag is never compared with the write area: tags say what the work serves, the write area says where it writes.

Enforced part (owner decision of 2026-12-12, scope E2): a claim opened by ``claim.py open`` since E1 carries ``holder.registry_checked: true``
(it is "marked"). For marked claims of the current branch ONLY, the run FAILS (exit 1) without ``--enforce`` on: a changed path outside the write
areas of the marked claims (an unmarked or hand-written ``**`` claim on the same branch does not widen them, and the diff base is taken from the
marked claims); work after a marked claim was closed (the tree is dirty or HEAD is not its ``last_commit``), always, not only with
``--include-done``, unless another marked claim on the branch is still active and covers it (on ``main`` this is a NOTE, not a
failure: the branch is shared and every merge moves HEAD, so a claim closed there cannot say whose later work it sees; owner
instruction of 2026-12-23); and a crash of this tool while the branch has a
marked claim in the ledger. Claims without the marker stay report-only. The marker, not a date, decides; ``--sprint-exit`` is not involved. A missing
ledger or claims folder prints a PROBLEM line every time but does not fail the everyday gate (a fresh clone passes). Hand-edited claim JSON, a removed
marker and a marked ``**`` write area are not blocked (advisory by design); the last one is reported as vacuous.

Source-class evidence about process only.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import tagpool  # noqa: E402

SHARED = [
    "package-manifest.json",
    "docs/requirements/RTM.csv",
    "docs/requirements/SRS.md",
    "acceptance/spec-validation.json",
    "acceptance/scenarios.feature",
    "docs/INDEX.md",
    "docs/governance/CHANGELOG.md",
]
BS = chr(92)
SHARED_BRANCH = "main"


def git(repo: Path, *args: str) -> str | None:
    try:
        done = subprocess.run(["git", "--no-optional-locks", *args], cwd=repo, capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
    except OSError:
        return None
    return done.stdout if done.returncode == 0 else None


def lenient_json(path: Path):
    try:
        text = path.read_text(encoding="utf-8-sig")
    except OSError:
        return None
    for candidate in (text, text.replace(BS, BS + BS)):
        try:
            return json.loads(candidate)
        except ValueError:
            continue
    return None


def expand_braces(pattern: str) -> list[str]:
    m = re.search(r"\{([^{}]*)\}", pattern)
    if not m:
        return [pattern]
    out: list[str] = []
    for part in m.group(1).split(","):
        out += expand_braces(pattern[:m.start()] + part.strip() + pattern[m.end():])
    return out


def glob_to_regex(pattern: str) -> re.Pattern:
    pattern = pattern.strip().replace(BS, "/")
    while pattern.startswith("./"):
        pattern = pattern[2:]
    pattern = pattern.rstrip("/")
    i, out = 0, ""
    while i < len(pattern):
        if pattern.startswith("**/", i):
            out += "(?:.*/)?"
            i += 3
        elif pattern.startswith("**", i):
            out += ".*"
            i += 2
        elif pattern[i] == "*":
            out += "[^/]*"
            i += 1
        else:
            out += re.escape(pattern[i])
            i += 1
    # a pattern without a glob also covers everything below it when it names a folder
    return re.compile("^" + out + "(?:/.*)?$" if "*" not in pattern else "^" + out + "$", re.I if os.name == "nt" else 0)


PROSE_WORDS = re.compile(r"\b(the|for|and|except|of|with|to|a|an|or|in|on|above|below|tests?)\b", re.I)
MATCH_ALL = {"**", "**/*", "*", "**/**", "./**", "."}


def looks_like_path(entry: str) -> bool:
    """A repository path or glob (any Unicode, spaces and apostrophes allowed), as opposed to a prose entry."""
    if not entry or entry != entry.strip() or re.search(r'[()<>|"?;:]', entry) or entry.lower().startswith("git "):
        return False
    if " " in entry and PROSE_WORDS.search(entry) and not re.search(r"[/\\*]", entry):
        return False
    if " " in entry and PROSE_WORDS.search(entry):
        return False
    if re.search(r"[\\/*]", entry):
        return True
    return bool(re.search(r"\.[^\s.]{1,8}$", entry))


def patterns_from_claim(claim: dict, repo_roots: list[str]) -> tuple[list[str], list[str], bool]:
    """Return (path patterns, ignored entries, whole_checkout)."""
    patterns: list[str] = []
    ignored: list[str] = []
    whole = False
    area = claim.get("write_area", [])
    for raw in area if isinstance(area, list) else [area]:
        entry = str(raw).split(" (", 1)[0].strip().strip("`")
        norm = os.path.normcase(os.path.normpath(entry.replace("/", os.sep))) if entry else ""
        if norm and norm in repo_roots:
            whole = True
            continue
        absolute = re.match(r"^[A-Za-z]:[\\/]", entry) or entry.startswith("/")
        if absolute:
            inside = next((root for root in repo_roots if norm.startswith(root + os.sep)), None)
            if inside:
                patterns.append(norm[len(inside) + 1:].replace(os.sep, "/"))
            else:
                ignored.append(str(raw))
            continue
        if entry.replace(BS, "/").lstrip("./") in MATCH_ALL or entry in MATCH_ALL:
            whole = True  # a match-all glob covers everything: the check is vacuous
            continue
        if looks_like_path(entry):
            patterns += expand_braces(entry)
        else:
            ignored.append(str(raw))
    return patterns, ignored, whole


def nul_list(text: str | None) -> list[str]:
    return [p for p in (text or "").split("\0") if p]


def status_paths(repo: Path) -> tuple[list[str], bool]:
    """Uncommitted and untracked paths, read with -z so spaces, quotes and Thai names survive. Returns (paths, clean)."""
    out = git(repo, "status", "--porcelain=v1", "-z", "--untracked-files=all")
    if out is None:
        raise RuntimeError("git status failed: the working tree cannot be read, so the scope cannot be checked")
    entries = nul_list(out)
    paths: list[str] = []
    i = 0
    while i < len(entries):
        entry = entries[i]
        xy, path = entry[:2], entry[3:]
        paths.append(path)
        if "R" in xy or "C" in xy:  # a rename or copy record is followed by the original path
            i += 1
            if "R" in xy and i < len(entries):  # a rename removes the original: both ends changed; a copy leaves it alone
                paths.append(entries[i])
        i += 1
    return paths, not entries


def changed_paths(repo: Path, bases: "str | list[str] | None") -> tuple[list[str], str, bool]:
    paths: set[str] = set()
    used = "working tree only"
    base_list = [bases] if isinstance(bases, str) else list(bases or [])
    for base in base_list:  # the union of every base's diff: an override can add coverage, never remove it
        out = git(repo, "diff", "--name-only", "--no-renames", "-z", f"{base}...HEAD")  # --no-renames: both ends of a rename are listed
        if out is None:
            raise RuntimeError(f"git diff against base {base!r} failed: the committed changes cannot be read, so the scope cannot be checked")
        paths.update(nul_list(out))
    if base_list:
        used = f"{' + '.join(base_list)}...HEAD plus the working tree"
    status, clean = status_paths(repo)
    paths.update(status)
    return sorted(paths), used, clean


def came_from_main(repo: Path, base: str) -> set[str]:
    """Committed paths since the claim base that this branch did not change: at HEAD they are exactly what origin/main has at the merge base.

    Only the published origin/main counts (a local main can hold unpublished work), only when the claim base is part of it, and not when HEAD itself
    is already on it: there nothing would be left to check.
    """
    upstream = (git(repo, "rev-parse", "--verify", "--quiet", "refs/remotes/origin/main^{commit}") or "").strip()
    merge_base = (git(repo, "merge-base", "HEAD", upstream) or "").strip() if upstream else ""
    head = (git(repo, "rev-parse", "HEAD") or "").strip()
    if not merge_base or merge_base == head or git(repo, "merge-base", "--is-ancestor", base, merge_base) is None:
        return set()
    since_base = git(repo, "diff", "--name-only", "--no-renames", "-z", f"{base}...HEAD")
    own = git(repo, "diff", "--name-only", "--no-renames", "-z", merge_base, "HEAD")
    if since_base is None or own is None:
        return set()  # excuse nothing when the comparison cannot be read
    return set(nul_list(since_base)) - set(nul_list(own)) - set(status_paths(repo)[0])


def parse_brief_lines(text: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in text.splitlines():
        m = re.match(r"^([A-Z][A-Z_]+):[ \t]*(.*)$", line)
        if m and m.group(1) not in out:
            out[m.group(1)] = m.group(2).strip()
    return out


def split_outside_braces(text: str) -> list[str]:
    parts, depth, cur = [], 0, ""
    for ch in text:
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth = max(0, depth - 1)
        if ch == "," and depth == 0:
            parts.append(cur.strip())
            cur = ""
        else:
            cur += ch
    parts.append(cur.strip())
    return [p for p in parts if p]


def run_brief(opts) -> dict:
    """Check the working tree of a worker against the SCOPE of its brief. Uncommitted work only: workers do not commit."""
    repo = opts.repo.resolve()
    brief = parse_brief_lines(opts.brief.read_text(encoding="utf-8-sig"))
    raw_scope = brief.get("SCOPE", "").strip()
    explicit_none = bool(re.match(r"(?i)^(none|n/a|-)\b", raw_scope))
    scope = [] if explicit_none else split_outside_braces(raw_scope)
    patterns, ignored, whole = patterns_from_claim({"write_area": scope}, [])
    regexes = [glob_to_regex(p) for p in patterns]
    paths, clean = status_paths(repo)
    inside, outside = [], []
    for path in sorted(set(paths)):
        (inside if whole or any(r.match(path) for r in regexes) else outside).append(path)
    return {"mode_brief": True, "task": brief.get("TASK_ID", "?"), "scope_patterns": patterns, "ignored_entries": ignored, "changed": len(inside) + len(outside),
            "inside": inside, "outside": outside, "explicit_no_write_scope": explicit_none, "no_scope": not patterns and not whole and not explicit_none}


def is_marked(claim: dict) -> bool:
    """A claim opened by claim.py with the registry check (E1) carries holder.registry_checked: its scope breaches fail the run."""
    return isinstance(claim.get("holder"), dict) and claim["holder"].get("registry_checked") is True


def marked_claims_on_branch(repo: Path, coord: Path | None) -> list[str]:
    """Names of the marked claims of the checked-out branch in the ledger (the crash path uses it: a crash must fail when this is not empty)."""
    try:
        if coord is None or not (coord / "claims").is_dir():
            return []
        branch = (git(repo.resolve(), "rev-parse", "--abbrev-ref", "HEAD") or "").strip()
        out = []
        for f in sorted((coord / "claims").glob("*.json")):
            data = lenient_json(f)
            if isinstance(data, dict) and data.get("branch") == branch and is_marked(data) and data.get("status") in ("active", "done"):
                out.append(f.name)
        return out
    except Exception:
        return []


def run(opts) -> dict:
    repo = opts.repo.resolve()
    top = (git(repo, "rev-parse", "--show-toplevel") or str(repo)).strip()
    roots = {os.path.normcase(os.path.normpath(top))}
    for line in (git(repo, "worktree", "list", "--porcelain") or "").splitlines():
        if line.startswith("worktree "):
            roots.add(os.path.normcase(os.path.normpath(line[9:].strip())))
    branch = (git(repo, "rev-parse", "--abbrev-ref", "HEAD") or "").strip()
    head = (git(repo, "rev-parse", "--short", "HEAD") or "").strip()
    _, clean = status_paths(repo)
    claims: list[tuple[str, dict]] = []
    work_after_close: list[str] = []
    branch_mismatch: list[str] = []
    candidates: list[tuple[str, dict, bool]] = []  # (file name, claim, explicitly given)
    if opts.claim:
        for f in opts.claim:
            data = lenient_json(f)
            if isinstance(data, dict):
                candidates.append((f.name, data, True))
    elif opts.coord and (opts.coord / "claims").is_dir():
        for f in sorted((opts.coord / "claims").glob("*.json")):
            data = lenient_json(f)
            if isinstance(data, dict):
                candidates.append((f.name, data, False))
    wanted = {"active", "done"} if opts.include_done else {"active"}
    head_full = (git(repo, "rev-parse", "HEAD") or "").strip()
    # E2 verdict set: marked claims of this branch only. A closed one is always looked at (close-then-keep-working), whatever --include-done says.
    marked_valid: list[tuple[str, dict]] = []
    marked_after_close: list[str] = []
    marked_any: list[str] = []
    for name, data, _ in candidates:
        if not is_marked(data) or data.get("branch") != branch or data.get("status") not in ("active", "done"):
            continue
        marked_any.append(name)
        if data.get("status") == "active":
            marked_valid.append((name, data))
            continue
        last = str(data.get("last_commit") or "")
        last_full = (git(repo, "rev-parse", "--verify", "--quiet", f"{last}^{{commit}}") or "").strip() if last else ""
        if clean and last_full and head_full and last_full == head_full:
            marked_valid.append((name, data))
        else:
            marked_after_close.append(name)
    branch_claims = [(n, d) for n, d, _ in candidates if d.get("branch") == branch and d.get("status") in ("active", "done")]
    for name, data, explicit in candidates:
        if data.get("status") not in wanted:
            continue
        if data.get("branch") != branch:
            if explicit:
                branch_mismatch.append(name)  # an explicit claim of another branch covers nothing here
            continue
        if data.get("status") == "done":
            last = str(data.get("last_commit") or "")
            last_full = (git(repo, "rev-parse", "--verify", "--quiet", f"{last}^{{commit}}") or "").strip() if last else ""
            if not (clean and last_full and head_full and last_full == head_full):  # last_commit must resolve to HEAD itself
                work_after_close.append(name)  # a closed claim only covers the tree it was closed at
                continue
        claims.append((name, data))
    override, override_source = opts.base, "--base"
    if override is None and os.environ.get("KOHBOR_SCOPE_BASE"):
        override, override_source = os.environ["KOHBOR_SCOPE_BASE"], "KOHBOR_SCOPE_BASE"
    base, base_source, override_ignored = None, "", None
    bases: list[str] = []
    # when the branch has marked claims, the diff base comes from them only: an unmarked claim with a recent base_commit cannot hide earlier commits
    dated = sorted((c for _, c in (marked_valid or claims) if c.get("base_commit")), key=lambda c: str(c.get("started", "")))
    for c in dated:
        if git(repo, "rev-parse", "--verify", "--quiet", f"{c['base_commit']}^{{commit}}") is not None:
            base, base_source = str(c["base_commit"]), "claim base_commit"
            break
    if dated and base is None and not override:
        raise RuntimeError(f"the claim's base_commit {dated[0]['base_commit']!r} does not resolve in this repository: the committed changes cannot be checked")
    if base is not None and marked_valid and git(repo, "merge-base", "--is-ancestor", base, "HEAD") is None:
        # the diff from such a base starts too late, or is empty, and would hide committed work
        raise RuntimeError(f"the claim's base_commit {base!r} is not part of this branch: reopen the claim with --base-commit set to a commit the branch contains")
    if base is not None:
        bases = [base]
        if override:
            if git(repo, "merge-base", "--is-ancestor", override, base) is not None:  # an ancestor: its diff is added to the claim base's diff
                bases.append(override)
                base_source = f"claim base_commit + {override_source}"
            else:
                override_ignored = f"{override_source} {override!r} is not an ancestor of the claim's base_commit {base} or does not resolve; ignored"
    elif override:
        if git(repo, "rev-parse", "--verify", "--quiet", f"{override}^{{commit}}") is None:
            raise RuntimeError(f"{override_source} {override!r} does not resolve in this repository")
        base, base_source, bases = override, override_source, [override]
    if base is None:
        base = next((b for b in ("main", "origin/main") if git(repo, "rev-parse", "--verify", "--quiet", b) is not None), None)
        base_source = "default branch"
        if base is None:
            raise RuntimeError("no base to diff against: there is no claim base_commit, no --base and no main or origin/main")
        bases = [base]
    base_note = None
    if base_source.startswith("claim base_commit"):
        upstream = next((b for b in ("origin/main", "main") if git(repo, "rev-parse", "--verify", "--quiet", b) is not None), None)
        mb = (git(repo, "merge-base", "HEAD", upstream) or "").strip() if upstream else ""
        if mb and git(repo, "merge-base", "--is-ancestor", bases[0], mb) is None:
            base_note = f"the claim's base_commit {bases[0][:9]} is not an ancestor of (or equal to) the merge-base {mb[:9]} with {upstream}: commits between them are not covered by this check"
    patterns: list[str] = []
    ignored: list[str] = []
    whole = False
    for _, claim in claims:
        p, ig, w = patterns_from_claim(claim, sorted(roots))
        patterns += p
        ignored += ig
        whole = whole or w
    regexes = [glob_to_regex(p) for p in patterns]
    shared = [glob_to_regex(p) for p in SHARED]
    paths, used, _ = changed_paths(repo, bases)
    # a merge of main brings the files of other Tasks; an explicit override asks for more coverage, so nothing is excused then
    from_main = came_from_main(repo, bases[0]) if base_source == "claim base_commit" else set()
    paths = [path for path in paths if path not in from_main]
    pool = tagpool.load_pool(repo)
    tag_findings: list[dict[str, str]] = []
    for cname, cdata in branch_claims:
        tag_findings += tagpool.claim_findings(cname, cdata, pool, repo)
    inside, outside, shared_hits = [], [], []
    for path in paths:
        if any(r.match(path) for r in shared):
            shared_hits.append(path)
        elif whole or any(r.match(path) for r in regexes):
            inside.append(path)
        else:
            outside.append(path)
    marked_outside: list[str] = []
    if marked_valid:
        mp, mwhole = [], False
        for _, claim in marked_valid:
            p, _, w = patterns_from_claim(claim, sorted(roots))
            mp += p
            mwhole = mwhole or w
        mregex = [glob_to_regex(p) for p in mp]
        marked_outside = [path for path in paths if not any(r.match(path) for r in shared) and not (mwhole or any(r.match(path) for r in mregex))]
    nonshared = len(inside) + len(outside)
    tagged = any(tagpool.is_valid(t, pool) for _, c in claims for t in (c.get("tags") if isinstance(c.get("tags"), list) else []))
    any_tags = any(isinstance(c.get("tags"), list) and c.get("tags") for _, c in claims)
    if nonshared and not tagged and (not pool["errors"] or not any_tags):
        tag_findings.append({"code": "T3", "claim": "", "message": f"branch {branch} changes {nonshared} non-shared path(s) but no claim on it has a valid tag"})
    return {"branch": branch, "diff": used, "base": base, "base_source": base_source, "claims": [name for name, _ in claims], "patterns": patterns,
            "tag_findings": tag_findings, "tag_pool_errors": pool["errors"],
            "ignored_entries": ignored, "whole_checkout_claim": whole, "vacuous": whole, "changed": len(paths), "inside": inside,
            "shared_integration_files": shared_hits, "outside": outside, "no_claim": not claims, "work_after_close": work_after_close,
            "claim_branch_mismatch": branch_mismatch, "base_override_ignored": override_ignored, "marked_claims": sorted(set(marked_any)),
            "marked_outside": marked_outside, "marked_after_close": sorted(marked_after_close), "marked_active": bool([1 for _, c in marked_valid if c.get("status") == "active"]),
            "base_note": base_note, "from_main": sorted(from_main)}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    ap.add_argument("--coord", type=Path, default=None)
    ap.add_argument("--base", default=None)
    ap.add_argument("--claim", type=Path, action="append")
    ap.add_argument("--brief", type=Path, help="check the working tree against the SCOPE of a handoff brief (lead-side lint: exit 1 on a path outside)")
    ap.add_argument("--include-done", action="store_true", help="also use claims closed as done, but only while the tree is clean and HEAD is the claim's last_commit")
    ap.add_argument("--enforce", action="store_true", help="exit 1 on a path outside the claim or on a missing claim (owner decision)")
    ap.add_argument("--json", action="store_true")
    opts = ap.parse_args(argv)
    if opts.brief:
        try:
            rep = run_brief(opts)
        except RuntimeError as exc:
            print(f"PROBLEM {exc}")
            return 1
        if opts.json:
            print(json.dumps(rep, indent=2, ensure_ascii=False))
        else:
            for path in rep["outside"]:
                print("OUTSIDE " + path)
            for entry in rep["ignored_entries"]:
                print("NOTE SCOPE entry is not a path pattern and was ignored: " + entry)
            if rep["no_scope"]:
                print("PROBLEM the brief has no usable SCOPE line")
            print(f"check_claim_scope: BRIEF {rep['task']}: {rep['changed']} changed path(s), {len(rep['inside'])} inside SCOPE, {len(rep['outside'])} outside")
        return 1 if rep["outside"] or rep["no_scope"] else 0
    coord = opts.coord or (Path(os.environ["KOHBOR_COORD_DIR"]) if os.environ.get("KOHBOR_COORD_DIR") else Path("F:/kohbor-coord"))
    ledger_missing = not (coord.is_dir() and (coord / "claims").is_dir())
    opts.coord = None if ledger_missing else coord
    crash_marked: list[str] = []
    try:
        rep = run(opts)
    except Exception as exc:  # a report-only tool must not break the gate by crashing; with a marked claim on the branch a crash FAILS
        crash_marked = marked_claims_on_branch(opts.repo, opts.coord)
        rep = {"error": repr(exc), "outside": [], "no_claim": True, "changed": 0, "claims": [], "inside": [], "shared_integration_files": [], "ignored_entries": [],
               "branch": "?", "diff": "?", "base": "?", "base_source": "?", "vacuous": False, "work_after_close": [], "claim_branch_mismatch": [],
               "base_override_ignored": None, "tag_findings": [], "tag_pool_errors": [], "marked_claims": crash_marked, "marked_outside": [], "marked_after_close": [],
               "marked_active": False, "base_note": None, "from_main": []}
    rep["ledger_missing"] = ledger_missing
    mode = "ENFORCED" if opts.enforce else "REPORT-ONLY"
    bad = bool(rep["outside"]) or rep["no_claim"] or "error" in rep or bool(rep["tag_findings"])
    # E2: only marked claims decide; an unmarked claim cannot widen the verdict set and an old closed claim cannot fail a new marked one
    shared_branch = rep["branch"] == SHARED_BRANCH
    after_close_fail = bool(rep["marked_after_close"]) and not rep["marked_active"] and not shared_branch
    marked_bad = bool(rep["marked_outside"]) or after_close_fail or ("error" in rep and bool(crash_marked))
    if opts.json:
        print(json.dumps(dict(rep, mode=mode), indent=2, ensure_ascii=False))
    else:
        if ledger_missing:
            print(f"PROBLEM coordination ledger or its claims folder not found at {coord}: no claim could be read, so nothing was checked against a claim "
                  f"(the everyday gate does not fail for this, so a fresh clone passes; --sprint-exit/--enforce fail on a missing claim)")
        if "error" in rep:
            print("PROBLEM check_claim_scope crashed: " + rep["error"])
        if rep["base_note"]:
            print("NOTE " + rep["base_note"])
        if rep["from_main"]:
            print(f"NOTE {len(rep['from_main'])} path(s) that came unchanged from origin/main are not counted as this branch's work")
        for name in rep["marked_after_close"]:
            if shared_branch:
                print(f"NOTE work after close on {SHARED_BRANCH}: {name} is closed and the tree is dirty or HEAD is not its last_commit (not a failure on the shared branch)")
            else:
                print(f"WORK AFTER CLOSE (registry-checked claim) {name} is closed and the tree is dirty or HEAD is not its last_commit")
        for path in rep["marked_outside"]:
            print("OUTSIDE (registry-checked claims) " + path)
        for name in rep["work_after_close"]:
            print(f"WORK AFTER CLOSE claim {name} is closed and the tree is dirty or HEAD is not its last_commit: it no longer covers this work")
        for name in rep["claim_branch_mismatch"]:
            print(f"PROBLEM explicit claim {name} belongs to another branch and covers nothing here")
        if rep["base_override_ignored"]:
            print("NOTE " + rep["base_override_ignored"])
        if rep["no_claim"] and "error" not in rep:
            print(f"PROBLEM branch {rep['branch']} has no {'active or valid done' if opts.include_done else 'active'} claim in the coordination ledger")
        if rep["vacuous"]:
            print("NOTE scope check is vacuous: a claim covers the whole checkout, so every path counts as inside")
        for path in rep["outside"]:
            print("OUTSIDE " + path)
        for f in rep["tag_findings"]:
            print(f"{f['code']} {f['message']}")
        if rep["tag_pool_errors"]:
            print("NOTE tag pool could not be read completely (" + "; ".join(rep["tag_pool_errors"]) + "): tags of the unreadable kinds are not judged")
        for entry in rep["ignored_entries"]:
            print("NOTE write_area entry is not a path pattern and was ignored: " + entry)
        print(f"check_claim_scope: {mode}: {rep['changed']} changed, {len(rep['inside'])} inside, {len(rep['shared_integration_files'])} shared, "
              f"{len(rep['outside'])} outside; {len(rep['tag_findings'])} tag finding(s); branch {rep['branch']}; base {rep['base']} ({rep['base_source']}); claims {', '.join(rep['claims']) or 'none'}")
    if marked_bad and not opts.json:
        print(f"check_claim_scope: FAILED: {len(rep['marked_outside'])} path(s) outside the registry-checked claims, "
              f"{0 if shared_branch else len(rep['marked_after_close'])} claim(s) with work after close, crash={'error' in rep}; claims {', '.join(rep['marked_claims'])}")
    return 1 if (bad and opts.enforce) or marked_bad else 0


if __name__ == "__main__":
    raise SystemExit(main())

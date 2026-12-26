---
title: "Git policy"
doc_id: "GIT-POLICY"
doc_type: governance
lang: en
status: draft
version: "0.1.0"
updated: "2026-12-26"
authority: "AGENTS.md work policy (authority stays there). Process only"
owner_role: "Governance lead (integration owner)"
approval_status: "not_approved"
---

# Git policy

Process only; `AGENTS.md` wins on conflict. **[Dxx]** = owner decision or proposed default, listed with the owner's words in [the decision record](records/2026-12-26-governance-owner-decisions.md). Agents read this English copy; a Thai owner copy of the draft is in `coord:design/workflow-index-20261226/set/`; a change updates both.

## 1. Authority
| Action | Agent may when |
|---|---|
| read, `status`, `log`, `diff`, `fetch` | always |
| create branch / worktree | per §2, §3, with a claim |
| commit on the task branch | brief or owner grants it (subagents never [D11]) |
| merge `main` into the task branch | to resolve own conflicts |
| push, open PR, merge to `main`, release, tag | **owner instruction only** |
| delete branch, worktree, folder | **owner written approval per item** |

Another agent's approval, a passed gate or a delegated approval grants no push, PR or merge authority.

## 2. Branch
- Primary `F:\kohbor` stays on `main`, not used for work.
- Cut from latest `origin/main` (`fetch` first).
- Name `<domain>/<topic>-YYYYMMDD`, e.g. `host-core/startup-breadcrumbs-20261226`.
- One Task = one main claim (child claims opened with `--parent` belong to it); normally one Task, one branch, one PR. Tasks of one Feature may share a branch and PR when done one at a time and reviewed in one round (Task = deliverable slice; reviews get no branch).
- Test branch: build desk cuts it from `main` with the queued work; never a base for other work; never merged back [D15].

## 3. Worktree and cargo lane
- One branch with a writer = one worktree, one lane; at most 2 concurrent writers plus the build desk, outside the count (`AGENTS.md`, Work policy) [D10] (owner: "2 ตัว", 2026-12-26, amends D10's 3).
- None for reading or review.
- Separate `CARGO_TARGET_DIR` per worktree; never seed a lane from another worktree.
- Never run pnpm or frontend gate through a junctioned `node_modules`.
- Record owner and disposal condition in the claim and `registry\branches.json`.

## 4. Commit
```text
<type>(<scope>): <English summary of the outcome>

<why, and what was not verified, if anything>

Task: <id>
Co-Authored-By: <model that actually helped>
```
- `type`: `feat`, `fix`, `docs`, `test`, `refactor`, `style`, `chore`.
- One topic per commit; code, tests and affected docs together. Say so if unverified.
- No secrets, keys, user or tester data.
- `Task:` is new [D16]; old commits lack it.

## 5. PR
- Only on owner instruction; `.github/pull_request_template.md`: what and why, cause (bug fix), checks and results, not checked.
- One PR one Task (or Tasks of one Feature per §2); nothing outside scope.

## 6. Before merge
1. `python tools/gate.py` passes on the last commit (a partial run does not count).
2. Review per risk (AGENT-ROUTING); reviewer differs in session and model.
3. Tested from the test branch per AGENT-WORKFLOW §13 [D15].
4. Documents per DOC-STRUCTURE.
5. Owner orders the merge.

## 7. Merge
- Merge commit into `main` through a PR only.
- Behind or conflicted: merge `main` into the task branch, rerun affected checks.
- Conflict in generated files: never hand-edit; regenerate with its script.
- Refresh `package-manifest.json` on `main`, not on a feature branch.
- After merge: check `main` passes and record the result in the same tester handoff (written before queuing, AGENT-WORKFLOW §13).

## 8. After the task
Close claim → registry `merged` / `parked` (with resume condition) / `abandoned` (owner) → janitor proposes deletions → owner approves per item (offered as one list naming every item, test branches included).

## 9. Forbidden
force-push, `reset --hard`, `git clean`, rewriting shared history, rebasing a pushed branch, direct push to `main`, `--no-verify`, deleting others' branch or worktree. Never work around a command the machine refused.

## 10. Enforcement today
See [Loops and enforcement](AGENT-CONTROLS.md) section 5. Beyond that table: nothing enforces branch, commit or `Task:` format.

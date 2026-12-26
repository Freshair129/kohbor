---
title: "Agent loops and enforcement"
doc_id: "AGENT-CONTROLS"
doc_type: governance
lang: en
status: draft
version: "0.1.0"
updated: "2026-12-26"
authority: "AGENTS.md work policy. Process only"
owner_role: "Governance lead (integration owner)"
approval_status: "not_approved"
---

# Agent loops and enforcement

Process only; `AGENTS.md` wins on conflict. **[Dxx]** = owner decision or proposed default, listed with the owner's words in [the decision record](records/2026-12-26-governance-owner-decisions.md). Agents read this English copy; a Thai owner copy of the draft is in `coord:design/workflow-index-20261226/set/`; a change updates both. `coord:work/`, `coord:procedures/` and `coord:templates/` are in the ledger; what is in force: AGENT-WORKFLOW section 16.

## Part 1: Loops

No loop runs by itself yet. This says how each starts, ends and stops.

## 1. What a loop is
Loop design is what surrounds an agent: when it starts, where it remembers, who checks, when it stops, so results stay good even if a round fails. Fixed steps → use a script. Every loop answers six points (`coord:templates/LOOP.md.template`). Loop files: `coord:procedures/loop-*.md` (DOC-STRUCTURE §2); this document wins when they differ. **The doer is not the checker; machines check before people.** Missing an answer → do not let it self-run.

## 2. Start with two
Recommended first: the work loop (2.1) and the improvement loop (2.2). 2.3 and 2.4 are gates inside the work loop, used from the start.

### 2.1 One Task
- **trigger:** AC complete and covered by an owner instruction
- **state:** work file, claim, git (AGENT-WORKFLOW §14)
- **verify:** ACCEPTANCE commands and gate, then Reviewer by risk (AGENT-ROUTING §5, §8)
- **stop:** all AC checkable without opening the app are complete, then queued for test or ready for a PR
- **budget / escalate:** AGENT-ROUTING §8, then the owner

### 2.2 Improvement (most important)
One mistake must be caught automatically next time: miss → cause → add a check → prove it.
- **trigger:** tester finds what the gate missed, a repeated finding, the owner corrects an agent twice on one thing, or an RCA closes
- **state:** `coord:work/IMPROVEMENTS.md` (`coord:templates/IMPROVEMENTS.md.template`)
- **verify:** the new check **fails** on the broken original and passes on the fix; then a non-author rechecks
- **stop:** check in use, or closed "not added" with reason
- **who (proposed):** whoever finds it opens the row; the Manager reads the table at every test-round summary and picks; each RCA Prevention row has a row here
- **budget:** one session per row; at most 3 rows open (proposed)
- **escalate:** owner, when the cause is unconfirmed after budget or the fix needs a Policy change
- Preference: check or test → template → written rule. Before adding a rule, see if editing or removing one does it.

### 2.3 Decision → DEC
- **trigger:** DEC condition in DOC-STRUCTURE §3. Small reversible choices: note the reason in the PR.
- **state:** draft from `templates/adr.md`; integration owner writes `DECISION-LOG.md` and `contracts/decisions.json`
- **verify:** a Reviewer (not the drafter) checks: existing DECs searched; at least two options; drawbacks stated
- **approves:** owner, except engineering matters an existing DEC delegated: the Lead chooses within bounds and records "delegated", never "owner approval"
- **stop:** DEC in effect, then write dependent code. Independent work continues. Experiments allowed, not merged.
- **budget:** one draft, ask the owner once
- **escalate:** owner, with one recommendation

### 2.4 Bug/incident → cause → fix [D22]
**No code fix until the confirmed cause is written.**
- **trigger:** bug in code merged to `main` or released
- **order:** record symptom → reproduce → find cause → write → check → fix → the failing test passes → loop 2.2 if the gate should have caught it
- **state:** CAUSE section or RCA file (DOC-STRUCTURE §3)
- **verify:** the cause has evidence (e.g. a test failing for that reason), not a plausible story. Short form: Reviewer checks it with the diff. Full RCA: a non-author checks **before** the fix. Owner approval only for AGENT-ROUTING §0 items.
- **stop:** fixed and tests pass, or the owner accepts no fix
- **budget:** two rounds of cause hunting (proposed)
- **escalate:** write what was ruled out and suspected, ask the owner

**No cause yet:** label "hypothesis"; do not ship a guess fix; you may add tests or instrumentation (new logs carry no user data).
**Urgent:** rollback or feature off with owner approval, label "mitigation", bug stays open, RCA before the permanent fix. (This relaxes the owner's wording and is part of D22.)

## 3. Other loops (stay manual)
| | build + owner test | routine | docs drift from code | dispatch (not automated) |
|---|---|---|---|---|
| trigger | queue has a ticket, or owner says | procedure `trigger` time | after the merges of each test round (at the weekly delivery review if no round ran), before build freeze (AGENT-WORKFLOW §10) and before every release | a `planned` Task with nothing to wait for, or a `blocked` one whose resume condition is met |
| state | combined sheet, handoffs | run records and the procedure's store | report in `coord:reports/` | work files, `claims/`, `DELIVERY.md` |
| verify | build desk matches SHA and hash, owner tests | procedure checker, owner approves outbound | `validate_domains.py`, `validate_spec.py`, then another agent compares with `main` | `claim.py`, write-area comparison, Manager looks |
| stop | every item has a result | round's work done | every difference is a Task the owner chose to fix, or has a recorded reason | no ready Task |
| budget | AGENT-WORKFLOW §13 | once per window; missed waits for next | one session per round, report only | concurrent writers per AGENT-ROUTING §6.1 |
| escalate | the failing task's session | owner after two misses in a row (proposed) | owner picks which side changes | owner |

**Automate dispatch when:** loops 2.1 and 2.2 are in real use and the owner is satisfied, checkers CHK-1 to CHK-3 (AGENT-CONTROLS) work, and the owner orders it.

## Part 2: What enforces which rule

Read-only check of `origin/main` aef3c841, this machine and GitHub.

**Principles:** irreversible → **remove the capability**; format/completeness → **machine check** at PR; judgement → **review** then owner; a rule only in text is **not enforced**.

## 4. Layers
| Layer | Can enforce | Gap | Today |
|---|---|---|---|
| Tool/account permissions | truly cannot | also blocks legitimate work | Codex has a sandbox that must be named each time (wide default); Claude-side OpenBot agents are Full access per a 2026-12-25 record; agents use the owner's GitHub account |
| Claude hook (guard v0, AGENT-WORKFLOW §11) | writes to primary checkout, guard and settings files, release build | blind to scripts, Codex, OpenBot, owner terminal | **installed**; release-build rule only logs until the window ends and a build from `kohbor-build-desk` exists |
| Git hook (pre-push) | stops push on Rust format/clippy failure | `--no-verify`; docs, registry, claim checks report-only | **installed but older than the repo source** (lacks the guard warning) |
| CI on PR | every PR by anyone | blind to ledger and this machine | **none** (no `.github/workflows`, 0 workflows) |
| Branch protection | `main` via PR, no force push, no delete | repo owner bypasses (`enforce_admins` off); no required approver or check | **on** (public repo) |
| Human approval | judgement | owner time; agent may not ask | tool permission prompts and chat |
| Prompt / docs | explains | forgotten or misread | `AGENTS.md` and this set |

## 5. Where main rules sit (**yes** = machine stops it, **partly** = some paths or report only, **no**)
| Rule | Today | Should be |
|---|---|---|
| no write in `F:\kohbor` (AGENT-WORKFLOW §8.4) | partly: Claude tools only | enough for now |
| push/PR/merge need instruction (AGENT-WORKFLOW §8.1) | partly: direct push to `main` blocked, owner account bypasses, can merge own PR | remove capability: CHK-3 |
| no force push/delete of `main` | yes, GitHub | keep |
| delete other branch, worktree, file needs per-item approval | no (`janitor.py` reports) | human; consider a CHK-1 hook |
| personal data, secrets, logs in scope (AGENT-ROUTING §0) | partly: `validate_domains.py` catches secrets/emails in cards only | restrict read: CHK-7 |
| outbound messages approved | partly: tool prompts (setting-dependent, unchecked) | restrict send: CHK-7 |
| claim before write, inside SCOPE | partly: `claim.py` checks role/profile; the gate fails on a path outside the write areas of a claim opened by `claim.py`; a branch with no claim passes; pre-push reports | enforce at push: CHK-4 |
| name model; `top` approved (AGENT-ROUTING §4, §7) | partly, once the owner installs the guard: Claude Code subagent calls only; it sees that an approval file exists, not who wrote it | side sessions, Workflow agents, Codex and OpenBot: review |
| depth 1 and 3 at once (AGENT-ROUTING §6.1) | no: Claude Code docs describe settings; untried and unchecked here | CHK-1a; does not cover Codex, OpenBot or the total across sessions |
| at most 6 per Task | no | Lead counts in the work file; review |
| release build only by build desk | partly: guard logs | automatic once the agent definition exists (AGENT-WORKFLOW section 16) |
| gate before merge | no, except Rust lint at push | CI + protection: CHK-2, CHK-3 |
| reviewer differs in session and model (AGENT-ROUTING §5) | partly: `run_record.py check` reports; last record 2026-12-21 | CHK-5 |
| no lowering thresholds / deleting tests | no | review |
| test result bound to SHA and hash (AGENT-WORKFLOW §13) | no | CHK-6 |
| docs with code in one PR (DOC-STRUCTURE §6) | no (only broken links and RTM) | CI checks the PR field: CHK-2; content by review |
| cause before fix (AGENT-CONTROLS §2.4), DEC before code (AGENT-CONTROLS §2.3) | partly: `check_workflow.py` reports a defect at `in-test` or later without a confirmed cause; DEC: no | CI checks presence: CHK-2, CHK-6; order and correctness by review |
| STATE, procedure metadata (AGENT-WORKFLOW §14, DOC-STRUCTURE §10) | partly: `check_workflow.py`, report-only, run by the Manager | rest of CHK-6 |
| memory holds no state, rules or approvals (AGENT-WORKFLOW §1.1) | no | Manager reviews the index monthly (proposed) |
| tier/size/risk chosen correctly | no, not machine-checkable | review |

## 6. Order
CHK-1 → CHK-2 → CHK-3 first (closes the costliest or hardest to reverse). Others when loop 2.2 (AGENT-CONTROLS) shows real misses.

## 7. Proposed build tasks (not ordered)
| Task | Does | AC | Owner must |
|---|---|---|---|
| **CHK-1a** dispatch settings | in project settings (names per Claude Code docs, untried and unchecked here): `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=1`, `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS=3`, deny `Agent(fork)` | a sub-agent cannot start one; a normal 4th cannot start (per the docs `/subtask` forks and resumed sub-agents are not blocked and ultracode is exempt, so counting is still needed); normal work still works; try whether deny `Agent(fork)` has any effect, drop it if not (docs confirm only `Agent(<name>)`); each tried for real. Open: a project `settings.local.json` overrides project settings, so the layer may need to be managed settings | approve the settings change (Q2) |
| **CHK-1** model hook (built 2026-12-27, waits for the installer) | guard rule for subagent calls | no `model` = deny; Opus/Fable without that Task's approval file = deny; every fork = deny; Sonnet/Haiku pass; other names, `inherit` included = deny; tests for all. Hook knows only that the file exists, not that the owner said it | run installer |
| **CHK-2** CI workflow | `.github/workflows/` runs `gate.py --quick` and checks required PR fields | broken link, empty Documents updated or empty Cause = red (non-bug writes `not a defect`); normal PR green; works without ledger; no secrets, read-only permission | approve PR; check Actions cost/quota |
| **CHK-3** close bypass | require CHK-2 check, enable `enforce_admins`, separate agent GitHub account that cannot merge | red PR cannot merge even for owner; agent account can open PR, not merge or push `main` | configure and create account (D7 and D2 of 2026-12-25 still open) |
| **CHK-4** pre-push | install latest; consider `KOHBOR_HOOK_ENFORCE=1` | installed hook equals `pre-push.sample`; out-of-claim push stopped; normal push passes | decide enforce |
| **CHK-5** run records | add `--procedure id@version`; gate checks reviewer at the Q2 event (AGENT-WORKFLOW §9.4) | stores/shows procedure; unknown id rejected; old records readable; same-model reviewer fails | - |
| **CHK-6** ledger check (partly built: `tools/check_workflow.py` does ids, status, `next`, the reason for `blocked` and `dropped`, cause, `approved_by`, loop references, SC and exit gate of started rows, one tester handoff per `in-test` Task; not sheets, the improvement table or `owner_role`) | script reads work files, combined sheets, procedures, improvement table | catches: duplicate or name-mismatched id, STATE without `next`, sheet without SHA/hash, `active` without `approved_by`, `defect` at `in-test` or later with empty or hypothesis CAUSE, `owner_role` = session id; starts report-only | - |
| **CHK-7** restrict permissions | list each agent's real permissions, cut to what its procedure needs | read agent's write attempt refused; agent without mail work cannot open mail; sending always asks the owner. Limit: `Workspace only` mode unusable for Claude agents in OpenBot on this machine (2026-12-25 record) | change settings |
| **CHK-8** duplicate index and `verification.md` | feature/requirement index and the `verification.md` generator (DOC-STRUCTURE §1, §6) | regeneration gives the same output; a requirement with no code/test shows empty, not passed | - |
| **CHK-9** document registry | generator of `DOC-REGISTRY.json` from front matter, plus a check (DOC-STRUCTURE §10) | catches: duplicate or malformed `doc_id`, unknown `doc_type`/tag/status, missing `relations` target, a hand-edited registry (regeneration differs); files without `doc_id` are only reported | - |

`CHK-` avoids clashing with E1-E5 (2026-12-12); compare with that set before starting.

## 8. Not checked
The table was written without trying any layer for actual refusal (the 2026-12-26 agent review later tried the guard and claim checks in a scratch copy); no permission settings of Claude Code, OpenBot or Codex and no guard log were opened; unknown whether `gate.py --quick` runs on GitHub runners; if the repo goes private, check the plan still has branch protection.

---
title: "Agent Routing: classify and dispatch"
doc_id: "AGENT-ROUTING"
doc_type: governance
lang: en
status: draft
version: "0.1.0"
updated: "2026-12-26"
authority: "AGENTS.md work policy. Process only"
owner_role: "Governance lead (integration owner)"
approval_status: "not_approved"
---

# Agent Routing: classify and dispatch

Process only; `AGENTS.md` wins on conflict. **[Dxx]** = owner decision or proposed default, listed with the owner's words in [the decision record](records/2026-12-26-governance-owner-decisions.md). Agents read this English copy; a Thai owner copy of the draft is in `coord:design/workflow-index-20261226/set/`; a change updates both. `coord:work/`, `coord:procedures/` and `coord:templates/` are in the ledger; what is in force: AGENT-WORKFLOW section 16.

Do sections 0-9 top to bottom, then write a Routing card.

## 0. Stop gates (handle before continuing)
| If the task | Do |
|---|---|
| touches personal data, other people's data or app logs | only the scope the owner already allowed; else ask |
| sends a message to an outsider | draft; owner approves before sending |
| sends user data (incl. screen images, game state) off the machine in a new way | owner-approved change request and consent specification before implementing |
| changes a requirement, scope, threshold, contract meaning, or taste/rights/money | agent may draft; owner decides |
| has a write area under someone's claim (even expired) | do not write; ask the owner |

## 1. Task type
`question` (read-only) | `doc` | `code` | `defect` | `test` | `design/media` | `governance` | `release/ops` (owner instruction only)
Pick by main outcome. Affected tests and docs belong to the same Task and PR. Split when results can be accepted separately.

## 2. Context
- Name what must be read (files, requirement ids, DEC ids). Enter through `docs/INDEX.md` and domain cards; do not read `SRS.md` or `DECISION-LOG.md` whole.
- Split when the context to hold at once exceeds what the model really takes.
- Local model: input + thinking + output within the tested `num_ctx`, input at most half.

## 3. Size (estimates time, tokens, quota)
| Label | Starting threshold (unmeasured) |
|---|---|
| S / M / L | one session / 2-3 sessions / more than 3 |
| XL | **crosses systems**, however small; put effort in brackets, e.g. `XL(S)` |

- Crosses systems = changes a connection or contract with Supabase, web/Vercel, Google OAuth, email, external data, update/release channel, payments or another platform. Using an existing one unchanged does not count.
- Cannot estimate → no label yet; split or explore first.
- Record `actual` (sessions, tokens, time, owner minutes, model). S without a work file: one line in the PR. Unknown = write "unknown". Token estimate may be blank until about 20 tasks have data.

## 4. Tier (model): answer in order, stop at the first hit
1. Design or media → §7.1
2. An existing script/command produces the whole result → **`script`** (no model)
3. Write/fix code or tests, find a cause, review, draft user-facing text → **`standard`**
4. All three (brief gives every step; checkable by command or a glance; a mistake is redoable and nothing goes outward) → **`light`**; otherwise or unsure → **`standard`**

**`top`** is never a classification result. Request it when `standard` tried and, after revisiting the brief, still fails, or a specific reason shows it cannot. Size, risk, or "system design/review" are not reasons. Owner approves per task; same for Opus and Fable [D21]. An owner instruction naming the model is that task's approval.
(Not named T0-T3: AGENT-WORKFLOW §10 uses those for document tiers.)

## 5. Risk (chooses the checks)
| Level | For | Checks |
|---|---|---|
| R0 | docs, test data, mechanical edits | diff + relevant checker; no Reviewer needed, except tier T1 documents (AGENT-WORKFLOW §10) still need a second agent |
| R1 | code in one module, no security/data boundary; includes tools in `tools/` | gate + Reviewer + Lead reads the flagged spots |
| R2 | list below | R1 + Lead reads the full diff of R2 files; with a clear contract, test writer differs from code writer (another Sonnet session, not the reviewer) |

**R2:** `apps/desktop/src-tauri/src/{intake,secrets,containment,instance,atomic}.rs`, `tauri.conf.json` and capability files, admission/ownership code in `crates/kohbor-gsi/`, anything written outside the app data folder, package verification, signature and trust domain, `contracts/**`, user data, IPC and DB schema [D17].
Unsure between levels: use the higher. The Lead may extend the list when a new boundary appears.

**Reviewer: different session and different model from the author** (owner decision 9, 2026-11-13, still in force). Sonnet author → luna-high read-only at any size. Out of quota: wait or ask the owner; never Sonnet reviewing Sonnet.

**Review lenses** (owner, 2026-12-27, `coord:design/governance-rollout-20261227/DELIVERY-LOOP-SPEC-TH.md` section 7). A Task uses every row that fits.
| Work | Lens |
|---|---|
| R0 | none, except tier T1 documents |
| R1 | `code` |
| R2 | `code` and `security` |
| R1 or R2 that changes what the player sees or presses | also `ux-ui` |

- Every lens checks GOAL, SCOPE, AC and evidence class first. `code`: bad or missing input, order and concurrency, tests that pass without the change, documents. `security`: user data leaving the machine and its consent, secrets in files or logs, permissions, unchecked outside input, signatures, state after a failure. `ux-ui`: the design the owner accepted, loading, empty, unknown and error states, Thai text, keyboard use, Command Deck; it needs screenshots, else it says "source read only", and it does not judge taste.
- One reviewer session per lens, all on the same commit, none reads another's report first. The Lead waits for every lens, sends the Implementer one answered list, and re-reviews only the lens that found something or that the fix touches. A missing report is not a pass; no free slot (§6.1) means queue, not skip.
- The Lead rejects or parks a high-severity security finding only with the owner's decision.

**R2 test writer (change to D02, approved with the set for the trial, see the decision record):** a second Sonnet session instead of luna-high, so that Luna can review while differing in session and model from every author of the Task. Luna never reviews tests Luna wrote.

## 6. Breakdown and who plans
| Level | Written by | When | Must have |
|---|---|---|---|
| Feature (delivery row) | Manager with owner | planning a delivery round | user capability, AC, SC, target week, exit gate, owner tasks |
| Task (backlog) | Lead as Planner | when the Feature is about to start | GOAL, AC, SCOPE, dependencies, size, tier, R |
| Sub-task (execution plan) | the Task taker | on pickup | steps, files, check per step |
| Micro-task | `standard` calling a local model | before the call | `coord:templates/MICRO-TASK.md.template`; smallest is a pure function |

- The Planner opens each Task's main claim (several Tasks if areas do not collide) and hands them to Implementers one at a time; child sessions get child claims with `--parent`. S needs no Planner.
- **Task = one main claim** (child claims opened with `--parent` belong to it). Tasks of one Feature may share a branch and PR when done one at a time and reviewed in one round.
- Detail only what is about to be done. A Task is split enough when someone who never saw the chat can start it and check pass/fail.
- Split when results are checked separately or it will not fit one session. Sub-tasks and micro-tasks have no id, status or claim.
- Epic, Phase, Wave, Sprint are group names with no id or gate.

### 6.1 Central limits [D23]
**Accepted (2026-12-26):** all of 6.1, including the DAG condition and the session-choice criteria in the procedure. The owner accepted on condition that agent types are covered (AGENT-WORKFLOW §1.1), quoted: "ถ้ารวมหมดแล้วก็ใช้ตามนี้เลย". The writer cap of 2 was answered separately: "2 ตัว" (amends D10's 3). No tool setting was changed.
| # | Limit | Enforced by |
|---|---|---|
| 1 | Depth 1: a sub-agent starts no sub-agent or session; a child session opens no child session | Claude Code setting (sub-agents only, not enabled) |
| 2 | At most 3 running at once on the whole machine, of which writers at most 2 (build desk not counted, it writes no feature code; see the decision record). An open but idle session does not count (owner decision 2026-12-27, `coord:reports/2026-12-27-governance-rollout-owner-decisions.md`); heavy build/test 1 at a time; Ollama model 1 at a time | Claude Code setting, per session (not enabled); the rest the Lead counts |
| 3 | At most 6 started per Task; more needs the owner. Size S normally 0-2 | Lead counts in the work file |
| 4 | One writer per worktree and per write area (the area rule is already in `AGENTS.md`) | claim + diff check |
| 5 | Pass `model` every time; never fork in Kohbor | guard hook for Claude Code subagent calls (CHK-1, AGENT-WORKFLOW §11), once the owner has installed it |

Claude, Codex and OpenBot count together. Headless is the default; open a watchable session only under the conditions in `coord:procedures/lead-orchestration.md`, which may narrow, never widen.
According to Claude Code docs, tool settings for depth and concurrency exist, but they are untried and unchecked here (names: AGENT-CONTROLS §7, CHK-1a). Nothing enforces the other limits.

## 7. Who gets it [D02]
| Provider | `light` | `standard` | `top` (ask per task) |
|---|---|---|---|
| Claude | claude-haiku-5-5 | claude-sonnet-5-6 (default) | claude-opus-5-6, claude-fable-5-2 |
| Codex (free plan) | - | gpt-6-luna high: size S with a complete brief (an alternative of the `implement` route: needs an owner instruction, reviewer Sonnet), and reviews | - |
| Antigravity / Ollama | not a tier option yet | | |

- Every role uses `standard`; Reader uses `light` when it qualifies; Operator uses scripts or OpenBot.
- `model` and forking: §6.1 limit 5. OpenBot: read the actual model before sending.
- Call Codex with `-s workspace-write` or `-s read-only` every time (AGENT-WORKFLOW §5); the guard cannot see Codex.
- Once approved this table lives only in `AGENT-REGISTRY.json`.

**Fallback** (quota, outage or model refused only; close the old worker first)
- `light`: Haiku → Sonnet
- `standard`: Sonnet → Luna high takes **the next one step** of any size, if the work file has complete `next`, SCOPE and `verify` and it is not R2; the Lead checks the result and the reviewer must not be Luna. Otherwise stop and report.
- `top`, Manager, Lead: wait. **Never fall back up to `top`.**
- If all Claude quota runs out, most work waits.

**New provider:** owner approval and check of its training-data settings → one read task → one small task → add to the registry.

### 7.1 Design and media
| Kind | Route |
|---|---|
| UI/UX design (new page, layout, colour direction) | design model the owner picks, not Sonnet; `top` may be requested without trying `standard` [D05] |
| Small UI edit (text, existing component) | per §4; new layout/token thinking → design work |
| Generated image/video | the provider's own app under the plan's rights; **no media generation through OpenBot**; no credit purchase; not in app/marketing until the owner decides [D06] |
| SVG/CSS/WebGL | new look = design; existing look = §4; banners per DEC-BANNER-WORKER |

Owner accepts the design before code. Command Deck only. Never send user data or secrets to external tools.

### 7.2 Local models
None qualifies as a tier. May draft functions that `standard` calls and checks, via `coord:templates/MICRO-TASK.md.template`.
- Measured models and settings: `coord:design/workflow-index-20261226/PROVIDER-PROFILES-DRAFT-TH.md` §6.
- The model returns text only; `standard` writes files. Fails `check` → do it yourself, no retry loop.
- No personal data; never for cards, decisions, reviews or Thai text (registry rule).

## 8. Gates, escalation, approval
| Point | Passes when |
|---|---|
| Before a Task | Routing card + complete AC + documents per DOC-STRUCTURE. Work already covered by the instruction needs no extra approval |
| Before fixing `defect` code | confirmed cause written and checked per AGENT-CONTROLS §2.4 |
| Before code that depends on a decision | that DEC is in effect per AGENT-CONTROLS §2.3 |
| After a Task | every file inside SCOPE, AC complete, checks per R, Lead ran `python tools/gate.py` on the final result, docs match; write "n/a" for gates that do not apply |
| XL also | cross-system contract, test against real or staging, consent/outbound data check, rollback, owner's own tasks |
| Delivery | AC and SC pass with the evidence class of the exit gate, and the owner accepts |

The Reviewer checks documents are complete per DOC-STRUCTURE (the Lead for R0), not the owner.

**Escalate:** `light` poor once → `standard` / `standard` two fix rounds → revisit brief, requirement, environment → then request `top` / need to edit outside SCOPE → stop and ask / size or risk grew → relabel from §0.
A passed gate or agent review grants no authority of AGENT-WORKFLOW §8.1.

## 9. Routing card
`question` and S + R0: one line `TYPE / tier / RISK`. Others: the ROUTE section of `coord:templates/WORK-ITEM.md.template`, or in the brief:
```text
TYPE / CONTEXT / SIZE / TIER + reason / RISK / SPLIT / DOCS / ROUTE (who, model, reviewer) / APPROVE (what waits for the owner)
```

## 10. Examples (invented)
- **A. Dead link in a domain card:** `doc / light / R0`. Haiku edits under the Lead's claim; `tools/validate_domains.py`; Lead reads the diff.
- **B. On-screen text overflows:** `defect` S, `standard`, R1; Sonnet writes, luna-high reviews; work file and tester handoff (must be tried in the app); short CAUSE before fixing (symptom, cause + evidence, why not caught), no full RCA [D22]; a new layout goes to §7.1.
- **C. One new field the app sends to Supabase:** stop gate (new outbound data): change request + consent spec, wait for the owner; then `code` XL(S), `standard`, R2; split contract + server / app + off-by-default switch; Lead reads the whole diff; deploy and keys are the owner's.

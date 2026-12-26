---
title: "Agent Governance: delivery stages"
doc_id: "AGENT-WORKFLOW"
doc_type: governance
lang: en
status: draft
version: "0.4.0"
updated: "2026-12-26"
authority: "SDP delivery strategy; AGENTS.md work policy. Process only: this page defines no product requirement"
owner_role: "Engineering lead"
approval_status: "not_approved"
---

# Agent Governance: delivery stages

> **Scope.** This is the Governance set: the governor that the agent system works under. It is not the whole agent system. Each agent role's prompt, each agent's own workflow and the sub-workflows for smaller jobs are a separate set, designed to be used together with this one. A document in that set may add detail; it may not relax a rule here.

This page defines the stages of a task and of a delivery when agents build Kohbor. It applies the SDP delivery strategy and the AGENTS.md work policy; where they differ, those documents win. The sprint plan is in SPRINT-ROADMAP.md.

**Design goal (owner direction, 2026-11-11).** The lead spends as little of its quota as possible on reading source code. Workers read and write the code. The lead reads contracts, briefs, reports and gate results, and reads code only where [Agent Routing](../governance/AGENT-ROUTING.md) section 5 requires it.

Related: [Agent Routing](../governance/AGENT-ROUTING.md), [Terms and documents](../governance/DOC-STRUCTURE.md), [Loops and enforcement](../governance/AGENT-CONTROLS.md), [Git policy](../governance/GIT-POLICY.md). **[Dxx]** = owner decision or proposed default, listed with the owner's words in [the decision record](../governance/records/2026-12-26-governance-owner-decisions.md). A Thai owner copy of the draft is in `coord:design/workflow-index-20261226/set/`; a change updates both. `coord:work/`, `coord:procedures/` and `coord:templates/` are in the ledger since 2026-12-27; a procedure is in force only with `status: active` (section 16).

## 1. Roles
| Role | Does | Must not | Registry role |
|---|---|---|---|
| Owner | decides section 8 item 1, tests on real machines | - | `owner` |
| Manager (the one lead who talks to the owner) | intake, assign, collect questions, report | approve on the owner's behalf, build | `lead` |
| Lead (holds the claim) | plan, delegate, check, integrate | write outside the claim | `lead` |
| Implementer | code, tests, docs per brief; write STATE | widen scope | `general-worker` |
| Reviewer | review the diff, report findings | fix what it reviews | `test-worker` |
| Build desk (only one) | queue, test branch, build, combined test sheet, record results | edit feature code, push, merge to `main` | new: `build-desk` |
| Reader | search, read, count, answer | edit files | `consultant` |
| Operator | routine work per a script-checkable procedure | write the repo, send messages | holds no claim |

- **Repo documents** (including `docs/features/`) are written by the Implementer under the Lead's claim. For the PM to write `docs/features/`, the owner must first change `AGENTS.md`.
- **Planner** is a hat the Lead wears for backlog breakdown, not another agent (AGENT-ROUTING §6).
- **Procedures** in `coord:procedures/`: Manager `manager`; Lead `lead-planning`, `lead-orchestration`; Implementer `implementer`; Reviewer `reviewer`; Build desk `build-desk`; Reader `reader`; routines `docs-drift`, `design`, `tester-mail`. Agent definitions: `.claude/agents/kohbor-{implementer,reader,build-desk}.md`; reviewer brief: `tools/agent/review-brief.txt`.
- **Procedure file:** a role or routine with its own method has a short file in `coord:procedures/` (from `coord:templates/PROCEDURE.md.template`). It may narrow central rules, never widen them.
- Manager and Build desk exist permanently; others are called per task. A small solo task may be Lead and Implementer. A session that opens its own claim is `lead`; a child session uses the claim its parent opened before start.

Model names and routes: [Agent Routing](../governance/AGENT-ROUTING.md) section 7 and the [Agent Registry](../governance/AGENT-REGISTRY.md) (`docs/governance/AGENT-REGISTRY.json`; query with `python tools/validate_agents.py --route <task type> --domain <id>`).

### 1.1 Agent types (two separate axes)
| | No persistent memory of its own | Persistent memory |
|---|---|---|
| **Headless** (works in the background, ends with a report) | Reader, Reviewer, Implementer called by a Lead (sub-agent, `codex exec`) | Operator in OpenBot |
| **Session the owner can open and talk to** | - | Manager, Build desk, Lead, mail-watching session (share the Claude Code project memory) |

- An Implementer holding a Task may be its own session; choose per `coord:procedures/lead-orchestration.md` step 2; unsure = headless.
- **Chat history is not persistent memory.** A headless agent starts without the caller's chat, so the brief must stand alone (a Claude Code sub-agent still receives the project memory index, which is not memory of its own). A Reviewer is never a fork of the author.
- **Memory may hold:** the owner's preferences about how agents work, and pointers to real files.
- **Memory must not hold:** task state, rules, approvals or decisions that are in no file, secrets, user or tester data.
- A headless agent writes no memory; it proposes in its report and the Lead writes.
- Memory against file: trust the file and fix the memory. Every task must be resumable with empty memory.

## 2. Routing rule

Moved to [Agent Routing](../governance/AGENT-ROUTING.md) sections 4 and 7. A test writer separate from the code writer still applies to R2 work (section 5 there).

## 3. Life of a task
1. **Understand:** read `AGENTS.md`, `docs/INDEX.md`, domain cards from `origin/main`. A card is a map; report conflicts with code or decisions.
2. **Classify:** Routing card per AGENT-ROUTING; stop at a stop gate.
3. **Existing work and impact:** record `EXISTING` and `IMPACT` (DOC-STRUCTURE §6).
4. **Claim:** `python tools/claim.py list`, open yours with `--tag <requirement id>` and `--session-id`. An expired claim is not free.
5. **Workspace:** the branch's worktree [D10]. Set `CARGO_TARGET_DIR` to this worktree's lane in every cargo command. Read/review needs no worktree.
6. **Do:** per brief; tests before code when behaviour has a clear contract; update STATE as you go.
7. **Verify and record:** pass the gates of AGENT-ROUTING; affected tests and docs in the same PR; finish AGENT-WORKFLOW 9.2 before the last commit (backlog row, `implementation_refs`/`evidence_refs`, regenerate RTM/SRS, domain card, `validate_domains.py` passes) **except closing the claim** (step 10, after merge).
8. **Queue** if anything is visible or audible in the app: fill the tester handoff, then section 13.
9. **Ship:** push, PR, merge on owner instruction.
10. **Close:** close the claim, update `registry\branches.json`, record results in the same tester handoff.

The 0.3.9 task patterns are withdrawn. The registry `pattern` labels read: T test worker, L implement, R review, Q read-only question.

## 4. Handoff brief

### Brief (any provider)
```text
GOAL:        wanted outcome, 1-2 sentences
CONTEXT:     files and requirement ids (paths, not copies)
WORKSPACE:   worktree, branch, claim name, cargo lane (read work: read-only)
SCOPE:       may edit / must not touch
ACCEPTANCE:  check commands and what counts as pass
RISK:        R0 | R1 | R2
```
- Standing worker rules: a test believed wrong gets a scope request, never an edit; never edit a domain card, the registry or a claim, report what they need.
- Add when relevant: `FAILURE` (behaviour on missing, stale or invalid input), `EVIDENCE_CLASS`.
- Work checked by `validate_agents.py --brief` still needs ROLE, TASK_TYPE, DOMAIN, MODEL.
- Report: DONE/PARTIAL/BLOCKED, changed files, commands and results, what did not run, open questions.
- Dependency change: the Lead reads `git diff Cargo.lock` every time.
- Every review finding is answered: accept / reject with reason / park.
- Cross-session handover: `F:\kohbor-coord\handoffs\TEMPLATE.md`.

## 5. Running a worker

The commands below are examples: `<worktree>` is the task's worktree, never the primary checkout (section 8), and the model and effort come from the Agent Registry route.

The lead launches workers non-interactively and in the background, then continues with the next brief. Brief, log and report files live in a run directory outside the repository. The durable record is the backlog row in SPRINT-ROADMAP.md and the commit.

```bash
codex exec -m gpt-6-luna -c model_reasoning_effort=high -s workspace-write -C <worktree> --color never --output-schema tools/agent/worker-report.schema.json -o "$RUN/S1-2.report.json" - < "$RUN/S1-2.brief.md" > "$RUN/S1-2.log" 2>&1
```

```bash
codex exec -m gpt-6-luna -c model_reasoning_effort=high -s read-only -C <worktree> --color never --output-schema tools/agent/worker-report.schema.json -o "$RUN/S1-3.report.json" - < "$RUN/S1-3.brief.md" > "$RUN/S1-3.log" 2>&1
```

- **Sandbox.** Writers run with `-s workspace-write`; questions and reviews run with `-s read-only`. The user-level Codex default on this machine is wider (`danger-full-access`). The lead passes the narrower mode on every launch. If a build cannot run inside `workspace-write`, the lead reports that to the owner and does not widen the sandbox on its own.
- **One writer.** Only one writing worker runs at a time in a worktree. A read-only reviewer or question may run beside it. Worktrees follow AGENTS.md, Work policy.
- **Fix rounds.** A returned task goes back to the same session with `codex exec resume <session-id>`, so the worker keeps its context and the lead sends only the findings. The session id is in the first lines of the log.
- **Reassess.** When a fix round produces no new evidence, the lead re-examines the brief, the specification and the environment before sending another round.

## 6. Acceptance gate

Risk levels and the R2 path list: [Agent Routing](../governance/AGENT-ROUTING.md) section 5. Gates and escalation: section 8 there. The lead runs the acceptance command itself on the resulting tree; a worker's claim that a check passed is not evidence. A changed path outside SCOPE fails the gate.

The acceptance command is one script, `tools/gate.py` (built in Sprint 0). It runs formatting, lints, tests, the frontend build and the specification validator, prints one line per check and at most 20 lines in total, and writes full logs to a file.

**Evidence classes.** A worker run produces source or synthetic evidence. Native observations, live matches, acoustic timing and resource/FPS measurements are separate classes that the owner's machine or certified hardware produces. The gate never converts one class into another.

## 7. Cost rules and sprint observations

The rules still in use are in sections 3 and 4. The cost rules and the Sprint 0 to 3 observations (sections 7.1 to 7.5) are kept unchanged in [the record](../governance/records/2026-12-26-agent-workflow-sprint-observations.md).

## 8. Rules that do not bend
1. Owner only: scope, requirements, acceptance thresholds, taste, rights and legal, money, push, PR, merge, release, deletion, live matches and native measurements. An agent acts only under an instruction that covers it. An open decision blocks only the work that names it.
2. Never open or send user/tester data, secrets or app logs beyond what the owner allowed. Outbound messages to outsiders need owner approval.
3. Open a claim before the first write. One writer per area.
4. Never write in the primary checkout `F:\kohbor`.
5. Never report a pass for what did not run; never substitute one evidence class for another (source, synthetic, native, live, acoustic).
6. An agent review is not owner approval.
7. Never lower a threshold, delete a test or count a skip as a pass.
8. Tier `top` only with owner approval for that task.
9. Test and release builds are made only by the build desk; nobody else writes `target\release` or opens the app while the owner may be using it. Until the `kohbor-build-desk` agent definition exists: do not build the release profile or write under `target\release` while the owner's build may be running; debug builds and tests are allowed.
10. Never add or upgrade a dependency the brief does not name.

Everything else is normal practice: adjust with a reason and say so in the report.

## 9. Domains, claims and handover

Added 2026-11-13 under the owner-approved Domain Steward design (process only: no requirement or product behaviour changes). Terms and files: [Domain Registry](../domains/README.md) (the registry of domains; not the requirement registry). A **steward** is a role held for one task by the lead that owns the domain's claim; it is not a long-running agent. Coordination state (claims, branch and worktree registry) lives outside the repository in `F:\kohbor-coord\`; its README is the format reference.

### 9.1 Task start (four reads, then a claim)

1. `AGENTS.md`, then `docs/INDEX.md` and `docs/domains/README.md`; read the card of every domain you will touch.
2. List the claim files in the coordination ledger. Do not open a claim whose `write_area` overlaps an active one, or for a task id that has an active claim or a `passed` backlog row. Work with no task id gets one first (SDP backlog template).
3. Create `<domain>__<task>.json` in `claims\` with "fail if exists" semantics. Fields: `domain`, `task`, `write_area`, `session`, `model`, `started`, `expires` (a day at most), `status`, `branch`, `worktree`, `note`. Only the lead claims; workers are covered by the lead's claim.
4. An expired claim does not free its area. Check whether the holder session still runs, then ask the owner before taking over.
5. The ledger is advisory, not a lock: only the exact same claim file name is refused. Qualify `write_area` by branch or worktree, so two claims on different branches do not collide.
6. Shared integration files (`package-manifest.json`, RTM, the SRS atomic section, `acceptance/spec-validation.json`, `docs/INDEX.md`, `docs/governance/CHANGELOG.md`) are written by every lead on its own branch. They are not exclusive to the governance claim; whoever merges regenerates the generated ones after the merge (`tools/update_manifest.py --apply`, `tools/render_requirements.py`). Exception (owner, 2026-12-24): a feature branch does not change `package-manifest.json`; there `--check` only confirms it was left alone and `--apply` writes nothing. It is refreshed against `main` in a manifest-only branch with `tools/update_manifest.py --apply --full`. `python tools/board.py` shows the work in flight and forecasts conflicts.

### 9.2 Task end (extends section 3 step 7, before the commit)

The lead that holds the claim does these in order; a task is not done until `tools/validate_domains.py` passes.

1. Backlog row in SPRINT-ROADMAP.md.
2. `implementation_refs` and `evidence_refs` in the registry; regenerate RTM and SRS.
3. `contracts/decisions.json` and the decision log, only if the owner decided something.
4. The card: add new artefacts, refresh `reviewed_sha256` of the artefacts the task read in full, rewrite "Now / Next / Blocked" if it changed, move answered questions out, set `verified_at_commit`. Empty when the task added no artefact and changed no status.
5. Manifest: leave it alone on a feature branch (section 9.1, item 6).
6. After the merge (section 3 step 10), not before the last commit: close the claim (`status: done`; the file is kept) and register any branch, worktree or private copy you created.
7. Memory: write nothing, unless the owner stated a preference about how agents should work.

Source-class evidence only: the validator says nothing about the application.

### 9.3 Branches, worktrees, private copies (preventive)

- Branch names, one branch per Task, worktrees, commits, pull requests and merges: [Git policy](../governance/GIT-POLICY.md) and AGENTS.md, Work policy. Tasks of one feature may share a branch; never one per review. Folder `<repo>-wt\<domain>__<task>__<session>` when you choose the location yourself.
- Start sessions on the existing checkout where you can: read-only sessions never need a worktree. The Claude desktop app can create a worktree for a session by itself (observed 2026-11-13: `.claude\worktrees\<name>`); the tool setting that prevents it is UNVERIFIED. A tool-created worktree is recorded with its reason in the same task, is reported to the owner, and a worktree above the limit in AGENTS.md needs the owner first. The janitor reports an unregistered one the same day.
- Private copies for comparisons: `<source>__cmp-<purpose>__<model>`, registered before creation with source, purpose, session and disposal condition.
- Push, pull request, merge and every deletion need the owner (section 8). After a merge the registry record becomes `merged`; `parked` needs a resume condition and a review date; `abandoned` needs the owner.

### 9.4 Janitor (report only)

`tools/janitor.py` lists branches, worktrees, stashes and registered private copies, joins them with the registry and the claims, and prints a report. It deletes, prunes and resets nothing and has no option to. Items it proposes (merged into main and origin, not checked out, no claim, nothing unpushed) need the owner's written decision for each item; no standing deletion authority exists. Run it after the merges of each test round (at the weekly delivery review if no round ran) and when a red flag is suspected: any unregistered item, more than 4 worktrees (primary, 2 feature, 1 build desk), more than 15 branches. Reports are stored outside the repository (`registry\janitor-reports\`).

### 9.5 Delegated approval (pilot)

Only WORK approval (code and documents) can be delegated, only by the owner, and only under a versioned charter `docs/domains/<id>/CHARTER.json` that the owner has confirmed (`enabled` true). Pilot: [governance](../domains/governance/CHARTER.json) only; it is written by an agent and ships disabled until the owner confirms it. R0 and R1 approvals follow the charter; an R2 approval is only what the charter allows and is always flagged for owner audit. A delegated approval never grants commit, push, pull request or merge authority. The kill switch is `"enabled": false` in a charter or a file `DELEGATION-OFF` in the coordination ledger; check both at task start and before each approval. If the ledger cannot be read, delegation is off. When it turns off, pending requests go to the owner and approvals already recorded are listed for re-audit. Records use exactly `agent_review`, `agent_delegated_approval` or `owner_approval`; never write an agent result as human or owner approval. The author, the reviewer and the approver are different sessions, and the reviewer is a different model from the author. Taste, rights and legal questions, merge to main, push or pull request, release, deployment, payments and deleting user data or unregistered work stay with the owner.

## 10. Doc agents and code agents (tiers, DEC-DOC-CODE-WORKFLOW-20261202)

Adopted on the owner's answers of 2026-12-02 ("ตามที่ร่าง" to the four points of `docs/governance/proposals/DOC-CODE-WORKFLOW-PROPOSAL.md`) and worded by the PM agent under the owner's delegation of 2026-12-03. Process only: no product requirement changes.

| Tier | Change | Who writes | Who checks | Doc update |
| --- | --- | --- | --- | --- |
| T0 | Typo, wording or link in docs only | Doc agent | `tools/update_manifest.py --check`, `tools/validate_domains.py` | itself |
| T1 | Doc follows existing code or decision (drift fix, board refresh, CARD or state.json) | Doc agent drafts in a worktree under the lead's claim | A different agent (read-only) checks against `main` and the running build; the owner reviews the PR | itself |
| T2 | Code change that changes behaviour a doc, board, requirement or UI screen describes | Code worker (T-L-R or L-R) | Test worker and gate | The same PR: the brief lists the affected docs and boards; a doc agent drafts the patch; the PR is not complete without it |
| T3 | New behaviour, requirement, scope, threshold, rights or UI taste | The owner decides first | The owner | A decision record, then T2 |

The code and the decision are the truth. A doc agent never decides what the app should do, and a code agent never edits a design board to match its code without a T1 review. When doc and code disagree, `main` wins and the difference is reported (AGENTS.md source order); the owner decides which side changes.

Rules:

1. A change under `apps/desktop/src/**` that adds, removes or moves something visible lists in its brief the boards and docs that describe it (`docs/design/visuals/**`, the UX-SPEC section, the domain card). The lead refuses acceptance without a patch or a written "no doc affected" reason (blocking, not a warning).
2. Doc agents read the code and the running app and quote file and line. Claims about the app carry an evidence class: source, synthetic, native or live. A board drawn from a source read is labelled source.
3. The author of a doc patch and its drift checker are different sessions, and the checker is a different model when one is available.
4. Design boards carry a header with the commit they were checked against and a link to `CURRENT-GAP.md`. A board with no header is treated as stale.
5. A doc agent cannot close a decision, change a requirement, threshold or scope, or mark a board approved. DEC-VISUALS stays owner-only.
6. A drift check runs after the merges of each test round (at the weekly delivery review if no round ran) and before an evidence build freeze (frozen build against boards and cards), report only.
7. Standing drift checker for UI docs: the permanent read-only agent `Frontend Steward` (named in the OpenBot agent registry `coord:registry/openbot-roster.md`; AGENT-REGISTRY here lists roles and routes only).

Not yet built: no tool checks board-vs-app drift automatically (`find_feature.py` and the ownership gate are planned in DEC-DOCS-STRUCTURE-20261201).

## 11. Local workflow guard (v0)

A Claude Code hook (`tools/hooks/claude/kohbor_guard.py`), installed by the owner with `install-guard.ps1` (administrator) under `C:\Program Files\ClaudeCode\` as managed settings (owner decisions W3, W5, W6 of 2026-12-25, coord report `2026-12-25-workflow-owner-decisions.md`). It does nothing until installed, and nothing outside a Kohbor checkout, `F:\kohbor-coord` and `F:\cargo-lanes`.

| Rule | What happens |
| --- | --- |
| Primary checkout `F:\kohbor` | Denied: file-tool and MCP writes into it, and git commands run there that change its branch or files (commit, switch or checkout away from `main`, rebase, merge or pull without `--ff-only`, am, apply, cherry-pick, revert, reset, restore, clean, rm, mv, stash push/pop/apply). Allowed: linked worktrees inside `.claude\worktrees\`, `.claude\launch.json`, fetch, `pull --ff-only`, `switch main`, read-only git |
| Guard and Claude settings | Denied: writes to the installed guard folder, `C:\Program Files\ClaudeCode\`, `GUARD-OFF`, `guard-log\`, `~\.claude\settings.json` and `settings.local.json`. The guard source in a worktree stays editable |
| Release or bundled desktop build (`cargo build --release`, `tauri build`, `tools/release/build_candidate.py`) | For sessions other than the `kohbor-build-desk` agent: logged only for 48 hours after install, then denied, and only if the log already holds a build identified as the build desk. Debug builds, tests, clippy and the gate are not affected |
| Subagent call (`Agent`, or its older name `Task`) from a Kohbor session | Denied: a fork; `opus` or `fable` unless the prompt names a task id `T-yymmdd-xxxx` with a file `F:\kohbor-coord\approvals\top\<task id>.md` (the owner's words, date and scope); no `model`, except `kohbor-implementer` and `kohbor-reader`, whose definitions carry one |
| Session start | Prints branch, primary or worktree, the branch's active claim and the guard state |

Every denial and log-only hit is one line in `F:\kohbor-coord\guard-log\YYYYMMDD.jsonl`. **Off switch:** the file `F:\kohbor-coord\GUARD-OFF` (created by the owner) allows everything and is announced at session start. **Removal:** `install-guard.ps1 -Uninstall`. After a change to the guard source the owner runs the installer again; the pre-push hook warns while the two differ.

**It is a reminder against mistakes, not a security boundary.** It does not see: writes made by a script, an interpreter or a .NET call (`python -c`, `[IO.File]::WriteAllText`), shell redirects or copy commands into the primary checkout (only git and the protected paths are read in shell commands), paths held in variables, aliases, a `preview_start` launch command, tools the matcher does not list, `GIT_DIR` pointed at the primary checkout, `git update-ref` on `main` from a linked worktree, a session that declares the `kohbor-build-desk` agent type, scripts that create `GUARD-OFF`, clear `guard-log\` or remove `DELEGATION-OFF` (the last five as reported by an agent review of 2026-12-26), sessions whose directory and targets are outside Kohbor, agents started by the Workflow tool, side sessions, Codex, OpenBot and other agent tools, and anything the owner types in a terminal. For a top model the hook knows only that the approval file exists, not who wrote it or what it covers. If the interpreter it was installed with is moved, the hook fails open: run the installer again.

## 12. Delivery
The owner sees what arrives when in one place: `coord:work/DELIVERY.md` (`coord:templates/DELIVERY.md.template`) [D14]. The order of steps and handovers: `coord:procedures/loop-delivery.md`, once `active`.
- The owner approves SC and exit gate before a row is broken down (owner, 2026-12-27).
- One row = one thing the owner can use or see, with AC, SC, target week, exit gate and owner tasks.
- Target week is an estimate. "Fast enough" must be a number before starting.
- Rows point to requirements and work files, not copies. `docs/delivery/SPRINT-ROADMAP.md` stays the milestone backlog, without dates.
- Manager edits the table; only the owner marks `accepted`.
- The Manager reviews at the start of each week (approved with the set for the trial, see the decision record); a row past its target week gets the reason and a proposal to the owner: move, cut scope or drop.
- A new idea is kept as an issue (not accepted work). The Manager plans a delivery round when no row is ready to start, or on owner instruction.

## 13. Build queue and test branch [D15]
Build desk method: `coord:procedures/build-desk.md`; steps and handovers: `coord:procedures/loop-test-round.md`, once `active`.
1. **Queue ticket = tester handoff** (`coord:handoffs/TESTER-TEMPLATE.md`), filled before queuing; button names, spoken lines and conditions from the code at that commit; add branch, commit, R, expected owner minutes. Anything checkable without opening the app is not queued.
2. The ticket commit must match STATE, else the build desk rejects it.
3. The build desk announces what is built together, alone or later, why, and the owner minutes, and waits for the owner to confirm the time (owner, 2026-12-27). It then merges the queue into a test branch, builds once, issues one combined sheet; at most 2 rounds a day (cap, not target). Never base other work on the test branch.
4. **A result is bound to** the test branch SHA, the file SHA-256 and the list of merged commits. A test build result is not release-build evidence.
5. **Fail or conflict:** that task is removed and returns to its session; rebuild the rest; retest only AC sharing files or behaviour with the removed task, plus AC of R2 tasks.
6. **Pass:** propose merge from the task's own branch; run the gate on `main` and compare its tree with the test branch. Same = the result holds for that source. Different = record the difference and retest it before release.
7. **BLOCKED / NOT RUN** (safe default from §8 items 5 and 7): never a pass; the work stays `in-test` and joins the next round; it merges only when the owner explicitly accepts the exception and that is recorded in the handoff.
8. **`main` breaks after a merge:** stop the next merge, the Manager tells the owner and proposes a PR reverting that merge for the owner to order, then open a `defect` Task (cause first, AGENT-CONTROLS §2.4).

### 13.1 Release and after
How to release lives only in `docs/operations/RELEASE-UPDATES.md`; this says who does what next.
1. **Starts** on owner instruction. The Manager proposes the list of `merged` work to include and has docs-vs-code drift checked first (AGENT-CONTROLS §3).
2. Work with a server or website: the server side that still serves old apps goes first; the owner deploys and records the post-deploy check.
3. The build desk makes a release candidate from `main`; the owner tests it with the runbook checklist. A Lab build does not substitute.
4. The owner publishes; the Manager records the version in the `DELIVERY.md` row. A row closes on a version number, not on `merged`.
5. Problem after release: AGENT-CONTROLS §2.4. The way back is a release with a higher version. When fixed, the Manager drafts a message to the reporter and the owner sends it.

## 14. Work file, STATE and takeover [D16]
Work file: `F:\kohbor-coord\work\<id>.md` (`coord:templates/WORK-ITEM.md.template`); when required: DOC-STRUCTURE §3. It names the claim; it does not copy claim data.

**Status:** `planned → in-progress → in-test → accepted → merged`, plus `blocked` (record what it waits for) and `dropped` (record why).
- Failed test → back to `in-progress` with the reason in STATE. Work with nothing to try in the app skips `in-test` and `accepted`.
- `dropped`: the reason goes in STATE after `open:`; close the claim with `--status abandoned`.

**STATE rules**
1. Write at the end of each step and before a long wait; commit work in progress often within your authority. Quota ends without warning.
2. Takeover: a claim held by another session is taken over only after asking the owner, expired or not (section 9.1 item 4; `AGENTS.md`). Then read the file, compare `git status` and commits; **if they differ, trust git**; take the claim and record from whom and when.
3. A returning holder reads first; if the claim is someone else's, do not write.
4. "done" needs command, exit code, SHA, and test count > 0 when the work has tests. A parent cannot close while a child is open.
5. STATE is short; it is a claim, not evidence.

**Provider stops or quota ends:** close the old worker → record done/left → fallback per AGENT-ROUTING §7 takes over in the same worktree under the same Lead claim (another session's claim: STATE rule 2) → none suitable: `blocked` with a resume condition. Reasons that live only in chat are lost, so put them in STATE.

## 15. Sessions, commits and approvals
- **Session:** open (bind task id and session id) → work, update STATE → deliver → Lead checks and summarises → archive.
- A chat may be **cleared** once STATE and commits are complete. **Named chats (Manager, Build):** when too long, write a summary and open a new chat with the same name (owner decision 2026-12-25, W1 in `coord:reports/2026-12-25-workflow-owner-decisions.md`).
- **Delete** chat/worktree/branch: owner approval per item [D12]. A session id is for looking back only, never a state store.
- **Commit:** under the authority the owner gave [D11]; format of branch, worktree, commit, PR, merge: GIT-POLICY only.
- **Approvals:** record real words, time, scope, recorder in `coord:reports/YYYY-MM-DD-<topic>-owner-decisions.md`.
- **superpowers** may be used inside a task; Kohbor rules win; R0 needs no plan or full review.

## 16. Adoption
The set took effect when it was merged to `main` on the owner's order (PR 444, 2026-12-26). State on 2026-12-27: steps 1, 2 and 7 are done; step 3 has the agent definition, not the worktree and lane; steps 4, 5 and 6 are open.

**To install or do** (drafts and patches: `coord:design/workflow-index-20261226/`):
1. Ledger: copy `en/procedures/` to `coord:procedures/` and the ledger templates from `en/templates/` (`WORK-ITEM`, `DELIVERY`, `TEST-ROUND`, `MICRO-TASK`, `PROCEDURE`, `LOOP`, `IMPROVEMENTS`, `DOC-REGISTRY`) to `coord:templates/`; create `coord:work/` with `DELIVERY.md`. The ledger's `.gitignore` is an allowlist: add the three folders, or they are not versioned.
2. Update `coord:handoffs/TESTER-TEMPLATE.md` (`patches/05-ledger-tester-template.diff`): it still says to write after merge. Until then `AGENTS.md` governs: fill it before queuing.
3. Build desk: create the `kohbor-build-desk` agent definition, its worktree and cargo lane (section 8 item 9 applies until then).
4. Bring old worktrees within the limit (each removal needs the owner) and align the janitor's limit line.
5. The owner approves each procedure before it is `active`.
6. References to old section numbers that only the owner or a later change may edit: `docs/domains/governance/CHARTER.json`.
7. Done: `validate_agents.py --brief` accepts a brief with `TIER: light` that names Haiku, for the task types whose registry route marks that alternative `light`.

**Transition rule (approved by the owner, 2026-12-26; see the decisions record).** Branches, worktrees and claims that exist when the set takes effect are not violations. The limits apply to new work. Cleanup needs the owner's decision for each item.


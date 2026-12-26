---
title: "Terms, structure and documents"
doc_id: "DOC-STRUCTURE"
doc_type: governance
lang: en
status: draft
version: "0.1.0"
updated: "2026-12-26"
authority: "AGENTS.md; DOCUMENT-CONTROL. Process only"
owner_role: "Governance lead (integration owner)"
approval_status: "not_approved"
---

# Terms, structure and documents

Process only; `AGENTS.md` wins on conflict. **[Dxx]** = owner decision or proposed default, listed with the owner's words in [the decision record](records/2026-12-26-governance-owner-decisions.md). Agents read this English copy; a Thai owner copy of the draft is in `coord:design/workflow-index-20261226/set/`; a change updates both. `coord:work/`, `coord:procedures/` and `coord:templates/` are in the ledger; what is in force: AGENT-WORKFLOW section 16.

## 1. Structure (kept = exists, new = proposed)
```text
F:\kohbor  (repo)
  AGENTS.md                     kept  rules
  contracts/                    kept  requirements, needs, decisions, schema, event catalog
  docs/INDEX.md                 kept  only index
  docs/{product,requirements,design,security,quality,delivery,operations,data,diagrams}/   kept
  docs/governance/              kept  DOCUMENT-CONTROL, DECISION-LOG, proposals/, records/
  docs/domains/<id>/            kept  CARD.md + state.json
  docs/features/<slug>/         new   new features only
      feature.md                required
      design.md                 when new screen, cross-system (XL) or multi-module design
      verification.md           generated; no generator yet; never hand-written
  templates/                    kept  adr.md, feature-spec.md (proposed replacement: short feature.md + design.md)
  .github/                      new   pull_request_template.md, ISSUE_TEMPLATE
F:\kohbor-coord  (ledger)
  claims/ registry/ handoffs/ reports/ design/   kept
  work/<id>.md, work/DELIVERY.md                 new
  templates/                                     new   ledger templates
  procedures/<name>.md, work/IMPROVEMENTS.md     new
```

## 2. One home per kind of information
| Information | Home |
|---|---|
| Product need / requirement | `PRD.md` + `product-needs.json` / `requirements.json` + `SRS.md` (RTM generated) |
| **Behaviour AC** | the requirement (`AC-<requirement id>`); cite the id, never restate criteria or numbers |
| Decision (ADR = DEC) | `DECISION-LOG.md` + `contracts/decisions.json`; no second ADR numbering |
| Owner approval words | `coord:reports/`, copied to `governance/records/` when the repo must cite them (DOCUMENT-CONTROL 6.1) |
| Feature behaviour | new: `docs/features/<slug>/feature.md`; existing: files in `docs/design/` |
| Cross-subsystem design | `docs/design/` |
| Events and GSI | `event-catalog.json`, `docs/data/*.json` |
| Who owns an area | domain card (map, not evidence) |
| Owner preferences about how agents work | the tool's memory (only this and pointers, AGENT-WORKFLOW §1.1) |
| Deliverables and target week | `coord:work/DELIVERY.md` |
| Milestone backlog | `docs/delivery/SPRINT-ROADMAP.md` |
| Status of current work / who holds it | `coord:work/<id>.md` / `claims/` |
| Procedure | `coord:procedures/<name>.md` |
| Loop: who follows whom, what is handed over, when it stops | `coord:procedures/loop-<name>.md`; the order lives only there |
| RCA, reviews, dated reports | `coord:reports/` |
| Problems not yet worked | GitHub issue |
| Test results | combined sheet in `coord:handoffs/`; requirement evidence is a commit-bound receipt cited in the RTM |
| Models/routes | `AGENT-REGISTRY.json` (meanwhile AGENT-ROUTING) |

New behaviour with no requirement goes under Open questions in `feature.md` and is not implemented until the owner decides.

## 3. Required documents
| Work | Work file | `feature.md` | `design.md` | Other |
|---|---|---|---|---|
| S, one session | optional | no | no | PR |
| S queued for test or handed over; M | yes | if new behaviour | no | PR |
| L | yes (per Task) | yes | if several components | delivery row |
| XL | yes | yes | yes: cross-system contract, staging test, rollback, owner tasks | delivery row |
| R2 (any size) | yes | by size | by size | |

- **DEC:** hard to reverse, affects a contract or several domains, or the owner chose between options.
- **Cause record:** every bug in code merged to `main` or released: CAUSE section of the work file (no work file: the issue). Problems in your own unmerged work: STATE is enough.
- **Full RCA:** data loss/leak or security; crash, hang or will not start; recurrence; touches R2; needed a rollback or feature off; or cause unknown after the first pass [D22].
- **Change request:** per AGENT-ROUTING §0 stop gates; store in `docs/governance/proposals/`.
- **Issue:** work not finished this session, or a tester report (issue = symptom; status lives in the work file).
- **Tester handoff:** anything visible or audible in the app (AGENT-WORKFLOW §13).

## 4. Templates (required headings live only in the template; delete unused Optional parts)
In the repository: `templates/feature.md`, `design.md`, `adr.md` (DEC draft), `change-request.md`, `rca.md`, `.github/pull_request_template.md`, `.github/ISSUE_TEMPLATE/task.md`. In the ledger (`coord:templates/`): `WORK-ITEM`, `DELIVERY`, `TEST-ROUND`, `MICRO-TASK`, `PROCEDURE`, `LOOP`, `IMPROVEMENTS`.

## 5. Names, ids, links
| Thing | Id | Points up to |
|---|---|---|
| Requirement / DEC / AC | existing: `CORE-001`, `DEC-...`, `AC-CORE-001` | `PN-` |
| Feature (delivery row) | `F-261226-a3f9` (date + 4 random) | requirement |
| Task | `T-261226-7c1e` = work file name | Feature, requirement |
| Task-only criterion (not behaviour) | `T-261226-7c1e/AC2` | Task |
| Commit | SHA + line `Task: T-261226-7c1e` | Task |
| Build | short SHA + file SHA-256 | merged commits |
| TestRun | `TR-<short sha>-<n>` in the combined sheet | Build and AC |

- Trace up: failed AC → TestRun → Build → commit → Task → Feature → Requirement; trace down by searching the same id. A separate fix for a failed AC = new Task.
- No `:` in ids (not a valid file name on Windows or for `claim.py`).
- `relations`: start with `part_of`, `implements`, `depends_on`; store upward links only.
- `[[T-261226-7c1e]]` wiki links in the ledger; repo docs use relative links `validate_spec.py` can check; cite the ledger with `coord:`.
- Feature folders `kebab-case` (e.g. `multi-device-signin`). **Never `FEAT-001` / `RCA-001`**: `validate_domains.py` FAILs when they appear in a card.
- Repo docs are English with the existing front matter; Thai drafts stay in the ledger.

## 6. Search before writing; impact radius
**Before creating (`EXISTING`):** search Thai and English terms in INDEX, requirements, decisions, `docs/`, coord reports and code; record terms, hit count, what you extend. If a home exists, edit or link it.
**Before changing (`IMPACT`):** search the ids and paths to be changed and record what is affected.

| Changing | Search | Must |
|---|---|---|
| code | the path in `docs/`, cards, `implementation_refs` | update docs describing it, or say why unaffected |
| requirement, DEC, document | the id in `docs/`, `contracts/`, `coord:work/`, code, `git log --grep` | tell Tasks that cite it; retest changed AC, old results void |
| cross-system contract | callers on both sides | is XL |

Code and docs change in the same PR (`Documents updated` is a required field).
**Today's limit:** manual search only; no index or graph, no code→docs checker, and id search does not show which code calls which.

## 7. What checkers already enforce (read from code, not run)
- `tools/validate_domains.py` **FAIL:** `.md` not linked from INDEX nor a card artefact (except `CARD.md`); missing card/state; nonexistent requirement, DEC, task prefix, domain; two domains `governing` one file; a card with secret/email/URL/drive path or too long. **WARN/STALE:** old card, expired claim, requirement without primary domain.
- `tools/validate_spec.py`: broken relative links, unbalanced code fences, PRD/SRS/RTM mismatch.
- **Not checked:** headings, `relations`, ledger work files, document completeness by size. The Reviewer checks.

## 8. Migrating what exists
1. No bulk move, rename or rewrite; add metadata when the content is next edited.
2. Before the first `docs/features/` folder: add a Features heading to INDEX, assign an owning domain, `git add`, then `tools/update_manifest.py --check`.
3. `templates/` and `.github/` change in a separate PR.

One folder per feature is borrowed from zuri-ai-docs-lab (owner decision 2026-12-26). A generated `verification.md` will show which code and tests are tied to a requirement; it is **not** a test pass.

## 9. Terms (one word, one meaning)
| Term | Meaning | Kohbor example |
|---|---|---|
| **Policy** | must / must not | `AGENTS.md` |
| **Headless** | agent that works in the background and reports (AGENT-WORKFLOW §1.1) | sub-agent, `codex exec` |
| **Session** | a chat the owner can open and talk to (AGENT-WORKFLOW §1.1) | Manager, Build desk |
| **Memory** | what survives across chats; not chat history (AGENT-WORKFLOW §1.1) | Claude Code memory folder |
| **Governance** (nickname Governor) | central rules: classify, delivery stages, gates | files AGENT-WORKFLOW, AGENT-ROUTING, DOC-STRUCTURE, AGENT-CONTROLS, GIT-POLICY |
| **Procedure** | one role's steps (Antigravity calls this a workflow) | `tester-mail`, `build-desk` |
| **Loop** | who follows whom, what is handed over, when it goes back or stops; people or agents walk it | `LOOP-TASK` |
| **Workflow** | only a machine-runnable node graph | an OpenBot graph |
| **Skill** | know-how an agent loads | superpowers |
| **Routine** | a schedule that starts a procedure or workflow | mail rounds, 4 windows a day |
| **Gate** | a checkpoint that must pass | before / after a Task |
| **Hook / Guard** | mechanism enforcing a gate or policy | `kohbor_guard.py`, pre-push |

**Existing name clashes (repo files are not renamed)**
- `docs/delivery/AGENT-WORKFLOW.md`: keep file name and `doc_id` (guard, registry and other docs cite it); only the title becomes "Agent Governance: delivery stages". Refer to it by full file name.
- GitHub Actions is a real workflow: always say "CI workflow".
- The `governance` domain and `docs/governance/` are document areas, not this rule set; say "central Governance" when unclear.
- `tools/gate.py` is a script used in a gate, not the whole gate.
- Document tiers T0-T3 (AGENT-WORKFLOW §10) are not model tiers; Phase, Wave, Sprint are delivery groups, not loops or routines.
- "skill" in `UX-SPEC` is a hero skill; in agent docs write "agent skill" if unclear.
- "procedure" in the type column of `docs/INDEX.md` is a measurement method and needs no §10 metadata.

## 10. Document id, metadata and registry (proposed, owner asked 2026-12-26, not approved)
**The one id is the existing `doc_id`** (about half of the `.md` files on `main` have it, no duplicate seen; no tool checks it).
- `UPPER-KEBAB`, unique, never renamed or reused, no sequence numbers like `FEAT-001` (`validate_domains.py` rejects them in cards). Procedures, loops and workflows use the same field (`PROC-TESTER-MAIL`, `LOOP-<SLUG>`, `WF-<SLUG>`); there is no second id field.

| Field | Rule |
|---|---|
| `doc_id`, `title` | as above |
| `doc_type` | exactly one: `policy`, `governance`, `procedure`, `loop`, `workflow`, `template`, `requirement`, `feature`, `design`, `decision`, `change-request`, `rca`, `test`, `runbook`, `data-spec`, `report`, `record` |
| `tags` | zero or more from a short list kept in the registry schema; never replaces `doc_type`, `domain` or `status` |
| `domain` | id from the domain registry |
| `status` | `draft` / `active` / `suspended` / `superseded` / `retired` |
| `version` | bump when content or steps change |
| `owner_role` | role or agent-definition id, **never a session id** |
| `approved_by` | only a real owner approval with the record path; else `none` |
| `updated` | date |
| `relations` | stored in one direction; back links are generated |
| `supersedes`, `superseded_by` | `doc_id@version` |
| `lang`, `paths` | Thai and English copies share one `doc_id`; `paths: {en, th}`; agents read `en` |
| `trigger` | procedure/loop/workflow only: routine and time, event, or "owner instruction" |
| `uses` | loop only, one line `[A, B]`: the procedures and loops it runs, in order; a procedure never points back |

- **Registry:** `docs/governance/DOC-REGISTRY.json`, generated from front matter, **never hand-edited** (shape: `coord:templates/DOC-REGISTRY.json.template`). `docs/INDEX.md` stays the only index people read. Non-markdown items (e.g. OpenBot graphs) register with a `location`.
- **Backfill:** add when the file is next edited; no mass edit. Ledger documents use the same fields. Generator and check are CHK-9 (AGENT-CONTROLS); not built.
- **Approved so far** (owner, 2026-12-27): `doc_type: loop`, `LOOP-` ids and `uses`. The rest of this section is still proposed.
- `active` requires `approved_by`; a new version replaces only when `active`. Old procedure versions stay at `coord:procedures/archive/<doc_id>@<version>.md`.
- **Who ran a procedure** comes from run records (`tools/run_record.py`); meanwhile put `doc_id@version` in `--note`.

**Clashes with what exists (not fixed; at next edit or the owner's pick)**
1. `status: historical` is used by 1 file and is not in the list: add it or map to `retired`.
2. Existing files carry `approval_status` and `authority`: keep them; `approved_by` is added and must not contradict them. Some use `owner` for `owner_role`.
3. Records under DOCUMENT-CONTROL 6.1 are "copied unchanged", so they cannot gain front matter: register them by `location`.
4. Domain cards have their own fields (`card_version`, `verified_at_commit`) and a validator: try before adding fields.
5. Work files use `id: T-261226-7c1e`, not `UPPER-KEBAB`: a work id, not a `doc_id`, and not yet registered.
6. Templates with a sample `doc_id` must be skipped by the generator.

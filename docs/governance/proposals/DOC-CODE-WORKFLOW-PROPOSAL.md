---
title: "Doc agents vs code agents: tiered workflow (proposal)"
doc_id: "DOC-CODE-WORKFLOW-PROPOSAL"
version: "0.1.0"
owner: "Governance lead (integration owner)"
status: "draft"
updated: "2026-12-02"
approval_status: "not_approved"
authority: "Agent proposal (process only) by the PM agent. AGENTS.md, AGENT-WORKFLOW.md and contracts/decisions.json are owner-reserved. Nothing here is applied. Only the owner can adopt it."
---

# Doc agents vs code agents: tiered workflow

**Proposal, not a decision, not applied.** It would add a section 10 to `docs/delivery/AGENT-WORKFLOW.md` and one decision record (id proposed: `DEC-DOC-CODE-WORKFLOW-20261202`, status `proposed` until the owner words it). No product requirement changes.

## 1. Problem (observed, source class)

- Docs drift from the app between versions. Example from 2026-12-02: the Command Deck Live board still showed an events panel in the card grid and had no second-monitor layouts, while the app had removed the event feed (`deck/EventFeed.tsx` is mounted nowhere) and has a left/right second-monitor setting. Found by a person, not by a check.
- Doc agents (read-only helpers, drafts) and code agents (Codex workers under T-L-R / L-R) follow different rules today, and nothing says when a code change must pull a doc change with it.

## 2. Tiers

| Tier | Change | Who writes | Who checks | Doc update |
| --- | --- | --- | --- | --- |
| T0 | Typo, wording, link in docs only | Doc agent | `tools/update_manifest.py --check`, `validate_domains.py` | itself |
| T1 | Doc follows existing code or decision (drift fix, board refresh, CARD / state.json) | Doc agent drafts in a worktree under the lead's claim | Drift check by a different agent (read-only) against `main` and the running build; owner reviews the PR | itself |
| T2 | Code change that changes behaviour a doc, board, requirement or UI screen describes | Code worker (T-L-R or L-R) | Test worker + gate | **Same PR**: the code worker's brief lists the affected docs / boards (found via the owner of the area and `find_feature.py` when it exists); a doc agent drafts the patch; PR is not complete without it |
| T3 | New behaviour, new requirement, changed scope, threshold, rights, UI taste | Owner decides first | Owner | Decision record, then T2 |

Rule of thumb: **the code and the decision are the truth; a doc agent never decides what the app should do, and a code agent never edits a design board to match its code without a T1 review.** When doc and code disagree, `main` wins and the difference is reported (AGENTS.md source order); the owner decides which side to change.

## 3. Pipeline for T1 / T2

```mermaid
flowchart LR
  A[Trigger: code PR or drift report] --> B[Lead opens claim, names write area]
  B --> C{Tier}
  C -->|T1| D[Doc agent drafts patch from main + running build]
  C -->|T2| E[Code worker implements with tests]
  E --> D
  D --> F[Second agent, other model: drift check read-only]
  F -->|mismatch| D
  F -->|ok| G[Lead: gate, manifest, validators]
  G --> H[PR for owner]
  H --> I[Owner reviews and merges]
```

## 4. Rules (proposed wording for AGENT-WORKFLOW section 10)

1. A change under `apps/desktop/src/**` that adds, removes or moves something visible must list in its brief the boards and docs that describe it (`docs/design/visuals/**`, UX-SPEC section, domain card). The lead refuses acceptance without a patch or a written "no doc affected" reason.
2. Doc agents read the code and the running app; they quote file and line. Claims about the app need a class: source, synthetic, native or live. A board drawn from a source read is labelled source.
3. The author of a doc patch and its drift checker are different sessions; the checker uses a different model when one is available.
4. Design boards carry a header with the commit they were checked against and a link to `CURRENT-GAP.md` (list of known differences from the app). A board with no header is treated as stale.
5. A doc agent cannot close a decision, change a requirement, threshold or scope, or mark a board "approved". DEC-VISUALS stays owner-only.
6. A drift check runs at every sprint exit and before an evidence build freeze (frozen build vs boards and cards), report only.

## 5. What the owner decides

1. Adopt tiers T0 to T3 as written, or change the table.
2. Rule 1: block acceptance of T2 code PRs without a doc patch (stricter) or only warn (lighter).
3. Whether `Frontend Steward` (permanent, read-only, UI layer) is the standing drift checker for UI docs, as a named role in AGENT-REGISTRY.
4. Wording and id of the decision record.

## 6. Not verified

- No tool yet checks board-vs-app drift automatically (`find_feature.py` and the ownership gate are planned in DEC-DOCS-STRUCTURE-20261201, not written).
- Whether the doc-team bots can run needs the owner to grant them Full access (not granted).
- Other teams' practice (how frontend or docs-as-code teams split this) was not researched here; the tiers come from this repository's own rules (AGENTS.md, AGENT-WORKFLOW sections 2, 3, 8, 9).

## 7. Next step if approved

PR from a new branch: `docs/governance/proposals/DOC-CODE-WORKFLOW-PROPOSAL.md` (this text), then, after the owner's words, section 10 of AGENT-WORKFLOW and the decision record in `contracts/decisions.json` + DECISION-LOG. Needs a claim; there are already 11 worktrees, so the PM would reuse an existing one or ask before adding another.

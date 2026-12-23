---
domain: governance
tier: A
card_version: 3
verified_at_commit: a8b636b
verified_on: 2026-11-25
verified_by: "Codex worker; reviewed listed source changes, not human or owner approval"
---

# Governance: document control, registries, tools, agent process

A map, not evidence. Integration owner of every other domain: shared contracts, generated files and these process documents change only through the paths below.

## 1. Purpose and boundary

- Owns: `docs/governance/**`, `docs/INDEX.md`, `docs/domains/**`, `docs/delivery/AGENT-WORKFLOW.md`, `docs/delivery/SPRINT-ROADMAP.md`, `AGENTS.md`, `contracts/requirements.json`, `contracts/decisions.json`, `contracts/product-needs.json`, generated RTM, SRS atomic section and manifest, `tools/*.py` and `tools/tests/**`.
- Must not touch: product behaviour; a requirement statement without the owner; voice or licence rights.
- Interfaces: every domain card is written back by the claim holder at task end through this domain's handover rule (docs/delivery/AGENT-WORKFLOW.md section 9). Registry rows without a card are answered here: `release-ops`.
- Outside the repository: the coordination ledger (`coord:`), with claims and the branch/worktree/private-copy registry. Its README is the format reference.

## 2. Owner decisions

- Decided: DEC-COMMERCE-INTENT, DEC-NAME, DEC-DOCS-STRUCTURE-20261201, DEC-DOC-CODE-WORKFLOW-20261202. contracts/decisions.json

## 3. Now / Next / Blocked

- NOW: increments I0 to I3 and the domain-stewardship baseline are recorded in the change history and current workflow; the earlier branch-only status is obsolete (docs/governance/CHANGELOG.md; docs/delivery/AGENT-WORKFLOW.md).
- NOW: the everyday gate runs governance tool tests and the domain validator, reporting stale cards; `--sprint-exit` adds `--fail-on-stale` with the default 40-commit limit, to be applied after one clean sprint, which has not run yet. tools/gate.py; tools/validate_domains.py; docs/governance/AGENT-REGISTRY-DESIGN.md
- NOW: build-level native and owner acceptance is tracked in the roadmap, separately from source/document checks. docs/delivery/SPRINT-ROADMAP.md
- NOW: one charter exists, disabled until the owner confirms it; no delegated approval has been made, I0 to I3 await the owner, and the I1 and I3 exit criteria are not yet met. docs/domains/governance/CHARTER.json
- NOW: the agent registry, router, brief lint, claim tool, generated map and run records are documented in the registry design; unmarked claims are report-only, while claims opened with the registry check are enforced. docs/governance/AGENT-REGISTRY-DESIGN.md; tools/validate_agents.py; tools/check_claim_scope.py
- NOW: the janitor reports branches, worktrees, stashes and registered private copies and proposes per-item owner decisions; it deletes nothing. docs/delivery/AGENT-WORKFLOW.md; tools/janitor.py
- Unverified: the I4 freshness/generated-card plan and `state_delta` worker field have no current corroborating source; the registry only names I5 prompt-copy work. docs/domains/README.md; docs/delivery/AGENT-WORKFLOW.md
- NEXT: I5 includes a repository copy of the consultant prompt skeleton; the registry does not specify the destination or a five-summons acceptance. docs/domains/README.md
- BLOCKED: review and merge of this branch, every push, and any branch or worktree removal wait for the owner. AGENTS.md
- Unverified: review remains stale; subjects and shortstats for 646 write-area commits were inspected, but not every changed artefact diff or claim line; no review stamp or hash was refreshed. tools/validate_domains.py

## 4. Open questions

- Q-GOV-1 (owner: governance lead, raised 2026-11-13; identity conflict confirmed 2026-11-24): local AGENTS.md says only the display name is decided and technical identity remains unfrozen, while DEC-NAME and the identity contract say otherwise; reconcile before treating the manifest as frozen. Also reconcile roadmap sprint numbering with REMAINING-SYSTEM-DESIGN section 5 and the A-1..A-9 range with A-10 (AGENTS.md; contracts/product-identity.json; docs/delivery/SPRINT-ROADMAP.md; docs/design/REMAINING-SYSTEM-DESIGN.md; docs/governance/DECISION-LOG.md).
- Q-GOV-3 (owner: governance lead, raised 2026-11-13): AGENTS.md assigns shared generated files to one integration owner, while Agent Workflow section 9.1 says every lead writes them on its own branch; confirm the current manifest rule. AGENTS.md; docs/delivery/AGENT-WORKFLOW.md

- Q-GOV-5 (owner: governance lead, raised 2026-11-24): the registry design retains historical Terra test/review wording while the current workflow selects `luna-high` for the test worker; clarify which statements are historical and which define the active route (docs/governance/AGENT-REGISTRY-DESIGN.md; docs/delivery/AGENT-WORKFLOW.md).

## 5. Artefacts

Machine list: [state.json](state.json). Process: AGENTS.md, DOCUMENT-CONTROL, DECISION-LOG, AGENT-WORKFLOW, SPRINT-ROADMAP, the registry and this charter. Alpha/update handoff: ALPHA-LAUNCH, UPDATER, RELEASE-UPDATES. Tools: gate, validators, manifest, janitor.

## 6. Traps and lessons

- The spec validator needs the `jsonschema` package for complete schema checks; `tools/validate_spec.py` reports PARTIAL when it is unavailable (tools/validate_spec.py).
- `tools/validate_spec.py` prints its JSON result by default and writes a receipt only with `--report`; `tools/update_manifest.py --apply` refreshes the tracked-tree manifest and `--check` verifies it (tools/validate_spec.py; tools/update_manifest.py).
- Claims expire on paper only (docs/delivery/AGENT-WORKFLOW.md section 9.1). A second checkout of the repository is a new worktree for the desktop app: register it.
- The handover rule records memory only for an owner preference about agent work; it does not establish memory as a source for repository facts. docs/delivery/AGENT-WORKFLOW.md
- A card line without an id or a path is deleted at review (docs/domains/README.md section 2).

## 7. Who may write, how to claim, how to ask

- One claim per task in the coordination ledger; the holder is the steward of record for the domains it touches and writes their cards at task end.
- Ask: this card, then the registry, then a read-only consultant, then the owner for decisions and anything under the charter's "always the owner" list.

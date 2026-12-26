---
domain: host-core
tier: B
card_version: 6
verified_at_commit: 25120d82
verified_on: 2026-12-01
verified_by: "PM subagent (OpenBot), source read only; not human or owner approval"
---

# Host core: game-state intake and the Tauri host shell

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card.

## 1. Purpose and boundary

- Owns: `crates/kohbor-gsi`, `crates/kohbor-gsi-capture` (dev spike tool), and in `apps/desktop/src-tauri/src` intake, containment, settings, status, instance, secrets, atomic, lib, main, plus `analytics/` and `replay_library/` (state.json; docs/domains/README.md).
- R2 review: the lead reads the full diff for the trust-boundary paths named in [AGENT-ROUTING section 5](../../governance/AGENT-ROUTING.md); R2 is a review tier, not a write-area list (docs/governance/AGENT-ROUTING.md).
- Must not touch: `audio/`, `media/`, `host.rs` (`events-audio`); renderer `apps/desktop/src/**` (`ui-overlay`).
- Interfaces: `events-audio` (intake feed); `ui-overlay` (runtime-status, own-snapshot, settings-patch, Analytics host APIs UI-025/UI-026 and Live minimap UI-027) (docs/design/ANALYTICS-HOST-API.md; DEC-MINIMAP-LAST-SEEN-20261206).
- Analytics conversations are per-match UUIDv7 folders of display-text JSON Lines, removed with the match; one usage line per provider request goes to UTC-month files that hold no match identity and outlive the match (at most 24 files); old `chat.json` and `ledger.json` migrate on first use ([ANALYTICS-HOST-API](../../design/ANALYTICS-HOST-API.md), `apps/desktop/src-tauri/src/analytics/conversations.rs`, `apps/desktop/src-tauri/src/analytics/usage.rs`).
- Shared integration: `lib.rs` is in this host-core write area but also wires account, audio/media, capture, P-HEALTH and voice modules; `commands.rs` is assigned to events-audio (docs/domains/README.md section 1; `apps/desktop/src-tauri/src/lib.rs`).

## 2. Owner decisions

- Decided: DEC-NAME, DEC-OWN-SNAPSHOT-2-1, DEC-UPDATE-ENDPOINT, DEC-OWN-SNAPSHOT-OBSERVED-20261201, DEC-RESOURCE-BUDGET-DEFER-20261130, DEC-GSI-FIFTEEN-BLOCKS-20261205, DEC-GSI-DIFF-DUPLICATES-20261205, DEC-NATIVE-EVIDENCE, DEC-MINIMAP-LAST-SEEN-20261206 (contracts/decisions.json; docs/governance/DECISION-LOG.md).
- Decided: DEC-REPLAY-INTEGRATION, DEC-REPLAY-AUTO-PARSE, DEC-REPLAY-AUTOFETCH, DEC-POSTGAME-BREAKDOWN, DEC-ANALYTICS-V2, DEC-LANE-EXPECTATION, DEC-UX-REVIEW-20261125 (docs/design/REPLAY-PIPELINE.md; docs/design/LANE-EXPECTATION.md).
- Proposed: DEC-GSI-INTAKE (docs/design/GSI-INTAKE-SPEC.md).
- Open: DEC-INTERFACES (contracts/decisions.json).
- Decided: DEC-GSI-LOCAL-SESSION-20261223 (docs/design/GSI-INTAKE-SPEC.md section 6).
- A missing settings file means locale `en`; a saved `th` or `en` is never replaced by the default (DEC-APP-LANGUAGE-20261223; apps/desktop/src-tauri/src/intake.rs; apps/desktop/src-tauri/src/settings.rs).

## 3. Now / Next / Blocked

- GSI intake and host trust-boundary ownership map to [GSI-INTAKE-SPEC](../../design/GSI-INTAKE-SPEC.md), `apps/desktop/src-tauri/src/intake.rs` and `apps/desktop/src-tauri/src/host.rs`; M1 records an auth-rejection visibility gap while runtime status remains `listening`, with no host signal or owner identified (DEC-GSI-INTAKE; docs/delivery/M1-STATUS.md).
- The no-match-id GSI session rule is a local, in-memory session with no match-history or last-finished record (DEC-GSI-LOCAL-SESSION-20261223; docs/design/GSI-INTAKE-SPEC.md section 6).
- Replay discovery, parse queue, manual re-parse, retention and host commands map to [REPLAY-PIPELINE](../../design/REPLAY-PIPELINE.md), `apps/desktop/src-tauri/src/replay_library/` and `apps/desktop/src-tauri/src/analytics/` (DEC-REPLAY-AUTO-PARSE; DEC-REPLAY-AUTOFETCH; DEC-REPLAY-INTEGRATION; DEC-POSTGAME-BREAKDOWN).
- Current-build owner/native acceptance and remaining host gates are pending in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (DEC-NATIVE-EVIDENCE). GSI assumptions remain open at their source (GSI-INTAKE-SPEC section 10.1; M1-STATUS); resource ceilings are governed by DEC-RESOURCE-BUDGET-DEFER-20261130 (QUALITY-002).
- UI-027 is the implemented read-model contract for last-seen enemy marks, and the Live minimap source plus top-bar dead-state consumer are wired. Remaining qualification is binding AC-5 to a map build under the per-map-build rule and completing full native/live acceptance (UI-027; DEC-MINIMAP-LAST-SEEN-20261206; [TOPBAR-SPEC](../../design/TOPBAR-SPEC.md); `crates/kohbor-gsi/src/last_seen_calibration.json`).
- DATA-007 implementation and synthetic-test modules are `crates/kohbor-gsi/src/config.rs`, `crates/kohbor-gsi/src/strict_json.rs` and `crates/kohbor-gsi/tests/fifteen_blocks.rs`; generated GSI data views are reached by pointer only: docs/data/README.md and docs/data/spec-view.html (DATA-007; DATA-005).
- `update_manifest_origin` in `contracts/product-identity.json` is still null although DEC-UPDATE-ENDPOINT is decided; track Q-HC-5 and [UPDATER](../../design/UPDATER.md).
- P18 reviewed the 16 changed documents listed here; source code and write-area diffs were outside this document review and remain unverified here (docs/domains/host-core/state.json).

## 4. Open questions

- Q-HC-1 (owner: engineering lead, raised 2026-11-12): how to close the slow-drip residual risk on the intake listener; add a revision-conflict code to the error catalog? (docs/delivery/M1-STATUS.md section 4 item 4)
- Q-HC-2 (owner: governance lead, raised 2026-11-12): should a hero mismatch renew freshness and the sequence? Spec sections 4 and 5 are ambiguous (docs/delivery/M1-STATUS.md section 3.3).
- Q-HC-3 (owner: governance lead, raised 2026-11-13): who owns cross-domain changes to `lib.rs`? `commands.rs` is assigned to events-audio; `lib.rs` remains in host-core's write area while wiring account, audio/media, capture, P-HEALTH and voice modules (docs/domains/README.md section 1; `apps/desktop/src-tauri/src/lib.rs`).
- Q-HC-4 (owner: governance lead, raised 2026-11-24): AGENTS.md and the naming text in DECISION-LOG say technical identity remains delegated/unfrozen, while the DEC-NAME record, later DECISION-LOG text and product-identity.json say it is frozen (AGENTS.md; contracts/decisions.json; contracts/product-identity.json; docs/governance/DECISION-LOG.md).
- Q-HC-5 (owner: product owner, raised 2026-11-24): the identity contract leaves the update origin null until the online service is released, while UPDATER and the release runbook name a public endpoint and DEC-UPDATE-ENDPOINT is decided; reconcile which source is binding before updating the manifest (contracts/product-identity.json; docs/design/UPDATER.md; docs/operations/RELEASE-UPDATES.md).

## 5. Artefacts

Machine list: [state.json](state.json). Governing: GSI-INTAKE-SPEC, M0-PLAN, M1-STATUS (docs/design, docs/delivery). Reference: DERIVED-STATS, REPLAY-PIPELINE, REPLAY-ENGINE-PROVENANCE, ANALYTICS-HOST-API, LANE-EXPECTATION, TOPBAR-SPEC, ANALYTICS-LAYOUT-IMPLEMENTATION, ALPHA-LAUNCH, UPDATER, RELEASE-UPDATES, AGENT-WORKFLOW section 6, product-identity.json, DECISION-LOG (docs/design/TOPBAR-SPEC.md).
- Read-only facts for the first-use GSI setup steps (`gsi_setup_facts`, `apps/desktop/src-tauri/src/gsi_facts.rs`) have synthetic tests only; no window calls them and no native check has run (docs/design/GSI-INTAKE-SPEC.md section 9.1).

## 6. Traps and lessons

- `gsi_setup` writes into the Dota folder; no check or test may click it, and the owner's build may hold the same data directory and port, so start no second app instance (docs/delivery/M1-STATUS.md section 3, 3.2).
- Another application's config claims port 3000; the port is chosen at first setup, persisted, and must stay in 3000-3010 (docs/design/GSI-INTAKE-SPEC.md section 10.1; M1-STATUS 3.2).
- A failed admission must not renew freshness or consume a sequence number; freshness comes from monotonic arrival time taken after the body is complete (docs/delivery/M1-STATUS.md section 3.2).
- Compare Steam library locations by resolved path, not text (docs/delivery/M1-STATUS.md section 3.2).
- Synthetic payloads stay in `crates/kohbor-gsi/tests`; unknown stays unknown, never a default (docs/delivery/M0-PLAN.md section 6; AGENTS.md).
- Set the owned `CARGO_TARGET_DIR` in the same command as every cargo call and read the `Cargo.lock` diff after any dependency change (docs/governance/records/2026-12-26-agent-workflow-sprint-observations.md sections 7.2, 7.4).
- Hang and crash records come from `src/diag`: only the instance that owns the guard may call `start_evidence`, and the PDB of each tester build must be kept or its addresses cannot be read (docs/design/HANG-CRASH-EVIDENCE.md).

## 7. Who may write, how to claim, how to ask

- The lead holds the claim; the PM and its named documentation agents may update this card and state.json under the AGENTS.md delegation (AGENTS.md; docs/delivery/AGENT-WORKFLOW.md).
- Ask: this card, then a read-only consultant over the governing documents, then the owner for decisions and native or live runs (docs/domains/README.md section 3).

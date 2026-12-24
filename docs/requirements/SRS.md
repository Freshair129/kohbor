---
title: "Software Requirements Specification"
doc_id: "SRS"
status: "draft"
version: "0.3.8"
updated: "2026-11-21"
owner: "Product Owner"
approval_status: "not_approved"
---

# Software Requirements Specification (SRS)

## 1. Introduction

### 1.1 Purpose

This SRS defines observable behavior, data boundaries, quality attributes and constraints for **Kohbor / เกาะเบาะ**, a new Windows desktop companion for Dota 2. It guides engineering, verification and acceptance.

The [PRD](../product/PRD.md) defines needs, outcomes, scope and priorities; this SRS translates them into verifiable obligations. The owner selected the product name. The builder defines its visual identity and unresolved stable technical identifiers without changing functionality, permissions or acceptance.

### 1.2 Scope and document status

The full MVP covers local telemetry, admitted visible-screen observations, deterministic warnings, event media, control window and passive overlay, manual advice, local voice conversation, local history/memory, bounded summaries and explicit local highlights recording. Team-status sharing between signed-in players, private social coordination, the edge quick panel (UI-009), the hero pick card with consented public statistics (UI-010, STATS-001–003), and the deck draft strip (UI-012) are extensions. Premium authority and advanced services remain deferred unless explicitly scheduled.

The first demonstration is a limited delivery milestone, not completion of the full MVP. Action-damage analysis remains subject to its recorded scope/data decision. Game injection, hidden enemy data, automatic gameplay actions, cloud voice/memory processing and inherited product compatibility are outside this baseline.

Version 0.3.7 is a reviewable draft. The owner-selected name is recorded; the requirements baseline, implementation and native/live acceptance have not been approved. Its organization follows conventional requirements-engineering practice; no formal standards-conformance certification is asserted.

### 1.3 References and document relationships

| Document | Responsibility |
|---|---|
| [PRD](../product/PRD.md) | Product objectives, scope, priorities and success |
| [SAD](../design/SAD.md) | System boundaries, components and architectural decisions |
| [SDD](../design/SDD.md) | Detailed algorithms, state machines and design |
| [ICD](../design/ICD.md) | Interfaces, messages, errors and compatibility |
| [DDD](../design/DDD.md) | Logical data, ownership, persistence and migrations |
| [NFR](../quality/NFR.md) | Quality budgets, environments and measurement definitions |
| [Test Plan](../quality/TEST-PLAN.md) | Verification procedures and evidence |
| [RTM](RTM.csv) | Requirement-to-design/test/evidence traceability |

Accepted owner decisions and PRD scope constrain this SRS. The [requirements registry](../../contracts/requirements.json) is the structured representation of its detailed requirement register, maintained at the same baseline. It has no independent authority over the PRD or accepted decisions. Generated tables and fixtures cannot expand permissions. A conflict stops the affected work until the governing decision and documents are reconciled; unrelated approved work may continue.

### 1.4 Terms and conventions

| Term | Meaning |
|---|---|
| SHALL / MUST | Required behavior within the stated scope |
| SHOULD / MAY | Recommendation / permitted implementation choice |
| GSI | Game State Integration: permitted local game telemetry |
| CV | Computer vision applied to admitted visible images |
| PTT / STT / TTS | Push-to-talk / speech recognition / speech synthesis |
| Admitted observation | Input passing source, identity, session and validity checks |
| Fresh / stale / unknown | Current admitted value / expired prior value / no admitted value |
| Estimated | Derived through a declared method; not directly observed |
| Session epoch | Native generation fencing work belonging to a match context |
| Complete session | Session satisfying the finalized completion-evidence contract |
| Base / premium | Presentation capabilities, not additional data permissions |
| Certified configuration | Exact environment supported by recorded acceptance evidence |
| RTM | Requirements Traceability Matrix |

## 2. Overall description

### 2.1 Product perspective and context

The native host owns admission, critical decisions, audio, cancellation, protected operations and resource accounting. The control window presents configuration and inspection; the transparent overlay and HUD present passive gameplay information and remain click-through under UI-001. UI-010 uses the passive overlay during the draft. UI-009 permits one separate orb window with bounded mouse hits and no keyboard focus.

Local gameplay is independent of account, cloud, premium and relay availability. Missing coverage remains unavailable. Read-only integration neither controls the game nor obtains hidden enemy state.

### 2.2 User classes

| User class | Principal need |
|---|---|
| Signed-in player, offline | Start and use local functions offline within the offline validity period (CORE-001) |
| Active player | Receive timely, non-disruptive evidence-based information |
| Voice/advice user | Obtain local answers with explicit capability/failure states |
| Returning player | Inspect local history and control retained memory |
| Consenting teammate | Share limited own vitals with authorized peers |
| Signed-in social user | Manage private relationships and invitations |
| Maintainer/validator | Produce reproducible builds and verifiable releases |

Roles do not merge consent, source ownership, account authorization or subscription authority.

### 2.3 Operating environment

The initial acceptance target is Windows x64: Windows 10 build 19045 and Windows 11 build 26100; live 5v5 All Pick Ranked/Unranked; vision at 1920×1080, 16:9, primary display, 100% DPI, default bottom-left minimap and borderless fullscreen. Additional configurations require their own evidence.

Tauri/Rust, React/TypeScript and WebView2 form the baseline architecture. Exact versions are locked during initialization. The NFR document defines reference hardware and measurement conditions. A second-screen control window does not certify capture across arbitrary monitors or DPI settings.

### 2.4 Assumptions and dependencies

Affected capabilities depend on telemetry, capture permissions, supported devices, licensed media and reproducible model/catalog artifacts. Models need feasibility/quality evidence; optional services need authorization and operational contracts.

Missing prerequisites produce unavailable states, not simulated success. Dependencies and safe interim behavior belong in the [decision register](../../contracts/decisions.json).

## 3. External interface requirements

| Interface | Boundary and governing detail |
|---|---|
| Game input | Loopback telemetry and owned integration configuration; read-only screen capture |
| Human interaction | Control window, passive overlay, keyboard, microphone and audio output |
| Optional public hero statistics | V1 suggestions fetch fixed public tables at most four times/day with no user- or match-specific data; filter locally. The separate pick-card request carries own hero ID and optional manually selected bracket only |
| Local storage/media | Settings, journals, snapshots, verified packages and clips |
| Local recording | Explicitly started, authenticated loopback OBS control |
| Advice services | On-device processing; separate consent and closed projection for optional cloud |
| Peer/social services | Native-owned team transport; independently authorized account broker |
| Updates/authoring tools | Trusted signed updates and bounded local installation requests |

The ICD freezes endpoints, payloads, units, authentication, limits, timeouts, idempotency and versioning. Draft schemas are incomplete protocols; UI controls cannot grant native/server authority.

## 4. Logical data requirements

The DDD defines settings, sessions, observations, events, catalogs, summaries, memory, media, clips, memberships and account records, including ownership, keys, lifetime, consumers and deletion.

Applicable facts carry source, availability, age and generation. Unknown differs from zero/known-empty. Match time, monotonic durations and durable timestamps are distinct. Transient peer/voice data cannot enter history or cloud through incidental serialization.

Persistence requires versioning, atomic updates, recovery and retention. Memory erasure survives restart without rebuilding forgotten aggregates. Logical entities do not each require a database table.

## 5. Requirement organization

The register contains **92 stable IDs**, with scope, priority, obligation, failure behavior, acceptance scenario, evidence class, contracts and dependencies. Moving documents does not change IDs.

| Classification | Interpretation |
|---|---|
| Functional | Observable behavior, state transitions and failure responses |
| Quality | Measurable latency, resources, recognition quality, usability and reliability |
| Constraint | Required environment, technology boundary, protocol or permitted source |
| Security/privacy | Authorization, consent, confidentiality, integrity and lifecycle invariants |

Classification may overlap; prefixes identify domains. Scope differs from priority; requirement acceptance differs from implementation evidence. Behavior/scope changes require a decision and impact analysis.

## 6. Verification and traceability

Use inspection, analysis, demonstration and testing as specified in the Test Plan. Schema, unit, socket, browser, native, live-game, acoustic and resource evidence establish different claims.

The RTM connects PRD needs, SRS IDs, design/interfaces, tests and evidence bidirectionally. Changes update this chain to expose unsupported implementation or untested obligations.

Record NOT_RUN, PASS, FAIL, SKIP or INDETERMINATE with revision, environment, method, expected/actual results and limitations. Missing evidence cannot pass. Quality thresholds and sampling definitions come from the accepted baseline and NFR, not retrospective test tuning.

## 7. Open decisions, review and approval

Open model, interface, session, retention, media-trust, voice-buffer, risk-admission, recording-budget and service decisions identify affected requirements and closure evidence. Resolve them before affected integration/acceptance, without weakening defaults.

Baseline approval requires product scope, engineering feasibility/interfaces and verification coverage reviews. Record actual reviewers, dates and decisions. Release approval additionally requires applicable native/live and operational evidence; none is claimed here.

## Diagram correspondences

The [diagram catalog](../diagrams/README.md) supplies controlled architectural, data and behavioral views. Its mappings appear in the RTM and detailed rows below. DGM-002, DGM-004, DGM-005 and DGM-017 predate DEC-EDGE-ORB and DEC-PICK-STATS. Use the revised text for those extensions until the four views are regenerated. The figures supplement the same baseline; their arrows and short guards cannot broaden a permission or replace a complete textual requirement.

## 8. Atomic software requirements

<!-- BEGIN GENERATED REQUIREMENTS -->

This controlled section and the structured registry represent the same requirements baseline. Edit an atomic row through the registry, regenerate, and review the complete SRS context for consistency. The registry is an authoring mechanism, not a higher authority. Acceptance scenarios are test designs; new-application evidence is NOT_RUN until actual execution is recorded.

### CORE

#### CORE-001 — Sign-in before use, account-independent local operation after

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-MON-ACCOUNT-REQUIRED-20261211

**Product needs:** PN-001, PN-021 · **Primary design:** CMP-STARTUP · **Design components:** CMP-STARTUP

A user shall sign in before use, and the first launch on an installation shall need the network. After that the local core shall start without network or paid entitlement from the stored session for as long as the offline validity period lasts: 30 days from the last successful online refresh of the session. When the validity has run out, when the clock was set back, or when the server reports the session revoked, the application shows a sign-in-needed state. While the application is in that state, the whole control UI except the sign-in screen and every player-facing output (overlay, orb, HUD, draft strip, timers, announcer, voice, alerts) stop; intake, the tray, Quit and the updater never stop, and local data on disk is kept. The gate never locks during a match (Draft to PostGame): the lock waits for the end of PostGame, the sign-in browser is not opened during a match and sign-out is refused during a match. Any Google account may sign in (no tester allow-list) and the gate logic does not depend on the provider. The local core shall never depend on a paid entitlement. The gate ships as the build flag `required-signin`, off by default in the code on main; it is turned on for the next alpha build (alpha.6) only after its native-gate slices pass and the owner has run a native test, and until a shipped build has it on the alpha keeps optional sign-in (DEC-REQUIRED-SIGNIN-GATE-20261216).

**Failure behavior:** Do not lock gameplay functionality behind an entitlement check or behind a network call after the first sign-in; the only locks are expired validity and revocation, and neither takes effect during a match. Within validity no dialog appears when the network is down. Account work runs on its own worker and is never awaited by intake, overlay or alert paths. First launch with no network shows an honest sign-in-needs-the-network state and starts nothing it cannot honestly run. A hidden or bypassed gate that leaves an output running while the application is gated also fails.

**AC-CORE-001:** Given an installation that has signed in once and now has no network and is within its 30-day offline validity, an installation whose validity has run out or whose clock was set back or whose session the server revoked, a cold installation that has never signed in (with and without network), and a match that is active when validity runs out or when sign-in is needed; when the player starts the application, or the validity or the session ends while it runs; then the installation within validity starts and its local setup, permitted intake, overlay and available local functions are usable with account services shown unavailable and without any prompt; after expired validity, a clock set back or revocation, and for a never-signed-in installation, the control window shows only the matching sign-in screen and every player-facing output stops while intake, the tray, Quit and the updater keep running and local data is kept; the never-signed-in installation without network shows that sign-in needs the network; during an active match nothing locks, no browser is opened for sign-in, sign-out is refused and the lock follows the end of PostGame; account work runs on its own worker and intake, overlay and alert paths never await it.

**Verification:** synthetic, native, live; procedures TP-01, UAT-01; status NOT_RUN.

**Open dependencies:** DEC-ALPHA-AUTH-DEVIATION, DEC-PRIVACY-LEGAL, DEC-MON-AGE-20261211, DEC-SIGNIN-FALLBACK.

**Elaboration:** [PRD.md](../product/PRD.md), [SAD.md](../design/SAD.md)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-007](../diagrams/source/DGM-007-startup-sequence.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd), [DGM-018](../diagrams/source/DGM-018-release-update.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### CORE-002 — Resource containment before UI

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-005 · **Primary design:** CMP-STARTUP · **Design components:** CMP-STARTUP, CMP-PERFORMANCE

The application shall establish the 25% Windows CPU Job Object cap before creating UI or sidecars.

**Failure behavior:** Do not continue with an uncontained runtime.

**AC-CORE-002:** Given job creation, configuration or assignment fails; when startup is attempted; then the application records a safe error and exits with code 1 before WebView or sidecar creation.

**Verification:** synthetic, native, live; procedures TP-01, TP-13, UAT-05; status NOT_RUN.

**Elaboration:** [PRD.md](../product/PRD.md), [SAD.md](../design/SAD.md)

**Contracts:** [runtime-status.schema.json](../../contracts/runtime-status.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-007](../diagrams/source/DGM-007-startup-sequence.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### CORE-003 — Account transitions preserve local state

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-001 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL, CMP-STARTUP

Account signout, revoke or switch shall invalidate account requests and credentials while preserving local gameplay/history.

**Failure behavior:** Never allow an old account response to populate the new account. Account work runs on its own worker and is never awaited by intake, overlay or alert paths.

**AC-CORE-003:** Given a local match is active with an optional signed-in account; when the account is revoked or switched; then protected account operations stop and late account results are discarded; valid local core continues; account work runs on its own worker and intake, overlay and alert paths never await it.

**Verification:** synthetic, native, live; procedures TP-01, UAT-01; status NOT_RUN.

**Elaboration:** [PRD.md](../product/PRD.md), [SAD.md](../design/SAD.md)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### CORE-004 — Owned integration configuration

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-001 · **Primary design:** CMP-INGEST · **Design components:** CMP-INGEST, CMP-STARTUP

Game integration setup shall write only its owned config and verified chosen loopback port.

**Failure behavior:** Port exhaustion or write failure returns an actionable error without overwriting unrelated files.

**AC-CORE-004:** Given ports 3000 through 3010 contain occupied and free candidates; when setup selects an available configured port; then the app and owned game config agree; unrelated game configuration is preserved.

**Verification:** synthetic, native, live; procedures TP-01, UAT-01; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-GSI-INTAKE.

**Elaboration:** [PRD.md](../product/PRD.md), [SAD.md](../design/SAD.md), [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md)

**Contracts:** [runtime-status.schema.json](../../contracts/runtime-status.schema.json), [user-settings.schema.json](../../contracts/user-settings.schema.json), [settings-patch.schema.json](../../contracts/settings-patch.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### CORE-005 — Supported matrix is explicit

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-001 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-STARTUP

The product shall label mode, OS and capture configurations outside the evidence matrix unverified or unsupported.

**Failure behavior:** Do not reinterpret an unsupported mode as the default supported mode.

**AC-CORE-005:** Given an untested mode or vision geometry is selected; when a source-dependent conclusion would be shown; then the unsupported capability is identified and independent valid local capabilities remain available.

**Verification:** synthetic, native, live; procedures TP-01, UAT-01; status NOT_RUN.

**Open dependencies:** DEC-GSI-INTAKE.

**Elaboration:** [PRD.md](../product/PRD.md), [SAD.md](../design/SAD.md), [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md)

**Contracts:** [runtime-status.schema.json](../../contracts/runtime-status.schema.json)

**Diagram views:** [DGM-013](../diagrams/source/DGM-013-match-lifecycle.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### DATA

#### DATA-001 — Freshness boundary

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-INGEST · **Design components:** CMP-INGEST

Own-source data shall be fresh only while admitted source age is at most 2000ms.

**Failure behavior:** Withdraw live assertions when stale; do not fabricate a new observation.

**AC-DATA-001:** Given a valid own observation at age 2000ms followed by age 2001ms; when the UI consumes both snapshots without a new source observation; then the first may be fresh and the second is stale; invalid input and polling do not renew the age.

**Verification:** synthetic, native; procedures TP-02, UAT-02; status NOT_RUN.

**Open dependencies:** DEC-GSI-INTAKE.

**Elaboration:** [DDD.md](../design/DDD.md), [ICD.md](../design/ICD.md), [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [event.schema.json](../../contracts/event.schema.json), [runtime-status.schema.json](../../contracts/runtime-status.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-019](../diagrams/source/DGM-019-source-freshness.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### DATA-002 — Unknown is not zero

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-INGEST

Missing, invalid and unverified values shall remain explicitly unavailable.

**Failure behavior:** Never use parser defaults to imply alive, safe, ready or known empty.

**AC-DATA-002:** Given HP is absent in one sample and genuinely zero in another; when read models are built; then missing HP becomes unknown/null and admitted zero remains zero.

**Verification:** synthetic, native; procedures TP-02, UAT-02; status NOT_RUN.

**Elaboration:** [DDD.md](../design/DDD.md), [ICD.md](../design/ICD.md), [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-019](../diagrams/source/DGM-019-source-freshness.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### DATA-003 — Own-source admission

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-INGEST · **Design components:** CMP-INGEST

Own-player conclusions shall require supported game scope, actual playing activity and verified active local ownership. From an admitted supported payload, expose map.radiant_score, map.dire_score and signed map.clock_time as separate bounded renderer fields; preserve negative clock values before the horn, keep each field independently unknown or invalid when absent or malformed, and never replace unknown with zero. The existing combined score may remain an internal sum but shall not substitute for either team score.

**Failure behavior:** Keep own-player source unavailable when ownership or supported scope is unverified; selected-unit data is not proof of ownership. Missing or invalid map scores and clock remain independently unknown or invalid and are never filled with zero or inferred from the combined score.

**AC-DATA-003:** Given an authenticated supported playing payload with verified or unverified local ownership, and map radiant_score, dire_score or clock_time independently missing, valid or malformed; when source admission and renderer projection are evaluated; then unverified ownership cannot supply own-player or peer vitals; verified map observations expose Radiant score, Dire score and signed clock separately, missing or malformed fields remain independently unknown or invalid, negative pre-horn time is preserved, and no unknown value becomes zero.

**Verification:** synthetic, native; procedures TP-02, UAT-02; status NOT_RUN.

**Open dependencies:** DEC-GSI-INTAKE.

**Elaboration:** [DDD.md](../design/DDD.md), [ICD.md](../design/ICD.md), [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [event.schema.json](../../contracts/event.schema.json), [runtime-status.schema.json](../../contracts/runtime-status.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-013](../diagrams/source/DGM-013-match-lifecycle.mmd), [DGM-019](../diagrams/source/DGM-019-source-freshness.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### DATA-004 — Session and clock fences

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-INGEST · **Design components:** CMP-INGEST

Session/source changes shall fence late work without treating every regressed clock as a new match.

**Failure behavior:** Preserve authoritative watermark/identity through temporary invalidity; require actual session evidence.

**AC-DATA-004:** Given an old response and regressed input arrive after a new session epoch; when consumers evaluate pending work; then old work is rejected and event baselines cannot generate false new-match cues.

**Verification:** synthetic, native; procedures TP-02, UAT-02; status NOT_RUN.

**Open dependencies:** DEC-GSI-INTAKE.

**Elaboration:** [DDD.md](../design/DDD.md), [ICD.md](../design/ICD.md), [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [event.schema.json](../../contracts/event.schema.json), [runtime-status.schema.json](../../contracts/runtime-status.schema.json)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-013](../diagrams/source/DGM-013-match-lifecycle.mmd), [DGM-019](../diagrams/source/DGM-019-source-freshness.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### DATA-005 — Enemy observation boundary

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-VISION · **Design components:** CMP-VISION, CMP-INGEST

Enemy visibility and positions shall derive only from admitted visible capture data, or, for the UI-027 last-seen display only, from the admitted GSI `minimap` block, which lists only the enemies the player's team can see (DEC-MINIMAP-LAST-SEEN-20261206).

**Failure behavior:** Unknown coverage cannot be labeled safe.

**AC-DATA-005:** Given game telemetry contains no enemy position and capture is unavailable; when the live field renders enemies; then no current position or hidden enemy stats are invented.

**Verification:** synthetic, native; procedures TP-02, UAT-02; status NOT_RUN.

**Elaboration:** [DDD.md](../design/DDD.md), [ICD.md](../design/ICD.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### DATA-006 — Static game data provenance

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-INGEST · **Design components:** CMP-INGEST

Static hero/item/ability data shall identify patch, source revision/hash and verified coverage. A delivered table shall carry its build, source run identifier, schema version and file hashes, and shall contain numbers and identifiers only. A delivered text and image set shall carry its build, source run identifier and file hashes, and each text value shall keep the source it had in the dataset.

**Failure behavior:** No guessed damage formula or patch compatibility.

**AC-DATA-006:** Given a catalog lacks a known patch or class validation; when advice or skill UI requests those facts; then the facts are marked partial/unsupported and not described as latest.

**Verification:** synthetic, native; procedures TP-02, UAT-02; status NOT_RUN.

**Open dependencies:** DEC-GAME-DATA.

**Elaboration:** [DDD.md](../design/DDD.md), [ICD.md](../design/ICD.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### DATA-007 — GSI block request and never-read fields

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-GSI-FIFTEEN-BLOCKS-20261205

**Product needs:** PN-002 · **Primary design:** CMP-INGEST · **Design components:** CMP-INGEST

The intake shall request the 15 GSI blocks the game registers (provider, map, player, hero, abilities, items, buildings, draft, wearables, events, minimap, roshan, couriers, neutralitems, league) and not allplayers. A field of a block shall be read only when a read-model contract names it. Other players' chat text, the league block's match id (league.match_id), cosmetic ids, player names and account ids shall never be read, logged, stored or sent, and no raw payload shall be persisted.

**Failure behavior:** A block the game does not send is absent, never filled with a default; a payload over the intake body limit is rejected as today without raising the limit. A repeated key inside the top-level diff blocks previously and added is accepted with the last value (DEC-GSI-DIFF-DUPLICATES-20261205); a repeated key anywhere else still rejects the payload.

**AC-DATA-007:** Given the owned GSI configuration is rendered and a real fifteen-block payload is admitted; when the configuration text and the read lists are checked; then the configuration lists exactly the 15 blocks and no allplayers, every captured path is classified, and the chat text, league match id, cosmetic ids, player name and account id are on the never-read list.

**Verification:** synthetic, native; procedures TP-02; status NOT_RUN.

**Elaboration:** [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md), [README.md](../data/README.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Diagram views:** [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### VISION

#### VISION-001 — Calibrated capture admission

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-VISION · **Design components:** CMP-VISION

Vision shall require healthy frames, matching session and validated minimap geometry.

**Failure behavior:** Preserve valid telemetry-only operation.

**AC-VISION-001:** Given capture changes monitor, size or minimap layout; when a frame arrives under an old calibration; then the old frame/coordinates are rejected and calibration readiness is explicit.

**Verification:** synthetic, native, live; procedures TP-02, UAT-02; status NOT_RUN.

**Elaboration:** [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [NFR.md](../quality/NFR.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Diagram views:** [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-013](../diagrams/source/DGM-013-match-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VISION-002 — Missing requires continuing coverage

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-VISION · **Design components:** CMP-VISION

A missing-enemy episode shall require prior observed presence and continued valid coverage.

**Failure behavior:** Do not interpret empty/no frames as observed absence.

**AC-VISION-002:** Given an enemy was observed and the camera then stops yielding valid frames; when time passes beyond 5 seconds; then coverage becomes unavailable and no missing or all-clear assertion is manufactured.

**Verification:** synthetic, native, live; procedures TP-02, UAT-02; status NOT_RUN.

**Elaboration:** [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [NFR.md](../quality/NFR.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Diagram views:** [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VISION-003 — Certified class coverage

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-VISION · **Design components:** CMP-VISION

Vision shall expose the actual set of certified hero classes.

**Failure behavior:** Pooled model accuracy cannot certify an individual class.

**AC-VISION-003:** Given an unvalidated class is detected; when identity is presented; then the class is marked unknown/unverified rather than silently accepted.

**Verification:** synthetic, native, live; procedures TP-02, UAT-02; status NOT_RUN.

**Elaboration:** [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [NFR.md](../quality/NFR.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VISION-004 — Capture source separation

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-011 · **Primary design:** CMP-VISION · **Design components:** CMP-VISION, CMP-RECORDER

OBS recording shall not replace the accepted critical DXGI source without a distinct measured source-admission decision.

**Failure behavior:** A recorder or candidate virtual-camera failure cannot erase valid GSI.

**AC-VISION-004:** Given OBS is enabled for recording; when live vision continues; then the selected critical capture route remains explicit and accidental double capture is avoided.

**Verification:** synthetic, native, live; procedures TP-02, TP-11, UAT-11; status NOT_RUN.

**Open dependencies:** DEC-GAME-DATA.

**Elaboration:** [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [NFR.md](../quality/NFR.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-003](../diagrams/source/DGM-003-deployment.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VISION-005 — In-game top-bar life state, identity, ally ultimate dot and respawn number

**Scope:** extension · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-TOPBAR-CV

**Product needs:** PN-002, PN-003 · **Primary design:** CMP-VISION · **Design components:** CMP-VISION, CMP-RISK

While admitted fresh GSI reports GAME_IN_PROGRESS, the host shall read the ten in-game top-bar portrait boxes from the same duplicated frame as the minimap and publish, per slot and in memory only, a life state of alive, dead or unknown, a hero identity or unknown, for ally slots an ultimate-dot state of ready, ready_no_mana, not_ready or unknown, and for a slot read dead a respawn number in seconds or unknown read from the on-screen timer, each with observation class, observation time, frame generation and session epoch. Sending the derived facts to Kohbor's server is governed by ONLINE-001 to 003 and DEC-TOPBAR-CV as amended on 2026-12-12; the read itself never leaves memory.

**Failure behavior:** Low confidence, a failed structural check, stale or occluded frames, an unsupported output, a disconnected or unloaded slot, unknown own team (for ally fields), or a disabled setting yields unknown; unknown is never alive, dead or ready, a past value is never shown as current, respawn seconds are never computed from a formula, and a top-bar failure never delays the minimap or changes capture freshness.

**AC-VISION-005:** Given a supported 1920x1080 100 % live or bot match with the setting on; when an enemy dies, respawns, disconnects, and the top bar is covered; then that slot reads dead only while the portrait is observed desaturated with a timer strip present, alive only when observed saturated, unknown when covered, disconnected or below confidence; a respawn number is admitted only when read from the timer and plausible against the previous read, and is unknown otherwise; a dark dot reads not_ready without a cause, and no enemy ult field exists unless the frames show one and the owner approves it; nothing is written to disk or network; turning the setting off clears all top-bar fields within one cycle; and the minimap cycle rate is not reduced by more than the measured and reported top-bar cost.

**Verification:** synthetic, native, live; procedures TP-14, UAT-13; status NOT_RUN.

**Open dependencies:** DEC-RISK-DETAIL, DEC-MODELS.

**Elaboration:** [TOPBAR-SPEC.md](../design/TOPBAR-SPEC.md), [DRAFT-BAR-SPEC.md](../design/DRAFT-BAR-SPEC.md)

**Implementation freedom:** Choose the classical matcher, digit templates, thresholds and cycle rate after measurement and before any accuracy run; do not alter the phase gate, sinks, unknown semantics, the no-formula rule for respawn seconds or the minimap's priority.

### ALERT

#### ALERT-001 — Native independent warning path

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-ALERT · **Design components:** CMP-ALERT, CMP-RISK

Critical warnings shall be decided and admitted in native deterministic code without waiting for cloud, model, renderer or relay. In the overlay a critical warning is never hidden or delayed: when an event banner is showing, the banner keeps playing but yields (moves up 8 % of its height and shrinks to 88 % over 180 ms) and a compact critical strip, 40 px at 1080p and scaled like the banner, shows 4 px below it; with no banner showing the full critical warning shows as before (owner decision 2026-11-23, option ข, subject to the owner's mock review).

**Failure behavior:** No synchronous network, disk unpacking or inference in critical admission. Account work runs on its own worker and is never awaited by intake, overlay or alert paths.

**AC-ALERT-001:** Given network is down and a renderer/model task is stalled; a critical warning arriving while an event banner plays, in either order of the banner's preempted end and the critical start, and a critical warning with no banner; when an admitted actionable critical event occurs; then the local alert path continues and meets its acoustic gate; the critical strip shows at once below the yielding banner and stays for the critical cue's normal lifetime even after the banner fades out, the strip bottom stays within 32 px (scaled) below the banner stage's normal bottom, and with no banner the full critical warning shows as before; account work runs on its own worker and intake, overlay and alert paths never await it.

**Verification:** synthetic, native, live; procedures TP-03, UAT-03; status NOT_RUN.

**Elaboration:** [SDD.md](../design/SDD.md), [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json), [risk-golden.json](../../fixtures/risk-golden.json), [audio-outcome.schema.json](../../contracts/audio-outcome.schema.json), [event-catalog.json](../../contracts/event-catalog.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-014](../diagrams/source/DGM-014-alert-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ALERT-002 — Risk is a labeled heuristic

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-RISK · **Design components:** CMP-RISK, CMP-ALERT

The missing-time score shall follow the documented versioned formula and be labeled heuristic.

**Failure behavior:** Invalid/non-finite input produces unavailable rather than a risk probability claim.

**AC-ALERT-002:** Given neutral headings and durations 4,5,8.5,12,20,40 seconds; when the baseline risk function runs; then outputs are 0,0,0.35,0.70,0.46,0.10 within declared floating tolerance.

**Verification:** synthetic, native, live; procedures TP-03, UAT-03; status NOT_RUN.

**Open dependencies:** DEC-RISK-DETAIL.

**Elaboration:** [SDD.md](../design/SDD.md), [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json), [risk-golden.json](../../fixtures/risk-golden.json)

**Diagram views:** [DGM-014](../diagrams/source/DGM-014-alert-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ALERT-003 — Evidence-gated audible gank

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-ALERT · **Design components:** CMP-ALERT, CMP-RISK

A high score alone shall not trigger audible gank; admitted coordinated multi-enemy movement/disappearance or independently verified position evidence is required.

**Failure behavior:** Suppress during pregame, own death, pause/nonadvancing clock, invalid game frame or capture gap.

**AC-ALERT-003:** Given score crosses the configured danger threshold with no qualifying movement/position evidence; when voice admission is evaluated; then no audible gank is emitted; a heuristic readout does not claim confirmed threat.

**Verification:** synthetic, native, live; procedures TP-03, UAT-03; status NOT_RUN.

**Open dependencies:** DEC-RISK-DETAIL.

**Elaboration:** [SDD.md](../design/SDD.md), [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json), [risk-golden.json](../../fixtures/risk-golden.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-014](../diagrams/source/DGM-014-alert-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ALERT-004 — Absence episode deduplication

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-ALERT · **Design components:** CMP-ALERT, CMP-RISK

Audible gank shall be deduplicated by absence episode with global 30s and per-contributor 60s minimum intervals.

**Failure behavior:** Re-arm only on confirmed continuous reappearance; one-frame noise does not re-arm.

**AC-ALERT-004:** Given a notified hero remains absent after both cooldowns expire; when a new risk evaluation occurs; then cooldown expiry alone does not create a new notification episode.

**Verification:** synthetic, native, live; procedures TP-03, UAT-03; status NOT_RUN.

**Open dependencies:** DEC-RISK-DETAIL.

**Elaboration:** [SDD.md](../design/SDD.md), [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json), [risk-golden.json](../../fixtures/risk-golden.json)

**Diagram views:** [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-014](../diagrams/source/DGM-014-alert-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ALERT-005 — Evidence-based correction

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-ALERT · **Design components:** CMP-ALERT, CMP-RISK

An audible risk correction shall require confirmed reappearance of all previously alerted heroes and score below clear.

**Failure behavior:** Coverage loss silently suspends unsupported claims and retains cooldown fences.

**AC-ALERT-005:** Given an alert was issued and score later falls solely by time decay; when the clear threshold is crossed; then no audible all-clear/correction is emitted from decay alone.

**Verification:** synthetic, native, live; procedures TP-03, UAT-03; status NOT_RUN.

**Elaboration:** [SDD.md](../design/SDD.md), [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json), [risk-golden.json](../../fixtures/risk-golden.json)

**Diagram views:** [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-014](../diagrams/source/DGM-014-alert-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ALERT-006 — Missing notification policy

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-ALERT · **Design components:** CMP-ALERT, CMP-RISK

A visibility-missing notification shall use absence strictly longer than 5s, once per hero/episode and global audio cooldown at least 10s.

**Failure behavior:** Drop missing-event audio while critical audio is active; no substituted media.

**AC-ALERT-006:** Given a previously observed enemy is absent 5000ms then 5001ms under valid coverage; when missing notification admission runs; then no threshold event at 5000ms; an eligible event after 5000ms obeys dedup and audio priority.

**Verification:** synthetic, native, live; procedures TP-03, UAT-03; status NOT_RUN.

**Elaboration:** [SDD.md](../design/SDD.md), [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json), [risk-golden.json](../../fixtures/risk-golden.json), [audio-outcome.schema.json](../../contracts/audio-outcome.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ALERT-007 — Critical media readiness

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-ALERT · **Design components:** CMP-ALERT, CMP-RISK, CMP-MEDIA

Critical audio readiness shall require valid mapped critical media before the demo warning gate passes.

**Failure behavior:** Do not substitute TTS, an unrelated clip or silently declare visual-only readiness.

**AC-ALERT-007:** Given gank/danger/revision media is missing or invalid; when critical readiness is assessed; then the product exposes not-ready and the acoustic gate cannot pass.

**Verification:** synthetic, native, live; procedures TP-03, UAT-03; status NOT_RUN.

**Open dependencies:** DEC-CRITICAL-MEDIA.

**Elaboration:** [SDD.md](../design/SDD.md), [FEATURE-CATALOG.md](../product/FEATURE-CATALOG.md), [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json), [risk-golden.json](../../fixtures/risk-golden.json), [event-catalog.json](../../contracts/event-catalog.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-014](../diagrams/source/DGM-014-alert-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ALERT-008 — Map-objective timer alerts

**Scope:** extension · **Priority:** extension · **Target milestone:** M3 · **Basis:** owner_decision / DEC-EVENT-RUNE-SPAWN

**Product needs:** PN-005 · **Primary design:** CMP-ALERT · **Design components:** CMP-ALERT, CMP-MEDIA, CMP-READMODEL

The host shall raise non-critical map-objective alerts derived only from the GSI game clock (map.clock_time) while map.game_state is in progress and the game is not paused, using one patch-versioned timing table that names a source for every row. Each objective (water, power, bounty and wisdom rune, Tormentor first spawn) has a Settings switch, on by default, and zero to two pre-warning lead times of 5 to 60 s each; the defaults are 30 s and 15 s for water and power runes and none for the others; a spawn alert always follows while the objective is on. Roshan respawn and Tormentor respawn are reported unavailable. Each alert shows as a compact rounded card with an original objective glyph and a colour accent from the HUD's fixed dark palette (the HUD never follows the app theme), centred directly under the danger meter (RISK) with a 4 px gap by default, where it may enter the top of the protected announcement region by at most 24 px at 1080 (scaled with screen height) under the UI-015 allowance; the objective name stays in English and the sentence follows the saved app language, which the host sends with every alert (Thai examples: “Power rune จะเกิดใน 30 วินาที”, “Water rune เกิดแล้ว”; the English UI stays fully English). An event video banner may cover the card. The tone plays on the single-slot sink as soon as it is idle, within 5 s of the due time; a clip that is playing is never cut, ducked or delayed for it, and a tone not started within 5 s is dropped and logged as suppressed. Each objective plays its own original locally synthesized short soft tone (distinct pitch or pattern) at the announcer channel volume. The card's size and position follow the UI-015 layout. An opt-in local diagnostic may log only the GSI map key names and roshan_* values; the info log lines objective_alert_shown (kind, lead_s, clock, and whether the tone played, the card was covered or the tone was suppressed), objective_prefs_changed and layout_changed carry no user identity.

**Failure behavior:** When the clock is missing, stale, paused or not in progress, no alert fires and nothing is derived from wall or browser time. A backward or forward clock jump fires no backlog of passed alerts. When an announcer clip or critical warning is playing, the text alert still shows at its due time and the tone is not played (owner decision 2026-11-22, DEC-EVENT-RUNE-SPAWN revision 3); any game clip that starts during the tone preempts it, so the tone never stops, ducks or delays a clip or the critical cue. A timing without a sourced row in the table, or a respawn without a death signal, stays unavailable and is never shown as a time; rows not yet confirmed against official patch notes are marked so in the table. No memory reading, game input or hidden enemy information. Invalid lead times or a corrupt prefs file keep the last valid prefs (defaults if none) and are reported; they never change the honesty rules of the scheduler.

**AC-ALERT-008:** Given a GSI clock stream in progress with all objectives enabled, including pauses, stale gaps, a backward jump, a forward jump and an announcer clip or critical warning playing at a due time; per-objective lead times set to valid and invalid values; a kill banner shown over the card; the app language set to Thai while the HUD window starts after the main window; when the clock passes 1:30, 1:45 and 2:00, then later spawn times, pauses and jumps; then the 2:00 water rune gets exactly one 30 s and one 15 s pre-warning and one spawn alert; bounty and wisdom runes get spawn alerts only; no alert fires while paused, stale or not in progress, and no backlog fires after a jump; Roshan and Tormentor respawn show unavailable; during a playing clip the text shows on time, the tone is not played, and the clip is not stopped, ducked or delayed; a game clip that starts during the tone preempts it; a disabled objective raises nothing; each enabled lead time gives exactly one pre-warning at that offset and invalid lead times (outside 5 to 60 s, duplicates, more than two) are rejected without changing the stored prefs; the card shows the English objective name with the app-language sentence (Thai when the saved app language is Thai, whenever the HUD window started), sits centred under the danger meter by default on a dark background under a light Windows theme, and may be covered by a video banner; its tone plays once the sink is idle within 5 s of the due time, otherwise it is suppressed and logged, and an announcer or critical clip is never cut, ducked or delayed; each objective's tone differs from the others; each shown alert writes one objective_alert_shown info line.

**Verification:** synthetic, native, live; procedures TP-03, TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [PRD.md](../product/PRD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose the scheduler home, tone synthesis and overlay transport inside existing crates; do not add crates or change Cargo.lock; do not alter the stated behavior or evidence thresholds.

### MEDIA

#### MEDIA-001 — Single event taxonomy

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA

One versioned catalog shall own event IDs, labels, detector availability, event groups, bounded tunables and ordinary ranks. Missing event_group is interpreted as basic.

**Failure behavior:** Do not hand-edit generated downstream copies.

**AC-MEDIA-001:** Given duplicate IDs, duplicate nonzero ranks or invalid tunables exist; when catalog validation/generation runs; then the catalog is rejected before generated runtime tables are published.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [event-catalog.json](../../contracts/event-catalog.json), [event-catalog.schema.json](../../contracts/event-catalog.schema.json), [event.schema.json](../../contracts/event.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-002 — Ordinary event arbitration

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA

Ordinary same-tick arbitration shall select the highest-ranked ordinary event with a ready sound in the equipped loadout, using an in-memory prewarm lookup before arbitration and keeping critical admission separate. An unmapped or invalid event is recorded and skipped so the next-ranked mapped event can play. While an ordinary clip plays, a newly admitted ordinary event of strictly higher rank preempts it: the new clip starts at once and the old clip fades out under it over 100 ms (owner decision 2026-11-23); an equal or lower rank is dropped channel_busy. A critical, correction or notice cue that preempts an ordinary clip uses the same fade and is never delayed by it.

**Failure behavior:** Do not read from disk during admission. Unmapped or invalid events are recorded and skipped; unrelated clips are never substituted. Baseline/reconnect must not invent first blood, kills, level or match-start events.

**AC-MEDIA-002:** Given one tick produces a higher-ranked ordinary event with no ready sound and a lower-ranked mapped event; a multi_kill admitted while a hero_kill clip plays, an equal-rank event during a clip, and a critical cue during an ordinary clip; when the announcer chooses media; then the unmapped event is recorded and skipped, and the next-ranked mapped event is admitted; the multi_kill starts at once while the hero_kill fades out over 100 ms and one clip_preempted {from_event, to_event, fade_ms} info line is written; the equal-rank event is dropped channel_busy; the critical cue starts without delay over the fading ordinary clip; a faded clip reports preempted, never finished.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [event-catalog.json](../../contracts/event-catalog.json), [audio-outcome.schema.json](../../contracts/audio-outcome.schema.json), [event-catalog.schema.json](../../contracts/event-catalog.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-003 — Respawn unvoiced

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA

Respawn shall remain a detectable event without an automatic audio mapping.

**Failure behavior:** Do not treat every event ID as requiring a sound.

**AC-MEDIA-003:** Given an admitted own death transitions to respawn; when the detector publishes the transition; then history/state may reflect respawn but the announcer does not voice it.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [event-catalog.json](../../contracts/event-catalog.json), [audio-outcome.schema.json](../../contracts/audio-outcome.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-004 — Verified paired media

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA

Event audio and its paired visual shall originate from the exact verified variant in one of at most four ordered equipped package revisions. The selected source pack remains attached to playback and preview.

**Failure behavior:** No loose-file/default-pack/generated-card/event-TTS fallback.

**AC-MEDIA-004:** Given mixed audio is corrupt while an original identity audio file is valid; when playback is requested; then the event pair is rejected and a local reason is recorded.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [loadout.schema.json](../../contracts/loadout.schema.json)

**Diagram views:** [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-010](../diagrams/source/DGM-010-media-install-activation.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-005 — One audio owner

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA, CMP-ALERT, CMP-VOICE

Native audio shall own paired visual lifecycle and cancel both on stop/preemption/session fence. One exception (owner decision 2026-11-23): when a critical cue preempts an ordinary clip whose banner is showing, the audio is preempted but the banner's visual keeps playing, yielding to the critical strip, until it ends or its fail-safe time; it is still fenced by session changes and stop.

**Failure behavior:** The renderer cannot independently select or replay event media.

**AC-MEDIA-005:** Given a clip has a declared visual tail; when a critical interruption or session change occurs; then obsolete audio and visual tails terminate under the same generation; a banner whose audio was preempted by a critical cue keeps its visual until its own end while the critical strip shows.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Open dependencies:** DEC-EVENT-AUDIO.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [audio-outcome.schema.json](../../contracts/audio-outcome.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-006 — Bounded hostile package handling

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA

Package parsing shall enforce strict archive limits and reject traversal, duplicates and digest mismatch.

**Failure behavior:** Cap container/expanded total 512MiB, payload 32MiB, descriptor/registry 2MiB and payload count 2048.

**AC-MEDIA-006:** Given an archive has unsafe paths, duplicate records or expansion beyond limits; when installation validates the archive; then it fails in bounded staging with no active-registry mutation.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Open dependencies:** DEC-PACK-CRYPTO.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [media-install-request.schema.json](../../contracts/media-install-request.schema.json), [media-install-result.schema.json](../../contracts/media-install-result.schema.json)

**Diagram views:** [DGM-010](../diagrams/source/DGM-010-media-install-activation.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-007 — Atomic install versus activation

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA

Installation remains separate from activation. An ordered loadout of up to four distinct installed package revisions, event locks and per-event match consistency shall commit atomically at the existing match and audio-lease barrier; active.json mirrors slot 1 for older builds.

**Failure behavior:** A failed or deferred loadout change cannot misreport a successful install as active. loadout.json is the commit point, its pending form is last-write-wins, and a corrupt loadout is reported rather than reset.

**AC-MEDIA-007:** Given a legacy store has active.json but no loadout.json, then a valid two-pack loadout is requested while a match or equipped audio lease blocks changes; when the store opens, migrates in memory, receives the loadout request and later resumes after the barrier; then the legacy pack is slot 1 without an eager write; the request is deferred; after the barrier loadout.json commits, active.json mirrors slot 1, reopen preserves both packs, and crashes or a mismatched mirror recover to the old or new complete loadout.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [media-install-request.schema.json](../../contracts/media-install-request.schema.json), [media-install-result.schema.json](../../contracts/media-install-result.schema.json), [loadout.schema.json](../../contracts/loadout.schema.json)

**Diagram views:** [DGM-010](../diagrams/source/DGM-010-media-install-activation.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-008 — Trust domains are separate

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-004 · **Primary design:** CMP-MEDIA · **Design components:** CMP-MEDIA

Package integrity, publisher trust and purchase entitlement shall be verified by their own authorities.

**Failure behavior:** Use application-owned trusted keys and newly selected signature namespace.

**AC-MEDIA-008:** Given a locally hash-valid package supplies its own public key or claims Store authority; when the installer evaluates trust; then local integrity alone grants neither trusted publisher nor purchase access.

**Verification:** synthetic, native; procedures TP-04, UAT-04; status NOT_RUN.

**Open dependencies:** DEC-PACK-CRYPTO.

**Elaboration:** [MEDIA-PACK-SPEC.md](../design/MEDIA-PACK-SPEC.md), [ICD.md](../design/ICD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [media-manifest.schema.json](../../contracts/media-manifest.schema.json), [media-install-result.schema.json](../../contracts/media-install-result.schema.json)

**Diagram views:** [DGM-010](../diagrams/source/DGM-010-media-install-activation.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEDIA-009 — Per-application session volume

**Scope:** extension · **Priority:** extension · **Target milestone:** M3 · **Basis:** owner_decision / DEC-EDGE-ORB

**Product needs:** PN-013 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-ALERT

Kohbor shall change only Windows Core Audio shared-mode session volume and mute on the default render device for the Dota 2 process and the applications the user placed in a mixer slot (UI-011). It shall not inject input, access other processes' memory or files, or send session data over a network. Before the first change of an application, store its original level and mute locally, one entry for the application when its sessions agree and one per session when they differ; restore on application exit, orb/mixer disable, user Reset, and next start after abnormal exit. A per-session original whose session ended while the application still runs is dropped and logged, not reported as restored. Re-read sessions after a default-device change or new session and never set a session that has not been read. Logs contain channel, executable base name, level, muted state, a short failure code and a session count, and no other fields. In addition, each slider or mute apply writes two timing lines, apply_start and apply_done, that carry only a per-process request counter, the slot kind, the target kind (volume or mute), the outcome (ok or failed), a short fixed reason code, the elapsed milliseconds of the Core Audio call and the number of sessions changed; they carry no executable, process, window, device or session identifier and no path, and are written only when a user action applies a change, never on a timer or per frame.

**Failure behavior:** Do not change an unreadable, missing or unconfigured process, or an application with differing sessions whose originals cannot be recorded per session. On restore failure report it honestly and retain recovery data for the next start.

**AC-MEDIA-009:** Given a fake session manager with present, missing and unreadable sessions, applications with several sessions at equal and differing levels, and persisted original levels; when the host sets, restores, crashes and restarts, and the default device or session changes; then only eligible Dota and slot-configured application sessions change, all sessions of an application move together, differing session values are recorded and restored per session, originals restore on exit/disable/reset and after crash restart, changed devices/sessions are re-read before use, logs contain only the fields this requirement permits (including the paired apply_start and apply_done lines, whose request counters pair every start with one done), and no process input, memory or files are accessed; on the owner PC lower Dota, Chrome and an added application, kill Kohbor, restart and confirm original levels restore.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [NFR.md](../quality/NFR.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Implement the built-in fail-closed foreground activation guard. Choose window internals within the specified input and critical alert boundaries.

### UI

#### UI-001 — Independent control and overlay

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The product shall separate control-window chrome from the transparent always-on-top click-through gameplay overlay.

**Failure behavior:** Native safe-area/focus behavior needs measured evidence.

**AC-UI-001:** Given the player changes control-window route; when gameplay remains active; then overlay visibility/focus behavior stays independent and does not cover protected game areas.

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-VISUALS.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md), [VISUAL-DESIGN-PROPOSAL.md](../design/VISUAL-DESIGN-PROPOSAL.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [design-tokens.json](../../contracts/design-tokens.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-002 — Session monitor field topology

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-SESSION-MONITOR; DEC-POSTGAME-BREAKDOWN; DEC-REPLAY-AUTOFETCH

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The centred Live field shall use the replay viewer's shared hero card in the draft, pregame, live and post-game phases, except when UI-016 pinned mode applies during a match: the full card structure when the measured box has room for ten full cards, and otherwise the reduced card defined below; in the none/menu, loading, unknown and host-lost phases, and after the post-game summary is closed, it shows the Idle Board described below instead of the ten cards. In the phases that use the cards it has ten stable hero slots in one of three arrangements: (A) Radiant's five cards in a left column, the minimap pane in the centre, and Dire's five cards in a right column; (B) the minimap pane on top, with Radiant's five cards in a left column and Dire's five cards in a right column below it; (C) the minimap pane on top, with one row of Radiant's five cards and one row of Dire's five cards below it. In arrangement A each team column shall have exactly the minimap pane's height, split into five equal card rows. In every arrangement the ten cards have one size and each team keeps slot ID order. The arrangement and the card content are decided from the measured box alone. Among the arrangements that fit, the page prefers a comfortably sized minimap, then the card that shows the most sections, then the largest minimap. The reduced card is the same card with sections removed from the end of this order as its cell shrinks: portrait with level and HP line, mana bar, K/D/A, name, the economy values (gold, last hits and denies) with the backpack, TP and neutral slots, item slots, ability slots, stat grid. It shows no value that the full card does not show, under the same source rules, and unknown stays an em dash or a dashed slot. Activating a reduced card opens the full card as a popover that moves no region; Escape or a click outside closes it. In the post-game phase the page keeps arrangement A and the full final cards. The map-pane header is a compact replay-style scoreboard: show the separately admitted Radiant score at the left, the signed GSI game clock in the centre (mm:ss, negative before the horn), and the separately admitted Dire score at the right; each unknown value is an em dash, never zero. Below them, show a bar labelled 'Kill momentum (last 3 min)' / 'โมเมนตัมคิล (3 นาทีล่าสุด)' computed only from observed Radiant and Dire score samples kept in memory for the current match; this is kill momentum, not win probability, and the neutral bar stays empty until a full fresh three-minute baseline exists. Its tooltip states that it shows kills, not win probability. The map header has no title or status text. The shell header status line is the single place for GSI, phase, data-age and capture status; keep the status chips and put their details in tooltips, with no long status sentence; on every page that shows them, while Dota 2 is known not to be running (including while a launch is pending) and the host answers, show only the GSI chip, the Lab minimap-recording chip when active and the GSI setup button, and show the phase, data-age, capture and deck chips again as soon as Dota 2 is running; when Dota 2's state is unknown or the host is lost, show all chips. Remove the strip above the map. The map centre shows one short state line only when no map image is available. There is no separate own-hero card: the own hero occupies its team slot only when its team and slot are known, with a subtle highlight and a 'You' chip, and is filled from GSI; the other nine use the same replay structure and remain unknown until an admitted source exists. Values without an admitted source render as em dashes or dashed slots, never as zero. The own hero's stat rows shall show labelled derived values wherever the module returns a value, using its GSI hero ID, level and observed item IDs plus the installed-game stats pack. Each derived value is marked and its tooltip lists its sources and 'ไม่รวมผลชั่วคราว / without temporary effects'; null results remain em dashes and allies and enemies remain unknown. If the game build is unavailable, show it as unknown with the stats-pack build and label the newest supported ruleset as a fallback. No path traces or unobserved enemy values are shown; a UI-027 last-seen mark is an observed past value shown with its age and is allowed (DEC-MINIMAP-LAST-SEEN-20261206). When no match is in progress (none/menu, loading, unknown and host-lost, or the post-game summary closed), the Live field shows the Idle Board in place of the ten cards, the minimap pane, the scoreboard and the kill-momentum bar; no hero card and no 'ไม่ทราบฮีโร่' placeholder appears. The Idle Board has a headline band, a last-match card, a today tile and, only when there is a problem, one announcer-pack blocker line. The headline is the first applicable state, in this order: host not answering; Steam not found; Dota 2 connection file (GSI) not installed; Dota 2 not running (or launching); GSI installed and Dota 2 must be restarted once; game data stopped or connection problem while Dota 2 is running; game loading; otherwise ready and waiting for a match. GSI waiting while Dota 2 is not running is not shown as a problem. The headline band carries at most one primary action with an existing command: Start Dota 2 when Dota is not running, install the GSI file when it is missing, or open the Status page when game data stopped or has a problem. The last-match card shows the host last-finished-match record, otherwise the newest local-history entry recorded by Kohbor, never the newest replay: hero, result (a win, a loss or '— ไม่ทราบ', never inferred from kills), K/D/A, duration and how long ago, a button 'ดูสรุปเต็ม' that reopens the post-game summary, and a button that opens Analytics only when a replay bundle linked by the install-keyed match hash is ready; with no recorded match it says 'ยังไม่มีแมตช์ที่บันทึก'. The today tile shows matches today, W/L and win rate with the Overview all-modes label where applicable, and links to Overview; yesterday and best-hero-of-the-week are not shown on Live (they belong to UI-020). When an announcer pack is not selected or its media is not ready, one line says so and links to the pack page; it is absent when the pack is healthy. Every value comes from an existing source; an absent source renders an em dash or its explicit unavailable text, never zero. When the match ends or phase becomes post_game, the centre changes to a post-game summary with an approximately 600 ms flip or door transition; reduced motion swaps instantly. The summary remains through the post_game phase until the next match starts or the user closes it; when the phase returns to none it collapses into the Idle Board's last-match card, whose 'ดูสรุปเต็ม' button reopens it with its frozen cards and Final mark until a new draft starts, and closing it returns to the Idle Board. The summary has a result banner and a hero header above Summary, Timeline and Replay tabs and does not scroll at the sizes above. Stage 1 shows the result (win, loss or em dash), duration, game mode and patch when admitted, final score and the match ID in the banner; the own hero, level, K/D/A, LH/DN, GPM, XPM and net worth in the hero header, each compared with the hero benchmark only while the user's OpenDota benchmark opt-in is on (otherwise no comparison is shown); the final inventory, backpack and neutral item from observed item IDs; derived end stats when available; and in Timeline this match's full alert and announcer recap with the count of skipped events. Stage 1 uses only fresh or host-recorded GSI values and correctly linked local history. When the match ends, the ten hero cards keep their last observed state with a 'ค่าสุดท้าย / Final' mark until the next match starts or the summary is closed: the own card keeps its host-recorded end values (hero, level, K/D/A, LH/DN, GPM/XPM, net worth and items), and the other nine keep their admitted draft-roster heroes with unknown values. Stage 2 appears only when the replay library has a ready bundle linked by the install-keyed match hash; it fills all ten cards from the digest and embeds the UI-023 summary blocks (ten-hero scoreboard with items, advantage chart with kill markers, buildings, lanes against expectation and key moments) under UI-023's source and unknown rules, and a button and each moment open Analytics on that match. Without a ready replay bundle, the Replay tab says how to use the replay-folder watch or add a .dem file. The match ID is shown with a copy action. Its source is the linked replay bundle, otherwise the GSI match ID held in memory for the current session only; it is never written to logs, GSI or session history or settings; apart from display, it is used only for the opt-in replay fetch of MEM-008, so after a restart it appears only from a linked replay bundle. Gold sources and hero damage are not shown from GSI. At widths 1280–1920 the shell header controls never overlap: status chips may wrap to another line, the second-monitor side selector is one compact segmented control, and Start Dota 2 appears in the header only when Dota is not running (the Idle Board repeats it as its primary action in the same state). In every phase, Live has no event feed, sound/pack panel, GSI hint box or other side panels; the Idle Board's single primary action and single pack blocker line are not panels; the global shell header and footer remain. During draft, the existing UI-010/UI-012 draft strip and statistics column occupy the centre region of the chosen arrangement in place of the minimap pane, without scrolling. The map pane has no title or status row; the frame setup ('ตั้งค่ากรอบ') and detail ('ละเอียด') controls are under the minimap or capture section in Settings and are absent from the Live map pane; the scoreboard and toolbar stay within the map pane and cannot change card geometry. No Live region scrolls, and the Idle Board does not scroll or clip at the same supported sizes. In the phases that use the cards, all ten cards and the minimap remain inside the box without clipping at supported sizes including 1280×720; portrait, icon and card font sizes may scale while card text remains at least 12 px. Below the smallest box that can show the minimap pane and ten portrait cards, or in draft the uncut draft centre, or after a match the post-game summary, the existing window-too-small state appears. The Idle Board is not subject to this check. A host-owned last-finished-match record shall persist the match epoch, install-keyed match hash, observed end values and ended time across phase returning to none and application restart; the epoch remains available in none/menu. The post-game panel stays associated with that record, opens or remains reachable after a hidden-window match end, and can be reopened from Live until a new draft starts. The panel has three steps: show the observed recap, explain that the player downloads the replay in Dota and show live watcher/parse states with an explicit unknown state when the watcher status interface is unavailable, then offer analysis only for a validated matching replay bundle. The player may manually choose a .dem file. No result is inferred from kills: unknown result is "— ไม่ทราบ"; the score is formatted "Radiant 33 : 23 Dire" with admitted values, and recap events are localized. The post-game replay box describes only the just-finished match and never falls back to the newest replay. When that match has no replay and fetch is off, show the Dota 2 download hint and the Settings → Replay & AI link. Show the opponents summary only when this match has a parsed, hash-linked replay.

**Failure behavior:** If the measured box cannot show ten full cards, show reduced cards with text at least 12 px. Show the existing window-too-small state only when the box cannot show the minimap pane with ten portrait cards (in draft: the uncut draft centre; after a match: the post-game summary); never scroll or clip a card or map. Unknown is an em dash or dashed slot, never zero. Derived values require a non-null module result and the admitted own GSI hero ID, level and observed item IDs; allies and enemies stay unknown. Missing, stale, invalid or unlinked scoreboard, history, recap or replay data stays unknown; the kill-momentum bar is never a win-probability estimate. Do not show fabricated game-clock values, path traces or unobserved enemy values. Do not repeat GSI, phase, data-age or capture status outside the shell header; if header controls do not fit, wrap them without overlap. Empty history uses the explicit Thai empty state; unavailable history remains explicitly unavailable. Without an admitted explicit match result, render "— ไม่ทราบ"; never infer win/loss from kills or score. Missing watcher status and scan time remain unknown. A missing or mismatched host record, stale snapshot, unlinked replay, or unvalidated bundle stays unavailable/unknown; never attach the summary to a later match or open replay analysis before bundle validation. A missing match ID shows an em dash and is never derived from the match hash. Without the benchmark opt-in no comparison is shown, never a zero or placeholder comparison. On the Idle Board a missing, unreadable or stale source stays an em dash or explicit unavailable text; the headline never reports a problem for GSI waiting while Dota 2 is closed; the last-match card never falls back to the newest replay and never shows a result inferred from kills.

**AC-UI-002:** Given the Live page in none/menu, loading, draft, pregame, live, post-game, unknown or host-lost phase (and after the post-game summary is closed) at 1920×1080, 1920×1000, 1600×900, 1366×768 or the 1280×720 minimum, with only values admitted from GSI and same-session draft memory, plus shell-header measurements at 1280, 1440 and 1920 px widths, with current-match score samples, local history and replay-library state; and a newest ready replay for a different match, no replay for the just-finished match, and replay fetching off.; when the player resizes Live, the phase changes, the host stops answering, or admitted session and roster values change; then in the draft, pregame, live and post-game phases, unless UI-016 pinned mode is active during a match, the ten cards and the minimap pane stay inside the Live box in one of the three arrangements defined in the statement; in arrangement A both card columns equal the map pane height and split evenly in slot order; the ten cards have one size, each team keeps slot ID order, and each card is the full card or the reduced card as the statement defines, with card text at least 12 px; in the post-game phase the page keeps arrangement A and the full final cards; no page or region scrolls and no card or map is clipped; the own hero is highlighted only when its team and slot are known and is filled from GSI, and its stat rows show labelled derived values wherever the module returns them with source tooltips and the caveat 'ไม่รวมผลชั่วคราว / without temporary effects'; null results and unknown values stay em dashes or dashed slots, allies and enemies remain unknown, the scoreboard shows only separately admitted Radiant and Dire scores and the signed GSI clock, while the shell header is the only location for GSI, phase, data-age and capture status; status chips provide detail in tooltips and no long status sentence or strip is repeated above the map; the phase, data-age, capture and deck chips are hidden on every page except Overview while Dota 2 is known not to be running (including a pending launch) and the host answers, the GSI chip, the Lab recording chip when active and the setup button remain, all chips show when Dota 2's state is unknown or the host is lost, and the chips return without overlap at 1280, 1440 and 1920 px once Dota 2 runs, unknown game build and stats-pack build are labelled with the newest supported ruleset marked as fallback, scores and net worth never imply a win probability, the Live page has no event feed, sound/pack panel, GSI hint box or other side panels in any phase (the Idle Board's one primary action and one pack blocker line are not panels), and the window-too-small state appears only below the smallest box defined in the statement; the map header has no title or status text and its centre shows one short state line only when no map image is available; frame setup and detail controls appear under the minimap or capture section in Settings; in the none/menu, loading, unknown and host-lost phases, and after the summary is closed, the Idle Board replaces the ten cards, the minimap pane, the scoreboard and the kill-momentum bar: no hero card and no 'ไม่ทราบฮีโร่' text is present, the headline is the first applicable state in the order of the statement with at most one primary action (Start Dota 2, install GSI or open Status), GSI waiting while Dota 2 is not running is not a problem, the last-match card shows the host record or else the newest Kohbor-recorded local entry (never the newest replay) with a result that is a win, a loss or '— ไม่ทราบ', a 'ดูสรุปเต็ม' button that reopens the post-game summary and an Analytics button only for a ready bundle linked by the install-keyed hash, the today tile shows local matches today, W/L and win rate with the Overview all-modes label and no yesterday or best-hero content, empty history says 'ยังไม่มีแมตช์ที่บันทึก', the pack blocker line appears only when no pack is selected or its media is not ready, no value is zero or a placeholder when its source is absent, and the board does not scroll or clip at the listed sizes; Start Dota 2 appears in the header only while Dota is not running; the post-game summary follows the approximately 600 ms transition or swaps instantly for reduced motion, remains through post_game until a new match starts or it is closed, collapses into the last-match card when the phase returns to none and reopens from it until a new draft, shows only linked GSI/local-history/replay values, and opens Insights → Replay only for a ready bundle linked by the install-keyed hash; after match end the ten cards keep their last observed state with the Final mark (own card from host-recorded end values, others unknown until Stage 2 fills them from the digest); the match ID appears with a copy action from the linked bundle or the current session's in-memory GSI value, and no log, GSI or session history or settings file contains it; shell-header controls do not overlap at 1280, 1440 or 1920 px;  For a finished match, the host persists its epoch, install-keyed hash, observed end values and ended time through phase none and app restart; reopening Live displays that same match until a new draft. A hidden window can surface or reach the panel after match end and its Live entry reopens it. The panel presents all three steps, tells the player to download in Dota, shows watcher and parse state (unknown when no status source exists), supports manual .dem selection, and exposes analysis only for a ready validated bundle linked to the same match. Missing result says "— ไม่ทราบ" and is never derived from kills; score uses "Radiant 33 : 23 Dire" formatting and recap event labels are localized. [DEC-UX-REVIEW-20261125]. The replay box describes only the just-finished match and never labels another match as latest. With no replay and fetch off it shows the Dota 2 download hint and Settings → Replay & AI link. The opponents summary appears only for a parsed, hash-linked replay of this match. At each window size 1920×1040, 1420×760, 1280×720, 960×1032, 1080×1880, 800×600, 640×480, 480×400 and 400×720, in the live phase, ten cards are present, each lies inside the measured box without clipping, no region scrolls, and the smallest text is at least 12 px. At 960×1032 the page shows the layout rather than the window-too-small state. A reduced card opens the full card as a popover without moving any region, and Escape closes it. With no match in progress, the Idle Board appears at every size at which it fits, whatever the ten-card check says..

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md), [VISUAL-DESIGN-PROPOSAL.md](../design/VISUAL-DESIGN-PROPOSAL.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [design-tokens.json](../../contracts/design-tokens.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-003 — Neutral production start

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Production shall begin without fixture roster, fake inventory or preselected hero.

**Failure behavior:** Fixture play/reset/seed controls cannot ship as production authority.

**AC-UI-003:** Given no admitted game state is available; when the live view opens; then waiting/unknown state is visible and inspector remains neutral.

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md), [VISUAL-DESIGN-PROPOSAL.md](../design/VISUAL-DESIGN-PROPOSAL.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [design-tokens.json](../../contracts/design-tokens.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-004 — Compact unknown cards (retired)

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-SESSION-MONITOR

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Retired 2026-11-30: superseded by DEC-SESSION-MONITOR. Card layout is governed by UI-002 and UI-017 (full replay-card structure; unknown values as em dashes or dashed slots). No behavior is required under this ID.

**Failure behavior:** None under this ID. The safety rules it carried (no question-mark tiles; no value inferred from account or premium status) are in UI-017.

**AC-UI-004:** Given UI-004 is retired and superseded by DEC-SESSION-MONITOR; when acceptance is assessed; then no separate check applies; it is covered by AC-UI-002 and AC-UI-017.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md), [VISUAL-DESIGN-PROPOSAL.md](../design/VISUAL-DESIGN-PROPOSAL.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [design-tokens.json](../../contracts/design-tokens.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-005 — Selected inspector and ownership (retired)

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-SESSION-MONITOR

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-ENTITLEMENT

Retired 2026-11-30: superseded by DEC-SESSION-MONITOR. Live has no inspector or side panel (UI-002); value ownership and source fencing are governed by UI-017. No behavior is required under this ID.

**Failure behavior:** None under this ID. The safety rules it carried (cooldown zero is not castability; passive, unlearned, unknown and stale stay distinct; values fenced by session, slot and identity) are in UI-017.

**AC-UI-005:** Given UI-005 is retired and superseded by DEC-SESSION-MONITOR; when acceptance is assessed; then no separate check applies; it is covered by AC-UI-002 and AC-UI-017.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-006 — Keyboard and focus

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Keyboard interaction shall use visible focus, meaningful names and ordered Escape behavior.

**Failure behavior:** Do not steal focus from the game or announce every timer tick.

**AC-UI-006:** Given an inline detail is expanded inside an open panel or dialog (for example the Live crop dialog); when Escape is pressed twice; then first close the inline detail, then its parent surface, restoring control focus safely; Live has no inspector step (UI-005 retired).

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md), [VISUAL-DESIGN-PROPOSAL.md](../design/VISUAL-DESIGN-PROPOSAL.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [design-tokens.json](../../contracts/design-tokens.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-007 — Native estimated timers

**Scope:** mvp · **Priority:** later · **Target milestone:** M3 · **Basis:** owner_decision / DEC-UI007-TAP-START-20261209

**Product needs:** PN-012 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-INGEST, CMP-ENTITLEMENT

Manual enemy timers shall use a reviewed native game-clock store and label expiry estimated-ready. The cooldown table behind the timers shall be chosen by the installed build in the order of UPDATE-006 and the bundled table, shown as delivered, cached, bundled or estimated, and a value the table does not give shall stay unknown.

**Failure behavior:** Reviewed enemy ULT/BKB/TP timer scope, at most 15 keys; arbitrary fixture timers remain tests.

**AC-UI-007:** Given game clock pauses or becomes stale; when wall time passes; then timers freeze and cannot become observed-ready from browser time.

**Verification:** synthetic, native, live; procedures TP-05, TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-PREMIUM, DEC-INTERFACES.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-008 — Peripheral threat salience

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-SESSION-MONITOR

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The session monitor shall make admitted threats noticeable in peripheral vision: an admitted critical warning switches the map frame and a labelled banner to the critical state for the warning lifetime, newly admitted enemy sightings are marked once, and stale or missing capture dims the map with a labelled stale state.

**Failure behavior:** Routine updates never flash or pulse; no motion is derived from predicted paths, decay or unobserved data; reduced motion replaces animation with static emphasis.

**AC-UI-008:** Given the session monitor shows a live field with valid capture; when a critical warning is admitted, then revised, and capture later becomes stale; then the map frame and banner enter the critical state within the same admission, clear on revision or expiry, and the stale state dims and labels the map instead of keeping live markers.

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-VISUALS, DEC-RISK-DETAIL.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [UX-SPEC.md](../design/UX-SPEC.md), [VISUAL-DESIGN-PROPOSAL.md](../design/VISUAL-DESIGN-PROPOSAL.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json), [design-tokens.json](../../contracts/design-tokens.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-009 — Edge quick panel

**Scope:** extension · **Priority:** extension · **Target milestone:** M3 · **Basis:** owner_decision / DEC-EDGE-ORB; DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218 (UI-045 exception pointer)

**Product needs:** PN-013 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-ALERT

The optional edge orb shall reveal only after the pointer rests in its hot zone for the reveal dwell (default 1 s, adjustable), showing a continuous 80% to 100% scale cue during the dwell, and shall accept clicks only once revealed. The one exception is the passive voice indicator of UI-045, which takes no input and keeps every other limit of this requirement. Only the revealed circle and open panel may accept mouse clicks. The outermost 8 px shall remain click-through in every state. The orb shall never take keyboard focus, cover PROTECTED_REGIONS or appear outside a match, without Dota foreground, or in exclusive fullscreen. Its three-channel mixer and Focus mode are specified by UI-011. Each orb or panel click shall be checked for foreground activation; on activation the panel closes and the orb fails closed for the rest of the match. Keep honest status, a Settings off switch and a UI-006 keyboard-reachable twin for each control.

**Failure behavior:** A qualified critical alert closes the panel and locks the orb in the same admission without delaying the critical cue. Unknown status is never shown as ready. Log activation, close the panel and restore click-through immediately. Hide the orb if click-through cannot be guaranteed.

**AC-UI-009:** Given a supported Windows borderless live or bot match with Dota foreground and the orb enabled; when across normal live or bot matches the tester uses the orb or panel and exercises hover, protected regions, focus loss and Settings, and admits a qualified critical alert while the panel is open; then at least 30 orb or panel interactions are logged with zero activation_detected; only guarded hit regions receive orb input and the outer 8 px pass clicks through. No orb or panel pixel intersects PROTECTED_REGIONS. The panel closes and the orb locks in the alert admission while the cue meets its acoustic deadline. Unknown stays unknown, the orb hides outside a match or in exclusive fullscreen, and an induced activation closes the panel, restores click-through and hides the orb until the match ends. Settings can disable the orb and each panel control has a keyboard-reachable deck twin.

**Verification:** synthetic, native, acoustic; procedures TP-05, TP-13, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [NFR.md](../quality/NFR.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [runtime-status.schema.json](../../contracts/runtime-status.schema.json), [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Implement the built-in fail-closed foreground activation guard. Choose window internals within the specified input and critical alert boundaries.

#### UI-011 — Orb sound mixer

**Scope:** extension · **Priority:** extension · **Target milestone:** M3 · **Basis:** owner_decision / DEC-EDGE-ORB

**Product needs:** PN-013 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-ALERT

The orb panel shall present vertical channels in a fixed order: Game (Dota 2) first, then up to three slots the user configures in Settings, so the panel never shows more than four channels. A slot is the Kohbor announcer, the Music channel (a user-selected application, or the first running default), or another application that has a Windows audio session, chosen by executable name (for example Discord). Slot order is editable; the defaults are Kohbor and Music. Each channel shall provide a 0 to 100% level and mute, applied within 100 ms. An application with several sessions shall show their common value, or a mixed state with the range when they differ, and a change moves all of its sessions together. A configured application with no live session shall show the missing state. Focus mode shall lower every non-game application channel (Music and added applications) to an adjustable default of 20%, never raising a lower level, and restore each prior value on a second activation; the Kohbor announcer is never lowered, so Kohbor alerts stay audible (owner decision 2026-11-22). An optional user-assigned Focus hotkey is off by default. Show honest missing/unreadable session states and explain failed sets while restoring the last read level. Every control, including the slot editor, shall have a keyboard-reachable UI-006 deck twin. A fader wheel step is 5% and is active only while the panel is open. The panel shall fit one to four channels at 720p and 1080p without overflow, never cover a protected region and keep the 8 px click-through edge.

**Failure behavior:** Never show a missing or unreadable session as controllable, and never show one invented value for an application whose sessions differ. Refuse more than three slots, a duplicate application, Dota as a slot, or a second Kohbor or Music slot; an invalid stored setting falls back to the defaults. On set failure restore the last read value and state the reason. Preserve Dota focus and critical-alert priority.

**AC-UI-011:** Given a supported match, present, mixed, missing and unreadable sessions, and mixer settings with zero to three slots (Kohbor, Music and an added multi-session application), Focus level and optional hotkey; when the player configures and reorders slots, adjusts, mutes, focuses, restores, uses a wheel and encounters missing or failed sessions; then the panel shows Game first and at most four channels in the configured order and fits at 720p and 1080p without covering a protected region, each present channel exposes its actual 0 to 100% value and mute, a mixed application shows its range and moves all sessions together, a configured application without a session shows the missing state, Focus lowers every non-game application channel to the selected level, never lowers the Kohbor announcer, and restores each prior value, the hotkey is inactive unless enabled, wheel steps by 5% only with panel open, failures are honest, invalid slot settings are refused, and every control has a deck twin.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [NFR.md](../quality/NFR.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [runtime-status.schema.json](../../contracts/runtime-status.schema.json), [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Implement the built-in fail-closed foreground activation guard. Choose window internals within the specified input and critical alert boundaries.

#### UI-010 — Display-only hero pick card

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-PICK-STATS

**Product needs:** PN-014 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-INGEST, CMP-VISION

One right-edge column at x=1728–1907 at 1920×1080, scaled with height, shall grow down from y=132 to fit its sections (owner choice of Option A, 2026-11-22), end no lower than y=860, use text no smaller than 12 px at 1080p, and shall show a read-only suggestions list before the own pick and the pick card after it. V1 list entries show hero, historical win rate in the selected bracket and game count; under 1,000 games show a low-data state. Show five estimated position groups labelled “ค่าประมาณ” (estimate). The list may include banned or picked heroes and shall say so. Never show win-chance %. Position and bracket are set in the deck; the in-game bar is read-only and has a separate on/off switch. The pick card remains phase-gated; v2 strike-out depends on Draft Bar 5b only. Within one draft, a Draft Bar 5b slot keeps its last identified hero until another hero is identified for that slot or the draft phase ends; it is then cleared as before (owner decision F3, 2026-11-23). The list is meta first: most picks in the selected bracket, then win rate. Counter-pick suggestions (DEC-PICK-STATS revision 3) come only from a reviewed static counter table shipped with the app, with a reason, patch and date per row; they show in the deck and, at most three rows on top under “แก้ทาง {enemy}”, in the in-game column, only while at least one enemy hero is identified by Draft Bar 5b and both the slot side and the own side are known. Counters carry no statistic and no win-chance %, and stay behind a build switch until the owner has reviewed the table and an in-game mock. A statistical matchup edge awaits an adequate data source and remains an open dependency.

**Failure behavior:** Hide without an admitted own pick, a supported placement or an active draft phase. Suppress v2 comparisons when 5b is unavailable and keep eligible v1 content. Remove previous hero statistics immediately on a repick or swap.

**AC-UI-010:** Given an admitted draft, deck-selected position and bracket, and supported 1920×1080 layout; when the player picks or changes hero, advances through selection, strategy and showcase, and uses builds with and without admitted 5b output; then the single column occupies x=1728–1907 from y=132 to no lower than y=860, scaled with height, with text no smaller than 12 px, and shows the read-only list before own pick and existing pick card after it; the list shows historical bracket win rate and game count, labels under-1,000 samples low-data and five position groups as estimates, discloses that listed heroes may be banned or already picked, never shows win-chance %, accepts no in-game input, and has its own on/off switch; v2 only strikes picked heroes when 5b is available; counter suggestions appear only from the shipped reviewed table, only with at least one identified enemy and known slot and own sides, at most three in game, never as a statistic, and none while either side is unknown; a statistical matchup edge remains unavailable pending a qualified source.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DRAFT-BAR-SPEC.md](../design/DRAFT-BAR-SPEC.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces within the stated behavior, permissions and evidence thresholds.

#### UI-015 — Overlay layout editor

**Scope:** extension · **Priority:** extension · **Target milestone:** M3 · **Basis:** owner_decision / DEC-EVENT-RUNE-SPAWN

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Settings shall offer a layout edit mode that shows a 16:9 preview of the screen with each registered overlay widget as a box the user can drag and resize (scale presets or a slider). Boxes snap and clamp to the safe area: they never cover the protected regions (minimap, bottom HUD, top bar, announcement) nor the 8 px screen edges. The one exception (owner decision 2026-11-22, DEC-EVENT-RUNE-SPAWN revision 5) lets the map-objective card enter the top of the announcement region by at most 24 px at 1080, scaled with screen height, so that it can sit under the danger meter; every other widget stays fully blocked. A saved copy of an earlier default is read as the current default; any other saved layout still wins. Each widget has reset to default. Layouts persist per widget id in a local prefs file with a schema_version; the editor is reusable for other widgets, and only the map-objective card (ALERT-008) is registered now. The edit mode is a Settings surface; the in-game overlay stays click-through.

**Failure behavior:** An unreadable or invalid layout file or entry falls back to that widget's default and is reported; an out-of-bounds value is clamped into the safe area, never applied raw. Changing a layout never steals Dota focus or makes an overlay window interactive.

**AC-UI-015:** Given the layout editor with the objective card at its default, 1920x1080 and 2560x1440 previews, and a corrupt layout file; when the user drags and resizes the card into protected regions and edges, resets it, and restarts; then the box always stays inside the safe area and off the protected regions except that the objective card may enter at most the top 24 px (at 1080, scaled with height) of the announcement region and is clamped there when dragged deeper, a widget without that allowance stays fully blocked, the default card sits centred under the danger meter with a 4 px gap, reset restores the default, the saved layout persists with its schema_version and is applied to the card in the overlay, a corrupt file falls back to the default, and each change writes one layout_changed info line.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the editor's internals, preset values and the prefs file layout within the safe-area, persistence and click-through boundaries. Reference products may inform the interaction; copy no assets.

#### UI-016 — Second-monitor Live layout

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-LIVE-SECOND-MONITOR

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The Live page shall offer a per-device second-monitor setting: off by default, monitor 2 left of the main monitor, or monitor 2 right of it. The pinned layout applies only while a match runs (draft, pregame or live with the host answering); before or after a match, during an unknown phase, or after host loss, the centred layout shows and the stored side remains available on the Live page. In pinned mode, the captured minimap panel is pinned to the inner edge that touches the main monitor. Five enemy cards sit in one row directly above the minimap and our five cards sit in one row directly below it; each row has the same width as the map panel, with all cards ordered by slot ID. The map panel and two rows fit the measured Live box without clipping or scrolling. All ten cards use the replay viewer's shared full structure; there is no separate own-hero card, and the own hero occupies its team slot with a subtle highlight and 'You' chip. No hero identities are added by UI-016; the panel may show only the existing observed total 'เห็นศัตรู n/5'. The map panel's outer area is a priority grid shown only in live phase: objective timers, own-hero HP log, agent orb, own farm graph, and team kill timeline, dropping lowest-priority panels first when they cannot fit. Objective timers for the next power rune, bounty, wisdom, lotus, Tormentor, day/night and Roshan respawn reuse the existing ALERT-008 timing table without changing alert behaviour; every table-derived timer shows the patch written on its row (for example 'กติกา 7.42') and does not claim that the running game uses that patch. Timers advance only from fresh admitted GSI map.clock_time. Day/night state comes from fresh admitted map.daytime or nightstalker_night; time to the next switch is '— ไม่ทราบ' unless a cycle rule is recorded. Lotus is '— ไม่ทราบ' while no schedule rule exists. Roshan respawn is '— ไม่ทราบ' unless a fresh admitted map.roshan_respawn_seconds value or a verified respawn-window rule supplies it; the 'Roshan ตาย' control appears only with a verified respawn-window rule. The HP log lists newest-first own-hero GSI HP drops, merges drops no more than 0.5 s apart, includes game time, HP lost and HP after, labels the source as unknown, retains a 60 s HP sparkline, omits heal rows, and remains in memory for the current match only. The orb uses one round waveform SVG and the exact label 'เอเจนต์ (เสียง) — เร็ว ๆ นี้'; it has a slow idle breath and animates on Kohbor's own output playback, follows a real mixer level only if available, otherwise shows playback activity without a fake level, honors reduced motion and hidden-window state, and has no microphone or input. Speech-to-speech, STT and TTS wait for local voice-assistant RAM measurement (Full MVP step 3, VOICE-001..007). The farm graph uses own GSI GPM, XPM and last-hit samples in memory and marks LH@10 only after the game clock passes 10:00; the kill timeline uses the same score samples as the scoreboard and does not replace the existing three-minute momentum bar. Panels never scroll or overlap, keep text at least 12 px, and disappear from lowest to highest priority as the outer box shrinks; all five fit at 1920×1080. The map overlay draws only on Kohbor's captured map image in pinned mode while the map is shown in pregame or live, and is absent while the draft board is shown: power-rune spots, bounty runes, wisdom runes and lotus pools show game-clock seconds during the last 60 s and briefly show 'พร้อม'; timing reuses ALERT-008 and shows its recorded rule patch. Known coordinates use local replay rune-event world positions transformed with the official game overview calibration of their source patch (resource/overviews/dota.txt; alignment with the captured in-game minimap is measured under UI-027 AC-5) and carry their replay patch/build provenance (DEC-PATCH-742-DATA-20261206); unknown positions are omitted and no installed-game patch is inferred. Roshan's active pit and side-switch pulse/label appear only when a verified rule or admitted GSI field identifies the pit and switch; roshan_state or roshan_respawn_seconds alone does not identify a pit, so its marker stays '— ไม่ทราบ' without such a source. The navigation rail moves to the outer edge and the friends rail collapses only while pinned mode is active during a match. Card portrait, icon and font sizes may scale, but card text remains at least 12 px; below the smallest size that can show all ten cards legibly, the existing window-too-small state appears. The map geometry is determined from the Live box, never by card or panel content. The map uses the existing live capture path, scales smoothly, never identifies heroes from image pixels or draws motion arrows (UI-027 last-seen marks carry only the GSI `unitname` identity, DEC-MINIMAP-LAST-SEEN-20261206), and remains visibly stale when its source is stale. The pinned map uses the UI-002 scoreboard header and kill-momentum rules; the global status chips may wrap, and the side selector remains one compact segmented control without header overlap.

**Failure behavior:** Without a stored side, outside a match, during an unknown phase or after host loss, show the centred layout and keep the side selector available. If the measured box cannot show the two five-card rows and map panel legibly with card text at least 12 px, show the existing window-too-small state; never scroll, clip cards or move/resize the map because of card or panel content. If the outer area is too small for every panel, omit the lowest-priority panels first. Missing, stale, malformed or patch-unverified objective rules show '— ไม่ทราบ'; unknown rune, lotus or Roshan positions are not drawn, and an unverified pit never gets a marker. The Roshan death button is absent without a verified respawn window. Unknown values remain dashed slots or em dashes, never zero or guessed values. A stale or unavailable capture keeps its stale or waiting presentation; an old frame is never shown as live. Damage attribution remains unknown; missing hero timers are not inferred; no listening state, microphone, input field or fake audio level is shown.

**AC-UI-016:** Given left and right second-monitor settings at 1920×1080, 1600×900 and 1440×900, plus an undersized window, before/during/after a match and with a stale capture; own GSI samples with HP drops, healing and missing fields; a verified and an unverified objective schedule; and playback with and without an output-level meter; when the player selects a side, resizes the window or enters/leaves draft, pregame and live phases while the GSI game clock and team scores advance; then while the setting applies the enemy five-card row is directly above the map panel and our five-card row directly below it, all three regions share the map panel width and remain inside the box with no overlap, scroll or clipping, every card remains complete at 12 px text or larger, and map geometry does not depend on card or panel content; on both edges all five outer panels fit at 1920×1080, and smaller 1600×900 and 1440×900 boxes omit panels from lowest priority upward while preserving text at 12 px or larger; the damage rows are newest-first and merge drops within 0.5 s, do not attribute damage, and omit muted heal rows while the HP sparkline includes observed gains; the orb has no input controls and never shows listening or a fabricated level, is static under reduced motion or when hidden, and tracks only admitted output playback; the farm graph uses own GSI samples and marks LH@10 only after 10:00, while its kill timeline uses the scoreboard's same score samples and leaves the three-minute momentum bar intact; objective and Roshan values are '— ไม่ทราบ' unless current-patch rules or admitted GSI fields verify them, and unknown map positions are omitted; below the legible minimum the window-too-small state appears; outside a match, at an unknown phase or after host loss the centred layout returns and the stored side remains reachable on the Live page; the shell header/footer stay visible and only the pinned-mode navigation rails change.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [design-tokens.json](../../contracts/design-tokens.json)

**Implementation freedom:** Choose the measurement, storage and CSS mechanism. Keep the map geometry independent of content (UI-002) and the setting local to the device.

#### UI-017 — Second-monitor content from admitted sources

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-LIVE-SECOND-MONITOR

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

In either in-match Live layout, all ten hero slots shall use the replay viewer's shared card, ordered by slot ID: the full card structure, or in the centred layout the reduced card of UI-002 when the box has no room for ten full cards. The own hero occupies one of the five slots on its team, is subtly highlighted with a 'You' chip, and takes admitted values from GSI. Other ally identities come only from same-session Draft Bar memory; HP, mana and skills remain em dashes or dashed slots until a consented peer source is admitted (PEER-003, PEER-010), and an ultimate-dot state appears only from an admitted topbar.ally_ult_state source. Enemy identity comes only from same-session draft memory; HP, mana, skills and stats remain unknown unless an admitted source supplies them. Every value retains its source meaning; ally HP is never read from the in-game top bar and abnormal states (stuns, targeting) are not shown.

**Failure behavior:** Unknown is an em dash, never zero, never a guessed side and never a guessed cooldown. If the own team or own hero cannot be matched, the ally cards stay unknown and no ultimate-dot state is bound to a guessed ally. An unrecognised dot value is unknown. Cooldown zero is not proof of castability; passive, unlearned, unknown and stale remain distinct. No value is inferred from account or premium status. An unknown slot is a dash or a dashed slot, never a question-mark tile. A value is bound to a card only when its session, slot and identity all match; data from an unverified unit is never shown.

**AC-UI-017:** Given a session with and without admitted draft identities, a known and unknown own team, risk counts present and absent, no objective source, own GSI abilities, ally ultimate-dot inputs present and absent, and peer data present and absent; when the second-monitor Live page renders; then both layouts show exactly five own-team slots and five enemy slots in slot order using the shared replay-card structure; the own hero appears once in its team row and its admitted values come from GSI; ally vitals/cooldowns appear only with admitted peer sharing; enemy values remain unknown without an admitted source; unknowns render as em dashes or dashed slots, no enemy value is inferred, and abnormal states are absent.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json)

**Implementation freedom:** Choose presentation within the Command Deck tokens. Add a new source only through its own requirement and decision.

#### UI-018 — Second-monitor rune countdowns on the minimap

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-LIVE-SECOND-MONITOR

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Only while pinned mode shows the minimap in pregame or live (not while the draft board is shown), the minimap overlay shall draw original countdown labels at known normalised positions for the next power-rune spots, bounty runes, wisdom runes and lotus pools. A label appears only during the last 60 game-clock seconds before an occurrence and says 'พร้อม' briefly at and just after the spawn; it never uses wall time to advance the game clock. Timing reuses the ALERT-008 schedule rules or admitted GSI fields; each table-derived countdown shows the patch recorded on that rule and does not claim a mapping to the installed game patch. It uses the admitted GSI game clock and duplicates no spawn table in the renderer. Rune coordinates come only from local replay rune events and the official game overview calibration of their source patch (resource/overviews/dota.txt; alignment with the captured in-game minimap is measured under UI-027 AC-5) (DEC-PATCH-742-DATA-20261206); each coordinate carries source patch and build provenance, and a missing build or unknown coordinate is not inferred. Roshan's active pit and side-switch pulse/label appear only when a verified rule or admitted GSI field identifies the pit and switch; roshan_state or roshan_respawn_seconds alone does not identify a pit, so the map shows '— ไม่ทราบ' without a guessed marker. Roshan respawn is '— ไม่ทราบ' unless a fresh admitted roshan_respawn_seconds or verified respawn-window rule supplies it; the manual 'Roshan ตาย' control appears only when the respawn window is verified. Overlay labels never take pointer input and are drawn only over Kohbor's captured map image. Rune presentation follows D.4: the minimap uses a distinct rune-type mark and time-only chip; the rune names live in a legend below the map. Show the full text chip only inside that rune alert lead time (or in the final ten seconds when no user lead applies). Use distinct shapes for rune kinds and a dashed ring where the coordinate/source patch differs from the schedule patch; this provenance does not claim the installed game patch.

**Failure behavior:** A missing, malformed, stale, patch-unverified or unavailable schedule shows '— ไม่ทราบ' in the objective panel and no countdown labels on unknown spots. Positions absent from admitted local map data remain omitted; approximate pixels are never promoted to measurements. An unverified Roshan pit remains '— ไม่ทราบ' with no pit marker or side-change pulse, and no Roshan death control appears without a verified respawn rule. Overlay labels never draw without Kohbor's own map image, never appear outside pinned live mode, and never accept pointer input. Unknown spots, schedule, source patch or scan state remain omitted or explicitly unknown; do not invent map coordinates or imply installed-patch compatibility. The legend must identify only admitted rune types and patch-difference rings must be dashed and described as provenance.

**AC-UI-018:** Given verified and unverified current-patch schedules for power runes, bounty, wisdom, lotus and Tormentor; known and unknown normalised spot positions; a stale or malformed schedule; admitted and absent GSI roshan fields; and an own captured map frame that is fresh, stale or absent; when the pinned minimap renders and the GSI game clock advances; then known rune and lotus positions show seconds only in the final 60 game-clock seconds and briefly show 'พร้อม'; no wall-clock extrapolation or guessed pixels appear; unknown schedules and positions remain unknown or omitted; Roshan pit and side-change information appears only when verified, otherwise the overlay says '— ไม่ทราบ' without a pit marker; Roshan respawn and its manual death control remain unavailable unless both rule and signal gates are met; the overlay is pointer-inert and appears only over the captured map image in pinned live mode;  On the map, each known rune shows only its type mark and time until the configured alert lead threshold; the full chip appears only within that lead (or final ten seconds without a configured lead). Rune kinds have distinct shapes, names appear in a legend below the map, and a source/schedule patch difference uses a dashed ring. Unknown positions remain absent. [DEC-UX-REVIEW-20261125]..

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose marker shapes, colours and the label style within the Command Deck tokens. Do not duplicate the ALERT-008 timing table.

#### UI-019 — Second-monitor broadcast-style draft board

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-LIVE-SECOND-MONITOR

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

In second-monitor mode, while the draft runs, the centre map panel shall show a broadcast-style draft board instead of the minimap, in the same bounded map region: one row per team (Radiant, then Dire), five slots each, with our side marked when the own team is known. Each slot shows the hero portrait and name once identified by Draft Bar 5b in the same session, and the player name from Draft 5c only while the visible show-player-names setting is on; names stay in memory for the current match only and are never written to disk, logs, events or the network (DEC-DRAFT-BAR). Our side shows the picked hero's historical win rate in its estimated position group, labelled as an estimate; the enemy side shows the win rate and an estimated lane from the position groups, labelled as a guess. Statistics come only from the hero statistics projection under DEC-PICK-STATS and its consent. No win-chance percentage is shown. When the draft ends the square returns to the minimap.

**Failure behavior:** An unidentified hero, a missing name, a name while the setting is off, or a missing or out-of-range statistic shows an em dash. Statistics are shown only for identified heroes. Low-data statistics carry a low-data label.

**AC-UI-019:** Given a draft with some heroes identified, the own team known and unknown, names present with the setting on and off, and statistics present, absent and out of range; when the second-monitor Live page renders during the draft and after it; then the map square shows two team rows of five slots; identities come only from same-session draft memory; names appear only with the setting on; our side shows an estimated win rate and position, the enemy side a win rate and a guessed lane; no win chance appears; unknown values are em dashes; and the minimap returns after the draft.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the board styling within the Command Deck tokens. Add a statistics or names source only through its own requirement and decision.

#### UI-012 — In-memory deck draft strip

**Scope:** extension · **Priority:** extension · **Target milestone:** M3 · **Basis:** owner_decision / DEC-DRAFT-BAR

**Product needs:** PN-015 · **Primary design:** CMP-READMODEL · **Design components:** CMP-VISION, CMP-INGEST, CMP-READMODEL

During HERO_SELECTION, STRATEGY_TIME and TEAM_SHOWCASE, the Live page in the control window shall show the ten top-bar hero slots with an identified hero name or an unknown state with its reason. This extension is supported only at 1920×1080 and 100% scale. Slot imagery, identification results and reasons shall remain in memory for the current match only; clear them at match end, session change and application exit. Draft Bar data shall never be shown in the overlay, written to logs or disk, or sent over the network.

**Failure behavior:** At unsupported resolution or scale, failed capture, or insufficient identification confidence, show unavailable/unknown with the actual reason; never guess a hero or retain values from another match/session.

**AC-UI-012:** Given an owner-played Dota draft at 1920×1080 and 100% scale with an admitted session; when the Live page is shown during HERO_SELECTION, STRATEGY_TIME or TEAM_SHOWCASE, including unsupported geometry, capture/identification failure and match/session/app clear boundaries; then all ten top-bar slots show the correctly identified hero name or unknown with a reason; unsupported conditions expose their actual reason; the strip remains in-memory and control-window only with no overlay/log/disk/network sink, and data clears at match end, session change and app exit. Accuracy evidence remains NOT_RUN until an owner-played draft is observed.

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DRAFT-BAR-SPEC.md](../design/DRAFT-BAR-SPEC.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Keep draft pixels, hero identities and unknown reasons in the in-memory control-window path; do not add a persistence, network or overlay sink.

#### UI-013 — Show-app hotkey

**Scope:** extension · **Priority:** extension · **Target milestone:** M3 · **Basis:** owner_decision / DEC-SHOW-APP-HOTKEY

**Product needs:** PN-016 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

A global show-app hotkey, default Ctrl+Alt+X, shall toggle the control window. When the control window is hidden, minimized or not focused, a press shows, restores and focuses it; when it is visible and focused, a press hides it (to the tray when the tray icon exists) and returns the foreground to the window that was foreground before the show, if that window still exists. The hotkey shall be registered with the operating system hotkey registration only: no keyboard hook, no synthesized input to any process and no read of another process. It is on by default, has a Settings switch, and is remappable with registration-conflict detection and transactional replacement. Support is promised over borderless fullscreen and windowed Dota; Settings discloses that in exclusive fullscreen the game may minimize when the window comes up.

**Failure behavior:** If registration fails, keep the prior working binding (or none), show the error with its reason, and never silently choose another key. Reject baseline and Windows-reserved keys. Warn when an Alt-only key may take a Dota binding. Do not show the overlay, HUD or orb as a side effect; they keep their own visibility and focus rules.

**AC-UI-013:** Given the hotkey enabled, Dota in borderless fullscreen or windowed mode, and the control window hidden to the tray, minimized or behind Dota; when the player presses the hotkey, presses it again, remaps it to a free key, remaps it to a key another program holds or to a reserved key, and disables it; then the first press brings the control window to the foreground and the second hides it with Dota foreground again; no synthesized input is sent and overlay or orb activation_detected stays zero; a free key replaces the old one, a held or reserved key leaves the prior binding working with a visible error, and disabling releases the key; Settings discloses the exclusive-fullscreen limit.

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the registration thread, preference file and capture UI. Keep RegisterHotKey-only input, the toggle and focus-return behaviour, and transactional replacement.

#### UI-020 — Overview player dashboard and news

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-OVERVIEW

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Overview page shall show only the player's own data and Kohbor news, in two columns, and shall always lay out every section, whatever data exists. The main column shows statistics from the local match history (MEM-006) merged with OpenDota own-match history only after the user's explicit opt-in (MEM-006): the overall win rate with its base count and, while counted matches include unknown types, the label "All modes (ranked/unranked not yet separated)" (Thai "รวมทุกโหมด (ยังแยก ranked/unranked ไม่ได้)"); a wins/losses/no-result donut with the match count in its centre; the latest counted results as 20 win/loss slots titled with the true count, empty slots drawn as outlines; a 10-match rolling win-rate trend whose frame, axes and gridlines are always drawn and whose line appears only from 10 counted matches; two best-hero panels like Dota Plus, "best of all time" and "this month" (the local calendar month, whose start the renderer sends to the host), each with three cards showing the bundled hero icon, name, games, wins–losses, win rate and average K/D/A, ranked by win rate among heroes with at least 3 counted games (then more counted games) and filled by most played when fewer qualify; and a recent-matches table with hero, W/L or an em dash, K/D/A, duration, date and source badge. The side column shows the news feed (UPDATE-005): the pinned post first, a type filter (all, announcements, app updates, patches) and an "all news" control that expands the list in place. The page shows no readiness or GSI content, and the shell's GSI and game status chips are hidden on the Overview page only. The OpenDota card replaces the coming-soon card: its Thai and English disclosure names the own 32-bit Steam account ID sent to api.opendota.com, the provider's visibility of IP address and request time, and the request-stop/cache-delete effect of revocation; consent defaults off. The same consent switch appears in Settings. Off, loading, merged, empty, private-profile, not-found, rate-limited, budget-exhausted, offline and unavailable states stay explicit; a private profile shows 'Expose Public Match Data' and Retry, and rate/offline failures show cached data and its fetch time.

**Failure behavior:** With no counted matches the rates read 0.0% over a base of 0 matches with the all-modes label, the donut is an empty grey ring with 0 in its centre, all 20 result slots are empty outlines, the trend frame shows a faint "needs at least 10 matches" note, and the table keeps its header with faint empty rows up to five; loading, unavailable and empty histories add a one-line note instead of collapsing a section. Empty best-hero slots hold a fixed set of three placeholder heroes (Pudge, Juggernaut, Crystal Maiden) with every stat at 0, 0–0, 0.0% and 0.0 K/D/A, shown desaturated with a "Placeholder" chip and the tooltip "No data yet — showing a placeholder slot"; a placeholder never repeats a real hero and never counts toward any number. A real value that is unknown shows an em dash, and a match with no result is never counted or shown as a loss. The news column shows loading, offline with the cached fetch time, unavailable, empty or switched-off states; a news failure never blanks the statistics column. OpenDota is not contacted while consent is off. Private-profile, empty, 404, rate-limited, budget-exhausted, offline and unavailable outcomes remain distinct; rate/offline outcomes preserve cached rows and their fetch time, and revocation prevents late cache writes.

**AC-UI-020:** Given an empty history and a history of about 25 matches with counted, unknown-type and no-result matches, heroes with fewer and more than 3 counted games, matches on both sides of the local month start, and news views that are loading, current, offline with cache, unavailable, empty and switched off and OpenDota host replies for loading, merged, empty, private profile, 404, rate limit and offline cache; when the Overview page renders in Thai and English and the user changes the news filter and expands the news list; then every section is laid out in both cases; with no data the tiles read 0.0% and 0 matches with the all-modes label, the donut is an empty ring with 0, the 20 slots and the trend frame are empty, the table shows five faint empty rows and both best-hero panels show three labelled, desaturated placeholders with zero stats; with data the rates use counted matches with their base count, the donut splits wins, losses and no result, the trend line appears only from 10 counted matches, each panel ranks by win rate from 3 counted games and falls back to most played, the month panel uses only matches from the local month start, and remaining slots are placeholders; the news column shows the pinned post first and the filtered, expandable list or the matching state; the OpenDota card and Settings disclose the account ID, recipient, IP/time exposure and revoke effects before opt-in, default off; the private-profile state shows 'Expose Public Match Data' and retry; empty, 404, rate-limited, budget-limited, offline and unavailable states are explicit, with cached data and fetch time on rate/offline; and each real match row shows Kohbor or OpenDota as its source; and no GSI or readiness chip appears on the Overview while other pages keep them.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the layout details within the Command Deck tokens and the variant D design. Add a statistics source only through its own requirement and decision.

#### UI-021 — Analytics replay workspace (Playback tab) and match library

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-V2; DEC-ANALYTICS-LAYOUT; DEC-LANE-EXPECTATION; DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Analytics destination shall retain the `insights` route. Its sections and match page are governed by UI-028 and UI-029 (DEC-ANALYTICS-PARITY-20261211). The measured three-region replay workspace below is the Playback tab of the match page, and every rule of this requirement applies there unchanged unless the text says otherwise. The workspace has Radiant cards, a centre replay stage and Dire cards alongside a resizable right pane that holds the assistant of UI-022; that pane and the left notes and reports panel each collapse to a rail on every tab of the match page. The summary that sat above the assistant is now shown on the Overview, Scoreboard, Graphs, Log and Focus tabs (UI-023). The shell header contains Analytics controls in one row, now including the section bar of UI-028; complete picker fields collapse in the approved order or move into a menu, and labels never truncate. The stage uses a square map with the playback timeline directly below it; the lane strip is removed and kill scores move into team headers. Size classes use measured page width, per-class stored pane preferences, clamped dimensions, four keyboard-accessible resize handles, reversible collapse rails and reset. Target map sides are 374 px at 1366×768, 448 px at 1440×900, 640 px at 1920×1080, 1,068 px at 2560×1440 and 440 px at 1920×1080 at 125 percent scaling. At compact sizes, non-selected cards use compact density and the selected hero retains every setting-visible row; hero cards do not scale below 85 percent before the roster-strip fallback. Analytics stat labels use the available stat icons at the approved larger size with accessible titles. The status tray shows only bundle-provided modifiers, prioritized icons, duration rings and seconds, a “+N” overflow list, and never removes crowd-control entries; for bundles older than schema 3.2 or where fields are unknown, missing permanent buffs, auras and stack counts show “บัฟถาวร ออร่า และจำนวนสแต็ก ยังไม่มีในข้อมูลรีเพลย์”. The renderer never derives Duel-win or tower buffs. One shared 13-checkbox hero-card display preference defaults every field on, removes hidden cells and reflows rows without gaps, and is exposed in Settings and Analytics quick access; Live wiring follows the OV merge. Selecting text offers Ask, Go to time when its timestamp is known, and Note. Ask puts a source/time quote chip in the composer without a tab change; one selected passage creates one note. Keyboard controls include Ctrl+\, Ctrl+Shift+\, Ctrl+J, Ctrl+Alt+0, F6/Shift+F6, I and Ctrl+Shift+A/N. Lane analysis shall preserve the approved raw lane result and add a separate score, expected score and verdict; the lane cards, readings and “ค่าเฉลี่ยของคุณ” display move to the Lanes tab when it opens, unchanged, and stay where they are until then. Expectations use the role baseline and reviewed coach rows only; an unavailable expectation displays "ยังไม่มีค่าคาดหมาย" with the raw result, never a guessed value. Every added reading is labelled "ทดลอง · เกณฑ์ชั่วคราว" until R1, R2 and R3 pass. Show the user's own lane average separately as "ค่าเฉลี่ยของคุณ" and never blend it into the expectation. Lane cards show score, available components, expectation source and verdict; the matchup strip repeats "เกินคาด / ตามคาด / ต่ำกว่าคาด" and optional "มาก" when space permits, and falls back to the lane card when crowded. Turbo boundaries and unsupported or unknown lane shapes remain unknown. Match result sources resolve in order: engine, local GSI history keyed by match hash, own OpenDota history only when enabled, then unknown; conflicting sources produce unknown and a warning. Calibration refuses fewer than 30 lanes and writes a report plus proposed constants v1 and its hash without changing the shipped constants table. Coach review enforces blind, half-blind and revealed stages and exports constants and bundle hashes without personal data. R1 requires calibration on at least 30 lanes; R2 requires at least 15 blind coach reviews, at least 70 percent agreement and no opposite-direction pair; R3 requires no unexplained contradiction between score sign and the coach reading of raw values. The Analytics host stores local derived lane rows for all three lanes at <app data dir>/analytics/lane-history.json, atomically and bounded to the newest 1,500 rows. Rows contain no player names or IDs, match IDs or match hashes, or file paths. Clear-history deletes the lane store and calibration report. Coach Review belongs in Lab or Developer mode. "ค่าเฉลี่ยของคุณ" may appear on screen but is never part of an AI digest/request. Provide per-match deletion of chat, notes and reports even when replay data has been evicted or removed. Lane dedup uses a separate irreversible HMAC(install key, bundle hash) token file, deleted by clear-history; clear the existing lane store once. The Analytics match list replaces the match dropdown and the Replay/JSON report sub-tab, and is the library of the Matches section (UI-028). It is bounded to the page and independently scrolls with up to 200 rows, groups rows under newest-first Thai calendar-day headings, offers date chips for all/today/7 days/30 days and a picker for one day, result filters for win/loss/all, and a filtered count. Rows show time, own hero portrait/name, result, duration, replay state, and open/parse/re-parse/remove actions; one “เพิ่มไฟล์ .dem” button sits by the list. Unlinked rows derive own hero/result only from a replay bundle carrying player account IDs and a locally known own account ID; otherwise both remain “— ไม่ทราบ”.

**Failure behavior:** Invalid or evicted bundles show an explicit unavailable or replay-removed state. Missing result, own hero, lineup, duration, score, size, card or chart values remain unknown and render “—”. If saved chat history cannot be read, show an unavailable state rather than inventing or replacing the transcript. Raw HTML and model-controlled SVG attributes are inert; unsafe schemes and invalid document IDs cannot navigate; only approved #t= and #ev= links seek. An invalid or over-limit kohbor-chart block is shown as a code block with a validation reason. A missing reviewed expectation stays null and shows "ยังไม่มีค่าคาดหมาย" with the raw result. Unknown boundaries, unsupported shapes and missing required score components stay null with a reason. Calibration does not write the constants table, and no reading loses its trial label before R1, R2 and R3 pass. Conflicting match result sources show unknown and emit one warning. Corrupt lane history is unavailable and logged; a failed atomic write preserves the previous file. The lane store never exceeds 1,500 rows and contains no person or match identifiers. A failed clear reports the deletion failure. Personal-average values never enter AI request projection, digest, transcript or provider payload. Per-match chat, notes and reports remain independently deletable when replay files or bundles are absent. Clear-history removes the dedup token file and the current lane store according to the one-time migration. Pane values remain clamped by the measured window class, and reset changes only that class. When status data is absent, render the approved information note rather than estimating permanent, aura, Duel-win or tower effects. A hidden card field is removed from layout rather than replaced by an empty placeholder. A selected quote without a known timestamp remains quotable and can be saved as one note, but offers no seek action.

**AC-UI-021:** Given the 1366×768, 1440×900, 1920×1080, 2560×1440 and 1920×1080-at-125-percent window models, known and unknown replay bundle fields, known and unknown replay bundle fields, complete same-match chat.json turns, hostile and safe Markdown, valid and invalid kohbor-chart fences, and the 1440×900 and 1920×1080 viewport models, lane score and expectation fixtures with missing values, empty and reviewed expert tables, calibration sets below and above the 30-lane threshold, blind-review stages, and conflicting result sources, an empty or corrupt local lane store, more than 1,500 lane rows, and clear-history fixtures; and a replay library with up to 200 dated and undated rows, linked local-history rows, bundle identities that match or do not match the locally known account, and unknown result/hero values.; when the user resizes and collapses panes, resets a size class, changes hero-card checkboxes, selects text, asks about a quote, seeks when a timestamp exists, saves a note and opens status overflow; the user opens Analytics, selects a replay and hero, reads the transcript, receives streamed Markdown, follows time/evidence/document links, filters rows, collapses a panel and opens detailed Replay tools, compares the raw result with the trial reading, runs calibration and completes a coach review, captures lane rows, restarts, and clears Analytics history; then on the Playback tab both viewports use measured page-width pane geometry without overlap or page-level scrolling; the map sides match the five target models; the top bar keeps labels whole or moves controls into More; pane dimensions clamp and persist by size class with reset; compact non-selected cards contract while the selected hero retains every setting-visible row; cards stay at or above 85 percent before the roster fallback; hidden card fields reflow without gaps from a default-all-on shared setting; status overflow retains every crowd-control entry and reports hidden effects; missing permanent, aura and stack fields display the approved note without inferred Duel or tower buffs; selected text creates a source/time quote chip in the composer without changing tabs and saves one note per selection; every chat turn renders through the safe streaming renderer; document links open in the left panel; only time and evidence links seek; charts render only after validation; unknown values remain em dashes; and no context chips are shown; raw lane results remain unchanged; unknown expectations render "ยังไม่มีค่าคาดหมาย"; personal averages stay separate; all added readings keep the trial label; crowded strips fall back to lane cards; Turbo and unsupported shapes remain unknown; source conflicts show unknown and warn; calibration refuses fewer than 30 lanes and never changes shipped constants; and blind review cannot skip a stage; the local store keeps the newest 1,500 three-lane rows without person or match identifiers; writes are atomic; corrupt data remains unavailable; and clear-history deletes the lane store and calibration report; Coach Review is located in Lab or Developer mode. Personal average is visible only in the UI and absent from every AI request. Per-match chat, notes and reports can be deleted without a replay. Lane bundle dedup uses the separate keyed-token file and clear-history removes it; the legacy lane store is cleared once. [DEC-UX-REVIEW-20261125]. The Analytics match list has newest-first Thai day headings, date chips for all/today/7 days/30 days and a one-day picker, win/loss/all filters, and a filtered match count. Its bounded list scrolls independently with 200 rows, and rows expose time, own hero portrait/name, result, duration, replay state and open/parse/re-parse/remove actions beside one “เพิ่มไฟล์ .dem” button. The Replay/JSON report sub-tab and dropdown are absent. Unlinked identity is derived only from bundle player IDs plus the locally known own account ID; otherwise hero/result show “— ไม่ทราบ”..

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [SDD.md](../design/SDD.md), [DDD.md](../design/DDD.md), [LANE-EXPECTATION.md](../design/LANE-EXPECTATION.md), [ANALYTICS-LAYOUT-IMPLEMENTATION.md](../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Reuse the current replay library and match viewer; keep policy and view-model logic testable without launching the app, and preserve unknown values. Use one hashed constants table and preserve source provenance, unknown reasons and the raw result.

#### UI-022 — Consented replay assistant with user-selected provider

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-ANALYTICS-V2; DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-ADVICE · **Design components:** CMP-ADVICE, CMP-MEMORY, CMP-READMODEL

The optional Analytics assistant shall support Anthropic, OpenAI Platform API key, OpenRouter, Google Gemini, xAI Grok, DeepSeek, Qwen in DashScope compatible mode, Ollama, LiteLLM and user-entered OpenAI-compatible endpoints, using API keys only and no ChatGPT subscription sign-in. A provider remains hidden until an owner-side verified flag is set after a recorded live test; the off-by-default “แสดงผู้ให้บริการที่ยังไม่ทดสอบ” toggle reveals untested providers without verifying them. AI is off by default. A request requires explicit submit, a selected provider and model, consent for that provider and current origin, and its key where required. No question is sent during draft, pregame or live phases. Ollama and loopback LiteLLM are user-run programs that Kohbor never starts; the loopback label says Kohbor cannot know whether the local program forwards data. Fixed providers use compiled HTTPS hosts; Qwen uses a closed host list; custom endpoints allow HTTPS or HTTP only to 127.0.0.1, [::1] or localhost, without credentials, query or fragment, and redirects are never followed. Each key is DPAPI-protected per provider and bound to its origin, never returned to the renderer, logged or stored in the ledger. Every request always sends the assistant rules and tool definitions, the locally computed whole-match digest (all ten heroes, phases, lanes, deaths, fights and objectives), viewer facts, the saved-note index and stored AI report when present, replay clock, selected hero, explicit question and earlier user and assistant turns from the same match chat, including prior-provider replies. The digest cache lasts one hour. Other replay details are available through bounded read-only local tools; an open document is never inlined into the request. Consent names the recipient and host, describes this always-sent content and local read tools, and is shown again once for this consent-text update. The AI report is generated only after an explicit user click, shows a cost note, uses the Settings model (default `claude-opus-5-5`) and may be regenerated on request. The user pays providers directly; This route uses the user’s own provider key and sends no data to Kohbor’s server; it is separate from Kohbor Online. Models use a reviewed list, an explicit user-triggered fetch or validated free text except Anthropic, which keeps its closed list of three. The host streams where supported, validates note tools and offers a user-pressed “บันทึกเป็นโน้ต” action when tool calling is unavailable or fails. With AI off, missing consent or required key, invalid endpoint or an active match phase, no request occurs and local template questions remain available. Consent also names the newly sent lane fields: raw lane result; lane score and its available components; expected score, uncertainty, verdict and source; the separate personal average when available; and the source and state of the match result. The assistant must cite the supplied expectation source, never invent an expectation, and never state a match result when it is unknown. This digest change increments the consent text version so the user reviews consent again. The untested-provider toggle is visible only in Developer mode. In ordinary mode, AI is presented as unavailable in this release and the chat is collapsed. The screen-only "ค่าเฉลี่ยของคุณ" is excluded from AI content and transport. Placement (DEC-ANALYTICS-PARITY-20261211): the assistant is a right-hand pane that collapses to a rail and is available on every tab of the match page, with Ctrl+J unchanged; this changes only its place, not its consent, transport or unknown rules.

**Failure behavior:** Missing provider, model, key, current-origin consent or AI enablement fails closed without transport. An active draft, pregame or live phase blocks sending with a clear message. Invalid or changed endpoints fail closed; changing a user endpoint deletes that provider key and consent. API key, permission, billing or quota, bad request, not-found, rate limit, overload, refusal, truncation, local-program-unavailable and network/TLS errors stay distinct and never include a key. A redirect is an error and is never followed. Unknown usage remains unknown; tool failures fall back to the user-pressed save-as-note action without writing automatically. Invalid tool input writes nothing. Consent revocation invalidates active work. An open document is not inlined, and no forbidden identity, raw match ID or file path is sent. Do not expose the untested-provider toggle outside Developer mode. In ordinary mode do not present AI as open for use; keep its chat collapsed. Never include personal average in a request, digest or provider payload.

**AC-UI-022:** Given fake transport and stream fixtures, provider and endpoint validation cases, AI/key/consent combinations, same-match transcript history, saved-note/report fixtures, a consent-version change, tool fallback and explicit report-generation fixtures; tests make no network calls, lane score, expected-versus-actual readings and source provenance in the selected-match digest; when the user selects a provider and model, reviews and grants consent, enables AI, submits or cancels a question, changes provider after the transfer warning, opens a document, requests an AI report and explicitly saves an answer as a note; then only explicit submit with current-provider/current-origin consent, the required key and AI enabled reaches the provider; the exact always-sent content is disclosed and matches the request; prior same-match turns are resent; details are read with local tools and open-document text is not inlined; no forbidden identity field is sent; no redirect is followed; a consent-text update is shown once again; report generation requires a user click, uses the chat model and discloses cost; invalid tools write nothing; and closed gates make zero transport calls; the exact new lane fields and their source are disclosed before consent, match result unknown stays unknown in assistant rules, and the changed consent text is versioned;  In Developer mode only, the user can reveal untested providers without marking them verified. In ordinary mode, AI is labelled unavailable in this release and the chat remains collapsed. AI request assertions prove the personal average is absent from digest, projection and transport. [DEC-UX-REVIEW-20261125]..

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [SDD.md](../design/SDD.md), [DDD.md](../design/DDD.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [LANE-EXPECTATION.md](../design/LANE-EXPECTATION.md)

**Contracts:** [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd)

**Implementation freedom:** Reuse the current replay library and match viewer; keep policy and view-model logic testable without launching the app, and preserve unknown values. Keep the always-sent lane digest fields and consent disclosure synchronized.

#### UI-023 — Analytics match summary content (match-page tabs)

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-MATCH-SUMMARY; DEC-ANALYTICS-LAYOUT; DEC-LANE-EXPECTATION; DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

Placement (DEC-ANALYTICS-PARITY-20261211): the header, ten hero cards, advantage chart, buildings, each hero card's own lane result, draft and key fights and objectives are shown on the Overview tab (UI-030); the lane cards and readings on the Lanes tab (UI-039); the scoreboards, death loss, damage received and support purchases on the Scoreboard tab (UI-031); the per-hero lines of net worth, level, experience and damage on the Graphs tab (UI-033); the heroes-killed matrix on the Log tab (UI-032); and the “คู่ปรับ” section on the Focus tab. While the destination tab is not open, the block stays where it is today and moves when that tab opens. The content and every unknown rule below are unchanged and apply wherever a block is shown.

The Analytics match summary shall show, for the selected local match and from its local replay digest only: a header with winner, team kill totals, duration, game mode and patch; ten hero cards (five per team) with hero, K/D/A, net worth or, when net worth is absent and labelled as such, gold earned, lane and lane result; a per-minute Radiant-minus-Dire advantage chart with kill markers; buildings destroyed, on the minimap when a replay map calibration and building positions exist and otherwise as a list; lane results against the lane expectation; one scoreboard per team with K, D, A, net worth, LH/DN, GPM/XPM, hero damage and final items with purchase minute; the draft in pick and ban order; and key teamfights and objectives. Selecting a chart minute, kill marker, building, teamfight or objective seeks the replay to that time. The summary blocks make no network request and show no data that is not in the digest; the tabs of UI-029 read the local replay bundle under their own requirements. The summary includes a “คู่ปรับ” section for the selected own hero: five headline stats and one row per enemy hero with kills, deaths to that hero, kill gold and gold lost. Stats 1 and 3 use recorded deaths, killer identity and victim team. Non-enemy hero deaths are grouped as “อื่น ๆ”, ties show all leaders, and a zero event count says “ไม่มี”. Stats 2, 4 and 5 stay — with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่” until complete typed engine values are present; estimates and unknown-as-zero are forbidden. The chart also offers per-hero lines of net worth and level for the ten heroes from the same digest samples (the hero net-worth column and level samples), selectable by hero, with the same unknown rules; and a heroes-killed matrix (killer hero by victim hero, counts) from recorded deaths with killer identity, where non-hero killers are grouped under “อื่น ๆ”. Win probability, MVP, per-player hero damage over time, damage received, support contribution and per-ability or per-source breakdowns are not part of this requirement. Phase 2a adds, from the same digest and under the same unknown rules: a per-hero experience line next to the net-worth and level lines (the hero's experience samples), and a death-loss figure on each scoreboard row (the sum of the gold lost recorded on that hero's deaths, shown as unknown when any of its deaths lacks the value, never as zero). Phase 2b adds, only when the digest carries them (replay-engine schema 3.4): per-hero damage dealt to enemy heroes and damage received per minute as lines beside the other per-hero lines, and total damage received on each scoreboard row; when the digest lacks them the chart and the column show the unknown mark with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่”, never zero. Phase 3a adds a support-contribution row per hero from the hero's recorded purchases only: counts of observer wards, sentry wards, dust and smoke bought; an unknown purchase list is unknown, not zero, and no gold figure is shown for it. Support gold, per-ability or per-source breakdowns, win probability and MVP remain outside this requirement.

**Failure behavior:** Every value absent from the digest renders “—” or “— ไม่ทราบ” with the digest's reason where one exists, never zero or an estimate. Team totals render only when all five heroes have the value. Unknown items differ from an empty item list. A building whose state is unknown is counted as unknown, not standing. Without map calibration or positions the building map is replaced by a list with the stated reason. A missing draft, series or outcome shows an unknown state; the tab never infers a winner. The “คู่ปรับ” section never attributes non-enemy deaths to a hero. Tied leaders all remain visible and zero event counts say “ไม่มี”. Stats 2, 4 and 5 without complete engine values render — with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่”; missing, incomplete or malformed values never become an estimate or zero. The post-game summary shows this section only when the just-finished match has a parsed, hash-linked replay. (“no network request” here means rendering from the local bundle; the entitlement gate of UX-SPEC “Analytics entitlement mapping” is separate.)

**AC-UI-023:** Given digest fixtures with complete data, each field missing in turn (outcome, duration, mode, patch, net worth with and without gold earned, items, draft, advantage series, building positions, lane outcome), a roster with fewer than five heroes per team, and map calibration present and absent; and one real replay of a match the owner played; and own-hero death samples with enemy, allied, tower, creep, neutral, deny, suicide and unknown killers; tied and zero event counts; absent, partial, malformed and complete per-victim kill-gold, per-killer gold-loss and neutral-camp aggregates; plus post-game replay states that are missing, unparsed, hash-unlinked or ready and hash-linked.; when the user opens the Overview, Scoreboard, Graphs, Log and Focus tabs and selects chart minutes, kill markers, buildings, teamfights and objectives; then present values match the digest exactly; every missing value shows the unknown mark with its reason and nothing is inferred; team totals appear only for complete rosters; the building view falls back to a list with its reason; each selection seeks the replay to the stated time; and no network request is made. The “คู่ปรับ” section shows all five headline stats and per-enemy kill/death/gold rows for the own hero; stats 1 and 3 use deaths, killer and victim team, other deaths remain under “อื่น ๆ”, ties retain every leader, and zero events say “ไม่มี”. Stats 2, 4 and 5 show — with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่” until complete engine data is present; unknown values are never estimated or shown as zero. The per-hero net-worth and level lines and the heroes-killed matrix show only values present in the digest, keep the unknown mark with its reason for missing samples, and never estimate a hero's value from its team. The per-hero experience line and the death-loss figure appear only from digest values, keep the unknown mark with its reason for missing samples or any death without a gold-lost value, and are never estimated. Damage lines, damage received and the support-contribution counts come only from digest values or recorded purchases, show the unknown mark with its reason when absent, and are never estimated..

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [ANALYTICS-LAYOUT-IMPLEMENTATION.md](../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the current replay library and match viewer; keep policy and view-model logic testable without launching the app, and preserve unknown values. Use one hashed constants table and preserve source provenance, unknown reasons and the raw result.

#### UI-024 — Analytics replay jungle section

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-JUNGLE-MAP-20261129; DEC-GAME-DATA-20261129; DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

UI-024's planning content moves from Analytics into the ข้อมูลเกม module's Jungle sub-module (UI-025). That content is the map, zones, the camp tooltip, the time control, zone totals and the route builder.

The replay-based parts stay in Analytics, as a jungle section of an open replay:
- the user's observed gold per camp;
- the own hero's camp order.

Their source and schema-3.3 rules are unchanged.

Placement (DEC-ANALYTICS-PARITY-20261211): the jungle section stays in the Playback tab until the Focus tab opens; it then moves, unchanged, to the Focus tab for the own hero (UI-040) and leaves Playback, and it also moves to Maps › Farm when that layer opens.

**Failure behavior:** For schema 3.3 or later and a ready, hash-linked own replay, the jungle section shows observed gold per camp and the own hero camp order. Bundles below schema 3.3 show no observed gold or own route, with a reason. The section makes no network request. (“no network request” here means rendering from the local bundle; the entitlement gate of UX-SPEC “Analytics entitlement mapping” is separate.)

**AC-UI-024:** Given a 3.3 replay with camp-attached and unattached neutral gold, and a 3.2 replay; when the user opens the matching own replay and its jungle section; then the open 3.3 replay shows the user's observed gold per camp and the own hero's camp order; the 3.2 replay shows no observed gold and no own route, with a reason; nothing overflows at 1366×768 and 1920×1080; no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [ANALYTICS-LAYOUT-IMPLEMENTATION.md](../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Their source and schema-3.3 rules are unchanged.

#### UI-025 — ข้อมูลเกม (Game Data) module

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-GAME-DATA-20261129

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The camp tooltip shows each possible creep group as creep portraits with counts, plus its chance (labelled as an assumption) and its gold range at the selected time.

Unit gold, like every other game value, comes from the Kohbor game dataset (below). An installed Dota 2 is never required.

The left rail shall have a ข้อมูลเกม item after Analytics. It opens a planning module that does not depend on the replay library. The module has a sub-navigation with ป่า (Jungle) and เลน (Lane), and it remembers the last one used.

**Game dataset.**
- **Source.** Unit stats, bounty, move speed, ability lists and values, and localized names, descriptions and notes come from the Kohbor game dataset: a versioned dataset for each patch, built by Kohbor's data pipeline from named sources. Its numbers are bundled with the app. Its names, descriptions and portraits for the same build are carried in the installer or delivered under UPDATE-007.
- **Provenance.** Every value names its source, the game patch and build it describes, and when it was taken. Where sources disagree, the value is marked "ต้องตรวจ" and both sources are named.
- **Unknown.** A value no source provides shows "—" with its reason. No default value stands in for a missing one.
- **Installed game, optional.** When a readable Dota 2 install is present, the host may read it as one more source and show values from it with its build. It reads nothing over the network for this.
- **Portraits.** Portraits come only from a source Kohbor may display; without one, a placeholder is shown.
- **Where names and portraits come from.** The module states whether its names, descriptions and portraits are in the app, were downloaded, are being downloaded, wait for the end of a match, or are not available with the reason, and offers a retry after a failed download.
- **Not in the repository.** No portrait, localized text or other Valve art is stored in the repository.

**Rendering game text.**
- Ability text substitutes value tokens; an unresolved token shows "—".
- Game markup is rendered as plain text only.

**Rules file.** Facts that are not in the game files come from a bundled rules file for each patch, and every entry names its source. These facts are:
- camp groups;
- the neutral upgrade rule;
- lane wave timing, composition and gold growth.

**Build mismatch.** When an installed build is detected that the dataset does not describe, every page shows: "ข้อมูลมาจากแพตช์ <patch> (build <b>) อาจไม่ตรงกับเกมที่ติดตั้ง (build <n>)". Values still display.

**No install.** Without an install, the module works the same from the dataset and shows no install warning.

**Creep panel.** The Jungle sub-module has a creep panel listing every unit in the rules file's camp groups. The units are grouped as small, medium, large and ancient, plus a "แคมป์ในแม่น้ำ" group marked "ยังไม่ระบุตำแหน่งแคมป์"; summons appear under their parent. The panel can be searched by Thai or English name.

Each creep shows:
- its portrait and its Thai and English names;
- HP, mana, armour, magic resistance, damage, attack rate and range, move speed, day and night vision, and bounty gold and XP;
- every ability with its name, description, notes and per-level values;
- the camps where it can spawn.

**Stats over time.** Stats follow the module's time control where a sourced growth rule exists. For neutrals, every 450 s, up to 30 upgrades, each upgrade adds +30 HP, +0.5 armour, +3 damage, +5 attack speed and +4 XP. Any other stat shows its base value labelled "ค่าเริ่มต้น".

**From camp to creep.** Pointing at a creep portrait in a camp tooltip shows a compact card. Selecting it opens that creep in the panel.

**Failure behavior:** A value the dataset does not provide shows "—" with its reason; disagreeing sources show "ต้องตรวจ" with both sources. When an installed build is detected that the dataset does not describe, every page shows the stated warning while values still display. A missing install changes nothing.

**AC-UI-025:** Given a dataset fixture with sourced, conflicting and missing values; no install; an installed-game fixture with a build the dataset does not describe; an ability with a missing token, a missing Thai string and markup; portraits present and missing; and 1366×768 and 1920×1080; when the user selects ข้อมูลเกม from the left rail; then the module opens from the rail in every case; values match the dataset fixture and the rules file exactly, each with its source and build; missing values show "—" with a reason and conflicting values show "ต้องตรวจ"; without an install every value from the dataset still displays and no install warning appears; the build-mismatch warning appears as stated; substitution, fallback and markup handling are as stated; the module itself makes no network request, and the only request for its names, descriptions and portraits is the host's request under UPDATE-007; and nothing overflows..

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [ANALYTICS-LAYOUT-IMPLEMENTATION.md](../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md), [ANALYTICS-HOST-API.md](../design/ANALYTICS-HOST-API.md)

**Implementation freedom:** Choose implementation details while preserving the approved behavior and its stated evidence boundary.

#### UI-026 — Lane sub-module

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-GAME-DATA-20261129

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The Lane sub-module shows the lane creep types as creep cards in the UI-025 format: melee, ranged, siege and flagbearer, plus super and mega.

**Waves.** A time control from 0:00 to 60:00 in 30 s steps shows the wave composition at that time and for the next 10 waves. The 7.42 schedule from the rules file is:

| Creep | Schedule |
|---|---|
| Waves | One every 30 s from 0:00 |
| Melee | 3; 4 from 15:00; 5 from 45:00 |
| Ranged | 1; 2 from 35:00 |
| Flagbearer | Every second wave from 2:00, every wave from 30:00; it replaces one melee |
| Siege | One every 5 min from 5:00; one every 2.5 min from 30:00; two from 60:00 |

**Gold.** The sub-module shows, for the selected wave:
- its gold min, max and mean;
- its XP;
- the lane gold per minute.

These figures:
- apply the sourced growth: melee and flagbearer +1 gold per upgrade, ranged +3 gold and +8 XP per upgrade, siege none;
- include the flagbearer kill bonus (10 + 100 % of its bounty);
- are labelled "ถ้าเก็บได้ครบ 100%".

**Conflicts.** Values whose sources disagree carry "ต้องตรวจ" with both sources. These are flagbearer XP and super-creep growth.

**Deny.** A one-line note states that a denied creep gives the enemy no gold, and the flagbearer bonus is lost.

**Failure behavior:** Values whose sources disagree carry "ต้องตรวจ" with both sources. A denied creep gives the enemy no gold, and the flagbearer bonus is lost.

**AC-UI-026:** Given times of 0:00, 2:00, 2:30, 5:00, 7:30, 15:00, 30:00, 32:30, 35:00, 45:00 and 60:00; when the user selects each listed time in the Lane sub-module; then the composition, gold and XP match the rules exactly, and the labels and "ต้องตรวจ" marks are visible.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [ANALYTICS-LAYOUT-IMPLEMENTATION.md](../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md), [ANALYTICS-HOST-API.md](../design/ANALYTICS-HOST-API.md)

**Implementation freedom:** Choose implementation details while preserving the approved behavior and its stated evidence boundary.

#### UI-027 — Last-seen enemy marks on the Live minimap

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-MINIMAP-LAST-SEEN-20261206

**Product needs:** PN-005 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

While admitted fresh GSI reports GAME_IN_PROGRESS and the visible setting 'แสดงตำแหน่งศัตรูล่าสุดบนแผนที่' is on (default on), the Live minimap, in both the centred and the pinned second-monitor layout, shall draw for each roster enemy hero that is not visible in the latest admitted GSI `minimap` block but was visible earlier in the match a mark at its last visible position, with its identity from the GSI `unitname` and its age in whole game seconds. The roster is the five most-seen enemy hero `unitname`s of the match; per-payload `team` values are not trusted. Identity is drawn as the hero portrait from Kohbor's per-build game dataset, or as a Kohbor short-name chip when the dataset lacks the hero; it is never derived from image recognition. When several objects share a name (illusions), the mark uses the most recent position and is drawn with a dashed outline. Marks fade in steps at 15 s and 30 s and disappear at 60 s of age, fixed before testing. A legend under the map states 'ตำแหน่งล่าสุดที่เห็น (ไม่ใช่ตำแหน่งปัจจุบัน)'. Positions are transformed from GSI world units to the captured minimap image with a calibration recorded per map build. Positions and ages are kept in memory for the current match only and are never written to disk, logs, session history, analytics or the network. No arrow, path, prediction, alert or sound is produced. Marks over the in-game minimap are out of scope.

**Failure behavior:** A visible enemy, an enemy read dead by the top bar (VISION-005), a mark older than 60 s, an unknown own team, a phase other than GAME_IN_PROGRESS, a point outside the calibrated map image, or the setting turned off yields no mark; turning the setting off clears all marks within one cycle. A stale or backward game clock hides every mark until a fresh clock arrives; a past position is never shown as current. Unknown top-bar life state keeps the mark.

**AC-UI-027:** Given recorded fifteen-block GSI payloads and synthetic fixtures covering visibility changes, illusions, team-value noise, dead and unknown life states, stale and backward clocks, and the setting toggle; when the tracker and the Live minimap process them; then no mark is drawn for a visible hero; ages count game seconds; marks fade at 15 s and 30 s and vanish at 60 s; dead enemies lose their mark and unknown life keeps it; illusions give a dashed mark; a stale or backward clock hides all marks; the legend is present with text at least 12 px and no scroll or clipping from 1280x720 to 1920x1080 in both layouts; no position reaches disk, logs or network; and on Windows the transform error of the own hero against its captured icon is reported (median and max pixels over at least 20 points) against a gate fixed before measuring.

**Verification:** synthetic, native, live; procedures TP-15, UAT-14; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE, DEC-VALVE-POLICY.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Implementation freedom:** Choose the tracker location, snapshot field shape, calibration format and drawing layer. Do not change the 60 s limit, the fade steps, the memory-only rule, the no-recognition identity rule or the default after seeing results.

#### UI-028 — Analytics sections, scope and source frame

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Analytics destination shall keep the `insights` route and show one section bar in this order: Home, Matches, Profile, Heroes and Visual Lab, with the privacy badge (“Local only” until the online service is released; then “Stored on this PC” or “Synced to your account” by what is true for the account and view), in the one-row shell header of UI-021. In this phase Matches (the match list and the match page of UI-029) and the Overview, Matches, Heroes, Maps, Trends, Records, Activity and Breakdown views of Profile (UI-046 to UI-048, UI-041 to UI-044 and UI-035) are built; every other section and sub-view (Home, Heroes and Visual Lab) is shown disabled with “ยังไม่เปิด / not open yet” and never opens an empty page or offers a control that does nothing. Until Home is built, Analytics opens on Matches. A view that aggregates more than one match shall show a scope chip that names the matches, the patch and the hero filter it includes, counts the matches a filter left out and opens the filter sheet when pressed; a view never mixes patches without saying so. Every visual shall show the source of its data: replay file, observed live or outside dataset; only the replay file is used in this phase. Empty and parse states (no replay yet, parsing, parse failed, field not in this replay version) name their reason and offer one action. Opening the cross-match map never hides or replaces the per-match page, and choosing a match in any view always opens that match. Rendering a view from a local replay bundle or local history makes no network request. *(Deferred: applies when the online service is released.)* Which views are free and which need a subscription is in UX-SPEC “Analytics entitlement mapping”.

**Failure behavior:** A section or sub-view that is not built is disabled, never empty. A filter that leaves no match shows the scope chip with zero matches and the reason. Mixed or unknown patches are refused by naming the patches they found. A visual that cannot name its source is not shown. Unknown values stay unknown and render “—”. A match with local history but no replay shows the views that need only history and marks the rest as needing the replay.

**AC-UI-028:** Given zero, one and many local matches; matches on one patch and on mixed or unknown patches; bundles that are not parsed, parsing, failed and ready; and the cross-match map open with a selection of matches; when the user opens Analytics, switches sections, opens the cross-match map, filters by hero or patch, and chooses a match from the list and from the map; then the five sections appear in the stated order with the privacy badge; sections and sub-views that are not built are disabled with the stated words and open nothing; Analytics opens on Matches; every aggregate view shows a scope chip with the matches, patch, hero filter and the count left out; mixed patches are refused with their names; every visual shows its source; each empty or parse state shows its reason and one action; the cross-match map leaves the per-match page reachable, choosing a match opens that match, and going back returns to the map with its scope unchanged; and no network request is made; and, once the online service is released, a locked view makes no network request and no entitlement refresh happens in a render path.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-029 — Analytics match page: ten tabs and shared controls

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

Opening a match shall show a header band (both teams' hero portraits, score, duration, patch, date and winner, with the player's own hero marked), a tab bar and one time scrubber. The ten tabs are, in this order: Overview, Scoreboard, Builds, Lanes, Log, Graphs, Maps, Focus, Performance and Playback. In this phase all ten tabs are built: Overview (UI-030), Scoreboard (UI-031), Builds (UI-038), Lanes (UI-039), Log (UI-032), Graphs (UI-033), Maps (UI-034), Focus (UI-040), Performance (UI-037) and Playback (UI-021). A tab that cannot open is shown disabled with “ยังไม่เปิด / not open yet” and opens nothing. Playback is the replay workspace governed by UI-021, unchanged in behaviour. The assistant of UI-022 (a right pane) and the notes and reports panel (a left pane) each collapse to a rail and are available on every tab. The page keeps one perspective (Me, My team, Enemy, All) and one selection of heroes (ten chips in two team rows) across tabs. The scrubber is anchored at the bottom of the page with the clock, a play control, a range brush, the phase presets Laning, Mid and Late on the 10:00 and 25:00 boundaries of DEC-ANALYTICS-V2 decision 7, and event ticks. Every table, graph and map on the page shows the state at the scrubbed time or the range up to it; choosing an event moves the scrubber; “Open in Playback” seeks the viewer to five seconds before the event. Hovering a hero in a table highlights that hero on every map and graph of the page. Every table, graph and map offers a table view of the same data. The keys 1 to 9 and 0 select tabs 1 to 10, M opens the map layers and T toggles the table view; a disabled tab ignores its key, and these keys act only when focus is not in a text field, input, select or button. Alt+Left and Alt+Right open the previous and next match of the list and keep the selected tab. `[` and `]` keep changing playback speed, and Space, the arrow keys, F, N, I and Esc keep their present behaviour in Playback. A value that the replay's schema version does not carry shows “—” or “ไม่มีในรีเพลย์รุ่นนี้ / not in this replay version”, never zero, a default or an empty picture without a reason. The page makes no network request.

**Failure behavior:** A disabled tab never opens an empty page. A tab whose data is absent for this replay shows its reason with one action instead of a blank page. A match with local history but no replay shows the tabs that need only history and marks the rest as needing the replay. A digit, M or T typed into a text field is text. When no previous or next match exists the key does nothing. Unknown values stay unknown and never become zero. (“no network request” here means rendering from the local bundle; the entitlement gate of UX-SPEC “Analytics entitlement mapping” is separate.)

**AC-UI-029:** Given a ready replay bundle of schema 3.2 and one of schema 3.3; a match with history but no replay; a list with a first, a middle and a last match; and a text field, the assistant composer and a note editor holding focus; when the user opens a match, changes tab with the mouse and the keys, scrubs, plays, selects a perspective and heroes, hovers rows, chooses an event, opens it in Playback, collapses both side panels and switches to the previous and next match; then the header band and the ten tabs appear in the stated order and all ten open; a tab that cannot open is disabled with the stated words; changing tab keeps the scrubbed time, perspective and hero selection; every table, graph and map follows the scrubber; choosing an event moves the scrubber and Open in Playback seeks five seconds earlier; the side panels collapse on every tab; digit, M and T keys change tab, layers and table view only when focus is outside a text field, and a disabled tab does nothing; Alt+Left and Alt+Right switch match and keep the tab, and in the packaged build they are not taken as browser back and forward; `[` and `]` still change playback speed; absent fields show the stated words and never zero; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-030 — Analytics match page: Overview tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Overview tab shall show, from the local replay digest only and under the unknown rules of UI-023: the header, ten hero cards, advantage chart with kill markers, buildings destroyed, each hero card's own lane result (the lane cards, readings and own-average display of UI-021 are on the Lanes tab, UI-039), the draft in pick and ban order and the key teamfights and objectives described in UI-023; the net-worth lead and the experience lead of one team over the other per minute with event marks; a compact scoreboard; and the player's own movement map. A lead is shown for a minute only when all ten heroes have the value. The draft is shown only when the replay carries it; otherwise the tab says it is not in this replay and gives the recorded reason. The own-hero map is shown only when the replay has position samples for the own hero and a map calibration; otherwise it is replaced by its reason. Selecting a chart minute or an event moves the scrubber.

**Failure behavior:** Every value absent from the digest renders “—” or “— ไม่ทราบ” with the digest's reason, never zero or an estimate. A missing draft, outcome or own hero shows an unknown state; the tab never infers a winner or the own hero. Without a map calibration or positions the own map is replaced by its reason.

**AC-UI-030:** Given digest fixtures with complete data and with each of draft, outcome, experience, net worth, own hero, positions and map calibration missing in turn; and replays of schema 3.2 and 3.3; when the user opens the Overview tab and selects chart minutes and events; then present values match the digest exactly; a lead is drawn only for minutes where all ten heroes have the value; a missing draft shows its recorded reason; the own map appears only with positions and calibration and otherwise shows its reason; each selection moves the scrubber; and nothing is inferred.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-031 — Analytics match page: Scoreboard tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Scoreboard tab shall show one table per team for the scrubbed time with, for each of its five heroes, the sub-views Standard (level, K/D/A, net worth, last hits and denies, GPM and the items held), Damage (hero damage dealt, damage received and death loss) and Support (the support purchases of UI-023). The final items with the minute bought, death loss, damage received and support purchases follow the rules and unknown marks of UI-023. A value the replay holds as samples shows the sample at the scrubbed time; a value the replay holds only as a final figure is labelled as final while the scrubber is before the end, and is never extrapolated or computed from another value. Team totals show only when all five heroes have the value. Columns that need replay fields the bundle schema does not carry (building damage, healing, buffs and kill contribution) are not shown in this phase. Selecting a row selects that hero for the page.

**Failure behavior:** A value absent from the replay renders “—” with its reason, never zero. A team total with any missing hero value is unknown. Unknown items differ from an empty item list. A damage-received column without replay-engine schema 3.4 shows the unknown mark with “ต้องแยกรีเพลย์ด้วยเอนจินรุ่นใหม่”.

**AC-UI-031:** Given replay bundles of schema 3.2, 3.3 and 3.4 with samples at several times; a bundle missing last-hit, item or damage fields in turn; and rosters with fewer than five heroes per team; when the user opens the Scoreboard tab, scrubs through the match and opens each sub-view; then level, net worth, last hits and denies at the scrubbed time equal the bundle samples at that index; final-only figures are labelled final and never extrapolated; missing values show the unknown mark with its reason; team totals appear only for complete rosters; damage received and support purchases follow UI-023; and unbuilt columns are absent rather than empty.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-032 — Analytics match page: Log tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Log tab shall have two sub-views. Events is a chronological log of hero kills, building, Roshan and Tormentor events and rune pickups, filterable by event kind and by the selected heroes; choosing a row moves the scrubber. Kills is a killer-by-victim table of hero kills with the count printed in each cell and one hue for the cell shading, built from the recorded deaths with killer identity under the rules of UI-023 (non-hero killers under “อื่น ๆ”, unknown killer identity unknown), with the kill gold and gold lost of UI-023 where complete engine values are present. Items, buybacks, pauses and chat are not shown in this phase; chat is outside this requirement, and nothing here reads, stores or shows other players' chat or names.

**Failure behavior:** An event or kill without the needed field shows the unknown mark with its reason. A killer that is not a hero is grouped, never attributed to a hero. A zero count in the kills table is printed as 0 only when the replay records deaths and otherwise shows “—”. Rows never invent a time.

**AC-UI-032:** Given bundles with deaths carrying hero, creep, tower, neutral, deny and unknown killers; bundles with and without building, Roshan, Tormentor and rune tracks; and a replay without kill-gold values; when the user opens Log › Events, filters by kind and hero, chooses a row, and opens Log › Kills; then the events listed match the recorded deaths, building and rune tracks; filters narrow the list; choosing a row moves the scrubber; the kills table totals per killer and per victim equal the count of recorded deaths; non-hero killers sit under “อื่น ๆ”; and no chat or other players' names appear.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-033 — Analytics match page: Graphs tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Graphs tab shall show one graph at a time, chosen from net worth, experience, level, K/D/A, last hits and hero damage dealt, and damage received only when the digest carries it (replay-engine schema 3.4, under UI-023). All graphs share the match time axis and the scrubber. Comparing heroes uses one small panel per hero or team, never two vertical axes in one panel. A minute without a sample is a gap, never zero. Every graph has a legend and a table view, and choosing a point moves the scrubber. Healing, losses and APM are not shown in this phase. Win probability and a performance score are not shown until the owner decides an outside dataset or a model, and are never shown uncalibrated.

**Failure behavior:** A missing sample, hero or series shows the unknown mark with its reason; a graph whose series is absent for this replay says so instead of drawing an empty chart; nothing is estimated from the team.

**AC-UI-033:** Given digest and bundle fixtures with complete series, a gap minute, a missing hero series and, separately, damage received present and absent; when the user opens the Graphs tab, switches between graphs, compares heroes and chooses points; then one graph shows at a time on the shared axis; gaps stay gaps; hero comparison uses separate panels with no second vertical axis; every graph has a legend and a table view with the same values; choosing a point moves the scrubber; and healing, losses, APM, win probability and performance score are absent.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-034 — Analytics match page: Maps tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Maps tab shall show the layers Movement, Deaths and kills, Vision and Objectives for the selected heroes and the time range of the scrubber, as two maps (one per team) or one, on the replay map with the replay's calibration. Movement draws the position samples of the selected heroes as a heatmap or path; Deaths and kills draws a pin per recorded death with its killer where known; Vision draws ward tracks with team and lifetime and shows no ward type until the type is verified in the bundle; Objectives shows building, Roshan and Tormentor state at the scrubbed time. Each layer has a legend and a table view. Side is shown by colour and by shape (ally ring, enemy diamond), never by colour alone, and hero identity does not use a different colour per hero. The Runes, Farm and Fights layers are not part of this phase. A layer is drawn only when the replay carries its fields and a map calibration; otherwise it shows its reason.

**Failure behavior:** Without a map calibration or position samples a layer is replaced by its reason, never an empty map. A ward without a verified type is drawn as a ward without a type. A time range with no samples says so. Unknown stays unknown.

**AC-UI-034:** Given bundles with and without position samples, ward tracks, building tracks and map calibration; a time range with no samples; and heroes selected on one team and on both; when the user opens the Maps tab, switches layers, selects heroes, brushes a time range and changes between two maps and one; then each layer shows only data present in the replay for the selected heroes and range; side is distinguishable without colour; wards show no type; a layer without its fields or calibration shows its reason; every layer has a legend and a table view; and Runes, Farm and Fights are absent.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-035 — Analytics Profile: cross-match Maps

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Profile section shall have a Maps view that shows the cross-match heatmap and death pins of the owner's own hero across the selected local replays of one patch, using the true positions in the replay file and never what Kohbor observed in game. It follows UI-028 for the scope chip, the source badge and the refusal of mixed or unknown patches; the side flip is off by default and labelled approximate when on. Choosing a match from the map opens that match page; going back returns to the map with its scope unchanged. The map is opened from Profile and never hides, replaces or disables the per-match page.

**Failure behavior:** Replays of mixed or unknown patches are refused by naming the patches. A selection with no ready replay shows an empty state with its reason. A replay without positions is left out and counted by the scope chip. Unknown calibration shows the reason instead of drawing.

**AC-UI-035:** Given ready replays of one patch, of mixed patches and of an unknown patch; replays without position samples; and a selection of matches; when the user opens Profile › Maps, selects matches, turns the side flip on, chooses a match from the map and returns; then one patch merges and shows its scope chip and source label; mixed or unknown patches are refused with their names; the flip is off by default and labelled approximate when on; leftover replays are counted; choosing a match opens that match page and back restores the map with the same scope; and the per-match page is never hidden by opening the map.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-036 — Analytics visual modules

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

Every visual in Analytics shall be one module that declares its id, its Thai and English titles, its scope (match, multi-match or both), the replay fields it needs, its source, its minimum sample, a pure build function from data and filters to a model, a draw function that reads no data, and a legend and a table function. A module whose needed field is absent from the replay's version says “ไม่มีในรีเพลย์รุ่นนี้ / not in this replay version” and draws nothing; below its minimum sample it says so instead of drawing. A module's minimum sample is set in its own definition before it ships and is not set by this requirement. Every module receives the same filters: scope of matches, patch, perspective, hero set and time range, and side normalisation off by default. In this phase the modules are the movement heatmap, the death and kill map, the time-brushed heatmap, the vision map, the objective strip and the advantage river; adding a visual does not need a new page design.

**Failure behavior:** A module with a missing field or too small a sample shows its reason and draws nothing. A module without a legend or a table function is not registered. Unknown stays unknown and is never drawn as zero.

**AC-UI-036:** Given module definitions for the six modules of this phase; hand-made inputs that are empty, hold one sample, lack a needed field or hold a time range with no samples; and a module definition missing its legend or table function; when the build functions run on those inputs and the modules are registered; then each build function returns the expected model or a stated reason for every input; a module with an absent field or a too small sample draws nothing and says why; a module missing its legend or table function is refused; and the draw function reads no data.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the current replay library, match viewer and digest; keep view-model and visual-build logic as pure functions testable without launching the app, preserve unknown values and their reasons, and add no store of positions or other data.

#### UI-037 — Analytics match page: Performance tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-15, CR-ANALYTICS-PERFORMANCE-TAB approved by the owner: “ทั้งหมด”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Performance tab shall compare this match with the owner's own earlier matches of the same hero, computed on this PC from local replay digests, using the values the Overview and Scoreboard already show for the own hero at the end of the match (net worth, last hits, K/D/A and hero damage dealt), and showing for each the value of this match, the mean and the median of the earlier matches, and the number of earlier matches used. Only matches that are older than this match, of the same hero and of the same patch scope as UI-028 are counted; the minimum is 3 earlier matches (N_perf_min = 3, owner decision). Below 3 the tab shows that there are not enough earlier matches, how many were found and why any were left out, and draws no comparison. A value missing in the digest of this match or of an earlier match is left out of that mean and median and counted as unknown, never as zero. The tab uses no data about other players, no outside dataset and no network request, and shows no score, rank, grade or win probability.

**Failure behavior:** With fewer than 3 earlier same-hero matches, with an unknown own hero or with an unknown patch, the tab says so with the recorded reason and the count, and shows no mean, median or chart. A mixed or unknown patch scope is refused with the patch names as in UI-028. An earlier match without a ready digest is counted as left out with its reason.

**AC-UI-037:** Given a ready match with the own hero identified, with 0, 2, 3 and 5 earlier ready matches of the same hero; earlier matches of other heroes and of a newer date; earlier matches of a mixed patch; a match whose own hero is unknown; and digests missing one of the compared values in turn; when the user opens the Performance tab with the digit key 9 or the mouse; then with 0 or 2 earlier matches the tab shows the not-enough-matches state with the count and draws no comparison; with 3 or more it shows this match, the mean, the median and the count for each value, equal to the digest values; other heroes and newer matches are not counted; a missing value is left out and counted as unknown, never zero; mixed or unknown patches are refused with their names; an unknown own hero shows its reason; no data of other players appears; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the local match history and replay digests; keep the comparison a pure function testable without launching the app; follow the visual module contract of UI-036; store nothing new.

#### UI-038 — Analytics match page: Builds tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-16, CR-ANALYTICS-FOCUS-BUILDS-LANES approved by the owner: “ตามแนะนำ (J-1)”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Builds tab shall show, from the local replay bundle and digest only, three views for the selected heroes (all ten when none is selected). Summary shows what each hero holds at the scrubbed time: main inventory, backpack, the town-portal slot and the neutral item with its tier and enchantment where the replay carries them; each item shows the time of the latest purchase row of that item up to the scrubbed time, or “—” when no purchase row exists. Timeline shows every recorded purchase and every neutral item found, per hero, in time bands across the match, with purchases before 0:00 in their own band; the table view lists every row. Abilities shows the level of each ability the replay records at the scrubbed time; the replay does not record the order of ability level-ups, so no order is shown and the tab says so, and talents are not shown. A hero whose inventory the replay does not carry shows “—” with the reason. Each view has a legend and a table view, shows side by shape as well as by colour, and makes no network request.

**Failure behavior:** A view whose fields are absent shows its reason instead of an empty table. An unknown value is “—”, never zero. No ability order, talent or purchase time is inferred or estimated.

**AC-UI-038:** Given a ready replay bundle of schema 3.2 and one of schema 3.3; a hero whose inventory is missing; purchase rows before 0:00 and a neutral item with tier and enchantment; a hero with no purchase row for a held item; ability samples present and absent; and zero, one and three heroes selected in the chips; when the user opens the Builds tab with the digit key 3 or the mouse, switches between Summary, Timeline and Abilities, scrubs and opens the table view; then Summary shows each hero's items at the scrubbed time with the latest purchase time or “—”; Timeline lists every recorded purchase and neutral item in its time band, with pre-horn purchases in their own band; Abilities shows the recorded levels and states that the level-up order is not recorded; a hero without an inventory shows “—” with the reason; the selection follows the hero chips; each view has a legend and a table view with the same rows; no value is zero unless the replay says zero; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the local bundle and the replay digest the host already serves; keep the models pure functions testable without launching the app; follow the visual module contract of UI-036 where a view draws a map; store nothing new.

#### UI-039 — Analytics match page: Lanes tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-16, CR-ANALYTICS-FOCUS-BUILDS-LANES approved by the owner: “ตามแนะนำ (J-1)”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Lanes tab shall show the first ten minutes of the match from the local replay bundle and digest only, in two views. Summary shows the lane cards, readings and “ค่าเฉลี่ยของคุณ” display of UI-021, unchanged and still marked experimental under the UI-021 rule; then, for each of the top, middle and bottom lanes and each side, a row per hero with net worth at 5:00 and at 10:00, last hits and denies at 5:00 and at 10:00, and kills and deaths up to 10:00, with assists shown as “—” because the replay does not record them; the lane totals; the tier-1 tower of each side as its health at 10:00 or the time it was destroyed; and the net-worth lead of the lane at 10:00. A hero whose lane is unknown is listed with the reason and is not placed in a lane. Positions shows, for one chosen lane, two maps (one per side) of where that lane's heroes stood during the first ten minutes, counting only the seconds the hero was alive; this view does not follow the range brush. Each block has a legend and a table view, shows side by shape as well as by colour, and makes no network request.

**Failure behavior:** Without a digest the tab says the lane of each hero is unknown and draws nothing. A side with no hero assigned to the lane shows that reason. A missing sample is “—”, never zero. A lane outcome that the UI-021 rule cannot decide stays unknown.

**AC-UI-039:** Given a ready replay bundle of schema 3.2 and one of schema 3.3; a digest with all three lanes assigned and one with a hero whose lane is unknown; a match shorter than 10:00; a tower still standing and one destroyed before 10:00; samples missing at 5:00 or 10:00 in turn; and no digest; when the user opens the Lanes tab with the digit key 4 or the mouse, switches between Summary and Positions, chooses each lane and moves the range brush; then Summary shows the UI-021 lane cards unchanged and, per lane and side, net worth, last hits, denies and kills and deaths at 5:00 and 10:00 with assists as “—”, the lane totals, the tier-1 tower state and the net-worth lead at 10:00; a hero with an unknown lane is listed with its reason and not placed; Positions draws two maps per chosen lane for the first ten minutes using only seconds the hero was alive and does not follow the range brush; without a digest the tab says lanes are unknown and draws nothing; each block has a legend and a table view with the same rows; no value is zero unless the replay says zero; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the local bundle and the replay digest the host already serves; keep the models pure functions testable without launching the app; the Positions view uses the time-brushed heatmap module of UI-036; store nothing new.

#### UI-040 — Analytics match page: Focus tab

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-16, CR-ANALYTICS-FOCUS-BUILDS-LANES approved by the owner: “ตามแนะนำ (J-1)”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Focus tab shall show one hero of the match, from the local replay bundle and digest only. The hero is the single hero selected in the hero chips; with none or several selected it is the player's own hero; when the own hero is unknown and no single hero is selected, the tab asks the user to pick one and shows nothing else. For that hero the tab shows: (a) Build: the items held at the scrubbed time, the purchase timeline and the ability levels, under the rules of UI-038; (b) Recap by phase: for Start (before 0:00), Laning, Mid and Late on the phase boundaries of UI-029, the items bought in the phase and, at the end of the phase, level, net worth, last hits, denies, kills and deaths, each read from the same per-minute digest series the Graphs tab uses; a phase the match did not reach is not shown; (c) Deaths: the hero's recorded deaths, each with its time, the killer where the replay names one, the damage and heal rows the replay records for that death (time, source, inflictor, type, amount) and the gold lost where the replay carries it; choosing a death moves the scrubber and offers “Open in Playback”; (d) Map: the hero's movement and death pins for the time range of the scrubber, using the movement and death-and-kill visual modules of UI-036 with their own minimum samples. The “คู่ปรับ” section and the hero comparison of UI-023 move to this tab unchanged, and for the own hero the jungle section of UI-024 moves here unchanged under its own source and schema-3.3 rules. Every block has a legend and a table view. The tab uses no data about other players beyond what this replay records, no outside dataset and no network request, and shows no score, grade, rank or win probability.

**Failure behavior:** A block whose fields this replay version does not carry shows “ไม่มีในรีเพลย์รุ่นนี้ / not in this replay version” with its reason, and the other blocks still render. A missing value is “—”, never zero. A death without a named killer shows the killer as unknown. No phase value is interpolated between samples. A digest written before the per-minute series extension shows “—” with the reason for last hits, denies, kills and deaths. A match with history but no replay marks the tab as needing the replay.

**AC-UI-040:** Given a ready replay of schema 3.2 and one of schema 3.3; a match shorter than 25:00; a hero with no deaths and one with several; bundles missing in turn the inventory, the purchase rows, the ability samples, the position samples, the map calibration and gold lost; a digest written before the per-minute series extension; a match whose own hero is unknown; and zero, one and three heroes selected in the chips; when the user opens the Focus tab with the digit key 8 or the mouse, changes the selected hero, scrubs, brushes a range and chooses a death; then the tab shows the single selected hero, else the own hero, else asks for a pick; the build, recap, deaths and map blocks show values equal to the bundle and digest values; a phase the match did not reach is absent; each missing field shows its stated reason while the other blocks render; choosing a death moves the scrubber and Open in Playback seeks five seconds earlier; the map follows the range brush; the “คู่ปรับ” section, the hero comparison and the own-hero jungle section appear here and not in Playback; every block offers its table view; no other match is read; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the local bundle and the replay digest the host already serves, and the models of the Builds, Graphs and visual modules; keep the recap and the death list pure functions testable without launching the app; store nothing new.

#### UI-041 — Analytics Profile: Matches view

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-18, CR-ANALYTICS-PROFILE-VIEWS-1 approved by the owner: “อนุมัติตามแนะนำ”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Matches view of the Profile section shall list the owner's matches with the same rows, filters and open, parse and remove actions as the Matches section (UI-021, UI-028), reusing the same library component, scoped to the owner's matches and shown under the scope chip of UI-028. Choosing a row opens that match page. Each view shows the scope chip of UI-028 (matches, patch, hero filter, matches left out) and refuses mixed or unknown patches by naming them; it uses only the local replay library rows and the ready replay digests the host already serves, so it makes no network request and shows no data about other players, no outside dataset, no score, grade, rank or win probability; a missing value is “—”, never zero; every number is shown with the number of matches behind it and no minimum number of matches is set; every block has a legend and a table view; choosing a match opens that match page, and going back returns to the view with its scope unchanged.

**Failure behavior:** A row with an unknown own hero, result or duration shows “—” with the reason. The view lists no match twice. With no match the view shows its empty state with one action. A match without a ready digest is counted as left out with its reason.

**AC-UI-041:** Given zero, one and many library rows; rows of two patches; a row with an unknown own hero, one with an unknown result, one with an unknown duration and one with no ready digest; when the user opens Profile › Matches, changes the hero or patch filter, chooses a row and goes back; then the list shows the same rows and actions as the Matches section under the scope chip; mixed or unknown patches are refused with their names; unknown values are “—” with their reason; no match is listed twice; choosing a row opens that match and going back keeps the scope; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the replay library, the replay digest the host already serves and the metric code of the Performance tab (UI-037); keep each view a pure model function testable without launching the app with hand-built libraries and digests; store nothing new.

#### UI-042 — Analytics Profile: Heroes view

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-18, CR-ANALYTICS-PROFILE-VIEWS-1 approved by the owner: “อนุมัติตามแนะนำ”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Heroes view of the Profile section shall show one row per hero the owner played, from the ready replay digests of the chosen scope: the number of matches, the number of wins and losses where the result is known and the number of matches whose result is unknown, the mean of kills, deaths and assists, and the mean net worth and last hits at the end of the match, each with the number of matches behind it. Win rate is shown only as wins out of known results, never as a rate over matches whose result is unknown. Choosing a hero row lists that hero's matches in the scope. The metrics are net worth, last hits, kills, deaths and assists only. The result of a match comes from the same resolver as the Matches list (UI-021). Each view shows the scope chip of UI-028 (matches, patch, hero filter, matches left out) and refuses mixed or unknown patches by naming them; it uses only the local replay library rows and the ready replay digests the host already serves, so it makes no network request and shows no data about other players, no outside dataset, no score, grade, rank or win probability; a missing value is “—”, never zero; every number is shown with the number of matches behind it and no minimum number of matches is set; every block has a legend and a table view; choosing a match opens that match page, and going back returns to the view with its scope unchanged.

**Failure behavior:** A value missing in a digest is left out of that mean and counted as unknown, never as zero. A hero with one match shows “1 match” and no spread. A match whose own hero is unknown is counted as left out with that reason. A match without a ready digest is counted as left out with its reason.

**AC-UI-042:** Given zero, one and many ready matches; matches of two patches; a hero with one match and one with several; matches with an unknown own hero, a missing digest, an unknown result, and a digest missing one metric; when the user opens Profile › Heroes, changes the hero or patch filter, and chooses a hero row and a match; then each hero row shows its match count, known wins and losses, unknown-result count and means equal to the digest values exactly; a missing value is “—” and counted as unknown, never zero; unknown-result matches are never inside a win rate; mixed or unknown patches are refused with their names; choosing a hero lists its matches and choosing a match opens it with the scope kept on return; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the replay library, the replay digest the host already serves and the metric code of the Performance tab (UI-037); keep each view a pure model function testable without launching the app with hand-built libraries and digests; store nothing new.

#### UI-043 — Analytics Profile: Records view

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-18, CR-ANALYTICS-PROFILE-VIEWS-1 approved by the owner: “อนุมัติตามแนะนำ”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Records view of the Profile section shall show, for each of net worth, last hits, kills, deaths, assists and hero damage dealt at the end of the match, the best and the worst value across the owner's ready matches in the chosen scope, each with the hero, the date, the number of matches compared and a link that opens that match. Tied values show the newest match and say how many tie. Each view shows the scope chip of UI-028 (matches, patch, hero filter, matches left out) and refuses mixed or unknown patches by naming them; it uses only the local replay library rows and the ready replay digests the host already serves, so it makes no network request and shows no data about other players, no outside dataset, no score, grade, rank or win probability; a missing value is “—”, never zero; every number is shown with the number of matches behind it and no minimum number of matches is set; every block has a legend and a table view; choosing a match opens that match page, and going back returns to the view with its scope unchanged.

**Failure behavior:** With no ready digest the view says so and shows no record. A metric missing from a digest is left out of that metric and counted as unknown, never as zero. A match counts only when the owner's own hero is known. A match without a ready digest is counted as left out with its reason.

**AC-UI-043:** Given zero, one and many ready matches; ties in a metric; matches of two patches; a digest missing one metric; a match with an unknown own hero and one with no ready digest; when the user opens Profile › Records, changes the hero or patch filter, chooses a record link and goes back; then each metric shows its best and worst value equal to the digest values with hero, date and the number of matches compared; ties show the newest match and the tie count; a missing value is “—” and counted as unknown, never zero; mixed or unknown patches are refused with their names; choosing a link opens that match and going back keeps the scope; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the replay library, the replay digest the host already serves and the metric code of the Performance tab (UI-037); keep each view a pure model function testable without launching the app with hand-built libraries and digests; store nothing new.

#### UI-044 — Analytics Profile: Activity view

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-18, CR-ANALYTICS-PROFILE-VIEWS-1 approved by the owner: “อนุมัติตามแนะนำ”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Activity view of the Profile section shall show a calendar heat grid of the owner's matches per day, using the match date of each library row in the PC's local time zone (the view says so), with the count behind each cell, the total of matches, the total of days played and the number of matches left out because their date is unknown. Choosing a day lists that day's matches. The grid is readable by position and number as well as by colour. Each view shows the scope chip of UI-028 (matches, patch, hero filter, matches left out) and refuses mixed or unknown patches by naming them; it uses only the local replay library rows and the ready replay digests the host already serves, so it makes no network request and shows no data about other players, no outside dataset, no score, grade, rank or win probability; a missing value is “—”, never zero; every number is shown with the number of matches behind it and no minimum number of matches is set; every block has a legend and a table view; choosing a match opens that match page, and going back returns to the view with its scope unchanged.

**Failure behavior:** A match without a date is counted as left out and never placed on a day. With no match the view shows its empty state with one action. A match without a ready digest is counted as left out with its reason.

**AC-UI-044:** Given zero, one and many library rows; several matches on one day; matches before and after local midnight; a row with no date; rows of two patches; when the user opens Profile › Activity, changes the patch filter, chooses a day and a match and goes back; then each cell shows its count; the totals of matches and days and the left-out count are correct; a match without a date is never placed on a day; the time zone is stated; choosing a day lists its matches and choosing a match opens it with the scope kept on return; mixed or unknown patches are refused with their names; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the replay library, the replay digest the host already serves and the metric code of the Performance tab (UI-037); keep each view a pure model function testable without launching the app with hand-built libraries and digests; store nothing new.

#### UI-046 — Analytics Profile: Overview view

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-20, CR-ANALYTICS-PROFILE-VIEWS-2 approved by the owner: “ตามเสนอทั้งหมด”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Overview view of the Profile section shall show, for the matches in the chosen scope: the total number of matches; the number of wins, losses and matches with an unknown result; the win rate as wins out of known results; the owner's favourite heroes; and the recent form. The favourite heroes are the three heroes with the most matches in the scope, a tie going to the hero of the newest match, each with its number of matches and its known wins and losses. The recent form is the ten newest matches in the scope by match date, newest first, each shown as win, loss or unknown result, with the count of wins out of known results among them. Choosing a favourite hero sets the hero filter of the scope; choosing a match in the recent form opens it. The view carries a link to Profile › Maps in place of a map of its own. The view counts matches, so it may span patches; the scope chip names the patches inside. Each view shows the scope chip of UI-028 (matches, patch, hero filter, matches left out); it uses only the local replay library rows and the ready replay digests the host already serves, so it makes no network request and shows no data about other players, no outside dataset, no score, grade, rank or win probability; a missing value is “—”, never zero; every number is shown with the number of matches behind it and no minimum number of matches is set; a win rate is wins out of known results only, with the matches whose result is unknown counted beside it; every block has a legend and a table view; choosing a match opens that match page, and going back returns to the view with its scope unchanged.

**Failure behavior:** Fewer than three heroes shows those that exist; fewer than ten matches shows them all with their count. A match without a date is left out of the recent form and counted; a match with an unknown own hero is left out of the favourite heroes and counted but stays in the totals. With no match the view shows its empty state with one action.

**AC-UI-046:** Given zero, one and many ready library rows; rows of two patches; a row with an unknown own hero, an unknown result and no date; a tie between heroes for the third place; fewer than three heroes; fewer than ten matches; when the user opens Profile › Overview, changes the patch and hero filters, chooses a favourite hero and a recent match, and goes back; then the totals, wins, losses and unknown results are correct and the win rate counts known results only; the favourite heroes are the three with most matches with ties to the newest match; the recent form lists the ten newest dated matches newest first with the count behind it; a match without a date or hero is left out of that block and counted; choosing a hero sets the hero filter and choosing a match opens it with the scope kept on return; the patches inside the scope are named; no map is drawn and a link opens Profile › Maps; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the replay library rows, the replay digest the host already serves and the metric code of the Performance tab (UI-037); keep each view a pure model function testable without launching the app with hand-built libraries and digests; store nothing new.

#### UI-047 — Analytics Profile: Trends view

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-20, CR-ANALYTICS-PROFILE-VIEWS-2 approved by the owner: “ตามเสนอทั้งหมด”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Trends view of the Profile section shall show one metric at a time as a line over the owner's matches of one patch, in order of match date, for each of net worth, last hits, kills, deaths, assists and hero damage dealt at the end of the match. Every match is drawn as a point with its value. A moving average of the last five matches is drawn from the fifth match on. The view shows the number of matches drawn, the number left out and the date range, and offers the same values as a table. Choosing a point opens that match. The view averages digest values, so it needs one patch and refuses mixed or unknown patches by naming them. Each view shows the scope chip of UI-028 (matches, patch, hero filter, matches left out); it uses only the local replay library rows and the ready replay digests the host already serves, so it makes no network request and shows no data about other players, no outside dataset, no score, grade, rank or win probability; a missing value is “—”, never zero; every number is shown with the number of matches behind it and no minimum number of matches is set; a win rate is wins out of known results only, with the matches whose result is unknown counted beside it; every block has a legend and a table view; choosing a match opens that match page, and going back returns to the view with its scope unchanged.

**Failure behavior:** A match whose digest lacks the chosen metric is left out of that line and counted as unknown, never drawn as zero; a match without a date is left out and counted. Fewer than five matches draws the points with no average and says why; one match draws one point. Matches on the same date keep the order of their library rows and the view says the order within a day is not known. With no match the view shows its empty state with one action.

**AC-UI-047:** Given zero, one, four, five and many ready matches of one patch; matches of two patches; a digest missing one metric; a match without a date; two matches on the same date; when the user opens Profile › Trends, picks each of the six metrics, changes the hero filter, chooses a point and goes back; then every point equals the digest value exactly; the moving average appears from the fifth match on and equals the mean of the five values behind it; fewer than five matches shows the points and the reason for the missing average; a missing metric or date is left out and counted, never drawn as zero; the number drawn, the number left out and the date range are shown with a table of the same values; mixed or unknown patches are refused with their names; choosing a point opens that match with the scope kept on return; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the replay library rows, the replay digest the host already serves and the metric code of the Performance tab (UI-037); keep each view a pure model function testable without launching the app with hand-built libraries and digests; store nothing new.

#### UI-048 — Analytics Profile: Breakdown view

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-ANALYTICS-PARITY-20261211 (amended 2026-12-20, CR-ANALYTICS-PROFILE-VIEWS-2 approved by the owner: “ตามเสนอทั้งหมด”)

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-MEMORY

The Breakdown view of the Profile section shall show the owner's results split by side (Radiant or Dire), by game mode, by match duration (under 30 minutes, 30 minutes to under 45, 45 minutes or more) and by weekday in the PC's local time, each row with its number of matches, wins, losses, matches with an unknown result, and the win rate as wins out of known results. Role and lane are listed as not available, with the reason that the replay file does not carry them, and are not computed. The game mode is shown as the mode recorded in the replay; Kohbor adds no name table of its own for modes it does not already name. The view counts matches, so it may span patches; the scope chip names the patches inside. Each view shows the scope chip of UI-028 (matches, patch, hero filter, matches left out); it uses only the local replay library rows and the ready replay digests the host already serves, so it makes no network request and shows no data about other players, no outside dataset, no score, grade, rank or win probability; a missing value is “—”, never zero; every number is shown with the number of matches behind it and no minimum number of matches is set; a win rate is wins out of known results only, with the matches whose result is unknown counted beside it; every block has a legend and a table view; choosing a match opens that match page, and going back returns to the view with its scope unchanged.

**Failure behavior:** A match whose side, mode, duration or date is not known is counted in an “unknown” row of that split and never placed in another row; a split with one match shows “1 match”; no row is hidden for having few matches. If the mode or the side cannot be read from the digest, that split shows “not available” with its reason and the other splits stand. With no match the view shows its empty state with one action.

**AC-UI-048:** Given zero, one and many ready matches; rows of two patches; a match with an unknown side, an unknown mode, an unknown duration, no date and an unknown result; matches on both sides of 30 and 45 minutes and of local midnight; when the user opens Profile › Breakdown, changes the patch and hero filters, chooses a match and goes back; then each split's rows plus its unknown row sum to the number of matches in scope; wins, losses and unknown results are correct and a win rate counts known results only; the duration rows use the three edges; the weekday follows the PC's local time zone and the view says so; role and lane are shown as not available with the reason and nothing is computed for them; no row is hidden for having few matches; choosing a match opens it with the scope kept on return; and no network request is made.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json)

**Implementation freedom:** Reuse the replay library rows, the replay digest the host already serves and the metric code of the Performance tab (UI-037); keep each view a pure model function testable without launching the app with hand-built libraries and digests; store nothing new.

#### UI-045 — Passive voice indicator on the edge orb

**Scope:** extension · **Priority:** extension · **Target milestone:** M5 · **Basis:** owner_decision / DEC-VOICE-INGAME-INTERACTION-20261216; DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218; DEC-VOICE-ORB-O6-O11-20261218; DEC-VOICE-ORB-APPLY-20261219; DEC-VOICE-ORB-O16-O18-20261220; DEC-VOICE-ORB-O5-O8-20261220; DEC-EDGE-ORB

**Product needs:** PN-013, PN-006 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-ALERT, CMP-VOICE

While a voice turn is active, the optional edge orb window shall show a passive voice indicator, a ring around the orb disc, without the pointer dwell that reveals the orb. The indicator uses shape and motion, never colour alone: a solid ring while the push-to-talk key is held and the microphone is open; a rotating arc after release while the turn is decoding or answering; a still arc while the answer is spoken; one flash in the warning style when the turn fails; and a thin dim arc while the local voice models are cold or loading. The thin dim arc is shown only in a turn the player started with the push-to-talk key; it is never shown outside a turn. With reduced motion the arc is static. The ring has the same width in every state: it does not follow the microphone level or any other audio measurement. The indicator takes no click and no keyboard focus, adds no hit region, and leaves the outermost 8 px click-through in every state. It shall never show transcript, answer text or any other content. It shall not appear outside a match, without Dota foreground, in exclusive fullscreen, or when the orb is disabled in Settings; it shall never cover PROTECTED_REGIONS. A qualified critical alert locks the indicator in the same admission without delaying the critical cue. The indicator stays hidden until the alert presentation ends and returns only with the next voice turn. The indicator adds nothing to logs, status or events beyond the closed voice state names (VOICE-005). The indicator does not replace the microphone state shown in the control window and the open sound.

**Failure behavior:** Unknown or unavailable voice state shows no ring; it is never shown as ready or listening. If the orb window cannot guarantee click-through or safe placement, the indicator is hidden. If the host cannot tell that Dota is in the foreground, the indicator is hidden. The indicator never opens, closes or reports the microphone by itself (VOICE-001 is unchanged).

**AC-UI-045:** Given a supported Windows borderless live or bot match with Dota foreground, the orb enabled, local voice opted in, and a fake voice host that can produce each closed voice state; when the tester holds, releases, fails and cancels turns, resizes and moves the game window, switches to exclusive fullscreen and away from Dota, disables the orb in Settings, turns reduced motion on, and admits a qualified critical alert during a turn; then the ring shows listening, working, speaking, failed and cold states with the shape and motion defined above; no ring pixel intersects PROTECTED_REGIONS; the ring takes no click or focus and the outer 8 px pass clicks through; nothing is shown outside a match, without Dota foreground, in exclusive fullscreen or with the orb disabled; the critical cue meets its acoustic deadline while the indicator locks in the same admission; the ring stays hidden until the alert presentation ends and returns only with the next turn; the thin dim arc appears only in a turn the player started and never when no turn is active; reduced motion shows a static arc; the ring width is the same in every state and does not change with speech level; logs and status carry closed state names only and no speech, text or audio content; unknown voice state shows no ring.

**Verification:** synthetic, native, acoustic; procedures TP-05, TP-06, UAT-05, UAT-06; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-NATIVE-EVIDENCE.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [NFR.md](../quality/NFR.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [runtime-status.schema.json](../../contracts/runtime-status.schema.json), [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose window internals and drawing within the specified input and critical alert boundaries; do not alter the stated behavior, permissions or evidence thresholds.

#### UI-014 — Display-only item popularity

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-ITEM-SUGGEST

**Product needs:** PN-017 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The deck Live page shows the own hero's four phases (start, early, mid, late), at most 6 items each, ordered by count, with the count and the footer from STATS-004. In the in-game column (the UI-010 rectangle) the pick card may show only the start-items phase during STRATEGY_TIME, read-only, click-through, with no input. The list is the plain meta list from the provider: it does not adapt to inventory or gold. Nothing is shown over gameplay in the overlay in v1. The feature has its own on/off switch, default on once the public statistics consent is on, and the switch never enables requests. Item names are shown in English as in the game client; labels and the footer are Thai.

**Failure behavior:** Hide on no admitted own hero, a repick or swap (drop the old lists immediately), an unsupported placement, or any non-live state. Show stale lists only with the stale label. No auto-buy, quick-buy, shop interaction, key or mouse output, or game or config file write.

**AC-UI-014:** Given each STATS-004 state, own items present and absent, a repick, and 1920x1080 with and without strategy time; when the deck and the in-game column render; then the deck shows only admitted lists with their footer; the column shows only the start phase in STRATEGY_TIME; the list content does not change with inventory or gold; no element is focusable in game; no win-chance or "recommended build" wording appears; and no input reaches the game.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [2026-11-22-cr-item-suggestions.md](../governance/records/2026-11-22-cr-item-suggestions.md), [UX-SPEC.md](../design/UX-SPEC.md), [DRAFT-COLUMN.md](../design/DRAFT-COLUMN.md)

**Implementation freedom:** Choose the layout inside the deck and the column rectangle, and the component structure. Keep the phase set, the six-item cap, the read-only click-through column and the no-adaptation rule.

#### PCARD-001 — Live player identity layer on the hero card

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-DESIGN-SYSTEM-20261203

**Product needs:** PN-018 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Each of the ten Live hero cards of UI-002, and each card of the UI-016 pinned layout, shall carry a player identity layer on the shared full replay-structure card of UX-SPEC 4.0. The layer adds no card shape, no data field and no row: it presents values that already have a home, it keeps the card structure, the density modes of DEC-OWN-HERO-CARD-DENSITY and the 12 px text floor, and it never changes the Live box geometry (UI-002). The layer may show only these items, each only when an admitted source supplies it: (a) slot, the stable slot ID; (b) team side, Radiant or Dire; (c) the existing 'You' chip and highlight, unchanged and only when the own team and slot are known (UI-002); (d) player colour, Draft Bar item 5d; (e) lane role, Draft Bar item 5e, for the own team only and only from the fixed vocabulary safe lane, mid lane, off lane, support, hard support; (f) player name, Draft Bar item 5c. Names, colours and lane roles follow DRAFT-BAR-SPEC section 4 and DEC-DRAFT-BAR: held in memory for the current match only, shown in the control-window deck only (never in the overlay, an event, announcer text, a clip, a log, a crash report, a share or export file, a peer projection, runtime status or any file), cleared at match end, on session change and on app exit, and name display obeys the visible setting 'แสดงชื่อผู้เล่น' (turning it off clears the names immediately). Until item 5c ships under its third-party-data contract the name is unknown with reason not_built. The own player's name is not read from GSI (player.name is never read, docs/data/gsi-read-paths.json); reading it needs a separate owner decision and the data-file change of docs/data/README.md. The stat grid keeps its existing fields and sources (level, alive or respawn, K/D/A, LH/DN, gold, HP and mana bars, abilities, items, backpack, TP, neutral, GPM/XPM, derived values) and UI-002 and UI-017 decide which of them are admitted for which player: this requirement does not admit any new source and does not make an ally's or an enemy's value known.

**Failure behavior:** A value with no admitted source is an em dash or a dashed slot, never zero and never a guess. Slot and side stay unknown until the roster identifies them; the own slot is derived only from the GSI own team and own hero matched to a uniquely identified slot hero, never from screen position or card order. A lane role is never shown for an enemy slot, never inferred from the hero or its items, and an unsure reading is unknown. A colour that cannot be read is unknown. A name is never inferred from the hero, the colour, the slot or a previous match; low OCR confidence is unknown; with the name setting off, or after match end, session change or app exit, no name remains in memory. After match end the cards keep the 'ค่าสุดท้าย / Final' mark of UI-002 but show names as unknown. A stale source shows the stale state of its home requirement, not a fresh value. If the Live box cannot show the layer without breaking the 12 px floor or the card structure, drop the layer items before changing any existing card field.

**AC-PCARD-001:** Given the Live page and the UI-016 pinned layout in each of: roster unknown, draft roster identified with colours, own-team lane roles and (fixture only) names, live with the own slot known, live with the own slot unknown, own hero dead and respawning, a stale GSI snapshot, an unknown field, name setting on then off, match end, and a new session; at 1920×1080, 1600×900, 1366×768 and the 1280×720 minimum; when the roster, the phase, the name setting, the own slot or the freshness of a source changes, or the match ends; then all ten cards keep the UX-SPEC 4.0 structure with no added card, row or field and no text below 12 px; each card shows slot and side only when known; the own card alone carries the 'You' chip and only when its team and slot are known; colour appears only when read; a lane role appears only on own-team cards from the fixed vocabulary and never on an enemy card; a name appears only in the control-window deck, only with the setting on, and is unknown with reason not_built while 5c is not built; no name, colour or lane role is found in the overlay, an event, a log, a crash report, a settings, cache or session file, an export or a peer projection (fixture search); turning the setting off, ending the match, changing the session or exiting leaves no name in memory; every value without an admitted source is an em dash or dashed slot and never zero; no ally or enemy stat becomes known through this layer; dead, respawning, unknown and stale states show the same admitted values as UI-002 and UI-017 and nothing invented.

**Verification:** synthetic, native, live; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DRAFT-BAR-SPEC.md](../design/DRAFT-BAR-SPEC.md), [PLAYER-CARD-PROPOSAL.md](../governance/proposals/PLAYER-CARD-PROPOSAL.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the visual treatment of the layer (F-08 hero card C skin), the component structure and the state names inside the card geometry of UX-SPEC 4.0. Keep the closed item list, the memory-only and control-window-only handling of names, colours and lane roles, the own-team-only lane role and the unknown rules.

#### PCARD-002 — Source class and unknown rule on player-card rows

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-DESIGN-SYSTEM-20261203

**Product needs:** PN-018 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Every row of the Live player card (identity layer, top, bars, abilities, items, stats, derived stats) shall expose, for each value it shows, the source class of that value in the row's tooltip and accessible name. The closed source classes are: gsi (admitted own-player GSI field), draft_memory (same-session Draft Bar memory: hero, colour, lane role, name), derived (computed from the stats pack and GSI inputs, with the UI-002 caveat 'ไม่รวมผลชั่วคราว / without temporary effects'), replay_digest (a ready hash-linked replay bundle, UI-002 Stage 2), peer (a consented peer source under PEER-003 or PEER-010) and unknown. A row mixing classes lists each class against its value. The labels are presentation of existing provenance: they add no visible card field, row or geometry change and are not required to be a visible glyph; the label wording is a UX decision. In a demo or mock harness build every fixture-fed value carries the class demo_fixture and the card is visibly marked as demo; demo_fixture never appears in a production build and a fixture value is never labelled gsi, peer or replay_digest. The runtime source classes are distinct from the verification evidence classes of AGENTS.md (source check, synthetic, native, live): a test class is never shown as a runtime source and a synthetic fixture result is never recorded as live or native evidence for this requirement. A value of class unknown is an em dash or dashed slot, never zero, never a default and never a value carried over from another player, hero or match.

**Failure behavior:** A value whose source class cannot be determined is unknown, not gsi. A value is never promoted to a stronger class than its home requirement admits (an ally or enemy value is never gsi). A source that turns stale, is revoked, or whose peer consent ends changes the class to unknown at once and clears the value. A missing label never hides or alters the value. If the label does not fit the card, it stays in the tooltip and accessible name and the card geometry does not change.

**AC-PCARD-002:** Given a fixture for each source class (gsi own player, draft_memory hero colour lane role and name, derived own value, replay_digest Stage 2 value, peer ally value, unknown field, stale source, revoked peer consent) on the ten Live cards, and the same fixtures in the mock harness and in a production build; when the cards render, a source goes stale, or peer consent is revoked; then each shown value has exactly one source class from the closed set in its row tooltip and accessible name; own-player GSI values are gsi, ally and enemy values are never gsi, derived values carry the 'ไม่รวมผลชั่วคราว / without temporary effects' caveat, unknown values are em dashes or dashed slots and never zero, and a stale or revoked source becomes unknown with its value cleared; demo_fixture appears only in the harness build, which is visibly marked demo, and never in a production build; no card geometry or text size changes; no test evidence class is rendered as a runtime source class.

**Verification:** synthetic, native; procedures TP-05, UAT-05; status NOT_RUN.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DRAFT-BAR-SPEC.md](../design/DRAFT-BAR-SPEC.md), [DDD.md](../design/DDD.md), [PLAYER-CARD-PROPOSAL.md](../governance/proposals/PLAYER-CARD-PROPOSAL.md)

**Implementation freedom:** Choose the label wording, the tooltip layout and where the class is stored in the read model. Keep the closed class set, the no-promotion rule, the unknown-is-not-zero rule and the demo-only fixture class.

#### PCARD-003 — Player profile card (blocked until owner decision)

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M6 · **Basis:** owner_decision / DEC-DESIGN-SYSTEM-20261203

**Product needs:** PN-019 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The owner has said a player card is a must have (DEC-DESIGN-SYSTEM-20261203 item 7) and on 2026-12-03 described it as a player profile card: it starts with the user's own profile; per player it is a set of one Overview card and role cards for the five lanes or positions (the owner also said "4 cards"; the count is unconfirmed); every other player in the match, teammates and enemies, gets the same card, filled only with what that player's public profile exposes, and everything else stays unknown. Its content is NOT specified: the public data source and licence, the consent, the fields of the Overview card and of each role card, how a player's public profile is found and detected as public, where a non-own player's identifier would come from, whether names may leave memory, whether any rating is shown or computed, portrait and image rights, and the privacy treatment of other players are open under the decision named in open_decisions. Until that decision is closed and this row is replaced by testable requirements, the product shall contain no player profile card for any player: no request kind, lookup by name or identifier, fetch, cache, stored or bundled player data, portrait or image, computed rating or score, and no screen, setting or label that presents a player profile card. This row does not change MEM-006 (own local and opt-in OpenDota own-match history), STATS-001..004, or PCARD-001 and PCARD-002.

**Failure behavior:** Do not look up another player by nickname, hero, slot or any identifier, and do not send a name or identifier to a provider, while the decision is open. Do not fill the card from fixture data, from a convenient public API, from a screenshot or from general knowledge. Do not treat a private, missing or unreachable profile as zero or as a refusal to play: it is unknown. Do not compute a rating the app cannot measure. Do not ship or fetch a portrait without a rights decision. Do not treat this row as implemented when only a placeholder screen exists. Unknown is unknown.

**AC-PCARD-003:** Given a build and the source tree while the decision named in open_decisions is open; when the build is reviewed for the player profile card of the own player or any other player; then no network request kind, lookup, cache, stored or bundled player profile data, portrait or image, rating or score computation, screen, setting or label for a player profile card exists, and no player name or identifier from the match leaves the machine for it; this row's status stays NOT_RUN and blocked and is never marked PASS; when the owner closes the decision this row is replaced by testable requirements with their own acceptance.

**Verification:** synthetic; procedures TP-05, UAT-05; status NOT_RUN.

**Open dependencies:** DEC-PRO-PLAYER-CARD.

**Elaboration:** [PLAYER-CARD-PROPOSAL.md](../governance/proposals/PLAYER-CARD-PROPOSAL.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** None until the blocking decision is closed.

### STATS

#### STATS-001 — Separate consent for public hero statistics

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-PICK-STATS

**Product needs:** PN-014 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

The native host shall admit public hero statistics requests only under their own explicit Settings consent, default off. No sign-in, other consent or action shall grant it. Revocation shall stop new sends, cancel pending work, discard late responses and delete the statistics cache. Local core shall remain usable without the extension.

**Failure behavior:** Keep sends and cache access disabled after revocation, including on retry or restart. A late response shall not restore display or cache. Report a cache deletion error accurately and keep the revoked cache inaccessible.

**AC-STATS-001:** Given a fresh profile, separate account and consent states, and a controllable provider with a seeded stats cache after opt-in; when the player signs in, opens a draft and changes unrelated consents before explicitly opting in, then revokes while a request is pending; then only the dedicated switch enables the route. Revocation stops all new sends, discards the late response, clears displayed statistics and deletes the local stats cache while local core remains available.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Contracts:** [user-settings.schema.json](../../contracts/user-settings.schema.json), [settings-patch.schema.json](../../contracts/settings-patch.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces within the stated behavior, permissions and evidence thresholds.

#### STATS-002 — Closed outgoing public statistics projection

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-PICK-STATS

**Product needs:** PN-014 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL, CMP-INGEST

For the v1 suggestions list the native host shall send no user- or match-specific data. It shall fetch only fixed public aggregate table requests, at most four per rolling 24 h, and filter locally using the deck-selected position and bracket. The existing pick-card own-hero-ID flow remains separately permitted under consent; it may carry only the own hero ID and, within the approved ceiling, an optional manually selected bracket, and the current implementation sends the own hero ID only. Sending the bracket on that route requires an owner-approved change request and a consent specification that names the field. The OpenDota hero benchmarks route is separate (STATS-005). Player names, account and match identifiers, hero IDs, voice, memory and all other match context shall not be sent for the v1 list. Counter suggestions make no request: they use only the reviewed table shipped with the app, and identified enemy or ally heroes are never sent. A table request counts toward the four once the host attempts to connect or send, whether it then succeeds or fails (connect failure, timeout, HTTP error, invalid body); a request that fails during local setup before any connect or send, or is cancelled before send, does not count (owner decision 2026-11-22). The cap stays four per rolling 24 h.

**Failure behavior:** Reject requests with extra or invalid fields before transport. Do not serialize a wider game, account or draft object or substitute a missing own hero ID.

**AC-STATS-002:** Given public hero statistics consent is on and test data contains the own hero, an optional manual bracket and forbidden fields; when the host constructs and sends a valid request, then receives negative cases with an extra field including each forbidden data class; then v1 list requests are fixed public table requests, no more than four per rolling 24 h counting every request that attempted to connect or send and none that failed or was cancelled before any network I/O, with no user- or match-specific fields; position and bracket filtering occurs locally, and counter suggestions cause no request and send no identified hero. The separate pick-card flow carries only the admitted own hero ID and, within the approved ceiling, an optional manual bracket; the current implementation sends the own hero ID only and no bracket (STATS-004), and forbidden context is rejected before send.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DRAFT-BAR-SPEC.md](../design/DRAFT-BAR-SPEC.md)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces within the stated behavior, permissions and evidence thresholds.

#### STATS-003 — Honest public statistics values and states

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-PICK-STATS

**Product needs:** PN-014 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Each displayed hero statistics value shall show its provider, provider-stated data window, fetch time and sample size. Label a missing data window as unspecified. Distinguish loading, live, stale, offline, rate-limited, provider error, unknown hero, not enough matches and consent off. Fix metric-specific minimum samples before evaluating data. Never show a match win-chance percentage. The v1 suggestions list shows historical bracket win rates and games; fewer than 1,000 games is a low-data state. Five position groups are estimates labelled “ค่าประมาณ” (estimate); listed heroes may already be picked or banned and this limitation is disclosed. No win-chance percentage is shown. Provider facts and unknowns are stated in the design: OpenDota heroStats and laneRoles have no stated data window, Immortal values were zero at review, lane data does not separate all five positions, and quota, licence and data window remain unverified.

**Failure behavior:** Withhold unsupported or undersampled values. Use eligible cached values only with explicit age and stale labelling when applicable. Never silently fall back, invent a number, reuse another hero's results or interpret missing data as zero.

**AC-STATS-003:** Given minimum samples have been fixed and fixtures cover valid and missing metadata, stale data, every unavailable state and sample sizes around the minima; when the host evaluates provider responses, cache expiry, a new hero and consent transitions; then each shown value carries source, window or unspecified label, fetch time and its sample size, every state is distinct, and insufficient or expired data produces no unsupported value. No invented value, silent fallback or win-chance percentage appears; the suggestions list shows source and sample, low-data below 1,000 games, labels estimated five-position groups, discloses possible banned/picked heroes, shows no win-chance percentage, and never fills unknown provider metadata.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces within the stated behavior, permissions and evidence thresholds.

#### STATS-004 — Own-hero item popularity request and honest values

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-ITEM-SUGGEST

**Product needs:** PN-017 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Under the existing public hero statistics consent (STATS-001, default off) the native host may send one fixed request kind OwnHeroItemPopularity(hero_id) to https://api.opendota.com/api/heroes/{hero_id}/itemPopularity, carrying only the admitted own hero ID. No bracket, inventory, gold, match, account, name or other context is sent; inventory and gold are used locally only. Fetch at most once per hero per 24 h, triggered only when the admitted own hero becomes known in a draft screen (the same trigger as durations), sharing the own-hero budget (30 per hour, 200 per 24 h) and the one-in-flight rule. Results go into the hero statistics cache and follow its revocation and expiry (24 h fresh, 7 d stale). Each displayed list carries provider "OpenDota", population "เกมโปร (professional)", window "ไม่ระบุช่วง" unless the provider states one, fetch time, and the purchase count per item. Items are named only through a provenance-recorded item table (DATA-006); an item ID missing from the table is shown as unknown with its ID. An item is shown only with a count of at least 10 and a phase only with a phase total of at least 50, otherwise the phase shows "ข้อมูลน้อย". The list is per hero and phase, not per position (the provider has no position parameter) and says so.

**Failure behavior:** Consent off, no admitted own hero, provider error, 429, invalid or oversized response, unknown hero, or an empty phase each give their own state with no list. Never fill a phase from another hero, an older patch, a default build or general knowledge. Never retry automatically after a failure (the same latches as the draft column). Revocation follows STATS-001: discard a late response and delete the cached lists. Never show a win rate, win chance or "best build" claim.

**AC-STATS-004:** Given consent off, then on, an admitted own hero, a mocked provider with valid, extra-field, oversized, unknown-ID, empty-phase and below-minimum fixtures, and a pending request at revocation; when the host builds, sends and parses the request; then only hero_id leaves the machine; the request is not sent with consent off or before an admitted own hero; every displayed item shows provider, population, window label, fetch time and count; below-minimum and unknown values are withheld or labelled; no win rate, win chance or "best build" claim appears; revocation discards the late response and deletes the cached lists.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [2026-11-22-cr-item-suggestions.md](../governance/records/2026-11-22-cr-item-suggestions.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Contracts:** [user-settings.schema.json](../../contracts/user-settings.schema.json), [settings-patch.schema.json](../../contracts/settings-patch.schema.json)

**Implementation freedom:** Choose the item table source within DEC-ITEM-SUGGEST (a fixed OpenDota constants request is the owner-approved recommendation; a bundled snapshot needs a separate rights decision), the cache layout and the state names. Keep the single fixed request kind, the own-hero-ID-only payload and the withheld-value rules.

#### STATS-005 — OpenDota hero benchmarks request and separate bracket opt-in

**Scope:** extension · **Priority:** extension · **Target milestone:** M5 · **Basis:** owner_decision / DEC-POSITIONING-20261125; DEC-BENCHMARKS-BRACKET-20261221

**Product needs:** PN-008 · **Primary design:** CMP-READMODEL · **Design components:** CMP-READMODEL

Under the separate Analytics switch `benchmarks_on` (default off) the native host may send, for the selected replay hero, GET https://api.opendota.com/api/benchmarks?hero_id=<numeric id> and, only to map a canonical hero key to its ID when the local hero-statistics cache lacks it, one parameterless GET /api/heroes. The renderer never supplies a request value. A second, separate switch `benchmarks_bracket_on` (default off, effective only while `benchmarks_on` is on) lets the host add one parameter, `&bracket=<n>` with n from 1 to 8, to the benchmarks request, and only when the player has chosen that bracket in the existing hero-statistics settings; the host reads the stored choice, and the bracket is a rank filter the player chose, never read from the game or an account. With the second switch off, or with all ranks chosen, no rank value is sent. No account ID, match ID, player name, measured rank or other match data is sent. Both requests share the request ledger of at most four per rolling 24 h. The cache is keyed by hero ID and bracket, with the all-ranks key unchanged. Turning `benchmarks_bracket_on` off cancels in-flight work, rejects late results and deletes the bracket-specific cached values; turning `benchmarks_on` off deletes the whole benchmarks cache. The view names the bracket, or all ranks, that the data is for and its fetch date. Missing or null curve points, malformed fields and an unknown hero stay unknown and never become zero. The hero-statistics pick-card route is unchanged (STATS-004: own hero ID only, no bracket). A route that sends a bracket other than this one needs an owner-approved change request and a consent specification that names the field.

**Failure behavior:** Either switch off, unknown consent or a corrupt preference means no benchmarks request, and a bracket is never sent without both switches on and a stored bracket choice. A request with an extra field, a bracket outside 1 to 8 or a renderer-supplied value is rejected before transport. Offline, rate-limited, budget-exhausted, provider error and invalid-body results each show their own state with no curve, never a zero or a value from another bracket. A deletion error is returned to the UI and the cache stays inaccessible. Existing users who enabled `benchmarks_on` before the second switch existed keep sending the hero ID only until they switch it on themselves.

**AC-STATS-005:** Given a release build with synthetic OpenDota transports returning valid, partial (null points), malformed and unknown-hero bodies; `benchmarks_on` off, then on; `benchmarks_bracket_on` off, then on; a stored bracket of none and of 3; and a seeded benchmarks cache holding all-ranks and bracket-specific entries; when the host builds and sends the benchmarks request in each switch and bracket combination, the second switch is turned off, then `benchmarks_on` is turned off while a request is pending; then with `benchmarks_on` off no request is sent; with it on and the second switch off, or on with all ranks chosen, the path is /api/benchmarks?hero_id=<id> with no bracket; with both on and bracket 3 the path is /api/benchmarks?hero_id=<id>&bracket=3; a bracket outside 1 to 8, an extra field or a renderer-supplied value is rejected before send; the all-ranks cache key is unchanged and a bracket entry is keyed by hero and bracket; turning the second switch off cancels in-flight work, discards a late result and deletes only the bracket-specific cache values; turning `benchmarks_on` off deletes the whole cache; the view names the bracket or all ranks; null and malformed points stay unknown and never become zero; the pick-card route still sends the own hero ID only; the budget remains four per rolling 24 h shared with /api/heroes; native evidence is one owner check of the consent flow in a release build.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [HERO-BENCHMARKS.md](../design/HERO-BENCHMARKS.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Reuse the existing OpenDota WinHTTP transport, request ledger and benchmarks cache; choose the cache layout and state names. Keep the closed request projection (hero_id, and bracket only under both switches), the host-side reading of the stored bracket and the unknown-stays-unknown rule.

### VOICE

#### VOICE-001 — Explicit microphone consent

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-006 · **Primary design:** CMP-VOICE · **Design components:** CMP-VOICE

The microphone shall be off by default and opened only for a user-held PTT turn after local opt-in.

**Failure behavior:** Other consent and account sign-in never enable mic.

**AC-VOICE-001:** Given mic consent is false; when PTT or account/cloud/peer action occurs; then no microphone stream opens.

**Verification:** synthetic, native, live; procedures TP-06, UAT-06; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [NFR.md](../quality/NFR.md), [SDD.md](../design/SDD.md)

**Contracts:** [error-catalog.json](../../contracts/error-catalog.json)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VOICE-002 — Remappable conflict-safe PTT

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-006 · **Primary design:** CMP-VOICE · **Design components:** CMP-VOICE

Default PTT Ctrl+Alt+V shall be remappable with registration conflict detection and transactional replacement.

**Failure behavior:** Do not silently remap or steal reserved keys; Alt+M remains mute.

**AC-VOICE-002:** Given a new binding cannot be registered; when the user changes the shortcut; then the prior working binding/settings remain and error is visible.

**Verification:** synthetic, native, live; procedures TP-06, UAT-06; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [NFR.md](../quality/NFR.md), [SDD.md](../design/SDD.md)

**Contracts:** [error-catalog.json](../../contracts/error-catalog.json)

**Diagram views:** [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VOICE-003 — One bounded voice turn

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-006 · **Primary design:** CMP-VOICE · **Design components:** CMP-VOICE

Voice shall have one fenced active turn, minimum hold 250ms and maximum 15s.

**Failure behavior:** Late callbacks cannot resume the superseded request.

**AC-VOICE-003:** Given a turn is decoding and a new valid press arrives; when the new turn starts; then the prior turn is cancelled; unmatched release and repeat held press do not create work.

**Verification:** synthetic, native, live; procedures TP-06, UAT-06; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [NFR.md](../quality/NFR.md), [SDD.md](../design/SDD.md)

**Contracts:** [error-catalog.json](../../contracts/error-catalog.json)

**Diagram views:** [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VOICE-004 — Bounded transient audio

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-006 · **Primary design:** CMP-VOICE · **Design components:** CMP-VOICE

Mic capture shall bound PCM to 480000 bytes of mono 16kHz i16 data with 2s open timeout.

**Failure behavior:** No persistence or indefinite decoder retention; STT ownership/lifetime must be closed before integration.

**AC-VOICE-004:** Given device opening fails or a turn is cancelled; when capture exits; then stream/resources are released and transient data is zeroed/dropped within the frozen handoff contract.

**Verification:** synthetic, native, live; procedures TP-06, UAT-06; status NOT_RUN.

**Open dependencies:** DEC-VOICE-BUFFER.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [NFR.md](../quality/NFR.md), [SDD.md](../design/SDD.md)

**Contracts:** [error-catalog.json](../../contracts/error-catalog.json)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VOICE-005 — Local or user-chosen cloud conversation

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-BASELINE (inherited text, superseded by this amendment); DEC-VOICE-CLOUD (owner words 2026-12-04: run locally or choose a cloud service; details open)

**Product needs:** PN-006 · **Primary design:** CMP-VOICE · **Design components:** CMP-VOICE

STT, transcript, free-form question, interpretation and answer shall run either locally on the player's computer or, when the user chooses it, through a cloud service. The user selects the path; the product never changes path on its own, and one turn runs on exactly one selected path. The microphone rule of VOICE-001 is unchanged: the microphone is off by default and opens only for a user-held PTT turn; choosing the cloud path neither enables nor opens it. On the cloud path audio, transcript or question may leave the machine only for the turn in progress, only to the selected provider's fixed origin, and only the fields that a cloud voice contract lists; that contract, the providers, the consent form, the retention and the default path are open under DEC-VOICE-CLOUD. Until that decision is closed and the contract is written no cloud voice request kind exists and the only path that runs is local: nothing is sent, and a cloud selection reports unavailable. On either path raw speech and text never enter logs, journal events, analytics, crash reports or files; user-facing events carry state and timing only. The cloud voice path does not use or widen the closed cloud projection of ADVICE-003.

**Failure behavior:** Never switch from the selected path to the other path silently: when the selected path is unavailable the product reports unavailable with the VOICE-007 state that applies and preserves critical local alerts, and sends nothing on the other path; choosing the other path is a user action for a later turn. A selection of the cloud path is never made by sign-in, provider selection, key entry, Ask, cloud advice consent or any other action alone, and never opens the microphone. Never log or persist raw speech or text on either path. Before the cloud voice contract and the decision named in open_decisions exist, no audio, transcript, question, memory or game context leaves the machine for voice.

**AC-VOICE-005:** Given a local or (once its contract exists) cloud STT or answer provider that is available, then unavailable, a user who selects the local path, then the cloud path, between turns, a fixture provider that records every outbound request, and no cloud voice contract recorded; when the player finishes a held PTT turn, or the selected path becomes unavailable during the turn; then the turn runs only on the selected path; if that path is unavailable the product reports unavailable and preserves critical local alerts, and the other path receives no request; the microphone opens only for the held PTT turn and is not opened by choosing a path; on the local path nothing leaves the machine; while no cloud voice contract is recorded a cloud selection sends nothing and reports unavailable; no raw speech or text appears in any log, journal event, analytics event, crash report or file on either path; user-facing events carry state and timing only.

**Verification:** synthetic, native, live; procedures TP-06, UAT-06; status NOT_RUN.

**Open dependencies:** DEC-MODELS, DEC-VOICE-BUFFER, DEC-VOICE-CLOUD.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [NFR.md](../quality/NFR.md), [SDD.md](../design/SDD.md)

**Contracts:** [error-catalog.json](../../contracts/error-catalog.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VOICE-006 — Priority preemption

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-BASELINE; DEC-VOICE-INGAME-INTERACTION-20261216; DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218; DEC-VOICE-ORB-O6-O11-20261218; DEC-VOICE-ORB-APPLY-20261219; DEC-VOICE-ORB-O5-O8-20261220; DEC-VOICE-006-TURN-CANCEL-20261220; DEC-VOICE-006-C6-DETAILS-20261221; DEC-VOICE-006-C6-SPOKEN-20261222

**Product needs:** PN-006 · **Primary design:** CMP-VOICE · **Design components:** CMP-VOICE, CMP-MEDIA, CMP-ALERT

Voice answers shall use Normal priority, preemptible by announcer and critical audio; critical preemption shall not wait on Voice locks. A qualified critical alert shall cancel an active Voice turn at once, in every phase (preparing, listening, transcribing, answering and speaking), not only while a voice clip is playing: the turn ends with the closed reason critical preemption, the microphone is closed, transient buffers are released, a provider call still running is abandoned and its result is dropped, and no answer, speech or visual tail of that turn is produced later. The cancel is made on the critical path by lock-free atomic stores only. A turn that starts after the alert is not cancelled by it. A voice turn sound (an interface sound, class C6 of EVENT-AUDIO-SPEC section 4) is a short sound that carries no event and no game content: a tone, or a short fixed spoken word of the announcer voice. The open cue is a non-spoken sound of at most 0.25 s, so that it cannot be recorded into the player's question; the other cues are at most 1 s. It has the lowest priority, is never queued, is dropped with an outcome reason when any other audio class is active, and never delays, preempts or fades another class. Its outcome reason is only a closed reason name in a log line; a C6 request has no audio outcome record. A C6 sound has no visual state, is not cut by a package-revision change and follows the C5 session rule.

**Failure behavior:** No stale answer or visual tail may resume later. Ordinary announcer preemption also fences the superseded voice answer. An interface sound that cannot be admitted is dropped and is never played late.

**AC-VOICE-006:** Given a Voice turn is listening/decoding/answering/speaking; when a qualified critical alert is admitted; then the turn is cancelled and the urgent cue meets its acoustic deadline; and an interface sound that is playing or requested at that moment is cut or dropped at once, so that it never delays the urgent cue, never plays after it and records its outcome reason.

**Verification:** synthetic, native, live; procedures TP-06, UAT-06; status NOT_RUN.

**Open dependencies:** DEC-EVENT-AUDIO.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [NFR.md](../quality/NFR.md), [SDD.md](../design/SDD.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [error-catalog.json](../../contracts/error-catalog.json), [audio-outcome.schema.json](../../contracts/audio-outcome.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### VOICE-007 — Honest preparation and failure

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-006 · **Primary design:** CMP-VOICE · **Design components:** CMP-VOICE

Voice shall distinguish preparing, missing model, device/permission error and timeout.

**Failure behavior:** Do not hide failed/rejected turns from completion/latency statistics.

**AC-VOICE-007:** Given a selected local model is cold or absent; when a turn requests inference; then the UI shows preparing or unavailable with bounded completion behavior.

**Verification:** synthetic, native, live; procedures TP-06, UAT-06; status NOT_RUN.

**Open dependencies:** DEC-MODELS.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [NFR.md](../quality/NFR.md), [SDD.md](../design/SDD.md)

**Contracts:** [error-catalog.json](../../contracts/error-catalog.json)

**Diagram views:** [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### MEM

#### MEM-001 — Local evidence-supported aggregates

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY

Player memory shall store only supported local aggregates with evidence provenance.

**Failure behavior:** Peer data and model guesses cannot become observed memory.

**AC-MEM-001:** Given an archive lacks explicit outcome or death-cause facts; when the memory reader builds a snapshot; then those facts remain unknown and no fabricated winrate/death narrative appears.

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Elaboration:** [DDD.md](../design/DDD.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-015](../diagrams/source/DGM-015-memory-forget.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEM-002 — Atomic versioned snapshots

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY

Memory snapshots shall use schema/source fingerprint and atomic replacement.

**Failure behavior:** Changing storage engines needs migration and budget evidence.

**AC-MEM-002:** Given a snapshot rebuild fails halfway; when the next reader opens memory; then the prior valid snapshot or explicit unavailable state is used; no partial snapshot is admitted.

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Elaboration:** [DDD.md](../design/DDD.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-015](../diagrams/source/DGM-015-memory-forget.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEM-003 — Durable forget cutoff

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY

Forget shall durably advance a nondecreasing logical/epoch cutoff comparable with archive timestamps before deleting derived snapshots.

**Failure behavior:** Corrupt cutoff fails closed. Do not persist a process-monotonic timestamp across restarts; conservatively exclude same-granularity source timestamps.

**AC-MEM-003:** Given older local logs remain after a memory clear; when the application restarts and rebuilds memory; then sources at or before cutoff cannot be re-learned; cutoff cannot move backward.

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Elaboration:** [DDD.md](../design/DDD.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-015](../diagrams/source/DGM-015-memory-forget.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEM-004 — Bounded source-linked summaries

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY

A completed-session summary shall contain at most 3 evidence-linked points with timestamps.

**Failure behavior:** Do not call a model narrative a proven event.

**AC-MEM-004:** Given a session is incomplete or an outcome is unobserved; when summary generation runs; then partial/unknown is shown and win/loss/death cause are not inferred.

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Open dependencies:** DEC-SESSION.

**Elaboration:** [DDD.md](../design/DDD.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-013](../diagrams/source/DGM-013-match-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEM-005 — Separate history deletion

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY

Clearing memory shall preserve separately governed raw history unless the user explicitly deletes it.

**Failure behavior:** Automatic archival retention/deletion needs an explicit rule.

**AC-MEM-005:** Given the player chooses forget memory; when clear executes; then derived memory is forgotten and unrelated archives remain.

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Open dependencies:** DEC-RETENTION.

**Elaboration:** [DDD.md](../design/DDD.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-015](../diagrams/source/DGM-015-memory-forget.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### MEM-006 — Local own-match history

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-OVERVIEW

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY, CMP-INGEST

From admitted game data with verified ownership, the host shall record one entry per own match: the session's keyed match hash (never the raw match ID or SteamID64), own hero, result (win when map.win_team equals the own team, loss when it is the other team, otherwise null), kills, deaths, assists, duration from the game clock, end time, match type and source "kohbor", and no other player's name or identifier. A match left before a winner is reported (menu, game window or process loss, or a new match) is recorded with a null result, never as a loss. Match type is taken only from an explicit, documented GSI field; GSI provides none (GSI-INTAKE-SPEC 4.2, A-9), so it is recorded as unknown. Win rates count every recorded match with a known result whose type is ranked, unranked or unknown; until match types are known this means all modes, and the rate is labelled as covering all modes. Bot, custom and lobby matches, once their type is known, are recorded but not counted; custom games are never recorded. Matches with a null result are never counted. The history is an atomic JSON file in the app data directory, bounded to the newest 500 entries, and the user can clear it from the Overview. When the user explicitly opts in (off by default), the native host shall persist enabled consent even if no current verified GSI account ID is available; when current verified GSI ownership becomes available after opt-in, it shall send only the user's own positive 32-bit Steam account ID, derived from that verified ownership, to the fixed /api/players/{account_id}/matches endpoint on api.opendota.com and request at most 150 entries with only match_id, hero_id, player_slot, radiant_win, kills, deaths, assists, duration, start_time, lobby_type and game_mode. Fetch on demand at most once automatically per app start, and enforce the mirrored four network-reaching requests per rolling 24 h budget. OpenDota sees the account ID, client IP address and request time; no SteamID64 or raw match ID is sent or stored. Persist the 32-bit account ID only in opendota-settings.json while enabled; persist only install-keyed match hashes and projected fields in opendota-history-cache.json, bounded to 500 entries with fetch time. Persist only request timestamps in opendota-request-ledger.json to enforce this budget. Merge local history first and fill only older matches, deduplicating by the same installation-keyed match hash; local unknown match types continue to count as all modes, while imported bot, custom and lobby matches are excluded. Revocation stops requests, discards late results, deletes the account ID and OpenDota cache. The Overview clear action deletes both local and OpenDota history while preserving consent.

**Failure behavior:** Unverified or mismatched ownership, custom games and spectating record nothing. A corrupt or oversized file starts empty with one warning code, and a failed write keeps the previous file. An abandoned entry never replaces a completed entry for the same match. A hero win rate is computed only from 5 counted games. OpenDota is not contacted while consent is off, without a current verified own account ID, or without the installation HMAC key. Private profile, empty result, 404, provider rate limit, local request-budget exhaustion, offline transport and invalid response are explicit states; failed requests preserve any previous cache. Revocation cancels transport and prevents late cache writes before deleting the cache. A cache-write or revoke-deletion failure is reported.

**AC-MEM-006:** Given admitted payload sequences for a completed match won and lost, a match left before the winner is known, a draft-only lobby, a custom game, an unverified owner, a captured bot match and a corrupt history file, consent-off/on states and synthetic OpenDota fixtures covering valid, duplicate, private, empty, 404, rate-limit, offline and malformed responses; when the host processes the payloads, restarts, clears the history and computes the summary, the user enables own-history, requests the Overview, retries, clears both stores and revokes consent; then exactly one entry per played match is stored with the keyed hash and no raw match ID or SteamID64; the result follows win_team against the own team; a left match has a null result; the lobby, custom game and unverified owner store nothing; every match type is unknown and counted when it has a result; the summary counts ranked, unranked and unknown-type matches with a result and excludes bot, custom, lobby and null-result matches; the file never exceeds 500 entries; a corrupt file starts empty; and clearing empties the store; no request occurs before consent; requests use only the verified 32-bit own account ID, fixed endpoint, projected fields and a limit no greater than 150; at most one automatic request occurs per app start and no more than four network-reaching requests occur per rolling 24 h; matches merge by the same install-keyed hash with local rows preferred and only older provider rows added; bot, custom and lobby provider rows are excluded while local unknown types count until known; each failure and empty result has its explicit state; only the account ID while enabled, keyed match hashes and projected cached fields are stored; revoke stops sends, removes the account ID and cache, and clearing empties both histories without turning consent off.

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Open dependencies:** DEC-RETENTION.

**Elaboration:** [GSI-INTAKE-SPEC.md](../design/GSI-INTAKE-SPEC.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the storage layout and summary computation within the stated fields, bounds and counting rule. A match-type source needs an explicit GSI field or its own decision.

#### MEM-007 — Replay analysis and bounded bundle retention

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-REPLAY-AUTO-PARSE; DEC-REPLAY-AUTOFETCH

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY, CMP-INGEST, CMP-READMODEL

Replay acquisition keeps the read-only Dota replay-folder watcher and manual .dem picker. The existing persisted `auto_analyse` Settings switch (default on) is labelled “แยกรีเพลย์อัตโนมัติ” / “Parse replays automatically”; it remains the single source of truth and the owner may reverse its default. When on, newly detected watched .dem entries that become Available are automatically queued newest first, subject to the retention-bounded automatic queue; manual file picks remain explicit parse requests, and nothing auto-queues while the switch is off. Automatic and manual requests share the existing queue and match barrier, run one parse at a time at low priority only after the player leaves the match, and show ready only after bundle validation. Removing a watched entry suppresses rediscovery while its .dem remains in Dota’s folder; failed and needs_pack entries are never automatically retried. Turning the switch off cancels queued automatic jobs while a running parse finishes. Turning it on queues existing Available watched entries once, newest first, capped by configured retention so automatic backlog queueing never exceeds that count. Keep the newest 20 validated derived bundles plus every pinned bundle (“เก็บไว้”), with a configurable retained count of 5 to 100 and a configurable size cap defaulting to 2 GiB. Pins do not count toward newest N but count toward bytes. On either limit, remove oldest unpinned Kohbor-derived bundles only. Never delete pins, source .dem files or Dota-folder contents. Keep notes and chat after bundle eviction, label the replay removed, and delete notes/chat only on separate user action. Match bundles to MEM-006 with the existing install-keyed match hash and show matched own hero/result/K/D/A/date; otherwise values remain unknown until the user sets their hero. Make no network request (except the opt-in replay fetch of MEM-008) or Dota write, and do not add match IDs or replay paths to logs. An automatic job interrupted by process exit or stopped by a match start returns to Available/not parsed and is auto-queued again when the match barrier clears; genuine parse failures remain manual and are not silently retried. Queue order and retention eviction use match ended time. Evicted replays remain in the library as lightweight rows. Retention fields apply only after explicit Save, which previews how many matches will be removed. Use the approved parsing labels: "ยังไม่แยก", "รอคิว", "กำลังแยก", "พร้อมดู" and "แยกไม่สำเร็จ"; reserve "วิเคราะห์" for analysis and AI.

**Failure behavior:** The existing match barrier must clear before parsing; an unknown phase or unavailable source never authorizes a parse. Turning auto off leaves no queued automatic job and does not cancel an already running parse. Removed watched entries remain suppressed while their source .dem remains; failed and needs_pack entries are not auto-retried. A bundle remains unavailable until validation succeeds. Unknown values show “— ไม่ทราบ”. If pinned bundles alone exceed the cap, preserve them and show the over-cap state. Eviction failure preserves the prior index and files. Bundle removal never deletes .dem, notes or chat. Logs contain no match IDs or replay paths. Interrupted or match-start-stopped automatic work must not be marked as a real parse failure; return it to Available for autoqueue. Real failed jobs remain manual. Unknown ended time does not become an invented ordering timestamp. Evicted entries retain their light row and match end time. Retention changes do not apply until Save and the removal count is shown before applying.

**AC-MEM-007:** Given library fixtures with watched and manual sources, newly detected Available entries, newest-first timestamps, removed-entry tombstones, failed and needs_pack entries, persisted default-on/off/corrupt settings, an active and cleared match barrier, queued and running jobs, and retention count and byte limits; when the watcher discovers files, auto is toggled off and on, an explicit manual parse is requested, a watched entry is removed, a replay reaches failed or needs_pack, backlog queueing runs, and a bundle is validated or evicted; then new watched Available entries queue automatically only when enabled, newest first, through the shared one-worker match-barrier queue; manual picks remain explicit; parsing waits until the barrier clears; off cancels queued automatic work but not a running parse; on queues existing Available watched entries once within retention; removed, failed and needs_pack entries are never auto-queued; ready follows validation; retention never deletes .dem, pins, notes or chat; no network (outside MEM-008), Dota writes, match IDs or paths enter logs;  Interrupt a queued/running automatic parse by process restart and by a match starting: it returns to Available and is queued again once safe. A real failure remains failed and manual. Queue and eviction use match end time; eviction removes the bundle but preserves a lightweight match row. Changing retention shows a removal-count preview and takes effect only after Save. UI uses the approved five parse-state labels and uses "วิเคราะห์" only for analysis/AI. [DEC-UX-REVIEW-20261125]..

**Verification:** synthetic, native; procedures TP-17, UAT-16; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [DDD.md](../design/DDD.md), [SDD.md](../design/SDD.md), [REPLAY-PIPELINE.md](../design/REPLAY-PIPELINE.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Contracts:** [replay-bundle.schema.json](../../contracts/replay-bundle.schema.json), [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-013](../diagrams/source/DGM-013-match-lifecycle.mmd)

**Implementation freedom:** Reuse the current replay library and match viewer; keep policy and view-model logic testable without launching the app, and preserve unknown values.

#### MEM-008 — Opt-in replay fetch via OpenDota

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-REPLAY-AUTOFETCH

**Product needs:** PN-008 · **Primary design:** CMP-MEMORY · **Design components:** CMP-MEMORY, CMP-INGEST

Settings → Replay & AI has a switch “ดึงรีเพลย์อัตโนมัติผ่าน OpenDota” / “Fetch replays automatically via OpenDota”, off by default and separate from the OpenDota history (MEM-006) and benchmark consents. Before it can be enabled, its consent text states that the match ID and the user's IP address go to api.opendota.com, that the replay is downloaded from Valve's replay host over plain HTTP, that neither service is operated by Kohbor, and that turning it off cancels pending work and deletes downloaded files. While on, when the player's own match ends and the existing match barrier clears, the host takes the match ID held in memory for the current session only (never from logs, history or settings) and, unless that match's .dem is already in the watched Dota replay folder or in the library, asks OpenDota `GET /api/matches/{match_id}` for the replay location; when no replay URL is present it may send at most one `POST /api/request/{match_id}` and poll with backoff within a bounded per-match budget. It then downloads the replay file from the Valve replay host into a staging folder inside the replay library, detects the container by magic bytes (Zstandard only; any other container is rejected as failed), decompresses it under a size cap and a disk-free floor, and hands the .dem to the existing parse queue as an automatic request; ready still follows bundle validation. The downloaded and decompressed files are deleted after a successful parse; a failed parse keeps no download. The fetch sends no account ID, player name or other match data, never writes to the Dota folder, and logs only state transitions without match IDs, URLs or paths. The post-game replay box shows the fetch states: off, waiting for match end, looking up, requested, downloading, parsing, ready, not available yet, expired, rate-limited, offline and failed.

**Failure behavior:** Off, unknown consent or a corrupt setting means no network request. No match ID in memory (for example after an app restart) means no fetch and the manual guidance stays. Rate-limited, offline, not-found, not-yet-available and expired responses become explicit states with bounded backoff; there are no hidden retries after the app exits and no retry loop beyond the per-match budget. A download over the size cap, a failed decompression, an unknown container or a disk floor breach deletes the staged file and shows failed. A file the engine rejects is a genuine parse failure and is not retried automatically. Turning the switch off cancels lookups and downloads, deletes staged files and leaves an already running parse to finish. A .dem that appears in the watched folder first wins and cancels the fetch.

**AC-MEM-008:** Given a release build with the switch off, then on, a finished own match with its ID held in memory, and synthetic OpenDota and replay-host transports returning a replay URL, no replay URL then a URL after a request, 404, 429, offline, an oversized body, a bzip2 body, a Zstandard body and a corrupt body; when the match ends and the barrier clears, the switch is toggled, the same .dem also appears in the watched folder, and the app restarts mid-download; then nothing is requested while off; while on, one lookup per match and at most one parse request are sent with only the match ID; the replay is downloaded, accepted only as Zstandard by magic bytes (a bzip2 or unknown body fails and is deleted), decompressed within the cap and queued as an automatic parse; the download is deleted after a successful parse and on every failure; each failure maps to its explicit state without unbounded retries; a watched-folder .dem cancels the fetch; turning off cancels and deletes staged files; logs contain no match ID, URL or path; native evidence is one owner match fetched end to end in a release build..

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [REPLAY-PIPELINE.md](../design/REPLAY-PIPELINE.md), [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Implementation freedom:** Reuse the existing OpenDota WinHTTP transport, request ledger and the replay library's queue and barrier; decode with the owner-approved ruzstd 0.9.1 (default features off); keep the fetch state machine testable with fake transports.

### ADVICE

#### ADVICE-001 — Required local/manual advice

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-007 · **Primary design:** CMP-ADVICE · **Design components:** CMP-ADVICE

Manual advice shall be noncritical, locally available when an admitted backend is ready, and preemptible.

**Failure behavior:** Unavailable local provider produces unavailable, not a silent remote request.

**AC-ADVICE-001:** Given cloud consent is off and local inference is ready; when manual advice is requested; then only permitted local context is used and critical warnings retain priority.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-MODELS.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [cloud-context.schema.json](../../contracts/cloud-context.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ADVICE-002 — Independent cloud consent

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-007 · **Primary design:** CMP-ADVICE · **Design components:** CMP-ADVICE

Cloud gameplay context shall default off and require a separate field/purpose opt-in.

**Failure behavior:** Block the send and offer local/unavailable.

**AC-ADVICE-002:** Given the user signs in, selects a provider, enters a key or presses Ask; when cloud advice dispatch is evaluated; then none of those actions alone grants context consent.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [cloud-context.schema.json](../../contracts/cloud-context.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ADVICE-003 — Closed cloud projection

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-007 · **Primary design:** CMP-ADVICE · **Design components:** CMP-ADVICE

Cloud context shall be built only from coarse phase, allowed own stats, team score and fixed non-player instructions.

**Failure behavior:** Never serialize the entire game/local context and redact afterward.

**AC-ADVICE-003:** Given a local state also contains enemy data, items, exact clock, memory, voice or account identifiers; when cloud projection is built; then only the closed allowed fields pass and extra fields are rejected.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [cloud-context.schema.json](../../contracts/cloud-context.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ADVICE-004 — Consent and session cancellation

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-007 · **Primary design:** CMP-ADVICE · **Design components:** CMP-ADVICE, CMP-VOICE

Cloud consent/backend/session changes shall invalidate sends, cache and late responses.

**Failure behavior:** Retries, CLI/API and error paths cannot bypass the latest consent generation.

**AC-ADVICE-004:** Given a consented request is in flight; when consent is revoked before response delivery; then future sends stop and the old response is discarded.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [cloud-context.schema.json](../../contracts/cloud-context.schema.json)

**Diagram views:** [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### PEER

#### PEER-001 — Fresh opt-in join

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Every create/join shall require checked sharing consent and explicit activation in one action.

**Failure behavior:** No autojoin, saved room credentials or view-only mode.

**AC-PEER-001:** Given peer consent is false or an invitation is accepted without new checked consent; when native join is requested; then the request is rejected before networking.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd), [DGM-012](../diagrams/source/DGM-012-peer-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-002 — Strict source admission

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Peer publication shall require app 570, playing activity, verified local owner, positive match ID, exact team and pregame/in-progress.

**Failure behavior:** Do not replay an older valid source until a new admitted observation arrives.

**AC-PEER-002:** Given one required source condition is missing or invalid JSON arrives; when publication is evaluated; then prior publication is withdrawn and no new sample is sent.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-003 — Narrow complete vitals

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Peer stats shall contain only own hero/level/HP/maxHP/mana percent/alive/respawn with exact bounds.

**Failure behavior:** Ability/item sharing requires a new protocol and consent decision.

**AC-PEER-003:** Given a sample omits alive, has HP above max or includes ability/item/position; when schema and semantic admission run; then the sample is rejected; unknown is not defaulted.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-004 — Bounded membership

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Rooms shall contain at most 5 members including owner, last at most 4 hours and expire unsynced membership after 30s.

**Failure behavior:** Invite rotation invalidates future old-code joins but does not itself kick current members.

**AC-PEER-004:** Given owner leaves or membership exceeds its timeout; when relay state advances; then the appropriate membership/room closes and clients require explicit new join.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-012](../diagrams/source/DGM-012-peer-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-005 — Conservative peer age

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Peer freshness shall use accumulated monotonic durations and become stale after 2000ms.

**Failure behavior:** Do not compare wall clocks across devices or retain live vitals when IPC stops.

**AC-PEER-005:** Given an observation is repeatedly polled without a new game sample; when relay/native/UI age calculation advances; then polling never rejuvenates it; 2000ms may be live and 2001ms is stale/null.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd), [DGM-012](../diagrams/source/DGM-012-peer-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-006 — Bounded network worker

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Peer transport shall use one sequential in-flight sync worker outside the alert path.

**Failure behavior:** Use 1500ms request timeout, 32KiB reply cap and normal 500ms cadence; no task per game tick.

**AC-PEER-006:** Given a transport timeout occurs; when retry logic runs; then bounded 0.5–5s retry and successful null probe precede resuming samples.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd), [DGM-012](../diagrams/source/DGM-012-peer-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-007 — Native credentials and trusted origins

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Peer networking shall be native-owned HTTPS with literal loopback HTTP only for local testing. Account and refresh tokens shall be native-owned, sent only to the pinned account-service origin, and never be present in the renderer.

**Failure behavior:** No URL credentials/query/fragment, redirects or token logging. An account or refresh token exposed to the renderer or sent to an origin other than the pinned account-service origin fails.

**AC-PEER-007:** Given a renderer asks for an arbitrary origin/path/redirect or account, refresh or member credentials; when transport authorization runs; then untrusted request is rejected and tokens stay native; account and refresh tokens are sent only to the pinned account-service origin and never enter the renderer.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd), [DGM-012](../diagrams/source/DGM-012-peer-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-008 — Leave fences old work

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Leave shall clear local credentials and peer samples immediately and fence pending responses.

**Failure behavior:** Remote delete is best effort; report expiry behavior without promising instantaneous remote erasure.

**AC-PEER-008:** Given a join/sync response is delayed; when the player leaves before it arrives; then late data cannot reconnect or repopulate the room.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd), [DGM-012](../diagrams/source/DGM-012-peer-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-009 — No peer persistence or AI

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Peer stats shall remain transient within authorized same-room/match/team viewing. The account service persists only: login-identity hash, account id, friend code, display name, settings, device public keys, session records, friendships, pending requests (30-day expiry), blocks, Share list entries (scopes, pause state, last-confirmed date), pairing ids, rate-limit counters, and single-use sign-in, refresh and delete challenges (nonce hash, device-key thumbprint, purpose, times), kept until consumed or expired and then purged (expiry at most 10 minutes). It never persists: email, raw Google subject, Google tokens, Steam ID, IP address history, presence or last-seen history, match ids, match bindings, pairing activity times, or any sample (ACCOUNT-IDENTITY-REVIEW rule 26, as amended by ACCOUNT-DATABASE-DESIGN section 14.3).

**Failure behavior:** Friendship/premium/cloud consent cannot expand recipients. Peer samples remain transient; the account service fails this requirement if it persists any value outside the rule-26 allow-list or any deny-list value, including a challenge after consumption or expiry or beyond the 10-minute maximum.

**AC-PEER-009:** Given memory/history/advice attempts to consume a peer sample or account records are persisted; when peer-data routing and account persistence are checked; then the route is denied and samples are not written to logs or AI; only rule-26 allow-list fields persist, single-use challenges are purged after consumption or expiry within at most 10 minutes, and no deny-list value is stored.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md)

**Contracts:** [peer-sample.schema.json](../../contracts/peer-sample.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-004](../diagrams/source/DGM-004-local-data-flow.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-011](../diagrams/source/DGM-011-peer-sequence.mmd), [DGM-012](../diagrams/source/DGM-012-peer-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PEER-010 — Separate-scope ability and cooldown sharing

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-PEER-ABILITIES

**Product needs:** PN-009 · **Primary design:** CMP-PEER · **Design components:** CMP-PEER

Peer ability and cooldown sharing shall require a separate opt-in abilities scope and use a separate closed DTO containing only the sender's admitted own-hero ability slots, learned levels, ultimate flag and cooldown seconds.

**Failure behavior:** Without the abilities scope nothing is sent or shown; unknown cooldown stays unknown; cooldown zero is not shown as ready; no item, position, enemy or selected-unit data.

**AC-PEER-010:** Given a teammate shares vitals but has not granted the abilities scope, and another teammate has granted both; when the receiver renders both allied cards; then the first shows vitals with a not-shared skill row and no ability payload was transmitted; the second shows only admitted ability levels and cooldowns with their age, and withdrawing the scope clears them.

**Verification:** synthetic, native; procedures TP-09, UAT-09; status NOT_RUN.

**Open dependencies:** DEC-INTERFACES, DEC-GAME-DATA.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [ICD.md](../design/ICD.md), [UX-SPEC.md](../design/UX-SPEC.md)

**Contracts:** [peer-abilities.schema.json](../../contracts/peer-abilities.schema.json), [peer-sync.schema.json](../../contracts/peer-sync.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### ACCOUNT

#### ACCOUNT-001 — External-provider sign-in

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Sign-in uses one external identity provider through the system browser with loopback redirect and PKCE; no embedded webview; no credentials are entered in Kohbor

**Failure behavior:** A flow using multiple providers, an embedded webview, or Kohbor-entered credentials fails.

**AC-ACCOUNT-001:** Given a user starts sign-in with the configured external identity provider; when the provider hand-off returns through the loopback redirect; then the flow uses the system browser and PKCE, uses one provider, opens no embedded webview, and collects no credentials in Kohbor.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ACCOUNT-ORIGIN.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-002 — Minimal provider identity storage

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

The service stores a keyed hash of the provider subject and no email, provider profile data or provider token. The Kohbor play profile of an account is held in the online data store, not in the identity record.

**Failure behavior:** The requirement fails if service storage contains the raw provider subject, email, provider profile data or a provider token.

**AC-ACCOUNT-002:** Given an external identity provider has authenticated a user; when the account service stores the login identity; then it stores a keyed hash of the provider subject and stores no email, provider profile data or provider token.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ALPHA-AUTH-DEVIATION, DEC-ACCOUNT-ORIGIN, DEC-PRIVACY-LEGAL.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-003 — Separate account identity layers

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Account id, login identity and friend code are separate; only friend code and display name are ever disclosed, and only to the owner's chosen counterparts

**Failure behavior:** The requirement fails if the account id, login identity or any other identity value is disclosed, or disclosure reaches anyone beyond the owner's chosen counterparts.

**AC-ACCOUNT-003:** Given an account has a login identity, account id, friend code and display name; when identity is disclosed during an account or social operation; then the three identity layers remain separate and only the friend code and display name reach the owner's chosen counterparts.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ACCOUNT-ORIGIN, DEC-PRIVACY-LEGAL, DEC-SOCIAL.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-004 — Private rotatable friend codes

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Friend codes are random, non-sequential, checksummed, rotatable, and use a Kohbor-only format

**Failure behavior:** A sequential, unchecked, non-rotatable or non-Kohbor friend code fails validation.

**AC-ACCOUNT-004:** Given an account is issued a friend code; when the code is inspected and then rotated; then the code is random, non-sequential, checksummed, rotatable and uses a Kohbor-only format.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ACCOUNT-ORIGIN, DEC-NAME, DEC-SOCIAL.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-005 — Protected Kohbor sessions and cache clearing

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-001, PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Sessions are Kohbor-issued, short-lived, rotating, device-bound and stored under OS user-scoped protection; sign-out and switch erase all cached account data, stop uploads at once and return the app to the sign-in screen. Sign-out is refused while a match is active, and the sign-in screen follows the gate rules of CORE-001 (DEC-REQUIRED-SIGNIN-GATE-20261216).

**Failure behavior:** A session that is not Kohbor-issued, short-lived, rotating, device-bound and OS user-protected fails; cached account data remaining after sign-out or switch, or an upload after sign-out, also fails; a sign-out that is accepted during a match also fails.

**AC-ACCOUNT-005:** Given a user has a Kohbor account session and cached account data; when the session is renewed, then the user signs out or switches accounts, once with no match active and once during a match; then the session is short-lived, rotating, device-bound and stored under OS user-scoped protection; with no match active all cached account data is erased, uploads stop at once and the app shows the sign-in screen; during a match the sign-out is refused with the reason shown and nothing is erased.

**Verification:** synthetic, native; procedures TP-01, TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ACCOUNT-IDENTITY, DEC-ALPHA-AUTH-DEVIATION, DEC-ACCOUNT-ORIGIN, DEC-PRIVACY-LEGAL.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-006 — Offline account independence

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-001, PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

With no network or no account service, startup and every local function of a signed-in installation within its offline validity period (30 days from the last successful online refresh) are unaffected; the account surface reports offline or unavailable without prompting. When the validity has run out, CORE-001 applies.

**Failure behavior:** Within the offline validity period, network or account-service unavailability must not interrupt startup or any local function, or prompt the user.

**AC-ACCOUNT-006:** Given the device has no network or the account service is unavailable and the installation has signed in before and is within its 30-day offline validity; when the application starts and the user uses local functions; then startup and every local function are unaffected and the account surface reports offline or unavailable without prompting.

**Verification:** synthetic, native; procedures TP-01, UAT-01; status NOT_RUN.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-007 — Product-scoped token authority

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Tokens and tickets carry a Kohbor issuer and a single audience (broker, relay, and for the online service commerce, live and analytics); a token from any other product or audience is rejected

**Failure behavior:** A token or ticket with an issuer other than Kohbor, or with an audience other than its single authorized audience, is rejected.

**AC-ACCOUNT-007:** Given a token or ticket is presented for account or relay authority; when its issuer and audience are checked; then only a Kohbor issuer with one of the audiences broker, relay, commerce, live or analytics is accepted, by the service that audience names, and tokens from another product or audience are rejected.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ALPHA-AUTH-DEVIATION, DEC-ACCOUNT-ORIGIN, DEC-NAME.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-008 — In-app account export and deletion

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010, PN-021 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

The user can export and delete the account from the app; deletion removes every server record and local cache, including the server profile, digests, match rows, memory, consent copies and grant claims of that account; nothing new is kept to block repeat grants. Records a law requires are the exception named by DEC-STORE-RECORDS (open). The only record kept is one deletion-ledger entry outside the database, holding the keyed login-identity hash and the deletion time, used only to repeat the deletion after a backup restore and purged 30 days after the deletion, never before every backup taken before the deletion has been rotated out

**Failure behavior:** Export or deletion unavailable in the app, any server record or local cache remaining after deletion, a ledger entry holding anything beyond the keyed login-identity hash and deletion time, a ledger stored inside the restored database, a replay that deletes an account created after the recorded deletion, or an entry kept past 30 days once no earlier backup remains, or purged while one does, fails.

**AC-ACCOUNT-008:** Given a user has an account and can access its controls in the app; when the user exports and then deletes the account; then the account can be exported; deletion removes every server record (profile, digests, memory, consent copies, grant claims) and local cache and writes one ledger entry with only the keyed login-identity hash and deletion time; after a backup restore, replay removes the restored account but not a newer account with the same login hash; the entry is purged after 30 days once no earlier backup remains.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-DELETION-LEDGER, DEC-ACCOUNT-ORIGIN, DEC-PRIVACY-LEGAL, DEC-RETENTION, DEC-STORE-RECORDS.

**Elaboration:** [ACCOUNT-DATABASE-DESIGN.md](../design/ACCOUNT-DATABASE-DESIGN.md), [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-009 — No unapproved platform identity binding

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

No platform identity is bound to an account unless DEC-STEAM-BINDING is decided; when bound it is proven by provider verification plus a local match and is never a login, recovery credential, search key or displayed value. The link is optional, only a keyed hash of it is stored and no paid line requires it

**Failure behavior:** A platform identity bound before DEC-STEAM-BINDING is decided, without both proofs, or used as a login, recovery credential, search key or displayed value fails.

**AC-ACCOUNT-009:** Given DEC-STEAM-BINDING is undecided or a binding is enabled under a decided record; when a platform identity is considered for an account; then none is bound while undecided; any bound identity has provider verification and a local match and is not a login, recovery credential, search key or displayed value; the link is optional, stored only as a keyed hash and required by no paid line.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ACCOUNT-ORIGIN, DEC-PRIVACY-LEGAL, DEC-STEAM-BINDING.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ACCOUNT-010 — No cross-product account sharing

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

No account, identifier, key, secret or endpoint is shared with or imported from another product; a cross-product link requires its own decision and consent

**Failure behavior:** Any account, identifier, key, secret or endpoint shared with or imported from another product, or any cross-product link without its own decision and consent, fails.

**AC-ACCOUNT-010:** Given a Kohbor account and another product account exist or a link is proposed; when account data and trust material are handled or the cross-product link is attempted; then nothing is shared with or imported from the other product and a link proceeds only after its own decision and consent.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-ACCOUNT-LINK, DEC-PRIVACY-LEGAL.

**Elaboration:** [ACCOUNT-IDENTITY-REVIEW.md](../design/ACCOUNT-IDENTITY-REVIEW.md), [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### SOCIAL

#### SOCIAL-001 — Account boundary for social actions

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-MON-ACCOUNT-REQUIRED-20261211

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Friends/presence/targeted invitations shall require private server-authorized account actions without making any account action depend on a friend relationship or a room. The account is located only by an exact server-minted friend code; denial reasons are indistinguishable.

**Failure behavior:** No public social directory or implicit platform-friend import. A lookup must use an exact server-minted friend code; denial reasons for unknown code, blocked pair and requests-off outcomes are indistinguishable.

**AC-SOCIAL-001:** Given a signed-in user submits a friend lookup, or a user who has not signed in opens the app; when account checks and exact friend-code lookups run; then the app requires sign-in before use; account-only social actions run only for a signed-in account; lookup locates an account only by an exact server-minted friend code, and unknown-code, blocked-pair and requests-off denials are indistinguishable.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-SOCIAL.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-002](../diagrams/source/DGM-002-containers.mmd), [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### SOCIAL-002 — Friendship is not sharing consent

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Mutual friendship and optional presence shall not automatically share gameplay stats.

**Failure behavior:** Presence means app online only; avoid public last-seen/history.

**AC-SOCIAL-002:** Given two users become friends and presence is enabled; when a targeted invitation arrives; then a new checked peer-sharing action is still required before joining.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-SOCIAL.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### SOCIAL-003 — Transactional invitation authority

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-010 · **Primary design:** CMP-SOCIAL · **Design components:** CMP-SOCIAL

Social joins shall use reviewed registered-relay proof and one-use expiring authority with transaction ordering.

**Failure behavior:** Tokens/account IDs do not leak to a relay; production awaits full private design.

**AC-SOCIAL-003:** Given a block/revoke races an invitation or admission; when authorization resolves; then the frozen server transaction order rejects stale authority; no automatic fallback to another route occurs.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-SOCIAL.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### OBS

#### OBS-001 — Explicit local media session

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M4b · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-011 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER

OBS control shall be authenticated loopback WebSocket v5 and user-started with no implicit mic.

**Failure behavior:** Credentials remain local; no cloud/stream upload.

**AC-OBS-001:** Given OBS is installed but recording has not been requested; when the desktop app starts or enters a match; then no recording/replay/microphone starts automatically.

**Verification:** synthetic, native, live; procedures TP-11, UAT-11; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [NFR.md](../quality/NFR.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-016](../diagrams/source/DGM-016-recording-sequence.mmd), [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### OBS-002 — Observe before audio suppression

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M4b · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-011 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER, CMP-MEDIA

Highlight planning shall consume admitted session-bound events before ordinary announcer priority filtering.

**Failure behavior:** Wrong-owner/stale/out-of-session events cannot qualify.

**AC-OBS-002:** Given two admitted events share a tick and only one is voiced; when highlight eligibility is evaluated; then the quiet/suppressed eligible event can still schedule a clip.

**Verification:** synthetic, native, live; procedures TP-11, UAT-11; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [NFR.md](../quality/NFR.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-016](../diagrams/source/DGM-016-recording-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### OBS-003 — Measured clip coverage

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M4b · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-011 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER

A requested event clip shall target 30s pre-roll and 15s post-roll using actual buffer/save/trim timestamps.

**Failure behavior:** Saving the entire OBS buffer is not proof of exact trimming.

**AC-OBS-003:** Given the buffer cannot cover the full requested interval; when a clip is saved and indexed; then actual coverage and partial reason are reported; full coverage is not fabricated.

**Verification:** synthetic, native, live; procedures TP-11, UAT-11; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [NFR.md](../quality/NFR.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-006](../diagrams/source/DGM-006-logical-erd.mmd), [DGM-016](../diagrams/source/DGM-016-recording-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### OBS-004 — Recorder failure isolation

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M4b · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-011 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER

OBS failure, auth loss, disk pressure or restart shall degrade recording independently.

**Failure behavior:** Bound pending saves; no blocking trim on the critical path.

**AC-OBS-004:** Given OBS stops while valid telemetry/alerts run; when recording operations fail; then status shows recorder unavailable while local alerts keep functioning.

**Verification:** synthetic, native, live; procedures TP-11, UAT-11; status NOT_RUN.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [NFR.md](../quality/NFR.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-016](../diagrams/source/DGM-016-recording-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### OBS-005 — Recording-mode evidence

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M4b · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-011 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER

Recording acceptance shall measure OBS separately and combined while retaining app budgets, latency and FPS gates.

**Failure behavior:** No assertion that the external recorder belongs to the app Job Object.

**AC-OBS-005:** Given recording is active during a validation profile; when CPU/RAM/GPU/FPS and alert timings are measured; then receipts separate app processes from OBS and report combined totals without inventing a combined cap.

**Verification:** synthetic, native, live; procedures TP-11, UAT-11; status NOT_RUN.

**Open dependencies:** DEC-OBS-BUDGET.

**Elaboration:** [USE-CASES.md](../product/USE-CASES.md), [NFR.md](../quality/NFR.md)

**Contracts:** [event.schema.json](../../contracts/event.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-016](../diagrams/source/DGM-016-recording-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### UPDATE

#### UPDATE-001 — Trusted updater authority

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M8 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-012 · **Primary design:** CMP-UPDATER · **Design components:** CMP-UPDATER

The native updater shall validate signed manifests/artifacts from trusted endpoints independent of account.

**Failure behavior:** Network failure never permits unsigned installation.

**AC-UPDATE-001:** Given renderer input attempts an arbitrary update URL or signature is invalid; when update verification runs; then installation is refused and valid local core remains usable.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [RUNBOOK.md](../operations/RUNBOOK.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-001](../diagrams/source/DGM-001-system-context.mmd), [DGM-018](../diagrams/source/DGM-018-release-update.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UPDATE-002 — Safe installation timing

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M8 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-012 · **Primary design:** CMP-UPDATER · **Design components:** CMP-UPDATER

Update installation shall wait for a safe gameplay/media state.

**Failure behavior:** An update prompt cannot force focus or local-core lock.

**AC-UPDATE-002:** Given a verified candidate is available during a match; when installation is requested; then it is deferred/staged without interrupting active gameplay.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [RUNBOOK.md](../operations/RUNBOOK.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-018](../diagrams/source/DGM-018-release-update.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UPDATE-003 — Promote identical signed bytes

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M8 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-012 · **Primary design:** CMP-UPDATER · **Design components:** CMP-UPDATER

Stable promotion shall reuse the exact approved signed candidate artifact.

**Failure behavior:** Tagging/normal commit alone does not publish; failed candidate cannot mutate stable.

**AC-UPDATE-003:** Given a candidate is ready for stable promotion; when release preparation runs; then hash and signature match the approved candidate and no rebuild/resign occurs.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [RUNBOOK.md](../operations/RUNBOOK.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-018](../diagrams/source/DGM-018-release-update.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UPDATE-004 — Verified recovery route

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M8 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-012 · **Primary design:** CMP-UPDATER · **Design components:** CMP-UPDATER

Release rollback/repair shall respect version and data-migration compatibility.

**Failure behavior:** Do not assume a manifest downgrade will be accepted.

**AC-UPDATE-004:** Given a failed update needs recovery; when the documented rollback route is tested; then a known approved compatible artifact or new higher emergency version restores operation.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [RUNBOOK.md](../operations/RUNBOOK.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-018](../diagrams/source/DGM-018-release-update.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### UPDATE-005 — Kohbor news from one fixed public file

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-OVERVIEW

**Product needs:** PN-012 · **Primary design:** CMP-UPDATER · **Design components:** CMP-UPDATER, CMP-READMODEL

The native host shall fetch only https://raw.githubusercontent.com/Freshair129/kohbor-updates/main/news.json, once at app start with one retry and otherwise only when the user presses retry, over HTTPS with no redirects, no cookies, a 10 s deadline and a 256 KiB cap, sending no account, Steam, match or other user data. News is on by default; the first view of the news column and the Settings page disclose that GitHub sees the IP address and the time, and Settings provides a persisted off switch that stops every news request. The file is validated against contracts/news-feed.schema.json and accepted or rejected whole, skipping posts of an unknown type, and the last valid file is cached with its fetch time. Images come only from images/ paths of the same repository, at most 512 KiB, SHA-256 checked, and reach the renderer as data: URLs. A link opens in the system browser only from the validated feed by post and link index, and not during a match. Posts are Kohbor-written; patch notes link to Valve and copy no Valve text. Logs carry outcome codes only.

**Failure behavior:** A network error, HTTP error, oversized or invalid file keeps the cached feed, shown as offline with its fetch time, or shows unavailable when nothing is cached. A missing or tampered image is left out. With news off nothing is fetched and no post is shown.

**AC-UPDATE-005:** Given a scripted transport returning a valid feed, a network failure then success, HTTP errors, an invalid and an oversized body, an image with a wrong hash, and news switched off; when the host starts, retries and the renderer reads the news view; then only the fixed feed path and same-repository image paths are requested, at most two attempts per start; a valid feed is cached and shown; failures keep the cache as offline with its fetch time or show unavailable; an invalid file never replaces the cache; the tampered image is not served; with news off nothing is requested or shown; links resolve only by post id and index; and no test touches the network.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [news-feed.schema.json](../../contracts/news-feed.schema.json)

**Implementation freedom:** Choose the cache layout and polling within the fixed origin, limits and disclosure. Any other origin needs its own decision.

#### UPDATE-006 — Per-build game data from one fixed public origin

**Scope:** mvp · **Priority:** P1 · **Target milestone:** M5 · **Basis:** owner_decision / DEC-GAMEDATA-DELIVERY-20261220 (change request text approved by the owner on 2026-12-21: “อนุมัติตามแนะนำ”)

**Product needs:** PN-012 · **Primary design:** CMP-UPDATER · **Design components:** CMP-UPDATER, CMP-READMODEL

The native host shall request, for the installed Dota build number, one manifest and the table files it names from one fixed public origin whose host and paths are compile-time constants, at app start with one retry and otherwise only on a user action, over HTTPS with no redirects, no cookies, a 10 s deadline, a 256 KiB cap per file and a 64 KiB cap for the manifest, sending only the build number in the path and a generic `Kohbor` user agent, and no account, Steam, match, hero or hardware data. The manifest shall be validated against `contracts/game-data-manifest.schema.json` and accepted or rejected whole; it shall carry the schema version, the build, the table names, their SHA-256 values and sizes, a monotonic sequence number, and a signature; the host shall verify the signature with the public key compiled into the app and each file against its SHA-256 before use. The last valid manifest and tables shall be cached with their fetch time. Delivery is on by default; the first view of a page that uses delivered data and the Settings page disclose that the server operator sees the IP address, the time and the build number, and Settings provides a persisted off switch after which nothing is requested.

**Failure behavior:** A network error, HTTP error, oversized or invalid file, a signature or hash mismatch, a manifest whose sequence is lower than the cached one, or a manifest for another build never replaces a valid cached table; the host falls back in the order of UI-007 and the table is labelled as delivered, cached, bundled or estimated. A missing value stays unknown. With the switch off, nothing is requested and the bundled path of UI-007 applies. Logs carry outcome codes only, never a URL, build-specific path or file content.

**AC-UPDATE-006:** Given a scripted transport that returns a valid signed manifest and tables, a network failure then success, HTTP errors, an oversized body, a wrong hash, a bad signature, a lower sequence number, a manifest for another build, and the switch off; when the host starts, retries and the renderer reads the enemy-timer table state; then only the fixed origin and the paths for the installed build are requested, at most two attempts per start; a valid manifest and tables are cached and used; every failure keeps the previous valid table and reports its label; a table that fails any check is never used; with the switch off nothing is requested; the request carries only the build number; and no test touches the network.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [game-data-manifest.schema.json](../../contracts/game-data-manifest.schema.json)

**Implementation freedom:** Choose the cache layout, the signature library and the retry timing within the fixed origin, limits, checks and disclosure. Any other origin, another key or another file kind needs its own decision.

#### UPDATE-007 — Game Data text and images for the dataset build

**Scope:** extension · **Priority:** extension · **Target milestone:** M6 · **Basis:** owner_decision / DEC-GAMEDATA-TEXT-IMAGES-20261221

**Product needs:** PN-012 · **Primary design:** CMP-UPDATER · **Design components:** CMP-UPDATER, CMP-READMODEL

While the app holds no complete verified text and image set for its dataset build (the build of the game dataset numbers compiled into that app release), the native host shall request, from the fixed origin of UPDATE-006, the manifest for that dataset build and then every text and image file the manifest names that the host does not already hold with the same SHA-256. It shall do so at app start with one retry and otherwise only on a user action, under the transport rules of UPDATE-006 (HTTPS, no redirects, no cookies, a 10 s deadline per request, a generic `Kohbor` user agent), sending only the dataset build number and the file names of the manifest in the path, and no account, Steam, match, hero or hardware data. The set of files requested shall depend only on the manifest and on the files the host already holds, never on which unit, page or tooltip the user opens. No request of this requirement shall start while admitted game state reports a draft, a pre-game or a match in progress; a request due in such a phase waits until the match has ended. Limits: 64 KiB for the manifest, 1 MiB for the text file, 512 KiB for one image, 256 files and 8 MiB in total for one build. The manifest is validated and its signature verified as UPDATE-006 states. Each file is checked for size and then SHA-256 before it is parsed; the text file is used only when it is valid JSON whose build equals the dataset build; an image is used only when it is a PNG. Verified files are stored in the app data folder with their fetch time and are never executed. Game text is rendered as plain text (UI-025) and an image reaches the renderer only as a `data:` URL. The Settings switch and the disclosure of UPDATE-006 cover this requirement: with the switch off nothing is requested, and files that were verified earlier stay in use.

**Failure behavior:** A network error, an HTTP error, a missing manifest, an oversized file, a wrong hash, a bad signature, a manifest for another build, a text file that fails its check or an image that is not a PNG never replaces or removes a file verified earlier, and a file that fails a check is never used. The Game Data page then keeps what it has: a name without text is made from the unit id and a unit without an image shows the placeholder, each with its reason. The page states the outcome with a reason code and offers a retry. Logs carry outcome codes, counts and byte totals only, never a URL, a file name or file content.

**AC-UPDATE-007:** Given a scripted transport that returns a valid signed manifest and files; a set already complete in the installer; a set complete in the cache; a network failure then success; HTTP errors; a missing manifest; an oversized text file, image and total; a wrong hash; a bad signature; a manifest for another build; a text file for another build; a file that is not a PNG; a start during a draft, a pre-game and a match; and the switch off; when the host starts, retries and the renderer opens the Game Data page; then with a complete set in the installer or in the cache nothing is requested; otherwise only the fixed origin and the paths for the dataset build are requested, at most two attempts per start, and the same files are requested whatever page or unit is opened; nothing is requested during a draft, a pre-game or a match and the request runs after the match ends; verified files are stored and shown; every failure keeps the files verified earlier and shows its reason; a file that fails any check is never shown; with the switch off nothing is requested and earlier files stay in use; the request carries only the dataset build number and manifest file names; and no test touches the network.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [game-data-manifest.schema.json](../../contracts/game-data-manifest.schema.json)

**Implementation freedom:** Choose the cache layout and the order of file requests within the fixed origin, limits, checks, match-phase wait and disclosure. Reuse the manifest check and the switch of UPDATE-006. Any other origin, file kind or larger limit needs its own decision.

### PREMIUM

#### PREMIUM-001 — Native trusted capability authority

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-MODEL-20261211

**Product needs:** PN-012 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT

A paid capability shall be admitted only on native-verified server authority; the renderer, local storage and fixtures cannot grant it. Lease or token lifetime, refresh and installation limit are set by DEC-MON-ENTITLEMENT-AUTHORITY.

**Failure behavior:** Production issuing, key, RLS and device design is deferred (DEC-MON-ENTITLEMENT-AUTHORITY).

**AC-PREMIUM-001:** Given a renderer or local fixture claims an entitlement without valid server authority; when capability admission runs; then the capability stays off, the free state remains active and protected-set items are unaffected.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-MON-ENTITLEMENT-AUTHORITY.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PREMIUM-002 — Quiet loss and regain

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-MODEL-20261211

**Product needs:** PN-012 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT, CMP-READMODEL

Loss, expiry, revocation or an empty balance shall return the affected capability quietly to its free or unavailable state without disturbing the live map, feed or any protected-set item; regain shall not reopen a selection. An entitlement or credit reservation valid when a match began shall hold until that match ends. Permanent entitlements (packs) keep working offline; server-produced capabilities show unavailable offline.

**Failure behavior:** Offline, a server-produced capability shows an honest unavailable state; a permanent entitlement with a verified receipt retains access.

**AC-PREMIUM-002:** Given a paid detail is open and the subscription or balance is lost during a match; when authority is lost and later regained; then the match keeps the entitlement held at its start; afterwards the detail and late responses clear quietly, map and feed remain, and regain does not reopen the selection.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-MON-ENTITLEMENT-AUTHORITY.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PREMIUM-003 — No paid-tier data or safety expansion

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-MODEL-20261211

**Product needs:** PN-012 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT

An entitlement or balance shall never gate the protected set (local startup, core alerts and local cues from the own admitted state, installed pack playback, source admission, consent and data permissions) or enlarge source, consent or data permissions.

**Failure behavior:** A paid tier or a balance is not evidence of game data availability; a zero balance never blocks the protected set.

**AC-PREMIUM-003:** Given a base user with a zero balance is in a valid match and a paid user lacks peer consent; when features evaluate access; then alerts, GSI intake, overlay and installed packs work, and the paid user cannot access unconsented or unavailable fields.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-MON-ENTITLEMENT-AUTHORITY.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Diagram views:** [DGM-017](../diagrams/source/DGM-017-user-flow.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PREMIUM-004 — Separate entitlement kinds

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-MODEL-20261211

**Product needs:** PN-012, PN-020 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT

Subscription, credit balance and pack receipt shall be separate entitlements: none converts into another and a pack receipt is not withdrawn because a subscription ends.

**Failure behavior:** An ended subscription or an empty balance leaves installed and owned packs playable and re-downloadable.

**AC-PREMIUM-004:** Given a player owns a pack, has a lapsed subscription and a zero balance; when entitlements are evaluated; then the pack plays and re-downloads under its own receipt, Analytics and agent show unavailable, and no balance or receipt changes.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-MON-ENTITLEMENT-AUTHORITY.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### PREMIUM-005 — Credit spend is explicit and bounded

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-MODEL-20261211

**Product needs:** PN-012, PN-020 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT

A credit spend shall show its cost before it happens, be reserved before the work and committed or released after it, and shall never take a balance below zero.

**Failure behavior:** An insufficient balance yields an honest unavailable state, never a weaker answer presented as the full one.

**AC-PREMIUM-005:** Given a balance below the cost of an action; when the player starts the action; then the cost is shown, the action does not start, no reservation is left and the protected set is unaffected.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-MON-ENTITLEMENT-AUTHORITY.

**Elaboration:** [UX-SPEC.md](../design/UX-SPEC.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### SUB-001 — Analytics gating

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-SUB-SCOPE-20261211

**Product needs:** PN-020, PN-023 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT

The subscription shall gate full Analytics, unlimited within fair use. Free for a signed-in account: the last-match summary card within the free quota and local replay playback. Server-computed views shall be gated on the server, because a client-only gate can be patched. The view-by-view mapping is in UX-SPEC “Analytics entitlement mapping”.

**Failure behavior:** A paid view served to a free account, or a free item withdrawn, fails.

**AC-SUB-001:** Given a signed-in account without a subscription; when it opens Analytics; then the last-match summary card within its quota and local replay playback work and the paid views show unavailable, decided by the server.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json), [entitlement-snapshot.schema.json](../../contracts/entitlement-snapshot.schema.json)

**Diagram views:** [DGM-021](../diagrams/source/DGM-021-entitlement-snapshot.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### WALLET-001 — Credit rules

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-CREDIT-POLICY-20261211

**Product needs:** PN-020 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT

Credits shall be priced per action class at a fixed price with a flat per-match coach reserve. Paid credits shall not expire; bonus credits shall expire and be spent first. The balance is closed, non-transferable and capped. Unused purchases shall be refundable and a chargeback shall freeze the credits. No credit is sold and no purchase flow is built until the owner records the legal answer on prepaid credits.

**Failure behavior:** A sale or purchase flow before the legal answer, an expiring paid credit, a transfer, or a spend above the cap fails.

**AC-WALLET-001:** Given a build with credits present; when a credit sale is attempted; then none is possible until the owner records the legal answer; when enabled the stated rules hold.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL, DEC-STORE-PAYMENT-PROVIDER, DEC-STORE-REFUND.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### WALLET-002 — Append-only ledger

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-CREDIT-POLICY-20261211

**Product needs:** PN-020 · **Primary design:** CMP-ENTITLEMENT · **Design components:** CMP-ENTITLEMENT

Every credit movement shall be an append-only double-entry ledger row. A reservation shall be committed or released, shall never take a balance below zero, and shall be idempotent by a client action id.

**Failure behavior:** An updated or deleted ledger row, a negative balance, or a double-spend of one reservation fails.

**AC-WALLET-002:** Given a credit action retried with the same client action id; when the server processes both requests; then one reservation exists, the ledger holds append-only rows and the balance never goes below zero.

**Verification:** synthetic, native; procedures TP-12, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-STORE-PAYMENT-PROVIDER.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Diagram views:** [DGM-021](../diagrams/source/DGM-021-entitlement-snapshot.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### QUALITY

#### QUALITY-001 — Acoustic warning latency

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M2 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE, CMP-VISION, CMP-RISK, CMP-ALERT

Alert latency shall have p50 ≤250ms and every measured sample ≤300ms over at least 300 samples per scenario/profile.

**Failure behavior:** Do not move T0 after frame-ready or replace hard maximum with p99.

**AC-QUALITY-001:** Given an instrumented scenario records acquisition-due or GSI-arrival T0 and loopback audible T3; when latency acceptance is evaluated; then T3−T0 includes scheduling/acquisition/inference waits and meets both limits.

**Verification:** native, live, acoustic; procedures TP-13, TP-03, UAT-03; status NOT_RUN.

**Elaboration:** [NFR.md](../quality/NFR.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd), [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### QUALITY-002 — Whole-app CPU and memory (ceilings suspended as gates)

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M1 · **Basis:** inherited_target / DEC-BASELINE; DEC-RESOURCE-BUDGET; DEC-RESOURCE-BUDGET-DEFER-20261130

**Product needs:** PN-005 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE

Every 1s normalized app-group CPU sample shall be ≤10%. Aggregate peak full Working Set and, when the app group uses the GPU, peak dedicated GPU memory (VRAM) shall be measured and reported with raw receipts; they have no pass/fail limit until the product owner sets one from the first measured baseline. GPU use is allowed. A value that was not measured is unknown, never zero or within budget. Suspended by DEC-RESOURCE-BUDGET-DEFER-20261130 (owner decision 2026-11-30) until every Full MVP feature works: the CPU ≤10% per-sample ceiling, and any RAM or VRAM ceiling, are not MVP acceptance gates or design constraints; the numbers are kept for later. Resource use is still measured and recorded with raw receipts. Game FPS impact (QUALITY-003) is unchanged and governs: the app may use spare capacity the game does not use, and the runtime mechanisms that keep the app off the game's resources (CORE-002 Job Object CPU cap, soft throttle, below-normal priorities, capture-rate limits) stay in force.

**Failure behavior:** No excluding model/shared pages or substituting private/PSS/forced trim. A RAM or VRAM value that was not measured is unknown, never zero or within budget. No RAM or VRAM limit is applied or claimed until the owner sets one. While DEC-RESOURCE-BUDGET-DEFER-20261130 is in force, a resource measurement is never reported as PASS against a suspended ceiling.

**AC-QUALITY-002:** Given host, WebView, sidecars and active external model processes are measured; when warmup and idle/live/voice-alert profiles run; then all included process samples satisfy the fixed CPU limit with raw receipts; app-group full Working Set and, when the GPU is used, VRAM are measured per process and reported with raw receipts for the idle, live and voice-alert profiles, as the baseline from which the owner sets a limit; while DEC-RESOURCE-BUDGET-DEFER-20261130 is in force the CPU limit is recorded, not gated, and no result is reported as PASS against it.

**Verification:** native, live, benchmark; procedures TP-13, UAT-05; status NOT_RUN.

**Elaboration:** [NFR.md](../quality/NFR.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### QUALITY-003 — FPS preservation

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-005 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE

Game FPS loss shall be ≤3% in each of at least 3 overlay-off/on pairs of 60s under matched device/segment/settings.

**Failure behavior:** A pooled average cannot hide a failing pair.

**AC-QUALITY-003:** Given paired runs use identical validated conditions; when FPS impact is calculated per pair; then every pair passes and evidence includes active recording where applicable.

**Verification:** live, benchmark; procedures TP-13, UAT-05; status NOT_RUN.

**Elaboration:** [NFR.md](../quality/NFR.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-003](../diagrams/source/DGM-003-deployment.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### QUALITY-004 — Vision quality per class

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-002 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE, CMP-VISION

Presence precision/recall shall be ≥95%/90% and identity precision/recall ≥95%/85% for each certified class.

**Failure behavior:** No train/holdout leakage or pooled substitution.

**AC-QUALITY-004:** Given at least 50 episodes/class in at least 5 held-out matches and 20 whole held-out matches exist; when independent quality evaluation runs; then per-class results, 95% confidence intervals and disagreement are reported.

**Verification:** benchmark, live; procedures TP-13, TP-02, UAT-02; status NOT_RUN.

**Elaboration:** [NFR.md](../quality/NFR.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### QUALITY-005 — Warning quality

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M3 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-003 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE, CMP-RISK, CMP-ALERT

High-danger audible false alerts shall be ≤1 per 30 minutes, actionable recall ≥90% and false-safe calls 0.

**Failure behavior:** Death alone is not ground truth and no coverage cannot be safe.

**AC-QUALITY-005:** Given independently labeled threat episodes are fixed before tuning; when each sensitivity profile is evaluated after dedup; then results meet each threshold with attribution/evidence.

**Verification:** benchmark, live; procedures TP-13, TP-03, UAT-03; status NOT_RUN.

**Elaboration:** [NFR.md](../quality/NFR.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### QUALITY-006 — Voice quality and speed

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-006 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE, CMP-VOICE

Warm accepted voice turns shall begin audible answer within 2s each and complete ≥95% per language, with cold preparation ≤10s.

**Failure behavior:** Count failures/timeouts/rejects; synthetic scorer tests do not certify a model.

**AC-QUALITY-006:** Given at least 100 held-out utterances per language cover quiet/game-audio and separate speakers/sessions; when local STT/answer is evaluated; then English WER ≤15%, Thai CER ≤20%, intent/critical-slot accuracy ≥90% and latency/completion pass.

**Verification:** benchmark, native, acoustic; procedures TP-13, TP-06, UAT-06; status NOT_RUN.

**Open dependencies:** DEC-MODELS.

**Elaboration:** [NFR.md](../quality/NFR.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Diagram views:** [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### QUALITY-007 — Preemption under overlap

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M5 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-006 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE, CMP-VOICE, CMP-MEDIA, CMP-ALERT

All 100 overlap trials shall cancel stale voice/advice while retaining the critical acoustic deadline.

**Failure behavior:** Report failed/cancelled trials without pruning the denominator.

**AC-QUALITY-007:** Given each voice lifecycle stage overlaps critical admission; when priority/cancellation trials execute; then every trial preempts obsolete output and meets the alert deadline.

**Verification:** native, acoustic; procedures TP-13, TP-03, TP-04, TP-06, UAT-06; status NOT_RUN.

**Open dependencies:** DEC-EVENT-AUDIO.

**Elaboration:** [NFR.md](../quality/NFR.md), [EVENT-AUDIO-SPEC.md](../design/EVENT-AUDIO-SPEC.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json), [audio-outcome.schema.json](../../contracts/audio-outcome.schema.json)

**Diagram views:** [DGM-008](../diagrams/source/DGM-008-alert-sequence.mmd), [DGM-009](../diagrams/source/DGM-009-voice-lifecycle.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### QUALITY-008 — Evidence-gated certification

**Scope:** mvp · **Priority:** P0 · **Target milestone:** M8 · **Basis:** inherited_target / DEC-BASELINE

**Product needs:** PN-012 · **Primary design:** CMP-PERFORMANCE · **Design components:** CMP-PERFORMANCE, CMP-STARTUP, CMP-UPDATER

Every required OS/mode/geometry cell shall have at least 10 live sessions before certification.

**Failure behavior:** A unit test, browser screenshot or commit does not substitute for the missing evidence.

**AC-QUALITY-008:** Given a required cell lacks device or acoustic evidence; when release readiness is assessed; then the cell is SKIP/INDETERMINATE and the mandatory gate remains unsatisfied.

**Verification:** native, live; procedures TP-13, UAT-12; status NOT_RUN.

**Open dependencies:** DEC-NATIVE-EVIDENCE.

**Elaboration:** [NFR.md](../quality/NFR.md)

**Contracts:** [evidence.schema.json](../../contracts/evidence.schema.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### LAB

#### LAB-001 — Opt-in local minimap test recording

**Scope:** extension · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_instruction / Owner instruction recorded 2026-11-24 in DECISION-LOG.md

**Product needs:** PN-002 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER, CMP-VISION

With the Lab-only consent switch “บันทึกภาพมินิแมปเพื่อทดสอบ (Lab)” off by default, Kohbor shall record only fresh minimap crops from the existing capture path while the match is live and crop is confirmed, at 1–5 fps (default 2 fps) as lossless PNGs on one bounded background worker. Each JSONL frame row shall contain the frame file name, game clock, session epoch, phase, capture age, crop rectangle, capture size and stale flag; each match manifest shall contain the install-keyed match hash using the existing match-ID HMAC when known or an explicitly marked session-epoch fallback (never raw match ID), game build, resolution, DPI, capture profile, crop confirmation, read-only Dota minimap hero-icon/size settings, team side and ally/enemy hero IDs only, with unknown values null. Store only minimap crops under app data `lab/minimap-recordings/<match hash>/`; cap total storage at a configurable 5 GB default and frames per match at 150 MB, stop recording for the match and notify the player at a cap, count non-blocking full-queue drops in the manifest, exclude player names, account IDs, chat, audio and full-screen frames, never automatically delete recordings, and delete only on the player's explicit per-match action.

**Failure behavior:** Frames outside a fresh live confirmed-crop admission are ignored; a full queue drops without waiting and increments the match drop counter; a capacity hit stops recording for that match and reports the reason; deleting one match never removes another; unknown data stays null.

**AC-LAB-001:** Given Lab consent off and on, synthetic live/fresh/confirmed and ineligible frames, a full bounded queue, and total/per-match cap boundaries; when the player enables recording and eligible minimap frames arrive through the existing capture path; then only eligible minimap crops are written as PNG on the background worker with the specified JSONL and privacy-safe manifest, ineligible frames are ignored, queue overflow is non-blocking and counted, capacity stops the match with a notice, and only the chosen recording is deleted after user confirmation.

**Verification:** synthetic; procedures TP-16, UAT-15; status PASS.

**Elaboration:** [KOHBOR-LAB.md](../design/KOHBOR-LAB.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Use only the already admitted minimap crop and existing dependencies; do not add game automation, cloud transfer, labels, new capture sources or automatic retention cleanup.

#### LAB-002 — Lab-only scoreboard debug clips

**Scope:** extension · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_instruction / Owner decision in chat 2026-12-11 (DEC-LAB-DEBUG-CLIPS), relayed by the lead and recorded by an agent in DECISION-LOG.md

**Product needs:** PN-002 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER, CMP-VISION

Only in a build with the Lab feature, and only when both KOHBOR_LAB=1 and KOHBOR_LAB_DEBUG_CLIPS=1 are set at launch (off on every other start), Kohbor shall keep in memory the last 8 scoreboard crops (the reader's 620 x 730 grab) sampled while the scoreboard gate holds in a match, clear them on a new session epoch, and save a local debug clip of up to 10 frames (8 before and up to 2 after the trigger) as lossless numbered PNGs plus a clip.json on one bounded background worker when a scoreboard false-open suspect, an unconfirmed slot-score read, a roster state with abstained rows, or a panel flat-clause reject with 5 or 6 flat rows occurs. Clips are stored unredacted under app data `lab/lab-debug-clips/clip_NNNN/`, never uploaded, logged with the trigger, clip id, folder name and numbers only (no path), and limited to one clip in flight, 10 s between clips (30 s for flat rejects), 20 clips per session, 6/6/4/4 per trigger kind and 1,000,000,000 bytes in total; at the total cap saving stops for the session and no clip is deleted automatically.

**Failure behavior:** With either switch unset nothing is created; a busy worker or full queue skips the clip without waiting and counts it; a cap or write failure stops clips for the session with one warning; an unfinished clip folder is never reported as saved; unknown values are recorded as -1.

**AC-LAB-002:** Given synthetic scoreboard crops, both launch switches unset and set, a full worker queue, rate-limit and total-cap boundaries and a failing write; when a trigger condition occurs during a sampled session; then only with both switches set are the last crops and post frames written as numbered PNGs with a clip.json whose trigger fields equal the path-free saved log line, limits skip without blocking, the cap stops saving without deleting clips, and a failed write leaves no clip folder.

**Verification:** synthetic; procedures TP-18; status NOT_RUN.

**Elaboration:** [KOHBOR-LAB.md](../design/KOHBOR-LAB.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Use only the scoreboard crop already grabbed by the reader and existing dependencies; do not add a whole-frame grab, name masking, upload, telemetry, automatic deletion or a change to the reader's behaviour.

#### LAB-003 — Lab-only automatic UI evidence sets

**Scope:** extension · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_instruction / Owner instruction in chat 2026-12-20 (automatic debug screenshots on UI events; two-monitor and one-monitor cases designed separately; run id, evidence id and data model) and owner decision DEC-LAB-UI-EVIDENCE of 2026-12-20, recorded by an agent in DECISION-LOG.md

**Product needs:** PN-002 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER

Only in a build with the Lab feature, only while the Lab gate (KOHBOR_LAB=1) is on, and only while the Lab switch "เก็บภาพหลักฐานหน้าจออัตโนมัติ (Lab)" is on (off by default, saved per device, with a visible header chip while it is on), Kohbor shall save a local evidence set when one of these triggers occurs: a change of the match phase or of the draft screen; a change of the Idle Board headline; a change of the Live layout (idle, field arrangement, card form, pinned layout, too small); the control window coming to rest at a new size or on another monitor; the full-card popover opening; a change of the monitor topology; a lasting disagreement between the state the renderer reports and the state the host observed; a silent renderer; or the owner's manual capture by the Lab button. No trigger is time-based. A set shall contain, as lossless PNG files, the whole monitor that holds the visible Dota 2 window and the whole monitor that holds the Kohbor control window (one image when both are on the same monitor), and the control window's own rendered view, and one record that states the trigger, the capture instants and their skew, the monitor topology, the host-observed phase and freshness, the renderer-reported layout marked as reported, the window geometry, and every image or value that could not be obtained with a reason from a closed list. No other monitor and no other Kohbor window (overlays, HUD, timers, edge orb) is captured. Sets belong to a run that records the build's short revision and the executable's SHA-256, and carry ids that follow the grammar of the design. Sets are stored unredacted under app data `lab/ui-evidence/`, never uploaded, never logged with image content or a path, and never committed; an append-only hash-chained index lists them. Saving is limited per trigger kind, per run and in total (1,000,000,000 bytes); at a limit saving stops and nothing is deleted automatically. Evidence sets are diagnostic only and are never acceptance evidence of any class.

**Failure behavior:** With the build feature, the Lab gate or the saved switch off, nothing is created and nothing runs. An image that cannot be captured, or that is a single colour, is not written and is listed with its reason; the rest of the set is saved, and no empty, black or placeholder file stands in for it. A busy worker, a spacing rule or a limit skips the trigger without waiting and counts it. A write failure or a full disk removes the unfinished set, stops saving for the run and reports it once. A crash never invalidates sets saved earlier. A renderer report that is invalid is rejected; one that is stale or contradicts the host is stored as such and never presented as a host fact. Unknown values are null with the reason, never a default that looks like a measurement.

**AC-LAB-003:** Given the switch off and on, synthetic monitor topologies (two monitors with the windows split, one shared monitor, several monitors with both windows on one, no Dota window, Kohbor hidden), fake capture sources that succeed, fail, time out and return single-colour frames, an injected clock, small caps, simulated crash points, and valid, stale, invalid and contradicting renderer reports; when triggers occur; then only with the build feature, the Lab gate and the switch all on are sets written, each with exactly the image roles of its topology, every missing image listed with a reason and no file, ids matching the grammar and surviving renaming through the fields and hashes inside the files, spacing, rate and cap limits skipping or stopping without deleting anything, the index verifying up to every simulated crash point, host facts and renderer reports kept separate, no trigger driven by a timer, and the release build not containing the feature.

**Verification:** synthetic, native; procedures TP-19; status NOT_RUN.

**Elaboration:** [KOHBOR-LAB.md](../design/KOHBOR-LAB.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Capture only the two monitors and the control window's view named in the statement, with existing or spike-confirmed dependencies; do not add video, a timer trigger, redaction, upload, telemetry, automatic deletion, OCR or image comparison, a capture-host change, or any use of the images as acceptance evidence.

#### LAB-004 — Lab-only full match recorder

**Scope:** extension · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_instruction / Owner instruction and approval in chat 2026-12-23 (record everything of a played match and filter later; keep the match id on this PC to join the replay; record the run id and the Kohbor and Dota builds for querying), DEC-LAB-MATCH-RECORDER, and owner words in chat 2026-12-24 (keeping as much as possible does not mean keeping repeats or what the replay holds), DEC-LAB-RECORDING-NO-REPEATS, recorded by an agent in DECISION-LOG.md

**Product needs:** PN-002 · **Primary design:** CMP-RECORDER · **Design components:** CMP-RECORDER

Only in a build with the Lab feature, only while the Lab gate (KOHBOR_LAB=1) is on, and only while the Lab recorder switch is on (off by default, saved per device, with a visible header chip while it is on), Kohbor shall record each played game to local app data `lab/match-recorder/`: every admitted game-state payload with its wall-clock time, after removal of the authentication token, account identifiers, player names, chat text and wearables, and without what repeats or what the replay holds (the `previously` and `added` blocks and the minimap marks that are not heroes); and a header that names what was left out. The header and footer state the run id, the recording id, the Kohbor build (version, short revision, dirty state, executable SHA-256), the installed Dota build read from the game files at the start and the end of the recording, the drop count and the stop reason. The match id is kept. Recordings are never uploaded, never logged with content or a path, and never committed. Saving is limited per recording and in total; at a limit saving stops and nothing is deleted automatically. Recordings are diagnostic only and are never acceptance evidence of any class.

**Failure behavior:** With the build feature, the Lab gate or the switch off, nothing is created and nothing runs. Recording never delays the game-state intake: a full queue drops the payload and counts it. A missing footer means the recording ended for an unknown reason. A Dota build that cannot be read is stated as unavailable, and a change between start and end is stated; no remembered or default value is used. A write failure or a limit stops the recording and states why.

**AC-LAB-004:** Given the switch off and on, synthetic game-state payloads that carry a token, account identifiers, player names and chat at several depths, `previously` and `added` blocks and minimap marks of heroes and of other units, a temporary folder, small limits, a full queue, a missing and a changed Dota version file, and a recording that ends without a footer; when payloads are admitted; then only with the build feature, the Lab gate and the switch all on are recordings written, no removed value appears in any file, the `previously` and `added` blocks and the marks that are not heroes are absent and the header names them, the match id is kept, dropped payloads are counted, limits stop without deleting anything, the builds are stated or marked unavailable, and the release build does not contain the feature.

**Verification:** synthetic, native; procedures TP-21; status NOT_RUN.

**Elaboration:** [KOHBOR-LAB.md](../design/KOHBOR-LAB.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Record from the existing intake only; do not add upload, telemetry, automatic deletion, another GSI configuration, database work while the game runs, or any use of a recording as acceptance evidence. File and database layout follow the design.

### ONLINE

#### ONLINE-001 — Kohbor Online opt-in

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-DATA-EGRESS-20261211

**Product needs:** PN-021 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE

Upload to Kohbor's server shall start only after the signed-in user accepts Kohbor Online: an explicit, unticked choice that states what is uploaded, why, where it is stored, what never leaves and the recipient, and that can be revoked as easily as it was given. Signing in, buying a subscription or buying credits is not that consent. Declining leaves a signed-in account with packs and social only.

**Failure behavior:** Any upload before acceptance, a pre-ticked or bundled acceptance, or treating sign-in or a purchase as consent fails.

**AC-ONLINE-001:** Given a signed-in account that has not accepted Kohbor Online; when the app runs, including a match; then nothing is uploaded and online features show the off state; after acceptance, uploads start and the choice can be revoked in as few steps as it was given.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json), [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-020](../diagrams/source/DGM-020-consent-upload-gate.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ONLINE-002 — Facts only

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-DATA-EGRESS-20261211

**Product needs:** PN-021 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE

What leaves the PC shall be structured facts with their age. Never pixels or crops, replay files, names or Steam ids of other people, or chat. Facts derived from the in-game top-bar read may be uploaded once the DEC-TOPBAR-CV amendment is applied and the player has accepted Kohbor Online.

**Failure behavior:** An image, crop, replay file, other person's name or id, or chat text in an upload fails.

**AC-ONLINE-002:** Given an upload built from a live match with Kohbor Online accepted; when its content is inspected; then it holds only structured facts with age and none of the forbidden kinds.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json), [live-frame.schema.json](../../contracts/live-frame.schema.json), [match-digest.schema.json](../../contracts/match-digest.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-020](../diagrams/source/DGM-020-consent-upload-gate.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ONLINE-003 — Revocation

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-DATA-EGRESS-20261211

**Product needs:** PN-021 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE

Revoking Kohbor Online shall stop uploads at once, with a consent generation fence so late responses are discarded, and the user shall choose to keep or delete the stored history.

**Failure behavior:** An upload after revocation, a late response applied after revocation, or deleting or keeping history without the user's choice fails.

**AC-ONLINE-003:** Given an account with uploads in flight; when the user revokes Kohbor Online; then uploads stop at once, late responses are discarded and the user is asked to keep or delete the stored history.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json), [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-020](../diagrams/source/DGM-020-consent-upload-gate.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ONLINE-004 — Separate switches

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-MEMORY-DATA-USE-20261211

**Product needs:** PN-021 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE

Agent memory, voice audio to a server and help improve Kohbor shall each be a separate consent, off by default and never pre-ticked, naming purpose, fields and recipient. Voice audio to a server is not offered at first release. Buying a subscription or credits switches none of them on.

**Failure behavior:** A switch on by default, a switch turned on by sign-in or a purchase, or voice audio uploaded at first release fails.

**AC-ONLINE-004:** Given a new account that has accepted Kohbor Online and bought a subscription; when the three switches are read; then all are off, none was turned on by the purchase and the voice-audio switch is not offered.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json), [user-settings.schema.json](../../contracts/user-settings.schema.json)

**Diagram views:** [DGM-005](../diagrams/source/DGM-005-external-data-flow.mmd), [DGM-020](../diagrams/source/DGM-020-consent-upload-gate.mmd)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### ONLINE-005 — Age band and advertising

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-AGE-20261211

**Product needs:** PN-021 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE

The product shall keep only an age band and never a birth date, show no behavioural advertising to anyone, and build no feature aimed at minors. The minimum account age and the purchase age are set by a lawyer and are not stated here; no purchase flow is built or sold until the owner records both.

**Failure behavior:** A stored birth date, behavioural advertising, or a purchase flow built before the owner records the ages fails.

**AC-ONLINE-005:** Given an account created in any build; when stored data and advertising are inspected; then only an age band exists, no behavioural advertising appears, and no purchase flow exists before the ages are recorded.

**Verification:** synthetic, native; procedures TP-10, UAT-10; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### COUNSEL

#### COUNSEL-001 — Reflex and counsel

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-OFFLINE-LINE-20261211

**Product needs:** PN-007, PN-023 · **Primary design:** CMP-COUNSEL · **Design components:** CMP-COUNSEL

Reflex, a deterministic cue or fact computed on the PC from the player's own admitted state, a timer or a locally observed frame, shall run locally, free and offline and shall never be gated by an entitlement or balance, including critical warnings. Counsel, anything that recommends, ranks, predicts, explains, compares with history or uses a model, table or memory that Kohbor holds, shall be produced by the server and need the network and a signed-in account.

**Failure behavior:** A reflex cue that waits for the server or an entitlement, or counsel produced offline from stale server data and shown as current, fails.

**AC-COUNSEL-001:** Given a signed-in installation with no network during a match; when a reflex cue and a counsel request occur; then the reflex cue sounds on time and the counsel request shows unavailable with its reason.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### COUNSEL-002 — Honest counsel unavailability

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-OFFLINE-LINE-20261211

**Product needs:** PN-007, PN-023 · **Primary design:** CMP-COUNSEL · **Design components:** CMP-COUNSEL

When counsel is unavailable (offline, quota used, entitlement missing, service error) the product shall say so with the reason and shall never present a stale or weaker answer as the full one.

**Failure behavior:** A silent downgrade, a stale answer presented as current, or no reason shown fails.

**AC-COUNSEL-002:** Given counsel is requested while the server is unreachable or the quota is used; when the request runs; then an honest unavailable state with its reason is shown and no substitute answer is presented as the full one.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json), [error-catalog.json](../../contracts/error-catalog.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### COUNSEL-003 — Live advice access

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-LIVE-ADVICE-20261211

**Product needs:** PN-007, PN-023 · **Primary design:** CMP-COUNSEL · **Design components:** CMP-COUNSEL

Non-LLM live advice is counsel: every signed-in account shall have a fair-use free quota, subscribers shall be unlimited and personalised, and it shall cost no credits. Quota size and fair-use limits are owner numbers and are not stated here.

**Failure behavior:** Charging credits for it, gating the free quota on a subscription, or any hidden cap fails.

**AC-COUNSEL-003:** Given a free account and a subscriber; when each requests live advice; then the free account is served within its published quota and the subscriber is served without a quota, neither is charged credits.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### AGENT

#### AGENT-001 — Grounded minimal agent

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-LLM-VENDORS-20261211

**Product needs:** PN-022 · **Primary design:** CMP-COUNSEL · **Design components:** CMP-COUNSEL

An agent answer shall be produced by the server from structured digests and tool results; prompts shall carry no names, ids or account identifiers.

**Failure behavior:** A prompt carrying a name, id or account identifier, or an answer stating a value absent from its tool results, fails.

**AC-AGENT-001:** Given an agent turn for a signed-in account; when the prompt and answer are inspected; then the prompt holds only structured facts without identifiers and every stated value is grounded in tool results.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### AGENT-002 — Vendor preconditions

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-LLM-VENDORS-20261211

**Product needs:** PN-022 · **Primary design:** CMP-COUNSEL · **Design components:** CMP-COUNSEL

A model vendor shall be used only after the owner chooses it and its terms state: no training on Kohbor inputs or outputs; retention; processing region and sub-processors; a breach-notice term; the account held by the owner's entity. Every vendor is a listed recipient in the privacy notice. At most two vendors sit behind one gateway, with templates as the last fallback.

**Failure behavior:** A vendor used before the owner chooses it or without these terms, or an unlisted recipient, fails.

**AC-AGENT-002:** Given a model vendor proposed for use; when it is considered for the gateway; then it is used only if the owner chose it and every term is on record and listed in the privacy notice.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### AGENT-003 — Memory controls

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-MEMORY-DATA-USE-20261211

**Product needs:** PN-008, PN-022 · **Primary design:** CMP-COUNSEL · **Design components:** CMP-COUNSEL

With the memory switch off the agent shall work from the current match and question only. With it on: five tiers; only typed sources write; a model's proposal is stored only after the player confirms; every item has provenance; the player can view, edit, delete, export, pause, forget one match or forget all; a forget is durable and is not re-learned from old data; no message implies memory is lost to discourage cancelling; and the retention period after a lapse is stated in settings.

**Failure behavior:** A memory write with the switch off, an unconfirmed proposal stored, a forgotten item relearned, or a retention period not shown fails.

**AC-AGENT-003:** Given an account with the memory switch on; when the player forgets all and the agent later recomputes; then nothing forgotten reappears, and with the switch off nothing is written.

**Verification:** synthetic, native; procedures TP-07, UAT-08; status NOT_RUN.

**Open dependencies:** DEC-PRIVACY-LEGAL, DEC-RETENTION.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

#### AGENT-004 — Local-model connector

**Scope:** deferred · **Priority:** later · **Target milestone:** M7 · **Basis:** owner_decision / DEC-MON-LOCAL-LLM-20261211

**Product needs:** PN-022 · **Primary design:** CMP-COUNSEL · **Design components:** CMP-COUNSEL

For subscribers the server may produce a structured brief that the user's own local or own-key model words. It costs no credits, is rate-limited, is not available during a match until measured, needs the network, and ships no model weights or model process.

**Failure behavior:** Credits charged, use during a match before it is measured, offline use, or a bundled model fails.

**AC-AGENT-004:** Given a subscriber with a connected local model; when a brief is requested outside a match and during a match; then outside a match a rate-limited brief is returned at no credit cost; during a match it is unavailable until measured.

**Verification:** synthetic, native; procedures TP-08, UAT-07; status NOT_RUN.

**Elaboration:** [DECISION-LOG.md](../governance/DECISION-LOG.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md)

**Contracts:** [decisions.json](../../contracts/decisions.json)

**Implementation freedom:** Choose internal implementation after freezing interfaces; do not alter the stated behavior, permissions or evidence thresholds.

### MEASURE

#### MEASURE-001 — P-HEALTH product-health measurement: separate default-off consent

**Scope:** extension · **Priority:** extension · **Target milestone:** M5 · **Basis:** owner_decision / DEC-MEASURE-HEALTH-20261221

**Product needs:** PN-024 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE, CMP-PERFORMANCE

In the invite-only alpha (at most 20 invitees, no purchases) the app offers exactly one product-measurement purpose, `P-HEALTH` ("help find where the app breaks or runs slowly"), behind its own switch that is off by default. The switch is offered once after first sign-in and is always reachable from Settings; it is never pre-ticked, and sign-in, closing the screen, pressing another button, updating the app or buying anything does not grant it. Beside the switch the screen shows the purpose, the exact field list of MEASURE-002, why, where it is stored, what never leaves, the recipient (Kohbor's own Supabase project only), the retention and a link to the local sent-log. The text says in plain words that the hosting provider sees the sender's IP address when the app sends data and keeps it in its own logs for a period Kohbor does not control; a text that says only that no IP is stored is not allowed. Granting and revoking each take one click. Consent is stored locally and on the server per installation_id with the purpose, state, consent_version and time; a change of purpose, field, recipient, vendor category or retention raises consent_version and the purpose stays off until the player answers again. Declining leaves every feature working. P-USAGE, P-DETECT-FEEDBACK and P-DETECT-SAMPLES are not offered, built or sent; each needs its own owner approval and requirement. The switch is not shown to an invitee until the hosting provider's platform-log retention has been re-checked and recorded, and again after any plan change.

**Failure behavior:** Unknown, missing or corrupt consent, an older consent_version, or a retention check that is not recorded means the switch is not shown or the purpose stays off and nothing is sent. A declined or dismissed screen sends nothing and degrades no feature.

**AC-MEASURE-001:** Given a release build on a fresh install and an invitee account, with a synthetic network capture, a saved consent state and a recorded and an unrecorded retention check; when the screen is offered, dismissed, accepted and revoked, consent_version is raised, the app is updated and a purchase flow is exercised; then all measurement switches start off and no measurement request leaves the PC; dismissing, signing in, updating or purchasing grants nothing; only the P-HEALTH switch exists; the text names the hosting provider's view of the IP; an unrecorded retention check hides the switch; a raised consent_version turns the purpose off until it is asked again; every other feature works with the switch off; native evidence is one owner check of the screen in a release build.

**Verification:** synthetic, native; procedures TP-20; status NOT_RUN.

**Open dependencies:** DEC-RETENTION, DEC-PRIVACY-LEGAL.

**Elaboration:** [CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md](../governance/proposals/CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose screen layout, storage layout and the retention-check record. Keep one switch per purpose, off by default, never pre-ticked, the plain statement about the hosting provider, the consent_version rule and the single P-HEALTH purpose in the alpha.

#### MEASURE-002 — P-HEALTH closed event DTO and send gate

**Scope:** extension · **Priority:** extension · **Target milestone:** M5 · **Basis:** owner_decision / DEC-MEASURE-HEALTH-20261221

**Product needs:** PN-024 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE, CMP-PERFORMANCE

With P-HEALTH on, the app may send only events built from one closed, purpose-built projection (never a larger object serialised and then trimmed). The closed list is: crash code and module; reason codes for failures of GSI connection, detection and update; per-session median and p95 of app CPU percent, RAM in MB, frame time in ms and detection latency in ms; app version, Windows build, channel, GPU vendor and tier, RAM bucket and screen-size bucket. Every event also carries `event`, `time` (UTC, minute), `installation_id` and `consent_version`; it carries no account id and no Steam id. It never carries stack traces with paths, memory dumps, process lists, other apps' names, images, audio, game state, names or free text. Kohbor's own tables and functions store no IP and add none. Before any byte leaves: the switch is on and its consent_version is current; the payload was built from the closed projection; a closed-list validation passed (an unknown field drops the whole event); the game phase is not draft, pregame or live match (events queue locally and go after the match or when idle); and the network is up. Each sent payload is also written to a local sent-log that shows exactly the bytes sent. The local queue is bounded by a count and an age cap whose values are an implementation choice recorded before the first send; when it is full or too old the oldest events are dropped, not sent late. A send failure never blocks an audio or overlay path, shows no dialog, and uses bounded back-off. The event names and fields are added to `contracts/event-catalog.json` and `docs/data/*.json` by the integration owner in the implementing change.

**Failure behavior:** An unknown field, a missing consent, a stale consent_version, a forbidden game phase or a failed validation sends nothing and drops or holds the event. Offline means no retry on a critical-alert path and bounded back-off elsewhere. A queue at its bound drops the oldest event.

**AC-MEASURE-002:** Given a release build with P-HEALTH on, a synthetic receiving endpoint that records requests, synthetic crash, failure and performance inputs, a test payload with an extra field and an injected clock and game phase; when events are produced in each game phase, with the network down and up, and with the queue at its bound; then only the closed field list is sent and an extra field rejects the whole event; no event is sent in draft, pregame or live match and queued events go after the match or when idle; no stack path, process name, image, audio, game state, name or free text appears in any payload; the sent-log equals the bytes sent; a full or old queue drops the oldest; a failure never blocks audio or overlay and shows no dialog; native evidence is one owner check in a release build.

**Verification:** synthetic, native; procedures TP-20; status NOT_RUN.

**Open dependencies:** DEC-RETENTION, DEC-PRIVACY-LEGAL.

**Elaboration:** [CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md](../governance/proposals/CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the DTO type, queue storage and caps, back-off values and the sent-log format. Keep the closed projection, the whole-event drop on an unknown field, the phase gate and the sent-log that equals the bytes sent.

#### MEASURE-003 — P-HEALTH revoke, delete and installation id rotation

**Scope:** extension · **Priority:** extension · **Target milestone:** M5 · **Basis:** owner_decision / DEC-MEASURE-HEALTH-20261221

**Product needs:** PN-024 · **Primary design:** CMP-ONLINE · **Design components:** CMP-ONLINE, CMP-PERFORMANCE

Revoking P-HEALTH increments the consent generation before any new work, cancels queued and in-flight sends and discards late responses; sending stops within one event cycle. The revoke asks whether to keep or delete what was already sent. Choosing delete asks the server to delete that installation_id's rows for that purpose; the notice says that removal from aggregates already built is not promised and that backups follow the hosting provider's normal cycle. After a delete revoke the client rotates installation_id so later events cannot be joined to the deleted ones. The server stores these rows in tables separate from the audit log and the account tables, with no join key to the account; only the owner and the named deputy read them and every read is logged. No third-party analytics or telemetry SDK is used.

**Failure behavior:** A delete request that fails is shown to the player, nothing new is sent, and installation_id is not claimed rotated until it was. A late response after revoke changes nothing.

**AC-MEASURE-003:** Given a release build with P-HEALTH on, queued and in-flight synthetic sends, a synthetic server holding rows for one installation_id, and a failing delete; when the player revokes with keep, revokes with delete, and the delete request fails; then sending stops within one event cycle and late responses change nothing; with delete the server removes that installation_id's rows for P-HEALTH and the client rotates installation_id; with keep the rows stay; a failed delete is shown and the id is not reported rotated; the stored rows have no account id and no join key to the account tables; native evidence is one owner check in a release build.

**Verification:** synthetic, native; procedures TP-20; status NOT_RUN.

**Open dependencies:** DEC-RETENTION, DEC-PRIVACY-LEGAL.

**Elaboration:** [CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md](../governance/proposals/CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md), [SECURITY-PRIVACY.md](../security/SECURITY-PRIVACY.md), [DECISION-LOG.md](../governance/DECISION-LOG.md)

**Implementation freedom:** Choose the delete call shape and the rotation mechanism. Keep revoke-before-new-work, the keep-or-delete question, rotation after delete and the separation from account tables.

<!-- END GENERATED REQUIREMENTS -->

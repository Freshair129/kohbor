# Software Engineering Documentation Index

**Baseline 0.3.8 · Draft · index revised 2026-12-01 · application evidence NOT_RUN**

Start with PRD and SRS. Read the design, interface and verification documents for each implementation slice. Agent workflow is defined in root AGENTS.md and PROMPT.md and in [Agent Workflow](delivery/AGENT-WORKFLOW.md). To find who owns an area, what is decided and what is open there, read the [domain registry](domains/README.md) and the card of the domain you will touch (see "Domains" below).

This is the only index of documents. Every Markdown file in the tree is linked below or is an artefact of a domain card; `tools/validate_domains.py` fails the gate when one is missing.

Documents are grouped by topic cluster. Each table has the columns: **Type** (spec, design, review, proposal, plan, status, runbook, record, notes, registry, evidence, changelog); **Status / approval** (the document's own front matter, or "no front matter" where it has none; an agent review or agent decision is never owner approval); **Governs or elaborates** (the decision and requirement IDs it serves; the authority order in AGENTS.md is unchanged: decisions, PRD/SRS, contracts, code and tests, then cards); **Reader**.

## 0. Start here

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [PRD](product/PRD.md) | spec | draft 0.3.9, not approved | Problem, users, 19 product needs (PN-001..PN-017, PN-018, PN-019 provisional), outcomes, priorities and scope | Product, engineering, QA |
| [SRS](requirements/SRS.md) | spec | draft 0.3.8, not approved | Context, constraints and all 178 atomic software requirements (count from `contracts/requirements.json`, 2026-12-26) | Engineering, QA |
| [RTM](requirements/RTM.csv) | registry (generated) | generated from the requirement registry | Need → requirement → design → test → evidence linkage | Engineering, QA, reviewers |
| [Document Control](governance/DOCUMENT-CONTROL.md) | spec (process) | draft 0.3.8, not approved | Authority, baseline versions, review and change control (DEC-BASELINE) | All contributors |
| [Decision Log](governance/DECISION-LOG.md) | record | draft 0.3.23, not approved as a document; each entry states its own approval | Delegated choices, owner decisions as recorded, unresolved dependencies | Product, engineering |
| [Domain registry](domains/README.md) | registry | draft 0.2.3, not approved | Who owns which write areas, decisions and requirements; where each domain card is | Every agent, engineering lead |
| [README](../README.md) | notes | no front matter | Thai overview and reading order of the package | Everyone |
| [GUIDE-TH](../GUIDE-TH.md) | notes | no front matter | Thai guide to the documents | Owner, Thai readers |
| [AGENTS](../AGENTS.md) | spec (process) | owner-reserved | Instructions every agent follows; routing to this index and the domain cards | Every agent |
| [PROMPT](../PROMPT.md) | notes | no front matter | Prompt that started the implementation agent | Engineering lead |

## 1. Baseline architecture and quality

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Use Cases](product/USE-CASES.md) | spec | draft 0.3.6, not approved | End-to-end player actions, alternate/failure paths (OBS, UI and other rows that cite it) | Product, UX, QA |
| [Feature Catalog](product/FEATURE-CATALOG.md) | spec | draft 0.3.6, not approved | Capability inventory and algorithm elaborations (ALERT-001..007, VISION-001..004; missing-time heuristic) | Product, engineering |
| [SAD](design/SAD.md) | design | draft 0.3.7, not approved | System context, architectural views, quality allocation (CORE-001..005) | Architecture, engineering |
| [SDD](design/SDD.md) | design | draft 0.3.11, not approved | Component allocation, algorithms, state, concurrency and failure (most SRS rows) | Engineering |
| [DDD](design/DDD.md) | design | draft 0.3.7, not approved | Data definitions, provenance, ownership, persistence and erasure (DATA-001..006, MEM) | Engineering, privacy |
| [ICD](design/ICD.md) | design | draft 0.3.7, not approved | Interface boundaries, draft/frozen status and contract requirements | Integrating teams |
| [Security and Privacy](security/SECURITY-PRIVACY.md) | spec | draft 0.3.9, not approved | Admission, consent, data flow, authority and protection | Engineering, security/privacy |
| [NFR and Measurement](quality/NFR.md) | spec | draft 0.3.6, not approved | Quality budgets, reference environments and measurement definitions (QUALITY, OBS); RAM/CPU/GPU ceilings suspended until feature-complete under DEC-RESOURCE-BUDGET-DEFER-20261130 (measure only) | Engineering, QA |
| [Test Plan](quality/TEST-PLAN.md) | plan | draft 0.3.6, not approved | Verification strategy, test procedures, evidence and gates (all SRS rows) | QA, engineering |
| [UAT Plan](quality/UAT-PLAN.md) | plan | draft 0.3.6, not approved | Player tasks and acceptance decisions (all SRS rows) | Product owner, testers |
| [Native Evidence Pass Rules](quality/NATIVE-EVIDENCE-PASS-RULES.md) | procedure | draft, owner asked for it 2026-12-13, values not approved | Pass rules and procedures for the batched native session (orb, timing, click-through, window sizes, protected area) with each value cited or tagged PROPOSED (draft, owner asked for it 2026-12-13, values not approved; source: `F:\kohbor-coord\reports\2026-12-13-native-session-checklist.md` sha256 46cf02e1a63d) | Owner, engineering lead, QA |
| [Diagram index](diagrams/README.md) and [offline visual atlas](diagrams/INDEX.html) | registry (generated) | "Version 0.3.1 · Draft" in its body; generated by `tools/build_diagram_atlas.py`, no front matter | 19 controlled views (see "Diagram views" below) | Architecture, engineering, reviewers |

## 2. GSI and game-state data

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Game-State Intake Specification](design/GSI-INTAKE-SPEC.md) | spec | draft 0.3.6, not approved | M1 owned game configuration, loopback intake, admission, ownership, session and freshness clock (DEC-GSI-INTAKE; CORE-004, CORE-005, DATA-001..004) | Engineering, integrating teams |
| [Data Specification Files](data/README.md) | registry (reference data) | draft 0.1.0; written under the owner instruction of 2026-12-01, content not owner approved | The one home of the event and Dota 2 game-state (GSI) data specification: event catalog, GSI blocks, read paths, capture results and the rules for keeping the offline page, documents and code in step (open `data/spec-view.html` to read it) | Engineering, QA, product owner |
| [Recorded GSI Replay](operations/GSI-REPLAY.md) | runbook | no front matter | Local replay of a recorded GSI session into a temporary-data demo, with evidence limits (not the match-replay pipeline of section 7) | Developers, QA |
| [Voice DEMO kit](../demo/voice/README.md) | runbook | no front matter | DEMO-ONLY local kit (sidecars, config, scripts, smoke test) to show the voice feature on the owner's machine; weights stay outside git, licence/provenance of the Thai voice unconfirmed (VOICE-001..007, DEC-MODELS) | Owner, engineering |
| [Voice DEMO rehearsal script (Thai)](../demo/voice/DEMO-SCRIPT.md) | runbook | no front matter | Ten-step Thai rehearsal script for the voice demo and what to say when a part fails | Owner |

## 3. Events and audio

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Event and Audio Specification](design/EVENT-AUDIO-SPEC.md) | spec | draft 0.3.16; DEC-EVENT-AUDIO decided as proposed 2026-11-30 (agent decision accepted by the owner) | M2 canonical event catalog, health-danger rule, audio priority/preemption, outcome reasons, media decode checks and install contracts (DEC-EVENT-AUDIO, DEC-HEALTH-DANGER; MEDIA, ALERT-001/006/007/008) | Engineering, media, QA |
| [S3-5 Host Critical Warning Path](design/S3-5-HOST-CRITICAL-PATH.md) | design | draft 0.1.2, agent decision, not owner approved | Design and task breakdown of the host critical warning path (ALERT-001, ALERT-007, MEDIA-004..008, QUALITY-001) | Engineering, media |
| [S3-1 Windows Native Audio Spike](delivery/spikes/S3-1-AUDIO-SPIKE.md) | evidence (spike) | draft 0.1.0, not approved | Windows audio output library choice and what ran (silence only; QUALITY-001, MEDIA-005) | Engineering, media |
| [Kohbor Lab](design/KOHBOR-LAB.md) | design | draft 0.1.1, agent decision, not owner approved | Dev-only event-logic studio: signal inspector, bounded profile schema, replay sandbox, clip pairing, export, embedded-default precedence (LAB-001) | Engineering, UX, product owner |
| [Objective timers live evidence](delivery/evidence/objective-timers-live/README.md) | evidence | draft 0.1.0, not approved (owner-observed live record) | ALERT-008 and UI-015 live observations bound to receipt, source revision and executable hash | Engineering lead, QA |

## 4. Packs and media

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Media Package Specification](design/MEDIA-PACK-SPEC.md) | spec | draft 0.4.2, not approved | Media formats, trust, installation and playback lifecycle (ALERT, MEDIA; DEC-PACK-AUDIO-OPTIONAL-VISUAL, DEC-PACK-BANNER-ADDON) | Media, engineering, QA |
| [Package Format Review](design/PACKAGE-FORMAT-REVIEW.md) | review | draft 0.1.1, agent review, not approved | Whether a package needs its own file type, signature and encryption options | Engineering, product owner |
| [Third-party Data](governance/THIRD-PARTY-DATA.md) | record | draft 0.1.0, not approved | Data files copied into the repository and third-party models fetched outside it: origin, hash, use, authorisation and what is not established (item price table for the HUD net worth, bundled Match view game images, OpenThai Edge STT model licence notice) | Engineering, owner, rights |
| [Built-in announcer packs](../apps/desktop/src-tauri/resources/builtin-packs/README.md) | notes | no front matter | The three announcer packs shipped with the app, pinned by `manifest.json`; package files are not in git (DEC-BUILTIN-PACKS-20261130) | Engineering, release |
| [Lab sound effects](../apps/desktop/src-tauri/resources/lab-sfx/README.md) | notes | no front matter | Original non-voice lab effects compiled into the app, with hashes and use; origin is a rights question for the owner | Engineering, owner, rights |
| [Interface sounds (C6)](../apps/desktop/src-tauri/resources/interface-sfx/README.md) | notes | no front matter | The four short interface sounds of VOICE-006, with durations, hashes and how to regenerate or replace them | Engineering, owner |
| [Game dataset text and images](../apps/desktop/src-tauri/resources/gamedata/README.md) | notes | no front matter | Where `tools/gamedata` writes the per-build text and image bundle the Game Data pages read offline; not in git (DEC-GAME-ASSETS-20261129) | Engineering, release |

## 5. Risk, vision and observation

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Remaining System Design](design/REMAINING-SYSTEM-DESIGN.md) | design | draft 0.1.0, proposed, not approved; front matter notes known stale parts (resource budget, sprint numbering) | Agent design for Sprint 4 onward: capture, risk, account, store and entitlement, peer relay (DEC-RESOURCE-BUDGET) | Architecture, engineering |
| [S4 Observation Boundary](design/S4-OBSERVATION-BOUNDARY.md) | design | draft 0.1.0, agent decision, not owner approved | Sprint 4 no-hardware slice: capture admission, freshness, coverage and the enemy observation boundary (VISION-001..004, DATA-005, DATA-006) | Engineering, QA |
| [Risk Admission](design/RISK-ADMISSION-SPEC.md) | spec | draft 0.1.2; DEC-RISK-DETAIL decided 2026-11-30 (agent decision accepted by the owner; rules of 0.1.1 adopted as provisional defaults, gate B) | Missing-gank evidence gate, reappearance, death window, heading, ETA, cooldowns and the frozen synthetic fixtures in fixtures/risk-admission (DEC-RISK-DETAIL) | Engineering, QA, product owner |
| [Position Danger Signal](design/POSITION-DANGER-SIGNAL.md) | proposal | draft 0.1.0, agent proposal, not owner approved | An outnumbered-near-the-own-hero signal from the GSI minimap block, with the 2026-12-01 capture results and limits | Engineering, QA, product owner |
| [In-game top bar](design/TOPBAR-SPEC.md) | design | draft 0.1.0; owner-approved scope, design not reviewed | Per-slot life state, hero identity, ally ultimate dot and respawn number read from the in-game top bar, measured geometry, roster fields, data contract and planned tests (DEC-TOPBAR-CV; VISION-005) | Engineering, QA, Privacy |
| [Minimap Hero ID Spike](../tools/spikes/minimap-hero-id/README.md) | evidence (spike) | no front matter | Read-only installed-game hero-id feasibility notes and verification limits | Engineering, vision, QA |
| [Carry role tag generator](../tools/voice-role-tags/README.md) | runbook | no front matter | Builds the per-build static carry tag table for the voice 'carry' target from the owner's extracted hero scripts; draft rule is the owner's to confirm and every entry stays reviewed: false until then (DEC-VOICE-INTENTS-20261214) | Engineering |

## 6. Draft

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Draft Bar](design/DRAFT-BAR-SPEC.md) | spec | draft 1.4.1; owner approved the projection display changes only | MVP-2 slice 5: reading the top hero bar during the draft phases (mirror, hero identification, player colour, own-team lane role; player names specified but not built) and the per-slot roster; projection 1.3.0 (DEC-DRAFT-BAR revision 2, DEC-PICK-STATS; STATS-002, UI-010, UI-012, VISION-005) | Engineering, QA, Privacy |
| [Draft Column](design/DRAFT-COLUMN.md) | design | draft 0.1.1, agent design, not owner approved | One right-edge column with the pre-pick suggestions list, the after-pick card, v2 strike-out, consent, requests, cache, position groups and the view contract (DEC-PICK-STATS; UI-010, STATS-001..003) | Engineering, QA, Privacy |

## 7. Replay and Analytics

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Replay Pipeline](design/REPLAY-PIPELINE.md) | design | draft 0.1.0, not approved | Read-only replay intake, local library, pinned sidecar, Match Bundle validation and failure/privacy boundaries (DEC-REPLAY-AUTO-PARSE, DEC-REPLAY-AUTOFETCH, DEC-POSTGAME-BREAKDOWN; MEM-007, MEM-008) | Engineering, Lab, QA |
| [Replay engine provenance](design/REPLAY-ENGINE-PROVENANCE.md) | record | draft 0.1.0, not approved | Pinned sidecar source, build, hash, dependency licence inventory and rebuild procedure | Engineering, release review |
| [Post-game final cards: design brief](design/POSTGAME-FINAL-CARDS/DESIGN-BRIEF.md) | design | proposal, not owner-approved | Design proposal for the ten post-game final hero cards (view model and styles); design only | UI, engineering |
| [Post-game final cards: wireframes](design/POSTGAME-FINAL-CARDS/WIREFRAME.md) | design | proposal, not owner-approved | Wireframes and sizes for the post-game final hero cards; layout placeholders only, not fixtures | UI, engineering |
| [Analytics host API for W4](design/ANALYTICS-HOST-API.md) | design (implementation note) | draft 0.1.0, not approved | Host and renderer boundaries for Analytics data, actions and local replay workflows (UI-025, UI-026) | Engineering, Analytics, QA |
| [Analytics layout implementation notes](design/ANALYTICS-LAYOUT-IMPLEMENTATION.md) | notes | draft 0.1.0, not approved (the decision it implements is owner approved) | Implementation notes and evidence limits for the Analytics layout and shared hero-card display setting (DEC-ANALYTICS-LAYOUT; UI-021, UI-023..026) | Engineering, Analytics, reviewers |
| [Lane expectation and review slices](design/LANE-EXPECTATION.md) | design | draft 0.1.0, not approved (decision owner approved) | Lane score, expert-table expectation, verdict, local lane store, calibration and coach review (DEC-LANE-EXPECTATION, DEC-ANALYTICS-V2; UI-021, UI-022) | Engineering, Analytics, QA |
| [OpenDota hero benchmarks in Analytics compare](design/HERO-BENCHMARKS.md) | design (implementation note) | draft 0.2.0, not approved | Optional OpenDota hero benchmarks in the Analytics compare tab: switch, separate bracket opt-in, budget, hero-ID mapping, cache and unknown states (DEC-POSITIONING-20261125 item 2, DEC-BENCHMARKS-BRACKET-20261221, STATS-005) | Engineering, Analytics, Privacy, QA |
| [Minimap rune and Roshan overlay note](design/MINIMAP-RUNE-ROSHAN-OVERLAY.md) | notes | draft 0.1.0, not approved | Patch-labelled rune and Roshan map marks, timing, provenance and unknown states (UI-018; DEC-ROSHAN-PIT-SWITCH-20261125) | Engineering, Live, QA |
| [Own hero derived stats](design/DERIVED-STATS.md) | design (implementation note) | draft 0.1.0, not approved | Own-hero attributes and derived values from installed-game data: inputs, formulas, labels and limits | Engineering, UX |

## 8. UI and visual design

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [UX Specification](design/UX-SPEC.md) | spec | draft 0.3.15, not approved | Screens, state, interactions, layout and accessibility (UI and other rows that cite it) | UX, engineering, QA |
| [Visual Design Proposal](design/VISUAL-DESIGN-PROPOSAL.md) | proposal | draft 0.3.6; direction approved by the owner 2026-11-11 | DEC-VISUALS proposal: identity, tokens, Command Deck and overlay artboards (UI-001..006, UI-008) | UX, engineering, product owner |
| [Command Deck design notes](design/visuals/command-deck/DESIGN-NOTES.md) | notes | draft 0.1.0, not approved (owner selected Command Deck as UI core 2026-11-20; screen content unapproved) | Reasons behind the Command Deck HTML artboards (DEC-VISUALS proposal) | UX, engineering |
| [Command Deck current gap](design/visuals/command-deck/CURRENT-GAP.md) | notes | draft 0.1.0, agent draft, not approved (no DEC-VISUALS decision) | What the app builds today against each Command Deck board, weaknesses of the current UI with evidence, a proposed adoption order and what it does not decide | UX, engineering, product owner |
| [Audio and event-media UI notes](design/visuals/s3-audio-ui/DESIGN-NOTES.md) | notes | draft 0.1.0, not approved | Reasons behind the Sprint 3 overlay banner and audio panel artboards (proposal; DEC-VISUALS open) | UX, engineering |
| [kohbor-voice notes](../crates/kohbor-voice/NOTES.md) | notes | worker open questions, not approved | Open questions of the pure voice crate (turn state, PCM buffer, STT port; VOICE-003/004/005/007, DEC-VOICE-BUFFER) | Engineering |
| [Hero alias generator](../tools/voice-aliases/README.md) | runbook | no front matter | Builds the hero alias table for the voice intent matcher from the per-build hero list and the game's own text; every alias stays reviewed: false until the owner reviews it (DEC-VOICE-INTENTS-20261214) | Engineering |
| [kohbor-memory notes](../crates/kohbor-memory/NOTES.md) | notes | worker open questions, not approved | Open questions of the pure memory store (MEM-002/003) | Engineering |
| [kohbor-recorder notes](../crates/kohbor-recorder/NOTES.md) | notes | worker open questions, not approved | Open questions of the pure clip planner (OBS-002/003, S8-1; OBS work paused by the owner 2026-12-04) | Engineering |
| [kohbor-advice notes](../crates/kohbor-advice/NOTES.md) | notes | worker open questions, not approved | Open questions of the pure closed cloud projection (ADVICE-003) | Engineering |
| [S6 Overlay Slice](design/S6-OVERLAY-SLICE.md) | plan | draft 0.2.0, agent plan, not owner approved | In-game banner overlay window, placement, honest chip states and the no-game demo trigger (UI-001) | Engineering, UX, product owner |
| [Website prototype](../apps/website/README.md) | design | no front matter; agent design, not owner reviewed | Scroll-driven marketing page prototype with a 3D stage and a rendered film; how to run and deploy it, design decisions, copy sources, what was checked, open owner decisions (a public website is not in the PRD scope) | Product owner, UX |
| [Website hero images](../apps/website/assets/heroes/README.md) | notes | no front matter | The six hero portraits on the website hologram, copied from the bundled game-build 6989 icons (provenance in that folder) | Website |
| [Website map image](../apps/website/assets/map/README.md) | notes | no front matter | The 256×256 field image the website stage reads, traced from the bundled build-6989 map overview | Website |
| [Live page fit check](../apps/desktop/tests/fit/README.md) | runbook | no front matter | How to run the browser fit check of the Live page over the window sizes of DEC-LIVE-RESPONSIVE-20261216 (`live-fit.mjs`, dev mock with fixture heroes); synthetic evidence only, says nothing about the native window or a live match (UI-002, UI-017) | Engineering, QA |

## 9. Account, backend and commerce

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Account and Identity Review](design/ACCOUNT-IDENTITY-REVIEW.md) | review | draft 0.1.0, proposed, not a human or legal review | Sign-in, friend code, privacy (DEC-ACCOUNT-IDENTITY, DEC-GID-REUSE and related; ACCOUNT-001..010) | Engineering, product owner, privacy |
| [Account Registration UX](design/ACCOUNT-REGISTRATION-UX.md) | design | draft 0.1.0, not owner reviewed | First sign-in and account screens (app and website entry), with artboard `design/visuals/command-deck/register.html` | Product owner, UI |
| [Account Database Design](design/ACCOUNT-DATABASE-DESIGN.md) | design | draft 0.1.0, not owner reviewed, nothing applied | Broker schema against the account rules, proposed SQL delta, registration API, deletion test (DEC-DELETION-LEDGER; ACCOUNT-008) | Engineering, product owner, privacy |
| [Sharing Model Review](design/SHARING-MODEL-REVIEW.md) | review | draft 0.1.0, proposed | Share list, guests, same-match limits (DEC-SHARE-LIST, DEC-SIGNIN-OPTIONAL and related) | Engineering, product owner, privacy |
| [Backend Stack](design/BACKEND-STACK.md) | design | draft 0.1.1, proposed, provider facts unverified | Alpha/beta hosting stack (broker and relay on the owner's PC through a tunnel, Postgres-only Supabase, Pages front end), secrets, backups, home-PC risks and who creates what; base text by the codex-backend session (DEC-ACCOUNT-ORIGIN) | Owner, engineering, operations |
| [Store and Pack Delivery](design/STORE-PACK-DELIVERY.md) | design | draft 0.1.1, proposed; nothing built, hosted or priced | Catalog, entitlement, signed download, offline receipts and revocation, failure modes, alpha versus production, owner questions (open DEC-STORE-* decisions) | Architecture, engineering, product owner |
| [Local account broker](../services/kohbor-broker/README.md) | notes | no front matter | The local synthetic S2 broker slice: HTTP surface, what it stores and never stores | Engineering, privacy |
| [Supabase-only source](../supabase/README.md) | record | no front matter | Copy of the Supabase-only SQL that runs in the alpha project, checked by SHA-256 against the live migration list | Engineering, owner |

## 10. Release and delivery

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Software Development Plan](delivery/SDP.md) | plan | draft 0.3.7, not approved | Delivery dependencies, milestone readiness and completion | Engineering lead |
| [Sprint Roadmap](delivery/SPRINT-ROADMAP.md) | plan | draft 0.3.8, not approved | Sprint order, tasks, models and the backlog status table (the only task list) | Engineering lead, owner |
| [M0 Plan and Status](delivery/M0-PLAN.md) | status | draft 0.3.6, not approved | Frozen identity, scope matrix, toolchain lock, module map, local-core slice results and capture-spike procedure (DEC-NAME) | Engineering lead, owner |
| [M1 Status](delivery/M1-STATUS.md) | status | draft 0.3.7, not approved | Tauri host slice: containment, intake, runtime status, Overview UI; what ran | Engineering lead, owner |
| [Alpha launch: release, front end and back end](design/ALPHA-LAUNCH.md) | record | draft 0.1.0, not approved (agent record of owner statements) | Invite-gated alpha download, Supabase sign-in and Edge Function, release repository rules, conflicts to resolve (DEC-ALPHA-AUTH-DEVIATION, DEC-PRIVACY-LEGAL) | Product owner, engineering |
| [Local hang and crash evidence](design/HANG-CRASH-EVIDENCE.md) | design | draft 0.1.0, not approved (approach approved by the owner in chat 2026-12-24) | Local records of a frozen or crashed run: stages, watchdog, code addresses, simulation and limits | Engineering, testers |
| [In-app updater design](design/UPDATER.md) | design | draft 0.1.0, draft for owner review | Signed GitHub-release updater design: channel, key handling, states, privacy and release slices (DEC-UPDATE-ENDPOINT; UPDATE-001..004) | Engineering, release |
| [Windows update release runbook](operations/RELEASE-UPDATES.md) | runbook | draft 0.1.1, not approved | Owner steps to build, sign, verify and publish a Kohbor update: candidate build, latest.json, promotion check, publishing plan (UPDATE-004) | Product owner, release |
| [Operations and Release Runbook](operations/RUNBOOK.md) | runbook | draft 0.3.6, not approved; front matter notes its release section is stale | Installation, configuration, diagnostics, release and recovery (UPDATE-001..004) | Maintainers, operators |
| [Product release changelog](../CHANGELOG.md) | changelog | no front matter | What each Kohbor release adds, changes, fixes and leaves open; source of the GitHub release notes, the in-app update text and the website changelog page (not the documentation changelog of section 11) | Owner, release, testers |

## 11. Governance and process

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Agent Governance: delivery stages](delivery/AGENT-WORKFLOW.md) | spec (process) | draft 0.4.0, not approved | Roles, life of a task, briefs, delivery and build queue, claims and handover | Engineering lead, every agent |
| [Agent Routing](governance/AGENT-ROUTING.md) | spec (process) | draft 0.1.0, not approved | Stop gates, task type, size, model tier, risk, gates and escalation, sub-agent limits (proposed) | Every agent |
| [Terms, structure and documents](governance/DOC-STRUCTURE.md) | spec (process) | draft 0.1.0, not approved | One home per topic, required documents, ids, impact search, terms | Every agent |
| [Agent loops and enforcement](governance/AGENT-CONTROLS.md) | spec (process) | draft 0.1.0, not approved | How each loop stops; which rule a machine enforces today | Lead, owner |
| [Git policy](governance/GIT-POLICY.md) | spec (process) | draft 0.1.0, not approved | Branch, worktree, commit, pull request and merge; authority stays in AGENTS.md | Every writing agent |
| [Agent Workflow 0.3.9 sprint observations](governance/records/2026-12-26-agent-workflow-sprint-observations.md) | record | moved unchanged, no front matter | Cost rules and Sprint 0 to 3 observations | Engineering lead |
| [Agent Registry, Router and Enforcement](governance/AGENT-REGISTRY.md) | registry | draft 0.2.2, agent proposal, not approved | Profiles, roles, task routes with the owner-evidence level of each, domain policies, who is working now, and what is enforced and what is only reported (source: `AGENT-REGISTRY.json`) | Engineering lead, owner, every agent |
| [Agent Registry Design](governance/AGENT-REGISTRY-DESIGN.md) | design (process) | draft 0.2.1, agent design, not approved | Review of the first registry draft, the final design (registry schema, router, taxonomy, enforcement ladder) and the implementation plan P1 to P7 (P1 to P6 implemented) | Engineering lead, owner |
| [Glossary](governance/GLOSSARY.md) | notes | draft 0.2.0, not approved | Requirement, module, component, domain, crate, write area and claim, the primary-domain rule and the generated map | All contributors |
| [Progress Map](governance/PROGRESS-MAP.md) | notes (tool) | draft 0.5.0, agent tool, not human reviewed | Generator `tools/progress_map.py`: one offline HTML mind map of every area and its derived status, the status rules, sources and limits | Owner, engineering lead, every agent |
| [Progress Chase: Stage 1 wording](governance/proposals/PROGRESS-CHASE-STAGE1-PROPOSAL.md) | proposal | draft 0.1.1, agent proposal, not applied | Proposed wording for AGENT-WORKFLOW sections 6, 9.1 and 9.2 and the handoff template to use claim tags and the chase list (AGENTS.md and AGENT-WORKFLOW.md are owner-reserved) | Owner, engineering lead |
| [Design system decisions (agent draft)](governance/proposals/DESIGN-SYSTEM-DECISIONS-PROPOSAL.md) | proposal | draft 0.1.0, agent proposal, not applied | Design choices (Roshan mark, text floor, banner size, theme, tokens, hero card skin, icon tile rule) decided by the design agent under owner delegation; wording not yet read by the owner | Owner, frontend, docs agents |
| [Player card proposal](governance/proposals/PLAYER-CARD-PROPOSAL.md) | proposal | draft 0.1.0, agent proposal, not applied | Must-have player card: live card as a layer on the hero card, professional-player card blocked on data source and rights | Owner, lead, frontend |
| [CR proposal: orb microphone ring against UI-009 and an interface-sound class](governance/proposals/CR-VOICE-INGAME-ORB-AND-INTERFACE-SOUNDS-PROPOSAL.md) | proposal | draft 0.1.0, agent proposal, not applied | Options and costs for the two points of DEC-VOICE-INGAME-INTERACTION-20261216 that conflict with approved text: the orb ring against UI-009, and a sixth audio class in EVENT-AUDIO-SPEC section 4; recommends A2 and B1, leaves the choice to the owner | Owner, lead, governance |
| [CR proposal: deliver per-build game data from the owner's server](governance/proposals/CR-GAMEDATA-DELIVERY-PROPOSAL.md) | proposal | draft 0.1.0, agent proposal, not applied | Options and costs for loading per-build cooldown tables from the owner's Supabase with a bundled fallback, a gated daily publish and a signed manifest; answers open item 3 of DEC-GAME-DATASET-20261129 only if the owner accepts | Product owner, engineering |
| [CR record 2026-12-20: per-build game data delivered from the owner's server (UPDATE-006 new, UI-007 and DATA-006 amended), approved by the owner 2026-12-21 and applied (DEC-GAMEDATA-DELIVERY-20261220, DEC-GAMEDATA-TEXT-IMAGES-20261221)](governance/records/2026-12-20-cr-gamedata-delivery.md) | CR record | approved by the owner in chat 2026-12-21, applied; nothing built | Requirement and acceptance text, manifest shape, security entry, publish gate and open questions that carry out DEC-GAMEDATA-DELIVERY-20261220; no code, upload or key authorised | Owner, lead, governance |
| [CR record 2026-12-21: text and images of the Game Data page delivered from the owner's server (UPDATE-007 new, UI-025 and DATA-006 amended), approved by the owner 2026-12-21 and applied (DEC-GAMEDATA-TEXT-IMAGES-20261221)](governance/records/2026-12-21-cr-gamedata-text-images.md) | CR record | approved by the owner in chat 2026-12-21, applied; nothing built | Requirement and acceptance text, manifest file kinds, security lines, installer and publish rules, screen states, open questions and the state of every part of the game-data system; adds to the 2026-12-20 draft; no code, upload or key authorised | Owner, lead, governance |
| [CR draft 2026-12-22: Kohbor account sign-in for the desktop app (ACCOUNT-001, ACCOUNT-002, DEC-ACCOUNT-IDENTITY, DEC-REQUIRED-SIGNIN-GATE-20261216 clause 2)](governance/records/2026-12-22-cr-kohbor-account-login.md) | CR record | draft, design approved by the owner in chat 2026-12-22, record awaits the owner's read; nothing deployed | Before/after of the account records, security rules that come with password sign-in, residual risk, changed test expectation | Owner, lead, governance |
| [CR draft 2026-12-22: C6 interface sounds may be a short spoken word, the open cue stays a non-spoken sound of at most 0.25 s (VOICE-006, EVENT-AUDIO-SPEC section 4), owner chose the words 2026-12-22, wording awaits the owner's read](governance/records/2026-12-22-cr-c6-spoken-cues.md) | CR record | draft, not applied, not approved | Before/after wording of the VOICE-006 sentence and the C6 table row and paragraph; what stays unchanged; open points (level of speech cues, microphone after a cue, acoustic try-out); no requirement edited | Owner, lead, governance |
| [Decision record 2026-12-24: device list keeps the latest IP and country while reporting is on (DEC-DEVICE-LIST-20261224); not yet in decisions.json or PEER-009](governance/records/2026-12-24-dec-device-list.md) | decision record | decided by the owner 2026-12-24; register and PEER-009 entries not applied | What a reporting PC stores, purposes, limits, the rules it replaces in part and what is still to apply | Owner, lead, governance |
| [CR proposal: consented product measurement, four purposes, P-HEALTH first in an invite-only alpha](governance/proposals/CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md) | proposal | draft 0.1.0, agent proposal; P-HEALTH only approved by the owner 2026-12-21 (DEC-MEASURE-HEALTH-20261221), other purposes not approved; nothing applied | CR (options A/B/C; owner chose B) and consent spec for P-HEALTH, P-USAGE, P-DETECT-FEEDBACK and P-DETECT-SAMPLES, with owner direction and risk acceptance of 2026-12-20 and their coord sources; lawful basis, retention numbers, minimum age and breach-notice deadline stay open; not legal advice | Owner, governance |
| [Doc agent vs code agent tiered workflow](governance/proposals/DOC-CODE-WORKFLOW-PROPOSAL.md) | proposal | draft 0.1.0, agent proposal, not applied | Proposed tiers T0 to T3 for when a code change must carry a doc patch and who checks drift (AGENTS.md and AGENT-WORKFLOW.md are owner-reserved) | Owner, engineering lead |
| [Progress Chase on Windows (Thai)](operations/PROGRESS-CHASE-TH.md) | runbook | draft 0.1.0, not approved | Owner README: how to create the Task Scheduler job that refreshes the progress map and the chase list (the job is not created by an agent) | Owner |
| [Risk Register](governance/RISK-REGISTER.md) | record | draft 0.3.6, not approved | Delivery/technical uncertainty, mitigation and closure evidence | Product, engineering, QA |
| [Implementation Readiness](governance/IMPLEMENTATION-READINESS.md) | status | draft 0.3.6, not approved | Concrete remaining design work, safe starting points and evidence limits | Implementing agents, engineering, reviewers |
| [Documentation changelog](governance/CHANGELOG.md) | changelog | draft 0.1.0, not approved | What changed in the documentation baseline (not the product release changelog of section 10) | Reviewers |
| [ADR template](../templates/adr.md) | template | no front matter | Decision record template | Contributors |
| [Feature specification template](../templates/feature-spec.md) | template | no front matter | Feature specification template | Contributors |
| [Feature template](../templates/feature.md) | template | draft | Feature behaviour (proposed replacement of the specification template) | Contributors |
| [Design template](../templates/design.md) | template | draft | Feature design | Contributors |
| [Change request template](../templates/change-request.md) | template | draft | Change request and consent specification | Contributors |
| [RCA template](../templates/rca.md) | template | draft | Cause analysis written before a fix | Contributors |
| [Pull request template](../.github/pull_request_template.md) | template | draft | Required pull request fields | Contributors |
| [Issue template](../.github/ISSUE_TEMPLATE/task.md) | template | draft | Task or bug issue | Contributors |

## 12. Records and external records

### Records

Promoted owner records are copies of coordination-ledger files that hold owner words which a requirement, decision record or specification depends on. Each copy starts with a provenance line (coord path and sha256 of the original) and is not edited; the repository decision record governs where they differ. Rule: [DOCUMENT-CONTROL](governance/DOCUMENT-CONTROL.md) section 6.1. Promoted 2026-12-01 under the owner instruction to carry out item 4 of the docs structure audit.

| Record | Original | sha256 (first 12) |
| --- | --- | --- |
| [Owner approvals of the 2026-11-20 contracts](governance/records/2026-11-20-contract-approvals.md) | `coord:reports/2026-11-20-contract-approvals.md` | 536a82653d4d |
| [Owner decision text for the UI core (Command Deck)](governance/records/2026-11-20-dec-visuals-ui-core.md) | `coord:reports/2026-11-20-dec-visuals-ui-core.md` | ebeadc7a24eb |
| `coord:design/analytics-domain-20261210/approved-20261211/` | frozen design bundle the owner approved on 2026-12-11: `ANALYTICS-SPEC-20261211.md` (cbb04ee2b554), `ANALYTICS-SITEMAP-20261211.md` (cc4d6ef7889a), `analytics-wireframe-20261211.html` (ae21e7b5bc47), `DRAFT-CR-ANALYTICS-MATCH-PAGE.md` (c056286c3d4c); `SHA256SUMS.txt` lists full hashes; the wireframe uses seeded sample data; design only, no requirement wording | DECISION-LOG, decisions.json, UI-028 to UI-036 | DEC-ANALYTICS-PARITY-20261211 |
| `coord:reports/2026-12-10-analytics-replay-scope-cut-list.md` | agent report (26 rows); its direction is reversed by DEC-ANALYTICS-PARITY-20261211 for the owner's own matches and profile; rows about other players' data stay out | DECISION-LOG, decisions.json | DEC-ANALYTICS-PARITY-20261211 |
| [Owner decisions on the Governance set, 2026-12-26](governance/records/2026-12-26-governance-owner-decisions.md) | `coord:reports/2026-12-26-governance-owner-decisions.md` | b267361037fa |
| [Governance D-numbers and earlier owner words (part 2 of the same record)](governance/records/2026-12-26-governance-owner-decisions.md) | `coord:design/workflow-index-20261226/set/00-README-TH.md` | da8fef8c7e74 |
| [Change request: item suggestions](governance/records/2026-11-22-cr-item-suggestions.md) | `coord:reports/2026-11-22-cr-item-suggestions.md` | ad3984820033 |
| [Change request: counter picks](governance/records/2026-11-22-cr-counter-picks.md) | `coord:reports/2026-11-22-cr-counter-picks.md` | 4ecdd4c5ddc8 |
| [Change request: in-game top-bar CV (DEC-TOPBAR-CV)](governance/records/2026-11-22-cr-ingame-topbar-cv.md) | `coord:reports/2026-11-22-cr-ingame-topbar-cv.md` | b23f77390d19 |
| [Top-bar spec proposal approved 2026-11-23](governance/records/2026-11-22-topbar-spec-proposal.md) | `coord:reports/2026-11-22-topbar-spec-proposal.md` | ab810899bb6a |
| [M3 decisions by Fable 5.2 accepted by the owner (DEC-RISK-DETAIL)](governance/records/2026-11-30-fable-m3-decisions.md) | `coord:reports/2026-11-30-fable-m3-decisions.md` | bea078f6fb0c |
| [M4a demo subset, confirmed by the owner 2026-12-01 (DEC-M4A-DEMO-SUBSET-20261201)](governance/records/2026-12-01-m4a-demo-subset.md) | `coord:reports/2026-12-01-m4a-demo-subset-draft.md` | 9f5962325f1e |
| [Owner answer 2026-12-13: M4a evidence-match questions and native/live evidence definition (DEC-M4A-DEMO-SUBSET-20261201, DEC-NATIVE-EVIDENCE)](governance/records/2026-12-13-m4a-criteria-and-native-evidence.md) | `coord:reports/2026-12-13-decision-packet-m4a-and-native-evidence.th.md` | e5888184501a |
| [Owner confirmation 2026-12-13: M4a demo acceptance criteria, row by row (DEC-M4A-DEMO-SUBSET-20261201)](governance/records/2026-12-13-m4a-demo-acceptance-criteria.md) | `coord:reports/2026-12-01-m4a-demo-acceptance-criteria-draft.md` | b2f6ed879bb1 |
| [Owner answers 2026-12-13: critical-media readiness and DEC-VISUALS for the M4a demo](governance/records/2026-12-13-critical-media-and-visuals-answers.md) | `coord:reports/2026-12-13-owner-answers-critical-media-visuals.md` | 1e40e06df9ee |
| [Owner decision 2026-12-13: mixer apply timing log fields (DEC-MIXER-APPLY-LOG-20261213, MEDIA-009)](governance/records/2026-12-13-mixer-apply-log-fields.md) | `coord:reports/2026-12-13-owner-answer-mixer-log-fields.md` | 529fddee2f82 |
| [CR 2026-12-16: Live Idle Board (UI-002), owner accepted the 8 recommendations, wording awaits the owner's read](governance/records/2026-12-16-cr-live-idle-board.md) | `coord:design/live-idle-20261216/LIVE-IDLE-DESIGN.md` | bcad18107529 |
| [CR 2026-12-16: responsive Live page at several sizes with reduced cards (UI-002, UI-017), owner-approved design and wording](governance/records/2026-12-16-cr-live-responsive.md) | `coord:design/live-responsive-20261216/` | - |
| [CR draft 2026-12-16: header status chips while Dota 2 is closed (UI-002), awaiting the owner's read](governance/records/2026-12-16-cr-header-chips-dota-closed.md) | `coord:design/live-idle-20261216/LIVE-IDLE-DESIGN.md` | 05f45c720fd1 |
| [CR draft 2026-12-18: passive voice indicator (orb ring) and interface-sound audio class, owner answered "ตามที่แนะนำ", draft text awaits the owner's read (DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218)](governance/records/2026-12-18-cr-voice-orb-ring-and-interface-sound.md) | `docs/governance/proposals/CR-VOICE-INGAME-ORB-AND-INTERFACE-SOUNDS-PROPOSAL.md` and `coord:design/voice-ingame-interaction-20261216/SPEC.md` | - |
| [CR draft 2026-12-15: Analytics Performance tab (UI-037), owner-approved 2026-12-15](governance/records/2026-12-15-cr-analytics-performance-tab.md) | the owner's request relayed by the lead, 2026-12-15 (no coord source file) | - |
| [CR 2026-12-16: Analytics Builds, Lanes and Focus tabs (UI-038, UI-039, UI-040), owner-approved 2026-12-16](governance/records/2026-12-16-cr-analytics-focus-builds-lanes.md) | the owner's approval relayed by the lead, 2026-12-16 (draft at `coord:reports/2026-12-16-cr-analytics-focus-builds-lanes.md`) | - |
| [CR 2026-12-18: Analytics Profile views Matches, Heroes, Records and Activity (UI-041 to UI-044), owner-approved 2026-12-18](governance/records/2026-12-18-cr-analytics-profile-views.md) | the owner's approval relayed by the lead, 2026-12-18 (draft at `coord:reports/2026-12-18-cr-analytics-profile-views.md`) | - |
| [Slice plan draft 2026-12-20: orb ring (UI-045) and interface sound C6 (VOICE-006), awaiting the owner's read; no slice dispatched](governance/records/2026-12-20-slice-plan-voice-orb-ring-and-interface-sound.md) | `governance/records/2026-12-18-cr-voice-orb-ring-and-interface-sound.md` and `coord:design/voice-ingame-interaction-20261216/OWNER-DECISIONS.md` | - |
| [CR 2026-12-20: Analytics Profile views Overview, Trends and Breakdown (UI-046 to UI-048), owner-approved 2026-12-20](governance/records/2026-12-20-cr-analytics-profile-views-2.md) | the owner's approval relayed by the lead, 2026-12-20 (draft at `coord:reports/2026-12-20-cr-analytics-profile-views-2.md`) | - |
| [Record 2026-12-21: owner acceptance of nine build interpretations of the Analytics Profile views (PR 259, PR 272)](governance/records/2026-12-21-analytics-profile-interpretations.md) | the owner's words "ตามนี้ทั้งหมด" in chat with the lead, 2026-12-21 | - |
| [CR draft 2026-12-16: required sign-in gate (DEC-REQUIRED-SIGNIN-GATE-20261216), owner statements relayed, text awaiting the owner's read](governance/records/2026-12-16-cr-required-signin-gate.md) | the owner's statements relayed by the lead, 2026-12-16 (no coord source file); plan `coord:reports/2026-12-15-required-signin-build-plan.md` | - |
| [Packs page redesign decisions](governance/records/2026-11-20-packs-page-redesign-decisions.md) | `coord:design/packs-page-redesign-20261120/DECISIONS.md` | 7c7e459a1322 |
| [Packs browse decisions](governance/records/2026-11-20-packs-browse-decisions.md) | `coord:design/packs-browse-20261120/DECISIONS.md` | 6010d65ffbae |
| [GoVibe reference owner decisions](governance/records/2026-11-20-govibe-ref-owner-decisions.md) | `coord:design/govibe-ref/OWNER-DECISIONS.md` | a2e815911d7f |
| [Voice assistant owner decisions](governance/records/2026-11-20-voice-assistant-owner-decisions.md) | `coord:design/voice-assistant-20261120/OWNER-DECISIONS.md` | 3742dadc3ca9 |
| [Owner approval of the Analytics parity design, 2026-12-11 (DEC-ANALYTICS-PARITY-20261211)](governance/records/2026-12-11-analytics-parity-owner-approval.md) | `coord:design/analytics-domain-20261210/OWNER-APPROVAL-20261211.md` | 51fde7fc1868 |
| [Owner answers on keys, panels, jungle section and Performance tab, 2026-12-11 (DEC-ANALYTICS-PARITY-20261211)](governance/records/2026-12-11-analytics-parity-owner-answers.md) | `coord:reports/2026-12-11-analytics-parity-owner-answers.md` | 5ce897874092 |
| [Owner confirmation of the requirement wording UI-028 to UI-036, 2026-12-11 (DEC-ANALYTICS-PARITY-20261211)](governance/records/2026-12-11-analytics-parity-owner-confirmation.md) | `coord:design/analytics-domain-20261210/OWNER-APPROVAL-20261211.md` (section 9) | 78fa009bb790 |

### External records

Coordination-ledger files are outside the repository. They are named here by the logical root `coord:` (the ledger folder; see the [domain registry](domains/README.md)). Only files that the repository cites, or that the docs structure audit of 2026-12-01 identified as holding owner decisions or as governing repository work, are listed. A coord file is not evidence of approval by itself: the status column repeats what the audit or the citing record says, and the repository record (DECISION-LOG, `contracts/decisions.json`) governs once a decision is transcribed.

| Coord path | Status (as recorded) | Cited by / relevance | Serves |
| --- | --- | --- | --- |
| `coord:claims/`, `coord:registry/branches.json` | ledger | AGENTS.md, governance card state | Claims, branches, worktrees and private copies |
| `coord:reports/2026-11-22-cr-ingame-topbar-cv.md` | owner-approved change request | DECISION-LOG, decisions.json, TOPBAR-SPEC | DEC-TOPBAR-CV |
| `coord:reports/2026-11-22-topbar-spec-proposal.md` | proposal, applied as TOPBAR-SPEC | DECISION-LOG, decisions.json, TOPBAR-SPEC, `topbar_cv.rs` | DEC-TOPBAR-CV |
| `coord:runs/topbar-20261122/` | run evidence | TOPBAR-SPEC, `topbar_cv.rs` | DEC-TOPBAR-CV |
| `coord:reports/2026-11-22-cr-counter-picks.md` | owner-approved CR per DECISION-LOG; file header still says DRAFT; not cited by path | DECISION-LOG DEC-PICK-STATS revision 3 names it without a path | DEC-PICK-STATS |
| `coord:design/draft-counters-20261122/COUNTER-TABLE-REVIEW.th.md` | owner approval of the 7.42 counter table; not cited by path | DEC-PICK-STATS revision 3 mentions the approval | DEC-PICK-STATS |
| `coord:reports/2026-11-22-cr-item-suggestions.md` | header says owner approved 2026-11-22; DEC-ITEM-SUGGEST exists in contracts/decisions.json and the repo copy is linked at line 173; PN-017, STATS-004 and UI-014 are not yet in the requirements | requirement ids for the item suggestion need the integration owner | none yet |
| `coord:reports/2026-11-20-cr-ingame-orb-and-pick-card.md` | owner-approved CR | DECISION-LOG | CR-ORB-PICK (DEC-EDGE-ORB, DEC-PICK-STATS) |
| `coord:reports/2026-11-21-cr-orb-mixer.md` | owner-approved CR | decisions.json | DEC-EDGE-ORB, DEC-PICK-STATS |
| `coord:reports/2026-11-20-voice-variants-schema-proposal.md` | owner-approved proposal | decisions.json | DEC-VOICE-VARIANTS |
| `coord:reports/2026-11-20-voice-variants-plan.md` | plan | decisions.json | DEC-VOICE-VARIANTS |
| `coord:reports/2026-11-30-fable-m3-decisions.md` | agent decisions accepted by the owner 2026-11-30 | DECISION-LOG, decisions.json, RISK-ADMISSION-SPEC | DEC-EVENT-AUDIO, DEC-RISK-DETAIL, DEC-CRITICAL-MEDIA, DEC-SESSION-MONITOR |
| `coord:reports/2026-11-30-m3-gaps-m4a-checklist.md` | governs M3 close and M4a gating per the owner's 2026-11-30 instruction; not cited | SPRINT-ROADMAP and SDP do not reference it yet | M3 / M4a |
| `coord:reports/2026-11-23-replay-integration-design.md` | design report cited by a decision | DECISION-LOG, decisions.json | DEC-REPLAY-INTEGRATION |
| `coord:reports/2026-11-23-coach-analytics-design.md` | design report cited by a decision | DECISION-LOG, decisions.json | DEC-COACH-REVIEW |
| `coord:reports/2026-11-25-positioning-decisions-and-rights-inventory.md` | owner decision record | DECISION-LOG, decisions.json | DEC-POSITIONING-20261125 |
| `coord:reports/2026-11-25-ux-pipeline-review.md` | agent review | SPRINT-ROADMAP (by name, no path) | UX pipeline |
| `coord:reports/2026-11-22-cr-show-app-hotkey.md` | CR (header DRAFT) | DECISION-LOG | DEC-SHOW-APP-HOTKEY |
| `coord:reports/2026-11-24-production-checklist.md` | living release checklist; not cited | none | release |
| `coord:reports/2026-11-20-dec-visuals-ui-core.md` | owner decision text ("Command Deck", 2026-11-20) drafted for decisions.json; not transcribed (DEC-VISUALS still open); not cited | none; owner decision needed | DEC-VISUALS |
| `coord:reports/2026-11-20-contract-approvals.md` | owner verbatim approval of the P4 and P5 contracts; not cited | none; owner decision needed | contracts |
| `coord:design/design-system-compare-20261120/` | basis of the 2026-11-20 Command Deck choice; not cited | none | DEC-VISUALS |
| `coord:design/govibe-ref/OWNER-DECISIONS.md` | owner accepted 3 recommendations 2026-11-20; not cited | `tokens.govibe.css` in docs/design/visuals | DEC-VISUALS |
| `coord:design/packs-page-redesign-20261120/DECISIONS.md` | owner answers D1-D17; not cited | Packs page built from it | packs UI |
| `coord:design/packs-browse-20261120/OWNER-DECISIONS.md` | owner "Accept all 5"; not cited | none | packs UI |
| `coord:design/voice-assistant-20261120/OWNER-DECISIONS.md` | owner accepted 4 recommendations; no DEC id; not cited | none | voice assistant |
| `coord:design/store-20261124/` | proposal; defines DEC-STORE-WALLET-CREDITS (not in the repository); not cited | DECISION-LOG Store front-end amendment (no path) | DEC-COMMERCE-INTENT |
| `coord:design/ai-providers-20261124/` | proposal behind DEC-AI-PROVIDERS; defines `DEC-AI-*` ids not in the repository; not cited | none | DEC-AI-PROVIDERS |
| `coord:design/live-cards-20261124/` | harness and shots for the owner's Live centre amendment 2026-11-24; not cited | none | Live centre |
| `coord:design/analytics-layout-20261125/` | design source | DECISION-LOG, decisions.json, ANALYTICS-LAYOUT-IMPLEMENTATION | DEC-ANALYTICS-LAYOUT |
| `coord:design/analytics-v2-20261125/` | design source | DECISION-LOG, decisions.json | DEC-ANALYTICS-V2 |
| `coord:design/lane-expectation-20261125/` | design source | DECISION-LOG, decisions.json | DEC-LANE-EXPECTATION |
| `coord:design/competitive-20261125/` | design source | decisions.json | DEC-POSITIONING-20261125 |
| `coord:design/match-summary-cr-20261126/` | design source | DECISION-LOG, decisions.json | DEC-MATCH-SUMMARY |
| `coord:design/postgame-redesign-20261127/` | design source | DECISION-LOG, decisions.json | DEC-POSTGAME-BREAKDOWN |
| `coord:design/replay-autofetch-20261127/` | design source | decisions.json | DEC-REPLAY-AUTOFETCH |
| `coord:design/multi-pack-20261125/` | design source | DECISION-LOG, decisions.json | DEC-MULTI-PACK |
| `coord:design/overview-20261123/` | design source | DECISION-LOG, decisions.json, `overview.css` | DEC-OVERVIEW |
| `coord:design/live-second-monitor-20261122/` | design source | decisions.json | DEC-LIVE-SECOND-MONITOR |
| `coord:design/banner-critical-stack-20261123/` | mock for the owner's review | DECISION-LOG (critical warning under an active banner, 2026-11-23) | critical banner |
| `coord:design/game-data-20261129/` | design and build plan | DECISION-LOG, `rules.json` | DEC-GAME-DATA-20261129 |
| `coord:design/game-data-pipeline-20261129/` | design | DECISION-LOG, `supabase/sql/20261129200000_game_dataset.sql` | DEC-GAME-PIPELINE-20261129 |
| `coord:design/draft-suggest-20261121/`, `coord:design/draft-column-v2-20261122/`, `coord:design/draft-card-v3-20261123/`, `coord:design/pick-card-20261120/` | design sources | DRAFT-COLUMN | DEC-PICK-STATS |
| `coord:design/edge-orb-20261120/` | design source | `orb.css` (code comment only) | DEC-EDGE-ORB |
| `coord:design/website-20261121/` | design prototype | apps/website README | website (not in PRD scope) |

## 13. Archive

| Document | Type | Status / approval | Governs or elaborates | Reader |
| --- | --- | --- | --- | --- |
| [Post-match Replay preview](archive/POST-MATCH-REPLAY-PREVIEW.md) | design | historical 0.1.0: the UI it describes was removed on 2026-11-28 on the owner's instruction | Nothing (historical context: former Lab import format, offline replay controls and post-match admission; the current replay intake is in REPLAY-PIPELINE) | Engineering, UX, QA |

## Domains

[Domain registry](domains/README.md): who owns which write areas, which decisions and requirements belong to them, and where the domain card is. A card is a map, not evidence: the authority order is unchanged (decisions, PRD/SRS, contracts, code and tests, then the card). Work in progress is tracked outside the repository in the coordination ledger described in the registry.

## Diagram views

[Diagram index](diagrams/README.md) and [offline visual atlas](diagrams/INDEX.html) contain 19 controlled views: context, containers, deployment, data flow, ERD, sequence, state and user/release flows. Each has an editable Mermaid source, generated SVG, governing document, requirement IDs and limitations.

## Supporting artifacts

The [structured requirement registry](../contracts/requirements.json) and [product-needs registry](../contracts/product-needs.json) represent the same baseline as PRD/SRS. They support generation and checks. [Schemas](../contracts/), [fixtures](../fixtures/), [acceptance designs](../acceptance/scenarios.feature) and the [evidence template](../acceptance/evidence-template.json) support implementation and verification; none records a successful new-app execution.

## Traceability and current gaps

RTM has one row per software requirement, including upstream need IDs and downstream component IDs, design/contract references, acceptance scenario and test/UAT procedure IDs. The implementation column is filled slice by slice from `implementation_refs` in the requirement registry (not every requirement has code yet). The evidence column stays empty until a receipt bound to an exact revision and artifact hash exists. Filter by either need, component or test to trace backward as well as forward.

The [decision log](governance/DECISION-LOG.md) and [maturity table](governance/DOCUMENT-CONTROL.md) state where protocol, UX, model or operational detail is not yet ready. Document structure makes those gaps visible; it does not resolve them by itself.

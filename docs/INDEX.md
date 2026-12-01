# Software Engineering Documentation Index

**Baseline 0.3.8 · Draft · index revised 2026-11-24 · application evidence NOT_RUN**

Start with PRD and SRS. Read the design, interface and verification documents for each implementation slice. Agent workflow is defined in root AGENTS.md and PROMPT.md and in [Agent Workflow](delivery/AGENT-WORKFLOW.md). To find who owns an area, what is decided and what is open there, read the [domain registry](domains/README.md) and the card of the domain you will touch (see "Domains" below).

This is the only index of documents. Every Markdown file in the tree, is linked below or is an artefact of a domain card; `tools/validate_domains.py` fails the gate when one is missing.

| Document | Engineering responsibility | Main reader |
| --- | --- | --- |
| [PRD](product/PRD.md) | Problem, users, 15 product needs, outcomes, priorities and scope | Product, engineering, QA |
| [Use Cases](product/USE-CASES.md) | End-to-end player actions, alternate/failure paths | Product, UX, QA |
| [Feature Catalog](product/FEATURE-CATALOG.md) | Capability inventory and existing algorithm elaborations | Product, engineering |
| [SRS](requirements/SRS.md) | Context, constraints and all 115 atomic software requirements | Engineering, QA |
| [RTM](requirements/RTM.csv) | Need → requirement → design → test → evidence linkage | Engineering, QA, reviewers |
| [SAD](design/SAD.md) | System context, architectural views, quality allocation | Architecture, engineering |
| [SDD](design/SDD.md) | Component allocation, algorithms, state, concurrency and failure | Engineering |
| [DDD](design/DDD.md) | Data definitions, provenance, ownership, persistence and erasure | Engineering, privacy |
| [ICD](design/ICD.md) | Interface boundaries, draft/frozen status and contract requirements | Integrating teams |
| [UX Specification](design/UX-SPEC.md) | Screens, state, interactions, layout and accessibility | UX, engineering, QA |
| [Game-State Intake Specification](design/GSI-INTAKE-SPEC.md) | M1 owned game configuration, loopback intake, admission, ownership, session and freshness clock | Engineering, integrating teams |
| [Event and Audio Specification](design/EVENT-AUDIO-SPEC.md) | M2 canonical event catalog, health-danger proposal, audio priority/preemption, outcome reasons, media decode checks and install contracts | Engineering, media, QA |
| [Visual Design Proposal](design/VISUAL-DESIGN-PROPOSAL.md) | DEC-VISUALS proposal: identity, tokens, Command Deck and overlay artboards | UX, engineering, product owner |
| [Website prototype](../apps/website/README.md) | Scroll-driven marketing page prototype with a 3D stage and a rendered film; how to run and deploy it, design decisions, copy sources, what was checked, open owner decisions (agent design, not owner reviewed; a public website is not in the PRD scope) | Product owner, UX |
| [Website hero images](../apps/website/assets/heroes/README.md) | The six hero portraits on the website hologram, copied from the bundled game-build 6989 icons (provenance in that folder) | Website |
| [Website map image](../apps/website/assets/map/README.md) | The 256×256 field image the website stage reads, traced from the bundled build-6989 map overview | Website |
| [Media Package Specification](design/MEDIA-PACK-SPEC.md) | Media formats, trust, installation and playback lifecycle | Media, engineering, QA |
| [S3-5 Host Critical Warning Path](design/S3-5-HOST-CRITICAL-PATH.md) | Design and task breakdown of the host critical warning path (agent decision, not owner approved) | Engineering, media |
| [S6 Overlay Slice](design/S6-OVERLAY-SLICE.md) | Plan of the in-game banner overlay window, placement, honest chip states and the no-game demo trigger (agent plan, not owner approved) | Engineering, UX, product owner |
| [Kohbor Lab](design/KOHBOR-LAB.md) | Design of the dev-only event-logic studio: signal inspector, bounded profile schema, replay sandbox, clip pairing, export, embedded-default precedence (agent proposal, not owner approved) | Engineering, UX, product owner |
| [Post-match Replay preview](design/POST-MATCH-REPLAY-PREVIEW.md) | Lab import format, offline replay controls, and post-match admission | Engineering, UX, QA |
| [Alpha launch](design/ALPHA-LAUNCH.md) | Invite-gated alpha download, Supabase sign-in and Edge Function, release repository rules, conflicts to resolve (agent record of owner statements) | Product owner, engineering |
| [In-app updater](design/UPDATER.md) | Signed GitHub-release updater design: channel, key handling, states, privacy and release slices | Engineering, release |
| [Release runbook for updates](operations/RELEASE-UPDATES.md) | Owner steps to build, sign, verify and publish a Kohbor update: candidate build, latest.json, promotion check, publishing plan | Product owner, release |
| [Derived stats](design/DERIVED-STATS.md) | Own-hero attributes and derived values from installed-game data: inputs, formulas, labels and limits | Engineering, UX |
| [Replay Pipeline](design/REPLAY-PIPELINE.md) | Read-only replay intake, local library, pinned sidecar, Match Bundle validation and failure/privacy boundaries | Engineering, Lab, QA |
| [Lane Expectation](design/LANE-EXPECTATION.md) | Lane score, expert-table expectation, verdict, local lane store, calibration and coach review (DEC-LANE-EXPECTATION) | Engineering, Analytics, QA |
| [Analytics Host API](design/ANALYTICS-HOST-API.md) | Host and renderer boundaries for Analytics data, actions and local replay workflows | Engineering, Analytics, QA |
| [Hero Benchmarks](design/HERO-BENCHMARKS.md) | Optional OpenDota hero benchmarks in the Analytics compare tab: switch, budget, hero-ID mapping, cache and unknown states (DEC-POSITIONING-20261125 item 2) | Engineering, Analytics, Privacy, QA |
| [Analytics Design Implementation](design/DESIGN-IMPLEMENTATION.md) | Implementation notes and evidence limits for the Analytics layout and shared hero-card display setting | Engineering, Analytics, reviewers |
| [Minimap Rune and Roshan Overlay](design/MINIMAP-RUNE-ROSHAN-OVERLAY.md) | Patch-labelled rune and Roshan map marks, timing, provenance and unknown states | Engineering, Live, QA |
| [Minimap Hero ID Spike](../tools/spikes/minimap-hero-id/README.md) | Read-only installed-game hero-id feasibility notes and verification limits | Engineering, vision, QA |
| [Replay Engine Provenance](design/REPLAY-ENGINE-PROVENANCE.md) | Pinned sidecar source, build, hash, dependency license inventory and rebuild procedure | Engineering, release review |
| [Package Format Review](design/PACKAGE-FORMAT-REVIEW.md) | Agent review: whether a package needs its own file type, signature and encryption options | Engineering, product owner |
| [S4 Observation Boundary](design/S4-OBSERVATION-BOUNDARY.md) | Sprint 4 no-hardware slice: capture admission, freshness, coverage and the enemy observation boundary (agent decision, not owner approved) | Engineering, QA |
| [Draft Bar](design/DRAFT-BAR-SPEC.md) | MVP-2 slice 5: reading the top hero bar during the draft phases (mirror, hero identification, player colour, own-team lane role; player names specified but not built) and the per-slot roster; projection 1.3.0 (owner approved the display changes under DEC-PICK-STATS and DEC-DRAFT-BAR revision 2) | Engineering, QA, Privacy |
| [In-game top bar](design/TOPBAR-SPEC.md) | DEC-TOPBAR-CV design: per-slot life state, hero identity, ally ultimate dot and respawn number read from the in-game top bar, measured geometry, roster fields, data contract and planned tests (agent design under an owner-approved scope, not reviewed) | Engineering, QA, Privacy |
| [Draft Column](design/DRAFT-COLUMN.md) | Build design for UI-010 and STATS-001..003: one right-edge column with the pre-pick suggestions list, the after-pick card, v2 strike-out, consent, requests, cache, position groups and the view contract (agent design, not owner approved) | Engineering, QA, Privacy |
| [Risk Admission](design/RISK-ADMISSION-SPEC.md) | DEC-RISK-DETAIL draft: missing-gank evidence gate, reappearance, death window, heading, ETA, cooldowns and the frozen synthetic fixtures in fixtures/risk-admission (agent draft, not owner approved) | Engineering, QA, product owner |
| [Position Danger Signal](design/POSITION-DANGER-SIGNAL.md) | Proposal: an outnumbered-near-the-own-hero signal from the GSI minimap block, with the 2026-12-01 capture results and limits (agent proposal, not owner approved) | Engineering, QA, product owner |
| [Data Specification Files](data/README.md) | The one home of the event and Dota 2 game-state (GSI) data specification: event catalog, GSI blocks, read paths, capture results and the rules for keeping the Artifact, documents and code in step | Engineering, QA, product owner |
| [Remaining System Design](design/REMAINING-SYSTEM-DESIGN.md) | Agent design for Sprint 4 onward: capture, risk, account, store and entitlement, peer relay (proposed) | Architecture, engineering |
| [Backend Stack](design/BACKEND-STACK.md) | Alpha/beta hosting stack (broker and relay on the owner's PC through a tunnel, Postgres-only Supabase, Pages front end), secrets, backups, home-PC risks and who creates what; base text by the codex-backend session (proposed, provider facts unverified) | Owner, engineering, operations |
| [Store and Pack Delivery](design/STORE-PACK-DELIVERY.md) | Agent design: catalog, entitlement, signed download, offline receipts and revocation, failure modes, alpha versus production, owner questions (proposed; nothing built, hosted or priced) | Architecture, engineering, product owner |
| [Account and Identity Review](design/ACCOUNT-IDENTITY-REVIEW.md) | Agent review behind DEC-ACCOUNT-IDENTITY and DEC-GID-REUSE: sign-in, friend code, privacy (proposed, not a human or legal review) | Engineering, product owner, privacy |
| [Account Registration UX](design/ACCOUNT-REGISTRATION-UX.md) | Agent design of the first sign-in and account screens (app and website entry), with artboard `design/visuals/command-deck/register.html` (draft, not owner reviewed) | Product owner, UI |
| [Account Database Design](design/ACCOUNT-DATABASE-DESIGN.md) | Agent review of the broker schema against the account rules, proposed SQL delta, registration API, deletion test (draft, not owner reviewed, nothing applied) | Engineering, product owner, privacy |
| [Sharing Model Review](design/SHARING-MODEL-REVIEW.md) | Agent review behind DEC-SHARE-LIST and DEC-SIGNIN-OPTIONAL: Share list, guests, same-match limits (proposed) | Engineering, product owner, privacy |
| [Command Deck design notes](design/visuals/command-deck/DESIGN-NOTES.md) | Reasons behind the Command Deck HTML artboards (proposal, DEC-VISUALS) | UX, engineering |
| [Audio and event-media UI notes](design/visuals/s3-audio-ui/DESIGN-NOTES.md) | Reasons behind the Sprint 3 overlay banner and audio panel artboards (proposal) | UX, engineering |
| [Security and Privacy](security/SECURITY-PRIVACY.md) | Admission, consent, data flow, authority and protection | Engineering, security/privacy |
| [NFR and Measurement](quality/NFR.md) | Quality budgets, reference environments and measurement definitions | Engineering, QA |
| [Test Plan](quality/TEST-PLAN.md) | Verification strategy, test procedures, evidence and gates | QA, engineering |
| [UAT Plan](quality/UAT-PLAN.md) | Player tasks and acceptance decisions | Product owner, testers |
| [Software Development Plan](delivery/SDP.md) | Delivery dependencies, milestone readiness and completion | Engineering lead |
| [Agent Workflow](delivery/AGENT-WORKFLOW.md) | Lead/worker roles, briefs, risk tiers, the acceptance gate, claims and handover | Engineering lead, every agent |
| [Sprint Roadmap](delivery/SPRINT-ROADMAP.md) | Sprint order, tasks, models and the backlog status table (the only task list) | Engineering lead, owner |
| [S3-1 Windows Native Audio Spike](delivery/S3-1-AUDIO-SPIKE.md) | Windows audio output library choice and what ran (silence only) | Engineering, media |
| [M1 Status](delivery/M1-STATUS.md) | Tauri host slice: containment, intake, runtime status, Overview UI; what ran | Engineering lead, owner |
| [M0 Plan and Status](delivery/M0-PLAN.md) | Frozen identity, scope matrix, toolchain lock, module map, local-core slice results and capture-spike procedure | Engineering lead, owner |
| [Operations Runbook](operations/RUNBOOK.md) | Installation, configuration, diagnostics, release and recovery | Maintainers, operators |
| [Recorded GSI Replay](operations/GSI-REPLAY.md) | Local replay of a recorded GSI session into a temporary-data demo, with evidence limits | Developers, QA |
| [Document Control](governance/DOCUMENT-CONTROL.md) | Authority, baseline versions, review and change control | All contributors |
| [Decision Log](governance/DECISION-LOG.md) | Delegated choices and unresolved dependencies | Product, engineering |
| [Third-party Data](governance/THIRD-PARTY-DATA.md) | Data files copied into the repository: origin, hash, use, authorisation and what is not established (item price table for the HUD net worth, bundled Match view game images) | Engineering, owner, rights |
| [Risk Register](governance/RISK-REGISTER.md) | Delivery/technical uncertainty, mitigation and closure evidence | Product, engineering, QA |
| [Implementation Readiness](governance/IMPLEMENTATION-READINESS.md) | Concrete remaining design work, safe starting points and evidence limits | Implementing agents, engineering, reviewers |
| [Agent Registry, Router and Enforcement](governance/AGENT-REGISTRY.md) | Profiles, roles, task routes with the owner-evidence level of each, domain policies, who is working now, and what is enforced and what is only reported (agent proposal; source: `AGENT-REGISTRY.json`) | Engineering lead, owner, every agent |
| [Agent Registry Design](governance/AGENT-REGISTRY-DESIGN.md) | Review of the first registry draft, the final design (registry schema, router, taxonomy, enforcement ladder) and the implementation plan P1 to P7 (P1 to P6 implemented) | Engineering lead, owner |
| [Progress Chase: Stage 1 wording](design/PROGRESS-CHASE-STAGE1-PROPOSAL.md) | Proposed wording for AGENT-WORKFLOW sections 6, 9.1 and 9.2 and the handoff template to use claim tags and the chase list; not applied (owner-reserved) | Owner, engineering lead |
| [Progress Chase on Windows (Thai)](operations/PROGRESS-CHASE-TH.md) | Owner README: how to create the Task Scheduler job that refreshes the progress map and the chase list (the job is not created by an agent) | Owner |
| [Progress Map](governance/PROGRESS-MAP.md) | Generator `tools/progress_map.py`: one offline HTML mind map of every area and its derived status, the status rules, sources and limits (agent tool, not human reviewed) | Owner, engineering lead, every agent |
| [Glossary](governance/GLOSSARY.md) | Requirement, module, component, domain, crate, write area and claim, the primary-domain rule and the generated map | All contributors |
| [Changelog](governance/CHANGELOG.md) | What changed in the documentation baseline | Reviewers |

## Domains

[Domain registry](domains/README.md): who owns which write areas, which decisions and requirements belong to them, and where the domain card is. A card is a map, not evidence: the authority order is unchanged (decisions, PRD/SRS, contracts, code and tests, then the card). Work in progress is tracked outside the repository in the coordination ledger described in the registry.

## Root files and templates

| File | Role |
| --- | --- |
| [README](../README.md) | Thai overview and reading order of the package |
| [GUIDE-TH](../GUIDE-TH.md) | Thai guide to the documents |
| [AGENTS](../AGENTS.md) | Instructions every agent follows; routing to this index and the domain cards |
| [PROMPT](../PROMPT.md) | Prompt that started the implementation agent |
| [ADR template](../templates/adr.md) | Decision record template |
| [Feature specification template](../templates/feature-spec.md) | Feature specification template |

## Diagram views

[Diagram index](diagrams/README.md) and [offline visual atlas](diagrams/INDEX.html) contain 19 controlled views: context, containers, deployment, data flow, ERD, sequence, state and user/release flows. Each has an editable Mermaid source, generated SVG, governing document, requirement IDs and limitations.

## Supporting artifacts

The [structured requirement registry](../contracts/requirements.json) and [product-needs registry](../contracts/product-needs.json) represent the same baseline as PRD/SRS. They support generation and checks. [Schemas](../contracts/), [fixtures](../fixtures/), [acceptance designs](../acceptance/scenarios.feature) and the [evidence template](../acceptance/evidence-template.json) support implementation and verification; none records a successful new-app execution.

## Traceability and current gaps

RTM has one row per software requirement, including upstream need IDs and downstream component IDs, design/contract references, acceptance scenario and test/UAT procedure IDs. The implementation column is filled slice by slice from `implementation_refs` in the requirement registry (not every requirement has code yet). The evidence column stays empty until a receipt bound to an exact revision and artifact hash exists. Filter by either need, component or test to trace backward as well as forward.

The [decision log](governance/DECISION-LOG.md) and [maturity table](governance/DOCUMENT-CONTROL.md) state where protocol, UX, model or operational detail is not yet ready. Document structure makes those gaps visible; it does not resolve them by itself.

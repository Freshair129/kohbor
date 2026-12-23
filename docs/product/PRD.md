---
title: "Product Requirements Document"
doc_id: "PRD"
status: draft
version: "0.3.10"
updated: "2026-12-21"
owner_role: "Product owner"
baseline: "DEC-BASELINE"
approval_status: "Not approved"
---

# Product Requirements Document (PRD)

## 1. Purpose and product problem

Create **Kohbor / เกาะเบาะ**, a Windows companion for Dota 2: permitted observations, timely audio cues, local questions, evidence review and optional coordination with consenting teammates.

For a signed-in account Kohbor also provides server-produced analytics and counsel, under the consent and entitlement rules below.

Match attention is limited. Players need useful information without constant panel switching or intrusive narration. Stale information, false reassurance, gameplay interruption and unconsented context sharing undermine that value.

The intended value is better awareness, less interface effort and control over data, audio and recording. This hypothesis has no demonstrated win-rate effect or validated market-size, adoption, revenue or willingness-to-pay targets.

This PRD defines **why, for whom, what and priority**. The [SRS](../requirements/SRS.md) and registry define verifiable behavior; architecture, contracts and test plans define implementation and verification. No formal documentation-standard certification is claimed.

## 2. Stakeholders and responsibilities

| Stakeholder | Need or responsibility |
| --- | --- |
| Local player | Useful cues, honest states, local startup and control over interruption |
| Consenting teammate | Deliberate, limited sharing within the correct room/match/team |
| Returning player | Evidence-supported history and a reliable way to forget derived memory, including memory kept on Kohbor's server |
| Account holder | One Kohbor account for the whole app; control over what is uploaded; social and paid capabilities independent of local gameplay |
| Media user/content owner | Verified event playback, local clips and authorized assets |
| Product owner | Decide scope, commercial policy, privacy changes and release acceptance |
| Engineering and validation owners | Implement contracts, report evidence and expose unresolved dependencies |

The owner selected the product name Kohbor / เกาะเบาะ. The agent develops its original visual identity and freezes the delegated technical identifiers while preserving behavior, data permissions, thresholds and scope.

## 3. Goals and user needs

Stable need IDs map to SRS requirements within their approved scope. **contracts/requirements.json** retains the detailed requirement text.

| Need ID | User need and intended outcome | Requirement mapping |
| --- | --- | --- |
| PN-001 | Start and keep using available local functions offline after signing in once; configure game integration without damaging unrelated settings. | CORE-001, CORE-003, CORE-004, CORE-005, ACCOUNT-005, ACCOUNT-006 |
| PN-002 | Know which own-player and visible-enemy facts are current, supported and attributable; distinguish unknown from a real zero. | DATA-001, DATA-002, DATA-003, DATA-004, DATA-005, DATA-006, DATA-007, VISION-001, VISION-002, VISION-003, LAB-001, QUALITY-004, VISION-005, LAB-002, LAB-003, LAB-004 |
| PN-003 | Receive justified urgent warnings and corrections without cloud or renderer delays; avoid repeated or unsupported audio. | ALERT-001, ALERT-002, ALERT-003, ALERT-004, ALERT-005, ALERT-006, ALERT-007, QUALITY-001, QUALITY-005, VISION-005 |
| PN-004 | Hear and see consistent event media from the selected verified pack, with clear installation and activation status. | MEDIA-001, MEDIA-002, MEDIA-003, MEDIA-004, MEDIA-005, MEDIA-006, MEDIA-007, MEDIA-008 |
| PN-005 | Read the match field and passive overlay at a glance (including from peripheral vision on a second-screen session monitor), inspect by choice and navigate accessibly without disrupting gameplay or performance. | UI-001, UI-002, UI-003, UI-004, UI-005, UI-006, UI-008, CORE-002, QUALITY-002, QUALITY-003, ALERT-008, UI-015, UI-016, UI-017, UI-018, UI-019, UI-027 |
| PN-006 | Hold a remappable key to ask a private local voice question; understand preparation/failure and yield to urgent audio. Voice audio never leaves the PC. | VOICE-001, VOICE-002, VOICE-003, VOICE-004, VOICE-005, VOICE-006, VOICE-007, UI-045, QUALITY-006, QUALITY-007 |
| PN-007 | Request useful advice, from the local backend or, for a signed-in account, from Kohbor's server, while separately controlling what context may leave the PC. | ADVICE-001, ADVICE-002, ADVICE-003, ADVICE-004, COUNSEL-001, COUNSEL-002, COUNSEL-003 |
| PN-008 | Review supported evidence and concise summaries, then clear derived memory, local or on the server, without silently deleting separate history. | MEM-001, MEM-002, MEM-003, MEM-004, MEM-005, MEM-006, UI-020, UI-021, UI-022, UI-023, UI-024, UI-025, UI-026, MEM-007, MEM-008, STATS-005, AGENT-003, UI-028, UI-029, UI-030, UI-031, UI-032, UI-033, UI-034, UI-035, UI-036, UI-037, UI-038, UI-039, UI-040, UI-041, UI-042, UI-043, UI-044, UI-046, UI-047, UI-048 |
| PN-009 | Deliberately share narrow own-player vitals, and under a separate scope own ability cooldowns, with consenting peers, see freshness and leave without stale information reappearing. | PEER-001, PEER-002, PEER-003, PEER-004, PEER-005, PEER-006, PEER-007, PEER-008, PEER-009, PEER-010 |
| PN-010 | Use optional friends and invitations without turning friendship, presence or sign-in into gameplay-sharing consent. | SOCIAL-001, SOCIAL-002, SOCIAL-003, ACCOUNT-001, ACCOUNT-002, ACCOUNT-003, ACCOUNT-004, ACCOUNT-005, ACCOUNT-006, ACCOUNT-007, ACCOUNT-008, ACCOUNT-009, ACCOUNT-010 |
| PN-011 | Explicitly record local highlights with truthful coverage and save status while recorder failure leaves local gameplay services available. | OBS-001, OBS-002, OBS-003, OBS-004, OBS-005, VISION-004 |
| PN-012 | Receive verified updates and predictable optional capability transitions without losing local core, map context or control. | UPDATE-001, UPDATE-002, UPDATE-003, UPDATE-004, UPDATE-005, UPDATE-006, UPDATE-007, PREMIUM-001, PREMIUM-002, PREMIUM-003, PREMIUM-004, PREMIUM-005, UI-007, QUALITY-008 |
| PN-013 | Use quick audio, display, game, announcer and selected-music volume controls and check actual companion status in-game while Dota keeps focus. | UI-009, UI-045, UI-011, MEDIA-009 |
| PN-014 | See read-only public hero suggestions before picking and how the selected hero has performed after picking, with separate consent and clear source, sample and freshness. | UI-010, STATS-001, STATS-002, STATS-003 |
| PN-015 | See the ten draft-bar hero slots with identified names or an honest unknown reason during supported draft phases, within the control window and with match-only in-memory handling. | UI-012 |
| PN-016 | Bring the Kohbor window up over a borderless or windowed Dota game with one key and send it away again, without a second monitor and without the app sending input to the game. | UI-013 |
| PN-017 | See which items professional players commonly buy for the player's own hero at each game phase, with source, sample and freshness, without the app acting in the game. | STATS-004, UI-014 |
| PN-018 | See on each live hero card who the slot is (side, slot, colour, own-team lane role, name when admitted) with the source class of each value, without new data fields. | PCARD-001, PCARD-002 |
| PN-019 | Player profile card (owner: must have): own profile first, then every other player in the match with the same card filled only from what that player's public profile exposes. BLOCKED: public source, consent, card fields, public-profile detection, rating and name handling are undecided; nothing is built until the owner decides. | PCARD-003 |
| PN-020 | Pay for analytics and agent use through a clear subscription, credits or one-time packs, without losing the local core or being charged without notice. | PREMIUM-004, PREMIUM-005, SUB-001, WALLET-001, WALLET-002 |
| PN-021 | Sign in once with one Kohbor account and stay in control of what is uploaded, why, and how to stop it. | CORE-001, ONLINE-001, ONLINE-002, ONLINE-003, ONLINE-004, ONLINE-005, ACCOUNT-008 |
| PN-022 | Have an agent that answers from my own matches and remembers what I choose to let it remember, and see, edit, export and forget all of it. | AGENT-001, AGENT-002, AGENT-003, AGENT-004 |
| PN-023 | See my own play analysed over time, with free and paid parts stated plainly. | COUNSEL-001, COUNSEL-002, COUNSEL-003, SUB-001 |
| PN-024 | Decide whether the app may send anonymous product-health data (crash and failure codes, performance samples), see what was sent, and stop and delete it later. | MEASURE-001, MEASURE-002, MEASURE-003 |

## 4. Scope, features and priority

**P0** means required for full MVP in the current registry. Demo inclusion, extension scope and delivery completion are separate dimensions.

| Product scope | Included target | Boundary |
| --- | --- | --- |
| First demonstration | Local admission, observed visibility/risk, verified event media, missing-enemy notice, truthful interface and one recorded evidence match | Does not certify full conversation, all hero coverage, automated highlights or public release |
| Full MVP: awareness | Local core, admitted vision, deterministic alerts/correction, event announcer, overlay and shared base live field | No hidden enemy information, fabricated readiness or premium dependency |
| Full MVP: companion | Required local/manual advice, Thai/English local PTT, local memory/history and at most three evidence-linked summary points per completed session | Cloud advice is optional; its consent/projection rules remain mandatory if enabled |
| Full MVP: media and delivery | User-started OBS highlights, trusted update/recovery and supported-matrix evidence | Demo recording and automated-highlight acceptance have separate gates |
| Explicit extensions | Peer rooms for signed-in accounts; optional friends/presence/invitations | Separate contracts, consent and operational acceptance |
| Explicit extension: edge quick panel | Guarded left-edge orb with a vertical three-channel sound mixer, adjustable Focus mode and honest status | Mouse-only, Dota retains focus, built-in fail-closed activation guard, Settings off switch and critical-alert preemption |
| Explicit extension: hero pick statistics | Read-only pre-pick suggestions list and display-only post-pick card | Fixed public table requests only (at most four/day) for v1; local filtering; separate default-off consent; v2 strike-out waits for Draft Bar 5b |
| Explicit extension: deck draft strip | Ten top-bar slots with identified hero names or unknown reasons on the Live page during supported draft phases | 1920×1080 at 100% only; in-memory, control-window only; clear at match end/session change/exit; no overlay/log/disk/network sink |
| Explicit extension: map-objective timers | Clock-derived rune and Tormentor spawn alerts as a compact card beside the danger meter with a distinct soft synthesized tone per objective, per-objective lead times and a reusable overlay layout editor (UI-015) | GSI game clock only; Roshan and Tormentor respawn unavailable without a death signal; never interrupts announcer or critical audio; per-objective Settings switch (ALERT-008, DEC-EVENT-RUNE-SPAWN) |
| Deferred capabilities | Paid-capability authority (subscription, credit wallet, server entitlement), Kohbor Online upload, server memory and agent, counsel, advanced inspector/timers, deep review, recovery coaching, multi-provider routing, tone presets, broadcast co-host, soundtrack, commerce/security-recovery services | No apparently working production controls backed by invented behavior |
| External dependencies | Media-authoring tool and optional account/catalog/payment services | Rebuilding separate products is not automatically desktop MVP scope |

Local action-damage analysis is excluded from the first demo. Full-MVP inclusion and exact patch/formula coverage remain pending **DEC-GAME-DATA**; neither mandatory nor optional status is silently assumed.

A logical navigation destination may remain visible with an honest deferred/unavailable state. Navigation presence does not expand delivery scope.

### Non-goals

Game-memory access, injection, automated gameplay, unseen enemy feeds, cloud microphone processing, cloud personal memory without the separate memory consent, default analytics, automatic recording/joining, implicit subscriptions, inherited-format compatibility, and unapproved additional platforms or public services are outside scope.

DEC-PICK-STATS approves a narrow exception for public hero statistics with separate opt-in. V1 suggestions send no user- or match-specific data: fixed public aggregate tables are fetched at most four times per day and filtered locally. The existing pick-card route may send only the player's own hero ID and, within this approved ceiling, an optional manually selected bracket. The current implementation sends the own hero ID only and no bracket (SRS STATS-004; Settings consent copy), and uses the selected bracket locally to filter public tables. Sending the bracket requires an owner-approved change request and a consent specification that names the field, with the Settings consent copy updated in the same change. The optional OpenDota hero benchmarks route may add the player's selected bracket only under its own separate opt-in (DEC-BENCHMARKS-BRACKET-20261221, SRS STATS-005).

## 5. Product and business rules

1. Every user has a Kohbor account and signs in before using the app. The first launch on an installation needs the network. After that, the local core starts and works without network and without any paid entitlement, from the stored session, for up to 30 days after the last successful online refresh; after that, or when the account is revoked, the app asks the user to sign in again, and never in the middle of a match (the lock waits for the end of PostGame). Optional-service failure does not unlock forbidden data or disable unrelated valid functions. This ships as the build flag `required-signin` (DEC-REQUIRED-SIGNIN-GATE-20261216): off by default in the code, turned on for the next alpha build (alpha.6) after its slices pass and the owner has run a native test; until a shipped build has it on, the alpha keeps optional sign-in.
2. Every displayed conclusion respects source admission, freshness and identity. Unknown, stale, invalid and estimated are meaningful states.
3. Risk is a labelled heuristic. A high score alone is insufficient evidence for an audible gank warning; corrections require the specified confirming evidence.
4. Cloud advice, public hero statistics, peer sharing, microphone use, social presence, Kohbor Online uploads, agent memory, voice audio to a server and improvement use have separate consent. Sign-in, friendship, a subscription or a purchase does not substitute.
5. Changing another application's audio-session volume is a bounded exception: only the Dota 2 process and music applications explicitly selected by the user. It is not game automation: no input injection, game memory or file access.
5. Microphone audio stays on the PC. Transcript and interpretation stay local unless a later, separate, off-by-default consent for server transcription is added. The text of a question the player typed or that a local recogniser produced may be sent to the server agent under Kohbor Online consent. Received peer information remains transient and cannot become AI or memory input.
6. Event media comes from the active verified package. Integrity, publisher trust, purchase entitlement and activation are separate decisions.
7. OBS recording is explicit and local. It neither enables a microphone nor replaces the critical vision source automatically.
8. A paid entitlement (subscription, credit balance, purchased pack) may gate a capability that a Kohbor server produces and that an owner decision names. It never gates, and never depends on the state of, the protected set: (a) local startup and the local core (rule 1); (b) core alerts and every cue computed locally from the player's own admitted state, including critical warnings; (c) playback of an installed pack; (d) source admission, consent and data permissions: an entitlement never widens what data may be read, kept or sent, and consent stays separate (rule 4). Authority comes only from native-verified server evidence; the renderer, local storage and fixtures cannot grant it. Loss, expiry, revocation or an empty balance returns the affected capability quietly to its free or unavailable state with an honest reason and never interrupts a live match: an entitlement or reserved credit valid when a match began stays valid until that match ends. (Replaced by owner decision DEC-MON-MODEL-20261211, CR-RULE8-CAPABILITY-GATING, 2026-12-11.)
9. Deferred commercial behavior has no price, subscription, payment-provider or deployment authorization supplied by this PRD.
10. Naming and styling may change independently of stable identifiers and approved behavior.

## 6. [UX goals](../design/UX-SPEC.md)

Maintain a separate control window and passive, click-through gameplay overlay and HUD. UI-009 permits a separate mouse-only orb with bounded hit regions and no keyboard focus. UI-010 adds a display-only card bounded to the draft phases. Present the map first, missing-enemy information second. The live field has five enemy slots, own hero, four allied slots and a permanently reserved right region.

Start neutrally: no fabricated roster, fake inventory or selected hero. Unknown-only skill/item rows remain hidden. The inspector opens through explicit selection and only presents admitted detail permitted by current capability authority. The local event timeline remains accessible at base.

Retain the fixed desktop-canvas baseline and bounded internal scrolling until a documented redesign decision. Keyboard focus must remain visible and stable; Escape closes detail before its parent. Thai typography, understandable status copy and non-color cues are required. Final original visuals, safe margins and measured scaled readability remain design work, not supplied approvals.

## 7. Product success and acceptance evidence

All new-build evidence currently begins **NOT_RUN**. The product succeeds when the intended tasks and their alternate paths work under the declared environment, not merely when screens exist.

| Outcome | Existing acceptance basis |
| --- | --- |
| Timely justified warnings | p50 ≤250 ms; every measured sample ≤300 ms; required quality/coverage and acoustic evidence |
| Low gameplay interference | Every one-second app-group CPU sample ≤10%; aggregate peak full Working Set and, when the GPU is used, peak VRAM measured and reported with no limit until the owner sets one from the first baseline (DEC-RESOURCE-BUDGET); matched-pair FPS loss ≤3%. The app's own CPU, RAM and VRAM ceilings are suspended as gates until every Full MVP feature works (DEC-RESOURCE-BUDGET-DEFER-20261130); the FPS limit is unchanged and governs |
| Trustworthy observation and conversation | Per-class vision and per-language voice gates in QUALITY-004 and QUALITY-006 |
| Reliable interruption | All required overlap trials preserve the critical deadline and cancel obsolete voice/advice |
| Understandable control | Journey evidence for startup, unknown/stale states, stop/mute/leave, consent withdrawal and forgetting |
| Honest certification | Exact supported OS/mode/geometry cells, native/live evidence, tested revision and artifact identity |
| Safe distribution | Authorized assets, verified installer/update/recovery and explicit release decision |

No commercial success metric is invented. Any later adoption, retention, satisfaction or revenue target needs its own definition, measurement plan and owner decision.

## 8. Constraints, assumptions and dependencies

Initial acceptance targets are Windows x64 builds 19045 and 26100; live 5v5 All Pick Ranked/Unranked; and calibrated 1920×1080, 16:9, 100% DPI, default bottom-left minimap in borderless fullscreen. These are test targets, not existing compatibility certification.

Local model feasibility within fixed budgets is unproven. Required dependencies include authorized media, verified game catalogs/classes, configured local devices, Windows/Dota test access and separately installed OBS. Optional network services need their own operational ownership. Full control-window viewport coverage does not imply vision support for every display geometry.

## 9. Risks and [open decisions](../governance/DECISION-LOG.md)

| Risk or uncertainty | Required decision/evidence |
| --- | --- |
| Local models exceed resource/latency budgets | DEC-MODELS and measured feasibility; no silent cloud fallback |
| Incomplete game/class/ownership evidence | DEC-GAME-DATA; keep unsupported conclusions unavailable |
| Unfrozen risk-admission details | DEC-RISK-DETAIL; informational score cannot substitute for audible-warning evidence |
| Missing media or package trust definition | DEC-CRITICAL-MEDIA and DEC-PACK-CRYPTO |
| Unmeasured original interface | DEC-VISUALS and native geometry/accessibility evidence |
| Ambiguous completion, retention or audio lifecycle | DEC-SESSION, DEC-RETENTION and DEC-VOICE-BUFFER |
| Optional service/commercial complexity | DEC-SOCIAL and DEC-PREMIUM; preserve local-only progress |
| Recorder's combined system cost | DEC-OBS-BUDGET and separate/combined measurements |

DEC-NAME and DEC-INTERFACES are early engineering decisions. DEC-NATIVE-EVIDENCE assigns real validation access. An open decision blocks its dependent scope, not unrelated work.

## 10. Review and approval

**Status: draft; no new product approval recorded.** Product scope and decision ownership require product review; requirement coverage requires engineering/QA review; changed data/security boundaries require their respective review. Record accepted changes against affected PN IDs and canonical requirement IDs. Approval of this PRD is distinct from completed implementation, runtime acceptance and release authorization.


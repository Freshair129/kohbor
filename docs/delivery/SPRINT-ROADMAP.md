---
title: "Sprint Roadmap"
doc_id: "SPRINT-ROADMAP"
status: draft
version: "0.3.9"
updated: "2026-12-12"
authority: "SDP milestones; planning metadata only. Scope, priority and acceptance stay in PRD/SRS and the registry"
owner_role: "Engineering lead"
approval_status: "not_approved"
---

# Sprint Roadmap

This page orders the work of the SDP milestones into sprints and names the model for each task. Roles, patterns (T-L-R, L-R, L, Q), risk tiers (R0–R2) and the gate are defined in AGENT-WORKFLOW.md.

- A sprint is a unit of scope with an exit gate. It has **no calendar length**: the SDP forbids deriving dates before the feasibility spikes.
- Requirement IDs come from `contracts/requirements.json` (`target_milestone`). This page changes none of them.
- Sprints 0–3 are planned to task level. Later sprints are planned to slice level and are broken into tasks when their entry dependencies are met.
- "Owner input" lists what only the owner can supply. A missing input blocks only the tasks that name it; other tasks continue.
- Decision IDs in this plan are dependency references, not a current decision-status snapshot. Check `contracts/decisions.json` and `docs/governance/DECISION-LOG.md` for their present state.

Model column: **Luna** = `gpt-6-luna`, effort `max` (general worker). **Terra** = `gpt-6.1-terra`, effort `high` (test worker). **Lead** = Claude. **Owner** = product owner.

## Phase overview

| Phase | Sprint | Milestone | Outcome | Main model mix | Status (2026-11-25) and evidence boundary |
| --- | --- | --- | --- | --- | --- |
| A. Foundation | 0 | M1 close-out | The workflow is proven on real tasks; M1 gaps closed in source | Luna tooling, Terra tests | **partial** — source/synthetic work is recorded; M1 native hardening, resource and live re-test remain open in `M1-STATUS.md` |
| B. Events and audio | 1 | M2 | Deterministic event detector and arbitration | Terra first, then Luna | **partial** — source/synthetic detector work; event-catalog owner capture and `first_blood` remain unresolved (`9c8faf1`, DEC-EVENT-AUDIO) |
| B. Events and audio | 2 | M2 | Verified package cache: bounded, hostile-input safe, atomic | Terra first, then Luna, Lead reads R2 | **partial** — source/synthetic package-gate results; the original task record has no owner WebM clip, and RTM has no requirement-level acceptance receipt (`d69b3ce`, `3a907ad`) |
| B. Events and audio | 3 | M2 | Native audio owner and the independent critical warning path | Luna, Terra harness, Owner measures | **partial** — source/synthetic plus native digital-silence observations; acoustic QUALITY-001 and authorized critical-media readiness remain NOT_RUN (`5501472`, `6333241`) |
| C. Vision and overlay | 4 | M3 | Calibrated capture admission and observation boundary | Luna spike, then Terra first | **partial** — AC-5 transform measurement PASS (median 0.613 px / maximum 1.141 px for the 1920x1080 `p1080-default-v3` 280 px crop) and owner in-game check on 2026-12-07. The active record has `map_build=null`, so it does not qualify UI-027 under the per-map-build rule; binding remains open and full native/live acceptance is NOT_RUN. The top-bar dead-mark consumer is wired in source; VISION-005 remains NOT_RUN (UI-027; VISION-005; DEC-MINIMAP-LAST-SEEN-20261206; `crates/kohbor-gsi/src/last_seen_calibration.json`) |
| C. Vision and overlay | 5 | M3 | Risk heuristic and alert policy | Terra first, then Luna | **partial** — source/synthetic heuristic work: the count-based Danger Meter (`411476c`) and the unwired DEC-RISK-DETAIL admission package in `kohbor_risk::admission` (score, ETA, aggregation, gates, cooldowns, correction; 45 frozen fixtures; audible cue compile-time off) (`015129b3`). Corrected 2026-11-30: the earlier "ALERT-002/003 formulas unimplemented" claim was wrong |
| C. Vision and overlay | 6 | M3 | Overlay window, banner stage, Session Monitor | Luna, Terra state tests | **partial** — source/synthetic UI work and one narrow live ALERT-008/UI-015 receipt; that receipt does not accept the rest of M3 (`a4ff0bc`, `8d9f8c3`, `owner-live-9c96013.receipt.json`) |
| D. Demonstration | 7 | M4a | One recorded live evidence match | Owner, Luna fixes | **not scheduled (owner decision 2026-12-14, DEC-M4A-NOT-REQUIRED-20261214)**; earlier status: **partial** — tags `v0.4.0-alpha.1`..`alpha.4` exist (alpha.4 at `2d450b8b`), but no M4a recorded-match acceptance receipt exists; a published installer is not that receipt (corrected 2026-11-30, verified with `git tag`) |
| D. Demonstration | 8 | M4b | Local OBS highlights | Terra first, then Luna | **not started** — RTM rows OBS-001..005 have no implementation or evidence references |
| E. Later | 9+ | M5–M8 | Voice, memory and advice; optional cloud and peer; premium; release | Replanned after the model feasibility spike | **partial** — Analytics and replay work has advanced; M5/M6 remain partial, M7 has not started, and M8 release acceptance is incomplete (see milestone status below) |

The status values are `done`, `partial`, `not started` and `superseded`. A worker/task gate or merged commit is not sprint acceptance by itself. Evidence classes stay separate: source, synthetic, native and live describe only the evidence actually recorded for that scope. An empty RTM `evidence_refs` cell means no requirement receipt is registered there; it does not mean no source work exists.

## Sprint 0 — Pilot and M1 close-out

**Status (2026-11-25): partial.** Source and synthetic intake/settings work is recorded, but the M1 status report still lists hardened-build WebView2/native, resource, containment and live re-test items as open. Evidence: `e37bd2b`, `144ed49`, `docs/delivery/M1-STATUS.md`.

**Goal.** Run the workflow end to end on small real tasks, and close the M1 gaps that source work can close.

| Task | Work | Model | Pattern | Risk | Evidence |
| --- | --- | --- | --- | --- | --- |
| S0-1 | `tools/gate.py`: one command for format, lint, tests, frontend build and specification validation; one line per check; full logs to a file | Luna | L | R0 | source |
| S0-2 | `tools/update_manifest.py`: refresh `package-manifest.json` from the tree (the repository has no generator today) | Luna | L | R0 | source |
| S0-3 | Failing tests from GSI-INTAKE-SPEC for the known M1 gaps: hero-name mismatch during a session, ownership state after returning to the menu, a client that stalls mid-request | Terra | T-L-R 1 | R2 | synthetic |
| S0-4 | Make S0-3 pass | Luna | T-L-R 2 | R2 | synthetic |
| S0-5 | Review of S0-4 | Terra | T-L-R 3 | R2 | source |
| S0-6 | Failure-injection test for containment (CORE-002 exit code 1) and a cold offline startup test | Terra | L-R | R2 | synthetic |
| S0-7 | Settings UI (locale) through the `settings-patch` contract | Luna | L-R | R1 | synthetic |
| S0-8 | Record the lead's cost per task and adjust the limits in AGENT-WORKFLOW section 7 | Lead | n/a | R0 | n/a |

- **Owner input.** Commit authority for the sprint. A decision on the uncommitted `m2/event-tiers` specification change. Release build of the hardened revision and the live re-test in M1-STATUS section 4 item 1, including assumption A-10. Resource runs per the NFR protocol.
- **Exit gate.** Every pattern ran at least once through the gate. `tools/gate.py` passes on the branch. M1-STATUS states which M1 exit items are met in source and which wait for native or live evidence.

## Sprint 1 — Event detector (M2)

**Status (2026-11-25): partial.** Detector and host-feed source/synthetic work is present; the owner capture and event-catalog closure remain unresolved, and `first_blood` is still reported unavailable. Evidence: `ace21a0`, `2a42645`, `9c8faf1`; DEC-EVENT-AUDIO remains proposed.

**Goal.** A pure crate turns admitted game snapshots into catalog events, with tiers and arbitration, under injected monotonic time. Requirements: MEDIA-001, MEDIA-002, MEDIA-003.

| Task | Work | Model | Pattern | Risk | Evidence |
| --- | --- | --- | --- | --- | --- |
| S1-1 | Table-driven tests from `contracts/event-catalog.json` and EVENT-AUDIO-SPEC section 2: taxonomy, tier ranges, the 18-second chain, streak count and reset, re-arm, respawn unvoiced, unknown input produces no event | Terra | T-L-R 1 | R1 | synthetic |
| S1-2 | Arbitration tests: one winner per admitted tick, rank order, ties, suppression | Terra | T-L-R 1 | R1 | synthetic |
| S1-3 | `crates/kohbor-events`: detector and arbiter | Luna | T-L-R 2 | R1 | synthetic |
| S1-4 | Review of S1-3 | Terra | T-L-R 3 | R1 | source |
| S1-5 | Replay tool: run recorded captures through the detector and print the event timeline | Luna | L-R | R0 | synthetic |
| S1-6 | Wire the detector into the host behind the read model; expose event availability in runtime status | Luna | L-R | R1 | synthetic |

- **Owner input.** A capture with a double kill, a triple kill, two kills more than 18 s apart, and a streak of three or more ended by a death (assumptions E-3, E-4; also E-1, E-2). Acknowledgement status of DEC-EVENT-AUDIO.
- **Exit gate.** All detector tests pass. The replay of the owner's capture matches the game's announcements, or the affected event is reported unavailable and the assumption stays open. No event is emitted from stale or unowned data.

## Sprint 2 — Verified package cache (M2)

**Status (2026-11-25): partial.** The package store and authoring-tool task gates are recorded at source/synthetic level. The original task record says no owner WebM clip exists; RTM has no requirement-level acceptance receipt for this sprint. Evidence: `d69b3ce`, `3a907ad`; see the S2 rows below.

**Goal.** A media package is parsed, bounded, verified and installed atomically; activation is a separate step. Requirements: MEDIA-004, MEDIA-006, MEDIA-007, MEDIA-008.

| Task | Work | Model | Pattern | Risk | Evidence |
| --- | --- | --- | --- | --- | --- |
| S2-1 | Hostile-package tests from MEDIA-PACK-SPEC and the manifest fixtures: path traversal, oversize entry, expansion bomb, wrong hash, wrong media format, unpaired binding, tier rule violations | Terra | T-L-R 1 | R2 | synthetic |
| S2-2 | Install and activation tests: interruption between every two steps leaves the previous package active and no partial files | Terra | T-L-R 1 | R2 | synthetic |
| S2-3 | `crates/kohbor-pack`: manifest parsing, bounded extraction, verification, staging, atomic install, activation pointer | Luna | T-L-R 2 | R2 | synthetic |
| S2-4 | Review of S2-3; the lead reads the full diff | Terra, Lead | T-L-R 3 | R2 | source |
| S2-5 | Trust-domain separation tests and code: community packages never satisfy a check that belongs to another domain | Terra, then Luna | T-L-R | R2 | synthetic |
| S2-6 | Package authoring tool for a clip folder plus mapping file: resample, build the manifest with tiers, write provenance. Output stays outside the repository | Luna | L-R | R0 | synthetic |

- **Owner input.** DEC-PACK-CRYPTO (signature scheme and trust roots): until it is decided, S2-3 implements hash verification and the signature step reports "unavailable". Rights documents for any package that will be distributed. A decision on the AGENTS.md rule about source-brand assets and real-person voices before such a package ships with the product.
- **Exit gate.** Every hostile fixture is rejected with its specific reason. A corrupt or interrupted install never becomes active.

## Sprint 3 — Native audio and the critical warning path (M2)

**Status (2026-11-25, corrected 2026-11-30): partial.** Source/synthetic audio and host work exists, with native digital-silence observations; these do not establish audible latency or critical-media readiness. QUALITY-001 remains NOT_RUN. The claim that readiness remains `not_ready/MEDIA_UNMAPPED` is **unverified in the running app**: since `c065b18f` the built-in packs bind `health_danger`, and the inventory counts a verified prewarmed binding as ready, so `not_ready/MEDIA_UNMAPPED` holds only for an empty prewarm table (inferred from source; owner confirmation of the critical clip list is still open, DEC-CRITICAL-MEDIA). Evidence: `5501472`, `6333241`, S3-5 status rows below.

**Goal.** One native audio owner plays package audio with deterministic preemption, and the critical warning path works without the web view. Requirements: MEDIA-005, ALERT-001, ALERT-007, QUALITY-001.

| Task | Work | Model | Pattern | Risk | Evidence |
| --- | --- | --- | --- | --- | --- |
| S3-1 | Feasibility spike: native output API, device loss and device change behavior; written result with a recommendation | Luna | L | R0 | native observation |
| S3-2 | Tests against a fake sink: one owner, priority and preemption order, mute semantics, no overlap, behavior when the device disappears | Terra | T-L-R 1 | R1 | synthetic |
| S3-3 | Audio owner and queue | Luna | T-L-R 2 | R1 | synthetic |
| S3-4 | Critical-media readiness: state tests, then the readiness row in runtime status | Terra, then Luna | T-L-R | R1 | synthetic |
| S3-5 | Critical warning path independent of the web view | Luna | L-R | R2 | synthetic |
| S3-6 | Latency harness: event admission to first audio frame submitted, with receipts | Terra | L-R | R1 | synthetic (engineering fixture) |
| S3-7 | Review of S3-3 and S3-5 | Terra, Lead | T-L-R 3 | R2 | source |

- **Owner input.** DEC-CRITICAL-MEDIA and authorized critical-alert media (neither existing clip set contains warning lines). Acoustic latency measurement on hardware for QUALITY-001: the harness result is an engineering fixture, not acoustic evidence.
- **Exit gate (SDP M2).** Preemption, corrupt-package and latency engineering fixtures pass. QUALITY-001 is reported as measured or NOT_RUN, never inferred.

## Sprint 4 — Capture and observation boundary (M3)

**Status (2026-12-08): partial.** The capture path has a development-machine native observation and boundary tests are synthetic. AC-5 has a scoped transform measurement (median 0.613 px / maximum 1.141 px on the 1920x1080 `p1080-default-v3` 280 px crop), but the active record has `map_build=null`, so it does not qualify UI-027 under the per-map-build rule; binding remains open. Full UI-027 native/live acceptance is NOT_RUN, and the recorded minimap CV work still has no labelled real frames. The top-bar dead-mark consumer is wired in source; VISION-005 remains NOT_RUN. Evidence: `22a7510`, `7df30bc`, `76c5917`; `tools/spikes/minimap-hero-id/results.json`; `coord:evidence/match-capture-20261207-034418/ac5`.

Requirements: VISION-001, VISION-002, VISION-003, VISION-004, DATA-005, DATA-006.

| Slice | Work | Model |
| --- | --- | --- |
| Spike | Screen capture feasibility on the supported matrix; cost per frame; exclusive-fullscreen behavior | Luna |
| Tests | Geometry, calibration admission, freshness, "missing requires continuing coverage", capture-source separation | Terra |
| Code | Capture, calibration and the observation boundary (no unobserved enemy field is ever filled) | Luna |
| Review | R2 for the observation boundary | Terra, Lead |

- **Owner input.** DEC-MODELS, DEC-GAME-DATA, DEC-NATIVE-EVIDENCE; calibration captures; hardware access.

## Sprint 5 — Risk and alert policy (M3)

**Status (2026-11-25, corrected 2026-11-30): partial.** Source/synthetic risk-rule work exists. The W5 slice (`411476c`) is the count-based Danger Meter with proposed thresholds. The ALERT-002..005 score, ETA, aggregation, gates, cooldowns and correction are implemented but unwired in `crates/kohbor-risk/src/admission.rs` with 45 frozen fixtures (`015129b3`, 2026-11-21, DEC-RISK-DETAIL draft for owner review; audible cue compile-time off); the earlier "formulas not implemented" wording was wrong. Wiring waits for DEC-RISK-DETAIL. Labeled live warning-quality evidence is not recorded. Evidence: `411476c`, `015129b3`; see the MVP-1 W5 row below.

Requirements: ALERT-002, ALERT-003, ALERT-004, ALERT-005, ALERT-006, QUALITY-005.

| Slice | Work | Model |
| --- | --- | --- |
| Tests | Risk is labeled a heuristic; audible gank needs evidence; absence-episode deduplication; correction; missing-notification policy | Terra |
| Code | Risk model and alert policy on top of Sprint 1 events and Sprint 4 observations | Luna |
| Harness | Warning-quality scoring over recorded sessions | Terra |

- **Owner input.** DEC-RISK-DETAIL; recorded sessions with labeled outcomes.

## Sprint 6 — Overlay, banner stage and Session Monitor (M3)

**Status (2026-11-25): partial.** Overlay and Live surfaces have source/synthetic coverage. The live receipt for build `9c96013` covers a subset of ALERT-008/UI-015 only; the second-monitor/pinned panels and other M3 acceptance remain unqualified. Evidence: `a4ff0bc`, `8d9f8c3`, `c9e3d85`, `docs/delivery/evidence/objective-timers-live/owner-live-9c96013.receipt.json`.

Requirements: UI-001, UI-002, UI-003, UI-004, UI-005, UI-006, UI-008, QUALITY-003, QUALITY-004.

| Slice | Work | Model |
| --- | --- | --- |
| Code | Independent overlay window; reserved banner stage (720 × 220) that plays the package's silent video with the audio owner; companion chip; no HP or mana row | Luna |
| Code | Session Monitor field topology, unknown cards, inspector, keyboard and focus | Luna |
| Tests | State tests for every honest-state chip; overlay never covers the protected game regions; focus order | Terra |
| Harness | FPS preservation measurement protocol | Terra |

- **S6-1a, pulled forward (owner, 2026-11-13): overlay banner slice.** Second window over the game that plays the pack's silent WebM with the native audio, a status chip, and an env- and feature-gated DEMO trigger. Plan and as-built notes: docs/design/S6-OVERLAY-SLICE.md. Source and synthetic evidence only; transparency, click-through, focus, VP9 alpha decode, audio-video offset and FPS are owner and hardware steps (UI-001, QUALITY-003 stay NOT_RUN). Own-stat row, risk indicator, Session Monitor and scaling profiles are not part of it.
- **Owner input.** DEC-VISUALS and DEC-INTERFACES; the overlay decisions already made in the mock-up (no HP/mana row, banner stage, pre-rendered video) recorded in UX-SPEC; FPS runs on hardware.
- **Exit gate (SDP M3).** Geometry, freshness and unknown tests pass; initial native vision and acoustic evidence exists.

## Sprint 7 — First demonstration (M4a)

**Owner decision 2026-12-14 (DEC-M4A-NOT-REQUIRED-20261214): this sprint is not scheduled and M4a is not marked passed; later steps no longer wait for it (the online-service order of DEC-MON-SEQUENCE-MVP-20261211 is unchanged).** **Status (2026-11-25, corrected 2026-11-30): partial; M4a acceptance is unknown.** Alpha.1 was published at `e704af2`; tags `v0.4.0-alpha.2` (`82558706`), `v0.4.0-alpha.3` (`b6efe6bf`) and `v0.4.0-alpha.4` (`2d450b8b`) exist since. No report or receipt identifies the required recorded live evidence match. Do not treat a published installer as that receipt.

| Slice | Work | Model |
| --- | --- | --- |
| Prepare | Evidence-recording method; demo checklist; defect fixes found in rehearsal | Luna |
| Verify | Regression tests for each rehearsal defect before its fix | Terra |
| Run | One recorded live evidence match | Owner |

- **Exit gate (SDP M4a).** The recorded match meets demo acceptance. It certifies the demonstration only.

## Sprint 8 — Local OBS highlights (M4b)

**Status (2026-11-25): not started.** RTM rows OBS-001..005 have no implementation/evidence references, and the supplied release reports do not record a native OBS run.

Requirements: OBS-001, OBS-002, OBS-003, OBS-004, OBS-005.

| Slice | Work | Model |
| --- | --- | --- |
| Tests | Explicit session start; observe before audio suppression; measured clip coverage; recorder failure isolation | Terra |
| Code | OBS integration and clip trimming | Luna |
| Run | Native OBS evidence | Owner |

- **Owner input.** DEC-OBS-BUDGET; OBS prerequisites.

## Phase E — Later milestones

| Milestone | Scope | Planning note | Status (2026-11-25) |
| --- | --- | --- | --- |
| M5 | VOICE-001..007, MEM-001..005, ADVICE-001, QUALITY-006, QUALITY-007 | Starts with a local-model feasibility spike (Luna) and per-language benchmarks (Terra harness). Needs DEC-MODELS, DEC-VOICE-BUFFER, DEC-RETENTION | **partial** — Analytics/replay work is present (`1255cad`, `feb62f1`), while local voice and the remaining required advice/memory evidence are not established |
| M6 | CORE-003, ADVICE-002..004, PEER-001..010, SOCIAL-001..003 | Optional services; separate consent and service designs first. Needs DEC-SOCIAL, DEC-SESSION | **partial** — Analytics provider source/synthetic work exists (`565db40`); real-key provider verification is pending owner, and the peer/social scope has no acceptance evidence |
| M7 | UI-007, PREMIUM-001..003 | Only if scheduled; DEC-PREMIUM is deferred | **not started** — premium remains deferred; the Developer-mode Store preview does not implement commerce or entitlement |
| M8 | UPDATE-001..004, QUALITY-008 | Release candidate; signing and promotion need explicit owner authorization | **partial** — tags `v0.4.0-alpha.1`..`alpha.4` exist (alpha.4 at `2d450b8b`); the supported-matrix/release acceptance steps remain open |

The routing rule does not change in later phases: tests, harnesses and reviews go to Terra; everything else goes to Luna.

## Phase F — Online service (deferred; P2 onward per DEC-P2-UNLOCK-20261214)

*(Deferred: applies when the online service is released.)* Owner order 2026-12-11 (DEC-MON-SEQUENCE-MVP): only P1 fakes may happen before M3 and M4a close; nothing else of the online service starts before then. Since 2026-12-14 the unlock for P2 onward is DEC-P2-UNLOCK-20261214 (every M3 row closed on its evidence class and the owner's written record that the MVP gates are met); M4a is no longer a condition. Order of sale: packs, then the subscription, then credits and the agent (DEC-MON-HOSTING-SEQUENCE). No row is scheduled, dated or priced; every number is the owner's.

| Phase | Work | Needs | Spend | Evidence class |
| --- | --- | --- | --- | --- |
| P1 Fakes (allowed before M3 and M4a close) | Ledger library with property tests; fake payment provider; fake LLM gateway; loopback fake server; client digest builder with byte-budget measurement on recorded captures; consent screens; router and templates; installation-key spike; snapshot verification against the fake | Design acceptance only | none | synthetic |
| P2 Staging, invite-only, no sales | Owner-granted subscription and credits; real matches by the owner and invited testers to measure bytes, latency and quality | Staging host (free-tier fit or an owner-stated spend); consent text reviewed by the lawyer | owner-set | measured on the owner's matches |
| P3 Production foundation | Managed hosting with recovery, key service, secrets manager, backups with restore rehearsal and suppression replay, monitoring, Authenticode-signed build, published privacy notice, terms and refund policy, payment sandbox | Hosting decision and spend; payment provider and seller entity; lawyer and accountant | owner-set | hosted run |
| P4a Packs on sale | STORE-PACK-DELIVERY C1 to C3 | Rights documents per pack; DEC-STORE-* closed | provider fees | live purchase tests by the owner |
| P4b Subscription | Analytics gating, trial, renewal, snapshot | P4a stable; price book; fair-use limits (owner's) | owner-set | same |
| P4c Credits and agent | Wallet top-up, agent classes, memory with consent, connector mode | Legal answer on prepaid credits; LLM vendor contracts with no-training terms; evaluation gate passed; budgets | LLM spend | evaluation set; live matches |
| P5 Scale | Second vendor, replicas and the rest as growth demands | Growth | | load tests |

Milestone mapping: P1 is allowed beside M3 to M4a; P2 onward when every M3 row is closed on its evidence class and the owner records that the MVP gates are met (DEC-P2-UNLOCK-20261214; M4a is no longer a condition); the order of M5 to M8 against Phase F is the owner's.

## Delivered outside the original sprints (2026-11-15 → 2026-11-25)

These are integration/source facts, not acceptance claims. `source` means the change is present on `integ/combined-evening`; synthetic/native/live classes are named only where the cited record supports them.

| Domain | Work | Decision reference | Integration merge commit(s) | Evidence class |
| --- | --- | --- | --- | --- |
| ui-overlay / events-audio | Live centre, second monitor, pinned panels | DEC-SESSION-MONITOR; DEC-LIVE-SECOND-MONITOR; DEC-EDGE-ORB; DEC-EVENT-RUNE-SPAWN | 7e49720; 8d9f8c3; c9e3d85; 87d89d6 | Source and synthetic; separate live receipt covers only the earlier objective-card scenario |
| ui-overlay | Hero cards and stat icons | DEC-LIVE-SECOND-MONITOR; DEC-OWN-HERO-CARD-DENSITY; DEC-STAT-ICONS | c372f77; dd57a28; fdd5361; 6a881be | Source and synthetic; own-card height values are layout estimates, not native measurements |
| host-core / ui-overlay | Replay library and engine pin | DEC-REPLAY-INTEGRATION | feb62f1; 373be2b | Source, synthetic, and native local replay-file smoke; engine a609ecc / SHA-256 prefix a05f9176; no app session or live match |
| host-core / ui-overlay | Automatic replay parsing | DEC-REPLAY-AUTO-PARSE | 08ae9b2 | Source; native app acceptance not established |
| host-core / ui-overlay | Analytics v1 and v2 (knowledge digest, tools, AI report) | DEC-ANALYTICS; DEC-ANALYTICS-V2 | 7cf478c; c4c9345; 2390e4d; 116ab95; 1255cad | Source and synthetic; no owner implementation review or native acceptance recorded |
| host-core / ui-overlay | Multi-provider AI | DEC-AI-PROVIDERS | 565db40 | Source and synthetic; real-key provider verification remains pending owner |
| ui-overlay | Post-game replay link | DEC-ANALYTICS; DEC-ANALYTICS-V2 | af6770c; 4afb58e; fe7c92c | Source; native post-game route not verified |
| ui-overlay | Settings redesign | DEC-EDGE-ORB; DEC-PICK-STATS; DEC-EVENT-RUNE-SPAWN; DEC-REPLAY-AUTO-PARSE | b050930 | Source and synthetic; controls do not close underlying feature acceptance |
| commerce / ui-overlay | Store skeleton, Developer mode only | DEC-COMMERCE-INTENT amendment | 98cacd0 | Source and synthetic; no backend, payment, price, sale, wallet authority or commerce decision |
| vision-risk | Minimap recorder and minimap hero-ID spike (NO-GO) | LAB-001 recorder instruction; DEC-DRAFT-BAR local identification boundary | f9cb10c (recorder); spike result 54cb65b (not merged) | Source and synthetic; NO-GO for accuracy work until labelled real frames exist; receipt records zero persisted frames |
| account / static website | Website prototype and hero-colour fix | DEC-FRONTEND-HOSTING | 6a419f8 (website #81/#82); c18e297 | Source; separate claims record an owner-authorized prototype deployment, but its current live state was not checked here |

## Next

### In progress

- **Approved, in progress — DEC-LANE-EXPECTATION (slices L0–L5).** The owner answered "Approve all 12" on 2026-11-25 (relayed by the lead; the decision record is written by the implementing worker on branch feat/lane-expectation). L0–L5 merged into integ at 1d74e77 (source and synthetic checks only; the opt-in real-bundle reproduction and native/live acceptance are not run). The expert lane table ships with no rows until the coach supplies reviewed data, so most lanes show "ยังไม่มีค่าคาดหมาย". L6 (public data) stays owner-only.
- **Approved, merged — replay engine re-pins.** Schema 3.1 / engine 0.3.0 (f43f932), schema 3.2 / engine 0.4.1 with full hero modifiers and day/night (buff tray and Roshan rule), and on 2026-11-25 engine 0.4.2 (source 6626b20, 5,204,480 bytes, SHA-256 789fe015…), which embeds the 7.42 pack: 0.4.1 returned `unknown_patch` for the owner's first 7.42 replay. Existing library replays stay at their parsed schema until re-parsed; native app acceptance is not run.

- **Approved, merged — UX review fixes (DEC-UX-REVIEW-20261125).** The owner answered "Approve all 11" to the independent UX/pipeline review (coord reports 2026-11-25-ux-pipeline-review). Merged into integ at 8617644: three-step post-game panel tied to a host-kept last match, replay queue retry and watcher state, retention by match end with evicted rows, lane de-duplication tokens, personal average kept out of AI requests, AI request cancel at match start, measured-width Analytics layout with four tabs, consent re-prompt, Developer-mode provider gating, analysis-data delete. The Live hero cards were restored to the approved design (b9f9901) after owner feedback. Source and synthetic checks only; owner native checks pending.

- **Fix round after the owner's a8b636b checklist (2026-11-25).** The Analytics page went blank on every match open (`wrapTeam` DOM insert order, from the layout merge); reproduced with the owner's local bundles in the render harness and fixed with a regression test. The Live HP fill is green again, `needs_pack` rows offer a retry, DEC-STAT-ICONS is mirrored in `contracts/decisions.json`, and the domain-card refresh is merged. Owner re-test pending on the next build.

### Release

- **Corrected 2026-11-30 — alpha.2 is no longer pending.** Tags `v0.4.0-alpha.2` (`82558706`), `v0.4.0-alpha.3` (`b6efe6bf`) and `v0.4.0-alpha.4` (`2d450b8b`) exist (verified with `git tag`). No M4a recorded-match receipt exists for any of them.

### Owner-blocked

- **Pending owner —** verify Analytics providers with real keys; collect and label about 25 minimap recordings (the Lab recorder was removed on 2026-12-24); obtain the coach's reviewed expert lane table; make the Store commerce decisions; complete the rights review for bundled game art/data before public release (DEC-REPLAY-INTEGRATION item 3).

### Follow-ups

- **Proposal —** add Wisdom/Lotus map markers only after verified local coordinates and provenance exist; current replay bundles have power/bounty coordinates only, so the others stay omitted (DEC-LIVE-SECOND-MONITOR).
- **Done 2026-11-25 —** domain cards refreshed (0 stale at this commit); the 15 remaining validator warnings are coordination-ledger claims that need the owner's per-claim decision.
- **Pending owner —** publish `news.json` to `kohbor-updates` if the optional news column is wanted; 404 remains permitted for the closed alpha (DEC-ALPHA-SUPERUSER).

## Integration gap

**Corrected 2026-11-30.** The 2026-11-25 gap (296 commits ahead of `main` at `e4ac981`) is closed: PR #88 (`50794d29`) and PR #89 (`d541dcb5`) merged the integration branch into `origin/main`. At `f1f0062e` the integration line is 26 commits ahead of `origin/main` and 1 behind (the merge commit), per `git log origin/main` on the local remote-tracking ref. Merging to `main` remains an owner action.

## Backlog status

The rows below preserve task-level gate history. A row marked passed does not mean its sprint, requirement or native/live acceptance gate passed. `Commit` records the source commits; current integration status and remaining owner gates are summarized above.

| Task | Status | Report disposition | Commit |
| --- | --- | --- | --- |
| S0-1 `tools/gate.py` | passed the gate | DONE; the worker could not run the validator in its sandbox, the lead reran `--quick` | `ca9632e` |
| S0-2 `tools/update_manifest.py` | passed the gate | DONE; the lead removed a self-exclusion hack and refreshed the manifest | `c339a82` |
| S0-3 failing intake tests | passed the gate (T-L-R 1) | Two rounds (scope and resource admission); lead ran the red tests | `ee34192` |
| S0-4 make S0-3 pass | passed the gate (T-L-R 2) | Three rounds: hero/menu, bounded read (5 s socket timeout, per-read), baseline rules | `e37bd2b`, `98c7f70`, `5e20bb3` |
| S0-5 review | passed (T-L-R 3) | Findings accepted and turned into tests/fixes; one finding (mismatch advances sequence) left as a spec ambiguity | `064ada5` (tests) |
| S0-6 containment and cold offline tests | passed (L-R) | Cold-start tests, a containment seam and failure-injection tests; native proof still open | `e27bf86`, `b4bdbd0`, `144ed49` |
| S0-7 locale settings | passed (L-R, review then fix round) | Review found three major issues; fixed | `0552d9c` |
| S0-8 cost and limits | done | AGENT-WORKFLOW section 7.1; token use not measured | see the commit that adds this row |
| S1-1, S1-2 detector and arbiter tests | passed (T-L-R 1) | 20 red tests; the worker could not compile (resource admission), the lead ran them red | `6c44321` (API stub), `fd369af` |
| S1-3 detector and arbiter | passed (T-L-R 2) | DONE; 20 tests pass | `ace21a0` |
| S1-4 review and fix round | passed (T-L-R 3) | Six defects and one spec gap found by reading; five fixed with regression tests, two points kept by decision (first blood availability is a host status matter; a gap of untrusted ticks inside the danger window) | `15f62d4` |
| S1-5 admission counters, replay tool | passed (L-R) | First run BLOCKED because the lead's lane lock named the previous task; second run DONE. Collector-session input and `--expect-kills` added in S1-5c | `e387fad`, `f1472dd` |
| S1-5d death counter and kill_streak | passed (L-R, evidence-driven) | Replay of six owner sessions showed `alive` is not a death signal; the rule now uses `player.deaths` and the game's `kill_streak` | `2a42645` |
| S1-6 host feed and event availability | passed (L-R, R2 read by the lead) | runtime-status 1.1.0 adds `events`; `first_blood` reported unavailable (E-1 open) | `9c8faf1` |
| S2-1, S2-5 package and trust tests | passed (T-L-R 1) | 149 red tests (hostile container, descriptor, WAV/WebM, trust); Terra needed a resumed run for the whole matrix; the lead compiled and ran them red | `879e55d`, `bdbd22a` |
| S2-2 install and activation tests | passed (T-L-R 1) | 57 red tests (crash at every step, recovery, idempotency, resolve); two runs | `0b0da35` |
| S2-3 package reader and store | passed (T-L-R 2, three parts) | S2-3a pure modules, S2-3b bounded ZIP reader, S2-3c store; two test fixtures were wrong and were corrected by the lead | `bd93c1d`, `0ff55e0`, `d69b3ce` |
| S2-4 review | passed (T-L-R 3, read-only) | One blocker (flush before commit), six should-fix, two nits; seven accepted, F2 parked (renderer probe), F8 rejected (bounded) | `bb160da` |
| S2-6 authoring tool | passed (L-R) | `kohbor-pack-build`; never fabricates a video; no WebM exists yet for the owner's clips | `3a907ad` |
| S3-1 native audio spike | passed (L, silence only) | `wasapi` 0.26.0 recommended; device loss and acoustic latency NOT_RUN (owner action); owner endpoint names not committed | `7bc68b1` |
| S3-2..S3-3 audio owner | passed (T-L-R, review, fixes) | 128 tests; one blocker found by review (device may outlive the deadline) turned into the single-slot Sink contract | `bc77aff`..`4961048` |
| S3-3b WASAPI sink | passed (L-R) | shared event-driven stream; 3 device smoke tests with digital silence passed on the owner's machine; the lead reverted an unrelated Cargo.lock downgrade | `5501472` |
| S3-5 host critical path (5a..5i, 5k) | passed (T-L-R / L-R, R2 read by the lead) | design by Fable 5.2 (docs/design/S3-5-HOST-CRITICAL-PATH.md); 379 host tests; readiness reports not_ready/MEDIA_UNMAPPED until authorized critical media exists | `24edbe2`..`c9ba858` |
| S3-8 audio-only bindings | passed (L-R, R2 read by the lead) | media-manifest 1.3.0 (DEC-PACK-AUDIO-OPTIONAL-VISUAL) | `8b70f6f` |
| S3-5j kohbor-media protocol and probe state | passed (L-R, R2 read by the lead) | protocol worker, probe timers with injected time | `70af0b9` |
| S3-5l host wiring (threads, commands, protocol registration, status, shutdown, CSP) | passed (L-R, R2 read by the lead; independent review S3-7a BLOCK, blocker fixed) | readiness still `not_ready/MEDIA_UNMAPPED`; no device, native or live run | `bac6d0c` |
| S3-5k/5m renderer: pack manager, audio history, media status panels | passed (L-R, synthetic UI on mocks; tsc and 91 unit tests) | presentation only | `ed431d7`, `8ab8d94` |
| S3-6a latency harness stage A | passed (L-R; synthetic, engineering fixture) | 300 samples, receipt INDETERMINATE; QUALITY-001 stays NOT_RUN; the test is `#[ignore]` (about 10 minutes) and the final receipt is in `docs/delivery/evidence/s3-6a/`; see S3-5 design section 13 | `77277b2`, `45fecf2` |
| S3-6b native silence hook and stage B | passed (L-R, R2 read by the lead; independent review BLOCK then fixed: seqlock probe, trigger binding, smoke mode writes nothing) | feature `latency-probe` (off by default) in `kohbor-audio-native`; 300 samples through the default render endpoint with an all-zero clip, shared mode; receipt `native`, `INDETERMINATE`, in `docs/delivery/evidence/s3-6b/`; T3'' is the first render service, not audible; QUALITY-001 stays NOT_RUN | `c3d3e25`, `6333241` |
| S3-7 review of S3-3/S3-5, F2/F3, RTM | passed (T-L-R 3, two read-only reviews S3-7a and S3-7c) | Two blockers/should-fix rounds fixed (bounded shutdown, bounded inspect, protocol mutex and join, handle type check, legacy mutator gate); origin/authority of `kohbor-media` and F2/F3 recorded as open risks in S3-5 design section 13; RTM refs refreshed | `42ed063`, `45fecf2`, `1f41c67` |
| MVP-1 W0 scaffold | done | lead: crate stubs, host wiring, GsiView/ResourceView, gate `--quick` green | `a8ae04d` (branch `mvp1/base`) |
| MVP-1 W4 observation boundary | passed (L-R, review: stream-fencing finding parked, see card) | 113 tests pass (62 capture, 51 vision); `kohbor-vision` is not used by the MVP host | `7df30bc` |
| MVP-1 W2 capture native | passed (L-R, review then fix round, R1) | DXGI Desktop Duplication grabber, 1080p profile only; probe run once by the lead on the owner's machine (native observation, not an acceptance measurement) | `22a7510`, `d17ce80` |
| MVP-1 W6 minimap pixel CV | passed (L-R, review then fix round) | non-ML colour-ring counter; synthetic tests only; accuracy on real pixels UNKNOWN until the owner's dumps are replayed | `76c5917` + fix |
| MVP-1 W5 risk rules | passed (L-R, review then fix round) | Danger Meter 0..3 or unknown, four vision events, all thresholds PROPOSED, no score/ETA; ALERT-002/003 formula requirements are NOT implemented by this slice | `411476c` + fix |
| MVP-1 W3 capture host | passed (L-R, two reviews, R2 read; third-round fixes by the lead) | capture thread, T0 raw-byte channel, status/risk/resource events; fake-source tests only | `d83d3dc` + fixes |
| MVP-1 W7 Live tab | passed (L-R, review then fix round) | Live tab, Danger Meter, enemy count (experimental), risk strip, resource readout; unit tests and typecheck only | `a4ff0bc` + fix |
| MVP-1 integration | gate passed on `mvp1/integration` | merged with origin/main (overlay slice, PR #14); no live, native-acceptance, installer or acoustic evidence | see branch |
| post-MVP: capture fps | deferred by owner (accept 16-30 fps for MVP) | capture fps decays 30->16 in match, timeouts 0, cause unmeasured (wake lateness vs publish path); instrument then. Evidence: 2026-11-14 log, timeouts_per_s 0, grab_ms_mean 0.5-4 ms, analysis ~1 ms, sent_fps = grab_fps; instrumentation task cancelled, nothing committed | none |
| DATA-007 GSI fifteen blocks (DEC-GSI-FIFTEEN-BLOCKS-20261205) | gate run by the lead on `host-core/gsi-fifteen-blocks`, not committed | T-L-R: test worker (3 rounds: claim handoff, fixture classification, map.matchid back to ADMISSION), general worker PARTIAL (could not run cargo in its sandbox; lead ran every check); lead fixes: player.steamid back to ADMISSION, capture-tool redaction of league.match_id, chat text and wearables with a test, spec stale sentence. Synthetic evidence only; no native or live run of the 15-block config | none |

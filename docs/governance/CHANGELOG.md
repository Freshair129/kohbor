---
title: "Documentation Changelog"
doc_id: "CHANGELOG"
status: draft
version: "0.1.0"
updated: "2026-12-01"
owner_role: "Governance (integration owner)"
approval_status: "not_approved"
authority: "Documentation changelog of the baseline. Each entry reports a change recorded elsewhere (DECISION-LOG, the requirement registry, the changed documents); the changelog itself decides nothing. It is not the product release changelog (root CHANGELOG.md)."
---

# Documentation Changelog

## 0.3.8 — 2026-11-21

- 2026-12-20: open points O-12 to O-14 of the orb ring and interface-sound change request closed (DEC-VOICE-ORB-O12-O14-20261220, owner words "ตอบ O-12 O-13 O-14 ตามที่แนะนำ"): O-14 the orb ring gets the closed voice state through an in-app event, with no change to `contracts/runtime-status.schema.json`; O-12 and O-13 are recorded as source reading (the global mute silences the voice lane; an event-less sound can sit under the Kohbor level and mute; C6 needs its own engine admission path). No requirement text changed; no code, build, sound or spend authorised; all evidence NOT_RUN.
- 2026-12-20: open points O-5 and O-8 of the orb ring and interface-sound change request answered by the owner ("ตอบ O-5 O-8 ตามที่แนะนำ", DEC-VOICE-ORB-O5-O8-20261220): UI-045 states a fixed ring width in every state (no microphone-level width; VOICE-005 unchanged), and a C6 interface sound is a log line only, with no audio outcome record (VOICE-006, EVENT-AUDIO-SPEC 0.3.12; `contracts/audio-outcome.schema.json` unchanged). No code, build, sound or spend authorised; all evidence NOT_RUN.
- 2026-12-19: requirement UI-045 (passive voice indicator on the edge orb) added, UI-009 gains a one-sentence exception pointer, VOICE-006 extended with the interface-sound (C6) rules, and EVENT-AUDIO-SPEC section 4 gains the sixth class (version 0.3.11); applied under the same baseline version from the draft of `governance/records/2026-12-18-cr-voice-orb-ring-and-interface-sound.md` on the owner's instruction "แก้ requirement จริงตามร่างได้เลย" (DEC-VOICE-INGAME-INTERACTION-20261216, DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218, DEC-VOICE-ORB-O6-O11-20261218 and DEC-VOICE-ORB-APPLY-20261219). UI-041 of the draft became UI-045 because UI-041 to UI-044 were taken by the Analytics Profile views; the ring-width-follows-microphone sentence (O-5) is left out. No code, build, sound or spend authorised; all evidence NOT_RUN.
- 2026-12-18: requirement UI-002 acceptance text aligned with the reduced-card statement already on main (DEC-LIVE-RESPONSIVE-20261216): the opening clause now says the ten cards and the minimap pane fit in one of the three arrangements, the equal-height columns apply to arrangement A, each card is full or reduced, and the window-too-small state appears only below the smallest box the statement defines. Owner said "ร่างให้ดู" then "ต่อ" in chat on 2026-12-18 after reading the draft; wording only, no new threshold, verification NOT_RUN.
- 2026-12-17: requirement UI-002 amended (header status chips while Dota 2 is closed; DEC-HEADER-CHIPS-DOTA-CLOSED-20261216, owner said "ตอบตามที่แนะนำ" to the lead session on 2026-12-17 about the five recommended answers, relayed by the lead; wording awaits the owner's read; no new threshold, verification NOT_RUN).
- 2026-12-16: owner-approved CR DEC-LIVE-RESPONSIVE-20261216 amends UI-002 and UI-017 for measured-box Live arrangements, reduced cards and failure behavior; UX-SPEC records design conventions, and SRS, RTM and scenarios are regenerated. The owner approved the design and confirmed this wording in chat. The mock is a drawing with synthetic data, not application evidence; nothing is verified. Record `governance/records/2026-12-16-cr-live-responsive.md`.
- 2026-12-16: required sign-in gate (DEC-REQUIRED-SIGNIN-GATE-20261216, owner statements of 2026-12-16 relayed by the lead): CORE-001, ACCOUNT-005, ACCOUNT-006, PRD rule 1, SECURITY-PRIVACY rule 14, ACCOUNT-REGISTRATION-UX (section 6.11, gate screens G1 to G10 in unreviewed Thai), TEST-PLAN TP-01, NFR, UAT-01, the SRS persona row and FEATURE-CATALOG reworded under the same baseline version; the trigger is the build flag `required-signin` (off by default, on for alpha.6 after its slices pass and the owner's native test). Drafted by an agent, awaiting the owner's read; no code, build or release authorised; record `governance/records/2026-12-16-cr-required-signin-gate.md`.
- 2026-12-16: requirement UI-002 amended (Live Idle Board when no match is in progress; ten cards only in draft, pregame, live and post-game; summary collapses into a last-match card) from the owner's acceptance of the 8 design recommendations (DEC-LIVE-IDLE-BOARD-20261216); applied on a branch under the same baseline version, with UX-SPEC, USE-CASES, TEST-PLAN and UAT-PLAN sentences; the wording awaits the owner's read; no code, build or spend authorised; record `governance/records/2026-12-16-cr-live-idle-board.md`.
- 2026-12-18: requirements UI-041 (Profile › Matches), UI-042 (Profile › Heroes), UI-043 (Profile › Records) and UI-044 (Profile › Activity) approved by the owner (“อนุมัติตามแนะนำ”) and applied under the same baseline version, with UI-028, UX-SPEC and a dated amendment on DEC-ANALYTICS-PARITY-20261211; no minimum number of matches, the six metrics only; no code, build or spend authorised; record `governance/records/2026-12-18-cr-analytics-profile-views.md`.
- 2026-12-16: requirements UI-038 (Builds tab), UI-039 (Lanes tab) and UI-040 (Focus tab) approved by the owner (“ตามแนะนำ (J-1)”) and applied under the same baseline version, with UI-029, UI-030, UI-023, UI-024, UX-SPEC and a dated amendment on DEC-ANALYTICS-PARITY-20261211; no code, build or spend authorised; record `governance/records/2026-12-16-cr-analytics-focus-builds-lanes.md`.
- 2026-12-15: requirement UI-037 (Analytics Performance tab, N_perf_min = 3) approved by the owner (“ทั้งหมด”) and applied under the same baseline version, with UI-029, UX-SPEC and a dated amendment on DEC-ANALYTICS-PARITY-20261211; no code, build or spend authorised; record `governance/records/2026-12-15-cr-analytics-performance-tab.md`.
- 2026-12-12: CR-8 applied under the same baseline version (Analytics privacy wording, badge, entitlement mapping; UI-028, UI-022, SUB-001 and a decision amendment); deferred; no build or spend authorised.
- **Analytics sections and match page (owner approved the design 2026-12-11; same baseline version):** adds DEC-ANALYTICS-PARITY-20261211; amends UI-021 (the three-region workspace becomes the Playback tab, lane cards move to the Lanes tab when it opens, the match list is the Matches library), UI-023 (content moves to the Overview, Scoreboard, Graphs, Log and Focus tabs) and, for placement only, UI-022 and UI-024; adds UI-028 to UI-036 (section frame, ten-tab match page, Overview, Scoreboard, Log, Graphs, Maps, Profile › Maps, visual modules) for phases 0 and 1, with unbuilt tabs disabled. The wording of the new rows is an agent draft that the owner confirmed on 2026-12-11 (“ยืนยันข้อกำหนดตามที่แนะนำ”). DGM-017 is redrawn; PRD, SDD, SRS, RTM, Gherkin, UX-SPEC and the INDEX are aligned. No code, threshold, retention or privacy decision changes; runtime and native evidence remain NOT_RUN.
- 2026-12-12: change requests CR-10 to CR-15 applied under the same baseline version (dated decision amendments, optional contract fields and proposed schemas, online UX states, five diagram updates, the online-services domain, roadmap Phase F and eight risks); all deferred; no build or spend authorised (DECISION-LOG 0.3.50).
- **Commerce and production hosting in the store and backend designs (owner approved CR-STORE-BACKEND-PRODUCTION on 2026-12-12, "อนุมัติตามแนะนำ"; same baseline version):** STORE-PACK-DELIVERY and BACKEND-STACK 0.2.0 add deferred commerce audience and kinds, the entitlement snapshot, proposed STORE-013 to 016 and a production hosting section. Alpha unchanged. No build or spend authorised.
- **Dated amendments to older decisions (owner approved CR-DATED-AMENDMENTS-OLDER-DECISIONS on 2026-12-12, "อนุมัติตามแนะนำ"; same baseline version):** dated entries on DEC-TOPBAR-CV, DEC-ANALYTICS, DEC-AI-PROVIDERS, DEC-COACH-REVIEW and DEC-PICK-STATS, and one sentence on VISION-005. Original text kept. No build or spend authorised.
- **SECURITY-PRIVACY for the online service (owner approved CR-SECURITY-PRIVACY-ONLINE-SERVICE on 2026-12-12, "อนุมัติตามแนะนำ"; same baseline version):** SECURITY-PRIVACY 0.3.10 adds the deferred Kohbor online service route column, Kohbor Online consent, memory, voice-audio and improvement consents, account-before-use authority, online data store persistence, erasure, export, processors and age band; all deferred until the online service is released. No build or spend authorised.
- **Account before use, Kohbor Online data and server-side requirement families (owner approved CR-ONLINE-ACCOUNT-AND-SERVER-DATA on 2026-12-12, "อนุมัติตามแนะนำ"; same baseline version):** PRD rules 1, 4, the voice rule, non-goals and scope rows amended; PN-021 to PN-023 added and PN-001, 006, 007, 008, 020 reworded; CORE-001 and ACCOUNT-002, -005 to -009 and SOCIAL-001 amended (sign-in before use takes effect when the online service releases; the alpha keeps optional sign-in); 15 new deferred requirements ONLINE-001 to 005, COUNSEL-001 to 003, SUB-001, AGENT-001 to 004, WALLET-001 and 002; CMP-ONLINE and CMP-COUNSEL added to the SDD; DEC-GUEST-PEER superseded. No build, price, provider or spend authorised; no new requirement enters the MVP gate.
- **PRD rule 8 replaced by capability gating (owner approved CR-RULE8-CAPABILITY-GATING on 2026-12-11, "อนุมัติตามแนะนำ"; same baseline version):** under DEC-MON-MODEL-20261211 a paid entitlement may gate a server-produced capability but never the protected set (local core, core alerts and local cues, installed packs, consent and data permissions); a match keeps the entitlement it began with. PREMIUM-001 to 003 amended (the planned 7-day lease, 24 h refresh and 2-installation numbers left the requirement text and moved to the open DEC-MON-ENTITLEMENT-AUTHORITY), PREMIUM-004 and 005 and PN-020 added, PN-012 extended; DEC-PREMIUM superseded. UX-SPEC section 7, SDD CMP-ENTITLEMENT and section 11, SAD, FEATURE-CATALOG, TP-12 and UAT-12 aligned; SRS, RTM and Gherkin regenerated; no diagram source changed (DGM-017 lists PREMIUM-003 and its notes were not re-read). All PREMIUM requirements stay deferred (M7) and NOT_RUN.
- **UI-004 and UI-005 retired (decided by Fable 5.2 at the owner's request; accepted by the owner in chat on 2026-11-30; same baseline version):** both IDs kept with retired text, superseded by DEC-SESSION-MONITOR; their safety rules moved into UI-017's failure behavior; UI-006 acceptance loses the inspector step. SRS, RTM and scenarios regenerated; UX-SPEC 0.3.15 (sections 5, 7 note, 10) and USE-CASES JRN-008 updated; DGM-017 unchanged (it shows no inspector). Also recorded the same day: DEC-RISK-DETAIL decided (gate B), the DEC-CRITICAL-MEDIA amendment (authorized clip list `contracts/critical-media-authorized.json`, reason `MEDIA_UNAUTHORIZED`, error catalog 1.3.0) and DEC-EVENT-AUDIO decided as proposed (E-2 confirmed; `first_blood` stays unavailable; no code change).
- **Opt-in replay fetch (owner approved CR-REPLAY-AUTOFETCH on 2026-11-27, “Approve as recommended”; same baseline version):** added DEC-REPLAY-AUTOFETCH and MEM-008: an off-by-default switch that, after the player's own match, looks up the replay on OpenDota with the in-memory match ID, downloads it from Valve's replay host, decompresses it (Zstandard, measured) and parses it locally; the download is deleted after parsing. MEM-007's no-network rule and UI-002's match ID use are amended for this fetch only. REPLAY-PIPELINE and UX-SPEC aligned; SRS, RTM and Gherkin regenerated; no diagram change; MEM-008 stays NOT_RUN.
- **Post-game summary breakdown (owner approved CR-POSTGAME-BREAKDOWN on 2026-11-27, “Approve as recommended”; same baseline version):** added DEC-POSTGAME-BREAKDOWN and amended UI-002: the post-game summary gets a result banner with the match ID (copy action; from the linked replay bundle or the session's in-memory GSI value; never logged or persisted from GSI), a hero header with benchmark comparison only under the OpenDota opt-in, final inventory, Summary/Timeline/Replay tabs, hero cards that keep their last observed state, and Stage 2 embedding the UI-023 summary blocks. Gold sources and hero damage stay out. UX-SPEC and REPLAY-PIPELINE aligned; SRS, RTM and Gherkin regenerated; no diagram change; UI-002 stays NOT_RUN.
- **Analytics match summary requirement (owner approved CR-MATCH-SUMMARY on 2026-11-26, “Approve as recommended”; same baseline version):** added DEC-MATCH-SUMMARY and UI-023 (P1, M5, PN-008, CMP-READMODEL) for the summary tab built on 2026-11-26: header, 5 v 5 hero cards, advantage chart, buildings lost, lane results, team scoreboards with items, draft and key moments, all from the local replay digest, with missing values shown as unknown and never inferred. The summary files move from UI-021's implementation references to UI-023. SRS, RTM and Gherkin regenerated; no diagram change; UI-023 stays NOT_RUN until the owner-run native receipt.
- **Owner decisions and deck draft strip:** DEC-CRITICAL-MEDIA now selects existing announcer-pack clips for critical gank, danger and risk-revision alerts; rights-team handling remains an unverified owner statement, and readiness requires owner confirmation of the prepared clip list. Visual-only and synthesized fallbacks are not selected. DEC-RISK-DETAIL remains open with the team-draft/owner-review approach and its informational-only interim behavior.
- **Draft Bar requirement:** added PN-015 and extension requirement UI-012 for the ten-slot Live-page strip during HERO_SELECTION, STRATEGY_TIME and TEAM_SHOWCASE. Support is limited to 1920×1080 at 100%; values stay in memory and the control window, with no overlay, log, disk or network sink, and clear at match end, session change and exit. Owner-played accuracy remains NOT_RUN. Existing requirement statements were preserved.
- **Diagram refresh:** updated DGM-002, DGM-004, DGM-005 and DGM-017 sources and regenerated SVGs and the offline atlas for the edge orb/mixer and per-app volume, draft capture and pick views, external-route boundary, and first-run GSI setup prompt. Diagrams remain descriptive, not implementation or acceptance evidence.

## 0.3.6 — 2026-11-11

- **ACCOUNT-001..010 and alpha authentication deviation (owner statements 2026-11-22; same baseline version):** added the ten ACCOUNT requirements from ACCOUNT-IDENTITY-REVIEW section 4.1, mapped them to existing needs and CMP-SOCIAL, and regenerated SRS/RTM/scenarios. DEC-ALPHA-AUTH-DEVIATION records Supabase Auth storing email/name/picture and issuing alpha sessions/tokens as a time-limited exception to ACCOUNT-002/005/007; it ends at the Kohbor broker switch, after which alpha testers' Supabase Auth users must be deleted. The owner's words were "Add ACCOUNT-001..010" and "Keep text, log deviation"; this is an owner statement, not legal or security review. DEC-PRIVACY-LEGAL stays open; remaining section 4.1 amendments remain queued. No build or acceptance evidence is claimed.
- **ACCOUNT-008 deletion ledger (owner statements 2026-11-21 and 2026-11-22; same baseline version):** ACCOUNT-008 no longer says "keeps no tombstone"; it now allows exactly one deletion-ledger entry (keyed login-identity hash and deletion time, outside the restored database, replay limited to accounts created before the deletion, purged after 30 days and not while an earlier backup remains), as confirmed in ACCOUNT-DATABASE-DESIGN 14.2. DEC-DELETION-LEDGER records it; SRS/RTM/scenarios regenerated; implementation refs now cite the broker deletion and ledger code. Not legal or security review; no new acceptance evidence is claimed.
- **Remaining ACCOUNT-IDENTITY-REVIEW §4.1 actions (owner statement 2026-11-22; same baseline version):** added the CORE-001/CORE-003/ALERT-001 worker note and updated their acceptance/failure checks; extended SOCIAL-001, PEER-007 and PEER-009 with matching acceptance/failure checks, including the confirmed nonce allow-list; closed the credential-storage and account-cache lifecycle items in SECURITY-PRIVACY using review rules 12–14; added only the code-backed account-token issuer and friend-code prefix to product-identity.json; recorded DEC-ACCOUNT-REVIEW-APPLIED. No relay-ticket issuer value exists in shipped code, so its value is proposed in the worker report and omitted from the manifest as instructed. The owner reviews wording before commit. No implementation evidence or build acceptance is claimed; all affected requirement new_build_status values remain NOT_RUN. This is an owner statement, not legal or security review.
- **Edge orb and hero pick stats (owner approved the CR draft on 2026-11-20, same baseline version):** DEC-EDGE-ORB and DEC-PICK-STATS add PN-013/UI-009 and PN-014/UI-010/STATS-001–003 as extensions. Allocate the orb to M3 alongside the overlay and the pick card and stats to M6 alongside consented service work. Those are planning targets. The orb needs the native focus spike before panel work. The pick card needs two measured owner screenshots and v2 waits for Draft Bar 5b. Draft Bar projection 1.1.0 adds local display of admitted heroes and derived numbers in the pick card. Names stay deck-only. The public stats route defaults off and sends only the own hero ID and optional manual bracket. Revocation deletes the stats cache. No runtime migration is required for these designs. Document rollback is by reviewed inverse change. Runtime disabling is through the orb off switch and stats consent. Diagram views DGM-002/004/005/017 await source and image regeneration together.

- **Progress chase, Stage 0 (owner approved 2026-11-14, relayed; same version, tooling only):** claim tags (`claim.py --tag`, `tag`, `renew`, `close --done-tag/--open-tag`, new `tools/tagpool.py`), tag checks T1 to T4 in `check_claim_scope.py` (report-only; fail under `--enforce`, which the sprint-exit gate already uses), `progress_map.py --ref` and `--chase` (the chase list), unreadable claim files listed instead of skipped. [Progress Map](PROGRESS-MAP.md) 0.5.0 (also a theme to epic toggle in the Roadmap view: product needs and domains over the same tasks); Stage 1 wording is only proposed ([proposal](proposals/PROGRESS-CHASE-STAGE1-PROPOSAL.md)); AGENTS.md and AGENT-WORKFLOW.md are unchanged.
- **Progress map: roadmap hierarchy (owner request 2026-11-14, relayed; same version, tooling only):** [Progress Map](PROGRESS-MAP.md) 0.3.0 replaces the roadmap board with overall, phase, sprint and task (requirement) computed from SDP, SPRINT-ROADMAP, the registry, the test plans and git; verified is counted separately from built-not-verified; checkboxes tick only with data; missing criteria show unknown.
- **Progress map restyled as Mission Control (owner request 2026-11-14, relayed; same version, tooling only):** [Progress Map](PROGRESS-MAP.md) 0.2.0: six views (overview, mind map, roadmap board, decisions, agents and work, builds) in an offline dark glass dashboard; builds are hashed by the generator and matched to release receipts; the page template moves to `tools/progress_map_template.html`. No reference code was copied.
- **Banner-lab build worker (owner decision 2026-11-14, relayed; same version, process records only):** the default banner-lab build worker is `gpt-6.1-sol` (`sol-xhigh`, now owner_chosen); `astra-high` stays registered for UI design mockups; new `DEC-BANNER-WORKER`; registry text 0.2.1; banner-lab card 2. A worker choice, not a taste pass.
- **Alpha/beta backend stack recorded (owner statement 2026-11-14, "ตามนั้นเลย", relayed; same version, documents and records only):** new [Backend Stack](../design/BACKEND-STACK.md) (base text by the `codex-backend` session, extended by the governance session); `DEC-ACCOUNT-ORIGIN`, `DEC-STORE-HOSTING`, `DEC-STORE-SCOPE` and `DEC-GOOGLE-PROJECT` become provisional (alpha/beta part decided, production open); new `DEC-FRONTEND-HOSTING` (decided: Cloudflare Pages, built host-agnostic); Store design 0.1.1. Nothing is provisioned, hosted or paid for; every provider fact is unverified.
- **Progress map generator (owner request 2026-11-14; same version, tooling only):** `tools/progress_map.py` writes one self-contained offline HTML mind map of every project area with statuses derived from the real sources; rules in [Progress Map](PROGRESS-MAP.md); tests in `tools/tests/test_progress_map.py`. The page is generated outside the repository and never committed.
- **Store and pack delivery design (owner authorised design 2026-11-14; same version, design only):** new [Store and Pack Delivery Design](../design/STORE-PACK-DELIVERY.md), agent proposal. Covers the catalog and entitlement architecture with short-lived signed downloads, the store data model against the account allow-list, offline-verifiable receipts and a signed revocation list, installed packs as permanent local installs, failure modes, a capacity sketch, alpha versus production, the payment boundary, Store UI states and the build order. Nine open decisions added (`DEC-STORE-*`). Nothing is built, hosted, priced or paid for; every external fact is unverified.
- **Resource budget, corrected (owner statements 2026-11-13, relayed; same version): QUALITY-002 has no RAM or VRAM limit yet.** The owner allowed GPU processing (preferred to CPU for the vision path) and first named a rough 2 GB, then corrected: no limit until the first measured numbers show what the app uses ([DEC-RESOURCE-BUDGET](DECISION-LOG.md), provisional, limit pending measurement). QUALITY-002 now: every 1 s normalized app-group CPU sample ≤10% (unchanged); full Working Set and, when the GPU is used, VRAM are measured and reported with raw receipts and have no pass/fail limit until the owner sets one from the first baseline; an unmeasured value is unknown. The earlier 900,000,000-byte ceiling is withdrawn. This **replaces a previous version of this entry** (a fixed 2,000,000,000-byte RAM and VRAM limit, commits `b9f7e78` and `9a71bb9`, merged as PR #12). Updated: requirement registry, SRS, RTM and scenarios (generated), PRD, NFR, TEST-PLAN TP-13, SAD, SDD, DDD, the design notes, the Decision Log, the vision-risk card, `contracts/runtime-status.schema.json` (no bound on `working_set_bytes`; `over_budget` stays a reserved state that is not emitted; no version bump, a relaxation for the interface owner to confirm), `containment.rs` and `status.rs` (no memory limit: memory no longer enters the CPU soft throttle and is never reported over budget) and the renderer's resource text. Not updated: diagram DGM-003, its catalog entry and `docs/diagrams/INDEX.html` still show the withdrawn 900,000,000 bytes (the offline renderer is not installed). GPU follow-up: DEC-MODELS may choose a GPU-based inference runtime for the vision path (REMAINING-SYSTEM-DESIGN section 1.7); its admission gate, the CPU cap and the reporting rules are unchanged.

M1 has started. The first host slice is in `apps/desktop` (Tauri v2); details in [M1 Status](../delivery/M1-STATUS.md).

- **Pins:** Tauri 2.12.5 (CLI/API 2.12.4), pnpm 12.18.0 through corepack, React 19.3.1, Vite 8.3.5, @vitejs/plugin-react 6.1.2, TypeScript 7.0.2, windows 0.61.3 and jsonschema =0.59.0 (tests only).
- **Supply-chain policy:** pnpm `minimumReleaseAge` is 14 days (`apps/desktop/pnpm-workspace.yaml`). Versions published within the window were downgraded.
- **Containment:** a Job Object with a 10% hard cap, set up before the WebView starts, plus a per-second sampler and soft throttle.
- **Secrets:** DPAPI protects the intake token and the installation key.
- **Owned GSI config:** setup skips ports claimed by other configs and never overwrites a changed file.
- **Intake server:** loopback only, body limit, strict JSON, token check and rate cap.
- **Read model:** `runtime_get_status` and `own_snapshot` commands, and the Command Deck Overview UI.
- **Ran on the development machine:**
  - 33 tests pass and clippy is clean;
  - the release build succeeds;
  - the host and all 6 WebView2 processes were confirmed inside the job, with about 381 MB Working Set.
- **Not run:** live-game, certified-matrix and acceptance runs.
- **RTM:** `implementation_refs` added for CORE-001/002/004/005, DATA-001..004 and QUALITY-002.
- **Kill tiers (owner decision 2026-11-11, same version):** `multi_kill` carries tier 2–5 and `streak` tier 3–10, taken from the event count. A package may bind one clip per tier with `bindings[].tier`; lookup takes the highest bound tier not above the occurrence, and no qualifying binding means silence. Event catalog taxonomy 1.1 (schema 1.1.0) and media-manifest 1.2.0, both additive. Five fixture cases added. No detector or player code exists yet (M2). The owner also directed that counting follows Dota 2 itself: multi-kill is a chain with at most 18 s between consecutive own kills, streak is the game's kill streak, and events of other games are not catalog events. New detector assumptions E-3 and E-4 are unconfirmed.
- **Delivery process (owner direction 2026-11-11, same version):** [Agent Workflow](../delivery/AGENT-WORKFLOW.md) defines a lead agent with Codex CLI workers (`gpt-6-luna` for general work, `gpt-6.1-terra` for tests and review), the handoff brief, the worker report schema (`tools/agent/worker-report.schema.json`) and a risk-tiered acceptance gate. [Sprint Roadmap](../delivery/SPRINT-ROADMAP.md) orders the SDP milestones into sprints with a model per task. Both are drafts and change no requirement. Only a one-line read-only prompt was run against each model; no task has gone through the workflow yet.
- **Hardening and UX pass (2026-11-11, same version):** details in [M1 Status §3.2](../delivery/M1-STATUS.md).
  - Fixed: game lookup counted one library twice; a second instance could rewrite the owned configuration; failed admission renewed freshness; the config-conflict state had no replace action; a silent poll failure left old values looking live.
  - Added: single-instance guard, in-process game detection, refusal of web-originated requests (new assumption A-10 in GSI-INTAKE-SPEC), token rotation on replace, flushed atomic writes, epoch recovery for a corrupt runtime state, stricter CSP, and a next-step panel and honest-state chips in the Overview.
  - Ran: 45 tests, clippy, fmt, the frontend build and a synthetic UI check. Not run for this pass: release build, native launch and live game.
- **Sprint 1, event detector (2026-11-12, same version):** details in [Sprint Roadmap](../delivery/SPRINT-ROADMAP.md) and [EVENT-AUDIO-SPEC §2](../design/EVENT-AUDIO-SPEC.md).
  - Added: `crates/kohbor-events` (detector and ordinary arbiter, pure, injected time), the `kohbor-replay` tool, own counters (`kills`, `deaths`, `kill_streak`, combined score) in admission, and the detector feed in the host intake path with a bounded in-memory event queue.
  - Contract: runtime-status 1.0.0 → 1.1.0, additive `events` domain (`detector`, `last_event_age_ms`, `unavailable`). `first_blood` is reported unavailable until E-1 closes.
  - Evidence-driven rule changes, proposed and not owner-approved: deaths come from `player.deaths` (the `alive` flag also goes false without a death), respawn needs a counted death, and streak tiers come from `player.kill_streak`. E-3 is confirmed to tier 4, E-4 for single and double kills, new E-5 for the death counter; E-1 stays open.
  - Ran: replay of the owner's six Mid-lane collector sessions (synthetic replay of real payloads), 154 Rust tests, clippy, fmt and the TypeScript check. Not run: native launch, live game, release build of this revision.
- **Sprint 2, verified package cache (2026-11-12, same version):** details in [Sprint Roadmap](../delivery/SPRINT-ROADMAP.md) and [EVENT-AUDIO-SPEC §7.1](../design/EVENT-AUDIO-SPEC.md).
  - Added: `crates/kohbor-pack` (strict descriptor and indexed-ZIP reader, bounded staging, WAV/WebM profile checks, atomic install, separate activation, crash recovery, trust assessment: `local_import` only) and `crates/kohbor-pack-build` (authoring tool; output outside the repository).
  - Ran: 216 pack tests and 16 authoring tests (synthetic, Windows host), clippy, fmt. Not run: power-loss durability, a real package through the app, the renderer decode probe, native playback.
  - Open: DEC-PACK-CRYPTO (signature step reports unavailable), DEC-EVENT-AUDIO (the Sprint 2 choices in §7.1 are proposals), silent WebM for the owner's clips, rights documents.
- **Sprint 3, native audio and the critical warning path (in progress, 2026-11-12, same version):** details in [Sprint Roadmap](../delivery/SPRINT-ROADMAP.md) and [S3-5 design](../design/S3-5-HOST-CRITICAL-PATH.md).
  - Added: `crates/kohbor-audio` (pure audio owner, readiness, WAV decode), `crates/kohbor-audio-native` (WASAPI sink), the host audio engine, publisher, device supervisor, prewarm table and media service, the renderer playback reducer, probe context and mute panel (on mocks). Package contract media-manifest 1.3.0: a binding may omit its silent video (audio-only bindings).
  - Decided by the owner or by the owner's delegation to agent reviews: DEC-SHARE-LIST, DEC-SIGNIN-OPTIONAL, DEC-ACCOUNT-IDENTITY, DEC-GID-REUSE, DEC-PACK-AUDIO-OPTIONAL-VISUAL (see the Decision Log; the reviews are agent reviews, not human, security or legal reviews).
  - Added (2026-11-13): the host critical path wired into the Tauri app (S3-5l: audio engine, publisher and device threads, `kohbor-media` protocol, media commands, status row, shutdown order, CSP `media-src`), the renderer pack manager, audio history and media status panels, and the S3-6a latency harness stage A (`latency.rs`, ignored 300-sample test, evidence receipt `INDETERMINATE`). Readiness stays `not_ready/MEDIA_UNMAPPED`.
  - S3-6b (2026-11-13, owner-approved native silence run): feature-gated first-fill probe in `kohbor-audio-native` and an ignored stage B harness; 300 samples through the default render endpoint with an all-zero clip gave T0 to first render service p50 7,995 µs, p95 10,101 µs, max 13,649 µs (receipt `native`, `INDETERMINATE`; not audible, not QUALITY-001).
  - Fixed after two independent agent reviews (S3-7): bounded shutdown joins, bounded `media_inspect` hashing from the opened handle, protocol mutex no longer held while the server stops, bounded protocol stop, `CANCELLED` for `gsi_setup` and `settings_patch` once shutdown starts. Accepted or open risks (kohbor-media origin, F2/F3) are in the S3-5 design section 13.
  - Ran: synthetic tests only (442 host tests and 228 kohbor-pack tests passed in the last full runs), 3 native device smoke tests with digital silence (earlier), and the stage A latency fixture (p50 198 µs, p95 1,781 µs, max 92,488 µs from arrival to sink hand-off on a developer machine). Not run: QUALITY-001 (NOT_RUN), device loss, a real WebM probe, a live match, the running application with this wiring.
- **Domain stewards, increments I0 to I3 (owner decision 2026-11-13, same version):** process only; no requirement, scope or threshold changed. Approval record: on 2026-11-13 the owner answered "agree to all" in the engineering chat session to the nine decisions of the Domain Steward design (relayed by the coordinating session to the governance session, which recorded it; not a signed record). The owner approved those nine decisions, not the text of the design document. The design file is outside the repository (`DOMAIN-STEWARDS.md` in the banner-lab workflow-design folder), was read at SHA-256 `21e1f36d26f550e64e3af18f97c4988c6aaeeb347a3749351237c21271fc5246`, and still calls itself a proposal. Its repository form is the [Domain Registry](../domains/README.md) and nine domain cards.
  - Added: every Markdown document is now linked from [INDEX](../INDEX.md) or is an artefact of one card; routing and coordination paragraphs in AGENTS.md; [Agent Workflow section 9](../delivery/AGENT-WORKFLOW.md) (claims, task-end handover, branch and worktree naming, janitor, delegated approval) and a cold-read observation (section 7.5); `tools/validate_domains.py`, `tools/janitor.py` (report only) and `tools/tests/`, wired into `tools/gate.py`; one delegation charter (pilot: governance; written by an agent, shipped disabled until the owner confirms it). Two independent agent reviews (one of the tools, one of the governance documents; agent reviews, not human) found issues that were amended; they are listed in the commit history. The I1 exit criterion (five cold-read questions per card) and the I3 exit criterion (one task run through claim, work, handover and release) are not yet met.
  - Recorded: DEC-COMMERCE-INTENT (owner statement of intent for a store and volume announcer packs; authorises no provider, price, wallet or sale). See the [Decision Log](DECISION-LOG.md).
  - Corrected: the INDEX sentence that said the RTM implementation column is empty (19 of 87 requirements carry `implementation_refs`).
  - Ran: the domain validator and 53 tool tests (synthetic fixtures) and the spec validator. These are source-class checks of documents; they say nothing about the application.
- **Agent registry, router and enforcement report (owner instruction 2026-11-13, relayed; same version):** process only. [Agent Registry](AGENT-REGISTRY.md) with `AGENT-REGISTRY.json` (10 roles, 7 model rows, 26 task types; each row carries whether the owner chose it, and no model was added or reassigned), a [Glossary](GLOSSARY.md) of domain, module, component, crate, write area and claim, `crates` and `planned_crates` in four cards, `tools/validate_agents.py` (consistency, routing query, generated taxonomy map) and `tools/check_claim_scope.py` (changed paths against the claim's write areas). Both new checks run in the gate in report mode and never fail it; `--enforce`, a sprint-exit mode and the pre-push hook (`tools/hooks/pre-push.sample`, not installed) are proposals for the owner. Ran: 72 tool tests (synthetic) and the gate in quick mode; documents-only evidence.
- **Agent registry redesign (design turn, owner instruction relayed 2026-11-13; same version):** [Agent Registry Design](AGENT-REGISTRY-DESIGN.md) reviews the first draft (18 findings, six major: approval per role instead of per route, an overstated approval label, no way to express the owner's model-by-phase instruction, a reviewer-model check that passes on unknown models, an unsupported restriction on `account`, a router that ignores domain policy), and gives the final design (registry schema 2.0.0, router content, live binding through claims, one taxonomy spine with a primary-domain rule, an enforcement ladder E0 to E5) and an implementation plan P1 to P7. Documents only: no tool, validator or hook was changed in this turn, and the first draft stays report-only until the plan is carried out. Measured for the review: 46 of 87 requirements are listed by a card; 230 of 436 tracked files have one owning write area and 204 have none.
- **Agent registry implemented (plan P1 to P6, owner instruction relayed 2026-11-13; same version):** process only. `AGENT-REGISTRY.json` schema 2.0.0 (9 profiles, 9 roles, 15 task types, 16 routes, 5 domain policies; the owner-evidence level is per route and the effective level is the weaker of route and profile; no model was added or reassigned), `tools/validate_agents.py` (consistency, `--route`, `--who`, `--brief`, `--launch` which prints and never runs), `tools/claim.py` (claims with holder, workers and base commit), a taxonomy spine in `validate_domains.py` (`Default modules`, `interface_requirement_ids`, `--map`; 87 requirements, 0 conflict, 0 unassigned; 204 of 441 tracked files have no owning write area), `check_claim_scope.py` using the claim's base commit, `-z` paths, closed-claim and `--brief` handling, a corrected pre-push template (not installed). The two new gate checks stay report-only. P7 done (agent_review by gpt-6.1-terra high, read-only, the owner's choice relayed): 16 findings, all accepted or partly accepted and fixed in one round with tests, three parts parked (see AGENT-REGISTRY-DESIGN section 7); the fixes were not re-reviewed. Not done: a sprint-exit gate mode, the brief template change. Ran: 136 tool tests (synthetic) and the gate in quick mode; documents-only evidence.
- **Agent registry: owner decisions applied (2026-11-13, relayed; same version):** process only. The owner's answers to the ten decisions are recorded in [AGENT-REGISTRY-DESIGN](AGENT-REGISTRY-DESIGN.md) sections 5 and 9. A second independent review by `gpt-6.1-sol` at the owner's instruction (agent_review) found 23 issues, all fixed with tests (section 8). `docs/delivery/AGENT-WORKFLOW.md` section 4: **two template lines added, `ROLE:` and `TASK_TYPE:` (owner-reserved file; for owner audit)**. New: `tools/run_record.py` (run records and the separation-of-duties check), `python tools/gate.py --sprint-exit` (stale cards, registry consistency and claim scope fail; the everyday gate is unchanged), governance-change routed to the lead on `claude-sonnet-5-5` with Terra reviewing. The pre-push hook is installed at F:/kohbor/.git/hooks/pre-push (report-only, shared by every worktree). Ran: 185 tool tests (synthetic) and the gate in quick and sprint-exit modes; documents-only evidence.

## 0.3.5 — 2026-11-11

M0 has started. This release adds the first source code. Application evidence beyond source and synthetic tests remains NOT_RUN.

- **DEC-NAME decided:** the technical identity is frozen in `contracts/product-identity.json`. `app_id` is `io.github.freshair129.kohbor`. Only the update origin remains open.
- **[M0 Plan and Status](../delivery/M0-PLAN.md):**
  - deliverable status;
  - scope matrix;
  - toolchain lock (Rust 1.96.0 pinned; Tauri v2 and pnpm to be pinned at the M1 scaffold; Tauri 3 alpha not adopted);
  - component-to-module map;
  - what ran;
  - the capture-spike procedure.
- **Rust workspace:**
  - `crates/kohbor-gsi`: strict JSON, owned config rendering, admission and ownership, own-snapshot 2.0.0, session continuity. 19 tests pass, including validation of produced snapshots against the contract schema. Clippy is clean.
  - `crates/kohbor-gsi-capture`: an M0 spike tool that installs a spike-only GSI config, captures redacted payloads and summarizes A-1..A-9 and E-1/E-2. It is not run yet.
- **RTM:** `implementation_refs` now point at real code for CORE-004 and DATA-001..004. Status stays NOT_RUN.
- `.gitignore` ignores `spike-out/`.
- **Capture spike, run 2026-11-11 with the owner's approval.** 10,686 payloads from one bot match; the spike config was uninstalled afterwards. Results are in GSI-INTAKE-SPEC §10.1:
  - Confirmed: A-1, A-2, A-3 (max gap 1,250 ms), A-5, A-7 for one account and E-2.
  - Consistent but not isolated: A-4 and A-8.
  - Partly: A-9 and E-1.
  - Not tested: A-6.
- **Fixes from the spike:**
  - Two extra session states, TEAM_SHOWCASE and WAIT_FOR_MAP_TO_LOAD.
  - An empty hero name during selection now counts as missing.
  - Port choice now skips ports claimed by other applications' GSI configs (another app claimed 3000).
  - Five captured-shape replay tests. Tests total 25, all passing.

## 0.3.4 — 2026-11-11

Added the first visual design proposal under DEC-VISUALS. The product owner approved its **direction** on 2026-11-11: mark, palette, type, state encodings, layout direction and the working name "Command Deck". Measured values, remaining screens and native/visual acceptance are not approved, so DEC-VISUALS stays open.

- [VISUAL-DESIGN-PROPOSAL](../design/VISUAL-DESIGN-PROPOSAL.md) records:
  - an original companion mark;
  - a dark-first palette with one teal accent, blue/orange team colours, critical/warning/stale tokens and no "safe" green;
  - IBM Plex Sans Thai and IBM Plex Mono type;
  - honest-state encodings that use shape, line and words, not colour alone.
- Four annotated artboards, sourced in `docs/design/visuals/`:
  - design tokens;
  - Command Deck Overview (waiting state with independent readiness rows);
  - Command Deck Live (sample data: field anatomy, neutral inspector, detection-versus-audio event feed);
  - the 1920×1080 overlay with no-cover HUD zones and five modules.
- `contracts/design-tokens.json` 0.1.0. Values marked `needs_measurement` must be confirmed natively.
- UI-001/002/003/004/006 link the proposal and the tokens.
- **Owner decisions (2026-11-11):**
  - **DEC-SESSION-MONITOR** turns the Command Deck Live destination into a second-screen session monitor. The enlarged minimap dominates for peripheral threat awareness, flanked by own-team and enemy hero cards.
  - **UI-002** changes from the inherited top/bottom/right topology to this layout. Its ID is kept and its basis is now `owner_decision`.
  - **New UI-008** covers peripheral threat salience: the critical map frame, single sighting marks, the stale dimming and no routine flashing.
  - **DEC-PEER-ABILITIES** adds **PEER-010**: teammate ability levels and cooldowns, behind a separate opt-in `abilities` scope. It has its own closed DTO, `contracts/peer-abilities.schema.json`, with three fixtures.
  - The registry grows from 85 to 87 requirements. PN-005 and PN-009 are updated.
  - The canvas Live board was redrawn as the Session Monitor.

Not changed:
- Requirement statements, acceptance predicates, scopes and NOT_RUN evidence.
- UX-SPEC rules.
- Runtime schemas.
- Diagrams.

## 0.3.3 — 2026-11-11

Closed the documentation gaps blocking M2 (events, audio and media). Every addition is a **proposal** under DEC-EVENT-AUDIO. The single new product behavior, health danger, was approved as proposed by the product owner on 2026-11-11 (DEC-HEALTH-DANGER). Nothing else has been approved, and nothing has been executed.

- Added [EVENT-AUDIO-SPEC](../design/EVENT-AUDIO-SPEC.md):
  - **Canonical event catalog:** 17 production event IDs plus a test-only `latency_probe`, with ranks, tunables, detectors, milestones and th/en labels. Baselines and resumes never replay achievements. The product owner confirmed the ordinary ranks not fixed by MP-02 on 2026-11-11.
  - **Health danger:** approved as proposed on 2026-11-11 and pinned by six golden traces (`fixtures/health-danger-golden.json`, replayed by the validator). It is audible only once verified critical media exists.
  - **Audio priority:** five classes (critical, correction, notice, ordinary, voice) with an incoming-versus-active preemption matrix.
  - **Prewarm and critical readiness rules.**
  - **Mute semantics:** acknowledged by the product owner on 2026-11-11. Global mute silences critical audio too, and safety audio then reports not ready.
  - **14 audio outcome codes.**
  - **Media profiles:** WAV (mono 48 kHz PCM16) and WebM (VP9/VP8, one video track, no audio track), plus a renderer decode probe.
  - **Packaging:** the descriptor/registry layout, installer-bound authority (only `local_import` until DEC-PACK-CRYPTO closes) and install contracts.
- Contracts:
  - **New:** `event-catalog.json` with its schema, and `audio-outcome`, `media-install-request` and `media-install-result` (all 1.0.0).
  - **`event.schema` 2.0.0:** renamed `instance_id`, added `session_id` and `taxonomy_version`, bound `event_type` to the catalog, and added `count`/`level`/`value_percent` to the payload.
  - **`media-manifest` 1.1.0:** added an optional `identity_audio_path`.
  - **Error catalog 1.2.0:** added `AUDIO_MUTED` and `MEDIA_PROBE_FAILED`.
- Fixtures: 17 new cases (57 total). The validator now:
  - checks catalog semantics: unique IDs and ranks, tunable bounds, re-arm side;
  - checks that the `event.schema` enum equals the catalog;
  - checks binding file roles.
- Registry: MEDIA-001..008, ALERT-001/006/007, VOICE-006 and QUALITY-001/007 now link the new spec and contracts. MEDIA-001/002/004/005, VOICE-006 and QUALITY-007 depend on DEC-EVENT-AUDIO. ALERT-007 keeps its DEC-CRITICAL-MEDIA dependency.
- The DGM-010 guard note now states that the installer, not the package, binds authority. The figure itself is unchanged.

Not changed:
- Requirement statements, failure behavior, acceptance predicates, scopes, priorities and NOT_RUN evidence.
- The 19 diagram sources and SVGs.

## 0.3.2 — 2026-11-11

Closed the documentation gaps that blocked starting M1. A readiness review found that game-state intake, ownership, session start, mode visibility, the per-field read model, runtime status/settings contracts and requirement-to-milestone mapping were missing or contradictory. Every addition is a **proposal** under the new DEC-GSI-INTAKE record. Nothing has been approved or executed.

- Added [GSI-INTAKE-SPEC](../design/GSI-INTAKE-SPEC.md). It defines:
  - the owned game configuration: location, ownership hash, contents, 1.0 s heartbeat and port persistence/restart behavior;
  - the loopback intake bounds: token authentication, a 131,072-byte body limit and a 50 requests/s cap;
  - field-level admission;
  - ownership verification, combining token authenticity with a cross-check against the platform identity;
  - session-start evidence and restart continuity, using keyed hashes and a strictly increasing epoch;
  - mode visibility ("unverified" unless the source exposes the mode);
  - the monotonic freshness clock.
  Nine assumptions about the game integration feature must be confirmed by an M0 capture spike.
- Changed own-snapshot.schema.json from 1.0.0 to 2.0.0. Each vital now carries its own `{value, availability}`, so AC-DATA-002 ("missing HP is unknown, real zero stays zero") can be expressed. The schema also encodes the fresh ≤2000 / stale ≥2001 ms boundary and keeps fields from being fresher than their snapshot. All six existing fixtures were migrated and six new cases added.
- Added runtime-status.schema.json, the `runtime.get_status` response. Its health domains are independent: intake, ownership, session, mode, resource, media, capture and account.
- Added user-settings.schema.json and settings-patch.schema.json, both 1.0.0, covering M1 fields only. Their 10 fixture cases are included.
- Error catalog 1.1.0:
  - nine GSI error codes;
  - a `message_key` localization key on every code.
- SDD §14: proposed Job Object flags, membership verification, per-second sampling, soft-throttle entry/exit (enter at ≥9.0%, exit at three samples ≤8.0%) and intra-cap thread priority. The 10% / 900,000,000-byte limits and the 8% hysteresis are unchanged.
- Requirement registry format 1.3.0: every requirement has a `target_milestone`, rendered into the SRS and a new RTM column. There are nine M1 requirements. CORE-004, CORE-005 and DATA-001/003/004 now depend on DEC-GSI-INTAKE and link to the new spec and contracts.
- Added the `gsi_config_slug` technical-identity field. It is null until DEC-NAME closes.
- Bumped the document version bindings, the evidence schema and the integrity manifest to 0.3.2. The 19 diagram sources, SVGs and atlas are unchanged and keep their 0.3.1 labels. No diagram contradicts the new text at its level of abstraction.

Not changed:
- Requirement statements, failure behavior, acceptance predicates, scopes, priorities and NOT_RUN evidence.

Review follow-ups also fixed in 0.3.2:
- Restored the spaces lost around numbers and comparison operators in 37 registry fields (for example "code1" → "code 1", "be≤10%" → "be ≤10%") and in SDD/FEATURE-CATALOG prose. The SRS section, RTM and Gherkin were regenerated. Numbers and units are unchanged.
- FEATURE-CATALOG now lists the shared base live canvas as MVP, matching PRD and UI-002. Premium details stay deferred.
- The Decision Log reconciles CORE-003 (MVP) with extension-scope accounts: it is a guard on builds that contain an account surface and adds no account feature. Its scope is unchanged.

Still open for M2: a canonical event catalog, a "health danger" detector definition and an audio priority matrix.

## 0.3.1 — 2026-11-10

Prepared the first repository baseline for **Kohbor / เกาะเบาะ** after the owner selected the name and supplied the destination repository.

- Recorded the selected display name in the identity manifest and agent handoff. Technical identifiers remain delegated and explicitly unresolved; the name selection does not close all of DEC-NAME.
- Added an implementation-readiness summary with concrete interface, data, media, risk, voice, visual, model and validation gaps.
- Clarified two use-case summaries against the existing governing design: audible correction requires admitted reappearance and the revision threshold; room joining and non-null own-data publishing have distinct prerequisites.
- Preserved all 85 requirement IDs, behavior and acceptance predicates, the 19 diagram sources/SVGs, and NOT_RUN application evidence. Updated document version bindings and regenerated derived views and the integrity manifest.
- Added repository ignore and line-ending rules for reproducible document bytes and local dependency hygiene.

This publication does not claim a completed implementation, frozen production interfaces, approved visual design, native/live acceptance or application release approval.

## 0.3.0 — 2026-11-10

Added a controlled diagram catalog and offline atlas with 19 editable Mermaid figures and generated SVGs. Replaced five embedded diagram sources with references to the controlled figures. Added context/deployment/data-flow views, critical-work sequences, source/voice states and user/release flows; linked diagrams to their governing documents, SRS IDs, open decisions and RTM rows. Added pinned rendering tools and source/output consistency checks. Existing requirement behavior, acceptance thresholds, scopes and NOT_RUN evidence remain unchanged. Diagram rendering does not certify application execution or close unresolved design decisions.

## 0.2.0 — 2026-11-10

Reorganized the package around conventional software engineering document responsibilities after review of its agent-oriented presentation.

- Added a substantive PRD with product problem, stakeholders, goals, scope, outcomes and 12 stable product needs.
- Added full SRS context and retained every existing atomic requirement in one readable SRS. The 85 IDs, obligations, failure behavior, scope, acceptance predicates and application evidence statuses remain unchanged.
- Made PRD/SRS the human requirements baseline. The JSON registry is its structured representation; generation is an editing mechanism, not a competing semantic authority.
- Established SAD, SDD, DDD, ICD and UX document roles; added architectural views, design component allocation and explicit design maturity.
- Added Test Plan, UAT Plan and a risk register. Preserved the existing NFR targets, scenarios and structural/semantic fixtures.
- Moved traceability to `docs/requirements/RTM.csv` and added product needs, design components, procedures and empty implementation/evidence references.
- Retained agent workflow instructions separately from product requirements. Updated read order, relative links and generation/validation tools.
- Advanced the structured requirement format to 1.1.0 for additive traceability fields; bound evidence templates/schema to spec version 0.2.0. Runtime schema definitions remain unchanged except document paths/descriptions.

This is a documentation revision. It adds no product approval, completed protocol decision, application implementation, native/live test receipt, certification or distribution authorization.

## 0.1.0 — 2026-11-10

Initial brand-neutral extracted draft with product scope, 85 requirement records, behavior/design notes, contracts, test designs, fixtures, delivery plan and agent handoff. Document roles and upstream product traceability were insufficiently explicit; version 0.2.0 addresses those gaps.

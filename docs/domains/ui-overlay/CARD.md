---
domain: ui-overlay
tier: B
card_version: 4
verified_at_commit: 25120d82
verified_on: 2026-12-01
verified_by: "PM subagent (OpenBot), source read only; not human or owner approval"
---

# UI and overlay: renderer, Command Deck, overlay window, visual design

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card.

## 1. Purpose and boundary

- Owns: `apps/desktop/src/**`, docs/design/UX-SPEC.md, docs/design/VISUAL-DESIGN-PROPOSAL.md, `contracts/design-tokens.json`, `docs/design/visuals/**` (two DESIGN-NOTES.md files, HTML artboards, canvas files). Renderer modules include Analytics, `EnemyTimersOverlay.tsx`, `VoiceSettings.tsx`, `VoiceHud.tsx`, `AdviceSettings.tsx` and `voiceModel.ts` (`apps/desktop/src/**`).
- Must not touch: host-core trust-boundary files (intake, secrets, containment, instance, atomic .rs, tauri.conf.json, capability files; docs/delivery/AGENT-WORKFLOW.md section 6). An overlay window needs edits to the last two, so it needs a `host-core` claim and an R2 read.
- Interfaces: `host-core` (runtime-status, own-snapshot, settings-patch); `events-audio` and `packs` (AudioPanel, AudioHistory, EventBanner, PackPanel and their parsers sit in this write area, behaviour is theirs); `vision-risk` (map, markers); `account` (Share list screens are drawings only).

## 2. Owner decisions

- Decided: DEC-SESSION-MONITOR, DEC-LIVE-SECOND-MONITOR, DEC-OVERVIEW, DEC-ANALYTICS-V2, DEC-ANALYTICS-PARITY-20261211, DEC-LANE-EXPECTATION, DEC-UX-REVIEW-20261125, DEC-ANALYTICS-LAYOUT, DEC-AI-PROVIDERS, DEC-REPLAY-AUTO-PARSE, DEC-REPLAY-INTEGRATION, DEC-POSITIONING-20261125, DEC-EDGE-ORB, DEC-PICK-STATS, DEC-TOPBAR-CV, DEC-SHOW-APP-HOTKEY, DEC-ITEM-SUGGEST, DEC-DRAFT-BAR, DEC-OWN-HERO-CARD-DENSITY, DEC-SETTINGS-LAYOUT, DEC-BANNER-WARMUP, DEC-DESIGN-SYSTEM-20261203 (F-06 applied: `--brand-edge` retired, decoration edges use `--brand-hover`, state edges use `--text`); stat-icon presentation is recorded in [DECISION-LOG](../../governance/DECISION-LOG.md); adjacent: DEC-BANNER-LAB-STYLE (banner look, does not approve tokens), DEC-SHARE-LIST (design only).
- Decided: DEC-NATIVE-EVIDENCE defines native/live evidence classes and exact-executable receipt binding; no native/live result is claimed (DEC-NATIVE-EVIDENCE).
- Decided: DEC-UI007-TAP-START-20261209 sets enemy timers to start by player tap in the in-game strip, which does not activate or focus Dota (DEC-UI007-TAP-START-20261209).
- Open: DEC-VISUALS (record still open; the proposal is docs/design/VISUAL-DESIGN-PROPOSAL.md), DEC-INTERFACES, DEC-SOCIAL, DEC-PRO-PLAYER-CARD; its data source, image rights, privacy treatment and any computed rating remain undecided (DEC-PRO-PLAYER-CARD).

## 3. Now / Next / Blocked

- Overview and Live/second-monitor layout map to [UX-SPEC](../../design/UX-SPEC.md) (UI-002, UI-016, UI-020; DEC-OVERVIEW; DEC-ANALYTICS-LAYOUT).
- Analytics UI-021/UI-022, UI-028–UI-036 and replay entry points map to [ANALYTICS-HOST-API](../../design/ANALYTICS-HOST-API.md), [ANALYTICS-LAYOUT-IMPLEMENTATION](../../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md) and [REPLAY-PIPELINE](../../design/REPLAY-PIPELINE.md); renderer modules are under `apps/desktop/src/analytics/` (DEC-ANALYTICS-PARITY-20261211). Optional OpenDota benchmarks in the compare tab remain off by default, with the live request not yet owner-checked ([HERO-BENCHMARKS](../../design/HERO-BENCHMARKS.md); DEC-POSITIONING-20261125 item 2).
- The expert lane-expectation table remains empty pending reviewed coach rows (DEC-LANE-EXPECTATION; [LANE-EXPECTATION](../../design/LANE-EXPECTATION.md)).
- AI provider controls stay hidden in normal mode and gated to Developer mode (DEC-AI-PROVIDERS; DEC-UX-REVIEW-20261125; DEC-POSITIONING-20261125).
- The Store is a Developer-mode preview; DEC-COMMERCE-INTENT records intent only, and the store, wallet and payments service remain later and unbuilt ([SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md); DEC-COMMERCE-INTENT).
- Overlay, layout editor and objective-alert modules map to `apps/desktop/src-tauri/src/overlay.rs`, `apps/desktop/src/layoutEditor/`, `apps/desktop/src/HudStage.tsx` and [S6-OVERLAY-SLICE](../../design/S6-OVERLAY-SLICE.md) (UI-001, UI-015; ALERT-008).
- Current-build owner/native acceptance and Windows measurements remain pending in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (DEC-NATIVE-EVIDENCE; QUALITY-003). The passive voice ring on the edge orb is built in source (`apps/desktop/src/orb/orbRing.ts`, `VoiceRingMark.tsx`, `OrbStage.tsx`; synthetic tests only, native and acoustic NOT_RUN; UI-045; DEC-VOICE-ORB-APPLY-20261219).
- Full re-verification at 4f72fc1e is incomplete: 106 changed write-area files and 13 changed artefacts since 25120d82 were not all re-read; the marker remains at 25120d82 (CARDS-REFRESH-B).

## 4. Open questions

- Q-UI-1 (owner: product owner, raised 2026-11-13): does the overlay carry an HP/mana own-stat row? UX-SPEC says yes, the roadmap says no (docs/design/UX-SPEC.md line 206; docs/delivery/SPRINT-ROADMAP.md lines 153 and 159).
- Q-UI-2 (owner: product owner, raised 2026-11-13; DECIDED as design direction 2026-12-03 in DEC-DESIGN-SYSTEM-20261203, choice F-04: clip master 1280x480, stage 640x240 at exactly half scale, 360x203 dropped; the code and docs/design/S6-OVERLAY-SLICE.md still describe 720x220 and the native safe-area re-measure under UX-SPEC section 8 is NOT done, so the item stays open until both are done): which banner size is binding: 360x203 clip, 720x220 stage, or 1280x480 WebM? (360x203: docs/design/visuals/s3-audio-ui/DESIGN-NOTES.md section 6 item 3; 720x220: docs/delivery/SPRINT-ROADMAP.md line 153; 1280x480: DEC-BANNER-LAB-STYLE)
- UI-014 and STATS-004 are listed in state.json; no item-suggestion code exists yet (DEC-ITEM-SUGGEST; UI-014; STATS-004).

## 5. Artefacts

Machine list: [state.json](state.json). Governing: UX-SPEC, VISUAL-DESIGN-PROPOSAL, `contracts/design-tokens.json`. Reference: DERIVED-STATS, REPLAY-PIPELINE, REPLAY-ENGINE-PROVENANCE, the replay-integration decision entry in DECISION-LOG, the two DESIGN-NOTES.md files and their artboards.

## 6. Traps and lessons

- The artboards are plain HTML or canvas sources with sample data; contrast is computed from hex, not measured, and Thai was checked only in browsers (docs/design/visuals/command-deck/DESIGN-NOTES.md section 12).
- No green "safe" and no invented value: unknown shows "—"; a failed status poll shows host-lost, not a stale "live" reading (docs/design/VISUAL-DESIGN-PROPOSAL.md section 1; docs/delivery/M1-STATUS.md section 3.2).
- Opening the inspector or detail must move the map by at most 1 CSS px; this was checked only on the mockup (docs/design/UX-SPEC.md section 4; DESIGN-NOTES section 12).
- GSI replay into the loopback intake cannot produce a demo event: admission needs the signed-in Steam id to equal the payload steamid (crates/kohbor-gsi/src/admission.rs; docs/design/S6-OVERLAY-SLICE.md section 5).
- Preview the renderer with the dev-only mock harness (`?mock=1`, mocked invoke), never by starting a second app instance next to the owner's build (apps/desktop/src/main.tsx; docs/delivery/M1-STATUS.md section 3.2).
- Overlay modules must never cover the minimap rectangle, because capture would see the overlay (docs/design/UX-SPEC.md section 8; docs/design/REMAINING-SYSTEM-DESIGN.md section 4).
- Visual-direction approval is not measured-value or native acceptance (docs/design/VISUAL-DESIGN-PROPOSAL.md section 1).
- The overlay lives in a hidden window until a banner or chip is due and cannot draw above exclusive fullscreen: Dota 2 must run borderless windowed. A demo build (cargo feature `demo` plus `KOHBOR_DEMO=1`) shares the real engine, so do not use it for a real match (docs/design/S6-OVERLAY-SLICE.md sections 4 and 9).

## 7. Who may write, how to claim, how to ask

- Open a claim in the coordination ledger (`coord:claims/`, see AGENTS.md) before the first write; the holder updates this card at task end. Renderer work is R1 unless it touches a contract or the files in section 1.
- Ask: this card, then a read-only consultant over UX-SPEC and the proposal, then the owner for taste, banner size and overlay content (docs/domains/README.md section 3).

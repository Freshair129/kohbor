---
domain: ui-overlay
tier: B
card_version: 6
verified_at_commit: 25120d82
verified_on: 2026-12-01
verified_by: "PM subagent (OpenBot), source read only; not human or owner approval"
---

# UI and overlay: renderer, Command Deck, overlay window, visual design

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card.

## 1. Purpose and boundary

- Owns: `apps/desktop/src/**`, docs/design/UX-SPEC.md, docs/design/VISUAL-DESIGN-PROPOSAL.md, `contracts/design-tokens.json`, `docs/design/visuals/**` (two DESIGN-NOTES.md files, HTML artboards, canvas files). Renderer modules include Analytics, `EnemyTimersOverlay.tsx`, `VoiceSettings.tsx`, `VoiceHud.tsx`, `AdviceSettings.tsx` and `voiceModel.ts` (`apps/desktop/src/**`).
- Must not touch: host-core trust-boundary files (intake, secrets, containment, instance, atomic .rs, tauri.conf.json, capability files; docs/governance/AGENT-ROUTING.md section 5). An overlay window needs edits to the last two, so it needs a `host-core` claim and an R2 read.
- Interfaces: `host-core` (runtime-status, own-snapshot, settings-patch); `events-audio` and `packs` (AudioPanel, AudioHistory, EventBanner, PackPanel and their parsers sit in this write area, behaviour is theirs); `vision-risk` (map, markers); `account` (Share list screens are drawings only); `local-voice` (closed voice state and timing for the passive orb indicator; no microphone control) (VOICE-001, VOICE-005, VOICE-006; UI-045).

## 2. Owner decisions

- Decided: DEC-SESSION-MONITOR, DEC-LIVE-SECOND-MONITOR, DEC-OVERVIEW, DEC-ANALYTICS-V2, DEC-ANALYTICS-PARITY-20261211, DEC-LANE-EXPECTATION, DEC-UX-REVIEW-20261125, DEC-ANALYTICS-LAYOUT, DEC-AI-PROVIDERS, DEC-REPLAY-AUTO-PARSE, DEC-REPLAY-INTEGRATION, DEC-POSITIONING-20261125, DEC-EDGE-ORB, DEC-PICK-STATS, DEC-TOPBAR-CV, DEC-SHOW-APP-HOTKEY, DEC-ITEM-SUGGEST, DEC-DRAFT-BAR, DEC-OWN-HERO-CARD-DENSITY, DEC-SETTINGS-LAYOUT, DEC-BANNER-WARMUP, DEC-DESIGN-SYSTEM-20261203 (F-06 applied: `--brand-edge` retired, decoration edges use `--brand-hover`, state edges use `--text`); stat-icon presentation is recorded in [DECISION-LOG](../../governance/DECISION-LOG.md); adjacent: DEC-BANNER-LAB-STYLE (banner look, does not approve tokens), DEC-SHARE-LIST (design only).
- Decided: DEC-NATIVE-EVIDENCE defines native/live evidence classes and exact-executable receipt binding; no native/live result is claimed (DEC-NATIVE-EVIDENCE).
- Decided: DEC-UI007-TAP-START-20261209 sets enemy timers to start by player tap in the in-game strip, which does not activate or focus Dota (DEC-UI007-TAP-START-20261209).
- Decided: DEC-VOICE-INGAME-INTERACTION-20261216, DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218, DEC-VOICE-ORB-O6-O11-20261218, DEC-VOICE-ORB-APPLY-20261219, DEC-VOICE-ORB-O5-O8-20261220, DEC-VOICE-ORB-O16-O18-20261220 (DEC-VOICE-ORB-O16-O18-20261220).
- Decided: DEC-APP-LANGUAGE-20261223.
- Open: DEC-VISUALS (record still open; the proposal is docs/design/VISUAL-DESIGN-PROPOSAL.md), DEC-INTERFACES, DEC-SOCIAL, DEC-PRO-PLAYER-CARD; its data source, image rights, privacy treatment and any computed rating remain undecided (DEC-PRO-PLAYER-CARD).

## 3. Now / Next / Blocked

- Overview and Live/second-monitor layout map to [UX-SPEC](../../design/UX-SPEC.md) (UI-002, UI-016, UI-020; DEC-OVERVIEW; DEC-ANALYTICS-LAYOUT).
- Analytics UI-021/UI-022, UI-028–UI-036 and replay entry points map to [ANALYTICS-HOST-API](../../design/ANALYTICS-HOST-API.md), [ANALYTICS-LAYOUT-IMPLEMENTATION](../../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md) and [REPLAY-PIPELINE](../../design/REPLAY-PIPELINE.md); renderer modules are under `apps/desktop/src/analytics/` (DEC-ANALYTICS-PARITY-20261211). Optional OpenDota benchmarks in the compare tab remain off by default, with the live request not yet owner-checked ([HERO-BENCHMARKS](../../design/HERO-BENCHMARKS.md); DEC-POSITIONING-20261125 item 2).
- The expert lane-expectation table remains empty pending reviewed coach rows (DEC-LANE-EXPECTATION; [LANE-EXPECTATION](../../design/LANE-EXPECTATION.md)).
- AI provider controls stay hidden in normal mode and gated to Developer mode (DEC-AI-PROVIDERS; DEC-UX-REVIEW-20261125; DEC-POSITIONING-20261125).
- The Store is a Developer-mode preview; DEC-COMMERCE-INTENT records intent only, and the store, wallet and payments service remain later and unbuilt ([SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md); DEC-COMMERCE-INTENT).
- Overlay, layout editor and objective-alert modules map to `apps/desktop/src-tauri/src/overlay.rs`, `apps/desktop/src/layoutEditor/`, `apps/desktop/src/HudStage.tsx` and [S6-OVERLAY-SLICE](../../design/S6-OVERLAY-SLICE.md); banner direction is the 1280x480 clip master and 640x240 stage, while code, S6 and [REMAINING-SYSTEM-DESIGN](../../design/REMAINING-SYSTEM-DESIGN.md) still list 720x220 and native safe-area measurement remains open (UI-001, UI-015; ALERT-008; DEC-DESIGN-SYSTEM-20261203).
- For Analytics v1/v2, the roadmap records source/synthetic evidence and no owner implementation review or native acceptance. UI-045 has renderer/host/test references but no evidence refs; its build status is NOT_RUN and native/acoustic evidence is required. The voice dock can be closed outside a turn and stays hidden at its close-time or unknown chip tone; it returns at a different known tone or during a turn ([SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md); `contracts/requirements.json`; `apps/desktop/src/VoiceHud.tsx`; `apps/desktop/src/voiceHudModel.ts`; UI-045).
- Language: the app default is English; the sign-in gate window has the switch and `apps/desktop/src/appLocale.ts` saves the choice and tells the other windows; some in-game overlay text is still Thai only (DEC-APP-LANGUAGE-20261223; DECISION-LOG).

## 4. Open questions

- Q-UI-1 (owner: product owner, raised 2026-11-13): does the overlay carry a separate own-stat row for HP/mana? UX-SPEC retains the top-left row, while Sprint 6 says no HP/mana row (docs/design/UX-SPEC.md section 8; docs/delivery/SPRINT-ROADMAP.md Sprint 6).
- Q-UI-2 (owner: product owner, raised 2026-11-13): when will the implementation and S6 spec use the 1280x480 clip master and 640x240 stage, and when will native safe-area placement be measured? The code, S6 and remaining-design inventory still list 720x220; the S3 artboard proposes 360x203 (docs/design/S6-OVERLAY-SLICE.md; apps/desktop/src-tauri/src/overlay.rs; docs/design/REMAINING-SYSTEM-DESIGN.md; docs/design/visuals/s3-audio-ui/DESIGN-NOTES.md).
- UI-014 and STATS-004 are listed in state.json; no item-suggestion code exists yet (DEC-ITEM-SUGGEST; UI-014; STATS-004).

## 5. Artefacts

Machine list: [state.json](state.json). Governing: [UX-SPEC](../../design/UX-SPEC.md), [VISUAL-DESIGN-PROPOSAL](../../design/VISUAL-DESIGN-PROPOSAL.md), `contracts/design-tokens.json` and the requirement registry (`contracts/requirements.json`). References include [REMAINING-SYSTEM-DESIGN](../../design/REMAINING-SYSTEM-DESIGN.md), [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md), [DERIVED-STATS](../../design/DERIVED-STATS.md), [REPLAY-PIPELINE](../../design/REPLAY-PIPELINE.md), [REPLAY-ENGINE-PROVENANCE](../../design/REPLAY-ENGINE-PROVENANCE.md), [ANALYTICS-HOST-API](../../design/ANALYTICS-HOST-API.md), [HERO-BENCHMARKS](../../design/HERO-BENCHMARKS.md), [LANE-EXPECTATION](../../design/LANE-EXPECTATION.md), [ANALYTICS-LAYOUT-IMPLEMENTATION](../../design/ANALYTICS-LAYOUT-IMPLEMENTATION.md), [MINIMAP-RUNE-ROSHAN-OVERLAY](../../design/MINIMAP-RUNE-ROSHAN-OVERLAY.md), the replay-integration entry in [DECISION-LOG](../../governance/DECISION-LOG.md), and both visual DESIGN-NOTES files (`docs/design/visuals/`).

Requirement map: detailed behavior is in UX-SPEC; canonical requirement rows and decision pointers are in `contracts/requirements.json`.
- UI-037: Performance tab → [UX-SPEC](../../design/UX-SPEC.md) (UI-037).
- UI-038: Builds tab → [UX-SPEC](../../design/UX-SPEC.md) (UI-038).
- UI-039: Lanes tab → [UX-SPEC](../../design/UX-SPEC.md) (UI-039).
- UI-040: Focus tab → [UX-SPEC](../../design/UX-SPEC.md) (UI-040).
- UI-041: Profile Matches view → [UX-SPEC](../../design/UX-SPEC.md) (UI-041).
- UI-042: Profile Heroes view → [UX-SPEC](../../design/UX-SPEC.md) (UI-042).
- UI-043: Profile Records view → [UX-SPEC](../../design/UX-SPEC.md) (UI-043).
- UI-044: Profile Activity view → [UX-SPEC](../../design/UX-SPEC.md) (UI-044).
- UI-045: extension passive voice ring on the edge orb → [UX-SPEC](../../design/UX-SPEC.md) (UI-045).
- UI-046: Profile Overview view → [UX-SPEC](../../design/UX-SPEC.md) (UI-046).
- UI-047: Profile Trends view → [UX-SPEC](../../design/UX-SPEC.md) (UI-047).
- UI-048: Profile Breakdown view → [UX-SPEC](../../design/UX-SPEC.md) (UI-048).
- First-use GSI setup (glass lock and checklist with a four-step stepper; the third step, the display mode set inside Dota 2, is advice and is never marked done) is in `apps/desktop/src/onboarding/`; it replaces the one-time GSI dialog, the copy is a draft, it was checked in the mock preview only, and the change request for CORE-001, UI-002 and UI-020 is approved by the owner but not applied to the baseline (coord:design/onboarding-20261224/OWNER-CHOICE.md, coord:design/onboarding-20261224/CONTROLLED-TEXT-PATCH.md).

## 6. Traps and lessons

- The artboards are plain HTML or canvas sources with sample data; contrast is computed from hex, not measured, and Thai was checked only in browsers (docs/design/visuals/command-deck/DESIGN-NOTES.md section 12).
- No green "safe" and no invented value: unknown shows "—"; a failed status poll shows host-lost, not a stale "live" reading (docs/design/VISUAL-DESIGN-PROPOSAL.md section 1; docs/delivery/M1-STATUS.md section 3.2).
- The UI-005 inspector is retired; its mockup-only movement check is historical and is not native acceptance (docs/design/visuals/command-deck/DESIGN-NOTES.md; DEC-SESSION-MONITOR).
- GSI replay into the loopback intake cannot produce a demo event: admission needs the signed-in Steam id to equal the payload steamid (crates/kohbor-gsi/src/admission.rs; docs/design/S6-OVERLAY-SLICE.md section 5).
- Preview the renderer with the dev-only mock harness (`?mock=1`, mocked invoke), never by starting a second app instance next to the owner's build (apps/desktop/src/main.tsx; docs/delivery/M1-STATUS.md section 3.2).
- Overlay modules must never cover the minimap rectangle, because capture would see the overlay (docs/design/UX-SPEC.md section 8; docs/design/REMAINING-SYSTEM-DESIGN.md section 4).
- Visual-direction approval is not measured-value or native acceptance (docs/design/VISUAL-DESIGN-PROPOSAL.md section 1).
- The overlay lives in a hidden window until a banner or chip is due and cannot draw above exclusive fullscreen: Dota 2 must run borderless windowed. A demo build (cargo feature `demo` plus `KOHBOR_DEMO=1`) shares the real engine, so do not use it for a real match (docs/design/S6-OVERLAY-SLICE.md sections 4 and 9).

## 7. Who may write, how to claim, how to ask

- Open a claim in the coordination ledger (`coord:claims/`, see AGENTS.md) before the first write; the holder updates this card at task end. Renderer work is R1 unless it touches a contract or the files in section 1.
- Ask: this card, then a read-only consultant over UX-SPEC and the proposal, then the owner for taste, banner size and overlay content (docs/domains/README.md section 3).

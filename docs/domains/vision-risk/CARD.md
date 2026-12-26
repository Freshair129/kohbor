---
domain: vision-risk
tier: B
card_version: 4
verified_at_commit: a992c131 # docs/domains/README.md
verified_on: 2026-12-23 # docs/domains/README.md
verified_by: "Governing docs and card claims checked; code diffs sampled, not read line by line; not owner approval" # docs/domains/README.md
---

# Vision and risk: screen capture, observation boundary, risk and alert policy

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card.

## 1. Purpose and boundary

- Owns: `crates/kohbor-capture`, `kohbor-capture-native`, `kohbor-vision`, `kohbor-risk`, `kohbor-minimap-cv`, `kohbor-game-assets`, and host paths `apps/desktop/src-tauri/src/capture_host.rs`, `topbar_cv.rs`, `risk_admission.rs` and `risk_test_cue.rs`. Minimap spike map: `tools/spikes/minimap-hero-id/README.md` (DATA-005).
- Hard rule: enemy visibility and position stay unknown unless admitted capture provides them, or the UI-027 last-seen path admits the GSI minimap block; do not infer hidden fields (DATA-005; docs/data/gsi-blocks.json; docs/data/capture-findings.json).
- Must not touch: host-core R2 files (settings, status, containment) without a `host-core` claim; the critical warning path except the admission wiring named in design task 6.4 of REMAINING-SYSTEM-DESIGN (`events-audio`).
- Interfaces: `host-core` (frame slot, runtime-status capture phases, settings categories); `events-audio` (critical path); `ui-overlay` (map region, markers, enemy column).

## 2. Owner decisions

- Decided: DEC-SESSION-MONITOR (the map-dominant monitor that capture serves); DEC-RISK-DETAIL (decided 2026-11-30); DEC-TOPBAR-CV (decided 2026-11-22, amended 2026-12-12); DEC-MINIMAP-LAST-SEEN-20261206; DEC-GANK-TEST-CUE-20261130.
- Decided: DEC-LAB-DEBUG-CLIPS (Lab-only, local, off by default, unredacted clips stop at 1 GB without automatic deletion; DEC-LAB-DEBUG-CLIPS).
- Provisional: DEC-RESOURCE-BUDGET (GPU allowed for the vision path; no RAM or VRAM limit until the first measured baseline; see docs/design/REMAINING-SYSTEM-DESIGN.md section 1.7).
- Open: DEC-MODELS, DEC-GAME-DATA.
- Decided: DEC-NATIVE-EVIDENCE defines native/live evidence classes and exact-executable receipt binding; native/live outcomes remain NOT_RUN or INDETERMINATE (DEC-NATIVE-EVIDENCE).
- Decided: DEC-CRITICAL-MEDIA.

## 3. Now / Next / Blocked

- Capture and observation boundaries map to [REMAINING-SYSTEM-DESIGN](../../design/REMAINING-SYSTEM-DESIGN.md), `apps/desktop/src-tauri/src/capture_host.rs`, `minimap_recorder/` and [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (VISION-004; ALERT-002).
- The Lab minimap recorder was removed; the hero-ID spike stays in `tools/spikes/minimap-hero-id/README.md` (DEC-LAB-MINIMAP-RECORDER-REMOVED). Lab scoreboard debug clips (phase A: unredacted scoreboard crops, Lab build plus `KOHBOR_LAB=1` and `KOHBOR_LAB_DEBUG_CLIPS=1`, stop at the 1 GB cap; synthetic tests only, native and live NOT_RUN) map to LAB-002, KOHBOR-LAB section 11.5 and `apps/desktop/src-tauri/src/lab_debug_clips/` (DEC-LAB-DEBUG-CLIPS).
- Detector/model readiness and certified classes remain open at their decision sources (DEC-MODELS; DEC-GAME-DATA); risk admission rules and the audible state are recorded in DEC-RISK-DETAIL and [RISK-ADMISSION-SPEC](../../design/RISK-ADMISSION-SPEC.md) (ALERT-003).
- Audible vision warnings still require authorized warning media (DEC-CRITICAL-MEDIA); the audible gate state and the separate test-only cue are described only in DEC-RISK-DETAIL and DEC-GANK-TEST-CUE-20261130 (`apps/desktop/src-tauri/src/risk_admission.rs`; `apps/desktop/src-tauri/src/risk_test_cue.rs`).
- AC-5 measured PASS for the 1920x1080 `p1080-default-v3` 280 px crop: median 0.613 px, maximum 1.141 px; the owner checked the marks in-game on 2026-12-07. The active record has `map_build=null`, so it does not yet qualify UI-027 under the per-map-build rule; binding and full UI-027 native/live acceptance remain open. Native/live capture acceptance and detector accuracy remain pending in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (UI-027; DEC-MINIMAP-LAST-SEEN-20261206; DEC-NATIVE-EVIDENCE; `crates/kohbor-gsi/src/last_seen_calibration.json`).
- No capture-cost, FPS-loss or detector-quality result is established here; measurement gates map to [REMAINING-SYSTEM-DESIGN](../../design/REMAINING-SYSTEM-DESIGN.md) (QUALITY-003; QUALITY-004). VISION-005 native/live accuracy and full UI-027 acceptance remain NOT_RUN; Consumer C1 still waits for a RISK-ADMISSION-SPEC 0.2.0 amendment under DEC-RISK-DETAIL (DEC-TOPBAR-CV; VISION-005; UI-027; docs/design/RISK-ADMISSION-SPEC.md).
- The host refactor moved the top-bar and UI-027 dead-mark consumer into `capture_host/worker_analysis.rs`; `state.json` still lists `capture_host.rs` but not the child module paths, so write-area coverage needs reconciliation (UI-027; state.json; apps/desktop/src-tauri/src/capture_host/worker_analysis.rs).
- The 2026-12-12 DEC-TOPBAR-CV amendment permits consent-gated derived-fact upload after online release, but TOPBAR-SPEC still bans network and VISION-005 AC still says no network; align source text (DEC-TOPBAR-CV; docs/design/TOPBAR-SPEC.md; docs/requirements/SRS.md).

## 4. Open questions

- Q-VR-1 (owner: governance lead, raised 2026-11-13): which sprint numbering holds for S4-S7? (docs/delivery/SPRINT-ROADMAP.md lines 106-131; docs/design/REMAINING-SYSTEM-DESIGN.md section 5)
- Q-VR-2 (owner: product owner, raised 2026-11-12): may own matches be recorded locally for the detector dataset (O-14) and what is the default display rate if 30 fps fails (O-13)? (docs/design/REMAINING-SYSTEM-DESIGN.md section 6)
- Public distribution rights review for bundled game art and data remains pending (DEC-POSITIONING-20261125; DEC-REPLAY-INTEGRATION).

## 5. Artefacts

Machine list: [state.json](state.json). Primary sources: REMAINING-SYSTEM-DESIGN sections 1, 4-7 (its ADR-A part is `account`, so the file is marked governing there), SPRINT-ROADMAP sprints 4-5, [KOHBOR-LAB](../../design/KOHBOR-LAB.md), and the [minimap hero-ID spike](../../../tools/spikes/minimap-hero-id/README.md). Reference: SDD component CMP-VISION (docs/design/SDD.md).

## 6. Traps and lessons

- Two sprint numberings: the design puts capture in S4, sightings S5, risk S6, overlay S7; the roadmap puts capture and observation in S4, risk S5, overlay S6. Quote the document with the task id (docs/design/REMAINING-SYSTEM-DESIGN.md section 5, first paragraph; docs/delivery/SPRINT-ROADMAP.md).
- Capture freshness is the age of the last successful acquire cycle, a healthy timeout included; a paused game must not read as stale capture (docs/design/REMAINING-SYSTEM-DESIGN.md section 1.3).
- Exhausting the 10% job cap stops audio and alert threads too, so the video path must never push the job to the cap (docs/design/REMAINING-SYSTEM-DESIGN.md section 1.6).
- No predicted paths and no correction from time decay (DEC-SESSION-MONITOR safe interim; contracts/decisions.json DEC-RISK-DETAIL).
- A template or reference image derived from game assets is DEC-GAME-DATA provenance and a rights question for the owner (docs/design/REMAINING-SYSTEM-DESIGN.md section 1.5).
- The default p1080-default-v3 crop includes the grey frame and uses `Framed`; legacy p1080-default-v2 uses `Inner` texture-only validation, so a textured non-minimap crop may pass v2 and crop confirmation remains the map admission gate (apps/desktop/src-tauri/src/capture_host.rs; apps/desktop/src-tauri/src/capture_host/tests.rs; crates/kohbor-minimap-cv).
- 30 fps is a design target, not a requirement; the badge shows the measured rate (docs/design/REMAINING-SYSTEM-DESIGN.md baseline check).
- Tauri keeps each channel message until the webview fetches it, with no limit: the minimap frame stream keeps one subscriber per webview and skips frames once 3 are unacknowledged; native check NOT_RUN (apps/desktop/src-tauri/src/capture_host.rs; apps/desktop/src/live/minimapReceiver.ts).

## 7. Who may write, how to claim, how to ask

- Open a claim in the coordination ledger (`coord:claims/`, see AGENTS.md) before the first write; new crates, settings categories and runtime-status changes are R2 and go through the lead (docs/governance/AGENT-ROUTING.md section 5).
- Ask: this card, then a read-only consultant over the governing documents, then the owner for models, certified classes, risk parameters and hardware runs (docs/domains/README.md section 3).

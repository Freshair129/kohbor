Promoted record. Original: `coord:reports/2026-12-01-m4a-demo-subset-draft.md` (sha256 first 12: `9f5962325f1e`). Written by the PM agent (Dek Kohbor) as a proposal. Confirmed by the owner in chat on 2026-12-01: the PM asked to confirm the subset list, accept the red gate with named failures and allow an unsigned rehearsal build, and the owner answered "aprove all" and chose the option "both (a) merge the four PRs and (b) the three M4a answers as listed". The copy below is not edited; the repository decision record governs where they differ.

﻿# M4a demo subset: draft for the owner to confirm (2026-12-01)

Written by the PM agent (Dek Kohbor) from a read-only helper's reading of `coord:reports/2026-11-30-m3-gaps-m4a-checklist.md` (cited as R:line), `contracts/requirements.json`, `docs/quality/UAT-PLAN.md` and `docs/delivery/SDP.md` on main 25120d82. **It is a proposal, not a decision and not a PASS.** All requirements below are `NOT_RUN` at requirement level. "Recorded" means source or synthetic work exists according to the report; no receipt was opened. Basis: DEC-M4A-DEMO-SUBSET-20261201 (PR #98, not yet on main).

## 1. Proposed subset (to be shown in the demo)

| Capability | Requirements | Recorded | Evidence class the demo report must name as NOT_RUN |
| --- | --- | --- | --- |
| Start with no account or network; labels for unverified mode, OS, capture | CORE-001, CORE-005 | source, synthetic | native, live |
| Config safety (cfg hash before and after) | CORE-004 | source, synthetic; owner live check 2026-11-11 on an older build (R:66) | native and live on the demo build |
| Freshness and unknown handling | DATA-001, DATA-003, DATA-004 | source, synthetic | native (live stale and ownership cases) |
| Live topology, scoreboard, post-game panel | UI-002, UI-003 | source, synthetic (no receipt for any phase, R:34) | native, live |
| Objective alerts (water rune, bounty, wisdom) | ALERT-008 | source; live receipt `owner-live-9c96013` for a subset only (R:32) | live for Tormentor, 2:00 water runes, overlap; native |
| Own-kill and multi-kill clips, banner, respawn unvoiced | MEDIA-001, MEDIA-003, MEDIA-005 | source, synthetic | native; `first_blood` unavailable |
| Critical `health_danger` cue and strip | ALERT-001, ALERT-007 | source, synthetic; `health_danger` is on the authorized list | native, live, acoustic |
| Minimap capture and stale dimming | VISION-001, VISION-002 | source, synthetic | native, live |
| Match history | MEM-006 | source | native |
| Resource sampling, reported only | QUALITY-002 | source | native, live, benchmark |

## 2. Proposed "shown as unavailable"

| Capability | Requirements | Why it is unavailable (source) |
| --- | --- | --- |
| Audible missing-gank cue | ALERT-003, ALERT-004, ALERT-005 | No certified enemy identity; the evaluator fails closed (R:193; `crates/kohbor-risk/src/admission.rs`; DEC-RISK-DETAIL) |
| Enemy identity | VISION-003, QUALITY-004 | No certified class; UAT-PLAN requires "no invented enemy values" |
| Per-hero missing notice | ALERT-006 | Anonymous counts only; visual and experimental |
| Warning quality | QUALITY-005 | No harness, no labelled sessions |
| Acoustic latency | QUALITY-001 | Stage A and B receipts are INDETERMINATE |
| FPS cost | QUALITY-003 | No frame-time tool confirmed |
| `risk_alert`, `risk_revision` critical media | ALERT-007 | `risk_alert` hash not listed so not ready; `risk_revision` unmapped |
| `first_blood` | MEDIA-001 | Catalog and code disagree (question Q-EA-2) |
| Critical map-frame state and sighting mark | UI-008 | Critical frame missing |

Rule for the report (UAT-PLAN section 3, SDP M4a): unavailable-state behaviour may be accepted separately and is never a capability PASS; a missing prerequisite gives SKIP or INDETERMINATE; M4a certifies the demonstration only.

## 3. Still blocks a recorded match (owner or lead)

1. **Declare the subset.** This file, once the owner confirms or edits it.
2. **Freeze the evidence build:** the checklist lists it as TBD; it needs the 40-hex commit and the executable SHA-256.
3. **Critical-media readiness:** the owner still has to confirm the clip list and the rights of the lab effects (DEC-CRITICAL-MEDIA follow-ups); whether the running app shows "ready" is unchecked.
4. **DEC-VISUALS is open:** it blocks UI-001 and UI-008 acceptance and the "truthful interface" part; the 2026-11-20 Command Deck decision is not recorded.
5. **UI-004 and UI-005:** closed. `contracts/requirements.json` marks both as "Retired 2026-11-30" (DEC-SESSION-MONITOR); UI-002 and UI-017 govern the cards. The gap report predates that. The ui-overlay card keeps both ids assigned (PR #97).
6. **No general receipt validator.** The gate is red on main in 3 checks (Rust format, governance tool tests, spec validation with 5 fixture mismatches); see `2026-12-01-m4a-evidence-build-freeze.md`.

## 4. Corrections to the helper's reading (checked by the PM against `contracts/decisions.json` on main)

- The helper said DEC-EVENT-AUDIO is `proposed` and blocks M2 exit. On main it is `decided` (2026-11-30); the helper took that from the older gap report.
- DEC-RISK-DETAIL is `decided` (2026-11-30); it no longer blocks the demo, certified identity does (the helper said so too).

## 5. Not checked

No app run, no test run, no receipt opened. Line numbers `R:` and the approximate lines in `decisions.json` come from the helper and were not re-verified. The count of Lab recordings on disk and whether the owner has a log of a match on f1f0062 are unknown.

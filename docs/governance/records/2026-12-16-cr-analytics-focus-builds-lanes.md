# CR record: Analytics phase 2, Builds, Lanes and Focus tabs (UI-038, UI-039, UI-040), 2026-12-16

Status: **APPROVED by the owner on 2026-12-16 and applied.** Owner words (Thai, chat with the lead, relayed): after the lead listed the three terms of section 4, the owner answered "ตามแนะนำ (J-1)". Drafted by an agent (governance-change route); recorded by an agent. No code is authorised by this record.

The full draft, with the data check behind Focus, is `coord:reports/2026-12-16-cr-analytics-focus-builds-lanes.md`. This record keeps only what was decided and applied.

## 1. What this CR does

| Item | Change |
| --- | --- |
| UI-038 (new, P1, M5) | Builds tab, as built on main since PR #187 (`993b3a5b`): Summary (items at the scrubbed time with latest purchase time), Timeline (every recorded purchase and neutral item by time band) and Abilities (levels at the scrubbed time; no level-up order, no talents because the replay does not record them). Acceptance AC-UI-038. |
| UI-039 (new, P1, M5) | Lanes tab, as built: Summary (the UI-021 lane cards unchanged, a per-hero table at 5:00 and 10:00, tier-1 tower state, net-worth lead at 10:00; assists shown as "—") and Positions (two maps per chosen lane for the first ten minutes). Acceptance AC-UI-039. |
| UI-040 (new, P1, M5) | Focus tab, not built: one hero (single selected hero, else the own hero); build, recap by phase (Start, Laning, Mid, Late), deaths with the recorded damage and heals, and the hero's map; "คู่ปรับ", the hero comparison and the own-hero jungle section move here unchanged. Local only; no score, grade, rank or win probability. Acceptance AC-UI-040. |
| UI-029 | All ten tabs are built; a tab that cannot open is disabled with "ยังไม่เปิด / not open yet". AC-UI-029 amended to match. |
| UI-030, UI-023 | Lane results on Overview narrowed to each hero card's own lane result; the lane cards and readings are on the Lanes tab (as UI-021 already states). |
| UI-024 | J-1: the jungle section moves from Playback to Focus for the own hero when Focus opens, and to Maps › Farm when that layer opens. |
| UX-SPEC, PN-008, SDD allocation | Match page paragraphs amended; PN-008 and the SDD allocation list UI-038 to UI-040. |
| DEC-ANALYTICS-PARITY-20261211 | A dated amendment inserted as text (`contracts/decisions.json` was not re-serialized). |

## 2. Rules fixed by this CR

- No new threshold. The only numbers are the existing 10:00 and 25:00 phase boundaries (DEC-ANALYTICS-V2 decision 7) and the minimum samples already set inside the UI-036 visual modules.
- Unknown is "—", never zero; no order of ability level-ups, talent, purchase time or phase value is inferred or interpolated.
- Digests written before the per-minute series extension show "—" with the reason for last hits, denies, kills and deaths.

## 3. Not in this CR

Home, Heroes, Visual Lab and the Profile views other than Maps; the Maps layers Runes, Farm and Fights; the Lanes by-role view and the Builds significant-items block of the approved design; parser additions; outside data, scores and win probability; chat and peers; habit minimum samples; retention; class S views and any entitlement gate (CR-8 deferral stands); any code.

## 4. What the owner signed

1. Builds and Lanes are open as built, with the UI-038 and UI-039 wording and the amendments above.
2. Phase 2 is opened for the Focus tab with the UI-040 content.
3. Jungle section placement J-1 (Focus for the own hero when it opens).

Signed in chat on 2026-12-16 ("ตามแนะนำ (J-1)").

## 5. Impact

Requirements: three new rows, wording changes to four existing rows, no change to an existing threshold. Evidence: `new_build_status` NOT_RUN for all three; required classes synthetic and native; UI-038 and UI-039 have implementation refs and existing synthetic tests but no receipt; UI-040 has none. The Focus build is a separate task with its own claim (`apps/desktop/src/analytics/**`, domain `ui-overlay`). Rollback: revert the commit.

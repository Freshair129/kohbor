# CR draft: Header status chips while Dota 2 is closed (UI-002), 2026-12-16

Status: **DRAFT for the owner's read. No requirement, decision, UX-SPEC, code or test is changed by this record.** Drafted by an agent (governance-change route) on branch `docs/cr-header-chips-dota-closed-20261216`. Nothing is pushed, merged or approved. The proposed wording below is text for the integration owner to apply after the owner decides; it is not applied.

Origin: item 3 of the Idle Board design (`coord:design/live-idle-20261216/LIVE-IDLE-DESIGN.md`, section 3 row "Header status chips" and open question 3). The Idle Board CR (`2026-12-16-cr-live-idle-board.md`, section 4 and open question 4) left it out as a separate task; the owner confirmed in chat on 2026-12-16 (relayed by the lead; exact words not passed on) that this task may be opened. **The owner has not answered open question 3 of the design.** The design's "default" is a recommendation only, so every choice below is open.

## 1. Is a change request needed? Yes

UI-002 (`contracts/requirements.json`) says: "The shell header status line is the single place for GSI, phase, data-age and capture status; keep the status chips and put their details in tooltips, with no long status sentence." AC-UI-002 repeats "the shell header is the only location for GSI, phase, data-age and capture status". Hiding chips while Dota is closed removes chips the requirement says to keep, so this changes UI-002 and its acceptance; it is not a code defect and is not inside existing requirements.

Precedent: UI-020 already hides the GSI and game chips on Overview only (owner decision 2026-11-23, comment in `App.tsx`). That is a page-scoped exception stated in the requirement; this CR would add a state-scoped exception.

## 2. What exists today (source read at `d70d2259`, not evidence of behaviour)

- `shell/state.ts` `statusLineModel` always builds: GSI, game phase ("ระยะเกม"), game data age ("ข้อมูลเกม"), capture ("จับภาพ"), the Lab "minimap recording" chip only when recording, and the deck chip (`deriveDeckState`); plus the "ตั้งค่า GSI" button only when `gsiNeedsAttention`.
- `App.tsx` renders `StatusLine` on every page except Overview. With Dota closed, phase, age and capture normally read as unknown ("—"); see `docs/design/visuals/command-deck/CURRENT-GAP.md` W4 (status said three times, chips unrelated on Packs). That finding came from screenshots and source, not from a measurement.
- "Start Dota 2" in the header is a separate control (`shell-live-start-control`, Live only, `dota_running === false` and not `launch_pending`). It is not a chip and is not touched here.
- The Idle Board already states "GSI waiting while Dota 2 is not running is not shown as a problem" for its own headline; the header chip text for GSI is not governed by that sentence.

## 3. Proposal (all parts need the owner's answer)

Define **Dota closed** as `SteamStatus.dota_running === false` and the host answering. `null` (unknown) and host-lost are not "closed": unknown is a real state and keeps all chips.

| Chip | Dota closed (proposed) | Dota running or unknown |
| --- | --- | --- |
| GSI | keep (it is the only chip that can be true while closed: file missing, waiting) | unchanged |
| Game phase, Game data age, Capture | hide (they read "—" by construction) | unchanged |
| Deck | hide | unchanged |
| Minimap recording (Lab) | keep (a real, owner-set state) | unchanged |
| "ตั้งค่า GSI" button | keep, same condition as today | unchanged |

Chips reappear as soon as `dota_running` is no longer `false`. Details stay in tooltips; no new text beyond the existing labels.

## 4. Open questions for the owner (recommendation first)

1. **Accept a UI-002 change** that lets the header hide the phase, data-age, capture and deck chips while Dota 2 is closed? Recommended: yes.
2. **Does the GSI chip stay while closed?** Recommended: yes, with the setup button (the design's default). Alternative: hide every chip while closed and show only the setup button when needed.
3. **Scope**: all pages except Overview (recommended, the chips are unrelated to Packs and other pages), or Live only?
4. **While `launch_pending`** (Dota starting): keep chips hidden until `dota_running` is true (recommended, avoids a flash of "—" chips), or show them at once?
5. **Lab recording chip** stays visible while closed: confirm.

## 5. Proposed text (not applied)

UI-002 statement, replace "keep the status chips and put their details in tooltips" with: "keep the status chips and put their details in tooltips; while Dota 2 is known not to be running and the host answers, show only the GSI chip, the Lab recording chip when active and the GSI setup button, and show the other chips again as soon as Dota 2 is running or its state is unknown".

AC-UI-002 header clause: add "shell-header chips other than GSI, Lab recording and the setup button are hidden while Dota 2 is not running and the host answers, and return without overlap when it runs; with unknown Dota state or host loss all chips show".

Also for the integration owner to check and align: the UI-016 sentence "the global status chips may wrap" (unaffected in meaning), UX-SPEC shell/Live text (I found no sentence in section 4 that lists the chips by name; the governance lead should confirm), `docs/design/visuals/command-deck/CURRENT-GAP.md` W4 (informational), TP-05/UAT-05 header steps (stay NOT_RUN), a new decision entry `DEC-HEADER-CHIPS-DOTA-CLOSED-20261216` in `contracts/decisions.json` and `docs/governance/DECISION-LOG.md`, and regeneration of SRS/RTM by `tools/render_requirements.py`.

## 6. Impact, evidence, rollback

- Requirements: UI-002 amended; no new row, no new threshold. UI-020, UI-016 unchanged in meaning.
- Verification: nothing is verified. `new_build_status` stays NOT_RUN for UI-002 (synthetic, native, live classes). Proposed later checks: a pure `statusLineModel` unit test (closed hides four chips, unknown and host-lost keep all, launch-pending case), `shell-state.test.ts`/`live-centre-layout.test.ts` updates, synthetic screenshots at 1280, 1440 and 1920 px widths with no overlap, native check in the owner's Lab exe, and a live Dota open/close pass. None has been run.
- Later implementation scope (after the CR is applied): `shell/state.ts` and its input in `App.tsx` (pass `steamStatus`), `tests/shell-state.test.ts`. No host (Rust) change; no new data source.
- Rollback: revert the commit.

## 7. Not in this CR

Idle Board content or UI-002's Live wording; the header "Start Dota 2" control; Overview chip hiding (UI-020); required sign-in files (CORE-001, ACCOUNT-*); thresholds; AGENTS.md; any code or test.

# CR draft: Header status chips while Dota 2 is closed (UI-002), 2026-12-16

Status: **Owner answered all 5 questions on 2026-12-17 (section 4). Wording still awaits the owner's read. No requirement, decision, UX-SPEC, code or test is changed by this record; the contracts patch in section 5 is handed to the integration owner, not applied.** Drafted by an agent (governance-change route) on branch `docs/cr-header-chips-dota-closed-20261216`. Nothing is pushed, merged or approved. The wording in section 5 is text for the integration owner to apply; `contracts/**` is outside this agent's write area (AGENTS.md).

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

## 4. Owner answers (2026-12-17)

Owner's exact words, relayed by the lead session (the session that started this drafting session) in a cross-session message: on 2026-12-17, in reply to a question about the five recommended answers of this record, the owner told the lead session in chat "ตอบตามที่แนะนำ" (answer as recommended). The five answers below are the CR's own recommended answers, in the same order:

| # | Question | Answer as relayed |
| --- | --- | --- |
| 1 | Amend UI-002 so phase, data-age, capture and deck chips hide while Dota 2 is closed | Yes |
| 2 | GSI chip while closed | Stays, with the setup button |
| 3 | Scope | All pages except Overview (Overview keeps its existing UI-020 hiding) |
| 4 | While `launch_pending` | Chips stay hidden until `dota_running` is true |
| 5 | Lab recording chip while closed | Stays visible |

Consequences for the rule: the hide condition is `dota_running === false` with the host answering (this includes `launch_pending`); `null` or host-lost shows all chips.

## 5. Patch text for the integration owner (applied 2026-12-17 by the lead session on branch docs/header-chips-apply-pr246; wording awaits the owner's read)

Apply with `tools/render_requirements.py` afterwards (SRS, RTM, scenarios are generated; no hand edit), then `python tools/update_manifest.py --apply` and `--check`.

**`contracts/requirements.json`, UI-002 `statement`** (one occurrence), replace
`keep the status chips and put their details in tooltips, with no long status sentence.`
with
`keep the status chips and put their details in tooltips, with no long status sentence; on every page that shows them, while Dota 2 is known not to be running (including while a launch is pending) and the host answers, show only the GSI chip, the Lab minimap-recording chip when active and the GSI setup button, and show the phase, data-age, capture and deck chips again as soon as Dota 2 is running; when Dota 2's state is unknown or the host is lost, show all chips.`

**UI-002 acceptance (`AC-UI-002` text)**: after `status chips provide detail in tooltips and no long status sentence or strip is repeated above the map` add
`; the phase, data-age, capture and deck chips are hidden on every page except Overview while Dota 2 is known not to be running (including a pending launch) and the host answers, the GSI chip, the Lab recording chip when active and the setup button remain, all chips show when Dota 2's state is unknown or the host is lost, and the chips return without overlap at 1280, 1440 and 1920 px once Dota 2 runs`.

**`contracts/decisions.json`**, new entry after `DEC-LIVE-IDLE-BOARD-20261216` (same shape; also add the same text to `docs/governance/DECISION-LOG.md`):

```json
{
  "id": "DEC-HEADER-CHIPS-DOTA-CLOSED-20261216",
  "status": "decided",
  "milestone": "M3",
  "blocks": "The shell header status chips while Dota 2 is closed (UI-002) and the matching wording of AC-UI-002.",
  "owner_role": "product owner",
  "decided_by": "product_owner",
  "decided_on": "2026-12-17",
  "channel": "owner in chat with the lead session 2026-12-17, given in reply to a question about the five recommended answers, relayed by the lead and recorded by an agent (docs/governance/records/2026-12-16-cr-header-chips-dota-closed.md)",
  "owner_words": "ตอบตามที่แนะนำ",
  "decision": "UI-002 is amended. While Dota 2 is known not to be running (dota_running false, including a pending launch) and the host answers, the shell header shows only the GSI chip, the Lab minimap-recording chip when active and the GSI setup button; the phase, data-age, capture and deck chips are hidden and return as soon as Dota 2 runs. Unknown Dota state or host loss shows all chips. Scope: every page except Overview, which keeps its UI-020 behaviour. No new data source. Wording awaits the owner's read."
}
```

Check the field names against the neighbouring entry before inserting (this agent did not validate the JSON against the decisions schema, because it did not write the file).

Also for the integration owner: UX-SPEC (no sentence naming the chips was found in section 4; confirm), `CURRENT-GAP.md` W4 (informational), TP-05/UAT-05 header steps (stay NOT_RUN).

## 6. Impact, evidence, rollback

- Requirements: UI-002 amended; no new row, no new threshold. UI-020, UI-016 unchanged in meaning.
- Verification: nothing is verified. `new_build_status` stays NOT_RUN for UI-002 (synthetic, native, live classes). Proposed later checks: a pure `statusLineModel` unit test (closed hides four chips, unknown and host-lost keep all, launch-pending case), `shell-state.test.ts`/`live-centre-layout.test.ts` updates, synthetic screenshots at 1280, 1440 and 1920 px widths with no overlap, native check in the owner's Lab exe, and a live Dota open/close pass. None has been run.
- Later implementation scope (after the CR is applied): `shell/state.ts` and its input in `App.tsx` (pass `steamStatus`), `tests/shell-state.test.ts`. No host (Rust) change; no new data source.
- Rollback: revert the commit.

## 7. Not in this CR

Idle Board content or UI-002's Live wording; the header "Start Dota 2" control; Overview chip hiding (UI-020); required sign-in files (CORE-001, ACCOUNT-*); thresholds; AGENTS.md; any code or test.

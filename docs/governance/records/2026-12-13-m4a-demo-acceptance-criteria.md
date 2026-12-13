# M4a demo acceptance criteria: confirmed by the owner row by row (2026-12-13)

Status: **confirmed by the owner** on 2026-12-13, row by row (gates A1 to A8, rows B1 to B12 including B10b, C, D1 to D5), through an answer sheet pasted into the chat. Recorded by the lead (an agent); the readings below are the lead's. Machine record: an amendment of `DEC-M4A-DEMO-SUBSET-20261201` in `contracts/decisions.json`. Nothing here claims that any item passed: no M4a, native or live receipt exists.

Origin: the draft written by the PM agent on 2026-12-01 (`coord:reports/2026-12-01-m4a-demo-acceptance-criteria-draft.md`, SHA-256 prefix `b2f6ed879bb1`); every rule in it comes from an existing document (cited as R, the 2026-11-30 gap report, and others) and no number was invented. The text of sections A to D is copied below; the confirmed changes follow it. What "accepted" certifies: only the limited demonstration, never M4b or the full MVP.

## Confirmed changes and additions (2026-12-13)

- **A1, added:** the lead checks the 9-character commit embedded in the executable (the app log cuts it to 7 characters and cannot show a `-dirty` suffix). A build whose embedded commit ends in `-dirty` cannot be used as evidence.
- **A2, strict reading chosen:** `KOHBOR_LOG` must not be set in the live match (the native checklist only records it; the stricter rule applies to the live match).
- **A8, reading of 2026-12-13 confirmed:** the gate closes only the parts of DEC-VISUALS that the demo screens use (tokens, pixel approval of the shown screens, native safe-area for the overlay); logo, mascot and rights stay open until before public release. The critical-media readiness (authorised clips, `risk_alert` SHA) remains a precondition to be closed before the build is frozen; its present state is **not verified** here.
- **B9, eyes rule:** on the plain build "nothing over protected regions" is judged by the owner's eyes and words; no protected-area measurement and no click count in the live match.
- **D5, rule for rows that do not occur:** the live receipt is PASS for the rows that occurred and match the log; a row that did not occur (for example B6 or B8, which must occur naturally) is NOT_RUN with the reason recorded; the demo verdict stays "accepted" under D3.
- **Decided earlier the same day and consistent with the rows:** the match is a real match against other players (a bot match is native only); the owner backs up the profile, records with OBS and interrupts capture once (B4) by Alt-Tab or by briefly minimising Dota; the test is done once, when the features are complete, with no date or commit frozen now.
- **Not decided, left as the draft stands:** B7 when no own kill happens in the match; B10 has no independent log line (the layout events are computed by the UI); the live date and the frozen commit.

## Criteria text (copied from the 2026-12-01 draft, unchanged)

## A. Gates that apply to the whole match (all must hold, else the match is not evidence)

| # | Criterion | Source |
| --- | --- | --- |
| A1 | The build is named by its 40-hex commit **and** the executable SHA-256, recomputed on this machine right before the match; every app log line of the session carries the same short commit | R 4.1, 5.6 |
| A2 | No synthetic trigger: none of `KOHBOR_DEMO`, `KOHBOR_LAB`, `KOHBOR_LAB_PROFILE`, `KOHBOR_DATA_DIR`, `KOHBOR_TEST_TOKEN`, `KOHBOR_LOG` is set, no Lab override, no DEMO or test-banner trigger. One synthetic trigger voids the live class of the whole receipt | R 4.1 |
| A3 | `gamestate_integration_*.cfg` hashes taken before the match equal the hashes after (setup is not re-run during the match) | R 4.1, 4.3 step 3; CORE-004 |
| A4 | Environment, settings copy and readiness rows are recorded before the match; the Lab minimap recorder is off; account signed out | R 4.1 |
| A5 | Evidence folder `F:\kohbor-coord\evidence\m4a-<sha7>-<yyyymmdd>\` exists outside every repository, with `SHA256SUMS.txt`; recordings stay local | R 5.1, 5.6 |
| A6 | Owner notes (game clock plus wall time) are in the owner's own words; the PM and lead never paraphrase them into an approval | R 4.3 step 5 |
| A7 | A defect found during the match: regression test first, then the fix; **any code change means a new build, a new record and a re-run of the affected item** | Sprint 7; R 4.3 step 7 |
| A8 | **Before the match is recorded, DEC-VISUALS and the critical-media readiness (DEC-CRITICAL-MEDIA follow-ups) are closed by the owner** (owner answer 2026-12-01). Because a closing decision may change a contract file the app reads (for example contracts/critical-media-authorized.json), the build is frozen only after both are closed | owner answer 2026-12-01; R 3 B, D |

## B. Capabilities to show: pass rule per row

Pass rule for every row: the behaviour is **observed in the recording and reconciled with the app log** (event name, game clock, outcome reason). "Looks right" without a log line is INDETERMINATE. Row numbers are those of R 4.2.

| Row | Capability | Observe | Fails if |
| --- | --- | --- | --- |
| 1 | Hero selection (DATA-001, DATA-003, UI-003, UI-012, UI-019) | Intake "สด", ownership verified, session number, draft strip; unknown identities shown as unknown | Any fixture or mock value; a guessed hero (DEC-DRAFT-BAR: low confidence is shown as unknown, never guessed). Low-confidence identification is allowed if it is shown as such |
| 2 | Pre-horn (DATA-002, UI-002) | Signed negative clock, separate scores, em dashes for unknowns | An unknown shown as 0 |
| 3 | Objective alerts (ALERT-008, UI-015) | Water rune pre-warnings at 1:30 and 1:45 and spawn at 2:00, one each; bounty and wisdom spawn only | A missing, duplicated or wrongly timed alert; the `objective_alert_shown` line absent |
| 4 | Capture and minimap (VISION-001, VISION-002, CORE-005) | Capture phase and measured fps visible; stale dim after one deliberate interruption (record the time) | No stale dim after the interruption; an enemy position shown that was not admitted |
| 5 | Danger Meter (ALERT-002 label) | Labelled experimental or heuristic, never a confirmed threat | Presented as certain |
| 6 | `enemy_missing` (ALERT-006) | Appears only after more than 5 s of absence with coverage, not on coverage loss | Appears on coverage loss |
| 7 | Own kills (MEDIA-001, -003, -005) | Clip and banner from the equipped pack; preemption on a higher rank; respawn silent; `clip_played` etc. with outcome reasons | A clip with no log line; sound on respawn |
| 8 | Critical health cue (ALERT-001, ALERT-007) | Cue and strip under any active banner, not delayed | Cue missing. Gate A8 closes the clip list and readiness before the match, so the audio counts as evidence |
| 9 | Overlay (UI-001, UI-015) | Click-through, no focus theft, nothing over protected regions | Overlay takes focus or covers a protected region. Gate A8 closes DEC-VISUALS before the match, so native acceptance can be recorded |
| 10 | Second monitor (UI-016..018) | **In scope (owner 2026-12-02).** Pinned layout, rune countdowns, panels drop by priority; the second monitor must be present and its side declared | Layout missing or a panel from a non-admitted source (UI-017). Native acceptance of a second-monitor run stays NOT_RUN and is named |
| 10b | Edge orb and sound mixer (UI-009, UI-011, MEDIA-009) | **In scope (owner 2026-12-02).** Orb opens, quick panel works, mixer changes the session volume of the app only; borderless display mode (exclusive fullscreen is unsupported for the orb) | Orb steals focus, or changes volume of another application. The numeric native items (30 logged interactions, 200-click foreground run, acoustic cue, restore of session volume on exit) stay NOT_RUN and are named |
| 11 | Resources (QUALITY-002) | CPU per second and Working Set recorded with `typeperf` | **Not a pass gate (confirmed by the owner 2026-12-02: measure only)**: DEC-RESOURCE-BUDGET-DEFER-20261130 suspended the app ceilings; measure and report only (R 4.2 row 11 still says "<=10%": stale, see section F) |
| 12 | Post-game (UI-002, MEM-006, UI-020) | Panel with recap, final cards marked "ค่าสุดท้าย", score format; match in history | Panel missing; match not in history |

## C. Capabilities shown as unavailable: pass rule

For each item in the subset's "unavailable" table, the demo passes that item when: the app shows the truthful unavailable state, no enemy or position value is invented, no sound plays that the evaluator did not admit (audible missing-gank ALERT-003..005), and the receipt lists the evidence class as NOT_RUN. This never counts as PASS of the capability (UAT-PLAN section 3).

## D. Receipts and verdict

- `m4a-live-<sha7>-<date>` (class live, the declared subset): **PASS only if every declared item was observed and reconciled**; otherwise FAIL or INDETERMINATE. A PASS needs the exact revision and artifact hash and raw evidence (schema).
- `m4a-resource-<sha7>-<date>`: INDETERMINATE unless the NFR protocol (10 min x 3) ran.
- `m4a-acoustic-...` (QUALITY-001) and `m4a-fps-...` (QUALITY-003): NOT_RUN.
- Always named NOT_RUN in the report: QUALITY-001, QUALITY-003, QUALITY-004, QUALITY-005, VISION-003, audible ALERT-003..005.
- Verdict words: **Demo accepted** = A1 to A7 hold, every row of B in scope is PASS or has a recorded reason, every item of C passes. **Demo not accepted** = any A gate fails or any B row fails. The red gate (Rust format, governance tests, spec validation) is named in the report and is not an acceptance criterion (owner answer 2026-12-01).
- RTM `evidence_refs` only for scenarios actually covered; `new_build_status` stays NOT_RUN for a requirement not fully covered (R 4.3 step 8).

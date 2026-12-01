> **Promoted record (2026-12-01).** Copy of `coord:reports/2026-11-22-topbar-spec-proposal.md` (sha256 of the original `ab810899bb6acfbef0c1fdaf17cc49b23bbeb128c140fa1bc2ac82bcdac3b2ab`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited except that three relative links were repointed to the repository; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Ready-to-apply proposal: in-game top-bar CV (DEC-TOPBAR-CV, VISION-TOPBAR-001, TOPBAR-SPEC)

Status: PROPOSAL text for the integration owner (lead session) to apply. Agent work. This is not itself an approval.
Basis: owner approval 2026-11-22 of `F:\kohbor-coord\reports\2026-11-22-cr-ingame-topbar-cv.md` section 7 ("ตามที่แนะนำทั้งหมด", relayed by local_e6af3702).
Author: read-only side session. Nothing here has been written to the repository.

Apply order (one integration owner, one branch):
1. The DECISION-LOG entry (A).
2. The SRS requirement (B), its `contracts/requirements.json` entry, and the RTM row. **`contracts/**` is owner-reserved**, so the lead applies these under the owner's authorization.
3. The new design doc (C), plus INDEX.md and vision-risk CARD §3.
4. Later and separately: the RISK-ADMISSION-SPEC 0.2.0 amendment for C1 (D). It needs the risk branch `claude/risk-fixtures-ef2f23` merged or rebased first, and its own DEC-RISK-DETAIL owner approval.

Field values marked **[P]** are desk proposals, not measured.

---

## A. DECISION-LOG entry (insert after DEC-DRAFT-BAR)

```markdown
- DEC-TOPBAR-CV (decided 2026-11-22, product owner, answer "ตามที่แนะนำทั้งหมด" to the change request F:\kohbor-coord\reports\2026-11-22-cr-ingame-topbar-cv.md; relayed by the coordinating session and recorded by an agent): GO for a separate explicit extension that reads the ten in-game top-bar portraits during GAME_IN_PROGRESS only (not PRE_GAME, not draft) from the same duplicated DXGI frame as the minimap. Phase 1 publishes per slot life state alive/dead/unknown and hero identity or unknown; respawn seconds are not read and never computed from a formula. Consumers approved: C1, observed-dead enemies excluded from coordinated-disappearance grouping in risk admission (exclusion only, no death discount, unknown means possibly alive; needs a DEC-RISK-DETAIL amendment before it is wired), and C2, an enemy status column in the control-window deck only. Not approved: overlay display, new alerts or events, player names, respawn reading, PRE_GAME. Conditions: separate visible setting, default ON, off stops the crop and clears memory at once; in memory for the current match only, never disk or network; reference portraits built at runtime from the user's game files, no Valve art committed or shipped; low confidence is unknown; 1920x1080 at 100 percent only; cost measured and reported with no limit and no tuning in MVP; no memory read, input or automation; the minimap stays the primary consumer and is never delayed by the top-bar path. DEC-DRAFT-BAR's draft-phase-only gate is unchanged for the Draft Bar; this decision adds a separate in-game consumer. Geometry is unmeasured until the owner frames in F:\kohbor-coord\runs\topbar-20261122\ are measured.
```

## B. SRS requirement (insert in `### VISION` after VISION-004)

```markdown
#### VISION-TOPBAR-001 — In-game top-bar life state and identity

**Scope:** extension · **Priority:** P1 · **Target milestone:** M3 · **Basis:** owner_decision / DEC-TOPBAR-CV

**Product needs:** PN-002, PN-003 · **Primary design:** CMP-VISION · **Design components:** CMP-VISION, CMP-RISK

While admitted fresh GSI reports GAME_IN_PROGRESS, the host shall read the ten in-game top-bar portrait boxes from the same duplicated frame as the minimap and publish, per slot and in memory only, a life state of alive, dead or unknown and a hero identity or unknown, each with observation time, frame generation and session epoch.

**Failure behavior:** Low confidence, a failed structural check, stale or occluded frames, an unsupported output, a disconnected or unloaded slot, or a disabled setting yields unknown; unknown is never alive or dead, a past value is never shown as current, and a top-bar failure never delays the minimap or changes capture freshness.

**AC-VISION-TOPBAR-001:** Given a supported 1920x1080 100 % live or bot match with the setting on; when an enemy dies, respawns, disconnects, and the top bar is covered; then that slot reads dead only while the portrait is observed desaturated, alive only when observed saturated, unknown when covered, disconnected or below confidence; nothing is written to disk or network; turning the setting off clears all slots within one cycle; and the minimap cycle rate is not reduced by more than the measured and reported top-bar cost.

**Verification:** synthetic, native, live; procedures TP-02, UAT-02; status NOT_RUN.

**Open dependencies:** owner frames (geometry), DEC-RISK-DETAIL (consumer C1), DEC-MODELS (any learned model).

**Elaboration:** [TOPBAR-SPEC.md](../../design/TOPBAR-SPEC.md), [DRAFT-BAR-SPEC.md](../../design/DRAFT-BAR-SPEC.md)

**Contracts:** none new in phase 1 (in-memory only); the deck view projection is defined in TOPBAR-SPEC section 6.

**Diagram views:** [DGM-008](../../diagrams/source/DGM-008-alert-sequence.mmd)

**Implementation freedom:** Choose the classical matcher, thresholds and cycle rate after measurement; do not alter the phase gate, sinks, unknown semantics or the minimap's priority.
```

Notes for the applier:
- PN-003 is listed because of C1. Drop it if the lead prefers PN-002 only until the risk amendment lands.
- The AC's threshold wording ("not reduced by more than the measured and reported top-bar cost") states only that the cost is reported, with no limit, as DEC-RESOURCE-BUDGET says. Do not add a numeric limit without the owner.
- `contracts/requirements.json`: mirror the fields above. Set `scope: "extension"`, `decision_refs: ["DEC-TOPBAR-CV"]`, `verification_status: "NOT_RUN"`.

## C. `docs/design/TOPBAR-SPEC.md` outline

```
---
title: "In-game top bar: per-slot life state and hero identity (design and data contract)"
doc_id: "TOPBAR-SPEC"
status: draft
version: "0.1.0"
authority: "Lead design under DEC-TOPBAR-CV for VISION-TOPBAR-001."
approval_status: "owner_approved_scope; design not reviewed"
---
```

1. **Purpose and scope.** Phase 1 covers life state and identity only. Out of scope: respawn digits, player names, overlay, alerts, PRE_GAME. Link DEC-TOPBAR-CV and the CR.
2. **Why capture (evidence).** GSI blocks requested carry no roster (DRAFT-BAR-SPEC §1). RISK-ADMISSION-SPEC §5.2 has no enemy-death source.
3. **Capture rules.**
   - Phase gate: `GamePhase::Live` plus fresh GSI plus setting on plus capture enabled, not paused, not invalidated.
   - Second sub-rectangle of the same acquired frame. No source reopen on entering Live (unlike the draft mode switch).
   - The minimap is processed first. The top bar is skippable per cycle and runs at its own lower rate [P] 2 Hz.
   - 1080p at 96 DPI only. The unsupported reason is shown.
   - Occlusion check against our own overlay/orb windows. Check whether PROTECTED_REGIONS covers the top bar.
4. **Geometry.** From owner frames in `F:\kohbor-coord\runs\topbar-20261122\`.
   - Ten portrait boxes, the clock gap, the saved-image to output offset (as in DRAFT-BAR-SPEC §5), and the patch date.
   - Valid only for that patch and resolution.
5. **Classification.**
   - 5.1 Life state: per-slot alive baseline, saturation/luminance thresholds, N-frame hysteresis [P] N = 3, and the explicit unknown cases (disconnected, abandoned, unloaded, covered, spectator/replay).
   - 5.2 Identity: reuse the 5b runtime reference builder. Separate threshold for smaller portraits. Cross-check with the same-epoch 5b result: a mismatch gives unknown, and the draft result never fills a slot alone.
   - 5.3 Respawn digits: reserved for a later phase. Not read now.
6. **Outputs and consumers.**
   - In-memory snapshot schema (slot, life_state, hero_id, confidence, observed_at_ms, frame_generation, session_epoch).
   - Observed vs derived labelling rule.
   - C2 deck view projection: control window only, showing "ตาย", "มีชีวิต" or "ไม่รู้" plus the age of the observation.
   - C1 hook: read-only latest snapshot. It stays unwired until RISK-ADMISSION-SPEC 0.2.0 is approved.
   - Own hero: GSI authoritative. The top bar only feeds a disagreement count as a health signal.
7. **Data contract.**
   - Lifetime: current match; cleared on PostGame, epoch change, setting off and exit; no crash dump.
   - Forbidden sinks: the DRAFT-BAR-SPEC §4 item 3 list, with no overlay exception.
   - Any new sink requires a new version and an owner decision.
8. **Setting.** Label "อ่านแถบฮีโร่ด้านบนระหว่างเกม", default ON, separate from the Draft Bar and the minimap. Turning it off clears at once.
9. **Cost and evidence.**
   - Cycle ms, CPU and GPU in the resource readout, combined with the minimap. No limit, no tuning (MVP).
   - Evidence classes: synthetic crops from owner frames (kept outside the repo), native, live.
   - Thresholds are fixed before measurement.
10. **Tests (planned).**
    - Phase gate: Draft, Pregame and PostGame give no crop.
    - Off switch clears.
    - Sink tests.
    - Unknown cases.
    - Minimap not delayed when the top-bar path panics or times out.
    - Epoch fence.
11. **Unverified.** Carry over CR section 8.

## D. RISK-ADMISSION-SPEC 0.2.0 amendment (C1), separate approval

Add §5.3 "Observed enemy deaths (top bar)":
- A group member whose hero has an admitted top-bar `dead` observation with `observed_at_ms` within [P] `TOPBAR_DEATH_WINDOW_MS = 3000` of its `vanish_ms` is removed from the coordinated-disappearance group.
  - Reason: `enemy_observed_dead`.
  - Requires admitted identity on both the minimap track and the top-bar slot. Anonymous tracks never match.
- `unknown` or missing top-bar data removes nothing. The cue is not blocked by it, and the hero is treated as possibly alive.
- The kill-participation rule in §5.2 stays as it is.
- No change to the score formula. No death discount.
- New fixtures:
  - enemy dies with no player participation: excluded;
  - top bar unknown: not excluded;
  - identity mismatch: not excluded;
  - stale top-bar observation: not excluded.
- Update the §9 residual list.

## E. Owner frames: where and what

Folder: `F:\kohbor-coord\runs\topbar-20261122\` (same pattern as `runs\draft-bar-20261121\DB.owner-frame-heropick.webp`). Outside the repo, never committed.

| File name | Must show |
| --- | --- |
| `TB.owner-frame-alive.png` | Live or bot match after the horn, all ten heroes alive, nothing covering the top bar |
| `TB.owner-frame-dead.png` | At least one enemy dead: grey portrait with the respawn number visible (an ally dead too, if possible) |
| `TB.owner-frame-disconnect.png` (optional) | A disconnected or abandoned player, or a top bar partly covered by the scoreboard or shop |

All frames:
- Full screen at 1920x1080, Windows scale 100 %, borderless.
- PNG, lossless if possible.
- Same patch and HUD settings as normal play.
- Note the date and patch in a `README.txt` in the same folder.

## Owner extension (2026-11-22): ally alive/dead

Owner-approved ("ตามที่แนะนำ", relayed by local_e6af3702, recorded by an agent): `life_state` is also published for the ally slots from the boxes already read, for the second-monitor team card (UI-017, DEC-LIVE-SECOND-MONITOR). No ally HP, no respawn number. See the CR §10. Implementation waits for the owner frames.

## Owner extension (2026-11-23): ally ultimate readiness dot

Owner request (translated, relayed by local_e6af3702, recorded by an agent): read each ally's ultimate dot on the in-game top bar for the hero cards on the second-monitor Live page (UI-017, DEC-LIVE-SECOND-MONITOR). The owner's description of the dot colours:
- green: ult ready and enough mana
- blue: cooldown done but not enough mana
- black or dark: not ready

Treat this as an owner-requested extension. It is added to DEC-TOPBAR-CV and VISION-TOPBAR-001 when they are applied. It is not a separate decision unless the lead prefers one.

**Field:** `ally_ult_state` per ally slot (the own slot included).

| Value | Observed when |
| --- | --- |
| `ready` | dot classified green for N consecutive frames ([P] N = 3, same hysteresis as `life_state`) |
| `ready_no_mana` | dot classified blue for N consecutive frames |
| `not_ready` | dot classified dark for N consecutive frames |
| `unknown` | anything else: an unclassified colour, fewer than N agreeing frames, a dead, disconnected or covered slot, stale frames, unsupported output, setting off |

Rules:
- **Ambiguity.** `not_ready` covers both "still on cooldown" and "no mana" (and any other dark cause). It must not claim which one, and the UI label is a neutral "ยังไม่พร้อม". The cooldown seconds are not read and not computed.
- **Observed only.** The value comes from the dot colour alone. It is never derived from GSI, a cooldown table, mana values or the hero's level. The own slot uses the same rule. GSI does not request the abilities block today (DRAFT-BAR-SPEC §1 lists provider/map/player/hero), so there is no GSI value to merge.
- **Allies only.** As far as I know, the game shows this dot only for the local player's team. That is UNVERIFIED for the current patch and must be confirmed from the owner frames. If the frames show no dot on the enemy side, no enemy field exists, and nothing is inferred for enemies (DATA-005). If the frames do show an enemy dot, that is a new observation, and adding an enemy field needs its own owner decision. It is not added automatically.
- **Thresholds.** Colour classes are fixed from the owner frames before any accuracy measurement, in the colour space the matcher uses (proposed HSV hue and value bands). They are not adjusted after a failure.
- **Sinks and lifetime.** Same as section C.7 (in memory, current match only). The second-monitor Live page is the control-window deck path, so it is not an overlay sink. If UI-017 renders anywhere other than the control window, that needs a contract check first.
- **Cost.** One more small box per ally slot, measured inside the same top-bar cycle and reported.

**Applier notes:**
- Section A: add "and, for ally slots, `ally_ult_state` ready / ready_no_mana / not_ready / unknown from the observed dot colour (owner request 2026-11-23)" after the life-state sentence.
- Section B: add the field to the requirement sentence. Add an AC clause: "a dark dot reads not_ready without a cause, and no enemy ult field exists unless the frames show one and the owner approves it".
- Section C §5: add "5.4 Ally ult dot".
- Section C §6: add it to the C2 projection (UI-017 card).

**Frames:** the request in section E now also asks for the dot geometry (see `F:\kohbor-coord\runs\topbar-20261122\README.txt`).

## Owner-provided visual facts (2026-11-23): first reference crop

Source: `F:\kohbor-coord\runs\topbar-20261122\owner-crop-dead-ult-streak.png`. It is a 206x51 px crop, not a full frame, and the owner explained it (translated, relayed by local_e6af3702, recorded by an agent).

The owner's explanation:
1. The green dots are the ult-readiness dots.
2. A dead hero's portrait turns greyscale and shows a respawn countdown number. This crop shows 37 and 11.
3. A hero with a fire border has a kill streak, probably killing spree or above.

What this session checked in the crop: the numbers 37 and 11 sit under two portraits, and at least one green dot is visible. Owner frames are needed for everything else; at this size the crop cannot separate the details.

Consequences:
- **Dead state:** confirmed as greyscale portrait plus a number. This supports the `life_state` method in section C §5.1.
- **Respawn number:** visible as digits on screen. Option B (digit reading) stays a later owner choice. Phase 1 stays alive / dead / unknown, as approved. No digit reading, no formula.
- **Geometry:** NOT established. The crop has no full-frame position or scale, so no box coordinate may be taken from it. The request for full 1920x1080 / 100 % frames (section E) stays open.

### Candidate field: `streak_flame` (not approved for any consumer)

- Values: `present` / `absent` / `unknown`. Observed only, from the fire border on a portrait, with the same N-frame hysteresis. Anything else is `unknown`.
- Never mapped to a kill-streak count or tier ("killing spree" and above is the owner's reading, not a measured threshold). It is never fed into announcer events, which use GSI `player.kill_streak` for the own hero only.
- Which sides show it is not established; the frames will tell. It must not be inferred for a side where it is not seen.
- Status: candidate only. It is not part of DEC-TOPBAR-CV and is not wired to C1, C2 or the UI-017 cards. Publishing or consuming it needs a later owner decision. Until then the matcher need not compute it.

## Owner frame (2026-11-23): `TB.owner-frame-dead.webp`, relative layout only

Source: `F:\kohbor-coord\runs\topbar-20261122\TB.owner-frame-dead.webp`.
- It arrived through chat as 1179x657 WebP, downscaled from the real screen. The scale is about 0.614 horizontally and 0.608 vertically, so it is not exactly proportional.
- The frame contains other players' names (kill feed, chat, friend panel). Keep it in coord only; never commit it or copy it into fixtures.
- **No pixel coordinate may be taken from it.** What follows is what this session saw in the frame, relative layout only (agent observation, not measured).

1. **Bar layout.** Two groups of five portraits, centred at the top. Between them is a centre block: team kill counts (8 left, 30 right) either side of the game clock (18:08, night icon).
2. **Dead state.** A dead slot is greyscale with its respawn number in a separate strip directly **below** the portrait, not on it.
   - Left group: slot 1 is in colour with no number. Slots 2-5 are grey with 29, 16, 31, 14.
   - Right group: two slots show 37 and 11.
   - The life-state box should therefore cover the portrait, and a later option-B digit box would be the strip under it.
3. **The own team is on the right in this frame.** The owner's hero (Silencer, bottom HUD) is dead with 37, which matches a 37 in the right group. So "ally" is not "left side". The ally group must be chosen from admitted GSI `team` (radiant/dire), and if team is unknown, every ally-only field is `unknown`. Slot-to-screen mapping: Radiant left, Dire right. This is the expected game layout, UNVERIFIED beyond this frame.
4. **Ult dots.**
   - A green dot is visible below a portrait in the right (own-team) group.
   - The left (enemy) group shows small orange/gold markers at the lower corner of the portraits. Their meaning is not established. They must not be read as ult dots, and no enemy ult field is inferred (DATA-005).
   - Whether enemies have any ult dot stays open until the full-resolution frames show it.
5. **Streak flame.** The right-most portrait in the right group appears to have an orange/red border. At this size it cannot be confirmed as the fire border. `streak_flame` stays a candidate only.
6. **Occlusion risks seen in the frame:**
   - The game's kill-streak announcement banner sits just under the bar.
   - A small tooltip line sits under the clock, near the timer strip.
   - The design must treat any overlap of these with a slot box as `unknown`, not as a colour change. Add both to the C §3 occlusion list and to the planned tests.

Geometry stays NOT established. Section E (full 1920x1080 / 100 % frames, saved as original files) stays open.


## In-game top-bar geometry from the owner's Steam frames (measured 2026-11-23, agent work)

Source: `F:\kohbor-coord\runs\topbar-20261122\steam\`. These are 12 original 1920x1080 JPEGs copied by local_e6af3702 from the owner's Steam folder.

- The frames contain player names. Keep them local only. Never commit them, and never turn them into fixtures without the owner's word.
- This session measured them with System.Drawing pixel reads. The scripts sat in its scratchpad and were not kept.
- JPEG compression shifts colour values by a few units.
- This is a desk measurement, not a native capture.

### Frame triage

| File | Content | Use |
| --- | --- | --- |
| 20261016184707_1 | in game, clock 0:30 (day), score 1-2 | geometry; early-game state (no ult dots, role labels) |
| 20261018141746/141801/141821/141836/141845/141907_1 | main menu | not usable |
| 20261018144110_1 | in game 17:20, score 7-21 | geometry, ground truth |
| 20261018144117_1 | in game 17:27, scoreboard panel open under the left group | occlusion case |
| 20261018144123_1 | in game 17:33, shop panel open on the right below the bar | ground truth; the bar itself is clear |
| 20261019153246_1 | in game 0:52 (night), score 0-0 | geometry; early-game state |
| 20261119032150_1 | draft, ALL PICK, 7.42 | for the Draft Bar session, not this consumer |

The five in-game frames come from three dates. All five show the same bar position to the pixel: it did not move between matches, between day and night, or between early and late game.

### Geometry (1920x1080 output pixels; x is the inclusive start, y is from the top edge)

- **Slots.** The pitch is 62 px and each slot is about 59 px wide.
  - Left group x starts: 545, 607, 669, 731, 793. That is, slot k starts at 545 + 62k and ends about 58 px later.
  - Right group x starts: 1069, 1131, 1193, 1255, 1317. These mirror the left group about x = 960.
  - The right-group edges are only accurate to ±2 px, because two right slots carried flame effects. The mirror rule fits every clean edge seen.
- **Player colour bar:** y 0-3, saturated. It stays coloured when the hero is dead, so it must be excluded from the life-state box.
- **Portrait:** y 4 to about 39.
- **Proposed life-state sampling box:** x start+4 .. start+53, y 6 .. 29. This stays inside the portrait and avoids the colour bar, the facet icon and the dot corner.
- **Facet icon.** A small emblem at the lower outer corner of each portrait, about y 24-36. It sits bottom-left in the left group and bottom-right in the right group.
  - It stays coloured even on a dead (grey) portrait, so it must be excluded.
  - It is not an ult dot.
- **Ult dot (left group only, see below).** A diamond of about 14x14 px.
  - Centre x = start + 34.5. Measured: the green body spans x 635-648 for slot start 607.
  - Centre y is about 38; the green body spans y 32-44.
  - Proposed box: x start+28 .. start+41, y 31 .. 45. Sample the inner 5x5 at (start+35, 38).
- **Timer strip (dead slots).** A dark strip under the portrait, about y 40-60.
  - The digits are white, at about y 49-58, centred near the dot x (start + 35).
  - Under some dead slots (the "18" and "6" slots) there is a small gold bracket at about y 41-43. Its meaning is unknown and it is not used.
- **Centre block:** x about 851 .. 1068. This consumer does not read it; GSI owns the clock.
  - Left team kills: x about 880-893, y 10-27.
  - Day/night icon: x about 950-965, y 5-20.
  - Clock text: x about 944-978, y 23-34.
  - Right team kills: x about 1022-1043, y 10-27.

### Life-state signal (measured)

Measured as the mean weighted saturation over the proposed box:

- **Dead slots:** 0.061-0.064. These are two slots, each seen in the 17:20, 17:27 and 17:33 frames.
- **Alive slots:** 0.153-0.665, over 46 observations.
- The lowest alive value is 0.153, a pale-skinned hero portrait at 0:30. That is about 2.4 times the dead values.

The margin exists but is not wide for pale or dark portraits. That favours the per-slot alive-baseline approach in C §5.1 over one global threshold. Thresholds are fixed before any accuracy run and are not tuned on these frames.

### Ult dot (observed)

| Observed state | Colour (mean RGB of the inner 5x5) | Where |
| --- | --- | --- |
| green diamond | about (22, 199, 61) | left group, alive slots, 17:20-17:33 |
| dark/grey diamond | about (40, 37, 35) | left group, dead slots; also L5 at 17:33, after it was green at 17:20 and 17:27 |
| no diamond drawn | portrait pixels | every slot at 0:30 and 0:52 (probably before the ultimate is learned; cause UNVERIFIED) |
| blue diamond | not observed in any frame | - |

What follows from this:

- **"No dot drawn" is a fourth visual case.** It maps to `unknown`, never to `not_ready`. The detector must first find the diamond shape (a dark outline with a uniform inner colour) and only then classify its colour.
- **`ready_no_mana` (blue) has no observed example,** so its colour band cannot be fixed until a frame shows one. Until then, any diamond that is neither green nor dark is `unknown`.
- **The blue round icons on some portraits are facet icons, not blue ult dots.** They sit at the other corner of the portrait.
- **Enemy side.**
  - In the three 17:xx frames, the right group has no diamond at the mirrored position; its corner holds only the facet icon.
  - That supports "allies only" for these frames: the own team is the left group, the side with dots.
  - No enemy ult field exists.
  - The early frames show no dots on either side, so they say nothing about which side has dots.

### Ground truth by eye (for the later fixture table)

Slots are L1-L5 and R1-R5, left to right. In the 17:xx match the own team is the left group, because only that group has dots. For the 0:30 and 0:52 frames the own team is unknown.

| Frame | L1 | L2 | L3 | L4 | L5 | R1 | R2 | R3 | R4 | R5 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 184707 (0:30) | alive, no dot | alive, no dot | alive, no dot | alive, no dot | alive, no dot | alive | alive | alive | alive | alive |
| 144110 (17:20) | dead 23, dark | alive, green | alive, green | dead 18, dark | alive, green | alive, flame | alive | alive, flame | alive | alive |
| 144117 (17:27) | dead (timer 16 partly covered), dark | alive, green | alive, green | dead (timer 12 partly covered), dark | alive, green | alive, flame | alive | alive, flame | alive | alive |
| 144123 (17:33) | dead 10, dark | alive, green | alive, green | dead 6, dark | alive, dark | alive, flame | alive | alive, flame | alive | alive |
| 153246 (0:52) | alive, no dot | alive, no dot | alive, no dot | alive, no dot | alive, no dot | alive | alive | alive | alive | alive |

**Streak flame.** R1 and R3, on the enemy side, show a flame in all three 17:xx frames: an orange outline plus fire particles that spill below the bar to about y 60. The flame therefore appears on the enemy side as well.

- `streak_flame` remains a candidate field with no consumer.
- The flame overlaps the colour bar and the timer strip. That is one more reason to keep the life-state box inside the portrait.

**Occlusion seen.** None of these covers the portrait or dot boxes in these frames. Timer reading (option B, later) would have to treat them as `unknown`.

- The scoreboard panel (144117) covers the timer strip of the left group, from about y 45 down.
- The lane-role labels ("Off Lane", "Support", ...) sit under the right group at about y 45-65 in both early frames.
- The shop panel (144123) starts below the bar.

### Patch caveat

Every usable in-game frame is dated 2026-10-16 to 2026-10-19. Per the coordinating session, that is before patch 7.42 (landed 2026-11-18; not verified here), so this geometry is pre-7.42.

Still needed before implementation relies on it:

- One in-game frame from 7.42, to confirm or re-measure the geometry. This is required.
- A frame that shows a blue dot.


## 7.42 confirmation from the owner's OBS recording (measured 2026-11-23, agent work)

**Source.** `F:\kohbor-coord\runs\topbar-20261122\obs-20261121\`, 10 full-resolution 1920x1080 JPEGs.
- local_e6af3702 extracted them from `F:\obs rec\2026-11-21 08-28-01.mp4`, recorded 2026-11-21 on patch 7.42, at the video offsets in their names (t00030 = 30 s).
- They contain player names: local only, never commit.
- Measured with System.Drawing pixel reads plus 2x crops. This is a desk measurement, not a native capture.

### Geometry: confirmed unchanged from the October frames

- Colour-bar runs on row 1 (t00030, t02100) give left 545/546-603, ~611-665, ~674-723, 732-789, 794-850/853, and right ending at 1371-1375. These match the October measurement within 1-3 px.
  - The saturation threshold trims low-saturation player colours (teal, light green), which explains the variation.
- The slot model holds:
  - Pitch 62 px.
  - Left starts 545 + 62k.
  - Right starts 1069 + 62k, mirrored about x = 960.
- Clock, kill counts and day/night icon are in the same positions.
- **The geometry in the previous section is valid for 7.42 as well as pre-7.42.** This is still one recording and one HUD setting.

### New: the ult dot position depends on which side the own team is on

| Own team | Dot position (x) | Facet icon position |
| --- | --- | --- |
| left group (October frames) | start + 35 (diamond body x start+28..+41) | lower-left corner, about start+10 |
| right group (this recording) | start + 23, the mirror (diamond body x start+17..+30; t00210 R1 green body y 32-44) | lower-right corner, about start+47 |

- Vertical extent is the same on both sides: y 31-45, centre about 38.
- The dot box therefore depends on GSI `team`. With team unknown, no dot is read (`unknown`).
- In this recording the enemy (left) group again shows **no diamond**, only facet icons at the lower-left corner. "Allies only" holds in both matches seen.
- Facet icons are coloured (orange triangles, blue/white emblems) and sit in the same lower band as the dot. Dot detection must find the diamond shape on the own side only, never by colour alone anywhere in the band. A green facet icon (not seen, but possible) must not read as `ready`.

### New: the dot is independent of life state

- Dead allies show a **green** dot in t00600 (R3), t00900 (R2) and t02100 (R2, R4). Dead allies also show a dark dot (October L1/L4; t00900 R4/R5).
- So `ally_ult_state` and `life_state` are separate observations. A dead slot is not forced to `not_ready`.
- How the C2 / UI-017 card presents "dead but ult ready" is a UI choice. Show both facts; derive neither from the other.

### Life-state signal on 7.42

Mean weighted saturation over the proposed box (start+4..+53, y 6..29):
- **Dead, no flame:** 0.039-0.082.
- **Dead with flame border:** 0.111 (t01500 R3, timer 3). The flame raises the saturation of a grey portrait.
- **Alive:** min 0.141 (t01500 R2, a pale grey-white hero; the same hero reads 0.149-0.159 in other frames). The rest are 0.19-0.63.
- **The dead-with-flame and pale-alive cases are only 0.03 apart.** One global threshold would fail.
- The per-slot baseline (C §5.1) helps, since the same R2 hero alive reads ≥ 0.141. A safer feature would combine colour with the timer strip: a dead slot always showed a digit box below it in every frame, alive slots never did.
- Proposal for TOPBAR-SPEC §5.1: require both "desaturated against own baseline" and "timer strip present (bright digit pixels in y 49-58)" for `dead`. Either alone gives `unknown`.
  - This uses the strip's presence only. The number is not read (option A is unchanged).
  - Fix this before any accuracy run.

### Ground truth by eye, 7.42 (for the later fixture table)

The own team is the right group (dots only there). Legend:
- **D n** = dead with timer n.
- **A** = alive.
- Dot: **g** = green, **k** = dark, **-** = no dot on that side.
- **F** = flame border.

| Frame | Clock | Score | L1 | L2 | L3 | L4 | L5 | R1 | R2 | R3 | R4 | R5 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| t00030 | 14:04 | 12-15 | A | A | A | A | A F | A g | A k F | A g | A k | A k |
| t00090 | 15:04 | 13-18 | D 31 | A | D 11 | A | D 22 | A k | A g F | A k | A k | A k |
| t00150 | 16:04 | 14-18 | A | A | A | A | A | A k | A g F | A k | A k | D 23 k |
| t00210 | 17:04 | 14-19 | A | A | A | A | A | A g | A g F | A g | A k | A g |
| t00600 | 23:34 | 20-23 | A | A | A | A | A | A k (HP/MP bars) | D 50 k | D 13 g | A k (bars) | A k (bars) |
| t00900 | 28:34 | 24-26 | A | A F | A F | A | A | A k | D 18 g | A g | D 16 k | D 8 k |
| t01200 | 33:34 | 27-33 | D 44 | D 42 | A | A | A | A k | A g | A k F | A k | A k |
| t01500 | 38:34 | 30-39 | D 76 | D 75 | A | A | A | A k | A k | D 3 k F | A k | D 79 k |
| t01800 | 43:34 | 37-46 | D 38 | A F | D 96 | D 36 | D 60 | A g | A k | A k F | D 98 k | A k |
| t02100 | 48:34 | 40-51 | A | A | A | D 2 | A | A k | D 70 g | A g F | D 48 g | A g F |

Notes:
- The timers read here match the coordinating session's list: 50, 13, 18, 16, 8, 44, 42, 76, 75, 3, 79, 38, 96, 36, 60, 98, 2, 70, 48. The earlier 31/11/22/23 come from the first four frames.
- Pixel classification agrees with every "g"/"k" cell above, using the inner 5x5 mean:
  - green ≈ (33-43, 219-226, 58-71);
  - dark ≈ (34-45, 34-42, 28-48).
- A **gold bracket** above the timer box appears on some dead slots (t00600 R2 "50", t01500 R3 "3"; October "18" and "6"). Its meaning is unknown (possibly buyback-related, UNVERIFIED). It is not used.
- **Blue dot:** still **not observed** in 15 in-game frames across two patches. The `ready_no_mana` band stays unfixed, and the detector reports it as `unknown` until a frame shows one.
- **Flame:** seen on both sides, on alive and dead slots. `streak_flame` stays a candidate with no consumer.
- **Our own HUD:** the Kohbor "RISK … Data not ready" pill sits under the centre block (about x 890-1030, y 50-66) in all ten frames. It does not overlap any slot box. The pill showing "Data not ready" on the 2026-11-21 build is a separate observation for the vision-risk owner, not part of this consumer.

### Candidate only: ally HP and mana bars under the portraits (not approved)

- In t00600 only, the alive own-team slots R1, R4 and R5 show a red HP bar and a blue mana bar under the portrait, at about y 40-50, in the timer-strip band. The dead slots in the same frame show their timer box instead.
- None of the other nine frames of the same match shows them. So this is probably a transient state (hovering the top bar, or a held key) rather than a persistent game setting. That is UNVERIFIED and needs an owner check of the game option or the moment in the video.
- If it is real and controllable, it would be a **possible future source** for ally HP/mana percent. Today the only source is the own hero's GSI; DEC-LIVE-SECOND-MONITOR / UI-017 (the coordinating session's note) states "no ally HP".
- **Not approved.** No field, no consumer, no reading. Adding it would need its own owner decision and a check against the "no ally HP" boundary.
- Design impact now: these bars occupy the timer-strip band. The proposed "timer strip present" check for `dead` must distinguish a digit box from HP/mana bars (bars are saturated red/blue, digits are white on dark). Otherwise the result is `unknown`.

### Status

- Geometry: **measured** on 7.42 and pre-7.42 frames. No further frame is needed to start the design.
- A blue-dot frame is still wanted before `ready_no_mana` can be admitted.
- Implementation still needs the steps in "Apply order" (DEC, SRS, contracts by the owner's authorization, TOPBAR-SPEC) before code.


## Owner-approved additions (2026-11-23, relayed by local_e6af3702, recorded by an agent)

### 1. Per-slot profiles: write into the host `SlotRoster`

- The draft session owns a host `SlotRoster` with 10 slots. Each slot holds `hero`, `player_colour`, `lane_role` and `own_slot`. This roster is not yet in the repo as seen by this session; its shape is the draft session's to define.
- The in-game top-bar consumer writes its observations into the same slot profiles. It does **not** keep a separate structure.
- Fields this consumer adds to each slot:
  - `life_state`
  - `ally_ult_state` (own-team slots only)
  - `streak_flame` (candidate, no consumer)
  - `respawn_s` later, only if option B is approved
- Every field carries its own provenance: class (observed or derived), `observed_at_ms`, `frame_generation` and `session_epoch`. This is what section 2 and section 3 rule 1 require.
- **Slots are independent.** A crop, match or structural failure in one slot sets only that slot's top-bar fields to `unknown`. Other slots and other fields of the same slot (for example the draft-phase `hero`) keep their own values and provenance.
- **Writer ownership.** Each field has one writer:
  - the Draft Bar path writes `hero` in the draft phases;
  - the top-bar consumer writes the in-game fields;
  - the GSI path writes `own_slot`/team.
- **Hero consistency.** An in-game identity that disagrees with the slot's `hero` becomes `unknown` for that read (section 2.3). It never overwrites the draft value silently.
- **Ally side and dot box** come from `own_slot`/team. If either is unknown, `ally_ult_state` is `unknown` for every slot.
- **Lifetime and sinks** do not change by sharing the roster:
  - top-bar fields are cleared at match end, on epoch change, and when the top-bar switch is turned off;
  - turning the switch off clears only the top-bar fields, not the draft fields;
  - nothing goes to disk or network.
  - The roster's own contract must list these fields before they are written. That is a coordination point with the draft session.
- **TOPBAR-SPEC impact.** In C §6 ("Outputs"), the in-memory snapshot is replaced by "fields in `SlotRoster`". The C1 hook and the C2/UI-017 card read the roster.

### 2. Cheap change detection (design note; MVP measures, does not tune)

- **No extra capture.** The top-bar boxes are cropped from the frame the minimap path already acquired in that cycle (section 5, item 5). No second grab and no source reopen.
- **Sample rate.** Sample the top bar at about 4-5 Hz [P], not at the display or minimap rate. The actual rate is measured and reported.
- **Per-slot change gate.** For each slot, keep a cheap signature of its crop: a downsampled mean per channel, or a small hash of the portrait box plus the dot and timer bands.
  - Recompute that slot's classification only when the signature moves beyond a small epsilon [P].
  - Otherwise keep the previous observation and refresh its `observed_at_ms`. That is valid because the pixels were observed again and found unchanged; it is not a carried-forward value.
- **Safety limits on the gate:**
  - An unchanged signature never turns `unknown` into a known value.
  - The N-frame hysteresis (section 2.1) counts real recomputations, so a static screen cannot accumulate agreement by skipping.
  - A forced full recompute of every slot happens on: phase or epoch change, output change, occlusion change, recalibration, and at least every [P] 1 s. This keeps a missed small change bounded.
  - The epsilon must be small enough that a dot turning from dark to green, or a timer box appearing, always counts as a change. Check this against the fixture table before any accuracy run.
- **Cost reporting.** Report the top-bar cost per cycle (crop, signature, recompute count) next to the minimap cost, as section 5 item 2 requires. No limit, no tuning in the MVP (DEC-RESOURCE-BUDGET; the owner's "measure only" preference).

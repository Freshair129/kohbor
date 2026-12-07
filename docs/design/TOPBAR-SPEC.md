---
title: "In-game top bar: per-slot life state, hero identity, ally ultimate dot and respawn number (design and data contract)"
doc_id: "TOPBAR-SPEC"
status: draft
version: "0.1.0"
updated: "2026-12-08"
authority: "Lead design under DEC-TOPBAR-CV for requirement VISION-005. Written by an agent from the owner-approved change request and proposal in the coordination ledger; it adds no permission beyond DEC-TOPBAR-CV."
approval_status: "owner_approved_scope; design not reviewed"
---

# In-game top bar

During a match the game draws a bar of ten hero portraits at the top of the screen. This design reads that bar from the frame the minimap path already captures and publishes, per slot and in memory only, what the screen shows: whether the hero is alive or dead, which hero it is, the ally ultimate dot and, for a dead slot, the respawn countdown number.

Sources: [DECISION-LOG DEC-TOPBAR-CV](../governance/DECISION-LOG.md), the change request `coord:reports/2026-11-22-cr-ingame-topbar-cv.md` (sections 2-5, 9, 10 and 11) and the proposal `coord:reports/2026-11-22-topbar-spec-proposal.md` (sections A-E and the 2026-11-23 additions). The governing requirement is [VISION-005](../requirements/SRS.md); it was called VISION-TOPBAR-001 in the coordination reports of 2026-11-22/23. Numbers marked **[P]** are desk proposals, not measurements. The reader, same-frame capture wiring, settings path and dead-mark intake consumer are implemented in source. Synthetic checks do not establish native or live accuracy; VISION-005 and full UI-027 acceptance remain NOT_RUN.

## 1. Purpose and scope

In scope (DEC-TOPBAR-CV):
- `life_state` alive / dead / unknown for all ten slots (enemies, and allies under the 2026-11-22 ally extension).
- Hero identity or unknown for each slot.
- `ally_ult_state` ready / ready_no_mana / not_ready / unknown for own-team slots (2026-11-23 addition).
- `respawn_s` read from the on-screen timer of a dead slot (option B, owner decision 2026-12-01, CR section 11).

Out of scope: player names, overlay display, new alerts or events, PRE_GAME and the draft phases (the [Draft Bar](DRAFT-BAR-SPEC.md) owns those), any enemy ultimate field, ally HP and mana. Candidates with no consumer: `streak_flame` (section 5.5) and the ally HP/mana bars (section 5.6).

## 2. Why capture (evidence)

- The GSI blocks Kohbor requests today carry no roster of the other nine players ([DRAFT-BAR-SPEC](DRAFT-BAR-SPEC.md) §1). What the game can send in other blocks is recorded in [docs/data](../data/README.md) and narrated in [GSI-INTAKE-SPEC](GSI-INTAKE-SPEC.md) §10.2.
- [RISK-ADMISSION-SPEC](RISK-ADMISSION-SPEC.md) §5.2 has no admitted enemy-death source; deaths the player took no part in are a known residual (§9 there).
- **A second, independent source for deaths.** The kill and death entries of the GSI `events` block give who died and when, by player slot (verified against the in-game score on the capture of 2026-12-01). The fields are described only in [docs/data](../data/README.md) and [GSI-INTAKE-SPEC](GSI-INTAKE-SPEC.md) §10.2; this document does not restate them. If the block is admitted, its entries cross-check the top-bar `life_state` and the plausibility of a `respawn_s` read (section 5.4). **Requesting the `events` block is not approved**; it needs its own owner decision (GSI-INTAKE-SPEC §2.3 and §10.2). Until then the top bar is the only source for other players' life state and respawn number.

## 3. Capture rules

- **Phase gate.** `GamePhase::Live` (GAME_IN_PROGRESS) plus fresh admitted GSI plus the setting on plus capture enabled, not paused by the user and not invalidated. Not PRE_GAME, not the draft phases.
- **Same frame.** A second sub-rectangle of the frame the minimap path acquired in that cycle. No second grab and no source reopen on entering Live (unlike the draft mode switch, which closes and reopens the source in `apps/desktop/src-tauri/src/capture_host.rs`).
- **Minimap first.** The minimap is processed first. The top bar is skippable per cycle, runs at its own lower rate ([P] about 4-5 Hz sampling, 2026-11-23 note; the CR's first proposal was 2 Hz) and is measured, not assumed. A top-bar failure, panic or timeout never delays or drops a minimap cycle and never changes capture freshness, which stays defined by the minimap path. A top-bar failure produces unknown slots with its own reason, never `capture: lost`.
- **Output.** 1920x1080 at 100 % (96 DPI) only. Anything else is unsupported, and the real reason is shown.
- **Occlusion by Kohbor's own windows.** The top-bar boxes are checked against the overlay and orb windows. The overlay placement contract `PROTECTED_REGIONS` in `apps/desktop/src-tauri/src/overlay.rs` has a `top_bar` band of the top 5 % of the screen (54 px at 1080), which covers the portrait and dot boxes (y 0-45) but not the whole timer strip (to about y 60); the respawn digits (y 49-58) lie partly below it. Whether that band must grow for this consumer is a question for the overlay owner (`ui-overlay`); until it is answered, a Kohbor window over any box makes that box unknown.
- **Occlusion by the game's own UI** (seen in owner frames): the kill-streak announcement banner just under the bar, a tooltip line under the clock, the scoreboard panel (covers the left group's timer strip from about y 45), the lane-role labels under one group early in the game (about y 45-65), flame particles from a streak border (down to about y 60) and the ally HP/mana bars (section 5.6). Any overlap with a box makes that box unknown, never a colour change.
- **No game memory read, no injection, no input, no automation.**

## 4. Geometry

Measured by an agent on 2026-11-23 from owner frames at 1920x1080: five in-game Steam screenshots from 2026-10-16 to 2026-10-19 (before patch 7.42) and ten frames from the owner's OBS recording of 2026-11-21 (patch 7.42). This is a desk measurement with pixel reads on JPEG frames, not a native capture. The frames contain other players' names and stay in `coord:runs/topbar-20261122/` outside the repository; they are never committed or turned into fixtures without the owner's word. The geometry held to the pixel across matches, day and night and early and late game in every in-game frame, on both patches. It is valid only for 1920x1080 at 100 % and must be re-measured if a patch moves the bar.

Coordinates are output pixels; x is the inclusive start, y is from the top edge. `start` is the slot's x start.

| Item | Geometry |
| --- | --- |
| Slots | Pitch 62 px, width about 59 px. Left group starts `545 + 62k`, right group starts `1069 + 62k` (k = 0-4), mirrored about x = 960. Right-group edges are accurate to about ±2 px |
| Side mapping | Radiant left, Dire right (expected game layout; observed in these frames only) |
| Player colour bar | y 0-3, saturated; stays coloured on a dead slot, so it is excluded from the life-state box |
| Portrait | y 4 to about 39 |
| Life-state box | x `start+4 .. start+53`, y 6-29 (inside the portrait; avoids the colour bar, the facet icon and the dot corner) |
| Facet icon | Lower outer corner of each portrait, about y 24-36: bottom-left in the left group, bottom-right in the right group. Coloured even on a dead portrait; not an ult dot |
| Ult dot (own team only) | Diamond of about 14x14 px, y 31-45, centre y about 38. Own team on the left: centre x `start+35` (body `start+28 .. start+41`). Own team on the right: centre x `start+23` (body `start+17 .. start+30`). Sample the inner 5x5 at the centre |
| Timer strip (dead slots) | Dark strip under the portrait, about y 40-60. White digits at about y 49-58. In the October frames (own team left, dead slots on the left) the digits are centred near `start+35`; a separate digit centre for the right group was not measured. A small gold bracket at about y 41-43 under some dead slots has no known meaning and is not used |
| Centre block | x about 851-1068 (team kills, day/night icon, clock). Not read; GSI owns the clock |

The ally side, and therefore the dot box, comes only from admitted GSI team (own team on the left in the October frames, on the right in the 7.42 recording). With team unknown, no dot is read.

## 5. Classification

### 5.1 Life state

- **Signal (measured, mean weighted saturation over the life-state box).** Pre-7.42: dead 0.061-0.064, alive 0.153-0.665 (46 observations). 7.42: dead without flame 0.039-0.082, dead with a flame border 0.111, alive minimum 0.141 (a pale portrait that reads 0.149-0.159 in other frames), other alive 0.19-0.63. The dead-with-flame and pale-alive cases are only 0.03 apart, so one global threshold would fail.
- **Rule.** `dead` requires both: the portrait is desaturated against the slot's own alive baseline, **and** the timer strip is present (bright digit pixels in y 49-58, distinguished from HP/mana bars, which are saturated red/blue). Either alone gives `unknown`. A dead slot showed a timer box in every frame; alive slots never did. `alive` requires the portrait saturated against its baseline and no timer strip. Both need N consecutive agreeing recomputations ([P] N = 3).
- **Unknown cases.** No baseline yet, a failed structural check, occlusion (section 3), a disconnected or abandoned player, a hero not yet loaded, spectator or replay views, stale frames, unsupported output, setting off. How disconnected and abandoned players look is not yet observed; until evidence separates them, they are `unknown`, not `dead`.
- **Own hero.** GSI is authoritative for the own hero's life state and respawn seconds (CR section 3; which GSI paths the app reads is in [gsi-read-paths.json](../data/gsi-read-paths.json)). The top bar only feeds a disagreement count as a capture health signal and never overrides GSI.

### 5.2 Identity

- Reuse the Draft Bar 5b runtime reference builder ([DRAFT-BAR-SPEC](DRAFT-BAR-SPEC.md) §4 item 7): references built from the user's installed game files, never bundled. If the files cannot be read, identity is `unknown`.
- The in-game portraits are smaller than the draft cards; they get their own threshold, fixed before any accuracy run. Matching accuracy on them is unmeasured and is not assumed from 5b.
- Cross-check with the same-epoch draft identity in the slot's `hero` field: a mismatch gives `unknown` for that read and never overwrites the draft value; agreement may raise confidence. The draft result alone never fills an in-game slot.

### 5.3 Ally ultimate dot

- `ally_ult_state` per own-team slot (the own slot included): `ready` (green), `ready_no_mana` (blue), `not_ready` (dark), each for N consecutive recomputations ([P] N = 3); anything else is `unknown`.
- The detector first finds the diamond shape (dark outline, uniform inner colour) on the own side only, then classifies its colour. Colour alone anywhere in the lower band is never enough: facet icons share that band and can be coloured.
- Observed colours (inner 5x5 mean): green about (22-43, 199-226, 58-71), dark about (34-45, 34-42, 28-48). **Blue was not observed** in 15 in-game frames across two patches, so the `ready_no_mana` band is not fixed and any diamond that is neither green nor dark is `unknown` until a frame shows a blue dot.
- **No diamond drawn** (every slot at 0:30 and 0:52, probably before the ultimate is learned; cause unverified) is `unknown`, never `not_ready`.
- `not_ready` covers cooldown, missing mana and any other dark cause; it does not claim which, and the UI label is the neutral "ยังไม่พร้อม". Cooldown seconds are not read or computed.
- The dot is independent of life state: dead allies showed both green and dark dots. A dead slot is not forced to `not_ready`; consumers show both facts and derive neither from the other.
- Observed only: never derived from GSI, a cooldown table, mana or level.
- Enemy side: in both matches seen the enemy group showed no diamond, only facet icons. No enemy ultimate field exists; if a frame ever shows one, adding it needs its own owner decision (DATA-005).
- Colour bands are fixed from the owner frames in the matcher's colour space before any accuracy measurement and are not adjusted after a failure.

### 5.4 Respawn number (option B, approved 2026-12-01)

- `respawn_s` is read only from the timer strip of a slot whose `life_state` is `dead`, with digit templates built at runtime from the user's own frames or installed game font files. No game art or font is committed or shipped. Windows.Media.Ocr is a fallback candidate; its accuracy on these digits is unverified.
- **Digit box.** Inside the timer strip, digits at about y 49-58 (section 4). The exact box per side is fixed from the owner frames before any accuracy run; the right-group digit centre is not yet measured.
- **Admission.** A read is admitted only when it is plausible against the previous admitted read of the same slot in the same death: it counts down by about 1 per second of advancing game clock (GSI clock) and holds while GSI says the game is paused. Otherwise `unknown`. [P] agent proposal, not in the approved sources: a first read in a death is admitted only after N agreeing reads (N = 3, the same hysteresis as `life_state`).
- **Never a formula.** `respawn_s` is never computed from death time plus a respawn formula, a level table or any other model. A countdown shown between reads is a **derived** value and is labelled derived (section 6.2).
- A failed or low-confidence read, an occluded strip (scoreboard, flame particles, HP/mana bars, a Kohbor window), a slot not `dead`, or unknown clock or pause state gives `unknown`, never the last value carried forward as current.
- **Cross-check with GSI events (only if requested; the rules in this bullet are [P] agent proposals).** If the `events` block is admitted under its own owner decision (section 2), a hero-kill entry for a slot is a second source for the moment of death. A top-bar `dead` with no matching kill entry, or a kill entry with the slot still read `alive` after a short window [P], is counted as a disagreement (health signal, counts only) and makes the affected field `unknown` until the sources agree; neither source overrides the other. A respawn read that implies a death time inconsistent with the kill entry is not admitted. These rules are inert until the block is requested.
- Ground truth for the fixture table: the timers read by eye in the owner frames (proposal, "Ground truth by eye" tables).

### 5.5 Candidate only: `streak_flame` (no consumer)

`present` / `absent` / `unknown` from the fire border, observed only, same hysteresis. Seen on both sides and on alive and dead slots. Never mapped to a streak count or tier, never fed to announcer events (which use GSI for the own hero). Not part of any consumer; publishing or consuming it needs a later owner decision, and the matcher need not compute it.

### 5.6 Candidate only: ally HP and mana bars (not approved)

In one frame, alive own-team slots showed red HP and blue mana bars under the portrait (about y 40-50, the timer-strip band), probably a transient state; unverified. No field, no consumer, no reading. DEC-LIVE-SECOND-MONITOR states no ally HP from the top bar. The only design impact now: the timer-strip check must tell these bars from a digit box, or the result is `unknown`.

## 6. Outputs and consumers

### 6.1 Fields in the per-slot roster

The top-bar fields are written into the per-slot profiles of `draft_roster::SlotRoster` ([DRAFT-BAR-SPEC](DRAFT-BAR-SPEC.md) §6), not into a separate structure (owner-approved addition, 2026-11-23).

| Field | Slots | Values |
| --- | --- | --- |
| `life_state` | all ten | `alive` / `dead` / `unknown` |
| top-bar hero identity | all ten | hero id / `unknown` (separate from the draft `hero` field; section 5.2) |
| `ally_ult_state` | own team only | `ready` / `ready_no_mana` / `not_ready` / `unknown` |
| `respawn_s` | slots read `dead` | integer seconds / `unknown` |
| `streak_flame` | candidate | not published |

- **Provenance per field:** class (observed or derived), `confidence` (internal, never shown as a probability), `observed_at_ms`, `frame_generation` and `session_epoch`. The roster today carries `value`, `confidence`, `observed_at_ms`, `source` and `reason` per field; adding `frame_generation`, `session_epoch` and the class is a coordination point with the Draft Bar owner, and the roster contract must list these fields before they are written.
- **Writer ownership.** One writer per field: the Draft Bar path writes `hero` in the draft phases; the top-bar consumer writes the in-game fields above; the GSI path writes `own_slot` and team.
- **Slots are independent.** A failure in one slot sets only that slot's top-bar fields to `unknown`; other slots and the slot's draft fields keep their own values.
- **No hold rule for top-bar fields.** The Draft Bar keeps a known value when a later reading is unknown ([DRAFT-BAR-SPEC](DRAFT-BAR-SPEC.md) §5 hold rule and §6). Top-bar fields do not: an unknown read makes the field `unknown`; a consumer may show the last value only as a labelled past observation with its age.
- **Ally side** comes from `own_slot` and team; if either is unknown, `ally_ult_state` is `unknown` for every slot.

### 6.2 Observed and derived

Observed = read from a frame that passed the structural check, at a known `frame_generation`, within the freshness window ([P] the 5000 ms coverage rule of VISION-002). Derived = anything computed from an observation: a countdown between respawn reads, a "dead since" duration, a risk exclusion. Every consumer receives the value and its class; a derived value is never presented as observed. Unknown is never alive, dead or ready (DATA-002), and an enemy whose `life_state` is `unknown` is treated as possibly alive by every safety consumer.

### 6.3 Consumers

- **C2, deck enemy column** (control window only): per enemy slot "ตาย", "มีชีวิต" or "ไม่รู้", the age of the observation and, when admitted, the respawn seconds (labelled derived between reads).
- **Second-monitor cards** (UI-017, control window, DEC-LIVE-SECOND-MONITOR): ally `life_state` and `ally_ult_state` as `topbar.ally_ult_state`. Whether the ally card shows the respawn number is not decided (see DEC-TOPBAR-CV). If UI-017 ever renders outside the control window, that needs a contract check first.
- **Last-seen minimap consumer** (UI-027, implemented in source): the top-bar crop is read from the same acquired frame as the minimap. A current, observed dead enemy slot from the fresh, verified Live GSI team's current epoch removes that enemy's last-seen mark; intake rechecks setting, freshness, phase, ownership, team and epoch before removal. Unknown or stale life state, or the top-bar reader setting being off, keeps the mark. This is separate from C1 risk admission.
- **C1, risk admission hook:** reads the latest roster snapshot, read-only, and never waits on the top-bar consumer. It stays unwired until the RISK-ADMISSION-SPEC 0.2.0 amendment (proposal section D) is approved under DEC-RISK-DETAIL. Exclusion only, no death discount.
- Not consumers: the overlay, events, alerts, announcer text, logs and any network path.

## 7. Data contract

- **Lifetime:** the current match only. Cleared at match end (PostGame), on session epoch change, when the setting is turned off (top-bar fields only, not the draft fields) and on app exit. A crash must leave nothing (no dump of these structures).
- **Persisted preference:** the only persisted top-bar-specific value is the `topbar_reader_enabled` boolean (default `true`; [user-settings.schema.json](../../contracts/user-settings.schema.json)). No top-bar observation is persisted.
- **Forbidden sinks:** top-bar observations are barred from the [DRAFT-BAR-SPEC](DRAFT-BAR-SPEC.md) §4 item 3 sinks: disk (including caches, logs, crash reports and receipts), network, events and the event catalog, announcer text and clips, audio history, share and export files, peer projections, runtime-status and any contract schema. Logs may carry counts and reasons only, never a hero, a value per slot or a digit. The persisted boolean above is the only top-bar setting exception.
- Any new sink, longer lifetime or new field (including `streak_flame`, ally HP/mana or an enemy ultimate field) requires a new version of this contract and an owner decision.
- **Critical path:** no synchronous disk, network or inference work in critical admission (ALERT-001).

## 8. Setting

Label "อ่านแถบฮีโร่ด้านบนระหว่างเกม", default ON, separate from Draft Bar, minimap and last-seen settings. One click turns it off: the crop stops and the top-bar fields are cleared at once; existing last-seen marks remain untouched.

## 9. Cost and change detection

- **Cost:** per-cycle ms (crop, signature, recompute count), CPU and GPU in the resource readout, reported next to and combined with the minimap cost. No limit, no tuning in the MVP (DEC-RESOURCE-BUDGET).
- **Per-slot change gate** (2026-11-23 note): keep a cheap signature per slot (downsampled channel means or a small hash of the portrait box plus the dot and timer bands). Recompute that slot only when the signature moves beyond a small epsilon [P]; otherwise keep the observation and refresh `observed_at_ms`, because the pixels were observed again and found unchanged.
- **Gate limits:** an unchanged signature never turns `unknown` into a known value; hysteresis counts real recomputations only; a forced full recompute of every slot happens on phase or epoch change, output change, occlusion change, recalibration and at least every [P] 1 s; the epsilon must register a dot changing from dark to green, a timer box appearing and a digit changing. For `respawn_s` the digit band must be recomputed whenever it changes, so a countdown is read, not carried.

## 10. Evidence and tests (planned)

- **Evidence classes:** synthetic crops from the owner frames (kept outside the repository unless the owner says otherwise), Windows native and live matches are separate classes. A synthetic pass is not a native or live pass. Thresholds (life-state, dot colour bands, digit acceptance) are fixed before any measurement and are not weakened after a failure.
- **Planned tests:** the phase gate (draft, pregame and post-game give no crop); off switch clears only top-bar fields; sink tests for every forbidden sink; every unknown case in sections 5.1-5.4; the minimap is not delayed when the top-bar path panics or times out; epoch fence; flame-bordered dead slot and pale alive slot; no-diamond reads `unknown`; a green facet-like blob outside the diamond reads `unknown`; a respawn read that does not count down, or changes during pause, is not admitted; a respawn read under the scoreboard or HP/mana bars is `unknown`.

## 11. Unverified

- How disconnected or abandoned players and not-yet-loaded heroes look on the bar.
- Hero-matching accuracy on the smaller in-game portraits.
- Digit-reading accuracy, the right-group digit centre and whether Windows.Media.Ocr reads these digits.
- The colour of a `ready_no_mana` dot (blue never observed).
- The cost of the second crop in the Live cycle and its effect on the minimap rate.
- The paired minimap/top-bar crop is wired through `grab_pair` from one acquired desktop frame in source; native confirmation and the second crop's effect on minimap rate remain unmeasured (VISION-005).
- The timing of the top-bar death display relative to the minimap vanish, which matters for the C1 window, and relative to the GSI kill entry.
- Spectator and replay views, other HUD settings, and any output other than 1920x1080 at 100 %.
- The meaning of the gold bracket above some timer boxes.

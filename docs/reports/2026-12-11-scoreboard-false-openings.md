# Scoreboard false openings (2026-12-11)

Worker: scoreboard-false-openings-worker (claim `vision-risk__scoreboard-false-open-panel-stats`), delegated by claude-lead.
Worktree `F:\kohbor\.claude\worktrees\friendly-hopper-09bd3c`, branch `feat/enemy-timers-tap`, base ec55e01d. No commit, push,
Lab build or app run. Inputs: logs `kohbor-20261210-{135022,161244,170719}.log` (all commit ec55e01), owner frames
`evidence\owner-frames-20261209\scoreboard-live-{2950,1929-strip-overlay,3634-paused-dire}.webp` + `-2950-...-bilinear.bgra`.

## What decides "open" (code, established)
- `scoreboard_reader::panel_probably_open`: per row a 12x40 luma strip at x 540..551, y row_top+5..+44 (row tops 95+70k /
  477+70k). A row passes if mean < 110 AND SD < 8.0; open if >= 8 of 10 rows pass (masked rows never pass). Debounced by
  `PanelEdge` (2 agreeing samples at ~3 Hz, so ~0.6 s). The read runs on the opening sample itself.
- Suspect line: emitted when a read's matcher accepted 0 portraits; once per opening, >= 2 s apart, session cap.
- Consumer impact today: `enemy_timers` hides only on `panel_confirmed` (>= 5 accepted portraits, or unread opening < 1.5 s).
  Because the read happens on the opening sample, a false opening is unconfirmed at once: no visible hide is expected from it.
  Cost is CPU (one full read per false opening + re-reads), log budget, and the data issue below.

## Numbers
| log | openings (max openings_total) | openings with hero_rows>0 (real) | suspects | samples_taken |
|---|---|---|---|---|
| 170719 (owner: never opened) | 40 | 0 | 39 | 2197 |
| 161244 | 34 | 1 (op 29, clock 1455, 9 rows) | 60 | 6918 |
| 135022 | 121 | 4 (op 7, 8, 69, 96; 8-9 rows) | 111 | 5892 |

Note: the `accepted` field of `scoreboard_read` is newly-accepted roster rows; it is 0 on real reads too. Real reads are the
ones with `hero_rows` 8-9 and `confirmed=true`; their slot scores are 0.86-0.98 (row 0 tooltip 0.31 excepted).

170719 suspects: rows_pass 8/9/10 = 13/13/13; spacing between openings 2.9-73.5 s (median 10 s); clock 2162-2823 (day and
night). All 52 reads abstained 10/10, best portrait scores 0.35-0.74 (never near 0.82).

Gap-strip statistics of PASSING rows in suspects (all three logs alike):
- 170719: SD x10 min 0, p10 18, median 40, p90 67, max 79; mean min 20, median 45, max 92.
- 161244: SD x10 p10 14, median 37; mean median 47.  135022: SD x10 p10 16, median 38; mean median 46.

Real open panel (owner frames, same strip):
| frame | per row (mean, SD x10) |
|---|---|
| 2950 (bgra) | (82,51) own row, (35,11) (33,9) (32,5) (29,5) (27,6) (25,3) (24,2) (24,5) (23,2) |
| 1929 strip | (35,77) row0 under timers strip (masked in production), (35,9) (32,9) (31,5) (29,4), (82,53) own row, (24,3) (23,2) (23,5) (22,0) |
| 3634 paused | (35,78) row 0, (35,8) (32,9) (31,5) (29,4) (25,7) (24,3) (23,2), (81,53) own row, (22,0) |

Real non-own rows: mean 22-35, SD 0.0-1.1, smooth top-to-bottom gradient. Own-player row: mean ~82, SD ~5.2. False rows
are about 4x rougher (median SD 3.7-4.0) and brighter (median 45-47), but still under the SD < 8 / mean < 110 limits.

## Ranked causes
1. ESTABLISHED (mechanism) / INFERRED (scene): the panel pre-check is too permissive. SD < 8 and mean < 110 on a single
   12 px column is met by ordinary game-world pixels (dark, smooth terrain, fog, shadow) in 8+ of 10 rows roughly every 10-20 s
   of play. Evidence: 210 suspects in 3 logs, none of which has 8 rows with SD < 1.5; every real frame has 8-9. The scene is
   inferred: no frame of a false opening exists (by design, no pixels are kept).
2. INFERRED, contributing: a 2-sample debounce (~0.6 s) does not filter these, because the camera is often still for 0.6 s.
3. RULED OUT for the strip (inferred): Kohbor overlays being captured. In 170719 every suspect had rows_clear=10 (no opaque
   Kohbor window over the grab; timers strip hidden: no roster). The click-through windows (edge-orb x 0..311, HUD band y 0..97)
   do not reach x 540..551, y 100..801. No suspect falls inside a clip window (content_shown..content_hidden). Objective alerts
   come every 15 s, so their nearness to suspects says nothing.
4. UNKNOWN: Dota screens such as the death grey-out or shop panel. Not distinguishable without a frame or a GSI alive field.

Side observation (UNKNOWN, not the cause): in every false read the portrait boxes of rows 0 and 1 (x 85-170, y 95-216) have a
steady luma ~80 / ~92 and steady best scores 0.35-0.42 / 0.43-0.47, so something static sits there (a Dota HUD element or a
Kohbor click-through overlay; overlays are visible to capture since DEC-OVERLAY-CAPTURE-VISIBLE-20261209). It does not touch
the panel strip.

## Secondary defect found (established, code)
`ScoreboardTracker::apply` stores scepter/shard/talent/ult fields from EVERY read, including unconfirmed false openings.
In 170719 each false read reported scepter_rows=10, shard_rows=8-10, talent_rows up to 3 and ult_rows up to 3 (green pixels
in the game world taken as "ult ready"). These become held `Observed` values with a fresh age. No consumer reads them today
(only `level`, which needs a confirmed hero and two agreeing reads; level_rows was 0 on every false read), so nothing wrong is
shown yet, but it is fabricated data waiting for a consumer. Proposed: apply indicator fields only from a confirmed read
(opening accepted >= CONFIRM_MIN_HERO_ROWS). Behaviour change: lead/owner decision.

## Proposed fix (smallest, stricter only; owner decides: it is a threshold change)
Keep the existing rule unchanged and AND it with a second count: at least 7 rows whose strip mean is in [15, 45) and SD < 1.5.
- Suspects that would still open: 0 of 210 (all three logs). Max flat-dark rows in any suspect: 6.
- Real frames: 8-9 qualifying rows each (2950: 9; 1929 with production mask: 8; 3634: 8), so one more row may be lost
  (tooltip, hovered row) before a real opening is missed.
- Identity thresholds 0.82 / 0.08 and CONFIRM_MIN_HERO_ROWS untouched.
Alternatives checked: SD < 1.5 with >= 8 rows also gives 0/210 but no margin on real frames; SD < 2.0 with >= 7 lets 4/210 through.

How verified: offline only, the candidate rule evaluated on the logged per-row numbers of all 210 suspects and on the strip
numbers recomputed from the 4 owner frames (Python, same luma weights 77/150/29 >> 8, same rects). Limits: the owner frames
are lossy webp snips (1919x1079) of 2 matches on one machine; live real openings in the logs carry NO strip numbers (the
suspect line is emitted only for false ones), so the live SD of a real panel is not measured. A different Dota brightness,
gamma or HDR setting could move the mean band. Do not apply the rule before the measurement below.

## Log-only change made (to settle the unknown)
`capture_host.rs`: `scoreboard_slot_scores` (emitted for confirmed and unconfirmed reads, >= 5 s apart, <= 60/session) gets
`panel_mean` and `panel_sd_x10` (10 comma ints, -1 = masked), computed from `panel_row_stats` before the buffer is zeroed
(new `PanelStripCsv`, reusing `FalseOpenSuspect` rounding). 15 of 16 logger fields. No rule, threshold or behaviour change.
Test added: `panel_strip_csv_is_per_row_mean_and_sd_x10_with_masked_rows`. Results: see the end of this file.

## Single measurement that settles it
One match on a build with this log change in which the owner opens the scoreboard a few times (Tab, held 2 s or more).
Read `scoreboard_slot_scores` lines with confirmed=1: if every one has >= 7 rows with panel_mean in [15,45) and
panel_sd_x10 < 15, the proposed rule keeps real openings; the confirmed=0 lines of the same match re-check the false side.

## Results of the log-only change
From apps/desktop/src-tauri with CARGO_TARGET_DIR=F:/cargo-lanes/draft-probe-test: `cargo test --lib capture_host` 169 passed;
`cargo test --lib scoreboard` 29 passed / 5 ignored; after the format fix `cargo test --lib panel_strip_csv` 1 passed;
`rustfmt --edition 2021 --check src/capture_host.rs` clean. capture_host.rs sha256 f6c4bfe0574731ba54fc86e9e47c7bece8da9eac496fc332efa49e36609ed7cf
(includes other agents' uncommitted edits). Uncommitted. No Lab build, not live-verified. Not added to contracts/event-catalog.json
(sibling scoreboard diagnostics are not there either; integration-owner area).

## Stricter panel-open rule (2026-12-11, owner-approved threshold change, PANEL-OPEN only)
Worker panel-open-stricter-worker (claim `vision-risk__scoreboard-panel-open-stricter`), delegated by claude-lead. Same worktree/branch,
HEAD ec55e01d, uncommitted, other agents' edits preserved. Identity thresholds 0.82 / 0.08 and CONFIRM_MIN_HERO_ROWS (5) untouched.

Rule (`scoreboard_reader::panel_probably_open` = `panel_check(frame).open()`): the old rule unchanged (>= 8 of 10 rows with strip mean
< 110 and SD < 8) AND >= 7 "flat dark" rows: rounded strip mean in [15, 45) and rounded SD x10 < 15. Same 12x40 strip at x 540..551,
y row_top+5..+44, same luma (77/150/29 >> 8), same masking (masked rows never count). Compared on the same rounded integers the logs
carry (`panel_mean`/`panel_sd_x10`, `row_mean`/`row_sd_x10`), so every logged line can be re-checked exactly. Debounce (2 samples)
unchanged. Consts `PANEL_FLAT_MIN_MEAN`, `PANEL_FLAT_MAX_MEAN`, `PANEL_FLAT_MAX_SD_X10`, `PANEL_FLAT_MIN_ROWS` next to the old ones.

Evidence (class: logged measurements; offline script outside the repo, scratchpad `stricter_panel_check.py`):
- Logs available today: 182825, 201107, 210928, 212855, 214801 (135022/161244/170719 were rotated out of the log folder; for them
  the earlier offline check above, 0 of 210 suspects with >= 7 flat rows, stands; not re-run).
- Real: 3 confirmed=1 `scoreboard_slot_scores` lines (182825 clock 11: 8 rows; 201107 clocks 917 and 1529: 9 rows, identical numbers,
  so 2 distinct open panels). Admitted 3/3.
- False: 534 samples (177 confirmed=0 `scoreboard_slot_scores` + 357 `scoreboard_false_open_suspect`, overlapping where both were
  emitted for one read). Admitted 0/534. Histogram of flat rows: 0:410, 1:61, 2:27, 3:26, 4:6, 6:4. Max 6 (201107 clock 1472;
  182825 clocks 912 and 1666).
- Margin: false max 6 vs threshold 7; real 8-9, so one real row may be lost (tooltip, hovered row, masked row) before a miss.
  Closest false case: 182825 clock 1666 has a 7th row at SD x10 = 15 exactly; one rounding unit smoother would have admitted it
  (a relaxed check, mean [14,46) and SD x10 < 16, admits 1/534). The false side has no spare beyond that.
- Tests (synthetic + logged fixtures): `stricter_panel_clause_keeps_logged_real_openings_and_rejects_logged_false_ones` (2 real,
  3 false fixtures), `stricter_panel_clause_rejects_six_flat_rows_and_accepts_seven` (the 1666 line as 6, with SD x10 15->14 as 7;
  band edges); `a_frame_without_the_panel_yields_no_accepted_slot` now uses flat 24 (pure black is rejected by the band).
- Log-only: `scoreboard_diag` gets `panel_flat_rejects` (samples in the window where the old rule passed and the new clause rejected;
  8 of 16 fields).

Commands (from apps/desktop/src-tauri, CARGO_TARGET_DIR=F:/cargo-lanes/draft-probe-test): `cargo test --lib scoreboard` 32 passed /
5 ignored; `cargo test --lib capture_host` 175 passed; full `cargo test --lib` 1861 passed / 0 failed / 16 ignored (pre-existing warning
`scoreboard_level` unused); `rustfmt --edition 2021 --check` clean on both files. sha256 scoreboard_reader.rs d190ae39cf5f55e6...,
capture_host.rs da846052f151f24b... (both include other agents' uncommitted edits). No Lab build, app not run, NOT live-verified.

Limits: real evidence is only 2 distinct open panels from one machine plus lossy owner frames from 12-09. A different Dota
brightness/gamma/HDR setting could shift the [15,45) mean band (real non-own rows sit at 22-38). A hovered row or tooltip could take
one row; two lost rows on a frame with 8 would be a miss. The false side's nearest case is one rounding unit away.

Detect a miss in the next match: when the owner opens the scoreboard (Tab, >= 2 s) there must still be `scoreboard_read` lines with
confirmed=true and `scoreboard_slot_scores` confirmed=1. If the owner opened it and none appears, check `scoreboard_diag`
`panel_flat_rejects` in that window: a non-zero count at that time means the new clause rejected a real panel (and openings_total did
not rise). Expect `scoreboard_false_open_suspect` and confirmed=0 slot-score lines to fall to near zero, with `panel_flat_rejects`
taking the old false openings.

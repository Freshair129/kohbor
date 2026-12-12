//! Scoreboard reader (CR draft `kohbor-coord/reports/2026-12-09-cr-scoreboard-reader.md`, owner
//! request and clarification 2026-12-09).
//!
//! Slice 1: hero identity. Each row portrait is matched with the Draft Bar references,
//! thresholds and shift search (`DraftBarMatcher`), which are shared, not copied: best >= 0.82,
//! margin >= 0.08 and the contrast floor. Anything else abstains.
//!
//! Slice 2: the reader runs on EVERY opening of the scoreboard (menu or Tab), detected from
//! pixels only (no input hooks): a cheap panel check is sampled at about 3 Hz and debounced
//! ([`PanelEdge`]); each opening is read once the panel is stable, refreshed once about 1 s later
//! and re-read at most every 2 s while it stays open. Every read updates a held
//! [`ScoreboardSnapshot`] bound to the session epoch. Fields read in this slice (each passed zero
//! wrong on the owner frame with rules fixed before measuring): hero, Aghanim's Scepter and Shard
//! indicators, talent tree, ult-ready diamond. K/D/A and gold stay `None`: no template source
//! independent of the single owner frame exists yet (see [`DigitTemplates`]).
//!
//! Slice 3: hero level, matched against digit templates rendered from the installed game fonts
//! ([`LevelTemplates`]), taken only when two consecutive reads agree.
//! Supported output: 1920x1080 at 100 % only, like the draft bar.
//!
//! Privacy: the grabbed pixels include player names and avatars. They are read in memory only,
//! zeroed after the read and never logged. Only hero ids, game numbers and flags leave this
//! module. One exception outside this module (LAB-002, DEC-LAB-DEBUG-CLIPS, owner decision in chat
//! 2026-12-11): in a build with the `lab` feature, started with `KOHBOR_LAB=1` and
//! `KOHBOR_LAB_DEBUG_CLIPS=1`, the capture host copies each grab, unredacted, into the Lab debug
//! clip ring before it is zeroed and may save it locally (`lab_debug_clips`). Never in release.

use crate::draft_bar::{DraftBarMatcher, SLOT_COUNT};
use kohbor_capture::Rect;
use std::time::{Duration, Instant};

/// Panel check sampling: about 3 Hz while the gate holds.
pub(crate) const SAMPLE_INTERVAL: Duration = Duration::from_millis(300);
/// Consecutive agreeing samples needed to change the open/closed state.
pub(crate) const EDGE_SAMPLES: u8 = 2;
/// One refresh this long after the opening edge (the panel animates in).
pub(crate) const REFRESH_AFTER_OPEN: Duration = Duration::from_secs(1);
/// While the panel stays open, reads are at least this far apart.
pub(crate) const MIN_REREAD_INTERVAL: Duration = Duration::from_secs(2);
/// Confirmation for consumers that react to the scoreboard (the enemy timers strip hides only on
/// a CONFIRMED scoreboard, not on the cheap panel pre-check alone). Not a detection threshold of
/// the reader: the pre-check and the identity thresholds are unchanged. Basis (2026-12-10): the
/// three owner scoreboard frames gave 8-9 accepted portraits per read (8, 9 and 9 unmasked; 8 and
/// 9 with the strip row masked; 0 wrong) and the live reads of a real opening gave 8; the reads
/// after panel-check passes on normal play gave 0 (63 of 68 live reads, build ec55e01). Five of
/// ten is strictly below every real read seen and far above every false one: a real scoreboard
/// with up to five rows unreadable (occluded or abstained) still confirms.
pub(crate) const CONFIRM_MIN_HERO_ROWS: usize = 5;
/// While an opening has no identity read yet (a read normally runs in the same sample as the
/// opening edge, so this is only a gap of one or two samples), it counts as confirmed for at most
/// this long; after it, an opening that still has no read is NOT confirmed. So a false opening
/// that is never read hides a consumer for at most 1.5 s, while a real scoreboard is confirmed
/// by its first read (opening edge after 2 samples of 300 ms, i.e. about 0.6 s, plus the read).
pub(crate) const CONFIRM_PENDING_GRACE: Duration = Duration::from_millis(1500);
pub(crate) const OUTPUT_WIDTH: u32 = 1920;
pub(crate) const OUTPUT_HEIGHT: u32 = 1080;

/// Output-space grab: portraits (with the shift-search margin), the panel check strip and the
/// Aghanim, talent, number and ULT columns (x 80..700). It stays inside the scoreboard panel
/// (x < 920). Kohbor windows CAN cover parts of it: the enemy timers strip of a Dire player sits
/// at x 545..855, y 76..135 (over Radiant row 0) and the HUD band starts at y 0. Such rows are
/// masked per row ([`row_read_rect`], [`ScoreboardFrame::occluded_rows`]), not the whole grab.
pub(crate) const GRAB_RECT: Rect = Rect {
    x: 80,
    y: 90,
    width: 620,
    height: 730,
};

// Inner portrait boxes measured on the owner frame of 2026-12-09 (fixed before scoring):
// x 85, width 86, height 52; row tops 95 + 70k (Radiant rows 0-4) and 477 + 70k (Dire 5-9).
const PORTRAIT_X: i32 = 85;
const PORTRAIT_WIDTH: u32 = 86;
const PORTRAIT_HEIGHT: u32 = 52;
const RADIANT_TOP: i32 = 95;
const DIRE_TOP: i32 = 477;
const ROW_PITCH: i32 = 70;
/// Every read of a row (portrait with its +-2 px shift search, panel strip, Aghanim cluster,
/// talents, level with +-1 px, ULT) lies in y `top - 2 ..= top + PORTRAIT_HEIGHT + 1` and in the
/// grab's x range; that band is the row's occlusion region.
const ROW_READ_MARGIN: i32 = 2;
const ROW_READ_HEIGHT: u32 = PORTRAIT_HEIGHT + 2 * ROW_READ_MARGIN as u32;
/// The panel state is unknown again when no sample arrived for this long (about 3 samples).
pub(crate) const STALE_SAMPLE_AFTER: Duration = Duration::from_secs(1);

// Panel pre-check (saves work only; the identity thresholds are the guard): the panel gap
// between the GOLD and K columns is flat and dark in every row of an open scoreboard.
const PANEL_STRIP_X: i32 = 540;
const PANEL_STRIP_WIDTH: usize = 12;
const PANEL_STRIP_Y_OFFSET: i32 = 5;
const PANEL_STRIP_HEIGHT: usize = 40;
const PANEL_MAX_MEAN: f32 = 110.0;
const PANEL_MAX_STDDEV: f32 = 8.0;
const PANEL_MIN_ROWS: usize = 8;
// Second, stricter clause of the same pre-check, ANDed with the rule above (owner-approved
// 2026-12-11; investigation and evidence: F:\kohbor-coord\reports\2026-12-11-scoreboard-false-openings.md,
// sections "Proposed fix" and "Stricter panel-open rule"). Same strip, rectangles, luma and
// masking; a masked row never counts. A row is "flat dark" when its rounded strip mean is in
// [PANEL_FLAT_MIN_MEAN, PANEL_FLAT_MAX_MEAN) and its rounded SD x10 is below
// PANEL_FLAT_MAX_SD_X10, compared on the same rounded integers that `scoreboard_slot_scores`
// (panel_mean / panel_sd_x10) and `scoreboard_false_open_suspect` (row_mean / row_sd_x10) log,
// so any logged line can be re-checked exactly. Evidence (logged measurements, 2026-12-10):
// real open panels give 8-9 such rows (non-own rows mean 22-38, SD x10 3-9; the own-player row
// is ~82 / ~54 and does not count); false openings give at most 6 (0 of 534 logged false samples
// in logs 182825/201107/210928/212855/214801, 0 of 210 in 135022/161244/170719). Hero-identity
// thresholds and CONFIRM_MIN_HERO_ROWS are unaffected.
const PANEL_FLAT_MIN_MEAN: i64 = 15;
const PANEL_FLAT_MAX_MEAN: i64 = 45;
const PANEL_FLAT_MAX_SD_X10: i64 = 15;
const PANEL_FLAT_MIN_ROWS: usize = 7;

// ---------------------------------------------------------------------------------------------
// [P] Slice 2 colour rules, fixed BEFORE the accuracy run on the owner frame and not tuned after
// it. Geometry (output x, y relative to the row top) was measured on that frame; the leaf
// centres are the centroids of the grey (unlearned) leaves, and the wheel, Aghanim cluster and
// ULT diamond sit at the same pixels (within 1 px) in all ten rows.
// ---------------------------------------------------------------------------------------------

/// Talent leaves: (tier 1..=4 from the bottom, right side, centre x, centre y below row top).
const TALENT_LEAVES: [(u8, bool, i32, i32); 8] = [
    (1, false, 357, 37),
    (1, true, 375, 37),
    (2, false, 353, 29),
    (2, true, 379, 29),
    (3, false, 355, 21),
    (3, true, 377, 21),
    (4, false, 360, 14),
    (4, true, 372, 14),
];
/// [P] A learned leaf is orange: hue 20..=50 deg, saturation >= 0.45, value >= 0.45. An
/// unlearned leaf is grey: saturation <= 0.30, value 0.25..=0.75. A leaf needs 6 of its 3x3
/// pixels in one class; any other leaf is ambiguous and the whole tree is unknown.
const LEAF_HUE: (f32, f32) = (20.0, 50.0);
const LEAF_MIN_SATURATION: f32 = 0.45;
const LEAF_MIN_VALUE: f32 = 0.45;
const GREY_MAX_SATURATION: f32 = 0.30;
const GREY_VALUE: (f32, f32) = (0.25, 0.75);
const LEAF_MIN_VOTES: usize = 6;

/// Aghanim cluster boxes: (x0, x1, dy0, dy1) inclusive. Scepter emblem above, shard gems below.
const SCEPTER_BOX: (i32, i32, i32, i32) = (312, 329, 6, 28);
const SHARD_BOX: (i32, i32, i32, i32) = (307, 334, 32, 46);
/// [P] Lit blue: hue 190..=230 deg, saturation >= 0.50, value >= 0.55. Lit needs >= 12 such
/// pixels in the box, dark <= 2; anything between is unknown.
const AGHS_HUE: (f32, f32) = (190.0, 230.0);
const AGHS_MIN_SATURATION: f32 = 0.50;
const AGHS_MIN_VALUE: f32 = 0.55;
const AGHS_LIT_MIN: usize = 12;
const AGHS_DARK_MAX: usize = 2;

/// ULT column box (own team only on the observed frame).
const ULT_BOX: (i32, i32, i32, i32) = (668, 694, 12, 36);
/// [P] Ult ready: >= 12 green pixels (hue 100..=160 deg, saturation >= 0.50, value >= 0.45).
/// Anything else is unknown, never "not ready": the not-ready look was not observed.
const ULT_HUE: (f32, f32) = (100.0, 160.0);
const ULT_MIN_SATURATION: f32 = 0.50;
const ULT_MIN_VALUE: f32 = 0.45;
const ULT_READY_MIN: usize = 12;

/// One accepted scoreboard row: a hero id that cleared the draft thresholds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScoreboardHero {
    pub(crate) hero_id: String,
    pub(crate) confidence: f32,
}

/// A grabbed `GRAB_RECT` in tight or padded BGRA rows.
pub(crate) struct ScoreboardFrame<'a> {
    pub(crate) pixels: &'a [u8],
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) stride: u32,
    /// Rows whose [`row_read_rect`] another window may cover: every reader abstains on them and
    /// the panel check does not count them (its row minimum is unchanged).
    pub(crate) occluded_rows: [bool; SLOT_COUNT],
}

impl ScoreboardFrame<'_> {
    fn row_readable(&self, slot: usize) -> bool {
        self.valid() && slot < SLOT_COUNT && !self.occluded_rows[slot]
    }

    fn valid(&self) -> bool {
        self.width == GRAB_RECT.width
            && self.height == GRAB_RECT.height
            && self.stride >= self.width * 4
            && self.pixels.len() == self.stride as usize * self.height as usize
    }

    fn luminance(&self, x: usize, y: usize) -> f32 {
        let at = y * self.stride as usize + x * 4;
        let (blue, green, red) = (
            u32::from(self.pixels[at]),
            u32::from(self.pixels[at + 1]),
            u32::from(self.pixels[at + 2]),
        );
        ((red * 77 + green * 150 + blue * 29) >> 8) as f32
    }

    /// RGB at an output pixel, `None` outside the grab.
    fn rgb(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        let (lx, ly) = (x - GRAB_RECT.x, y - GRAB_RECT.y);
        if lx < 0 || ly < 0 || lx >= self.width as i32 || ly >= self.height as i32 {
            return None;
        }
        let at = ly as usize * self.stride as usize + lx as usize * 4;
        Some([self.pixels[at + 2], self.pixels[at + 1], self.pixels[at]])
    }
}

/// Hue in degrees (0..360), saturation and value (0..1), as Python's `colorsys`.
fn hsv([red, green, blue]: [u8; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(red) / 255.0,
        f32::from(green) / 255.0,
        f32::from(blue) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let value = max;
    if delta <= f32::EPSILON || max <= f32::EPSILON {
        return (0.0, 0.0, value);
    }
    let saturation = delta / max;
    let hue = if (max - r).abs() <= f32::EPSILON {
        ((g - b) / delta).rem_euclid(6.0)
    } else if (max - g).abs() <= f32::EPSILON {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (hue * 60.0, saturation, value)
}

fn row_top(slot: usize) -> i32 {
    if slot < 5 {
        RADIANT_TOP + ROW_PITCH * slot as i32
    } else {
        DIRE_TOP + ROW_PITCH * (slot as i32 - 5)
    }
}

/// The inner portrait box of scoreboard row `slot` in output coordinates.
pub(crate) fn portrait_rect(slot: usize) -> Rect {
    Rect {
        x: PORTRAIT_X,
        y: row_top(slot),
        width: PORTRAIT_WIDTH,
        height: PORTRAIT_HEIGHT,
    }
}

/// The output-space band that holds every read of row `slot` (its occlusion region).
pub(crate) fn row_read_rect(slot: usize) -> Rect {
    Rect {
        x: GRAB_RECT.x,
        y: row_top(slot) - ROW_READ_MARGIN,
        width: GRAB_RECT.width,
        height: ROW_READ_HEIGHT,
    }
}

/// The output is the supported one for the fixed boxes (1920x1080 at 96 DPI).
pub(crate) fn output_supported(width: u32, height: u32, dpi: u32) -> bool {
    width == OUTPUT_WIDTH && height == OUTPUT_HEIGHT && dpi == 96
}

/// Cheap check that the scoreboard panel is probably open: the dark gap strip passes the coarse
/// rule in at least `PANEL_MIN_ROWS` of the ten rows AND is flat dark in at least
/// `PANEL_FLAT_MIN_ROWS` rows. Occluded rows never count.
pub(crate) fn panel_probably_open(frame: &ScoreboardFrame<'_>) -> bool {
    panel_check(frame).open()
}

/// Outcome of both clauses of the panel pre-check for one grab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PanelCheck {
    /// The original rule (`PANEL_MIN_ROWS` rows with mean < 110 and SD < 8) holds.
    pub(crate) coarse: bool,
    /// The stricter clause (`PANEL_FLAT_MIN_ROWS` flat dark rows) holds.
    pub(crate) flat: bool,
}

impl PanelCheck {
    pub(crate) fn open(&self) -> bool {
        self.coarse && self.flat
    }

    /// The coarse rule alone would have opened the panel; the stricter clause rejected it.
    /// Log-only counter input.
    pub(crate) fn rejected_by_flat_clause(&self) -> bool {
        self.coarse && !self.flat
    }

    fn from_stats(stats: &[PanelRowStat; SLOT_COUNT]) -> Self {
        Self {
            coarse: stats.iter().filter(|row| row.passes()).count() >= PANEL_MIN_ROWS,
            flat: stats.iter().filter(|row| row.flat_dark()).count() >= PANEL_FLAT_MIN_ROWS,
        }
    }
}

/// Both clauses of the panel pre-check; both false for a malformed grab.
pub(crate) fn panel_check(frame: &ScoreboardFrame<'_>) -> PanelCheck {
    panel_row_stats(frame).map_or_else(PanelCheck::default, |stats| PanelCheck::from_stats(&stats))
}

/// The numbers the panel check used for one row: luminance mean and standard deviation of the
/// gap strip, `None` when the row is occluded (it never counts). Diagnostics only: no pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PanelRowStat {
    pub(crate) mean_sd: Option<(f32, f32)>,
}

impl PanelRowStat {
    /// The row counts toward `PANEL_MIN_ROWS` (the unchanged pre-check rule).
    pub(crate) fn passes(&self) -> bool {
        self.mean_sd
            .is_some_and(|(mean, sd)| mean < PANEL_MAX_MEAN && sd < PANEL_MAX_STDDEV)
    }

    /// The row counts toward `PANEL_FLAT_MIN_ROWS`: rounded mean in
    /// [`PANEL_FLAT_MIN_MEAN`, `PANEL_FLAT_MAX_MEAN`) and rounded SD x10 below
    /// `PANEL_FLAT_MAX_SD_X10` (the integers the diagnostics log). Masked rows never count.
    pub(crate) fn flat_dark(&self) -> bool {
        self.mean_sd.is_some_and(|(mean, sd)| {
            let mean = mean.round() as i64;
            let sd_x10 = (sd * 10.0).round() as i64;
            (PANEL_FLAT_MIN_MEAN..PANEL_FLAT_MAX_MEAN).contains(&mean)
                && sd_x10 < PANEL_FLAT_MAX_SD_X10
        })
    }

    /// Fixed log code of the rule outcome: `pass`, `fail_mean`, `fail_sd`, `fail_mean_sd` or
    /// `masked`.
    pub(crate) fn rule(&self) -> &'static str {
        match self.mean_sd {
            None => "masked",
            Some((mean, sd)) => match (mean < PANEL_MAX_MEAN, sd < PANEL_MAX_STDDEV) {
                (true, true) => "pass",
                (false, true) => "fail_mean",
                (true, false) => "fail_sd",
                (false, false) => "fail_mean_sd",
            },
        }
    }
}

/// Per-row numbers of the panel check, `None` for a malformed grab.
pub(crate) fn panel_row_stats(frame: &ScoreboardFrame<'_>) -> Option<[PanelRowStat; SLOT_COUNT]> {
    if !frame.valid() {
        return None;
    }
    let x0 = (PANEL_STRIP_X - GRAB_RECT.x) as usize;
    Some(std::array::from_fn(|slot| {
        if !frame.row_readable(slot) {
            return PanelRowStat::default();
        }
        let y0 = (row_top(slot) + PANEL_STRIP_Y_OFFSET - GRAB_RECT.y) as usize;
        let mut values = Vec::with_capacity(PANEL_STRIP_WIDTH * PANEL_STRIP_HEIGHT);
        for y in y0..y0 + PANEL_STRIP_HEIGHT {
            for x in x0..x0 + PANEL_STRIP_WIDTH {
                values.push(frame.luminance(x, y));
            }
        }
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / values.len() as f32;
        PanelRowStat {
            mean_sd: Some((mean, variance.sqrt())),
        }
    }))
}

/// Enough rows are unoccluded for the panel check to pass at all (`PANEL_MIN_ROWS`, unchanged).
pub(crate) fn panel_detectable(occluded_rows: &[bool; SLOT_COUNT]) -> bool {
    occluded_rows.iter().filter(|occluded| !**occluded).count() >= PANEL_MIN_ROWS
}

/// Read the ten row portraits. `None` when the frame is not a valid grab or the panel is
/// probably closed (nothing was attempted); otherwise one entry per slot, `None` = abstain.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn read_heroes(
    matcher: &DraftBarMatcher,
    frame: &ScoreboardFrame<'_>,
) -> Option<Vec<Option<ScoreboardHero>>> {
    if !panel_probably_open(frame) {
        return None;
    }
    Some(read_portraits(matcher, frame))
}

/// Identity only, without the panel check (the caller has done it).
pub(crate) fn read_portraits(
    matcher: &DraftBarMatcher,
    frame: &ScoreboardFrame<'_>,
) -> Vec<Option<ScoreboardHero>> {
    read_portraits_scored(matcher, frame)
        .into_iter()
        .map(|(hero, _)| hero)
        .collect()
}

/// [`read_portraits`] plus the log-safe score of each row. The accept rule is the matcher's,
/// unchanged: this only keeps the numbers the matcher already computed.
pub(crate) fn read_portraits_scored(
    matcher: &DraftBarMatcher,
    frame: &ScoreboardFrame<'_>,
) -> Vec<(Option<ScoreboardHero>, SlotScore)> {
    if !frame.valid() {
        return vec![(None, SlotScore::unread(SlotScoreReason::OccludedOrInvalid)); SLOT_COUNT];
    }
    (0..SLOT_COUNT)
        .map(|slot| {
            if !frame.row_readable(slot) {
                return (None, SlotScore::unread(SlotScoreReason::OccludedOrInvalid));
            }
            let rect = portrait_rect(slot);
            let local = Rect {
                x: rect.x - GRAB_RECT.x,
                y: rect.y - GRAB_RECT.y,
                ..rect
            };
            let Some(reading) = matcher.classify_frame_box(
                frame.pixels,
                frame.width,
                frame.height,
                frame.stride,
                local,
            ) else {
                // No references, or the box is outside the grab.
                let reason = if matcher.is_empty() {
                    SlotScoreReason::Other
                } else {
                    SlotScoreReason::OccludedOrInvalid
                };
                return (None, SlotScore::unread(reason));
            };
            let score = SlotScore::from_reading(&reading);
            let hero = reading.hero_id.map(|hero_id| ScoreboardHero {
                hero_id,
                confidence: reading.confidence,
            });
            (hero, score)
        })
        .collect()
}

/// Coded outcome of one scoreboard row for the `scoreboard_slot_scores` log line. The numeric
/// values are the log contract: 0 read ok, 1 best score below the accept threshold, 2 margin to
/// the runner-up too small, 3 accepted by the matcher but not taken by the roster (duplicate or
/// conflict), 4 row occluded or crop invalid, 5 other (flat or empty crop, no references).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotScoreReason {
    ReadOk = 0,
    BelowThreshold = 1,
    MarginTooSmall = 2,
    RosterRejected = 3,
    OccludedOrInvalid = 4,
    Other = 5,
}

/// Log-safe numbers of one row read: best score and margin to the runner-up (0..1), `None` when
/// the matcher produced no score, the coded reason and whether the crop was flat or empty. No
/// hero id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SlotScore {
    pub(crate) best: Option<f32>,
    pub(crate) margin: Option<f32>,
    pub(crate) reason: SlotScoreReason,
    pub(crate) flat: bool,
}

impl SlotScore {
    fn unread(reason: SlotScoreReason) -> Self {
        Self {
            best: None,
            margin: None,
            reason,
            flat: false,
        }
    }

    /// Map a matcher reading to the coded reason. The thresholds are the matcher's own constants
    /// (read through [`crate::draft_bar::accept_thresholds`]); nothing here decides acceptance.
    pub(crate) fn from_reading(reading: &crate::draft_bar::BoxReading) -> Self {
        use crate::draft_bar::MatchReason;
        let (min_confidence, _) = crate::draft_bar::accept_thresholds();
        let scored = Self {
            best: Some(reading.confidence),
            margin: Some(reading.margin),
            reason: SlotScoreReason::ReadOk,
            flat: false,
        };
        match reading.reason {
            MatchReason::Identified if reading.hero_id.is_some() => scored,
            MatchReason::LowConfidence if reading.confidence < min_confidence => Self {
                reason: SlotScoreReason::BelowThreshold,
                ..scored
            },
            MatchReason::LowConfidence => Self {
                reason: SlotScoreReason::MarginTooSmall,
                ..scored
            },
            MatchReason::EmptySlot | MatchReason::LowContrast => Self {
                flat: true,
                ..Self::unread(SlotScoreReason::Other)
            },
            _ => Self::unread(SlotScoreReason::Other),
        }
    }
}

/// The `scoreboard_slot_scores` payload: ten comma-separated integers per field, rows Radiant
/// 0-4 then Dire 5-9, scores in hundredths (-1 = no score), reasons as ten digits, flat rows as
/// a bit mask. Strings because the logger drops array values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotScoresLine {
    pub(crate) best_x100: String,
    pub(crate) second_x100: String,
    pub(crate) margin_x100: String,
    pub(crate) reasons: String,
    pub(crate) flat_mask: u16,
}

pub(crate) fn encode_slot_scores(scores: &[SlotScore]) -> SlotScoresLine {
    let hundredths = |value: Option<f32>| {
        value.map_or(-1, |value| (value.clamp(0.0, 1.0) * 100.0).round() as i32)
    };
    let join = |values: Vec<i32>| {
        values
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(",")
    };
    let rows = &scores[..scores.len().min(SLOT_COUNT)];
    SlotScoresLine {
        best_x100: join(rows.iter().map(|row| hundredths(row.best)).collect()),
        second_x100: join(
            rows.iter()
                .map(|row| match (row.best, row.margin) {
                    (Some(best), Some(margin)) => hundredths(Some((best - margin).max(0.0))),
                    _ => -1,
                })
                .collect(),
        ),
        margin_x100: join(rows.iter().map(|row| hundredths(row.margin)).collect()),
        reasons: rows
            .iter()
            .map(|row| char::from(b'0' + row.reason as u8))
            .collect(),
        flat_mask: rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.flat)
            .fold(0, |mask, (slot, _)| mask | 1 << slot),
    }
}

/// Mean and population standard deviation of the luminance (0..255, the panel check's weights)
/// over an output-space rect. `None` when the rect is empty or not fully inside a valid grab.
/// Diagnostics only: the pixels are not kept.
fn rect_luma_stats(frame: &ScoreboardFrame<'_>, rect: Rect) -> Option<(f32, f32)> {
    if !frame.valid() || rect.width == 0 || rect.height == 0 {
        return None;
    }
    let (lx, ly) = (rect.x - GRAB_RECT.x, rect.y - GRAB_RECT.y);
    if lx < 0
        || ly < 0
        || lx as u32 + rect.width > frame.width
        || ly as u32 + rect.height > frame.height
    {
        return None;
    }
    let (mut sum, mut sum_sq) = (0.0f64, 0.0f64);
    for y in ly as usize..ly as usize + rect.height as usize {
        for x in lx as usize..lx as usize + rect.width as usize {
            let value = f64::from(frame.luminance(x, y));
            sum += value;
            sum_sq += value * value;
        }
    }
    let count = f64::from(rect.width) * f64::from(rect.height);
    let mean = sum / count;
    let variance = (sum_sq / count - mean * mean).max(0.0);
    Some((mean as f32, variance.sqrt() as f32))
}

/// Log-only luminance numbers of the portrait boxes for `scoreboard_slot_scores`: the mean of
/// every row's inner portrait box (the box the matcher scores, without its shift search) and,
/// for row index 0, the mean of its top and bottom halves and the standard deviation of the top
/// half. The game's "Scoreboard" hover tooltip covers the top of row 0's portrait (coord report
/// 2026-12-10-scoreboard-row1-abstain.md, E4); a dark, flat top half against a textured bottom
/// half separates it from a normal portrait. Integers 0..255 (`-1` = occluded or not readable).
/// Nothing here changes a read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PortraitLuma {
    /// Ten comma-separated row means, rows Radiant 0-4 then Dire 5-9.
    pub(crate) rows: String,
    pub(crate) row0_top: i32,
    pub(crate) row0_bottom: i32,
    pub(crate) row0_top_sd: i32,
}

/// The two halves of row 0's portrait box (top gets the odd middle row, if any).
fn row0_halves() -> (Rect, Rect) {
    let rect = portrait_rect(0);
    let top_height = rect.height.div_ceil(2);
    (
        Rect {
            height: top_height,
            ..rect
        },
        Rect {
            y: rect.y + top_height as i32,
            height: rect.height - top_height,
            ..rect
        },
    )
}

pub(crate) fn portrait_luma(frame: &ScoreboardFrame<'_>) -> PortraitLuma {
    let round = |value: Option<f32>| value.map_or(-1, |value| value.round() as i32);
    let readable = |slot: usize| frame.row_readable(slot);
    let rows = (0..SLOT_COUNT)
        .map(|slot| {
            let mean = readable(slot)
                .then(|| rect_luma_stats(frame, portrait_rect(slot)))
                .flatten()
                .map(|(mean, _)| mean);
            round(mean).to_string()
        })
        .collect::<Vec<_>>()
        .join(",");
    let (top, bottom) = row0_halves();
    let top_stats = readable(0).then(|| rect_luma_stats(frame, top)).flatten();
    let bottom_mean = readable(0)
        .then(|| rect_luma_stats(frame, bottom))
        .flatten()
        .map(|(mean, _)| mean);
    PortraitLuma {
        rows,
        row0_top: round(top_stats.map(|(mean, _)| mean)),
        row0_bottom: round(bottom_mean),
        row0_top_sd: round(top_stats.map(|(_, sd)| sd)),
    }
}

// ---------------------------------------------------------------------------------------------
// Slice 2: per-row indicator fields
// ---------------------------------------------------------------------------------------------

/// Learned talent leaves: bit `(tier - 1) * 2 + right`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Talents(u8);

#[allow(dead_code)] // Consumer API (no consumer wired yet).
impl Talents {
    fn with(self, tier: u8, right: bool) -> Self {
        Self(self.0 | 1 << ((tier - 1) * 2 + u8::from(right)))
    }

    /// Whether the leaf of `tier` (1..=4, bottom first) on the given side is learned.
    pub(crate) fn learned(self, tier: u8, right: bool) -> bool {
        (1..=4).contains(&tier) && self.0 & (1 << ((tier - 1) * 2 + u8::from(right))) != 0
    }

    pub(crate) fn count(self) -> u32 {
        self.0.count_ones()
    }
}

/// One row's indicator fields from one read; `None` = not shown or not readable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowRead {
    pub(crate) aghs_scepter: Option<bool>,
    pub(crate) aghs_shard: Option<bool>,
    pub(crate) talents: Option<Talents>,
    pub(crate) ult_ready: Option<bool>,
    /// One read's level; the snapshot needs two consecutive agreeing reads.
    pub(crate) level: Option<u8>,
}

fn count_in_box(
    frame: &ScoreboardFrame<'_>,
    top: i32,
    (x0, x1, dy0, dy1): (i32, i32, i32, i32),
    test: impl Fn((f32, f32, f32)) -> bool,
) -> Option<usize> {
    let mut count = 0;
    for y in top + dy0..=top + dy1 {
        for x in x0..=x1 {
            if test(hsv(frame.rgb(x, y)?)) {
                count += 1;
            }
        }
    }
    Some(count)
}

fn in_range(value: f32, (low, high): (f32, f32)) -> bool {
    (low..=high).contains(&value)
}

fn aghs_lit(frame: &ScoreboardFrame<'_>, top: i32, area: (i32, i32, i32, i32)) -> Option<bool> {
    let lit = count_in_box(frame, top, area, |(h, s, v)| {
        in_range(h, AGHS_HUE) && s >= AGHS_MIN_SATURATION && v >= AGHS_MIN_VALUE
    })?;
    if lit >= AGHS_LIT_MIN {
        Some(true)
    } else if lit <= AGHS_DARK_MAX {
        Some(false)
    } else {
        None
    }
}

fn talents(frame: &ScoreboardFrame<'_>, top: i32) -> Option<Talents> {
    let mut learned = Talents::default();
    for (tier, right, x, dy) in TALENT_LEAVES {
        let (mut orange, mut grey) = (0, 0);
        for y in top + dy - 1..=top + dy + 1 {
            for x in x - 1..=x + 1 {
                let (h, s, v) = hsv(frame.rgb(x, y)?);
                if in_range(h, LEAF_HUE) && s >= LEAF_MIN_SATURATION && v >= LEAF_MIN_VALUE {
                    orange += 1;
                } else if s <= GREY_MAX_SATURATION && in_range(v, GREY_VALUE) {
                    grey += 1;
                }
            }
        }
        if orange >= LEAF_MIN_VOTES {
            learned = learned.with(tier, right);
        } else if grey < LEAF_MIN_VOTES {
            return None;
        }
    }
    Some(learned)
}

fn ult_ready(frame: &ScoreboardFrame<'_>, top: i32) -> Option<bool> {
    let green = count_in_box(frame, top, ULT_BOX, |(h, s, v)| {
        in_range(h, ULT_HUE) && s >= ULT_MIN_SATURATION && v >= ULT_MIN_VALUE
    })?;
    (green >= ULT_READY_MIN).then_some(true)
}

/// Read the indicator fields of all ten rows (the caller has done the panel check); the level
/// only when font templates are available.
pub(crate) fn read_rows(
    frame: &ScoreboardFrame<'_>,
    levels: Option<&LevelTemplates>,
) -> Vec<RowRead> {
    if !frame.valid() {
        return vec![RowRead::default(); SLOT_COUNT];
    }
    (0..SLOT_COUNT)
        .map(|slot| {
            if !frame.row_readable(slot) {
                return RowRead::default();
            }
            let top = row_top(slot);
            RowRead {
                aghs_scepter: aghs_lit(frame, top, SCEPTER_BOX),
                aghs_shard: aghs_lit(frame, top, SHARD_BOX),
                talents: talents(frame, top),
                ult_ready: ult_ready(frame, top),
                level: levels.and_then(|templates| read_level(frame, slot, templates).ok()),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Digit reader (assessment only; NOT wired into the snapshot)
//
// No digit reader in the repository fits: `topbar_cv` reads 9x12 cells bound to the top-bar
// geometry, and its runtime template sources (user frames labelled by GSI, game font files) are
// not wired. This small reader segments a number field and matches each glyph with per-font
// templates. [P] Rules fixed before measuring: glyph pixels have luma >= 0.5 x the field's peak
// and the peak is >= 120; runs narrower than 2 px are noise, wider than 10 px abstain; every
// glyph needs correlation >= 0.85 and a margin >= 0.10 over the next digit (shift search +-1 px);
// all ten templates of the font must exist; level 1..=30, K/D/A 0..=99, gold 0..=99999, no
// leading zero. The only scoreboard frame is the one being measured, so templates for it can
// only come from that same frame; the fields stay unknown until an independent template source
// (e.g. the own row labelled by GSI over several openings) is verified.
// ---------------------------------------------------------------------------------------------

/// Number fields of a row and their font group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum DigitField {
    Level,
    Gold,
    Kills,
    Deaths,
    Assists,
}

#[cfg_attr(not(test), allow(dead_code))]
impl DigitField {
    pub(crate) const ALL: [Self; 5] = [
        Self::Level,
        Self::Gold,
        Self::Kills,
        Self::Deaths,
        Self::Assists,
    ];

    /// Output x range (inclusive) of the field's digits.
    fn columns(self) -> (i32, i32) {
        match self {
            Self::Level => (404, 427),
            Self::Gold => (462, 532),
            Self::Kills => (558, 588),
            Self::Deaths => (593, 623),
            Self::Assists => (627, 659),
        }
    }

    fn font(self) -> usize {
        match self {
            Self::Level => 0,
            Self::Gold => 1,
            Self::Kills | Self::Deaths | Self::Assists => 2,
        }
    }

    fn plausible(self, value: u32) -> bool {
        match self {
            Self::Level => (1..=30).contains(&value),
            Self::Gold => value <= 99_999,
            Self::Kills | Self::Deaths | Self::Assists => value <= 99,
        }
    }
}

const DIGIT_DY: i32 = 19;
const DIGIT_HEIGHT: usize = 13;
const CELL_WIDTH: usize = 10;
const GLYPH_MIN_PEAK: f32 = 120.0;
const GLYPH_RELATIVE: f32 = 0.5;
const GLYPH_MIN_WIDTH: usize = 2;
const GLYPH_MAX_WIDTH: usize = 10;
const MAX_GLYPHS: usize = 5;
pub(crate) const MIN_DIGIT_SCORE: f32 = 0.85;
pub(crate) const MIN_DIGIT_MARGIN: f32 = 0.10;

struct FieldGlyphs {
    grid: Vec<f32>,
    width: usize,
    centres: Vec<usize>,
}

impl FieldGlyphs {
    fn cell(&self, glyph: usize, shift: i32) -> Vec<f32> {
        let half = (CELL_WIDTH / 2) as i32;
        let mut cell = Vec::with_capacity(CELL_WIDTH * DIGIT_HEIGHT);
        for row in 0..DIGIT_HEIGHT {
            for col in 0..CELL_WIDTH as i32 {
                let x = self.centres[glyph] as i32 + shift - half + col;
                cell.push(if x < 0 || x as usize >= self.width {
                    0.0
                } else {
                    self.grid[row * self.width + x as usize]
                });
            }
        }
        cell
    }
}

#[cfg_attr(not(test), allow(dead_code))]
fn segment_field(
    frame: &ScoreboardFrame<'_>,
    slot: usize,
    field: DigitField,
) -> Result<FieldGlyphs, &'static str> {
    if !frame.valid() || slot >= SLOT_COUNT {
        return Err("invalid_frame");
    }
    if frame.occluded_rows[slot] {
        return Err("occluded");
    }
    let (x0, x1) = field.columns();
    let width = (x1 - x0 + 1) as usize;
    let top = row_top(slot) + DIGIT_DY;
    let mut grid = vec![0.0_f32; width * DIGIT_HEIGHT];
    for row in 0..DIGIT_HEIGHT {
        for col in 0..width {
            let [r, g, b] = frame
                .rgb(x0 + col as i32, top + row as i32)
                .ok_or("outside_grab")?;
            grid[row * width + col] =
                ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as f32;
        }
    }
    let peak = grid.iter().copied().fold(0.0_f32, f32::max);
    if peak < GLYPH_MIN_PEAK {
        return Err("not_shown");
    }
    let threshold = peak * GLYPH_RELATIVE;
    let bright: Vec<bool> = (0..width)
        .map(|col| (0..DIGIT_HEIGHT).any(|row| grid[row * width + col] >= threshold))
        .collect();
    let mut runs = Vec::new();
    let mut col = 0;
    while col < width {
        if !bright[col] {
            col += 1;
            continue;
        }
        let start = col;
        while col < width && bright[col] {
            col += 1;
        }
        runs.push((start, col - 1));
    }
    runs.retain(|(start, end)| end - start + 1 >= GLYPH_MIN_WIDTH);
    if runs.is_empty() {
        return Err("no_digits");
    }
    if runs.len() > MAX_GLYPHS {
        return Err("too_many_glyphs");
    }
    if runs
        .iter()
        .any(|(start, end)| end - start + 1 > GLYPH_MAX_WIDTH)
    {
        return Err("glyph_too_wide");
    }
    if runs.first().is_some_and(|run| run.0 == 0)
        || runs.last().is_some_and(|run| run.1 == width - 1)
    {
        return Err("glyph_cut_off");
    }
    for value in &mut grid {
        *value /= 255.0;
    }
    Ok(FieldGlyphs {
        grid,
        width,
        centres: runs.iter().map(|(start, end)| (start + end) / 2).collect(),
    })
}

fn correlation(left: &[f32], right: &[f32]) -> f32 {
    let n = left.len() as f32;
    let (ml, mr) = (left.iter().sum::<f32>() / n, right.iter().sum::<f32>() / n);
    let (mut cov, mut vl, mut vr) = (0.0, 0.0, 0.0);
    for (a, b) in left.iter().zip(right) {
        cov += (a - ml) * (b - mr);
        vl += (a - ml).powi(2);
        vr += (b - mr).powi(2);
    }
    if vl <= f32::EPSILON || vr <= f32::EPSILON {
        return 0.0;
    }
    cov / (vl * vr).sqrt()
}

/// One digit's averaged glyph cell and its sample count; `None` until a digit was learned.
type DigitGlyph = Option<(Vec<f32>, u32)>;

/// In-memory digit templates per font group (level, gold, K/D/A): averaged cells.
#[derive(Clone, Debug, Default)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct DigitTemplates {
    fonts: [[DigitGlyph; 10]; 3],
}

#[cfg_attr(not(test), allow(dead_code))]
impl DigitTemplates {
    /// Learn the glyphs of one field whose value is known (`label`).
    pub(crate) fn learn(
        &mut self,
        frame: &ScoreboardFrame<'_>,
        slot: usize,
        field: DigitField,
        label: u32,
    ) -> Result<(), &'static str> {
        let glyphs = segment_field(frame, slot, field)?;
        let digits: Vec<usize> = label
            .to_string()
            .bytes()
            .map(|b| usize::from(b - b'0'))
            .collect();
        if digits.len() != glyphs.centres.len() {
            return Err("glyph_count_mismatch");
        }
        for (index, digit) in digits.into_iter().enumerate() {
            let cell = glyphs.cell(index, 0);
            let entry =
                self.fonts[field.font()][digit].get_or_insert_with(|| (vec![0.0; cell.len()], 0));
            for (sum, value) in entry.0.iter_mut().zip(&cell) {
                *sum += value;
            }
            entry.1 += 1;
        }
        Ok(())
    }

    fn complete(&self, field: DigitField) -> bool {
        self.fonts[field.font()].iter().all(Option::is_some)
    }

    fn cells(&self, field: DigitField) -> Vec<Vec<f32>> {
        self.fonts[field.font()]
            .iter()
            .flatten()
            .map(|(sum, n)| sum.iter().map(|v| v / *n as f32).collect())
            .collect()
    }
}

/// Read one number field with the templates, or the reason it abstains.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn read_field(
    frame: &ScoreboardFrame<'_>,
    slot: usize,
    field: DigitField,
    templates: &DigitTemplates,
) -> Result<u32, &'static str> {
    if !templates.complete(field) {
        return Err("templates_incomplete");
    }
    let cells = templates.cells(field);
    let glyphs = segment_field(frame, slot, field)?;
    let mut value = 0_u32;
    for glyph in 0..glyphs.centres.len() {
        let mut scores = [f32::MIN; 10];
        for shift in -1..=1 {
            let sample = glyphs.cell(glyph, shift);
            for (digit, cell) in cells.iter().enumerate() {
                scores[digit] = scores[digit].max(correlation(&sample, cell));
            }
        }
        let mut ranked: Vec<(f32, u32)> = scores.iter().copied().zip(0..10).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        if ranked[0].0 < MIN_DIGIT_SCORE || ranked[0].0 - ranked[1].0 < MIN_DIGIT_MARGIN {
            return Err("low_confidence");
        }
        if glyph == 0 && ranked[0].1 == 0 && glyphs.centres.len() > 1 {
            return Err("leading_zero");
        }
        value = value * 10 + ranked[0].1;
    }
    if !field.plausible(value) {
        return Err("out_of_range");
    }
    Ok(value)
}

// ---------------------------------------------------------------------------------------------
// Slice 3: hero level from digit templates rendered from the installed game fonts
//
// The scoreboard level is an 18 px, normal-weight label in the game's own fonts (panorama styles
// in the game VPK): enemy rows (`#EnemyPlayerLevel`) use `defaultFont` = Radiance, own-team rows
// (`#LevelLabel` in the XP circle) use `monospaceNumbersFont` = RadianceM. Both fonts are loose
// files of the installed game (`game/dota/panorama/fonts`). They are rendered at run time with
// Windows GDI (an existing dependency; no new crate) and nothing derived from them is stored.
//
// [P] Rule fixed BEFORE measuring on the owner frame (2026-12-10) and not tuned after it: every
// glyph's best Pearson correlation over all templates of one digit and shifts dx, dy in -1..=1 is
// >= 0.80 and beats the best other digit by >= 0.10; 1 or 2 glyphs (segmentation as
// `segment_field`); no leading zero; value 1..=30. The held snapshot takes a level only when two
// consecutive reads of the session agree ([`ScoreboardTracker::apply`]). Anything else is unknown.
// Template self-check before measuring: the highest cross-digit correlation is 0.755 (3 vs 8).
// ---------------------------------------------------------------------------------------------

/// Installed game font files (under `game/dota/panorama/fonts`) and their face names.
pub(crate) const LEVEL_FONTS: [(&str, &str); 2] = [
    ("radiance-regular.otf", "Radiance"),
    ("radiancem-regular.otf", "RadianceM"),
];
/// CSS font size of both level labels (em height in output pixels at 1080p, 100 %).
pub(crate) const LEVEL_EM_PX: usize = 18;
/// Render variants: (supersampling factor, x phase, y phase) in supersampled pixels. Factor 1 is
/// GDI's own hinted rendering; factor 4 is box-downsampled at four sub-pixel phases.
pub(crate) const LEVEL_RENDER_VARIANTS: [(usize, usize, usize); 5] =
    [(1, 0, 0), (4, 0, 0), (4, 2, 0), (4, 0, 2), (4, 2, 2)];
/// Render canvas side and glyph origin, in output pixels.
pub(crate) const LEVEL_CANVAS: usize = 40;
pub(crate) const LEVEL_ORIGIN: usize = 8;
pub(crate) const MIN_LEVEL_SCORE: f32 = 0.80;
pub(crate) const MIN_LEVEL_MARGIN: f32 = 0.10;
const LEVEL_MAX_GLYPHS: usize = 2;

/// One rendered digit: coverage 0..=1 on a `side` x `side` canvas, row-major.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GlyphImage {
    pub(crate) side: usize,
    pub(crate) coverage: Vec<f32>,
}

impl GlyphImage {
    fn valid(&self) -> bool {
        self.side > 0 && self.coverage.len() == self.side * self.side
    }

    fn peak(&self) -> f32 {
        self.coverage.iter().copied().fold(0.0_f32, f32::max)
    }

    /// First row and the middle of the ink columns (coverage >= half the peak).
    fn ink_top_and_centre(&self) -> Option<(usize, usize)> {
        let threshold = self.peak() * GLYPH_RELATIVE;
        if threshold <= 0.0 {
            return None;
        }
        let ink = |x: usize, y: usize| self.coverage[y * self.side + x] >= threshold;
        let top = (0..self.side).find(|y| (0..self.side).any(|x| ink(x, *y)))?;
        let columns: Vec<usize> = (0..self.side)
            .filter(|x| (0..self.side).any(|y| ink(*x, y)))
            .collect();
        Some((top, (columns.first()? + columns.last()?) / 2))
    }
}

/// Level digit templates: 10 x 13 cells (the `segment_field` cell), several per digit.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LevelTemplates {
    cells: Vec<(u8, Vec<f32>)>,
}

impl LevelTemplates {
    /// Add one render variant: the ten digits drawn at the same origin. The cell top is the
    /// topmost ink row of the ten digits; each cell is centred on its digit's ink columns.
    pub(crate) fn add_variant(&mut self, digits: &[GlyphImage; 10]) -> Result<(), &'static str> {
        let mut inks = Vec::with_capacity(10);
        for image in digits {
            if !image.valid() {
                return Err("bad_render");
            }
            inks.push(image.ink_top_and_centre().ok_or("blank_glyph")?);
        }
        let top = inks.iter().map(|(top, _)| *top).min().unwrap_or(0);
        let half = (CELL_WIDTH / 2) as i64;
        for (digit, (image, (_, centre))) in digits.iter().zip(&inks).enumerate() {
            let mut cell = Vec::with_capacity(CELL_WIDTH * DIGIT_HEIGHT);
            for row in 0..DIGIT_HEIGHT {
                for col in 0..CELL_WIDTH as i64 {
                    let (x, y) = (*centre as i64 - half + col, top + row);
                    cell.push(if x < 0 || x as usize >= image.side || y >= image.side {
                        0.0
                    } else {
                        image.coverage[y * image.side + x as usize]
                    });
                }
            }
            self.cells.push((digit as u8, cell));
        }
        Ok(())
    }

    pub(crate) fn len(&self) -> usize {
        self.cells.len()
    }

    /// Every digit 0..=9 has at least one template.
    pub(crate) fn complete(&self) -> bool {
        (0..10_u8).all(|digit| self.cells.iter().any(|(d, _)| *d == digit))
    }

    /// Render the templates from the installed game at `game` (the `locate_game` directory).
    /// Fails with a code (never a path) when a font is missing or the render is unusable.
    #[cfg(windows)]
    pub(crate) fn from_game(game: &std::path::Path) -> Result<Self, &'static str> {
        let fonts = game.join("game/dota/panorama/fonts");
        let mut templates = Self::default();
        for (file, face) in LEVEL_FONTS {
            let path = fonts.join(file);
            if !path.is_file() {
                return Err("font_missing");
            }
            for (scale, phase_x, phase_y) in LEVEL_RENDER_VARIANTS {
                let digits = level_font::render_digits(&path, face, scale, phase_x, phase_y)?;
                templates.add_variant(&digits)?;
            }
        }
        if !templates.complete() {
            return Err("templates_incomplete");
        }
        Ok(templates)
    }

    #[cfg(not(windows))]
    pub(crate) fn from_game(_game: &std::path::Path) -> Result<Self, &'static str> {
        Err("unsupported_platform")
    }
}

/// GDI renderer for the level templates: the font file is added privately to this process for
/// the render and removed afterwards; the face actually selected must be the requested one (GDI
/// would otherwise substitute another font silently).
#[cfg(windows)]
mod level_font {
    use super::{GlyphImage, LEVEL_CANVAS, LEVEL_EM_PX, LEVEL_ORIGIN};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{
        AddFontResourceExW, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC,
        DeleteObject, GdiFlush, GetTextFaceW, RemoveFontResourceExW, SelectObject, SetBkColor,
        SetBkMode, SetTextColor, TextOutW, ANSI_CHARSET, ANTIALIASED_QUALITY, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DIB_RGB_COLORS, FR_PRIVATE, FW_NORMAL,
        HBITMAP, HDC, HFONT, OPAQUE, OUT_DEFAULT_PRECIS,
    };

    struct FontResource(Vec<u16>);

    impl Drop for FontResource {
        fn drop(&mut self) {
            // SAFETY: the path buffer is NUL-terminated and outlives the call.
            unsafe {
                let _ = RemoveFontResourceExW(PCWSTR(self.0.as_ptr()), FR_PRIVATE.0, None);
            }
        }
    }

    struct Canvas {
        dc: HDC,
        bitmap: Option<HBITMAP>,
        font: Option<HFONT>,
    }

    impl Drop for Canvas {
        fn drop(&mut self) {
            // SAFETY: handles were created by this canvas; the DC goes first so that the
            // selected bitmap and font are no longer in use when they are deleted.
            unsafe {
                let _ = DeleteDC(self.dc);
                if let Some(bitmap) = self.bitmap {
                    let _ = DeleteObject(bitmap.into());
                }
                if let Some(font) = self.font {
                    let _ = DeleteObject(font.into());
                }
            }
        }
    }

    /// The ten digits of `face` from the font file at `path`, white on black, grayscale
    /// anti-aliased, `LEVEL_EM_PX` x `scale` em at origin `LEVEL_ORIGIN` x `scale` + phase, then
    /// box-downsampled by `scale` to a `LEVEL_CANVAS` canvas.
    pub(super) fn render_digits(
        path: &Path,
        face: &str,
        scale: usize,
        phase_x: usize,
        phase_y: usize,
    ) -> Result<[GlyphImage; 10], &'static str> {
        let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: NUL-terminated path; private to this process, removed by `FontResource`.
        if unsafe { AddFontResourceExW(PCWSTR(wide_path.as_ptr()), FR_PRIVATE, None) } <= 0 {
            return Err("font_unloadable");
        }
        let _resource = FontResource(wide_path);
        let side = LEVEL_CANVAS * scale;
        let face_wide: Vec<u16> = face.encode_utf16().chain(Some(0)).collect();
        // SAFETY: plain GDI calls on handles owned by `canvas`; `bits` points to the DIB's
        // `side * side * 4` bytes, valid while the bitmap lives, read after `GdiFlush`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err("gdi_failed");
            }
            let mut canvas = Canvas {
                dc,
                bitmap: None,
                font: None,
            };
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: side as i32,
                    biHeight: -(side as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|_| "gdi_failed")?;
            canvas.bitmap = Some(bitmap);
            if bits.is_null() {
                return Err("gdi_failed");
            }
            SelectObject(dc, bitmap.into());
            let font = CreateFontW(
                -((LEVEL_EM_PX * scale) as i32),
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                ANSI_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                PCWSTR(face_wide.as_ptr()),
            );
            if font.is_invalid() {
                return Err("gdi_failed");
            }
            canvas.font = Some(font);
            SelectObject(dc, font.into());
            let mut selected = [0_u16; 64];
            let length = GetTextFaceW(dc, Some(&mut selected));
            let selected_face = String::from_utf16_lossy(
                &selected[..usize::try_from(length).unwrap_or(0).saturating_sub(1)],
            );
            if selected_face != face {
                return Err("font_substituted");
            }
            SetBkMode(dc, OPAQUE);
            SetBkColor(dc, COLORREF(0));
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), side * side * 4);
            let mut digits = Vec::with_capacity(10);
            for digit in 0..10_u16 {
                pixels.fill(0);
                let drawn = TextOutW(
                    dc,
                    (LEVEL_ORIGIN * scale + phase_x) as i32,
                    (LEVEL_ORIGIN * scale + phase_y) as i32,
                    &[u16::from(b'0') + digit],
                );
                let _ = GdiFlush();
                if !drawn.as_bool() {
                    return Err("gdi_failed");
                }
                let mut coverage = vec![0.0_f32; LEVEL_CANVAS * LEVEL_CANVAS];
                for (index, value) in coverage.iter_mut().enumerate() {
                    let (x, y) = (index % LEVEL_CANVAS, index / LEVEL_CANVAS);
                    let mut sum = 0_u32;
                    for sy in y * scale..(y + 1) * scale {
                        for sx in x * scale..(x + 1) * scale {
                            sum += u32::from(pixels[(sy * side + sx) * 4 + 1]);
                        }
                    }
                    *value = sum as f32 / (255.0 * (scale * scale) as f32);
                }
                digits.push(GlyphImage {
                    side: LEVEL_CANVAS,
                    coverage,
                });
            }
            pixels.fill(0);
            digits.try_into().map_err(|_| "gdi_failed")
        }
    }
}

/// Luminance cell (0..=1) of the level field centred at output `centre_x`, rows from `top`.
fn level_cell(frame: &ScoreboardFrame<'_>, centre_x: i32, top: i32) -> Option<Vec<f32>> {
    let half = (CELL_WIDTH / 2) as i32;
    let mut cell = Vec::with_capacity(CELL_WIDTH * DIGIT_HEIGHT);
    for row in 0..DIGIT_HEIGHT as i32 {
        for col in 0..CELL_WIDTH as i32 {
            let [r, g, b] = frame.rgb(centre_x - half + col, top + row)?;
            cell.push(
                ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as f32 / 255.0,
            );
        }
    }
    Some(cell)
}

/// Read one row's level with the font templates (one read), or the reason it abstains.
pub(crate) fn read_level(
    frame: &ScoreboardFrame<'_>,
    slot: usize,
    templates: &LevelTemplates,
) -> Result<u8, &'static str> {
    if !templates.complete() {
        return Err("templates_incomplete");
    }
    let glyphs = segment_field(frame, slot, DigitField::Level)?;
    if glyphs.centres.len() > LEVEL_MAX_GLYPHS {
        return Err("digit_count");
    }
    let (x0, _) = DigitField::Level.columns();
    let top = row_top(slot) + DIGIT_DY;
    let mut value = 0_u32;
    for (index, centre) in glyphs.centres.iter().enumerate() {
        let mut scores = [f32::MIN; 10];
        for dy in -1..=1 {
            for dx in -1..=1 {
                let sample =
                    level_cell(frame, x0 + *centre as i32 + dx, top + dy).ok_or("outside_grab")?;
                for (digit, cell) in &templates.cells {
                    let score = &mut scores[usize::from(*digit)];
                    *score = score.max(correlation(&sample, cell));
                }
            }
        }
        let mut ranked: Vec<(f32, u32)> = scores.iter().copied().zip(0..10).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        if ranked[0].0 < MIN_LEVEL_SCORE || ranked[0].0 - ranked[1].0 < MIN_LEVEL_MARGIN {
            return Err("low_confidence");
        }
        if index == 0 && ranked[0].1 == 0 && glyphs.centres.len() > 1 {
            return Err("leading_zero");
        }
        value = value * 10 + ranked[0].1;
    }
    if !DigitField::Level.plausible(value) {
        return Err("out_of_range");
    }
    u8::try_from(value).map_err(|_| "out_of_range")
}

// ---------------------------------------------------------------------------------------------
// Slice 2: opening edge and held snapshot
// ---------------------------------------------------------------------------------------------

/// Change of the debounced panel state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgeEvent {
    None,
    Opened,
    Closed,
}

/// Debounced open/closed state of the panel and the read schedule of the current opening.
#[derive(Clone, Debug, Default)]
pub(crate) struct PanelEdge {
    open: bool,
    streak: u8,
    opened_at: Option<Instant>,
    last_read_at: Option<Instant>,
    refreshed: bool,
}

impl PanelEdge {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Feed one panel-check sample; the state changes after `EDGE_SAMPLES` agreeing samples.
    pub(crate) fn sample(&mut self, open: bool, now: Instant) -> EdgeEvent {
        if open == self.open {
            self.streak = 0;
            return EdgeEvent::None;
        }
        self.streak += 1;
        if self.streak < EDGE_SAMPLES {
            return EdgeEvent::None;
        }
        self.streak = 0;
        self.open = open;
        self.last_read_at = None;
        self.refreshed = false;
        if open {
            self.opened_at = Some(now);
            EdgeEvent::Opened
        } else {
            self.opened_at = None;
            EdgeEvent::Closed
        }
    }

    /// A read is due: at the opening edge, once more `REFRESH_AFTER_OPEN` after it, and then at
    /// most every `MIN_REREAD_INTERVAL` while the panel stays open.
    pub(crate) fn read_due(&self, now: Instant) -> bool {
        if !self.open {
            return false;
        }
        let Some(last) = self.last_read_at else {
            return true;
        };
        let refresh_due = !self.refreshed
            && self
                .opened_at
                .is_some_and(|opened| now >= opened + REFRESH_AFTER_OPEN);
        refresh_due || now.saturating_duration_since(last) >= MIN_REREAD_INTERVAL
    }

    pub(crate) fn mark_read(&mut self, now: Instant) {
        if self
            .opened_at
            .is_some_and(|opened| now >= opened + REFRESH_AFTER_OPEN)
        {
            self.refreshed = true;
        }
        self.last_read_at = Some(now);
    }

    /// Forget the state (gate closed, unsupported output, new session).
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}

/// A value and when it was observed: monotonic time plus the GSI game clock when known.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Observed<T> {
    pub(crate) value: T,
    pub(crate) observed_at: Instant,
    pub(crate) game_clock_s: Option<i64>,
}

#[allow(dead_code)] // Consumer API (no consumer wired yet).
impl<T> Observed<T> {
    /// How old the observation is; a held value is never current by itself.
    pub(crate) fn age(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.observed_at)
    }
}

/// One row of the held snapshot. Unknown (`None`) is the default and stays unknown until a read
/// produces the field; a read that cannot produce it keeps the older observation with its age.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SlotSnapshot {
    /// Hero confirmed by this reader's portrait match under the roster hold rule.
    pub(crate) hero: Option<Observed<String>>,
    /// Hero level 1..=30 from the game-font templates, taken when two consecutive reads agree.
    pub(crate) level: Option<Observed<u8>>,
    pub(crate) kills: Option<Observed<u16>>,
    pub(crate) deaths: Option<Observed<u16>>,
    pub(crate) assists: Option<Observed<u16>>,
    pub(crate) gold: Option<Observed<u32>>,
    /// Only ever `true` (green diamond); not ready and not shown are both unknown.
    pub(crate) ult_ready: Option<Observed<bool>>,
    pub(crate) aghs_scepter: Option<Observed<bool>>,
    pub(crate) aghs_shard: Option<Observed<bool>>,
    pub(crate) talents_learned: Option<Observed<Talents>>,
}

/// Held scoreboard state of one session epoch (rows Radiant 0-4, Dire 5-9).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScoreboardSnapshot {
    pub(crate) epoch: u64,
    pub(crate) slots: Vec<SlotSnapshot>,
    pub(crate) panel_open: bool,
    pub(crate) last_read_at: Option<Instant>,
    pub(crate) reads_total: u64,
    pub(crate) openings_total: u64,
    /// Opening edge of the current opening (`None` while closed or unknown).
    pub(crate) opened_at: Option<Instant>,
    /// Identity reads (portrait matcher present) done in the current opening.
    pub(crate) opening_reads: u32,
    /// Accepted portraits of the latest identity read in the current opening.
    pub(crate) opening_hero_rows: Option<usize>,
}

impl ScoreboardSnapshot {
    fn new(epoch: u64) -> Self {
        Self {
            epoch,
            slots: vec![SlotSnapshot::default(); SLOT_COUNT],
            panel_open: false,
            last_read_at: None,
            reads_total: 0,
            openings_total: 0,
            opened_at: None,
            opening_reads: 0,
            opening_hero_rows: None,
        }
    }

    fn clear_opening(&mut self) {
        self.opened_at = None;
        self.opening_reads = 0;
        self.opening_hero_rows = None;
    }

    /// The scoreboard is CONFIRMED open: the panel check holds AND the latest identity read of
    /// this opening accepted at least `CONFIRM_MIN_HERO_ROWS` portraits, or no identity read has
    /// happened yet and the opening is younger than `CONFIRM_PENDING_GRACE`.
    pub(crate) fn panel_confirmed(&self, now: Instant) -> bool {
        if !self.panel_open {
            return false;
        }
        match self.opening_hero_rows {
            Some(rows) => rows >= CONFIRM_MIN_HERO_ROWS,
            None => self
                .opened_at
                .is_some_and(|at| now.saturating_duration_since(at) < CONFIRM_PENDING_GRACE),
        }
    }

    #[allow(dead_code)] // Consumer API (no consumer wired yet).
    pub(crate) fn last_read_age(&self, now: Instant) -> Option<Duration> {
        self.last_read_at
            .map(|at| now.saturating_duration_since(at))
    }
}

/// Log-safe counts of one read (no ids, names or values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReadCounts {
    pub(crate) heroes: usize,
    pub(crate) scepter: usize,
    pub(crate) shard: usize,
    pub(crate) talents: usize,
    pub(crate) ult: usize,
    pub(crate) level: usize,
}

/// Read decision of one panel sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SampleRead {
    /// No read is due on this sample (closed, or the schedule says not yet).
    NotDue,
    /// A read is due and this frame passed the panel check: read it.
    Read,
    /// A read is due but this frame failed the panel check: not read, still due.
    SkippedFrameClosed,
}

/// A read is CONFIRMED when the portrait matcher accepted at least `CONFIRM_MIN_HERO_ROWS` rows
/// of it: the same count that confirms the opening ([`ScoreboardSnapshot::panel_confirmed`]).
/// `None` (no matcher yet, so no identity evidence) is not confirmed.
pub(crate) fn read_confirmed(accepted_rows: Option<usize>) -> bool {
    accepted_rows.is_some_and(|rows| rows >= CONFIRM_MIN_HERO_ROWS)
}

/// Opening edge, read schedule and held snapshot, bound to one session epoch.
#[derive(Clone, Debug)]
pub(crate) struct ScoreboardTracker {
    edge: PanelEdge,
    snapshot: Option<ScoreboardSnapshot>,
    next_sample_at: Option<Instant>,
    /// When the last panel sample was fed (an open state without samples goes stale).
    last_sample_at: Option<Instant>,
    /// Level of each slot from the previous read (the consistency rule needs two in a row).
    level_candidates: [Option<u8>; SLOT_COUNT],
}

impl Default for ScoreboardTracker {
    fn default() -> Self {
        Self {
            edge: PanelEdge::default(),
            snapshot: None,
            next_sample_at: None,
            last_sample_at: None,
            level_candidates: [None; SLOT_COUNT],
        }
    }
}

impl ScoreboardTracker {
    /// Bind to `epoch`; a different epoch clears everything. Returns whether it changed.
    pub(crate) fn bind(&mut self, epoch: u64) -> bool {
        if self.snapshot.as_ref().map(|s| s.epoch) == Some(epoch) {
            return false;
        }
        *self = Self {
            snapshot: Some(ScoreboardSnapshot::new(epoch)),
            ..Self::default()
        };
        true
    }

    pub(crate) fn snapshot(&self) -> Option<&ScoreboardSnapshot> {
        self.snapshot.as_ref()
    }

    /// A panel sample is due (about 3 Hz); advances the schedule when it is.
    pub(crate) fn take_sample_slot(&mut self, now: Instant) -> bool {
        if self.next_sample_at.is_some_and(|next| now < next) {
            return false;
        }
        self.next_sample_at = Some(now + SAMPLE_INTERVAL);
        true
    }

    /// The gate does not hold: the panel state is unknown again (the snapshot is kept).
    pub(crate) fn suspend(&mut self) -> bool {
        let was_open = self.edge.is_open();
        self.edge.reset();
        self.last_sample_at = None;
        if let Some(snapshot) = self.snapshot.as_mut() {
            snapshot.panel_open = false;
            snapshot.clear_opening();
        }
        was_open
    }

    /// The panel is held open but no sample arrived for `STALE_SAMPLE_AFTER`.
    pub(crate) fn open_but_stale(&self, now: Instant) -> bool {
        self.edge.is_open()
            && self
                .last_sample_at
                .is_none_or(|at| now.saturating_duration_since(at) > STALE_SAMPLE_AFTER)
    }

    /// Feed one panel sample of the bound epoch; returns the edge and whether a read is to be
    /// taken on this frame (see [`Self::sample_read`]).
    pub(crate) fn sample(&mut self, open: bool, now: Instant) -> (EdgeEvent, bool) {
        let (event, read) = self.sample_read(open, now);
        (event, read == SampleRead::Read)
    }

    /// Feed one panel sample of the bound epoch; returns the edge and the read decision for this
    /// frame. A read is taken only on a frame whose own panel check passed (`open`): while the
    /// debounced state is still open, a due read on a failing frame (the panel closing, one
    /// flicker) is skipped and stays due, so it is taken on the next passing sample. Nothing is
    /// marked read for a skipped frame, so the refresh and re-read schedule is unchanged.
    pub(crate) fn sample_read(&mut self, open: bool, now: Instant) -> (EdgeEvent, SampleRead) {
        self.last_sample_at = Some(now);
        let event = self.edge.sample(open, now);
        if let Some(snapshot) = self.snapshot.as_mut() {
            snapshot.panel_open = self.edge.is_open();
            match event {
                EdgeEvent::Opened => {
                    snapshot.openings_total += 1;
                    snapshot.clear_opening();
                    snapshot.opened_at = Some(now);
                }
                EdgeEvent::Closed => snapshot.clear_opening(),
                EdgeEvent::None => {}
            }
        }
        let read = match (self.edge.read_due(now), open) {
            (false, _) => SampleRead::NotDue,
            (true, true) => SampleRead::Read,
            (true, false) => SampleRead::SkippedFrameClosed,
        };
        (event, read)
    }

    /// Record the identity result of a read in the current opening: how many portraits the
    /// matcher accepted. Only reads that had a matcher count (no matcher = no identity evidence).
    pub(crate) fn note_identity_read(&mut self, accepted_rows: usize) {
        if let Some(snapshot) = self.snapshot.as_mut().filter(|s| s.panel_open) {
            snapshot.opening_reads = snapshot.opening_reads.saturating_add(1);
            snapshot.opening_hero_rows = Some(accepted_rows);
        }
    }

    /// Apply one read: `heroes[slot]` is the hero the read confirmed (accepted or agreed under
    /// the roster hold rule), `rows` the indicator fields. Fields a read cannot produce keep
    /// their older observation and age. A level is taken only when this read and the previous
    /// read of the session gave the same value; an unread level breaks the pair. Applies as a
    /// confirmed read; the capture worker uses [`Self::apply_read`] with the read's confirmation.
    #[cfg(test)]
    pub(crate) fn apply(
        &mut self,
        now: Instant,
        game_clock_s: Option<i64>,
        heroes: &[Option<String>],
        rows: &[RowRead],
    ) -> ReadCounts {
        self.apply_read(now, game_clock_s, heroes, rows, true)
    }

    /// [`Self::apply`] with the read's confirmation ([`read_confirmed`]). An unconfirmed read
    /// (a false opening, a panel animating out) changes no indicator field and no level: held
    /// scepter, shard, talents, ULT and level keep their older observation and age, and the
    /// level pair candidates are untouched, so a level still needs two agreeing confirmed reads.
    /// Heroes are applied as before (they are already gated by the roster hold rule). The
    /// indicator counts describe what the read produced, applied or not; `level` counts levels
    /// taken, so it is 0 for an unconfirmed read.
    pub(crate) fn apply_read(
        &mut self,
        now: Instant,
        game_clock_s: Option<i64>,
        heroes: &[Option<String>],
        rows: &[RowRead],
        confirmed: bool,
    ) -> ReadCounts {
        self.edge.mark_read(now);
        let mut counts = ReadCounts::default();
        let Some(snapshot) = self.snapshot.as_mut() else {
            return counts;
        };
        fn observed<T>(value: T, now: Instant, game_clock_s: Option<i64>) -> Observed<T> {
            Observed {
                value,
                observed_at: now,
                game_clock_s,
            }
        }
        for (slot, held) in snapshot.slots.iter_mut().enumerate() {
            if confirmed {
                let level = rows.get(slot).and_then(|row| row.level);
                let previous = std::mem::replace(&mut self.level_candidates[slot], level);
                if let Some(level) = level.filter(|level| previous == Some(*level)) {
                    held.level = Some(observed(level, now, game_clock_s));
                    counts.level += 1;
                }
            }
            if let Some(Some(hero)) = heroes.get(slot) {
                held.hero = Some(observed(hero.clone(), now, game_clock_s));
                counts.heroes += 1;
            }
            let Some(row) = rows.get(slot) else {
                continue;
            };
            if let Some(lit) = row.aghs_scepter {
                if confirmed {
                    held.aghs_scepter = Some(observed(lit, now, game_clock_s));
                }
                counts.scepter += 1;
            }
            if let Some(lit) = row.aghs_shard {
                if confirmed {
                    held.aghs_shard = Some(observed(lit, now, game_clock_s));
                }
                counts.shard += 1;
            }
            if let Some(talents) = row.talents {
                if confirmed {
                    held.talents_learned = Some(observed(talents, now, game_clock_s));
                }
                counts.talents += 1;
            }
            if let Some(ready) = row.ult_ready {
                if confirmed {
                    held.ult_ready = Some(observed(ready, now, game_clock_s));
                }
                counts.ult += 1;
            }
        }
        snapshot.last_read_at = Some(now);
        snapshot.reads_total += 1;
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft_bar::tests::{paint_reference_art, synthetic_matcher};

    const STRIDE: usize = GRAB_RECT.width as usize * 4;

    fn panel(color: u8) -> Vec<u8> {
        vec![color; STRIDE * GRAB_RECT.height as usize]
    }

    fn local(slot: usize) -> Rect {
        let rect = portrait_rect(slot);
        Rect {
            x: rect.x - GRAB_RECT.x,
            y: rect.y - GRAB_RECT.y,
            ..rect
        }
    }

    fn frame(pixels: &[u8]) -> ScoreboardFrame<'_> {
        ScoreboardFrame {
            pixels,
            width: GRAB_RECT.width,
            height: GRAB_RECT.height,
            stride: GRAB_RECT.width * 4,
            occluded_rows: [false; SLOT_COUNT],
        }
    }

    /// Deterministic textured "terrain" without the flat panel structure.
    fn terrain() -> Vec<u8> {
        let mut state = 0x1234_5678_u32;
        panel(0)
            .chunks_exact(4)
            .flat_map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let value = 40 + (state >> 25) as u8;
                [value, value, value, 255]
            })
            .collect()
    }

    #[test]
    fn boxes_are_the_pre_registered_ones_and_fit_the_grab_with_the_shift_margin() {
        assert_eq!(
            portrait_rect(0),
            Rect {
                x: 85,
                y: 95,
                width: 86,
                height: 52
            }
        );
        assert_eq!(portrait_rect(4).y, 375);
        assert_eq!(portrait_rect(5).y, 477);
        assert_eq!(portrait_rect(9).y, 757);
        for slot in 0..SLOT_COUNT {
            let rect = portrait_rect(slot);
            assert!(rect.x - 2 >= GRAB_RECT.x && rect.y - 2 >= GRAB_RECT.y);
            assert!(rect.x + rect.width as i32 + 2 <= GRAB_RECT.x + GRAB_RECT.width as i32);
            assert!(rect.y + rect.height as i32 + 2 <= GRAB_RECT.y + GRAB_RECT.height as i32);
        }
        // The grab stays left of the scoreboard edge. (The Dire player's timers strip at
        // x 545..855, y 76..135 does overlap it; see `occluded_rows_abstain_...`.)
        assert!(GRAB_RECT.x + GRAB_RECT.width as i32 <= 920);
        // Row read bands lie inside the grab and never overlap each other.
        for slot in 0..SLOT_COUNT {
            let band = row_read_rect(slot);
            assert!(band.y >= GRAB_RECT.y);
            assert!(band.y + band.height as i32 <= GRAB_RECT.y + GRAB_RECT.height as i32);
            if slot + 1 < SLOT_COUNT {
                assert!(band.y + band.height as i32 <= row_read_rect(slot + 1).y);
            }
        }
        assert!(output_supported(1920, 1080, 96));
        assert!(!output_supported(1920, 1080, 120));
        assert!(!output_supported(2560, 1440, 96));
    }

    #[test]
    fn synthetic_scoreboard_identifies_known_art_and_abstains_on_the_rest() {
        let matcher = synthetic_matcher();
        let mut pixels = panel(24);
        paint_reference_art(&mut pixels, STRIDE, local(5), 1);
        paint_reference_art(&mut pixels, STRIDE, local(7), 2);
        // Unknown art: no reference clears the thresholds.
        paint_reference_art(&mut pixels, STRIDE, local(2), 99);
        let heroes = read_heroes(&matcher, &frame(&pixels)).expect("panel is open");
        assert_eq!(heroes.len(), SLOT_COUNT);
        assert_eq!(
            heroes[5].as_ref().map(|h| h.hero_id.as_str()),
            Some("npc_dota_hero_synthetic_one")
        );
        assert_eq!(
            heroes[7].as_ref().map(|h| h.hero_id.as_str()),
            Some("npc_dota_hero_synthetic_two")
        );
        for slot in [0, 1, 2, 3, 4, 6, 8, 9] {
            assert!(heroes[slot].is_none(), "slot {slot} must abstain");
        }
    }

    fn hero(id: &str) -> Option<ScoreboardHero> {
        Some(ScoreboardHero {
            hero_id: format!("npc_dota_hero_{id}"),
            confidence: 0.9,
        })
    }

    fn reads(entries: &[(usize, &str)]) -> Vec<Option<ScoreboardHero>> {
        let mut readings = vec![None; SLOT_COUNT];
        for (slot, id) in entries {
            readings[*slot] = hero(id);
        }
        readings
    }

    fn held(memory: &crate::draft_bar::DraftBarMemory, slot: usize) -> Option<&str> {
        memory.roster().slots[slot].hero.value.as_deref()
    }

    fn fill_rect(pixels: &mut [u8], rect: Rect, bgr: [u8; 3]) {
        for y in rect.y..rect.y + rect.height as i32 {
            for x in rect.x..rect.x + rect.width as i32 {
                let at = y as usize * STRIDE + x as usize * 4;
                pixels[at..at + 3].copy_from_slice(&bgr);
            }
        }
    }

    /// Evidence class: synthetic. Mean/SD of the panel-check luminance over a rect; rects that
    /// leave the grab or a malformed grab give `None`.
    #[test]
    fn rect_luma_stats_mean_sd_and_bounds() {
        let mut pixels = panel(100);
        // A 2x2 box of grey 50 and 150 (luma of grey v is v): mean 100, sd 50.
        for (dx, value) in [(0, 50u8), (1, 150)] {
            for dy in 0..2 {
                let at = (dy as usize + 10) * STRIDE + (dx + 10) * 4;
                pixels[at..at + 3].copy_from_slice(&[value; 3]);
            }
        }
        let output = |x: i32, y: i32, width: u32, height: u32| Rect {
            x: GRAB_RECT.x + x,
            y: GRAB_RECT.y + y,
            width,
            height,
        };
        let (mean, sd) = rect_luma_stats(&frame(&pixels), output(10, 10, 2, 2)).unwrap();
        assert!((mean - 100.0).abs() < 0.01 && (sd - 50.0).abs() < 0.01);
        let (mean, sd) = rect_luma_stats(&frame(&pixels), output(0, 0, 5, 5)).unwrap();
        assert!((mean - 100.0).abs() < 0.01 && sd.abs() < 0.01);
        // Outside the grab, empty, or a malformed grab: no numbers.
        assert!(rect_luma_stats(&frame(&pixels), output(-1, 0, 5, 5)).is_none());
        assert!(rect_luma_stats(&frame(&pixels), output(615, 0, 6, 5)).is_none());
        assert!(rect_luma_stats(&frame(&pixels), output(0, 0, 0, 5)).is_none());
        let short = &pixels[..pixels.len() - 4];
        assert!(rect_luma_stats(&frame(short), output(0, 0, 5, 5)).is_none());
        // Colour weights are the panel check's: pure red 255 -> (255*77)>>8 = 76.
        fill_rect(
            &mut pixels,
            Rect {
                x: 20,
                y: 20,
                width: 3,
                height: 3,
            },
            [0, 0, 255],
        );
        let (mean, _) = rect_luma_stats(&frame(&pixels), output(20, 20, 3, 3)).unwrap();
        assert!((mean - 76.0).abs() < 0.01);
    }

    /// Evidence class: synthetic. Per-row portrait means in row order, row 0 halves split at the
    /// box middle (26 + 26 rows of 52), occluded rows and a malformed grab give -1.
    #[test]
    fn portrait_luma_rows_halves_and_occlusion() {
        let mut pixels = panel(10);
        let to_local = |rect: Rect| Rect {
            x: rect.x - GRAB_RECT.x,
            y: rect.y - GRAB_RECT.y,
            ..rect
        };
        for slot in 0..SLOT_COUNT {
            fill_rect(&mut pixels, local(slot), [20 * slot as u8 + 30; 3]);
        }
        // Row 0: a flat dark "tooltip" over the top half, a two-tone bottom half.
        let (top, bottom) = row0_halves();
        assert_eq!(
            (top.y, top.height, bottom.y, bottom.height),
            (95, 26, 121, 26)
        );
        fill_rect(&mut pixels, to_local(top), [12; 3]);
        fill_rect(&mut pixels, to_local(bottom), [200; 3]);
        fill_rect(
            &mut pixels,
            Rect {
                width: 43,
                ..to_local(bottom)
            },
            [100; 3],
        );
        let mut board = frame(&pixels);
        let luma = portrait_luma(&board);
        // Row 0: (26 rows of 12 + 26 rows averaging 150) / 52 = 81.
        assert_eq!(luma.rows, "81,50,70,90,110,130,150,170,190,210");
        assert_eq!(
            (luma.row0_top, luma.row0_bottom, luma.row0_top_sd),
            (12, 150, 0)
        );
        board.occluded_rows[0] = true;
        board.occluded_rows[7] = true;
        let luma = portrait_luma(&board);
        assert_eq!(luma.rows, "-1,50,70,90,110,130,150,-1,190,210");
        assert_eq!(
            (luma.row0_top, luma.row0_bottom, luma.row0_top_sd),
            (-1, -1, -1)
        );
        let short = &pixels[..pixels.len() - 4];
        let luma = portrait_luma(&frame(short));
        assert_eq!(luma.rows, ["-1"; SLOT_COUNT].join(","));
        assert_eq!(luma.row0_top, -1);
    }

    /// Evidence class: synthetic. Matcher readings map to the coded reasons with the matcher's
    /// own thresholds; the encoder writes ten integers per field and a ten-digit reason string.
    #[test]
    fn slot_score_reasons_and_encoder() {
        use crate::draft_bar::{BoxReading, MatchReason};
        let reading = |hero: Option<&str>, confidence: f32, margin: f32, reason| BoxReading {
            hero_id: hero.map(str::to_owned),
            confidence,
            margin,
            reason,
        };
        let ok = SlotScore::from_reading(&reading(Some("h"), 0.91, 0.12, MatchReason::Identified));
        assert_eq!(ok.reason, SlotScoreReason::ReadOk);
        let low = SlotScore::from_reading(&reading(None, 0.78, 0.20, MatchReason::LowConfidence));
        assert_eq!(low.reason, SlotScoreReason::BelowThreshold);
        let close = SlotScore::from_reading(&reading(None, 0.86, 0.03, MatchReason::LowConfidence));
        assert_eq!(close.reason, SlotScoreReason::MarginTooSmall);
        let flat = SlotScore::from_reading(&reading(None, 0.0, 0.0, MatchReason::LowContrast));
        assert_eq!(
            (flat.reason, flat.flat, flat.best),
            (SlotScoreReason::Other, true, None)
        );
        let occluded = SlotScore::unread(SlotScoreReason::OccludedOrInvalid);

        let mut rows = vec![ok; SLOT_COUNT];
        rows[3] = low;
        rows[6] = close;
        rows[8] = flat;
        rows[9] = occluded;
        let line = encode_slot_scores(&rows);
        assert_eq!(line.best_x100, "91,91,91,78,91,91,86,91,-1,-1");
        assert_eq!(line.second_x100, "79,79,79,58,79,79,83,79,-1,-1");
        assert_eq!(line.margin_x100, "12,12,12,20,12,12,3,12,-1,-1");
        assert_eq!(line.reasons, "0001002054");
        assert_eq!(line.flat_mask, 1 << 8);
        assert_eq!(SlotScoreReason::RosterRejected as u8, 3);
    }

    /// Evidence class: synthetic. The scored read accepts exactly what `read_portraits` accepts
    /// and codes occluded rows 4.
    #[test]
    fn scored_read_matches_plain_read_and_codes_occluded_rows() {
        let matcher = synthetic_matcher();
        let mut pixels = panel(24);
        paint_reference_art(&mut pixels, STRIDE, local(0), 1);
        paint_reference_art(&mut pixels, STRIDE, local(2), 99);
        let board = ScoreboardFrame {
            occluded_rows: std::array::from_fn(|slot| slot == 4),
            ..frame(&pixels)
        };
        let scored = read_portraits_scored(&matcher, &board);
        let plain = read_portraits(&matcher, &board);
        assert_eq!(
            scored
                .iter()
                .map(|(hero, _)| hero.clone())
                .collect::<Vec<_>>(),
            plain
        );
        assert!(plain[0].is_some() && plain[2].is_none());
        assert_eq!(scored[0].1.reason, SlotScoreReason::ReadOk);
        assert!(matches!(
            scored[2].1.reason,
            SlotScoreReason::BelowThreshold | SlotScoreReason::MarginTooSmall
        ));
        assert!(scored[2].1.best.is_some());
        assert_eq!(scored[4].1.reason, SlotScoreReason::OccludedOrInvalid);
        // The flat panel rows have no texture: no score, coded other and flagged flat.
        assert_eq!(scored[1].1.reason, SlotScoreReason::Other);
        assert!(scored[1].1.flat);
    }

    #[test]
    fn scoreboard_merge_fills_unknown_slots_and_holds_them_for_the_session() {
        let mut memory = crate::draft_bar::DraftBarMemory::default();
        memory.observe(Some(7), false, false);
        let merge = memory
            .observe_scoreboard(7, &reads(&[(5, "luna"), (7, "ogre_magi")]))
            .unwrap();
        assert_eq!((merge.accepted, merge.abstained), (2, 8));
        assert_eq!(held(&memory, 5), Some("npc_dota_hero_luna"));
        assert_eq!(memory.roster().slots[5].hero.source, "scoreboard");
        assert_eq!(held(&memory, 0), None, "abstained rows stay unknown");

        // A later read that abstains keeps the held hero; a matching read agrees.
        let merge = memory
            .observe_scoreboard(7, &reads(&[(7, "ogre_magi")]))
            .unwrap();
        assert_eq!((merge.accepted, merge.agreed, merge.conflicts), (0, 1, 0));
        assert_eq!(held(&memory, 5), Some("npc_dota_hero_luna"));

        // A different reading for a held slot is a conflict: counted, never applied.
        let merge = memory
            .observe_scoreboard(7, &reads(&[(5, "lina")]))
            .unwrap();
        assert_eq!((merge.accepted, merge.conflicts), (0, 1));
        assert_eq!(held(&memory, 5), Some("npc_dota_hero_luna"));
        assert!(!memory.roster().heroes_complete());
    }

    #[test]
    fn scoreboard_merge_rejects_duplicates_and_reads_of_another_session() {
        let mut memory = crate::draft_bar::DraftBarMemory::default();
        memory.observe(Some(7), false, false);
        memory
            .observe_scoreboard(7, &reads(&[(1, "weaver")]))
            .unwrap();
        // Weaver is held in slot 1: the same hero in slot 6 is not accepted.
        let merge = memory
            .observe_scoreboard(7, &reads(&[(6, "weaver")]))
            .unwrap();
        assert_eq!((merge.accepted, merge.duplicates), (0, 1));
        assert_eq!(held(&memory, 6), None);
        // One hero read for two unknown slots in the same read: neither is accepted.
        let merge = memory
            .observe_scoreboard(7, &reads(&[(2, "bane"), (8, "bane")]))
            .unwrap();
        assert_eq!((merge.accepted, merge.duplicates), (0, 2));
        assert_eq!((held(&memory, 2), held(&memory, 8)), (None, None));

        // A read bound to another epoch merges nothing.
        assert!(memory
            .observe_scoreboard(8, &reads(&[(3, "abaddon")]))
            .is_none());
        assert_eq!(held(&memory, 3), None);
        // A new session clears every scoreboard hero.
        memory.observe(Some(8), false, false);
        assert_eq!(held(&memory, 1), None);
        assert!(memory.scoreboard_matcher().is_none());
    }

    #[test]
    fn scoreboard_merge_never_overwrites_draft_heroes_and_completes_the_roster() {
        let mut memory = crate::draft_bar::DraftBarMemory::default();
        memory.observe(Some(7), false, false);
        let ids = [
            "silencer",
            "weaver",
            "bane",
            "dragon_knight",
            "sand_king",
            "luna",
            "vengefulspirit",
            "ogre_magi",
            "bounty_hunter",
            "abaddon",
        ];
        let first: Vec<(usize, &str)> = ids.iter().copied().enumerate().take(9).collect();
        memory.observe_scoreboard(7, &reads(&first)).unwrap();
        assert!(!memory.roster().heroes_complete());
        memory
            .observe_scoreboard(7, &reads(&[(9, "abaddon"), (0, "axe")]))
            .unwrap();
        assert!(memory.roster().heroes_complete());
        assert_eq!(held(&memory, 0), Some("npc_dota_hero_silencer"));
    }

    #[test]
    fn scoreboard_references_install_only_for_their_session_and_never_replace() {
        let mut memory = crate::draft_bar::DraftBarMemory::default();
        memory.observe(Some(7), false, false);
        assert!(!memory.install_scoreboard_references(6, synthetic_matcher()));
        assert!(memory.scoreboard_matcher().is_none());
        assert!(memory.install_scoreboard_references(7, synthetic_matcher()));
        assert!(memory.scoreboard_matcher().is_some());
        assert!(!memory.install_scoreboard_references(7, DraftBarMatcher::empty()));
        assert!(memory.scoreboard_matcher().is_some());
        // Empty references (game files unreadable) count as built but are never used to read.
        let mut empty = crate::draft_bar::DraftBarMemory::default();
        empty.observe(Some(7), false, false);
        assert!(empty.install_scoreboard_references(7, DraftBarMatcher::empty()));
        assert!(empty.has_matcher() && empty.scoreboard_matcher().is_none());
    }

    #[test]
    fn a_frame_without_the_panel_yields_no_accepted_slot() {
        let matcher = synthetic_matcher();
        let mut pixels = terrain();
        // Even known art in the portrait boxes is not read when the panel is not there.
        paint_reference_art(&mut pixels, STRIDE, local(5), 1);
        assert!(!panel_probably_open(&frame(&pixels)));
        assert!(read_heroes(&matcher, &frame(&pixels)).is_none());
        // Flat or textured boxes alone never produce a hero, panel check or not.
        let plain = terrain();
        assert!(read_portraits(&matcher, &frame(&plain))
            .iter()
            .all(Option::is_none));
        let flat_dark = panel(24);
        assert!(read_heroes(&matcher, &frame(&flat_dark))
            .expect("flat dark passes the cheap check")
            .iter()
            .all(Option::is_none));
        // Pure black passes the coarse rule but is below the flat-dark mean band.
        let black = panel(0);
        assert!(panel_check(&frame(&black)).rejected_by_flat_clause());
        assert!(read_heroes(&matcher, &frame(&black)).is_none());
    }

    #[test]
    fn malformed_grabs_and_missing_references_abstain() {
        let pixels = panel(24);
        let short = ScoreboardFrame {
            pixels: &pixels[..pixels.len() - 4],
            ..frame(&pixels)
        };
        assert!(read_heroes(&synthetic_matcher(), &short).is_none());
        let wrong_size = ScoreboardFrame {
            width: GRAB_RECT.width - 1,
            ..frame(&pixels)
        };
        assert!(!panel_probably_open(&wrong_size));
        let mut painted = panel(24);
        paint_reference_art(&mut painted, STRIDE, local(0), 1);
        let heroes = read_heroes(&DraftBarMatcher::empty(), &frame(&painted)).unwrap();
        assert!(heroes.iter().all(Option::is_none));
    }

    /// Local-only real-frame check (owner frame, kept outside the repo). `KOHBOR_SCOREBOARD_FRAME`
    /// is a raw 1920x1080 BGRA open-scoreboard frame with the truth below;
    /// `KOHBOR_SCOREBOARD_NEGATIVES` lists raw 1920x1080 BGRA in-game frames without the panel,
    /// separated by `;`. Asserts zero wrong among accepted slots and zero accepted on negatives.
    #[test]
    #[ignore]
    fn owner_scoreboard_frame_accepts_no_wrong_hero() {
        const TRUTH: [&str; SLOT_COUNT] = [
            "silencer",
            "weaver",
            "bane",
            "dragon_knight",
            "sand_king",
            "luna",
            "vengefulspirit",
            "ogre_magi",
            "bounty_hunter",
            "abaddon",
        ];
        let Ok(path) = std::env::var("KOHBOR_SCOREBOARD_FRAME") else {
            return;
        };
        let game = crate::intake::locate_game().expect("game located");
        let vpk = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")).expect("vpk");
        let (matcher, report) = DraftBarMatcher::from_vpk_with_report(&vpk);
        eprintln!("SCOREBOARD references built={}", report.built);
        let crop = |full: &[u8]| -> Vec<u8> {
            assert_eq!(full.len(), 1920 * 1080 * 4);
            let mut out = Vec::with_capacity(STRIDE * GRAB_RECT.height as usize);
            for y in GRAB_RECT.y as usize..GRAB_RECT.y as usize + GRAB_RECT.height as usize {
                let start = (y * 1920 + GRAB_RECT.x as usize) * 4;
                out.extend_from_slice(&full[start..start + STRIDE]);
            }
            out
        };
        let pixels = crop(&std::fs::read(path).unwrap());
        let heroes = read_heroes(&matcher, &frame(&pixels)).expect("panel detected");
        let scores = read_portraits_scored(&matcher, &frame(&pixels))
            .into_iter()
            .map(|(_, score)| score)
            .collect::<Vec<_>>();
        let line = encode_slot_scores(&scores);
        eprintln!(
            "SCOREBOARD scores best={} second={} margin={} reasons={} flat_mask={}",
            line.best_x100, line.second_x100, line.margin_x100, line.reasons, line.flat_mask
        );
        let (mut accepted, mut wrong) = (0, 0);
        for (slot, hero) in heroes.iter().enumerate() {
            let verdict = match hero {
                None => "abstain",
                Some(hero) => {
                    accepted += 1;
                    if hero.hero_id == format!("npc_dota_hero_{}", TRUTH[slot]) {
                        "correct"
                    } else {
                        wrong += 1;
                        "WRONG"
                    }
                }
            };
            eprintln!("SCOREBOARD slot={slot} {verdict}");
        }
        eprintln!("SCOREBOARD positive accepted={accepted} wrong={wrong} of {SLOT_COUNT}");
        assert_eq!(wrong, 0, "an accepted scoreboard hero was wrong");

        if let Ok(list) = std::env::var("KOHBOR_SCOREBOARD_NEGATIVES") {
            for path in list.split(';').filter(|p| !p.is_empty()) {
                let pixels = crop(&std::fs::read(path).unwrap());
                let reader = read_heroes(&matcher, &frame(&pixels))
                    .map_or(0, |heroes| heroes.iter().flatten().count());
                let raw = read_portraits(&matcher, &frame(&pixels))
                    .iter()
                    .flatten()
                    .count();
                eprintln!(
                    "SCOREBOARD negative panel={} reader_accepted={reader} identity_only_accepted={raw}",
                    panel_probably_open(&frame(&pixels))
                );
                assert_eq!(reader, 0, "a frame without the panel produced a hero");
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Slice 2
    // -----------------------------------------------------------------------------------------

    fn set(pixels: &mut [u8], x: i32, y: i32, [r, g, b]: [u8; 3]) {
        let at = (y - GRAB_RECT.y) as usize * STRIDE + (x - GRAB_RECT.x) as usize * 4;
        pixels[at..at + 4].copy_from_slice(&[b, g, r, 255]);
    }

    fn fill(pixels: &mut [u8], (x0, x1, y0, y1): (i32, i32, i32, i32), rgb: [u8; 3]) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                set(pixels, x, y, rgb);
            }
        }
    }

    const ORANGE: [u8; 3] = [230, 150, 40];
    const GREY: [u8; 3] = [120, 124, 130];
    const BLUE: [u8; 3] = [40, 140, 250];
    const GREEN: [u8; 3] = [40, 200, 80];

    /// Paint one row: aghs lit flags, learned leaves, ult diamond.
    fn paint_row(
        pixels: &mut [u8],
        slot: usize,
        scepter: bool,
        shard: bool,
        learned: &[(u8, bool)],
        ult: bool,
    ) {
        let top = row_top(slot);
        let at = |(x0, x1, dy0, dy1): (i32, i32, i32, i32)| (x0, x1, top + dy0, top + dy1);
        if scepter {
            fill(pixels, at((316, 324, 10, 20)), BLUE);
        }
        if shard {
            fill(pixels, at((312, 330, 36, 42)), BLUE);
        }
        for (tier, right, x, dy) in TALENT_LEAVES {
            let colour = if learned.contains(&(tier, right)) {
                ORANGE
            } else {
                GREY
            };
            fill(pixels, (x - 1, x + 1, top + dy - 1, top + dy + 1), colour);
        }
        if ult {
            fill(pixels, at((676, 686, 18, 30)), GREEN);
        }
    }

    #[test]
    fn indicator_rules_read_painted_rows_and_abstain_on_ambiguity() {
        let mut pixels = panel(24);
        paint_row(&mut pixels, 0, false, true, &[(1, true)], true);
        paint_row(&mut pixels, 6, true, false, &[(1, false), (2, true)], false);
        // Row 3: one leaf half orange half dark is ambiguous: the whole tree is unknown.
        paint_row(&mut pixels, 3, false, false, &[], false);
        let (_, _, x, dy) = TALENT_LEAVES[3];
        let top = row_top(3);
        fill(
            &mut pixels,
            (x - 1, x + 1, top + dy - 1, top + dy - 1),
            ORANGE,
        );
        fill(
            &mut pixels,
            (x - 1, x + 1, top + dy, top + dy + 1),
            [10, 10, 10],
        );
        // Row 8: a handful of blue pixels is neither lit nor dark.
        paint_row(&mut pixels, 8, false, false, &[], false);
        fill(
            &mut pixels,
            (316, 318, row_top(8) + 10, row_top(8) + 11),
            BLUE,
        );

        let rows = read_rows(&frame(&pixels), None);
        assert_eq!(rows.len(), SLOT_COUNT);
        let row0 = rows[0];
        assert_eq!(
            (row0.aghs_scepter, row0.aghs_shard, row0.ult_ready),
            (Some(false), Some(true), Some(true))
        );
        let talents = row0.talents.expect("tree read");
        assert!(talents.learned(1, true) && talents.count() == 1);
        let row6 = rows[6];
        assert_eq!(
            (row6.aghs_scepter, row6.aghs_shard),
            (Some(true), Some(false))
        );
        assert_eq!(
            row6.ult_ready, None,
            "no diamond is unknown, never not-ready"
        );
        let talents = row6.talents.unwrap();
        assert!(talents.learned(1, false) && talents.learned(2, true) && talents.count() == 2);
        assert!(!talents.learned(5, false) && !talents.learned(0, true));
        assert_eq!(rows[3].talents, None);
        assert_eq!(rows[8].aghs_scepter, None);
        assert_eq!(rows[8].talents, Some(Talents::default()));
        // Rows without any wheel (flat panel) abstain on the tree.
        assert_eq!(rows[1].talents, None);
        assert_eq!(
            rows[1].aghs_scepter,
            Some(false),
            "a dark panel is a dark emblem"
        );
        // A malformed grab reads nothing.
        let short = ScoreboardFrame {
            width: GRAB_RECT.width - 1,
            ..frame(&pixels)
        };
        assert!(read_rows(&short, None)
            .iter()
            .all(|row| *row == RowRead::default()));
    }

    #[test]
    fn edge_needs_two_agreeing_samples_and_schedules_reads_per_opening() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut edge = PanelEdge::default();
        // One open sample is not an opening; a closed sample in between resets the streak.
        assert_eq!(edge.sample(true, at(0)), EdgeEvent::None);
        assert_eq!(edge.sample(false, at(300)), EdgeEvent::None);
        assert_eq!(edge.sample(true, at(600)), EdgeEvent::None);
        assert!(!edge.read_due(at(600)));
        // The second consecutive open sample is the edge and the first read is due at once.
        assert_eq!(edge.sample(true, at(900)), EdgeEvent::Opened);
        assert!(edge.is_open() && edge.read_due(at(900)));
        edge.mark_read(at(900));
        assert!(!edge.read_due(at(1500)));
        // One refresh about 1 s after the edge.
        assert!(edge.read_due(at(1900)));
        edge.mark_read(at(1900));
        // Then at most every 2 s while open.
        assert!(!edge.read_due(at(3800)));
        assert!(edge.read_due(at(3900)));
        edge.mark_read(at(3900));
        // A single closed sample (flicker) keeps it open.
        assert_eq!(edge.sample(false, at(4200)), EdgeEvent::None);
        assert_eq!(edge.sample(true, at(4500)), EdgeEvent::None);
        assert!(edge.is_open());
        assert_eq!(edge.sample(false, at(4800)), EdgeEvent::None);
        assert_eq!(edge.sample(false, at(5100)), EdgeEvent::Closed);
        assert!(!edge.read_due(at(9000)));
        // The next opening reads again at its own edge.
        edge.sample(true, at(9300));
        assert_eq!(edge.sample(true, at(9600)), EdgeEvent::Opened);
        assert!(edge.read_due(at(9600)));
        edge.reset();
        assert!(!edge.is_open() && !edge.read_due(at(9900)));
    }

    /// Owner 2026-12-11: a due read is taken only on a frame whose own panel check passed. A
    /// failing frame while the debounced state is still open skips it, the read stays due and
    /// is taken on the next passing frame; the refresh/re-read schedule is not disturbed.
    #[test]
    fn due_read_on_a_failing_frame_is_skipped_and_taken_on_the_next_passing_one() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut tracker = ScoreboardTracker::default();
        tracker.bind(1);
        let no_read = vec![RowRead::default(); SLOT_COUNT];
        let heroes = vec![None; SLOT_COUNT];
        assert_eq!(
            tracker.sample_read(true, at(0)),
            (EdgeEvent::None, SampleRead::NotDue)
        );
        // The opening edge is itself a passing frame: read at once, as before.
        assert_eq!(
            tracker.sample_read(true, at(300)),
            (EdgeEvent::Opened, SampleRead::Read)
        );
        tracker.apply_read(at(300), None, &heroes, &no_read, true);
        // Passing frame before the refresh: nothing due.
        assert_eq!(tracker.sample_read(true, at(600)).1, SampleRead::NotDue);
        // A failing frame before the refresh is due: not due either (no skip counted).
        assert_eq!(
            tracker.sample_read(false, at(900)),
            (EdgeEvent::None, SampleRead::NotDue)
        );
        // Refresh due at 1300 on a failing frame (the panel closing; still open after one
        // failing sample): skipped, not marked read.
        tracker.sample_read(true, at(1000));
        assert_eq!(
            tracker.sample_read(false, at(1300)),
            (EdgeEvent::None, SampleRead::SkippedFrameClosed)
        );
        assert!(tracker.snapshot().unwrap().panel_open);
        assert_eq!(tracker.snapshot().unwrap().reads_total, 1);
        // The bool form: still due, so a passing frame reports a read (not taken here) and a
        // failing one reports none.
        assert_eq!(tracker.sample(true, at(1400)), (EdgeEvent::None, true));
        assert_eq!(tracker.sample(false, at(1500)), (EdgeEvent::None, false));
        // The next passing frame takes the refresh that stayed due.
        assert_eq!(
            tracker.sample_read(true, at(1600)),
            (EdgeEvent::None, SampleRead::Read)
        );
        tracker.apply_read(at(1600), None, &heroes, &no_read, false);
        // The refresh was consumed; next re-read 2 s after it, not before.
        assert_eq!(tracker.sample_read(true, at(1900)).1, SampleRead::NotDue);
        assert_eq!(tracker.sample_read(true, at(3500)).1, SampleRead::NotDue);
        assert_eq!(tracker.sample_read(true, at(3600)).1, SampleRead::Read);
        // Closing: the 1st failing sample has a due read (skipped), the 2nd closes; nothing is
        // due while closed, whatever the frame.
        assert_eq!(
            tracker.sample_read(false, at(3900)),
            (EdgeEvent::None, SampleRead::SkippedFrameClosed)
        );
        assert_eq!(
            tracker.sample_read(false, at(4200)),
            (EdgeEvent::Closed, SampleRead::NotDue)
        );
        assert_eq!(tracker.sample_read(false, at(9000)).1, SampleRead::NotDue);
        assert_eq!(tracker.snapshot().unwrap().reads_total, 2);
    }

    /// Owner 2026-12-11: indicator fields and levels come only from CONFIRMED reads (at least
    /// `CONFIRM_MIN_HERO_ROWS` accepted portraits); an unconfirmed read changes none of them.
    #[test]
    fn unconfirmed_reads_store_no_indicator_or_level_and_confirmed_reads_do() {
        assert!(!read_confirmed(None));
        assert!(!read_confirmed(Some(0)));
        assert!(!read_confirmed(Some(CONFIRM_MIN_HERO_ROWS - 1)));
        assert!(read_confirmed(Some(CONFIRM_MIN_HERO_ROWS)));
        assert!(read_confirmed(Some(SLOT_COUNT)));

        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let heroes = vec![None; SLOT_COUNT];
        let lit = |level: Option<u8>| RowRead {
            aghs_scepter: Some(true),
            aghs_shard: Some(true),
            talents: Some(Talents::default().with(2, false)),
            ult_ready: Some(true),
            level,
        };
        let mut tracker = ScoreboardTracker::default();
        tracker.bind(1);

        // Two unconfirmed reads (a false opening) with every indicator and an agreeing level:
        // counted as read, nothing stored, no level taken.
        let rows = vec![lit(Some(6)); SLOT_COUNT];
        for ms in [0, 1000] {
            let counts = tracker.apply_read(at(ms), Some(100), &heroes, &rows, false);
            assert_eq!(
                counts,
                ReadCounts {
                    heroes: 0,
                    scepter: SLOT_COUNT,
                    shard: SLOT_COUNT,
                    talents: SLOT_COUNT,
                    ult: SLOT_COUNT,
                    level: 0
                }
            );
        }
        let snapshot = tracker.snapshot().unwrap();
        assert!(snapshot.slots.iter().all(|s| *s == SlotSnapshot::default()));
        assert_eq!(snapshot.reads_total, 2, "the read still counts as a read");

        // Confirmed reads store them; a level needs two agreeing confirmed reads (the
        // unconfirmed 6s above do not pair with a confirmed 6).
        let rows = vec![lit(Some(7)); SLOT_COUNT];
        let counts = tracker.apply_read(at(2000), Some(102), &heroes, &rows, true);
        assert_eq!((counts.scepter, counts.level), (SLOT_COUNT, 0));
        let counts = tracker.apply_read(at(3000), Some(103), &heroes, &rows, true);
        assert_eq!(counts.level, SLOT_COUNT);
        let held = tracker.snapshot().unwrap().slots[3].clone();
        assert_eq!(held.aghs_scepter.as_ref().map(|o| o.value), Some(true));
        assert_eq!(
            held.aghs_shard.as_ref().map(|o| o.observed_at),
            Some(at(3000))
        );
        assert_eq!(held.ult_ready.as_ref().map(|o| o.value), Some(true));
        assert_eq!(
            held.talents_learned.as_ref().map(|o| o.value),
            Some(Talents::default().with(2, false))
        );
        assert_eq!(held.level.as_ref().map(|o| o.value), Some(7));

        // A later unconfirmed read with other values changes nothing held (values and ages).
        let other = vec![
            RowRead {
                aghs_scepter: Some(false),
                aghs_shard: Some(false),
                talents: Some(Talents::default()),
                ult_ready: Some(true),
                level: Some(9),
            };
            SLOT_COUNT
        ];
        tracker.apply_read(at(4000), Some(104), &heroes, &other, false);
        tracker.apply_read(at(5000), Some(105), &heroes, &other, false);
        assert_eq!(tracker.snapshot().unwrap().slots[3], held);
        // ... and does not break the level pair of the confirmed reads around it.
        let counts = tracker.apply_read(at(6000), Some(106), &heroes, &rows, true);
        assert_eq!(counts.level, SLOT_COUNT);
        let held = &tracker.snapshot().unwrap().slots[3];
        assert_eq!(held.level.as_ref().map(|o| o.observed_at), Some(at(6000)));
        assert_eq!(
            held.aghs_scepter.as_ref().map(|o| o.observed_at),
            Some(at(6000))
        );
    }

    /// Confirmation for consumers (the enemy timers strip): a panel-check opening alone is not a
    /// scoreboard; the identity read of the opening decides, and an unread opening confirms for
    /// at most `CONFIRM_PENDING_GRACE`.
    #[test]
    fn scoreboard_confirmation_needs_hero_rows_and_an_unread_opening_expires() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let confirmed = |tracker: &ScoreboardTracker, ms: u64| {
            tracker.snapshot().unwrap().panel_confirmed(at(ms))
        };
        let open = |tracker: &mut ScoreboardTracker, ms: u64| {
            tracker.sample(true, at(ms));
            let (event, due) = tracker.sample(true, at(ms + 300));
            assert_eq!((event, due), (EdgeEvent::Opened, true));
        };
        let close = |tracker: &mut ScoreboardTracker, ms: u64| {
            tracker.sample(false, at(ms));
            assert_eq!(tracker.sample(false, at(ms + 300)).0, EdgeEvent::Closed);
        };
        let mut tracker = ScoreboardTracker::default();
        tracker.bind(1);
        assert!(!confirmed(&tracker, 0));

        // A genuine scoreboard (8 accepted rows) is confirmed by its first read, at once.
        open(&mut tracker, 0);
        tracker.note_identity_read(8);
        assert!(confirmed(&tracker, 300));
        assert!(confirmed(&tracker, 9_000), "held while it stays open");
        // A later read of the same opening with no rows (e.g. the panel animating out) is the
        // latest read and no longer confirms.
        tracker.note_identity_read(0);
        assert!(!confirmed(&tracker, 9_100));
        close(&mut tracker, 9_200);
        assert!(
            !confirmed(&tracker, 9_500),
            "a closed panel is never confirmed"
        );

        // A false opening (0 rows) is never confirmed, at 1 s or at 4 s.
        open(&mut tracker, 10_000);
        tracker.note_identity_read(0);
        assert!(!confirmed(&tracker, 10_300));
        assert!(!confirmed(&tracker, 11_300));
        assert!(!confirmed(&tracker, 14_300));
        // Just below the constant stays unconfirmed; the constant itself confirms.
        tracker.note_identity_read(CONFIRM_MIN_HERO_ROWS - 1);
        assert!(!confirmed(&tracker, 14_400));
        tracker.note_identity_read(CONFIRM_MIN_HERO_ROWS);
        assert!(confirmed(&tracker, 14_500));
        close(&mut tracker, 15_000);

        // An opening without any identity read confirms only within the grace period: 1 s in it
        // is (still) hidden, 4 s in it is not.
        open(&mut tracker, 20_000);
        let edge = 20_300;
        assert!(confirmed(&tracker, edge + 1_000));
        assert!(!confirmed(&tracker, edge + 1_500));
        assert!(!confirmed(&tracker, edge + 4_000));
        // The rows of the previous opening never carry over.
        assert_eq!(tracker.snapshot().unwrap().opening_hero_rows, None);
        assert_eq!(tracker.snapshot().unwrap().opening_reads, 0);

        // Suspending (gate lost) clears the opening; a read while closed records nothing.
        tracker.note_identity_read(9);
        assert!(confirmed(&tracker, edge + 4_100));
        tracker.suspend();
        assert!(!confirmed(&tracker, edge + 4_200));
        tracker.note_identity_read(9);
        assert_eq!(tracker.snapshot().unwrap().opening_hero_rows, None);
        // The bounds sit strictly inside what the owner frames show (8-10 real, 0 false).
        const _: () = assert!(CONFIRM_MIN_HERO_ROWS > 0 && CONFIRM_MIN_HERO_ROWS < 8);
    }

    /// Per-row panel stats from a logged `panel_mean` / `panel_sd_x10` (or `row_mean` /
    /// `row_sd_x10`) pair; -1 = masked.
    fn logged_stats(mean: &str, sd_x10: &str) -> [PanelRowStat; SLOT_COUNT] {
        let parse =
            |text: &str| -> Vec<i64> { text.split(',').map(|v| v.parse().unwrap()).collect() };
        let (means, sds) = (parse(mean), parse(sd_x10));
        std::array::from_fn(|slot| PanelRowStat {
            mean_sd: (means[slot] >= 0).then(|| (means[slot] as f32, sds[slot] as f32 / 10.0)),
        })
    }

    /// Evidence class: logged measurements (app logs of 2026-12-10, commit ec55e01; report
    /// F:\kohbor-coord\reports\2026-12-11-scoreboard-false-openings.md, "Stricter panel-open rule").
    #[test]
    fn stricter_panel_clause_keeps_logged_real_openings_and_rejects_logged_false_ones() {
        // Real (confirmed=1 `scoreboard_slot_scores`).
        let real = [
            // kohbor-20261210-201107.log, game clock 917 s: 9 flat dark rows (row 1 = own row).
            ("38,82,33,31,30,26,25,24,23,22", "8,54,9,7,7,6,6,3,4,5", 9),
            // kohbor-20261210-182825.log, game clock 11 s: row 0 masked, 8 flat dark rows.
            ("-1,35,33,31,30,26,25,24,23,82", "-1,9,9,7,7,6,6,3,4,54", 8),
        ];
        for (mean, sd, flat_rows) in real {
            let stats = logged_stats(mean, sd);
            assert_eq!(stats.iter().filter(|r| r.flat_dark()).count(), flat_rows);
            let check = PanelCheck::from_stats(&stats);
            assert!(check.coarse && check.flat && check.open(), "{mean}");
        }
        // False openings: each passed the coarse rule when logged; the new clause rejects them.
        let false_openings = [
            // 201107, clock 1472, `scoreboard_slot_scores` confirmed=0: 6 flat rows (the highest
            // count among the confirmed=0 lines).
            (
                "41,55,41,37,24,18,17,17,25,16",
                "41,33,57,11,0,5,1,0,441,0",
                6,
            ),
            // 182825, clock 1666, `scoreboard_false_open_suspect`: 6 flat rows.
            (
                "-1,38,39,36,36,38,37,33,33,31",
                "-1,29,26,9,13,15,13,13,7,10",
                6,
            ),
            // 201107, clock 300, `scoreboard_false_open_suspect`: textured, 0 flat rows.
            (
                "50,75,89,84,71,29,26,47,39,34",
                "46,47,69,122,32,63,43,58,67,40",
                0,
            ),
        ];
        for (mean, sd, flat_rows) in false_openings {
            let stats = logged_stats(mean, sd);
            assert_eq!(stats.iter().filter(|r| r.flat_dark()).count(), flat_rows);
            let check = PanelCheck::from_stats(&stats);
            assert!(check.rejected_by_flat_clause() && !check.open(), "{mean}");
        }
    }

    #[test]
    fn stricter_panel_clause_rejects_six_flat_rows_and_accepts_seven() {
        // The 182825 clock-1666 false opening (6 flat rows) with row 5 one rounding unit
        // smoother (SD x10 15 -> 14) has 7 and opens: the boundary is PANEL_FLAT_MIN_ROWS.
        let six = logged_stats(
            "-1,38,39,36,36,38,37,33,33,31",
            "-1,29,26,9,13,15,13,13,7,10",
        );
        let seven = logged_stats(
            "-1,38,39,36,36,38,37,33,33,31",
            "-1,29,26,9,13,14,13,13,7,10",
        );
        assert!(!PanelCheck::from_stats(&six).open());
        assert!(PanelCheck::from_stats(&seven).open());
        // Band edges, on the rounded integers: mean 15 and 44 in, 14 and 45 out; SD x10 14 in,
        // 15 out; masked never counts.
        let row = |mean: f32, sd: f32| PanelRowStat {
            mean_sd: Some((mean, sd)),
        };
        assert!(row(15.0, 0.0).flat_dark() && row(44.0, 1.4).flat_dark());
        assert!(row(14.6, 0.0).flat_dark() && row(44.4, 1.44).flat_dark());
        assert!(!row(14.0, 0.0).flat_dark() && !row(45.0, 0.0).flat_dark());
        assert!(!row(30.0, 1.5).flat_dark() && !row(44.6, 0.0).flat_dark());
        assert!(!PanelRowStat::default().flat_dark());
        const _: () = assert!(PANEL_FLAT_MIN_ROWS == 7 && PANEL_FLAT_MIN_ROWS < PANEL_MIN_ROWS);
    }

    #[test]
    fn panel_row_stats_explain_the_unchanged_panel_rule() {
        let open = panel(40);
        let stats = panel_row_stats(&frame(&open)).unwrap();
        assert!(stats.iter().all(|row| row.rule() == "pass"));
        assert!(panel_probably_open(&frame(&open)));
        let bright = panel(200);
        let stats = panel_row_stats(&frame(&bright)).unwrap();
        assert!(stats.iter().all(|row| row.rule() == "fail_mean"));
        assert!(!panel_probably_open(&frame(&bright)));
        // Occluded rows are masked and never count.
        let mut masked = frame(&open);
        masked.occluded_rows = [
            true, true, true, false, false, false, false, false, false, false,
        ];
        let stats = panel_row_stats(&masked).unwrap();
        assert_eq!(stats.iter().filter(|row| row.rule() == "masked").count(), 3);
        assert!(
            !panel_probably_open(&masked),
            "7 clear rows are below PANEL_MIN_ROWS"
        );
        // Terrain-like texture fails on the deviation.
        let terrain = terrain();
        assert!(panel_row_stats(&frame(&terrain))
            .unwrap()
            .iter()
            .any(|row| row.rule().starts_with("fail")));
        let short = vec![0_u8; 16];
        assert!(panel_row_stats(&frame(&short)).is_none());
    }

    #[test]
    fn snapshot_holds_fields_with_age_counts_openings_and_clears_on_a_new_epoch() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut tracker = ScoreboardTracker::default();
        assert!(tracker.bind(7));
        assert!(!tracker.bind(7));
        let snapshot = tracker.snapshot().unwrap();
        assert_eq!((snapshot.reads_total, snapshot.openings_total), (0, 0));
        assert!(snapshot.slots.iter().all(|s| *s == SlotSnapshot::default()));
        assert_eq!(snapshot.last_read_age(at(0)), None);

        // Sample schedule: about 3 Hz.
        assert!(tracker.take_sample_slot(at(0)));
        assert!(!tracker.take_sample_slot(at(100)));
        assert!(tracker.take_sample_slot(at(300)));

        assert_eq!(tracker.sample(true, at(0)), (EdgeEvent::None, false));
        assert_eq!(tracker.sample(true, at(300)), (EdgeEvent::Opened, true));
        let mut heroes = vec![None; SLOT_COUNT];
        heroes[5] = Some("npc_dota_hero_luna".to_owned());
        let mut rows = vec![RowRead::default(); SLOT_COUNT];
        rows[0] = RowRead {
            aghs_scepter: Some(false),
            aghs_shard: Some(true),
            talents: Some(Talents::default().with(1, true)),
            ult_ready: Some(true),
            level: None,
        };
        let counts = tracker.apply(at(300), Some(1770), &heroes, &rows);
        assert_eq!(
            counts,
            ReadCounts {
                heroes: 1,
                scepter: 1,
                shard: 1,
                talents: 1,
                ult: 1,
                level: 0
            }
        );
        // A later read where row 0 is unreadable keeps the older observation and its age.
        tracker.sample(true, at(1300));
        let counts = tracker.apply(
            at(1300),
            Some(1771),
            &[const { None }; SLOT_COUNT],
            &[RowRead::default(); SLOT_COUNT],
        );
        assert_eq!(counts, ReadCounts::default());
        let snapshot = tracker.snapshot().unwrap();
        assert_eq!((snapshot.reads_total, snapshot.openings_total), (2, 1));
        assert!(snapshot.panel_open);
        assert_eq!(
            snapshot.last_read_age(at(1500)),
            Some(Duration::from_millis(200))
        );
        let shard = snapshot.slots[0].aghs_shard.as_ref().unwrap();
        assert!(shard.value);
        assert_eq!(shard.game_clock_s, Some(1770));
        assert_eq!(shard.age(at(2300)), Duration::from_secs(2));
        assert_eq!(
            snapshot.slots[5].hero.as_ref().map(|h| h.value.as_str()),
            Some("npc_dota_hero_luna")
        );
        // Unknown stays unknown: no number field is ever filled by this slice.
        assert!(snapshot.slots.iter().all(|s| s.level.is_none()
            && s.kills.is_none()
            && s.deaths.is_none()
            && s.assists.is_none()
            && s.gold.is_none()));
        assert_eq!(snapshot.slots[1], SlotSnapshot::default());

        // Closing and reopening counts a second opening.
        tracker.sample(false, at(1600));
        tracker.sample(false, at(1900));
        assert!(!tracker.snapshot().unwrap().panel_open);
        tracker.sample(true, at(2200));
        assert_eq!(tracker.sample(true, at(2500)).0, EdgeEvent::Opened);
        assert_eq!(tracker.snapshot().unwrap().openings_total, 2);
        // The gate closing forgets the panel state but keeps the snapshot.
        assert!(tracker.suspend());
        assert!(!tracker.snapshot().unwrap().panel_open);
        assert_eq!(tracker.snapshot().unwrap().reads_total, 2);

        // A new session epoch clears everything.
        assert!(tracker.bind(8));
        let snapshot = tracker.snapshot().unwrap();
        assert_eq!(snapshot.epoch, 8);
        assert_eq!((snapshot.reads_total, snapshot.openings_total), (0, 0));
        assert!(snapshot.slots.iter().all(|s| *s == SlotSnapshot::default()));
    }

    /// Distinct synthetic 6x11 glyph bitmaps (no game art).
    fn glyph_bits(digit: u32) -> Vec<bool> {
        let mut state = 0x9e37_79b9_u32.wrapping_mul(digit + 3);
        (0..66)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                state >> 31 == 1
            })
            .collect()
    }

    fn paint_number(pixels: &mut [u8], slot: usize, field: DigitField, value: u32, art: u32) {
        let (x0, _) = field.columns();
        let top = row_top(slot) + DIGIT_DY + 1;
        for (index, ch) in value.to_string().chars().enumerate() {
            let digit = ch.to_digit(10).unwrap();
            let bits = glyph_bits(digit + art);
            let left = x0 + 3 + index as i32 * 9;
            // A solid first column keeps every glyph one run.
            for row in 0..11 {
                for col in 0..6 {
                    if col == 0 || bits[row * 6 + col] {
                        set(pixels, left + col as i32, top + row as i32, [230, 230, 230]);
                    }
                }
            }
        }
    }

    #[test]
    fn digit_reader_needs_complete_templates_and_abstains_on_unknown_glyphs() {
        let mut learn = panel(24);
        paint_number(&mut learn, 0, DigitField::Assists, 10, 0);
        paint_number(&mut learn, 1, DigitField::Assists, 23, 0);
        paint_number(&mut learn, 2, DigitField::Assists, 45, 0);
        paint_number(&mut learn, 3, DigitField::Assists, 67, 0);
        paint_number(&mut learn, 4, DigitField::Assists, 89, 0);
        let mut templates = DigitTemplates::default();
        for (slot, label) in [(0, 10), (1, 23), (2, 45), (3, 67)] {
            templates
                .learn(&frame(&learn), slot, DigitField::Assists, label)
                .unwrap();
        }
        // Eight of ten digits: every read abstains.
        assert_eq!(
            read_field(&frame(&learn), 1, DigitField::Kills, &templates),
            Err("templates_incomplete")
        );
        templates
            .learn(&frame(&learn), 4, DigitField::Assists, 89)
            .unwrap();
        assert_eq!(
            templates.learn(&frame(&learn), 4, DigitField::Assists, 8),
            Err("glyph_count_mismatch")
        );
        let mut read = panel(24);
        paint_number(&mut read, 6, DigitField::Kills, 30, 0);
        paint_number(&mut read, 7, DigitField::Deaths, 7, 0);
        paint_number(&mut read, 8, DigitField::Assists, 58, 5);
        let frame_read = frame(&read);
        assert_eq!(
            read_field(&frame_read, 6, DigitField::Kills, &templates),
            Ok(30)
        );
        assert_eq!(
            read_field(&frame_read, 7, DigitField::Deaths, &templates),
            Ok(7)
        );
        // Other glyph art (a different font) abstains instead of guessing.
        assert!(read_field(&frame_read, 8, DigitField::Assists, &templates).is_err());
        // Nothing shown (dark field, e.g. enemy gold) is not a number.
        assert_eq!(
            read_field(&frame_read, 5, DigitField::Kills, &templates),
            Err("not_shown")
        );
        // Another font group has no templates yet.
        let mut gold = panel(24);
        paint_number(&mut gold, 0, DigitField::Gold, 1215, 0);
        assert_eq!(
            read_field(&frame(&gold), 0, DigitField::Gold, &templates),
            Err("templates_incomplete")
        );
        assert!(DigitField::Level.plausible(30) && !DigitField::Level.plausible(31));
        assert!(!DigitField::Level.plausible(0) && !DigitField::Kills.plausible(100));
    }

    /// Synthetic level templates: the 6x11 `glyph_bits` art of `art + digit` at the render origin.
    fn synthetic_level_templates(art: u32) -> LevelTemplates {
        let digits: Vec<GlyphImage> = (0..10)
            .map(|digit| {
                let mut coverage = vec![0.0; LEVEL_CANVAS * LEVEL_CANVAS];
                let bits = glyph_bits(digit + art);
                for row in 0..11 {
                    for col in 0..6 {
                        if col == 0 || bits[row * 6 + col] {
                            coverage
                                [(LEVEL_ORIGIN + 1 + row) * LEVEL_CANVAS + LEVEL_ORIGIN + col] =
                                0.9;
                        }
                    }
                }
                GlyphImage {
                    side: LEVEL_CANVAS,
                    coverage,
                }
            })
            .collect();
        let mut templates = LevelTemplates::default();
        templates.add_variant(&digits.try_into().unwrap()).unwrap();
        templates
    }

    #[test]
    fn level_reader_reads_template_digits_and_abstains_on_everything_else() {
        let templates = synthetic_level_templates(0);
        assert!(templates.complete() && templates.len() == 10);
        let mut pixels = panel(24);
        for (slot, level) in [(0, 13), (1, 7), (2, 30), (3, 31), (4, 5)] {
            paint_number(&mut pixels, slot, DigitField::Level, level, 0);
        }
        // Another glyph art (an unknown font) and a lone zero.
        paint_number(&mut pixels, 5, DigitField::Level, 18, 20);
        paint_number(&mut pixels, 6, DigitField::Level, 0, 0);
        let board = frame(&pixels);
        assert_eq!(read_level(&board, 0, &templates), Ok(13));
        assert_eq!(read_level(&board, 1, &templates), Ok(7));
        assert_eq!(read_level(&board, 2, &templates), Ok(30));
        assert_eq!(read_level(&board, 3, &templates), Err("out_of_range"));
        assert_eq!(read_level(&board, 4, &templates), Ok(5));
        assert_eq!(read_level(&board, 5, &templates), Err("low_confidence"));
        assert_eq!(read_level(&board, 6, &templates), Err("out_of_range"));
        assert_eq!(read_level(&board, 7, &templates), Err("not_shown"));
        // "07": the seven painted in the second glyph place after a zero.
        let mut zero = panel(24);
        paint_number(&mut zero, 0, DigitField::Level, 0, 0);
        let bits = glyph_bits(7);
        let top = row_top(0) + DIGIT_DY + 1;
        let (x0, _) = DigitField::Level.columns();
        for row in 0..11 {
            for col in 0..6 {
                if col == 0 || bits[row * 6 + col] {
                    set(
                        &mut zero,
                        x0 + 12 + col as i32,
                        top + row as i32,
                        [230, 230, 230],
                    );
                }
            }
        }
        assert_eq!(
            read_level(&frame(&zero), 0, &templates),
            Err("leading_zero")
        );
        // Three glyphs never make a level.
        let mut three = panel(24);
        paint_number(&mut three, 0, DigitField::Level, 7, 0);
        for index in 1..3 {
            for row in 0..11 {
                for col in 0..2 {
                    set(
                        &mut three,
                        x0 + 3 + index * 7 + col,
                        top + row,
                        [230, 230, 230],
                    );
                }
            }
        }
        assert_eq!(
            read_level(&frame(&three), 0, &templates),
            Err("digit_count")
        );
        // Incomplete templates (a blank render) abstain on every read.
        let mut blank: Vec<GlyphImage> = (0..10)
            .map(|_| GlyphImage {
                side: LEVEL_CANVAS,
                coverage: vec![0.0; LEVEL_CANVAS * LEVEL_CANVAS],
            })
            .collect();
        let mut partial = LevelTemplates::default();
        assert_eq!(
            partial.add_variant(&blank.clone().try_into().unwrap()),
            Err("blank_glyph")
        );
        blank[0].coverage.pop();
        assert_eq!(
            partial.add_variant(&blank.try_into().unwrap()),
            Err("bad_render")
        );
        assert!(!partial.complete());
        assert_eq!(read_level(&board, 0, &partial), Err("templates_incomplete"));
        // Rows carry the level only with templates.
        assert_eq!(read_rows(&board, Some(&templates))[0].level, Some(13));
        assert_eq!(read_rows(&board, Some(&templates))[3].level, None);
        assert_eq!(read_rows(&board, None)[0].level, None);
    }

    #[test]
    fn snapshot_takes_a_level_only_after_two_consecutive_agreeing_reads() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut tracker = ScoreboardTracker::default();
        tracker.bind(3);
        let none = vec![None; SLOT_COUNT];
        let rows = |level: Option<u8>| {
            let mut rows = vec![RowRead::default(); SLOT_COUNT];
            rows[7].level = level;
            rows
        };
        let level = |tracker: &ScoreboardTracker| {
            tracker.snapshot().unwrap().slots[7]
                .level
                .as_ref()
                .map(|l| (l.value, l.observed_at))
        };
        assert_eq!(tracker.apply(at(0), None, &none, &rows(Some(13))).level, 0);
        assert_eq!(level(&tracker), None, "one read is not enough");
        assert_eq!(
            tracker.apply(at(1000), None, &none, &rows(Some(13))).level,
            1
        );
        assert_eq!(level(&tracker), Some((13, at(1000))));
        // A different value is held back until it repeats; the old one keeps its age.
        tracker.apply(at(3000), None, &none, &rows(Some(14)));
        assert_eq!(level(&tracker), Some((13, at(1000))));
        // An unread level breaks the pair.
        tracker.apply(at(5000), None, &none, &rows(None));
        tracker.apply(at(7000), None, &none, &rows(Some(14)));
        assert_eq!(level(&tracker), Some((13, at(1000))));
        tracker.apply(at(9000), Some(1800), &none, &rows(Some(14)));
        let snapshot = tracker.snapshot().unwrap();
        let held = snapshot.slots[7].level.as_ref().unwrap();
        assert_eq!((held.value, held.game_clock_s), (14, Some(1800)));
        assert_eq!(held.age(at(9500)), Duration::from_millis(500));
        // A new session forgets levels and candidates.
        assert!(tracker.bind(4));
        tracker.apply(at(10_000), None, &none, &rows(Some(14)));
        assert_eq!(level(&tracker), None);
    }

    fn owner_crop(full: &[u8]) -> Vec<u8> {
        assert_eq!(full.len(), 1920 * 1080 * 4);
        let mut out = Vec::with_capacity(STRIDE * GRAB_RECT.height as usize);
        for y in GRAB_RECT.y as usize..GRAB_RECT.y as usize + GRAB_RECT.height as usize {
            let start = (y * 1920 + GRAB_RECT.x as usize) * 4;
            out.extend_from_slice(&full[start..start + STRIDE]);
        }
        out
    }

    /// Local-only real-frame check of the slice-2 fields (owner frame outside the repo, same
    /// variables as the hero test). Truth read by eye from the original webp. Asserts zero wrong
    /// among accepted values of the implemented fields and prints counts; the digit fields are
    /// measured leave-one-row-out (templates from the other nine rows of the SAME frame) for
    /// feasibility only and are not implemented.
    #[test]
    #[ignore]
    fn owner_scoreboard_frame_fields_accept_no_wrong_value() {
        let Ok(path) = std::env::var("KOHBOR_SCOREBOARD_FRAME") else {
            return;
        };
        let scepter = [
            false, false, false, false, false, false, true, false, false, true,
        ];
        let shard = [
            true, true, false, false, false, false, false, false, true, false,
        ];
        let talents: [&[(u8, bool)]; SLOT_COUNT] = [
            &[(1, true)],
            &[(1, true), (2, true)],
            &[(1, false)],
            &[(1, false), (2, false), (3, true)],
            &[(1, true), (2, true)],
            &[(1, true), (2, true)],
            &[(1, true), (2, true)],
            &[(1, false), (2, true)],
            &[(1, true), (2, true)],
            &[(1, true), (2, false), (3, false)],
        ];
        let pixels = owner_crop(&std::fs::read(path).unwrap());
        let owner = frame(&pixels);
        assert!(panel_probably_open(&owner));
        let rows = read_rows(&owner, None);
        let mut tally = std::collections::BTreeMap::<&str, [usize; 3]>::new();
        let mut score = |field: &'static str, verdict: Option<bool>| {
            let entry = tally.entry(field).or_default();
            match verdict {
                None => entry[2] += 1,
                Some(true) => entry[0] += 1,
                Some(false) => entry[1] += 1,
            }
        };
        for (slot, row) in rows.iter().enumerate() {
            score("scepter", row.aghs_scepter.map(|v| v == scepter[slot]));
            score("shard", row.aghs_shard.map(|v| v == shard[slot]));
            score(
                "talents",
                row.talents.map(|t| {
                    t.count() as usize == talents[slot].len()
                        && talents[slot]
                            .iter()
                            .all(|(tier, right)| t.learned(*tier, *right))
                }),
            );
            // Own team (Radiant) rows show the green diamond; Dire rows show none.
            score(
                "ult_ready",
                match (slot < 5, row.ult_ready) {
                    (_, None) => None,
                    (own, Some(ready)) => Some(own && ready),
                },
            );
        }

        // Digits, leave-one-row-out on the same frame (feasibility only).
        let truth: [[Option<u32>; 5]; SLOT_COUNT] = [
            [Some(13), Some(1215), Some(0), Some(11), Some(9)],
            [Some(17), Some(3068), Some(4), Some(7), Some(2)],
            [Some(10), Some(937), Some(0), Some(11), Some(9)],
            [Some(20), Some(869), Some(10), Some(7), Some(5)],
            [Some(15), Some(1691), Some(2), Some(9), Some(6)],
            [Some(19), None, Some(3), Some(4), Some(3)],
            [Some(17), None, Some(5), Some(6), Some(9)],
            [Some(17), None, Some(3), Some(4), Some(9)],
            [Some(18), None, Some(7), Some(2), Some(30)],
            [Some(21), None, Some(27), Some(2), Some(8)],
        ];
        let mut digit_tally = std::collections::BTreeMap::<&str, [usize; 3]>::new();
        for (index, field) in DigitField::ALL.iter().enumerate() {
            for slot in 0..SLOT_COUNT {
                let mut templates = DigitTemplates::default();
                for other in (0..SLOT_COUNT).filter(|other| *other != slot) {
                    for learn_field in DigitField::ALL {
                        let column = DigitField::ALL
                            .iter()
                            .position(|f| *f == learn_field)
                            .unwrap();
                        if let Some(label) = truth[other][column] {
                            let _ = templates.learn(&owner, other, learn_field, label);
                        }
                    }
                }
                let name = match field {
                    DigitField::Level => "level",
                    DigitField::Gold => "gold",
                    DigitField::Kills => "kills",
                    DigitField::Deaths => "deaths",
                    DigitField::Assists => "assists",
                };
                let entry = digit_tally.entry(name).or_default();
                match (
                    read_field(&owner, slot, *field, &templates),
                    truth[slot][index],
                ) {
                    (Ok(value), Some(expected)) if value == expected => entry[0] += 1,
                    (Ok(value), expected) => {
                        entry[1] += 1;
                        eprintln!(
                            "DIGITS slot={slot} {name} read={value} truth={expected:?} WRONG"
                        );
                    }
                    (Err(reason), expected) => {
                        entry[2] += 1;
                        eprintln!(
                            "DIGITS slot={slot} {name} abstain={reason} shown={}",
                            expected.is_some()
                        );
                    }
                }
            }
        }
        for (field, [correct, wrong, abstained]) in &tally {
            eprintln!(
                "FIELDS {field} accepted={} correct={correct} wrong={wrong} abstained={abstained}",
                correct + wrong
            );
        }
        for (field, [correct, wrong, abstained]) in &digit_tally {
            eprintln!(
                "DIGITS-LOO {field} accepted={} correct={correct} wrong={wrong} abstained={abstained} (same-frame templates, not implemented)",
                correct + wrong
            );
        }
        assert!(
            tally.values().all(|[_, wrong, _]| *wrong == 0),
            "an accepted scoreboard field was wrong"
        );

        if let Ok(list) = std::env::var("KOHBOR_SCOREBOARD_NEGATIVES") {
            let mut tracker = ScoreboardTracker::default();
            tracker.bind(1);
            let start = Instant::now();
            for (index, path) in list.split(';').filter(|p| !p.is_empty()).enumerate() {
                let pixels = owner_crop(&std::fs::read(path).unwrap());
                let negative = frame(&pixels);
                let open = panel_probably_open(&negative);
                // Fed twice, as two consecutive samples of the same frame.
                let now = start + Duration::from_millis(index as u64 * 600);
                tracker.sample(open, now);
                let (_, due) = tracker.sample(open, now + Duration::from_millis(300));
                let raw = read_rows(&negative, None);
                eprintln!(
                    "FIELDS negative panel={open} read_due={due} ungated_scepter={} ungated_shard={} ungated_talents={} ungated_ult={}",
                    raw.iter().filter(|r| r.aghs_scepter.is_some()).count(),
                    raw.iter().filter(|r| r.aghs_shard.is_some()).count(),
                    raw.iter().filter(|r| r.talents.is_some()).count(),
                    raw.iter().filter(|r| r.ult_ready.is_some()).count(),
                );
                assert!(!open && !due, "a frame without the panel opened the reader");
            }
            let snapshot = tracker.snapshot().unwrap();
            assert_eq!((snapshot.reads_total, snapshot.openings_total), (0, 0));
        }
    }

    /// Local-only real-frame check of the level reader (owner frame outside the repo, same
    /// variable as the hero test; templates rendered from the installed game fonts). Truth read
    /// by eye. Rule pre-registered in the slice-3 comment; asserts zero wrong among accepted
    /// levels and that the snapshot takes them only on the second agreeing read.
    #[test]
    #[ignore]
    fn owner_scoreboard_frame_levels_accept_no_wrong_value() {
        const TRUTH: [u8; SLOT_COUNT] = [13, 17, 10, 20, 15, 19, 17, 17, 18, 21];
        let Ok(path) = std::env::var("KOHBOR_SCOREBOARD_FRAME") else {
            return;
        };
        let game = crate::intake::locate_game().expect("game located");
        let templates = LevelTemplates::from_game(&game).expect("level templates rendered");
        eprintln!("LEVEL templates={}", templates.len());
        let pixels = owner_crop(&std::fs::read(path).unwrap());
        let owner = frame(&pixels);
        assert!(panel_probably_open(&owner));
        let (mut accepted, mut wrong) = (0, 0);
        for (slot, truth) in TRUTH.iter().enumerate() {
            let verdict = match read_level(&owner, slot, &templates) {
                Ok(level) if level == *truth => {
                    accepted += 1;
                    format!("read={level} correct")
                }
                Ok(level) => {
                    accepted += 1;
                    wrong += 1;
                    format!("read={level} WRONG")
                }
                Err(reason) => format!("abstain={reason}"),
            };
            eprintln!("LEVEL slot={slot} truth={truth} {verdict}");
        }
        eprintln!("LEVEL accepted={accepted} wrong={wrong} of {SLOT_COUNT}");
        assert_eq!(wrong, 0, "an accepted level was wrong");

        // The same frame read twice in a row (two consecutive reads of one opening).
        let mut tracker = ScoreboardTracker::default();
        tracker.bind(1);
        let start = Instant::now();
        let none = vec![None; SLOT_COUNT];
        let rows = read_rows(&owner, Some(&templates));
        assert_eq!(tracker.apply(start, None, &none, &rows).level, 0);
        let second = tracker.apply(start + Duration::from_secs(1), None, &none, &rows);
        assert_eq!(second.level, accepted);
        for (slot, held) in tracker.snapshot().unwrap().slots.iter().enumerate() {
            if let Some(level) = held.level.as_ref() {
                assert_eq!(level.value, TRUTH[slot]);
            }
        }
    }

    /// The enemy timers strip of a Dire player (screen x 545..855, y 76..135).
    const DIRE_TIMERS_STRIP: Rect = Rect {
        x: 545,
        y: 76,
        width: 310,
        height: 59,
    };

    /// Rows whose read band a window covers, with the occlusion scan's overlap rule (> 1 px).
    fn rows_under(window: Rect) -> [bool; SLOT_COUNT] {
        std::array::from_fn(|slot| {
            let band = row_read_rect(slot);
            let overlap = |a0: i32, a1: i32, b0: i32, b1: i32| a1.min(b1) - a0.max(b0);
            overlap(
                band.x,
                band.x + band.width as i32,
                window.x,
                window.x + window.width as i32,
            ) > 1
                && overlap(
                    band.y,
                    band.y + band.height as i32,
                    window.y,
                    window.y + window.height as i32,
                ) > 1
        })
    }

    #[test]
    fn occluded_rows_abstain_and_do_not_count_for_the_panel_check() {
        // The Dire timers strip covers Radiant row 0 only; the HUD band (y 0..97) row 0 only.
        let strip = rows_under(DIRE_TIMERS_STRIP);
        assert_eq!(strip, std::array::from_fn(|slot| slot == 0));
        let hud = rows_under(Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 97,
        });
        assert_eq!(hud, strip);
        assert!(panel_detectable(&strip));
        assert!(!panel_detectable(&std::array::from_fn(|slot| slot < 3)));

        let matcher = synthetic_matcher();
        let mut pixels = panel(24);
        paint_reference_art(&mut pixels, STRIDE, local(0), 1);
        paint_reference_art(&mut pixels, STRIDE, local(5), 2);
        let masked = ScoreboardFrame {
            occluded_rows: strip,
            ..frame(&pixels)
        };
        assert!(panel_probably_open(&masked), "nine clear rows still pass");
        let heroes = read_heroes(&matcher, &masked).unwrap();
        assert!(heroes[0].is_none(), "the covered row abstains");
        assert!(heroes[5].is_some());
        let rows = read_rows(&masked, Some(&synthetic_level_templates(0)));
        assert_eq!(rows[0], RowRead::default());
        assert_eq!(rows[1].aghs_scepter, Some(false));
        assert_eq!(
            read_level(&masked, 0, &synthetic_level_templates(0)),
            Err("occluded")
        );
        // Three covered rows leave seven: the unchanged minimum of eight is not met.
        let three = ScoreboardFrame {
            occluded_rows: std::array::from_fn(|slot| slot < 3),
            ..frame(&pixels)
        };
        assert!(!panel_probably_open(&three));
    }

    #[test]
    fn an_open_panel_without_samples_goes_stale_and_suspend_clears_it() {
        let mut tracker = ScoreboardTracker::default();
        tracker.bind(1);
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!(!tracker.open_but_stale(at(0)), "closed is never stale");
        tracker.sample(true, at(0));
        tracker.sample(true, at(300));
        assert!(tracker.snapshot().unwrap().panel_open);
        assert!(!tracker.open_but_stale(at(1300)));
        assert!(tracker.open_but_stale(at(1301)));
        assert!(tracker.suspend());
        assert!(!tracker.snapshot().unwrap().panel_open);
        assert!(!tracker.open_but_stale(at(5000)));
    }

    /// Truth of one owner frame, read by eye.
    struct FrameTruth {
        heroes: [&'static str; SLOT_COUNT],
        levels: [u8; SLOT_COUNT],
        scepter: [bool; SLOT_COUNT],
        shard: [bool; SLOT_COUNT],
        /// Learned leaves (tier 1..=4 from the bottom, right side).
        talents: [&'static [(u8, bool)]; SLOT_COUNT],
        /// Green ULT diamond (own team only; enemy rows show none).
        ult_ready: [bool; SLOT_COUNT],
    }

    /// Runs every reader on a raw 1920x1080 BGRA owner frame with the enemy timers strip of a
    /// Dire player drawn over Radiant row 0: per field accepted/correct/wrong/abstained without
    /// the row mask (pixels alone) and with the mask the host derives from the strip window
    /// (production). Asserts the panel is detected in both and zero wrong with the mask. Also
    /// prints the minimap structural check of the same frame (the live capture admits a
    /// scoreboard sample only on a structurally valid minimap frame).
    fn run_owner_strip_frame(name: &str, path: &str, truth: &FrameTruth) {
        let game = crate::intake::locate_game().expect("game located");
        let vpk = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")).expect("vpk");
        let (matcher, _) = DraftBarMatcher::from_vpk_with_report(&vpk);
        let templates = LevelTemplates::from_game(&game).expect("level templates rendered");
        let full = std::fs::read(path).unwrap();
        let pixels = owner_crop(&full);

        // Minimap crop of the built-in 1080p profile (0, 800, 280x280).
        let minimap: Vec<u8> = (800..1080)
            .flat_map(|y| full[y * 1920 * 4..(y * 1920 + 280) * 4].iter().copied())
            .collect();
        for mode in [
            kohbor_minimap_cv::StructuralMode::Framed,
            kohbor_minimap_cv::StructuralMode::Inner,
        ] {
            eprintln!(
                "{name} minimap_structural mode={mode:?} ok={}",
                kohbor_minimap_cv::structural_check_mode(&minimap, 280, 280, 280 * 4, mode)
            );
        }

        // Panel strip statistics per row (diagnostic).
        let raw = frame(&pixels);
        for slot in 0..SLOT_COUNT {
            let y0 = row_top(slot) + PANEL_STRIP_Y_OFFSET;
            let values: Vec<f32> = (y0..y0 + PANEL_STRIP_HEIGHT as i32)
                .flat_map(|y| {
                    (PANEL_STRIP_X..PANEL_STRIP_X + PANEL_STRIP_WIDTH as i32).map(move |x| (x, y))
                })
                .map(|(x, y)| {
                    let [r, g, b] = raw.rgb(x, y).unwrap();
                    ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as f32
                })
                .collect();
            let mean = values.iter().sum::<f32>() / values.len() as f32;
            let sd = (values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / values.len() as f32)
                .sqrt();
            eprintln!("{name} panel slot={slot} mean={mean:.1} sd={sd:.1}");
        }

        let mask = rows_under(DIRE_TIMERS_STRIP);
        let mut wrong_with_mask = 0;
        for (label, occluded_rows) in [("unmasked", [false; SLOT_COUNT]), ("masked", mask)] {
            let board = ScoreboardFrame {
                occluded_rows,
                ..frame(&pixels)
            };
            let open = panel_probably_open(&board);
            eprintln!("{name} {label} panel_open={open}");
            assert!(
                open,
                "the panel is detected with the strip present ({label})"
            );
            let heroes = read_portraits(&matcher, &board);
            let rows = read_rows(&board, Some(&templates));
            let mut tally = std::collections::BTreeMap::<&str, [usize; 3]>::new();
            let mut score = |field: &'static str, slot: usize, verdict: Option<bool>| {
                let entry = tally.entry(field).or_default();
                match verdict {
                    None => entry[2] += 1,
                    Some(true) => entry[0] += 1,
                    Some(false) => {
                        entry[1] += 1;
                        eprintln!("{name} {label} slot={slot} {field} WRONG");
                    }
                }
            };
            for slot in 0..SLOT_COUNT {
                let row = &rows[slot];
                let expected = truth.talents[slot];
                score(
                    "hero",
                    slot,
                    heroes[slot]
                        .as_ref()
                        .map(|h| h.hero_id == format!("npc_dota_hero_{}", truth.heroes[slot])),
                );
                score("level", slot, row.level.map(|v| v == truth.levels[slot]));
                score(
                    "scepter",
                    slot,
                    row.aghs_scepter.map(|v| v == truth.scepter[slot]),
                );
                score(
                    "shard",
                    slot,
                    row.aghs_shard.map(|v| v == truth.shard[slot]),
                );
                score(
                    "talents",
                    slot,
                    row.talents.map(|t| {
                        t.count() as usize == expected.len()
                            && expected
                                .iter()
                                .all(|(tier, right)| t.learned(*tier, *right))
                    }),
                );
                score(
                    "ult_ready",
                    slot,
                    row.ult_ready.map(|ready| ready == truth.ult_ready[slot]),
                );
                eprintln!(
                    "{name} {label} slot={slot} hero={:?} level={:?} (abstain={:?}) scepter={:?} shard={:?} talents={:?} ult={:?}",
                    heroes[slot].as_ref().map(|h| h.hero_id.as_str()),
                    row.level,
                    read_level(&board, slot, &templates).err(),
                    row.aghs_scepter,
                    row.aghs_shard,
                    row.talents.map(Talents::count),
                    row.ult_ready
                );
            }
            for (field, [correct, wrong, abstained]) in &tally {
                eprintln!(
                    "{name} {label} {field} accepted={} correct={correct} wrong={wrong} abstained={abstained}",
                    correct + wrong
                );
                if label == "masked" {
                    wrong_with_mask += wrong;
                }
            }
        }
        assert_eq!(
            wrong_with_mask, 0,
            "an accepted value was wrong with the mask"
        );
    }

    /// Local-only real-frame check on the owner's second frame (2026-12-09, game clock 19:29,
    /// owner on Dire): `KOHBOR_SCOREBOARD_FRAME_STRIP` is that webp (a 1919x1079 snip, like the
    /// first frame) as raw 1920x1080 BGRA, its last column and row replicated (no resampling).
    /// Truth read by eye; rules and thresholds are the pre-registered ones, unchanged.
    #[test]
    #[ignore]
    fn owner_strip_frame_reads_accept_no_wrong_value() {
        let Ok(path) = std::env::var("KOHBOR_SCOREBOARD_FRAME_STRIP") else {
            return;
        };
        const R: bool = true;
        const L: bool = false;
        run_owner_strip_frame(
            "STRIP",
            &path,
            &FrameTruth {
                heroes: [
                    "lich",
                    "phantom_assassin",
                    "chaos_knight",
                    "monkey_king",
                    "invoker",
                    "sniper",
                    "dragon_knight",
                    "mirana",
                    "juggernaut",
                    "crystal_maiden",
                ],
                levels: [10, 9, 11, 11, 12, 12, 10, 9, 12, 11],
                scepter: [false; SLOT_COUNT],
                shard: [
                    false, false, false, false, false, false, false, false, false, true,
                ],
                talents: [
                    &[(1, R)],
                    &[],
                    &[(1, R)],
                    &[(1, R)],
                    &[(1, R)],
                    &[(1, L)],
                    &[(1, L)],
                    &[],
                    &[(1, L)],
                    &[(1, L)],
                ],
                // Own team (Dire): green on Sniper, Juggernaut, Crystal Maiden; cooldown on
                // Dragon Knight (19) and Mirana (76).
                ult_ready: [
                    false, false, false, false, false, true, false, false, true, true,
                ],
            },
        );
    }

    /// Local-only real-frame check on the owner's third frame (2026-12-09, game clock 36:34,
    /// game PAUSED, owner Silencer on Dire): `KOHBOR_SCOREBOARD_FRAME_PAUSED`, converted like the
    /// second frame. Truth read by eye; rules and thresholds unchanged.
    #[test]
    #[ignore]
    fn owner_paused_frame_reads_accept_no_wrong_value() {
        let Ok(path) = std::env::var("KOHBOR_SCOREBOARD_FRAME_PAUSED") else {
            return;
        };
        const R: bool = true;
        const L: bool = false;
        run_owner_strip_frame(
            "PAUSED",
            &path,
            &FrameTruth {
                heroes: [
                    "ogre_magi",
                    "meepo",
                    "rattletrap",
                    "furion",
                    "magnataur",
                    "dark_willow",
                    "legion_commander",
                    "pudge",
                    "silencer",
                    "tiny",
                ],
                levels: [20, 23, 19, 21, 23, 23, 20, 20, 21, 19],
                scepter: [
                    false, false, false, false, false, false, false, true, false, false,
                ],
                shard: [
                    false, true, false, false, false, false, true, false, true, false,
                ],
                talents: [
                    &[(1, L), (2, L), (3, L)],
                    &[(1, L), (2, R), (3, L)],
                    &[(1, R), (2, L)],
                    &[(1, R), (2, L), (3, L)],
                    &[(1, L), (2, R), (3, L)],
                    &[(1, R), (2, R), (3, R)],
                    &[(1, R), (2, R), (3, L)],
                    &[(1, R), (2, L), (3, L)],
                    &[(1, R), (2, R), (3, R)],
                    &[(1, R), (2, R)],
                ],
                // Own team (Dire): all five show the green diamond; Radiant rows show none.
                ult_ready: [
                    false, false, false, false, false, true, true, true, true, true,
                ],
            },
        );
    }
}

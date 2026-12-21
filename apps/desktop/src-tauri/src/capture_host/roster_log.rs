//! Rate-limited diagnostic logs and roster state of the capture host worker (scoreboard, slot
//! scores, roster conflicts, false-open suspects). Moved out of `capture_host.rs` unchanged.

use super::*;

/// Counts of one scoreboard read for the rate-limited info log (no ids, names or values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ScoreboardLog {
    pub(super) merge: Option<crate::draft_roster::ScoreboardMerge>,
    pub(super) fields: crate::scoreboard_reader::ReadCounts,
    /// The read left the opening confirmed (see `scoreboard_panel_confirmed`).
    pub(super) confirmed: bool,
}

/// Rate limit and per-opening state of the `scoreboard_false_open_suspect` event: at most one
/// per opening, one per `FALSE_OPEN_SUSPECT_MIN_GAP` and `FALSE_OPEN_SUSPECT_MAX` per session.
#[derive(Debug, Default)]
pub(super) struct FalseOpenSuspectLog {
    pub(super) epoch: Option<u64>,
    pub(super) emitted: u32,
    pub(super) suppressed: u32,
    last_emit_at: Option<Instant>,
    /// Opening (`openings_total`) already handled, so one event per opening at most.
    handled_opening: Option<u64>,
    pub(super) current_opening_at: Option<Instant>,
    pub(super) previous_opening_at: Option<Instant>,
}

pub(super) const FALSE_OPEN_SUSPECT_MIN_GAP: Duration = Duration::from_secs(2);
pub(super) const FALSE_OPEN_SUSPECT_MAX: u32 = 200;

/// Rate limit of the `scoreboard_roster_state` event: only after a read that left the opening
/// confirmed, at most one per `ROSTER_STATE_MIN_GAP` and `ROSTER_STATE_MAX` per session epoch.
#[derive(Debug, Default)]
pub(super) struct RosterStateLog {
    pub(super) epoch: Option<u64>,
    pub(super) emitted: u32,
    last_emit_at: Option<Instant>,
}

pub(super) const ROSTER_STATE_MIN_GAP: Duration = Duration::from_secs(5);
pub(super) const ROSTER_STATE_MAX: u32 = 120;

impl RosterStateLog {
    pub(super) fn admit(&mut self, epoch: u64, confirmed: bool, now: Instant) -> bool {
        if self.epoch != Some(epoch) {
            *self = Self {
                epoch: Some(epoch),
                ..Self::default()
            };
        }
        if !confirmed
            || self.emitted >= ROSTER_STATE_MAX
            || self
                .last_emit_at
                .is_some_and(|at| now.saturating_duration_since(at) < ROSTER_STATE_MIN_GAP)
        {
            return false;
        }
        self.emitted += 1;
        self.last_emit_at = Some(now);
        true
    }
}

/// Rate limit of the `scoreboard_slot_scores` event: after any read that scored rows (the
/// opening confirmed or not, so failing reads where every row abstains are logged too). Reads
/// on a confirmed panel and unconfirmed reads have separate budgets, so false openings cannot
/// starve a confirmed line: each kind at most one per `SLOT_SCORES_MIN_GAP` (spacing per kind)
/// and `SLOT_SCORES_CONFIRMED_MAX` / `SLOT_SCORES_UNCONFIRMED_MAX` per session epoch. A read
/// without a matcher scored nothing and uses no budget.
#[derive(Debug, Default)]
pub(super) struct SlotScoresLog {
    pub(super) epoch: Option<u64>,
    pub(super) confirmed: SlotScoresBudget,
    unconfirmed: SlotScoresBudget,
}

/// One kind's share of [`SlotScoresLog`]: lines emitted this session and the last one's time.
#[derive(Debug, Default)]
pub(super) struct SlotScoresBudget {
    pub(super) emitted: u32,
    last_emit_at: Option<Instant>,
}

pub(super) const SLOT_SCORES_MIN_GAP: Duration = Duration::from_secs(5);
pub(super) const SLOT_SCORES_CONFIRMED_MAX: u32 = 30;
pub(super) const SLOT_SCORES_UNCONFIRMED_MAX: u32 = 60;

impl SlotScoresLog {
    pub(super) fn admit(
        &mut self,
        epoch: u64,
        scored_rows: usize,
        confirmed: bool,
        now: Instant,
    ) -> bool {
        if self.epoch != Some(epoch) {
            *self = Self {
                epoch: Some(epoch),
                ..Self::default()
            };
        }
        let (budget, max) = if confirmed {
            (&mut self.confirmed, SLOT_SCORES_CONFIRMED_MAX)
        } else {
            (&mut self.unconfirmed, SLOT_SCORES_UNCONFIRMED_MAX)
        };
        if scored_rows == 0
            || budget.emitted >= max
            || budget
                .last_emit_at
                .is_some_and(|at| now.saturating_duration_since(at) < SLOT_SCORES_MIN_GAP)
        {
            return false;
        }
        budget.emitted += 1;
        budget.last_emit_at = Some(now);
        true
    }

    /// Lines of this kind emitted in the current session (the line's `emitted` field).
    pub(super) fn emitted(&self, confirmed: bool) -> u32 {
        if confirmed {
            self.confirmed.emitted
        } else {
            self.unconfirmed.emitted
        }
    }
}

/// A row the matcher accepted but the roster did not take from this read (duplicate or
/// conflict: `confirmed[slot]` stayed empty although the merge ran) gets reason 3.
pub(super) fn slot_scores_after_merge(
    mut scores: Vec<crate::scoreboard_reader::SlotScore>,
    merged: bool,
    confirmed: &[Option<String>],
) -> Vec<crate::scoreboard_reader::SlotScore> {
    use crate::scoreboard_reader::SlotScoreReason;
    if merged {
        for (slot, score) in scores.iter_mut().enumerate() {
            if score.reason == SlotScoreReason::ReadOk
                && confirmed.get(slot).is_none_or(Option::is_none)
            {
                score.reason = SlotScoreReason::RosterRejected;
            }
        }
    }
    scores
}

/// One row the matcher accepted (score and margin passed) that the roster refused because the
/// slot already holds a different hero (the hold rule's conflict, a case of reason 3). Hero ids
/// are game facts; no pixels.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RosterConflict {
    pub(super) row: usize,
    pub(super) held_hero_id: String,
    pub(super) read_hero_id: String,
    pub(super) best: f32,
    pub(super) margin: f32,
}

/// The conflicts of one merged read: rows coded `RosterRejected` whose slot holds a hero other
/// than the one read. Duplicates (the slot is empty but the hero is held or read elsewhere) are
/// not conflicts. `held` is the roster after the merge (a conflict never changes it).
pub(super) fn roster_conflicts(
    scores: &[crate::scoreboard_reader::SlotScore],
    readings: &[Option<crate::scoreboard_reader::ScoreboardHero>],
    held: &[Option<&str>],
) -> Vec<RosterConflict> {
    use crate::scoreboard_reader::SlotScoreReason;
    scores
        .iter()
        .enumerate()
        .filter(|(_, score)| score.reason == SlotScoreReason::RosterRejected)
        .filter_map(|(row, score)| {
            let read = readings.get(row)?.as_ref()?;
            let held = (*held.get(row)?)?;
            (held != read.hero_id).then(|| RosterConflict {
                row,
                held_hero_id: held.to_owned(),
                read_hero_id: read.hero_id.clone(),
                best: score.best.unwrap_or(read.confidence),
                margin: score.margin.unwrap_or(0.0),
            })
        })
        .collect()
}

/// Rate limit of the `scoreboard_roster_conflict` event: at most one line per row per
/// `ROSTER_CONFLICT_ROW_GAP` and `ROSTER_CONFLICT_MAX` per session epoch.
#[derive(Debug, Default)]
pub(super) struct RosterConflictLog {
    pub(super) epoch: Option<u64>,
    pub(super) emitted: u32,
    last_by_row: [Option<Instant>; crate::draft_bar::SLOT_COUNT],
}

pub(super) const ROSTER_CONFLICT_ROW_GAP: Duration = Duration::from_secs(30);
pub(super) const ROSTER_CONFLICT_MAX: u32 = 20;

impl RosterConflictLog {
    pub(super) fn admit(&mut self, epoch: u64, row: usize, now: Instant) -> bool {
        if self.epoch != Some(epoch) {
            *self = Self {
                epoch: Some(epoch),
                ..Self::default()
            };
        }
        let Some(last) = self.last_by_row.get_mut(row) else {
            return false;
        };
        if self.emitted >= ROSTER_CONFLICT_MAX
            || last.is_some_and(|at| now.saturating_duration_since(at) < ROSTER_CONFLICT_ROW_GAP)
        {
            return false;
        }
        self.emitted += 1;
        *last = Some(now);
        true
    }
}

/// Rate limit of the `draft_slot_hero_changed` event: at most `SLOT_CHANGE_LOG_MAX` lines per
/// session epoch (a normal draft sets ten slots; replacements are the case to see).
#[derive(Debug, Default)]
pub(super) struct SlotChangeLog {
    pub(super) epoch: Option<u64>,
    pub(super) emitted: u32,
}

pub(super) const SLOT_CHANGE_LOG_MAX: u32 = 60;

impl SlotChangeLog {
    pub(super) fn admit(&mut self, epoch: u64) -> bool {
        if self.epoch != Some(epoch) {
            *self = Self {
                epoch: Some(epoch),
                emitted: 0,
            };
        }
        if self.emitted >= SLOT_CHANGE_LOG_MAX {
            return false;
        }
        self.emitted += 1;
        true
    }
}

/// Count-only roster state after one scoreboard read: no hero ids, names or pixels. Slot masks
/// use bit `n` for roster slot `n` (Radiant 0-4, Dire 5-9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct RosterState {
    pub(super) radiant_known: u8,
    pub(super) dire_known: u8,
    pub(super) unknown_mask: u16,
    pub(super) abstained_mask: u16,
}

impl RosterState {
    pub(super) fn new(
        slots: &[crate::draft_roster::SlotProfile],
        readings: &[Option<crate::scoreboard_reader::ScoreboardHero>],
    ) -> Self {
        let mut state = Self::default();
        // A hero held in two or more slots counts as unknown (owner 2026-12-11).
        let heroes = crate::draft_roster::output_heroes(slots);
        for (slot, hero) in heroes.iter().enumerate().take(crate::draft_bar::SLOT_COUNT) {
            if hero.is_some() {
                if slot < 5 {
                    state.radiant_known += 1;
                } else {
                    state.dire_known += 1;
                }
            } else {
                state.unknown_mask |= 1 << slot;
            }
        }
        for (slot, reading) in readings
            .iter()
            .enumerate()
            .take(crate::draft_bar::SLOT_COUNT)
        {
            if reading.is_none() {
                state.abstained_mask |= 1 << slot;
            }
        }
        state
    }

    /// Known heroes on the side that is not `own_side` ("radiant" | "dire").
    pub(super) fn enemy_known(&self, own_side: &str) -> Option<u8> {
        match own_side {
            "radiant" => Some(self.dire_known),
            "dire" => Some(self.radiant_known),
            _ => None,
        }
    }
}

impl FalseOpenSuspectLog {
    pub(super) fn bind(&mut self, epoch: u64) {
        if self.epoch != Some(epoch) {
            *self = Self {
                epoch: Some(epoch),
                ..Self::default()
            };
        }
    }

    pub(super) fn opened(&mut self, now: Instant) {
        self.previous_opening_at = self.current_opening_at.replace(now);
    }

    /// Whether to emit for `opening` now; counts a suppressed one. Marks the opening handled.
    pub(super) fn admit(&mut self, opening: u64, now: Instant) -> bool {
        if self.handled_opening == Some(opening) {
            return false;
        }
        self.handled_opening = Some(opening);
        let spaced = self
            .last_emit_at
            .is_none_or(|at| now.saturating_duration_since(at) >= FALSE_OPEN_SUSPECT_MIN_GAP);
        if !spaced || self.emitted >= FALSE_OPEN_SUSPECT_MAX {
            self.suppressed = self.suppressed.saturating_add(1);
            return false;
        }
        self.emitted += 1;
        self.last_emit_at = Some(now);
        true
    }
}

pub(super) fn join_csv(values: &[i64]) -> String {
    values
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Numbers-only fields of one `scoreboard_false_open_suspect` event (no pixels, ids or names).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FalseOpenSuspect {
    pub(super) opening: u64,
    pub(super) opening_age_ms: i64,
    pub(super) since_previous_opening_ms: i64,
    pub(super) reads_in_opening: u32,
    pub(super) hero_rows: usize,
    pub(super) rows_pass: usize,
    pub(super) rows_clear: usize,
    /// Per row 0-9: gap-strip luminance mean (rounded), -1 when masked.
    pub(super) row_mean: Vec<i64>,
    /// Per row 0-9: gap-strip luminance standard deviation x10 (rounded), -1 when masked.
    pub(super) row_sd_x10: Vec<i64>,
    /// Per row 0-9: `pass`, `fail_mean`, `fail_sd`, `fail_mean_sd` or `masked`.
    pub(super) row_rule: Vec<&'static str>,
}

impl FalseOpenSuspect {
    pub(super) fn new(
        stats: &[crate::scoreboard_reader::PanelRowStat; SLOT_COUNT],
        opening: u64,
        hero_rows: usize,
        reads_in_opening: u32,
        opening_age: Duration,
        since_previous_opening: Option<Duration>,
    ) -> Self {
        let ms = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
        Self {
            opening,
            opening_age_ms: ms(opening_age),
            since_previous_opening_ms: since_previous_opening.map_or(-1, ms),
            reads_in_opening,
            hero_rows,
            rows_pass: stats.iter().filter(|row| row.passes()).count(),
            rows_clear: stats.iter().filter(|row| row.mean_sd.is_some()).count(),
            row_mean: stats
                .iter()
                .map(|row| row.mean_sd.map_or(-1, |(mean, _)| mean.round() as i64))
                .collect(),
            row_sd_x10: stats
                .iter()
                .map(|row| row.mean_sd.map_or(-1, |(_, sd)| (sd * 10.0).round() as i64))
                .collect(),
            row_rule: stats.iter().map(|row| row.rule()).collect(),
        }
    }
}

/// Panel-check strip numbers of one read as comma strings for `scoreboard_slot_scores` (the
/// logger drops arrays): per row 0-9 the rounded mean and SD x10, -1 when masked. Log-only.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PanelStripCsv {
    pub(super) mean: String,
    pub(super) sd_x10: String,
}

impl PanelStripCsv {
    pub(super) fn new(stats: &[crate::scoreboard_reader::PanelRowStat; SLOT_COUNT]) -> Self {
        let suspect = FalseOpenSuspect::new(stats, 0, 0, 0, Duration::ZERO, None);
        Self {
            mean: join_csv(&suspect.row_mean),
            sd_x10: join_csv(&suspect.row_sd_x10),
        }
    }
}

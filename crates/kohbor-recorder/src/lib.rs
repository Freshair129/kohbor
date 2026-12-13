//! Pure planning logic for local highlight clips (OBS-002, OBS-003).
//! S8-2 adds injectable OBS protocol/session guards and recorder health logic.
//!
//! No clock, no I/O, no OBS connection. All times are `u64` milliseconds on one
//! monotonic timeline that the caller supplies.

pub mod obs_guard;
pub mod obs_health;
pub mod obs_protocol;

/// Pre-roll target stated by OBS-003.
pub const PRE_ROLL_MS: u64 = 30_000;
/// Post-roll target stated by OBS-003.
pub const POST_ROLL_MS: u64 = 15_000;

/// Half-open style span `[start_ms, end_ms]`; valid only when `start_ms < end_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
    pub start_ms: u64,
    pub end_ms: u64,
}

impl Interval {
    pub fn len_ms(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms)
    }
    pub fn is_valid(&self) -> bool {
        self.start_ms < self.end_ms
    }
    /// Overlap of two intervals, `None` when they do not overlap by any duration.
    pub fn intersect(&self, other: &Interval) -> Option<Interval> {
        let start_ms = self.start_ms.max(other.start_ms);
        let end_ms = self.end_ms.min(other.end_ms);
        (start_ms < end_ms).then_some(Interval { start_ms, end_ms })
    }
}

/// The interval a clip asks for, plus when the save may first be issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipWindow {
    pub event_at_ms: u64,
    pub requested: Interval,
    /// Earliest instant the post-roll exists (`event + 15 s`). Any extra margin is
    /// an open question (NOTES.md) and is not added here.
    pub earliest_save_at_ms: u64,
}

/// `event - 30 s .. event + 15 s`. A start before timeline zero clamps to zero.
pub fn plan_window(event_at_ms: u64) -> ClipWindow {
    let end_ms = event_at_ms.saturating_add(POST_ROLL_MS);
    ClipWindow {
        event_at_ms,
        requested: Interval {
            start_ms: event_at_ms.saturating_sub(PRE_ROLL_MS),
            end_ms,
        },
        earliest_save_at_ms: end_ms,
    }
}

/// Reason a covered clip is partial. Each is derived from measured numbers only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartialReason {
    /// Saved interval starts after the requested start.
    BufferShortPre,
    /// Saved interval ends before the requested end.
    BufferShortPost,
}

/// Why no usable clip exists. A timeout is never a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSavedReason {
    SaveTimedOut,
    SaveFailed,
    /// The save finished but no actual interval was measured: coverage is unknown.
    Unmeasured,
    /// The measured interval is empty or reversed.
    InvalidMeasurement,
    /// The measured interval shares no duration with the requested one.
    NoOverlap,
}

/// What the recorder side reports after a save attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Save finished; `measured` is the interval derived from actual timestamps and
    /// the saved file's measured duration, or `None` when it was not measured.
    Saved {
        measured: Option<Interval>,
    },
    TimedOut,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Coverage {
    /// The measured interval contains the whole requested interval.
    /// `exact_trim` is true only when the saved interval equals the requested one;
    /// a wider save (for example the whole buffer) is reported as `exact_trim: false`.
    Full {
        saved: Interval,
        exact_trim: bool,
    },
    Partial {
        covered: Interval,
        covered_ms: u64,
        requested_ms: u64,
        reasons: Vec<PartialReason>,
    },
    NotSaved(NotSavedReason),
}

/// Coverage from actual timestamps: intersection of the requested interval with the
/// measured saved interval. Never `Full` unless the measurement proves it.
pub fn compute_coverage(requested: Interval, outcome: SaveOutcome) -> Coverage {
    let measured = match outcome {
        SaveOutcome::TimedOut => return Coverage::NotSaved(NotSavedReason::SaveTimedOut),
        SaveOutcome::Failed => return Coverage::NotSaved(NotSavedReason::SaveFailed),
        SaveOutcome::Saved { measured: None } => {
            return Coverage::NotSaved(NotSavedReason::Unmeasured)
        }
        SaveOutcome::Saved { measured: Some(m) } => m,
    };
    if !measured.is_valid() || !requested.is_valid() {
        return Coverage::NotSaved(NotSavedReason::InvalidMeasurement);
    }
    let Some(covered) = requested.intersect(&measured) else {
        return Coverage::NotSaved(NotSavedReason::NoOverlap);
    };
    let mut reasons = Vec::new();
    if measured.start_ms > requested.start_ms {
        reasons.push(PartialReason::BufferShortPre);
    }
    if measured.end_ms < requested.end_ms {
        reasons.push(PartialReason::BufferShortPost);
    }
    if reasons.is_empty() {
        Coverage::Full {
            saved: measured,
            exact_trim: measured == requested,
        }
    } else {
        Coverage::Partial {
            covered,
            covered_ms: covered.len_ms(),
            requested_ms: requested.len_ms(),
            reasons,
        }
    }
}

/// The live session an event must belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionContext {
    pub epoch: u64,
    pub owner: String,
}

/// An event as seen after admission. It deliberately carries no "voiced" or
/// "suppressed" field: announcer priority filtering must not influence eligibility
/// (OBS-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateEvent {
    pub event_id: String,
    pub at_ms: u64,
    pub admitted: bool,
    pub session_bound: bool,
    pub session_epoch: u64,
    /// `None` when the owner of the event is unknown.
    pub owner: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    NotAdmitted,
    OutOfSession,
    StaleEpoch,
    FutureEpoch,
    UnknownOwner,
    WrongOwner,
}

/// Admitted, session-bound, current-epoch, owner-correct events only.
pub fn check_eligibility(ctx: &SessionContext, ev: &CandidateEvent) -> Result<(), Rejection> {
    if !ev.admitted {
        return Err(Rejection::NotAdmitted);
    }
    if !ev.session_bound {
        return Err(Rejection::OutOfSession);
    }
    if ev.session_epoch < ctx.epoch {
        return Err(Rejection::StaleEpoch);
    }
    if ev.session_epoch > ctx.epoch {
        return Err(Rejection::FutureEpoch);
    }
    match &ev.owner {
        None => Err(Rejection::UnknownOwner),
        Some(o) if *o != ctx.owner => Err(Rejection::WrongOwner),
        Some(_) => Ok(()),
    }
}

/// Eligibility, then the clip window. No merging: see NOTES.md.
pub fn plan_clip(ctx: &SessionContext, ev: &CandidateEvent) -> Result<ClipWindow, Rejection> {
    check_eligibility(ctx, ev)?;
    Ok(plan_window(ev.at_ms))
}

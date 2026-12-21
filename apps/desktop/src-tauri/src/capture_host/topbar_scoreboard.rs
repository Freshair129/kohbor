//! Top-bar and scoreboard read context, gate and diagnostic types of the capture host. Moved out of `capture_host.rs` unchanged.

use super::*;

#[derive(Clone, Copy)]
pub(super) struct TopbarReadContext {
    pub(super) geometry: crate::topbar_cv::TopbarGeometry,
    pub(super) live_team: crate::hero_stats::counters::Side,
    pub(super) game_clock_s: Option<i32>,
}

pub(super) struct TopbarReadObservation {
    pub(super) context: TopbarReadContext,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) stride: u32,
    pub(super) frame_generation: u64,
    pub(super) observed_at_ms: u64,
    pub(super) session_epoch: u64,
}

/// The top-bar reader is admitted only for the supported output and a fresh Live GSI snapshot
/// from the same session. Its setting and the capture host's pause/invalidation gates are passed
/// explicitly so a caller cannot accidentally widen the read window.
pub(super) fn topbar_read_context(
    output: Option<OutputInfo>,
    snapshot: Option<&GsiSnapshot>,
    session_epoch: u64,
    setting_enabled: bool,
    capture_active: bool,
) -> Option<TopbarReadContext> {
    if !setting_enabled || !capture_active {
        return None;
    }
    let output = output?;
    let snapshot = snapshot?;
    if snapshot.game_phase != Some(GamePhase::Live)
        || !snapshot.in_match
        || snapshot
            .age_ms
            .is_none_or(|age| age > kohbor_gsi::FRESH_MAX_AGE_MS)
        || snapshot.session_epoch != Some(session_epoch)
    {
        return None;
    }
    let live_team = match snapshot.team.as_deref() {
        Some("radiant") => crate::hero_stats::counters::Side::Radiant,
        Some("dire") => crate::hero_stats::counters::Side::Dire,
        _ => return None,
    };
    let scale_percent = if output.dpi == 96 { 100 } else { 0 };
    let geometry =
        crate::topbar_cv::topbar_geometry(output.width, output.height, scale_percent).ok()?;
    Some(TopbarReadContext {
        geometry,
        live_team,
        game_clock_s: snapshot
            .game_clock_s
            .and_then(|seconds| i32::try_from(seconds).ok()),
    })
}

/// One grabbed scoreboard crop's shape and per-row occlusion (the pixels stay in the worker's
/// buffer).
#[derive(Clone, Copy)]
pub(super) struct ScoreboardGrab {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) stride: u32,
    pub(super) occluded_rows: [bool; SLOT_COUNT],
}

/// Pure scoreboard gate: the first failed condition as a fixed, log-safe name, or `None` when the
/// read may proceed: supported output, active capture, Live or Pregame with `in_match`, fresh GSI
/// of `session_epoch` and draft memory bound to the same epoch. It does not stop once the roster
/// is complete (owner clarification 2026-12-09: every opening is read).
pub(super) fn scoreboard_gate_failure(
    output: Option<OutputInfo>,
    snapshot: Option<&GsiSnapshot>,
    session_epoch: u64,
    capture_active: bool,
    memory_epoch: Option<u64>,
) -> Option<&'static str> {
    let Some(snapshot) = snapshot else {
        return Some("no_gsi");
    };
    let Some(output) = output else {
        return Some("output");
    };
    if !crate::scoreboard_reader::output_supported(output.width, output.height, output.dpi) {
        Some("output")
    } else if !capture_active {
        Some("capture_inactive")
    } else if !matches!(
        snapshot.game_phase,
        Some(GamePhase::Live | GamePhase::Pregame)
    ) {
        Some("phase")
    } else if !snapshot.in_match {
        Some("in_match")
    } else if snapshot
        .age_ms
        .is_none_or(|age| age > kohbor_gsi::FRESH_MAX_AGE_MS)
    {
        Some("gsi_stale")
    } else if snapshot.session_epoch != Some(session_epoch) {
        Some("epoch")
    } else if memory_epoch != Some(session_epoch) {
        Some("memory_epoch")
    } else {
        None
    }
}

/// Per-interval counts of the scoreboard sampler (see `log_scoreboard_diag`).
#[derive(Debug, Default)]
pub(super) struct ScoreboardDiag {
    pub(super) window_started: Option<Instant>,
    /// The sampler was evaluated in the current cycle.
    pub(super) evaluated: bool,
    pub(super) samples_attempted: u64,
    pub(super) samples_due: u64,
    pub(super) samples_taken: u64,
    pub(super) skipped: Vec<(&'static str, u64)>,
    pub(super) last_sample_rows_clear: Option<usize>,
    /// Samples the coarse panel rule would have opened but the stricter flat-dark clause
    /// rejected (`scoreboard_reader::PanelCheck::rejected_by_flat_clause`). Log-only.
    pub(super) panel_flat_rejects: u64,
    /// Samples where a read was due but the frame failed the panel check, so it was not read
    /// (`scoreboard_reader::SampleRead::SkippedFrameClosed`). Log-only.
    pub(super) reads_skipped_frame_closed: u64,
}

impl ScoreboardDiag {
    pub(super) fn skip(&mut self, reason: &'static str) {
        match self.skipped.iter_mut().find(|(name, _)| *name == reason) {
            Some((_, count)) => *count += 1,
            None => self.skipped.push((reason, 1)),
        }
    }
}

pub(super) const SCOREBOARD_DIAG_INTERVAL: Duration = Duration::from_secs(5);

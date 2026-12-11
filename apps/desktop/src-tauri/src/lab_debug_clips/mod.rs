//! Lab debug clips, phase A (LAB-002, DEC-LAB-DEBUG-CLIPS; design
//! `kohbor-coord/reports/2026-12-11-lab-debug-clip-design.md`). Owner decision in chat 2026-12-11.
//!
//! When a scoreboard read looks wrong, save the last scoreboard crops the reader saw, next to the
//! log line that reported it, so the owner can see the frame. Compiled only with feature `lab`;
//! at run time it starts only when BOTH `KOHBOR_LAB=1` and `KOHBOR_LAB_DEBUG_CLIPS=1` are set at
//! launch. Off = no service, no thread, no memory, no files: every capture-thread hook is one
//! `OnceLock::get()` returning `None`.
//!
//! Capture thread: one allocation + memcpy of the 620 x 730 BGRA scoreboard crop per scoreboard
//! sample (about 3 Hz, only while the scoreboard gate holds, i.e. in a match) into a ring of the
//! last [`RING_FRAMES`]. A trigger copies the ring's `Arc`s (no pixel copy) and takes
//! [`POST_FRAMES`] more samples. Encoding and every file operation run on one background worker;
//! the capture thread never blocks on it (`try_send`, one clip in flight).
//!
//! Privacy: the crops are UNREDACTED and contain other players' names and avatars and whatever
//! else was on screen over x 80-700, y 90-820 (Kohbor overlays included). They stay in
//! `<app-data>/lab/lab-debug-clips/`, are never uploaded and never logged; log lines carry numbers
//! and the clip folder name only (no path). The owner deletes clips with Explorer. Clips are
//! diagnostic material, never acceptance evidence. At the total cap saving STOPS; nothing is
//! deleted automatically (LAB-001 precedent), except this feature's own unfinished `.partial`
//! folders at start.

use crate::draft_bar::SLOT_COUNT;
use crate::scoreboard_reader::{EdgeEvent, PanelCheck, PanelRowStat, ScoreboardFrame};
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Second launch switch (the first is `KOHBOR_LAB=1`). Read only in this module.
pub(crate) const ENV_SWITCH: &str = "KOHBOR_LAB_DEBUG_CLIPS";
/// Folder under `<app-data>/lab/`, sibling of `minimap-recordings`.
pub(crate) const FOLDER: &str = "lab-debug-clips";

/// Pre-trigger frames: 8 x 300 ms = 2.4 s covers the 2-sample opening edge, the +1 s refresh read
/// and margin (`scoreboard_reader::SAMPLE_INTERVAL`, `REFRESH_AFTER_OPEN`).
pub(crate) const RING_FRAMES: usize = 8;
/// Post-trigger frames: shows whether the panel stayed or was a transient.
pub(crate) const POST_FRAMES: usize = 2;
pub(crate) const FRAMES_PER_CLIP: usize = RING_FRAMES + POST_FRAMES;
/// A clip is written with fewer post frames when none arrive within this time.
const POST_TIMEOUT: Duration = Duration::from_millis(1500);
/// Ring frames older than this at trigger time are left out (the gate may have suspended).
const MAX_FRAME_AGE: Duration = Duration::from_secs(5);
pub(crate) const CLIPS_PER_SESSION: u32 = 20;
/// Automatic triggers at least this far apart (any kind).
pub(crate) const AUTO_TRIGGER_SPACING: Duration = Duration::from_secs(10);
/// `flat_reject_near` triggers at least this far apart.
pub(crate) const FLAT_NEAR_SPACING: Duration = Duration::from_secs(30);
/// Total bytes of the clip folder. At the cap saving STOPS (owner decision in chat 2026-12-11).
pub(crate) const TOTAL_CAP_BYTES: u64 = 1_000_000_000;
/// Upper bound of one `clip.json`, used in the pre-write cap check.
const SIDECAR_BOUND_BYTES: u64 = 64 * 1024;
/// The cached folder total is rescanned after this many saved clips.
const RESCAN_EVERY_CLIPS: u32 = 20;
/// One clip in flight: the worker queue holds at most one job.
const QUEUE_CAPACITY: usize = 1;
/// Worker poll period for a clip whose post frames never arrived.
const WORKER_POLL: Duration = Duration::from_millis(250);
/// Mirror of the private `scoreboard_reader::PANEL_FLAT_MIN_ROWS` (7, owner-approved 2026-12-11).
/// `flat_reject_near` fires when the stricter clause saw 5 or 6 flat dark rows, i.e. 1-2 short.
const PANEL_FLAT_MIN_ROWS: usize = 7;
/// Supported output of the scoreboard gate (1920x1080 at 100 %): a gate condition, not a
/// measurement of the clip.
const SUPPORTED_SCALE_PERCENT: u32 = 100;
const SCHEMA_VERSION: u32 = 1;

/// Both launch switches are `1`.
pub(crate) fn gate_enabled(lab: Option<&str>, clips: Option<&str>) -> bool {
    lab == Some("1") && clips == Some("1")
}

/// `KOHBOR_LAB=1` and `KOHBOR_LAB_DEBUG_CLIPS=1` at launch.
pub(crate) fn requested() -> bool {
    gate_enabled(
        std::env::var("KOHBOR_LAB").ok().as_deref(),
        std::env::var(ENV_SWITCH).ok().as_deref(),
    )
}

// -------------------------------------------------------------------------------------------
// Triggers
// -------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TriggerKind {
    /// T1: `scoreboard_false_open_suspect` (panel check passed, read found no portrait).
    FalseOpenSuspect,
    /// T2: `scoreboard_slot_scores` with `confirmed = 0`.
    UnconfirmedRead,
    /// T3: `scoreboard_roster_state` with `abstained_slots_mask != 0`.
    AbstainedRows,
    /// T4: the stricter panel clause rejected a coarse pass with 5 or 6 flat dark rows (no
    /// per-sample log line; aggregate `panel_flat_rejects` in `scoreboard_diag`).
    FlatRejectNear,
}

impl TriggerKind {
    const ALL: [Self; 4] = [
        Self::FalseOpenSuspect,
        Self::UnconfirmedRead,
        Self::AbstainedRows,
        Self::FlatRejectNear,
    ];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::FalseOpenSuspect => "false_open_suspect",
            Self::UnconfirmedRead => "unconfirmed_read",
            Self::AbstainedRows => "abstained_rows",
            Self::FlatRejectNear => "flat_reject_near",
        }
    }

    /// The log event this clip maps to.
    pub(crate) fn log_event(self) -> &'static str {
        match self {
            Self::FalseOpenSuspect => "scoreboard_false_open_suspect",
            Self::UnconfirmedRead => "scoreboard_slot_scores",
            Self::AbstainedRows => "scoreboard_roster_state",
            Self::FlatRejectNear => "scoreboard_diag",
        }
    }

    pub(crate) fn kind_cap(self) -> u32 {
        match self {
            Self::FalseOpenSuspect | Self::UnconfirmedRead => 6,
            Self::AbstainedRows | Self::FlatRejectNear => 4,
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }
}

/// What fired, with the cross-reference to its log line. `-1` = unknown, as the scoreboard log
/// lines write `game_clock_s`, so a log value and a `clip.json` value compare equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Trigger {
    pub(crate) kind: TriggerKind,
    /// The trigger line's own counter (`suspects_emitted` / `emitted`), -1 when it has none.
    pub(crate) log_emitted: i64,
    /// `opening` of the trigger line, -1 when it has none.
    pub(crate) opening: i64,
    pub(crate) game_clock_s: i64,
}

impl Trigger {
    pub(crate) fn false_open_suspect(
        emitted: u32,
        opening: u64,
        game_clock_s: Option<i64>,
    ) -> Self {
        Self::new(
            TriggerKind::FalseOpenSuspect,
            Some(emitted),
            Some(opening),
            game_clock_s,
        )
    }

    pub(crate) fn unconfirmed_read(emitted: u32, opening: u64, game_clock_s: Option<i64>) -> Self {
        Self::new(
            TriggerKind::UnconfirmedRead,
            Some(emitted),
            Some(opening),
            game_clock_s,
        )
    }

    pub(crate) fn abstained_rows(emitted: u32, opening: u64, game_clock_s: Option<i64>) -> Self {
        Self::new(
            TriggerKind::AbstainedRows,
            Some(emitted),
            Some(opening),
            game_clock_s,
        )
    }

    /// `game_clock_s` as recorded in the frame (-1 = unknown).
    fn flat_reject_near(game_clock_s: i64) -> Self {
        Self::new(
            TriggerKind::FlatRejectNear,
            None,
            None,
            (game_clock_s >= 0).then_some(game_clock_s),
        )
    }

    fn new(
        kind: TriggerKind,
        emitted: Option<u32>,
        opening: Option<u64>,
        game_clock_s: Option<i64>,
    ) -> Self {
        Self {
            kind,
            log_emitted: emitted.map_or(-1, i64::from),
            opening: opening.map_or(-1, |value| i64::try_from(value).unwrap_or(i64::MAX)),
            game_clock_s: game_clock_s.unwrap_or(-1),
        }
    }
}

/// T4 predicate: coarse passed, the flat clause failed, with `PANEL_FLAT_MIN_ROWS - 2` or `- 1`
/// flat dark rows.
pub(crate) fn flat_reject_near(fresh_epoch: bool, check: PanelCheck, flat_rows: usize) -> bool {
    fresh_epoch
        && check.rejected_by_flat_clause()
        && (PANEL_FLAT_MIN_ROWS - 2..PANEL_FLAT_MIN_ROWS).contains(&flat_rows)
}

// -------------------------------------------------------------------------------------------
// Frames and capture-side state
// -------------------------------------------------------------------------------------------

/// Numbers recorded with each frame (no pixels, no text).
#[derive(Clone, Debug, PartialEq)]
struct FrameMeta {
    at: Instant,
    game_clock_s: i64,
    edge_event: &'static str,
    read_due: bool,
    coarse: bool,
    flat: bool,
    rows_pass: u8,
    flat_rows: u8,
    /// Gap-strip mean per row (rounded), -1 when masked; same integers the scoreboard lines log.
    row_mean: [i64; SLOT_COUNT],
    /// Gap-strip SD x10 per row (rounded), -1 when masked.
    row_sd_x10: [i64; SLOT_COUNT],
    /// Bit n = row n was occluded for the read (the pixels still show the covering window).
    occluded_rows_mask: u16,
}

struct ClipFrame {
    pixels: Arc<[u8]>,
    width: u32,
    height: u32,
    stride: u32,
    meta: FrameMeta,
}

fn edge_code(event: EdgeEvent) -> &'static str {
    match event {
        EdgeEvent::None => "none",
        EdgeEvent::Opened => "opened",
        EdgeEvent::Closed => "closed",
    }
}

type RowValues = [i64; SLOT_COUNT];

fn row_numbers(stats: Option<&[PanelRowStat; SLOT_COUNT]>) -> (u8, u8, RowValues, RowValues) {
    let Some(stats) = stats else {
        return (0, 0, [-1; SLOT_COUNT], [-1; SLOT_COUNT]);
    };
    let rows_pass = stats.iter().filter(|row| row.passes()).count() as u8;
    let flat_rows = stats.iter().filter(|row| row.flat_dark()).count() as u8;
    let mean = std::array::from_fn(|row| {
        stats[row]
            .mean_sd
            .map_or(-1, |(mean, _)| mean.round() as i64)
    });
    let sd = std::array::from_fn(|row| {
        stats[row]
            .mean_sd
            .map_or(-1, |(_, sd)| (sd * 10.0).round() as i64)
    });
    (rows_pass, flat_rows, mean, sd)
}

/// Why a trigger did not produce a clip. One info line per reason per session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SkipReason {
    Busy,
    SessionCap,
    KindCap,
    Spacing,
    Stopped,
}

impl SkipReason {
    const ALL: [Self; 5] = [
        Self::Busy,
        Self::SessionCap,
        Self::KindCap,
        Self::Spacing,
        Self::Stopped,
    ];

    fn code(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::SessionCap => "session_cap",
            Self::KindCap => "kind_cap",
            Self::Spacing => "spacing",
            Self::Stopped => "stopped",
        }
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|reason| *reason == self)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TriggerOutcome {
    Accepted,
    Skipped(SkipReason),
    /// Not this session, or no frame in the ring.
    Ignored,
}

struct PendingClip {
    job: ClipJob,
    deadline: Instant,
}

/// A clip handed to the worker.
struct ClipJob {
    clip_id: String,
    session_epoch: u64,
    trigger: Trigger,
    triggered_at: Instant,
    at_unix_ms: u64,
    frames: Vec<Arc<ClipFrame>>,
    post_frames: usize,
}

impl ClipJob {
    fn post_frames_missing(&self) -> usize {
        POST_FRAMES.saturating_sub(self.post_frames)
    }
}

#[derive(Default)]
struct Session {
    clips: u32,
    per_kind: [u32; 4],
    last_auto: Option<Instant>,
    last_flat_near: Option<Instant>,
    skipped: [u64; 5],
    skip_logged: [bool; 5],
    /// Set by the worker: `cap_reached` or a write error code. No more clips this session.
    stopped: Option<String>,
}

#[derive(Default)]
struct CaptureState {
    epoch: Option<u64>,
    ring: VecDeque<Arc<ClipFrame>>,
    pending: Option<PendingClip>,
    /// A clip is pending post frames, queued or being written.
    busy: bool,
    session: Session,
}

/// Capture-side logic, independent of threads and the clock so tests drive it directly. The
/// mutex is held only for ring push/clone and counters, never across encoding or I/O.
#[derive(Default)]
struct Core {
    state: Mutex<CaptureState>,
}

impl Core {
    fn lock(&self) -> MutexGuard<'_, CaptureState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn bind(state: &mut CaptureState, session_epoch: u64) {
        if state.epoch != Some(session_epoch) {
            state.epoch = Some(session_epoch);
            state.ring.clear();
            if state.pending.take().is_some() {
                state.busy = false;
            }
            state.session = Session::default();
        }
    }

    /// One scoreboard sample (capture thread). Returns a finished clip to hand to the worker.
    fn sample(
        &self,
        frame: ClipFrame,
        check: PanelCheck,
        fresh_epoch: bool,
        session_epoch: u64,
        now: Instant,
    ) -> Option<ClipJob> {
        let flat_rows = usize::from(frame.meta.flat_rows);
        let game_clock_s = frame.meta.game_clock_s;
        let frame = Arc::new(frame);
        let mut finished = None;
        {
            let mut state = self.lock();
            Self::bind(&mut state, session_epoch);
            if state.ring.len() == RING_FRAMES {
                state.ring.pop_front();
            }
            state.ring.push_back(Arc::clone(&frame));
            if let Some(pending) = state.pending.as_mut() {
                if now >= pending.deadline {
                    finished = state.pending.take().map(|pending| pending.job);
                } else {
                    pending.job.frames.push(Arc::clone(&frame));
                    pending.job.post_frames += 1;
                    if pending.job.post_frames >= POST_FRAMES {
                        finished = state.pending.take().map(|pending| pending.job);
                    }
                }
            }
        }
        if flat_reject_near(fresh_epoch, check, flat_rows) {
            // The current sample is the trigger frame; post frames follow. While another clip is
            // pending or being written this is skipped as `busy`.
            self.trigger(Trigger::flat_reject_near(game_clock_s), session_epoch, now);
        }
        finished
    }

    fn trigger(&self, trigger: Trigger, session_epoch: u64, now: Instant) -> TriggerOutcome {
        let mut state = self.lock();
        if state.epoch != Some(session_epoch) {
            return TriggerOutcome::Ignored;
        }
        let kind = trigger.kind;
        let reason = if state.session.stopped.is_some() {
            Some(SkipReason::Stopped)
        } else if state.busy {
            Some(SkipReason::Busy)
        } else if state.session.clips >= CLIPS_PER_SESSION {
            Some(SkipReason::SessionCap)
        } else if state.session.per_kind[kind.index()] >= kind.kind_cap() {
            Some(SkipReason::KindCap)
        } else if state
            .session
            .last_auto
            .is_some_and(|at| now.saturating_duration_since(at) < AUTO_TRIGGER_SPACING)
            || (kind == TriggerKind::FlatRejectNear
                && state
                    .session
                    .last_flat_near
                    .is_some_and(|at| now.saturating_duration_since(at) < FLAT_NEAR_SPACING))
        {
            Some(SkipReason::Spacing)
        } else {
            None
        };
        if let Some(reason) = reason {
            let index = reason.index();
            state.session.skipped[index] += 1;
            let first = !state.session.skip_logged[index];
            state.session.skip_logged[index] = true;
            let skipped = state.session.skipped[index];
            drop(state);
            if first {
                log_skipped(reason, kind, session_epoch, skipped);
            }
            return TriggerOutcome::Skipped(reason);
        }
        let frames: Vec<Arc<ClipFrame>> = state
            .ring
            .iter()
            .filter(|frame| now.saturating_duration_since(frame.meta.at) <= MAX_FRAME_AGE)
            .cloned()
            .collect();
        if frames.is_empty() {
            return TriggerOutcome::Ignored;
        }
        state.session.clips += 1;
        state.session.per_kind[kind.index()] += 1;
        state.session.last_auto = Some(now);
        if kind == TriggerKind::FlatRejectNear {
            state.session.last_flat_near = Some(now);
        }
        state.busy = true;
        let clip_id = format!("{session_epoch}-{}", state.session.clips);
        state.pending = Some(PendingClip {
            job: ClipJob {
                clip_id,
                session_epoch,
                trigger,
                triggered_at: now,
                at_unix_ms: unix_time_ms(),
                frames,
                post_frames: 0,
            },
            deadline: now + POST_TIMEOUT,
        });
        TriggerOutcome::Accepted
    }

    /// Worker side: a pending clip whose post frames did not arrive in time.
    fn take_expired(&self, now: Instant) -> Option<ClipJob> {
        let mut state = self.lock();
        if state
            .pending
            .as_ref()
            .is_some_and(|pending| now >= pending.deadline)
        {
            return state.pending.take().map(|pending| pending.job);
        }
        None
    }

    /// Worker side: the clip is done (saved, failed or dropped).
    fn finished(&self, session_epoch: u64, stop: Option<String>) {
        let mut state = self.lock();
        if state.epoch == Some(session_epoch) {
            if let Some(code) = stop {
                state.session.stopped = Some(code);
            }
        }
        if state.pending.is_none() {
            state.busy = false;
        }
    }

    /// Hand a finished clip to the worker without waiting. A full queue drops it (counted).
    fn dispatch(&self, sender: &SyncSender<ClipJob>, job: ClipJob) -> bool {
        let session_epoch = job.session_epoch;
        let kind = job.trigger.kind;
        match sender.try_send(job) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                let mut state = self.lock();
                let index = SkipReason::Busy.index();
                state.session.skipped[index] += 1;
                let first = !state.session.skip_logged[index];
                state.session.skip_logged[index] = true;
                let skipped = state.session.skipped[index];
                if state.pending.is_none() {
                    state.busy = false;
                }
                drop(state);
                if first {
                    log_skipped(SkipReason::Busy, kind, session_epoch, skipped);
                }
                false
            }
        }
    }

    #[cfg(test)]
    fn ring_len(&self) -> usize {
        self.lock().ring.len()
    }

    #[cfg(test)]
    fn skipped(&self, reason: SkipReason) -> u64 {
        self.lock().session.skipped[reason.index()]
    }
}

fn log_skipped(reason: SkipReason, kind: TriggerKind, session_epoch: u64, skipped: u64) {
    crate::log_info!(
        "lab",
        "lab_debug_clip_skipped",
        "lab debug clip trigger skipped (first of this reason in the session)",
        reason = reason.code(),
        trigger = kind.code(),
        session_epoch = session_epoch,
        skipped = skipped
    );
}

// -------------------------------------------------------------------------------------------
// Writer (worker thread only)
// -------------------------------------------------------------------------------------------

/// A clip on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SavedClip {
    /// Folder name only, e.g. `clip_0007` (never a path).
    folder: String,
    bytes: u64,
    frames: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum WriteOutcome {
    Saved(SavedClip),
    CapReached,
}

struct ClipWriter {
    root: PathBuf,
    cap_bytes: u64,
    total_bytes: Option<u64>,
    clips_since_scan: u32,
    last_epoch: Option<u64>,
    next_number: u32,
}

fn clip_number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("clip_")?;
    let digits = digits.strip_suffix(".partial").unwrap_or(digits);
    (digits.len() >= 4 && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

fn folder_for(number: u32) -> String {
    format!("clip_{number:04}")
}

impl ClipWriter {
    fn new(root: PathBuf, cap_bytes: u64) -> Self {
        Self {
            root,
            cap_bytes,
            total_bytes: None,
            clips_since_scan: 0,
            last_epoch: None,
            next_number: 1,
        }
    }

    /// Create the root (refusing a link or a file there), drop this feature's stale `.partial`
    /// folders and find the next clip number. Never touches anything else.
    fn prepare(&mut self) -> Result<(), String> {
        if !super::minimap_recorder::safe_directory_if_present(&self.root)
            .map_err(|_| "LAB_DEBUG_CLIP_PATH_INVALID".to_owned())?
        {
            fs::create_dir_all(&self.root).map_err(|_| "LAB_DEBUG_CLIP_WRITE_FAILED".to_owned())?;
        }
        if !super::minimap_recorder::safe_directory(&self.root) {
            return Err("LAB_DEBUG_CLIP_PATH_INVALID".to_owned());
        }
        let entries =
            fs::read_dir(&self.root).map_err(|_| "LAB_DEBUG_CLIP_READ_FAILED".to_owned())?;
        let mut highest = 0;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(number) = clip_number(&name) else {
                continue;
            };
            highest = highest.max(number);
            if name.ends_with(".partial") && super::minimap_recorder::safe_directory(&entry.path())
            {
                remove_own_partial(&entry.path());
            }
        }
        self.next_number = highest.saturating_add(1).max(self.next_number);
        Ok(())
    }

    fn total(&mut self, epoch: u64) -> Result<u64, String> {
        if self.last_epoch != Some(epoch) || self.clips_since_scan >= RESCAN_EVERY_CLIPS {
            self.total_bytes = None;
            self.last_epoch = Some(epoch);
        }
        if let Some(total) = self.total_bytes {
            return Ok(total);
        }
        let total = super::minimap_recorder::directory_bytes(&self.root)
            .map_err(|_| "LAB_DEBUG_CLIP_READ_FAILED".to_owned())?;
        self.total_bytes = Some(total);
        self.clips_since_scan = 0;
        Ok(total)
    }

    /// Bound of the bytes one clip can take: filter-0 PNG rows plus zlib/PNG overhead, and the
    /// sidecar. Checked BEFORE writing so the folder never exceeds the cap.
    fn bound(job: &ClipJob) -> u64 {
        job.frames
            .iter()
            .map(|frame| {
                let raw = u64::from(frame.height) * (u64::from(frame.width) * 4 + 1);
                raw + raw / 1000 + 1024
            })
            .sum::<u64>()
            + SIDECAR_BOUND_BYTES
    }

    fn write(&mut self, job: &ClipJob) -> Result<WriteOutcome, String> {
        let total = self.total(job.session_epoch)?;
        if total.saturating_add(Self::bound(job)) > self.cap_bytes {
            return Ok(WriteOutcome::CapReached);
        }
        let (folder, partial) = loop {
            let folder = folder_for(self.next_number);
            self.next_number = self.next_number.saturating_add(1);
            let partial = self.root.join(format!("{folder}.partial"));
            if fs::symlink_metadata(self.root.join(&folder)).is_err()
                && fs::symlink_metadata(&partial).is_err()
            {
                break (folder, partial);
            }
        };
        fs::create_dir(&partial).map_err(|_| "LAB_DEBUG_CLIP_WRITE_FAILED".to_owned())?;
        match write_clip_files(&partial, &folder, job) {
            Ok(bytes) => {
                if fs::rename(&partial, self.root.join(&folder)).is_err() {
                    remove_own_partial(&partial);
                    return Err("LAB_DEBUG_CLIP_WRITE_FAILED".to_owned());
                }
                self.total_bytes = Some(total.saturating_add(bytes));
                self.clips_since_scan += 1;
                Ok(WriteOutcome::Saved(SavedClip {
                    folder,
                    bytes,
                    frames: job.frames.len(),
                }))
            }
            Err(code) => {
                remove_own_partial(&partial);
                Err(code)
            }
        }
    }
}

/// Remove one of this feature's `.partial` folders: regular files directly inside it, then the
/// folder. A link or a subfolder inside is left alone (the folder then stays).
fn remove_own_partial(path: &Path) {
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            if fs::symlink_metadata(entry.path()).is_ok_and(|meta| meta.file_type().is_file()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let _ = fs::remove_dir(path);
}

fn frame_file(index: usize) -> String {
    format!("sb_{index:02}.png")
}

fn write_clip_files(dir: &Path, folder: &str, job: &ClipJob) -> Result<u64, String> {
    let mut bytes = 0_u64;
    for (index, frame) in job.frames.iter().enumerate() {
        let png = super::minimap_recorder::encode_png_bgra(
            frame.width,
            frame.height,
            frame.stride,
            &frame.pixels,
        )
        .map_err(|_| "LAB_DEBUG_CLIP_ENCODE_FAILED".to_owned())?;
        crate::atomic::write(&dir.join(frame_file(index)), &png)
            .map_err(|_| "LAB_DEBUG_CLIP_WRITE_FAILED".to_owned())?;
        bytes += png.len() as u64;
    }
    let sidecar = serde_json::to_vec_pretty(&sidecar(job, folder))
        .map_err(|_| "LAB_DEBUG_CLIP_WRITE_FAILED".to_owned())?;
    crate::atomic::write(&dir.join("clip.json"), &sidecar)
        .map_err(|_| "LAB_DEBUG_CLIP_WRITE_FAILED".to_owned())?;
    Ok(bytes + sidecar.len() as u64)
}

fn signed_ms(from: Instant, to: Instant) -> i64 {
    if to >= from {
        i64::try_from(to.duration_since(from).as_millis()).unwrap_or(i64::MAX)
    } else {
        -i64::try_from(from.duration_since(to).as_millis()).unwrap_or(i64::MAX)
    }
}

/// `clip.json` (schema 1). No player name, account id, match id, OCR text or path.
fn sidecar(job: &ClipJob, folder: &str) -> Value {
    let version = crate::version::AppVersion::current();
    let grab = crate::scoreboard_reader::GRAB_RECT;
    let frames: Vec<Value> = job
        .frames
        .iter()
        .enumerate()
        .map(|(index, frame)| {
            let meta = &frame.meta;
            json!({
                "file": frame_file(index),
                "t_rel_ms": signed_ms(job.triggered_at, meta.at),
                "post_trigger": index >= job.frames.len() - job.post_frames,
                "game_clock_s": meta.game_clock_s,
                "edge_event": meta.edge_event,
                "read_due": meta.read_due,
                "panel": {
                    "coarse": meta.coarse,
                    "flat": meta.flat,
                    "rows_pass": meta.rows_pass,
                    "flat_rows": meta.flat_rows,
                    "row_mean": meta.row_mean,
                    "row_sd_x10": meta.row_sd_x10,
                },
                "occluded_rows_mask": meta.occluded_rows_mask,
                "width": frame.width,
                "height": frame.height,
            })
        })
        .collect();
    json!({
        "schema_version": SCHEMA_VERSION,
        "clip_id": job.clip_id,
        "folder": folder,
        "trigger": {
            "kind": job.trigger.kind.code(),
            "log_event": job.trigger.kind.log_event(),
            "log_emitted": job.trigger.log_emitted,
            "opening": job.trigger.opening,
            "game_clock_s": job.trigger.game_clock_s,
            "at_unix_ms": job.at_unix_ms,
        },
        "unknown_value": -1,
        "session_epoch": job.session_epoch,
        "app_version": version.version,
        "commit": version.git_commit,
        "build": "lab",
        "capture": {
            "supported_output": {
                "width": crate::scoreboard_reader::OUTPUT_WIDTH,
                "height": crate::scoreboard_reader::OUTPUT_HEIGHT,
                "scale_percent": SUPPORTED_SCALE_PERCENT,
                "note": "gate condition of the scoreboard reader, not measured per clip",
            },
            "grab_rect": { "x": grab.x, "y": grab.y, "width": grab.width, "height": grab.height },
            "pixel_format": "BGRA8 captured, PNG RGBA8 stored",
            "overlays_visible_to_capture": !std::env::var("KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE")
                .is_ok_and(|value| value == "1"),
        },
        "frames": frames,
        "post_frames_missing": job.post_frames_missing(),
        "redaction": "none: frames are unredacted",
        "privacy": "contains other players' names and avatars and part of the owner's screen; local only, never uploaded; delete the folder to remove it",
        "evidence": "diagnostic only, not acceptance evidence for any class",
    })
}

/// Fields of the `lab_debug_clip_saved` line: scalars only, no path. `trigger_event`,
/// `emitted`, `opening` and `game_clock_s` equal the trigger line's values and `clip.json`
/// `trigger.*`; `id` equals `clip_id` and `folder` is the folder name under the clip folder.
fn saved_fields(job: &ClipJob, saved: &SavedClip) -> Map<String, Value> {
    Map::from_iter([
        ("id".to_owned(), json!(job.clip_id)),
        ("folder".to_owned(), json!(saved.folder)),
        ("trigger".to_owned(), json!(job.trigger.kind.code())),
        (
            "trigger_event".to_owned(),
            json!(job.trigger.kind.log_event()),
        ),
        ("emitted".to_owned(), json!(job.trigger.log_emitted)),
        ("opening".to_owned(), json!(job.trigger.opening)),
        ("game_clock_s".to_owned(), json!(job.trigger.game_clock_s)),
        ("frames".to_owned(), json!(saved.frames)),
        (
            "post_frames_missing".to_owned(),
            json!(job.post_frames_missing()),
        ),
        ("bytes".to_owned(), json!(saved.bytes)),
    ])
}

fn log_saved(job: &ClipJob, saved: &SavedClip) {
    crate::logging::emit(
        crate::logging::Level::Info,
        "lab",
        "lab_debug_clip_saved",
        "lab debug clip saved",
        saved_fields(job, saved),
    );
}

/// Record the outcome and log it. Stop-at-cap and write failures stop clips for the session.
fn handle_outcome(core: &Core, job: &ClipJob, outcome: Result<WriteOutcome, String>) {
    let stop = match outcome {
        Ok(WriteOutcome::Saved(saved)) => {
            log_saved(job, &saved);
            None
        }
        Ok(WriteOutcome::CapReached) => {
            crate::log_warn!(
                "lab",
                "lab_debug_clip_cap_reached",
                "lab debug clips stopped for this session: folder cap reached; nothing was deleted",
                id = job.clip_id.as_str(),
                session_epoch = job.session_epoch,
                cap_bytes = TOTAL_CAP_BYTES
            );
            Some("cap_reached".to_owned())
        }
        Err(code) => {
            crate::log_warn!(
                "lab",
                "lab_debug_clip_failed",
                "lab debug clip could not be written; clips stopped for this session",
                id = job.clip_id.as_str(),
                code = code.as_str()
            );
            Some(code)
        }
    };
    core.finished(job.session_epoch, stop);
}

fn worker(core: Arc<Core>, mut writer: ClipWriter, receiver: Receiver<ClipJob>) {
    loop {
        let job = match receiver.recv_timeout(WORKER_POLL) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => match core.take_expired(Instant::now()) {
                Some(job) => job,
                None => continue,
            },
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let outcome = writer.write(&job);
        handle_outcome(&core, &job, outcome);
    }
}

// -------------------------------------------------------------------------------------------
// Service and capture-thread hooks
// -------------------------------------------------------------------------------------------

pub(crate) struct DebugClipService {
    core: Arc<Core>,
    sender: SyncSender<ClipJob>,
}

impl DebugClipService {
    fn start(data_dir: &Path) -> Result<Self, String> {
        let root = data_dir.join("lab").join(FOLDER);
        let mut writer = ClipWriter::new(root, TOTAL_CAP_BYTES);
        writer.prepare()?;
        let core = Arc::new(Core::default());
        let (sender, receiver) = sync_channel(QUEUE_CAPACITY);
        let worker_core = Arc::clone(&core);
        thread::Builder::new()
            .name("kohbor-lab-debug-clips".to_owned())
            .spawn(move || worker(worker_core, writer, receiver))
            .map_err(|_| "LAB_DEBUG_CLIP_WORKER_UNAVAILABLE".to_owned())?;
        Ok(Self { core, sender })
    }

    fn submit(&self, job: Option<ClipJob>) {
        if let Some(job) = job {
            self.core.dispatch(&self.sender, job);
        }
    }
}

static SERVICE: OnceLock<DebugClipService> = OnceLock::new();
static INIT_LOCK: Mutex<()> = Mutex::new(());

/// Start the service when both launch switches are set. `Ok(false)` = off (nothing created).
pub(crate) fn initialize(data_dir: PathBuf) -> Result<bool, String> {
    initialize_if(requested(), &data_dir)
}

fn initialize_if(enabled: bool, data_dir: &Path) -> Result<bool, String> {
    if !enabled {
        return Ok(false);
    }
    if SERVICE.get().is_some() {
        return Ok(true);
    }
    let _guard = INIT_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    if SERVICE.get().is_none() {
        let service = DebugClipService::start(data_dir)?;
        let _ = SERVICE.set(service);
        crate::log_info!(
            "lab",
            "lab_debug_clips_enabled",
            "lab debug clips enabled for this run (scoreboard crops, local only, unredacted)",
            ring_frames = RING_FRAMES,
            frames_per_clip = FRAMES_PER_CLIP,
            clips_per_session = CLIPS_PER_SESSION,
            spacing_s = AUTO_TRIGGER_SPACING.as_secs(),
            total_cap_bytes = TOTAL_CAP_BYTES
        );
    }
    Ok(true)
}

/// Capture thread, from `observe_scoreboard` before the scoreboard buffer is zeroed: copy the
/// crop into the ring (one memcpy), add it to a pending clip, evaluate `flat_reject_near`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_scoreboard_sample(
    frame: &ScoreboardFrame<'_>,
    check: PanelCheck,
    event: EdgeEvent,
    read_due: bool,
    fresh_epoch: bool,
    session_epoch: u64,
    game_clock_s: Option<i64>,
    now: Instant,
) {
    let Some(service) = SERVICE.get() else {
        return;
    };
    let Some(clip_frame) = clip_frame(frame, check, event, read_due, game_clock_s, now) else {
        return;
    };
    let job = service
        .core
        .sample(clip_frame, check, fresh_epoch, session_epoch, now);
    service.submit(job);
}

/// Capture thread, after the trigger's log line. Never blocks.
pub(crate) fn trigger(trigger: Trigger, session_epoch: u64, now: Instant) {
    if let Some(service) = SERVICE.get() {
        service.core.trigger(trigger, session_epoch, now);
    }
}

fn clip_frame(
    frame: &ScoreboardFrame<'_>,
    check: PanelCheck,
    event: EdgeEvent,
    read_due: bool,
    game_clock_s: Option<i64>,
    now: Instant,
) -> Option<ClipFrame> {
    let expected = (frame.stride as usize).checked_mul(frame.height as usize)?;
    if frame.width == 0
        || frame.height == 0
        || frame.stride < frame.width.saturating_mul(4)
        || frame.pixels.len() != expected
    {
        return None;
    }
    let stats = crate::scoreboard_reader::panel_row_stats(frame);
    let (rows_pass, flat_rows, row_mean, row_sd_x10) = row_numbers(stats.as_ref());
    let occluded_rows_mask = frame
        .occluded_rows
        .iter()
        .enumerate()
        .filter(|(_, occluded)| **occluded)
        .fold(0_u16, |mask, (row, _)| mask | (1 << row));
    Some(ClipFrame {
        pixels: Arc::from(frame.pixels),
        width: frame.width,
        height: frame.height,
        stride: frame.stride,
        meta: FrameMeta {
            at: now,
            game_clock_s: game_clock_s.unwrap_or(-1),
            edge_event: edge_code(event),
            read_due,
            coarse: check.coarse,
            flat: check.flat,
            rows_pass,
            flat_rows,
            row_mean,
            row_sd_x10,
            occluded_rows_mask,
        },
    })
}

fn unix_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests;

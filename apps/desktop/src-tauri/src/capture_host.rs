//! MVP-1 W3 host capture loop, frame transport, and observation/risk event bridge.

use crate::command_error::{CommandError, CommandResult};
use crate::draft_bar::{draft_bar_geometry, DraftBarMatcher, DraftBarMemory, SLOT_COUNT};
use kohbor_capture::{
    AdmittedFrame, CalibrationMethod, CalibrationPhase, CaptureController, CapturePhase,
    CaptureSource, Coverage, CycleOutcome, Environment, FrameHeader, InvalidationReason, Rect,
    Reject, STRUCTURAL_PASS_FRAMES,
};
use kohbor_capture_native::{Grab, MinimapGrabber, OpenError, OutputInfo};
use kohbor_minimap_cv::{FrameProposal, PixelReport, StructuralMode, Team};
use kohbor_risk::{Meter, OwnGsi, RiskEngine, RiskEvent, RiskOutput, TickInput};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
#[cfg(test)]
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::Emitter;

mod config;
use config::CaptureConfigStore;
#[cfg(test)]
use config::ScreenRect;
pub use config::{CaptureConfig, CaptureConfigPatch, CropOffsets, ProposalStatus};

const FRAME_HEADER_LEN: usize = 32;
const FRAME_MAGIC: u32 = 0x4B4D_4150;
const FRAME_VERSION: u16 = 1;
const DISPLAY_INTERVAL: Duration = Duration::from_nanos(33_333_334);
const DEFAULT_DISPLAY_FPS: u8 = 30;
const ANALYSIS_INTERVAL: Duration = Duration::from_millis(100);
const STATUS_INTERVAL: Duration = Duration::from_millis(500);
const RESOURCE_INTERVAL: Duration = Duration::from_secs(1);
const OCCLUSION_INTERVAL: Duration = Duration::from_millis(500);
const CAPTURE_TIMEOUT_MS: u32 = 15;
const TOPBAR_SAMPLE_INTERVAL: Duration = Duration::from_millis(200);
const RETRY_INITIAL: Duration = Duration::from_millis(500);
const RETRY_MAX: Duration = Duration::from_secs(5);
const CROP_SEARCH_INFLATION: i32 = 48;
const CROP_SEARCH_MAX_FRAMES: u8 = 5;
const CROP_PROPOSAL_MIN_CONFIDENCE: u16 = 600;
const PACER_SPIN_TAIL: Duration = Duration::from_millis(2);
const CAPTURE_CONFIG_FILE: &str = "capture-config.json";
const CAPTURE_CONFIG_INVALID: &str = "CAPTURE_CONFIG_INVALID";
const MAX_SEEN_GSI_EVENT_KEYS: usize = 256;
const RISK_HEARTBEAT_MS: u64 = 1000;
const PHASE_REASON_OCCLUDED: &str = "occluded";

static CAPTURE_STATUS: OnceLock<Mutex<Option<Value>>> = OnceLock::new();
static FRAME_SUBSCRIBERS: OnceLock<Mutex<Vec<Channel<InvokeResponseBody>>>> = OnceLock::new();
static CAPTURE_CONFIG: OnceLock<Arc<CaptureConfigStore>> = OnceLock::new();
static FRAME_INVALIDATE_GATE: Mutex<()> = Mutex::new(());
static HOST_STARTED: AtomicBool = AtomicBool::new(false);
static HOST_STOP: AtomicBool = AtomicBool::new(false);
static HOST_THREAD: Mutex<Option<thread::JoinHandle<()>>> = Mutex::new(None);
static DRAFT_BAR: OnceLock<DraftBarAccess> = OnceLock::new();
static TOPBAR_READER_ENABLED: AtomicBool = AtomicBool::new(true);
/// Latest scoreboard snapshot published by the capture worker (slice 2); read-only for later
/// consumers through [`scoreboard_snapshot`].
static SCOREBOARD_SNAPSHOT: Mutex<Option<crate::scoreboard_reader::ScoreboardSnapshot>> =
    Mutex::new(None);

/// A copy of the held scoreboard snapshot of the current session epoch, or `None` before the
/// capture worker bound one. Field ages are part of the state: callers must check them.
#[allow(dead_code)] // No consumer is wired yet (UI and timers come later).
pub(crate) fn scoreboard_snapshot() -> Option<crate::scoreboard_reader::ScoreboardSnapshot> {
    lock(&SCOREBOARD_SNAPSHOT).clone()
}

/// True while the reader currently sees the scoreboard panel open (debounced). False when unknown.
/// This is the cheap pixel pre-check only: it also passes on some normal play frames (live log
/// 2026-12-10). The reader and diagnostics use it; UI that hides for the scoreboard must use
/// [`scoreboard_panel_confirmed`].
#[allow(dead_code)] // Kept for the reader's consumers and diagnostics.
pub(crate) fn scoreboard_panel_open() -> bool {
    lock(&SCOREBOARD_SNAPSHOT)
        .as_ref()
        .is_some_and(|snapshot| snapshot.panel_open)
}

/// True only while a scoreboard is CONFIRMED open: the panel check holds and the latest identity
/// read of this opening accepted at least `CONFIRM_MIN_HERO_ROWS` portraits, or the opening has
/// not been read yet and is younger than `CONFIRM_PENDING_GRACE` (1.5 s). False when unknown.
pub(crate) fn scoreboard_panel_confirmed() -> bool {
    let now = Instant::now();
    lock(&SCOREBOARD_SNAPSHOT)
        .as_ref()
        .is_some_and(|snapshot| snapshot.panel_confirmed(now))
}

/// Held scoreboard level of the row whose confirmed hero is `hero_id`, or `None` while unknown.
/// Levels only ever rise, so a held value is a floor for the current level.
pub(crate) fn scoreboard_level_for_hero(hero_id: &str) -> Option<u8> {
    let snapshot = lock(&SCOREBOARD_SNAPSHOT);
    snapshot
        .as_ref()?
        .slots
        .iter()
        .find(|slot| slot.hero.as_ref().is_some_and(|hero| hero.value == hero_id))
        .and_then(|slot| slot.level.as_ref())
        .map(|level| level.value)
}

struct DraftBarAccess {
    memory: Arc<Mutex<DraftBarMemory>>,
    gsi: GsiView,
    config: Arc<CaptureConfigStore>,
}

#[derive(Default)]
struct DraftPixels(Vec<u8>);

impl Drop for DraftPixels {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

fn validate_crop_offsets(crop: CropOffsets) -> bool {
    [crop.dx, crop.dy, crop.dw, crop.dh]
        .into_iter()
        .all(|offset| offset.unsigned_abs() <= 200)
}

fn effective_rect(profile: Rect, crop: CropOffsets, output: OutputInfo) -> Option<Rect> {
    if !validate_crop_offsets(crop) {
        return None;
    }
    let x = i64::from(profile.x).checked_add(i64::from(crop.dx))?;
    let y = i64::from(profile.y).checked_add(i64::from(crop.dy))?;
    let width = i64::from(profile.width).checked_add(i64::from(crop.dw))?;
    let height = i64::from(profile.height).checked_add(i64::from(crop.dh))?;
    if !(64..=400).contains(&width)
        || !(64..=400).contains(&height)
        || width.abs_diff(height) > 1
        || x < 0
        || y < 0
        || x.checked_add(width)? > i64::from(output.width)
        || y.checked_add(height)? > i64::from(output.height)
    {
        return None;
    }
    Some(Rect {
        x: i32::try_from(x).ok()?,
        y: i32::try_from(y).ok()?,
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
    })
}

fn inflated_search_rect(profile: Rect, output: OutputInfo) -> Option<Rect> {
    let left = (i64::from(profile.x) - i64::from(CROP_SEARCH_INFLATION)).max(0);
    let top = (i64::from(profile.y) - i64::from(CROP_SEARCH_INFLATION)).max(0);
    let right = (i64::from(profile.x)
        .checked_add(i64::from(profile.width))?
        .checked_add(i64::from(CROP_SEARCH_INFLATION))?)
    .min(i64::from(output.width));
    let bottom = (i64::from(profile.y)
        .checked_add(i64::from(profile.height))?
        .checked_add(i64::from(CROP_SEARCH_INFLATION))?)
    .min(i64::from(output.height));
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect {
        x: i32::try_from(left).ok()?,
        y: i32::try_from(top).ok()?,
        width: u32::try_from(right - left).ok()?,
        height: u32::try_from(bottom - top).ok()?,
    })
}

fn absolute_proposal(
    search: Rect,
    output: OutputInfo,
    mut proposal: FrameProposal,
) -> Option<Rect> {
    // S4 permits at most a one-pixel side difference. Larger differences are squared by
    // shrinking to the shorter side, preserving the proposed top-left and adding no pixels.
    if proposal.width.abs_diff(proposal.height) > 1 {
        let side = proposal.width.min(proposal.height);
        proposal.width = side;
        proposal.height = side;
    }
    if !(64..=400).contains(&proposal.width) || !(64..=400).contains(&proposal.height) {
        return None;
    }
    let x = i64::from(search.x).checked_add(i64::from(proposal.x))?;
    let y = i64::from(search.y).checked_add(i64::from(proposal.y))?;
    let right = x.checked_add(i64::from(proposal.width))?;
    let bottom = y.checked_add(i64::from(proposal.height))?;
    let search_right = i64::from(search.x).checked_add(i64::from(search.width))?;
    let search_bottom = i64::from(search.y).checked_add(i64::from(search.height))?;
    if proposal.x < 0
        || proposal.y < 0
        || right > search_right
        || bottom > search_bottom
        || x < 0
        || y < 0
        || right > i64::from(output.width)
        || bottom > i64::from(output.height)
    {
        return None;
    }
    Some(Rect {
        x: i32::try_from(x).ok()?,
        y: i32::try_from(y).ok()?,
        width: proposal.width,
        height: proposal.height,
    })
}

fn display_interval(fps: u8) -> Option<Duration> {
    match fps {
        10 => Some(Duration::from_millis(100)),
        15 => Some(Duration::from_nanos(66_666_667)),
        30 => Some(Duration::from_nanos(33_333_334)),
        _ => None,
    }
}

fn parse_config_patch(value: Value) -> Result<CaptureConfigPatch, String> {
    let Some(object) = value.as_object() else {
        return Err(CAPTURE_CONFIG_INVALID.to_owned());
    };
    if ["crop", "display_fps", "paused"]
        .into_iter()
        .any(|key| object.get(key).is_some_and(Value::is_null))
    {
        return Err(CAPTURE_CONFIG_INVALID.to_owned());
    }
    serde_json::from_value(value).map_err(|_| CAPTURE_CONFIG_INVALID.to_owned())
}

fn display_ready(last_sent: Option<Instant>, now: Instant, interval: Duration) -> bool {
    last_sent.is_none_or(|last| {
        now.saturating_duration_since(last)
            .as_nanos()
            .saturating_mul(10)
            >= interval.as_nanos().saturating_mul(9)
    })
}

fn next_deadline(previous: Instant, now: Instant, period: Duration) -> Instant {
    if period.is_zero() {
        return now;
    }
    let Some(candidate) = previous.checked_add(period) else {
        return now;
    };
    if candidate > now {
        return candidate;
    }
    let period_nanos = period.as_nanos();
    let elapsed_nanos = now.saturating_duration_since(previous).as_nanos();
    let steps = elapsed_nanos / period_nanos + 1;
    let advanced_nanos = steps.saturating_mul(period_nanos);
    let seconds = u64::try_from(advanced_nanos / 1_000_000_000).unwrap_or(u64::MAX);
    let subsecond = (advanced_nanos % 1_000_000_000) as u32;
    previous
        .checked_add(Duration::new(seconds, subsecond))
        .unwrap_or(now)
}

struct DeadlineWaiter {
    #[cfg(windows)]
    timer: Option<windows::Win32::Foundation::HANDLE>,
}

impl DeadlineWaiter {
    fn new() -> Self {
        #[cfg(windows)]
        {
            use windows::Win32::System::Threading::{
                CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
            };
            let timer = unsafe {
                CreateWaitableTimerExW(
                    None,
                    windows::core::PCWSTR::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
            }
            .ok();
            Self { timer }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    fn wait_until(&mut self, deadline: Instant) {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let remaining = deadline.saturating_duration_since(now);
        #[cfg(windows)]
        if let Some(timer) = self.timer {
            use windows::Win32::System::Threading::{
                SetWaitableTimer, WaitForSingleObject, INFINITE,
            };
            if remaining > PACER_SPIN_TAIL {
                let wait = remaining.saturating_sub(PACER_SPIN_TAIL);
                let due_ticks = wait.as_nanos().saturating_add(99) / 100;
                if let Ok(due_ticks) = i64::try_from(due_ticks) {
                    let due_time = -due_ticks;
                    if unsafe { SetWaitableTimer(timer, &due_time, 0, None, None, false) }.is_ok() {
                        let _ = unsafe { WaitForSingleObject(timer, INFINITE) };
                        spin_until(deadline);
                        return;
                    }
                }
            }
        }
        if remaining > PACER_SPIN_TAIL {
            thread::sleep(remaining.saturating_sub(PACER_SPIN_TAIL));
        }
        spin_until(deadline);
    }
}

#[cfg(windows)]
impl Drop for DeadlineWaiter {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(timer) };
        }
    }
}

fn spin_until(deadline: Instant) {
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

#[derive(Default)]
struct DurationWindow {
    samples: VecDeque<(Instant, Duration)>,
}

impl DurationWindow {
    fn record(&mut self, at: Instant, duration: Duration) {
        self.samples.push_back((at, duration));
        self.prune(at);
    }

    fn mean_ms(&mut self, now: Instant) -> Option<f64> {
        self.prune(now);
        if self.samples.is_empty() {
            return None;
        }
        let total_ms = self
            .samples
            .iter()
            .map(|(_, duration)| duration.as_secs_f64() * 1000.0)
            .sum::<f64>();
        Some(total_ms / self.samples.len() as f64)
    }

    fn max_ms(&mut self, now: Instant) -> Option<f64> {
        self.prune(now);
        self.samples
            .iter()
            .map(|(_, duration)| duration.as_secs_f64() * 1000.0)
            .reduce(f64::max)
    }

    fn prune(&mut self, now: Instant) {
        while self
            .samples
            .front()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) > Duration::from_secs(1))
        {
            self.samples.pop_front();
        }
    }
}

fn test_config_store() -> Result<Arc<CaptureConfigStore>, String> {
    CAPTURE_CONFIG
        .get()
        .cloned()
        .ok_or_else(|| "CAPTURE_CONFIG_UNAVAILABLE".to_owned())
}

fn capture_status_slot() -> &'static Mutex<Option<Value>> {
    CAPTURE_STATUS.get_or_init(|| Mutex::new(None))
}

const MAX_FRAME_SUBSCRIBERS: usize = 8;
/// Side of the only supported profile rect (kohbor-capture-native p1080-default-v3).
const DEFAULT_PROFILE_SIDE: u32 = 280;
/// The v2 profile (inner map without the grey frame) is validated in Inner mode; v3 includes the
/// frame and uses the border-based Framed check that was live in fix1.
const INNER_PROFILE_NAME: &str = "p1080-default-v2";

fn frame_subscribers() -> &'static Mutex<Vec<Channel<InvokeResponseBody>>> {
    FRAME_SUBSCRIBERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn unknown_capture_status() -> Value {
    json!({
        "phase": "unknown",
        "fps_measured": null,
        "grab_fps": null,
        "grab_timeouts_per_s": null,
        "sent_total": null,
        "grab_total": null,
        "frame_age_ms": null,
        "rect_profile": null,
        "calibration_generation": null,
        "auto_confirmed": true,
        "crop_confirmed": false,
        "display_fps": DEFAULT_DISPLAY_FPS,
        "paused": false,
        "phase_reason": null,
        "phase_detail": null,
        "grab_ms_mean": null,
        "analysis_ms_mean": null,
    })
}

fn status_payload(
    phase: &str,
    fps_measured: Option<u32>,
    frame_age_ms: Option<u64>,
    rect_profile: Option<&str>,
    calibration_generation: Option<u64>,
) -> Value {
    json!({
        "phase": phase,
        "fps_measured": fps_measured,
        "grab_fps": null,
        "grab_timeouts_per_s": null,
        "sent_total": null,
        "grab_total": null,
        "frame_age_ms": frame_age_ms,
        "rect_profile": rect_profile,
        "calibration_generation": calibration_generation,
        "auto_confirmed": true,
        "crop_confirmed": false,
        "display_fps": DEFAULT_DISPLAY_FPS,
        "paused": false,
        "phase_reason": null,
        "phase_detail": null,
        "grab_ms_mean": null,
        "analysis_ms_mean": null,
    })
}

fn capture_phase_label(phase: Option<CapturePhase>) -> &'static str {
    let Some(phase) = phase else {
        return "idle";
    };
    match phase {
        CapturePhase::Live => "live",
        CapturePhase::Lite | CapturePhase::Unsupported => "unsupported",
        CapturePhase::Stale => "stale",
        CapturePhase::CoverageUnavailable => "coverage_unavailable",
        CapturePhase::Calibrating | CapturePhase::RecalibrationNeeded => "calibrating",
        CapturePhase::Lost => "lost",
    }
}

struct PhaseReasonInputs {
    capture_enabled: bool,
    paused: bool,
    user_invalidated: bool,
    waiting_for_game: bool,
    no_game_window: bool,
    unsupported_reason: Option<&'static str>,
    occluded: bool,
    lost: bool,
    previous_reason: Option<&'static str>,
    calibrating: bool,
}

/// User controls precede the game gate; source/geometry diagnostics follow it.
fn resolve_phase_reason(input: PhaseReasonInputs) -> Option<&'static str> {
    if !input.capture_enabled {
        Some("capture_disabled")
    } else if input.paused {
        Some("paused")
    } else if input.user_invalidated {
        Some("user_invalidated")
    } else if input.waiting_for_game {
        Some("waiting_for_game")
    } else if input.no_game_window {
        Some("no_game_window")
    } else if let Some(reason) = input.unsupported_reason {
        Some(reason)
    } else if input.lost {
        Some(input.previous_reason.unwrap_or("reopening"))
    } else if input.occluded {
        Some(PHASE_REASON_OCCLUDED)
    } else if input.calibrating {
        Some("calibrating")
    } else {
        input.previous_reason
    }
}

fn resource_payload(
    sample: Option<ResourceSample>,
    gpu_local_bytes: Option<u64>,
    capture_fps: Option<u32>,
    frame_age_ms: Option<u64>,
) -> Value {
    let cpu_percent = sample
        .and_then(|sample| sample.cpu_percent)
        .filter(|value| value.is_finite());
    let working_set_bytes = sample.and_then(|sample| sample.working_set_bytes);
    json!({
        "working_set_bytes": working_set_bytes,
        "cpu_percent": cpu_percent,
        "gpu_local_bytes": gpu_local_bytes,
        "gpu_group_bytes": null,
        "gpu_util": null,
        "capture_fps": capture_fps,
        "frame_age_ms": frame_age_ms,
    })
}

/// The `risk://state` payload. Its shape is the one `parseRiskState` in
/// `apps/desktop/src/live/state.ts` admits: `meter` is an integer or null (unknown),
/// `gsi_source` and `vision_source` are booleans. A payload the webview rejects is
/// read as "no data" for the whole match (fix/risk-hud-unavailable, 2026-11-23).
/// `sources` is kept for existing readers of the event.
fn risk_payload(output: &RiskOutput) -> Value {
    let meter = match output.meter {
        Meter::Unknown => Value::Null,
        Meter::Level(level) => json!(level),
    };
    let mut sources = Vec::with_capacity(2);
    if output.gsi_source {
        sources.push("gsi");
    }
    if output.vision_source {
        sources.push("vision");
    }
    let events = output
        .events
        .iter()
        .map(risk_event_name)
        .collect::<Vec<_>>();
    json!({
        "meter": meter,
        "gsi_source": output.gsi_source,
        "vision_source": output.vision_source,
        "sources": sources,
        "visible": output.visible,
        "baseline": output.baseline,
        "events": events,
    })
}

fn risk_event_name(event: &RiskEvent) -> &'static str {
    match event {
        RiskEvent::EnemyMissing => "enemy_missing",
        RiskEvent::RiskAlert => "risk_alert",
        RiskEvent::RiskRevision => "risk_revision",
        RiskEvent::RiskUnavailable => "risk_unavailable",
    }
}

/// One evidence log line for one risk event occurrence. The engine emits each event once per
/// occurrence (episode latches and cooldowns live in `kohbor-risk`), so one line per event lets a
/// recorded match be reconciled with on-screen notices. Fields are anonymous counts, the meter
/// and the game clock only: no hero, player or account data.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RiskEventLine {
    /// The `risk://state` event id, used as the log event name.
    event: &'static str,
    /// Meter level after this tick; None is unknown, never 0.
    meter: Option<u8>,
    /// Game clock (seconds, negative before the horn) from the own snapshot; None when unknown.
    game_clock_s: Option<i64>,
    /// Age of the GSI payload the clock came from; None when unknown.
    gsi_age_ms: Option<u64>,
    visible: Option<u8>,
    baseline: Option<u8>,
}

fn risk_event_lines(output: &RiskOutput, gsi: Option<&GsiSnapshot>) -> Vec<RiskEventLine> {
    let meter = match output.meter {
        Meter::Level(level) => Some(level),
        Meter::Unknown => None,
    };
    output
        .events
        .iter()
        .map(|event| RiskEventLine {
            event: risk_event_name(event),
            meter,
            game_clock_s: gsi.and_then(|snapshot| snapshot.game_clock_s),
            gsi_age_ms: gsi.and_then(|snapshot| snapshot.age_ms),
            visible: output.visible,
            baseline: output.baseline,
        })
        .collect()
}

fn log_risk_events(output: &RiskOutput, gsi: Option<&GsiSnapshot>) -> usize {
    let lines = risk_event_lines(output, gsi);
    for line in &lines {
        crate::log_info!(
            "capture_host",
            line.event,
            "risk event emitted",
            meter = line.meter,
            game_clock_s = line.game_clock_s,
            gsi_age_ms = line.gsi_age_ms,
            visible = line.visible,
            baseline = line.baseline,
        );
    }
    lines.len()
}

fn enemy_team(own_team: Option<&str>) -> Option<Team> {
    match own_team {
        Some("radiant") => Some(Team::Dire),
        Some("dire") => Some(Team::Radiant),
        _ => None,
    }
}

fn fresh_enemy_team(snapshot: Option<&GsiSnapshot>) -> Option<Team> {
    let snapshot = snapshot?;
    if snapshot.age_ms.is_none_or(|age_ms| age_ms > 2000) {
        return None;
    }
    enemy_team(snapshot.team.as_deref())
}

fn visible_count(
    report: Option<&PixelReport>,
    enemy: Option<Team>,
    coverage: Coverage,
) -> Option<u8> {
    let report = report?;
    if !report.structural_ok || coverage != Coverage::Valid || enemy.is_none() {
        return None;
    }
    u8::try_from(report.enemy_blobs.len()).ok()
}

/// What the risk sources were on one analysis tick, with the reason a source or the
/// meter is unknown. Logged on change only (`risk_sources`), never every tick.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RiskSourceState {
    gsi_source: bool,
    vision_source: bool,
    coverage: &'static str,
    meter: Option<u8>,
    gsi_reason: Option<&'static str>,
    vision_reason: Option<&'static str>,
    meter_reason: Option<&'static str>,
}

fn coverage_name(coverage: Coverage) -> &'static str {
    match coverage {
        Coverage::Valid => "valid",
        Coverage::Stale => "stale",
        Coverage::Unavailable => "unavailable",
    }
}

/// Why `RiskEngine` will not take own state from this snapshot (mirrors `own_gsi`
/// and the engine's in-match and freshness filter), or None when it will.
fn gsi_unknown_reason(snapshot: Option<&GsiSnapshot>) -> Option<&'static str> {
    let Some(snapshot) = snapshot else {
        return Some("gsi_absent");
    };
    if snapshot.alive.is_none() {
        return Some("alive_unknown");
    }
    let Some(age_ms) = snapshot.age_ms else {
        return Some("age_unknown");
    };
    if !snapshot.in_match {
        return Some("not_in_match");
    }
    if age_ms > kohbor_risk::rules::GSI_STALE_MS {
        return Some("gsi_stale");
    }
    None
}

fn risk_source_state(
    output: &RiskOutput,
    coverage: Coverage,
    gsi: Option<&GsiSnapshot>,
    vision_reason: Option<&'static str>,
) -> RiskSourceState {
    let gsi_reason = if output.gsi_source {
        None
    } else {
        gsi_unknown_reason(gsi).or(Some("gsi_rejected"))
    };
    let vision_reason = if output.vision_source {
        None
    } else {
        vision_reason.or(Some("count_unavailable"))
    };
    let (meter, meter_reason) = match output.meter {
        Meter::Level(level) => (Some(level), None),
        Meter::Unknown if !output.gsi_source => (None, Some("gsi_source_false")),
        Meter::Unknown => (None, Some("no_hp_and_no_signal")),
    };
    RiskSourceState {
        gsi_source: output.gsi_source,
        vision_source: output.vision_source,
        coverage: coverage_name(coverage),
        meter,
        gsi_reason,
        vision_reason,
        meter_reason,
    }
}

/// The admission input the host can supply today (DEC-RISK-DETAIL). The own snapshot carries no
/// pause flag and no kills/assists, so those stay unknown and the evaluator fails closed. Critical
/// media for `risk_alert` is not authorized (DEC-CRITICAL-MEDIA amendment, 2026-11-30), so media is
/// not ready. Nothing is filled in.
fn admission_input(
    now_ms: u64,
    coverage: Coverage,
    gsi: Option<&GsiSnapshot>,
) -> crate::risk_admission::AdmissionInput {
    let own = gsi.and_then(|snapshot| {
        Some(crate::risk_admission::OwnInput {
            fresh: snapshot
                .age_ms
                .is_some_and(|age| age <= kohbor_risk::rules::GSI_STALE_MS),
            in_match: snapshot.in_match,
            alive: snapshot.alive?,
            paused: None,
            kills: None,
            assists: None,
        })
    });
    crate::risk_admission::AdmissionInput {
        now_ms,
        coverage,
        own,
        media_ready: false,
    }
}

/// Test-only audible cue (owner instruction 2026-11-30, `risk_test_cue`). It rides on the engine's
/// count-based group event `risk_alert`: 2 or more enemies missing together (deficit of at least 2
/// within 3 s of the drop starting, held for more than 5 s, own hero alive, 30 s cooldown). A single
/// missing enemy never offers it (owner choice, "Need 2+ missing"). It adds guards of its own: the
/// capture must be valid this tick, a verified live match must be in progress (intake phase Live with
/// own-hero data, which replay, spectate and demo never provide), and the own snapshot must be fresh.
/// Stale, interrupted or unknown data offers nothing. This is not the gank detector and feeds
/// nothing to it.
fn group_missing_notice_for_test_cue(
    output: &RiskOutput,
    coverage: Coverage,
    gsi: Option<&GsiSnapshot>,
) -> Option<crate::risk_test_cue::GroupMissingNotice> {
    if !output.events.contains(&RiskEvent::RiskAlert) || coverage != Coverage::Valid {
        return None;
    }
    let snapshot = gsi?;
    let fresh = snapshot
        .age_ms
        .is_some_and(|age| age <= kohbor_risk::rules::GSI_STALE_MS);
    if !fresh
        || !snapshot.in_match
        || snapshot.game_phase != Some(GamePhase::Live)
        || snapshot.alive.is_none()
    {
        return None;
    }
    Some(crate::risk_test_cue::GroupMissingNotice {
        game_clock_s: snapshot.game_clock_s,
        visible: output.visible,
        baseline: output.baseline,
    })
}

fn own_gsi(snapshot: Option<&GsiSnapshot>) -> Option<OwnGsi> {
    let snapshot = snapshot?;
    Some(OwnGsi {
        alive: snapshot.alive?,
        hp_pct: snapshot.hp_pct,
        in_match: snapshot.in_match,
        age_ms: snapshot.age_ms?,
    })
}

trait FrameSource {
    fn open(&mut self) -> Result<(), OpenError>;
    fn output(&self) -> Option<OutputInfo>;
    fn profile_rect(&self, output: &OutputInfo) -> Option<(Rect, String)>;
    fn game_window(&self) -> Option<Rect>;
    fn output_screen_rect(&self) -> Option<Rect> {
        None
    }
    fn crop_occluded(&self, rect: Rect) -> Option<bool>;
    fn topbar_crop_occluded(&self, rect: Rect) -> Option<bool> {
        self.crop_occluded(rect)
    }
    /// Scoreboard occlusion: the minimap's policy (click-through windows are not occluders).
    /// Kohbor's own click-through overlays (the edge-orb window spans x 0..311 of the full
    /// screen height; the HUD band y 0..97) would otherwise cover every scoreboard row for the
    /// whole match. Opaque windows (e.g. the enemy timers strip, which takes pointer input)
    /// still mask the rows they cover.
    fn scoreboard_crop_occluded(&self, rect: Rect) -> Option<bool> {
        self.crop_occluded(rect)
    }
    fn grab(&mut self, rect: Rect, timeout_ms: u32, out: &mut Vec<u8>) -> Grab;
    fn grab_pair(
        &mut self,
        primary: Rect,
        secondary: Option<Rect>,
        timeout_ms: u32,
        primary_out: &mut Vec<u8>,
        _secondary_out: &mut Vec<u8>,
    ) -> (Grab, Option<Grab>) {
        let _ = secondary;
        (self.grab(primary, timeout_ms, primary_out), None)
    }
    fn gpu_local_bytes(&self) -> Option<u64>;
    fn close(&mut self);
}

struct NativeFrameSource {
    grabber: Option<MinimapGrabber>,
}

impl NativeFrameSource {
    fn new() -> Self {
        Self { grabber: None }
    }
}

impl FrameSource for NativeFrameSource {
    fn open(&mut self) -> Result<(), OpenError> {
        self.grabber = Some(MinimapGrabber::open()?);
        Ok(())
    }

    fn output(&self) -> Option<OutputInfo> {
        self.grabber.as_ref().map(MinimapGrabber::output)
    }

    fn profile_rect(&self, output: &OutputInfo) -> Option<(Rect, String)> {
        kohbor_capture_native::profile_rect(output)
            .map(|(rect, profile)| (rect, profile.to_owned()))
    }

    fn game_window(&self) -> Option<Rect> {
        kohbor_capture_native::game_window()
    }

    fn output_screen_rect(&self) -> Option<Rect> {
        self.grabber.as_ref()?.output_screen_rect()
    }

    fn crop_occluded(&self, rect: Rect) -> Option<bool> {
        self.grabber.as_ref()?.crop_occluded(rect)
    }

    fn topbar_crop_occluded(&self, rect: Rect) -> Option<bool> {
        self.grabber
            .as_ref()?
            .crop_occluded_including_click_through(rect)
    }

    fn grab(&mut self, rect: Rect, timeout_ms: u32, out: &mut Vec<u8>) -> Grab {
        match self.grabber.as_mut() {
            Some(grabber) => grabber.grab(rect, timeout_ms, out),
            None => Grab::Failed("grabber_not_open".to_owned()),
        }
    }

    fn grab_pair(
        &mut self,
        primary: Rect,
        secondary: Option<Rect>,
        timeout_ms: u32,
        primary_out: &mut Vec<u8>,
        secondary_out: &mut Vec<u8>,
    ) -> (Grab, Option<Grab>) {
        match self.grabber.as_mut() {
            Some(grabber) => {
                grabber.grab_pair(primary, secondary, timeout_ms, primary_out, secondary_out)
            }
            None => (Grab::Failed("grabber_not_open".to_owned()), None),
        }
    }

    fn gpu_local_bytes(&self) -> Option<u64> {
        self.grabber
            .as_ref()
            .and_then(MinimapGrabber::gpu_local_bytes)
    }

    fn close(&mut self) {
        self.grabber = None;
    }
}

trait CaptureAccess: Sized {
    fn new(session_epoch: u64) -> Self;
    fn set_session_epoch(&mut self, epoch: u64);
    fn begin(&mut self, environment: Environment, rect: Rect, profile: String) -> bool;
    fn observe_environment(&mut self, environment: &Environment);
    fn structural_frame(&mut self, passed: bool);
    fn confirm_profile(&mut self, now_ms: u64) -> bool;
    fn generation(&self) -> Option<u64>;
    fn admit(&mut self, header: &FrameHeader, now_ms: u64) -> Result<(), Reject>;
    fn record_cycle(&mut self, now_ms: u64, outcome: CycleOutcome);
    fn phase(&self, now_ms: u64) -> CapturePhase;
    fn coverage(&self, now_ms: u64) -> Coverage;
    fn crop_visible(&self) -> bool;
    fn invalidate_user(&mut self, now_ms: u64);
    fn calibration_phase(&self) -> CalibrationPhase;
}

struct CaptureControllerAccess(CaptureController);

impl CaptureAccess for CaptureControllerAccess {
    fn new(session_epoch: u64) -> Self {
        Self(CaptureController::new(CaptureSource::Dxgi, session_epoch))
    }

    fn set_session_epoch(&mut self, epoch: u64) {
        self.0.set_session_epoch(epoch);
    }

    fn begin(&mut self, environment: Environment, rect: Rect, profile: String) -> bool {
        self.0
            .calibrator_mut()
            .begin(environment, rect, Some(profile))
            .is_ok()
    }

    fn observe_environment(&mut self, environment: &Environment) {
        self.0.calibrator_mut().observe_environment(environment);
    }

    fn structural_frame(&mut self, passed: bool) {
        self.0.calibrator_mut().structural_frame(passed);
    }

    fn confirm_profile(&mut self, now_ms: u64) -> bool {
        self.0
            .calibrator_mut()
            .confirm(CalibrationMethod::Profile, now_ms)
            .is_ok()
    }

    fn generation(&self) -> Option<u64> {
        let calibrator = self.0.calibrator();
        (calibrator.phase() == CalibrationPhase::Validated).then_some(calibrator.generation())
    }

    fn admit(&mut self, header: &FrameHeader, now_ms: u64) -> Result<(), Reject> {
        self.0
            .admit(header, now_ms)
            .map(|_admitted: AdmittedFrame| ())
    }

    fn record_cycle(&mut self, now_ms: u64, outcome: CycleOutcome) {
        self.0.record_cycle(now_ms, outcome);
    }

    fn phase(&self, now_ms: u64) -> CapturePhase {
        self.0.phase(now_ms)
    }

    fn coverage(&self, now_ms: u64) -> Coverage {
        self.0.coverage(now_ms)
    }

    fn crop_visible(&self) -> bool {
        self.0.crop_visible()
    }

    fn invalidate_user(&mut self, now_ms: u64) {
        self.0
            .calibrator_mut()
            .invalidate(InvalidationReason::UserAction);
        self.0.record_cycle(now_ms, CycleOutcome::Unsupported);
    }

    fn calibration_phase(&self) -> CalibrationPhase {
        self.0.calibrator().phase()
    }
}

trait FrameAnalyzer {
    fn structural_check(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        mode: StructuralMode,
    ) -> bool;

    fn analyze(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        enemy: Option<Team>,
    ) -> PixelReport;
}

struct MinimapAnalyzer;

impl FrameAnalyzer for MinimapAnalyzer {
    fn structural_check(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        mode: StructuralMode,
    ) -> bool {
        kohbor_minimap_cv::structural_check_mode(bgra, width, height, stride, mode)
    }

    fn analyze(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        enemy: Option<Team>,
    ) -> PixelReport {
        match enemy {
            Some(enemy) => kohbor_minimap_cv::analyze(bgra, width, height, stride, enemy),
            None => PixelReport {
                structural_ok: kohbor_minimap_cv::structural_check(bgra, width, height, stride),
                enemy_blobs: Vec::new(),
            },
        }
    }
}

/// Lab-only, in-memory observation of one ordinary Auto-find request (B0 diagnostic).
///
/// It records closed stage codes and saturating counters only: no pixels, no raw GSI, no paths,
/// no files. It never starts a search, grabs a frame, changes a threshold or touches the saved
/// crop. Compiled out of every build without the `lab` feature.
#[cfg(feature = "lab")]
pub(crate) mod stage_diag {
    use kohbor_minimap_cv::{CvTerminal, StageTrace};

    pub(crate) const MAX_ATTEMPTS: usize = 5;
    /// A visible local arm applies to the next ordinary request only, and expires.
    pub(crate) const ARM_TTL_SECS: u64 = 30;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum RequestOutcome {
        Started,
        NoProfile,
        NoOutput,
        NoSearchRect,
    }

    /// Why the capture cycle could not run an attempt (last proven block, not an attempt).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Blocked {
        PhaseOrInvalidated,
        Occluded,
        NoSearchRegion,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum AttemptOutcome {
        Timeout,
        AccessLost,
        FrameShapeMismatch,
        /// The detector ran and returned no proposal.
        Cv(CvTerminal),
        /// The detector returned a proposal that the host's confidence recheck refused.
        ConfidenceRecheckFailed,
        /// Absolute geometry rejected the ranked winner.
        GeometryRejected,
        /// The proposal reached the host's best-candidate slot.
        Candidate,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct Attempt {
        pub(crate) outcome: AttemptOutcome,
        pub(crate) cv: Option<StageTrace>,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub(crate) struct Report {
        pub(crate) request: Option<RequestOutcome>,
        /// Output dimensions and search rectangle (x, y, width, height), output-local pixels.
        pub(crate) output: Option<(u32, u32)>,
        pub(crate) search: Option<(i32, i32, u32, u32)>,
        pub(crate) attempts: Vec<Attempt>,
        pub(crate) last_blocked: Option<Blocked>,
        pub(crate) finished: bool,
        pub(crate) found: bool,
    }
}

/// The CV crate is kept behind this seam so all host behavior can be exercised with a fake
/// proposer while the implementation in that crate is still being completed.
trait FrameProposer: Send {
    fn propose(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
    ) -> Option<FrameProposal>;

    /// Same result as [`FrameProposer::propose`]; a real detector also fills `trace`.
    #[cfg(feature = "lab")]
    fn propose_traced(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        _trace: &mut kohbor_minimap_cv::StageTrace,
    ) -> Option<FrameProposal> {
        self.propose(bgra, width, height, stride)
    }
}

struct CvFrameProposer;

impl FrameProposer for CvFrameProposer {
    fn propose(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
    ) -> Option<FrameProposal> {
        kohbor_minimap_cv::propose_frame_above_confidence(
            bgra,
            width,
            height,
            stride,
            CROP_PROPOSAL_MIN_CONFIDENCE,
        )
    }

    #[cfg(feature = "lab")]
    fn propose_traced(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        trace: &mut kohbor_minimap_cv::StageTrace,
    ) -> Option<FrameProposal> {
        kohbor_minimap_cv::propose_frame_above_confidence_traced(
            bgra,
            width,
            height,
            stride,
            CROP_PROPOSAL_MIN_CONFIDENCE,
            trace,
        )
    }
}

trait RiskAccess {
    fn tick(&mut self, input: &TickInput) -> RiskOutput;
}

impl RiskAccess for RiskEngine {
    fn tick(&mut self, input: &TickInput) -> RiskOutput {
        RiskEngine::tick(self, input)
    }
}

trait EventSink {
    fn emit_value(&self, event: &str, value: Value);
}

impl EventSink for tauri::AppHandle {
    fn emit_value(&self, event: &str, value: Value) {
        let _ = self.emit(event, value);
    }
}

trait FrameSink {
    fn send_raw(&mut self, bytes: &[u8]) -> Result<(), ()>;
}

impl FrameSink for Channel<InvokeResponseBody> {
    fn send_raw(&mut self, bytes: &[u8]) -> Result<(), ()> {
        self.send(InvokeResponseBody::Raw(bytes.to_vec()))
            .map_err(|_| ())
    }
}

#[derive(Clone)]
struct CandidateFrame {
    command_generation: u64,
    output_id: u64,
    session_epoch: u64,
    sequence: u64,
    acquired_at_ms: u64,
    width: u32,
    height: u32,
    stride: u32,
    bgra: Arc<[u8]>,
    structural_ok: bool,
}

#[derive(Clone)]
struct AdmittedPixels {
    candidate: CandidateFrame,
    header: FrameHeader,
}

/// Capacity-one overwrite slot shared by the display and analysis consumers.
struct LatestValue<T> {
    value: Mutex<Option<Arc<T>>>,
}

impl<T> LatestValue<T> {
    fn new() -> Self {
        Self {
            value: Mutex::new(None),
        }
    }

    fn replace(&self, value: T) {
        *lock(&self.value) = Some(Arc::new(value));
    }

    fn read(&self) -> Option<Arc<T>> {
        lock(&self.value).clone()
    }

    fn clear(&self) {
        *lock(&self.value) = None;
    }
}

#[derive(Default)]
struct RateWindow {
    began: Option<Instant>,
    samples: VecDeque<Instant>,
}

impl RateWindow {
    fn start(&mut self, at: Instant) {
        self.began = Some(at);
    }

    fn record(&mut self, at: Instant) {
        if self.began.is_none() {
            self.began = Some(at);
        }
        self.samples.push_back(at);
        self.prune(at);
    }

    fn rate(&mut self, now: Instant) -> Option<u32> {
        if self
            .began
            .is_none_or(|began| now.saturating_duration_since(began) < RESOURCE_INTERVAL)
        {
            return None;
        }
        self.prune(now);
        u32::try_from(self.samples.len()).ok()
    }

    fn prune(&mut self, now: Instant) {
        while self
            .samples
            .front()
            .is_some_and(|sample| now.saturating_duration_since(*sample) > RESOURCE_INTERVAL)
        {
            self.samples.pop_front();
        }
    }
}

#[derive(Default)]
struct DisplayLimiter {
    interval: Duration,
    max_per_second: u32,
    next_send_at: Option<Instant>,
    last_sequence: Option<u64>,
    sent_rate: RateWindow,
    sent_total: u64,
}

impl DisplayLimiter {
    fn new(started_at: Instant) -> Self {
        Self {
            // The limiter's test/default interval is 30 fps. Runtime cycles set the configured
            // interval from CaptureConfig before publishing.
            interval: DISPLAY_INTERVAL,
            max_per_second: 30,
            next_send_at: None,
            last_sequence: None,
            sent_total: 0,
            sent_rate: RateWindow {
                began: Some(started_at),
                samples: VecDeque::new(),
            },
        }
    }

    fn can_send(&mut self, now: Instant, sequence: u64, crop_visible: bool) -> bool {
        self.sent_rate.prune(now);
        crop_visible
            && self.last_sequence != Some(sequence)
            && self.sent_rate.samples.len() < self.max_per_second as usize
            && display_ready(
                self.next_send_at
                    .and_then(|due| due.checked_sub(self.interval)),
                now,
                self.interval,
            )
    }

    fn set_interval(&mut self, interval: Duration) {
        if interval != self.interval {
            self.next_send_at = None;
        }
        self.interval = interval;
        let interval_nanos = interval.as_nanos().max(1);
        self.max_per_second =
            u32::try_from(1_000_000_000_u128.saturating_add(interval_nanos - 1) / interval_nanos)
                .unwrap_or(u32::MAX)
                .max(1);
    }

    fn record_sent(&mut self, now: Instant, sequence: u64) {
        // Preserve the send schedule across late wakes. Measuring from the last actual
        // send would reject the following on-time frame after a coarse Windows wake.
        self.next_send_at = Some(self.next_send_at.map_or(now + self.interval, |due| {
            next_deadline(due, now + self.interval / 10, self.interval)
        }));
        self.last_sequence = Some(sequence);
        self.sent_total = self.sent_total.saturating_add(1);
        self.sent_rate.record(now);
    }
}

fn frame_message(header: &[u8; FRAME_HEADER_LEN], bgra: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(FRAME_HEADER_LEN.saturating_add(bgra.len()));
    message.extend_from_slice(header);
    message.extend_from_slice(bgra);
    message
}

fn broadcast_frame<S: FrameSink>(subscribers: &mut Vec<S>, message: &[u8]) -> bool {
    let mut sent = false;
    subscribers.retain_mut(|subscriber| match subscriber.send_raw(message) {
        Ok(()) => {
            sent = true;
            true
        }
        Err(()) => false,
    });
    sent
}

fn send_frame<S: FrameSink, H: FrameHeaderCodec>(
    frame: &AdmittedPixels,
    crop_visible: bool,
    now: Instant,
    now_ms: u64,
    header_codec: &H,
    display: &mut DisplayLimiter,
    subscribers: &mut Vec<S>,
) -> bool {
    if subscribers.is_empty() || !display.can_send(now, frame.header.sequence, crop_visible) {
        return false;
    }
    let Some(age_ms) = now_ms.checked_sub(frame.candidate.acquired_at_ms) else {
        return false;
    };
    let Some(header) = header_codec.encode_header(frame, age_ms) else {
        return false;
    };
    let message = frame_message(&header, &frame.candidate.bgra);
    if broadcast_frame(subscribers, &message) {
        display.record_sent(now, frame.header.sequence);
        true
    } else {
        false
    }
}

#[derive(Default)]
struct RetryBackoff {
    next: Option<Duration>,
}

impl RetryBackoff {
    fn delay(&mut self) -> Duration {
        let delay = self.next.unwrap_or(RETRY_INITIAL);
        self.next = Some(delay.saturating_mul(2).min(RETRY_MAX).max(RETRY_INITIAL));
        delay
    }

    fn reset(&mut self) {
        self.next = None;
    }
}

trait FrameHeaderCodec {
    fn encode_header(&self, frame: &AdmittedPixels, age_ms: u64) -> Option<[u8; FRAME_HEADER_LEN]>;
}

struct MvpFrameHeaderCodec;

impl FrameHeaderCodec for MvpFrameHeaderCodec {
    fn encode_header(&self, frame: &AdmittedPixels, age_ms: u64) -> Option<[u8; FRAME_HEADER_LEN]> {
        let width = u16::try_from(frame.candidate.width).ok()?;
        let height = u16::try_from(frame.candidate.height).ok()?;
        if width == 0 || height == 0 {
            return None;
        }
        let tight_stride = frame.candidate.width.checked_mul(4)?;
        if frame.candidate.stride != tight_stride
            || frame.header.session_epoch != frame.candidate.session_epoch
            || frame.header.output_id != frame.candidate.output_id
            || frame.header.sequence != frame.candidate.sequence
        {
            return None;
        }
        let expected_len = usize::try_from(frame.candidate.stride)
            .ok()?
            .checked_mul(usize::try_from(frame.candidate.height).ok()?)?;
        if frame.candidate.bgra.len() != expected_len {
            return None;
        }

        let session_epoch = u32::try_from(frame.header.session_epoch).ok()?;
        let calibration_generation = u32::try_from(frame.header.calibration_generation).ok()?;
        let frame_sequence = u32::try_from(frame.header.sequence).ok()?;
        let age_ms = u32::try_from(age_ms).ok()?;
        let mut header = [0_u8; FRAME_HEADER_LEN];
        header[0..4].copy_from_slice(&FRAME_MAGIC.to_le_bytes());
        header[4..6].copy_from_slice(&FRAME_VERSION.to_le_bytes());
        header[6..8].copy_from_slice(&0_u16.to_le_bytes());
        header[8..10].copy_from_slice(&width.to_le_bytes());
        header[10..12].copy_from_slice(&height.to_le_bytes());
        header[12..16].copy_from_slice(&frame.candidate.stride.to_le_bytes());
        header[16..20].copy_from_slice(&session_epoch.to_le_bytes());
        header[20..24].copy_from_slice(&calibration_generation.to_le_bytes());
        header[24..28].copy_from_slice(&frame_sequence.to_le_bytes());
        header[28..32].copy_from_slice(&age_ms.to_le_bytes());
        Some(header)
    }
}

struct WorkerServices<A, R, E, H> {
    analyzer: A,
    risk: R,
    events: E,
    header_codec: H,
    gsi: GsiView,
    resources: ResourceView,
    capture_enabled: bool,
    config: Arc<CaptureConfigStore>,
    proposer: Box<dyn FrameProposer>,
}

struct CaptureHostWorker<S, C, A, R, E, H> {
    source: S,
    controller: Option<C>,
    analyzer: A,
    risk: R,
    events: E,
    header_codec: H,
    gsi: GsiView,
    resources: ResourceView,
    config: Arc<CaptureConfigStore>,
    proposer: Box<dyn FrameProposer>,
    started: Instant,
    capture_enabled: bool,
    source_open: bool,
    grab_buffer: Vec<u8>,
    topbar_buffer: Vec<u8>,
    topbar_reader: Option<crate::topbar_cv::TopbarReader>,
    topbar_session_epoch: Option<u64>,
    next_topbar_sample_at: Instant,
    proposal_buffer: Vec<u8>,
    proposal_search_rect: Option<Rect>,
    proposal_frames_seen: u8,
    proposal_best: Option<(Rect, u16)>,
    #[cfg(feature = "lab")]
    stage_diag_armed_at: Option<Instant>,
    #[cfg(feature = "lab")]
    stage_diag: Option<stage_diag::Report>,
    next_sequence: u64,
    next_open_at: Instant,
    retry: RetryBackoff,
    unsupported_reason: Option<&'static str>,
    user_invalidated: bool,
    lost: bool,
    phase_reason: Option<&'static str>,
    phase_detail: Option<String>,
    paused: bool,
    active_crop: CropOffsets,
    config_revision: u64,
    retry_generation: u64,
    command_generation: u64,
    session_epoch: Option<u64>,
    game_phase: Option<GamePhase>,
    #[cfg(feature = "lab")]
    recorder_snapshot: Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
    draft_mode: bool,
    draft: Arc<Mutex<DraftBarMemory>>,
    draft_references: fn() -> DraftBarMatcher,
    draft_duration: DurationWindow,
    recalibration_pending: bool,
    occlusion: Option<bool>,
    occlusion_rect: Option<Rect>,
    next_occlusion_check: Instant,
    output: Option<OutputInfo>,
    profile_rect: Option<Rect>,
    profile_name: Option<String>,
    environment: Option<Environment>,
    latest_admitted: LatestValue<AdmittedPixels>,
    capture_rate: RateWindow,
    grab_timeouts: RateWindow,
    resource_failure_active: bool,
    grab_total: u64,
    grab_duration: DurationWindow,
    analysis_duration: DurationWindow,
    /// Whole capture cycle and game-window lookup time, for the log summary only.
    cycle_duration: DurationWindow,
    lookup_duration: DurationWindow,
    display: DisplayLimiter,
    next_analysis: Instant,
    next_status: Instant,
    next_resource: Instant,
    last_logged_status: Option<(&'static str, Option<&'static str>)>,
    last_info_summary: Instant,
    last_debug_summary: Instant,
    consecutive_passes: u32,
    last_risk_payload: Option<Value>,
    last_risk_emit_ms: Option<u64>,
    last_risk_sources: Option<RiskSourceState>,
    /// DEC-RISK-DETAIL gate-B admission (S6-4). Only its active alert is critical for UI-008.
    admission: crate::risk_admission::AdmissionGate,
    last_admission_active: bool,
    seen_gsi_event_keys: HashSet<(&'static str, u64)>,
    seen_gsi_epoch: Option<u64>,
    gsi_event_order: VecDeque<(&'static str, u64)>,
    /// Last logged Draft Bar capture state ("started"/"skipped", reason) while in the draft.
    draft_log_state: Option<(&'static str, String)>,
    /// Last logged Draft Bar 5b identified-slot count.
    draft_log_identified: Option<usize>,
    /// Last logged per-slot best scores and when, for the rate-limited score line.
    draft_log_scores: Option<(Vec<u8>, Instant)>,
    /// Last logged roster counts (heroes, colours, lanes, own slot); no names or values.
    draft_log_roster: Option<crate::draft_roster::RosterCounts>,
    /// Last logged Draft Bar identification gate (draft screen known or not) while in the draft.
    draft_log_identify: Option<Option<&'static str>>,
    /// Rate limit of `draft_slot_hero_changed` (per session epoch).
    draft_slot_change_log: SlotChangeLog,
    /// Last logged duplicate-hero slot mask with its session epoch.
    roster_duplicate_log: Option<(Option<u64>, u16)>,
    /// Scoreboard reader: grab buffer (zeroed after each sample), opening edge, read schedule
    /// and held snapshot, the session whose references were requested and the pending build.
    scoreboard_buffer: Vec<u8>,
    scoreboard: crate::scoreboard_reader::ScoreboardTracker,
    scoreboard_refs_epoch: Option<u64>,
    scoreboard_refs_pending: Option<(u64, std::sync::mpsc::Receiver<DraftBarMatcher>)>,
    scoreboard_log: Option<(ScoreboardLog, Instant)>,
    scoreboard_diag: ScoreboardDiag,
    scoreboard_suspect: FalseOpenSuspectLog,
    scoreboard_roster_log: RosterStateLog,
    scoreboard_scores_log: SlotScoresLog,
    scoreboard_conflict_log: RosterConflictLog,
    /// Level digit templates rendered from the installed game fonts: built once in the
    /// background (no retry after a failure); without them levels stay unknown.
    level_templates: fn() -> Option<crate::scoreboard_reader::LevelTemplates>,
    scoreboard_levels: Option<crate::scoreboard_reader::LevelTemplates>,
    scoreboard_levels_requested: bool,
    scoreboard_levels_pending:
        Option<std::sync::mpsc::Receiver<Option<crate::scoreboard_reader::LevelTemplates>>>,
}

/// Counts of one scoreboard read for the rate-limited info log (no ids, names or values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ScoreboardLog {
    merge: Option<crate::draft_roster::ScoreboardMerge>,
    fields: crate::scoreboard_reader::ReadCounts,
    /// The read left the opening confirmed (see `scoreboard_panel_confirmed`).
    confirmed: bool,
}

/// Rate limit and per-opening state of the `scoreboard_false_open_suspect` event: at most one
/// per opening, one per `FALSE_OPEN_SUSPECT_MIN_GAP` and `FALSE_OPEN_SUSPECT_MAX` per session.
#[derive(Debug, Default)]
struct FalseOpenSuspectLog {
    epoch: Option<u64>,
    emitted: u32,
    suppressed: u32,
    last_emit_at: Option<Instant>,
    /// Opening (`openings_total`) already handled, so one event per opening at most.
    handled_opening: Option<u64>,
    current_opening_at: Option<Instant>,
    previous_opening_at: Option<Instant>,
}

const FALSE_OPEN_SUSPECT_MIN_GAP: Duration = Duration::from_secs(2);
const FALSE_OPEN_SUSPECT_MAX: u32 = 200;

/// Rate limit of the `scoreboard_roster_state` event: only after a read that left the opening
/// confirmed, at most one per `ROSTER_STATE_MIN_GAP` and `ROSTER_STATE_MAX` per session epoch.
#[derive(Debug, Default)]
struct RosterStateLog {
    epoch: Option<u64>,
    emitted: u32,
    last_emit_at: Option<Instant>,
}

const ROSTER_STATE_MIN_GAP: Duration = Duration::from_secs(5);
const ROSTER_STATE_MAX: u32 = 120;

impl RosterStateLog {
    fn admit(&mut self, epoch: u64, confirmed: bool, now: Instant) -> bool {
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
struct SlotScoresLog {
    epoch: Option<u64>,
    confirmed: SlotScoresBudget,
    unconfirmed: SlotScoresBudget,
}

/// One kind's share of [`SlotScoresLog`]: lines emitted this session and the last one's time.
#[derive(Debug, Default)]
struct SlotScoresBudget {
    emitted: u32,
    last_emit_at: Option<Instant>,
}

const SLOT_SCORES_MIN_GAP: Duration = Duration::from_secs(5);
const SLOT_SCORES_CONFIRMED_MAX: u32 = 30;
const SLOT_SCORES_UNCONFIRMED_MAX: u32 = 60;

impl SlotScoresLog {
    fn admit(&mut self, epoch: u64, scored_rows: usize, confirmed: bool, now: Instant) -> bool {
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
    fn emitted(&self, confirmed: bool) -> u32 {
        if confirmed {
            self.confirmed.emitted
        } else {
            self.unconfirmed.emitted
        }
    }
}

/// A row the matcher accepted but the roster did not take from this read (duplicate or
/// conflict: `confirmed[slot]` stayed empty although the merge ran) gets reason 3.
fn slot_scores_after_merge(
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
struct RosterConflict {
    row: usize,
    held_hero_id: String,
    read_hero_id: String,
    best: f32,
    margin: f32,
}

/// The conflicts of one merged read: rows coded `RosterRejected` whose slot holds a hero other
/// than the one read. Duplicates (the slot is empty but the hero is held or read elsewhere) are
/// not conflicts. `held` is the roster after the merge (a conflict never changes it).
fn roster_conflicts(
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
struct RosterConflictLog {
    epoch: Option<u64>,
    emitted: u32,
    last_by_row: [Option<Instant>; crate::draft_bar::SLOT_COUNT],
}

const ROSTER_CONFLICT_ROW_GAP: Duration = Duration::from_secs(30);
const ROSTER_CONFLICT_MAX: u32 = 20;

impl RosterConflictLog {
    fn admit(&mut self, epoch: u64, row: usize, now: Instant) -> bool {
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
struct SlotChangeLog {
    epoch: Option<u64>,
    emitted: u32,
}

const SLOT_CHANGE_LOG_MAX: u32 = 60;

impl SlotChangeLog {
    fn admit(&mut self, epoch: u64) -> bool {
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
struct RosterState {
    radiant_known: u8,
    dire_known: u8,
    unknown_mask: u16,
    abstained_mask: u16,
}

impl RosterState {
    fn new(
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
    fn enemy_known(&self, own_side: &str) -> Option<u8> {
        match own_side {
            "radiant" => Some(self.dire_known),
            "dire" => Some(self.radiant_known),
            _ => None,
        }
    }
}

impl FalseOpenSuspectLog {
    fn bind(&mut self, epoch: u64) {
        if self.epoch != Some(epoch) {
            *self = Self {
                epoch: Some(epoch),
                ..Self::default()
            };
        }
    }

    fn opened(&mut self, now: Instant) {
        self.previous_opening_at = self.current_opening_at.replace(now);
    }

    /// Whether to emit for `opening` now; counts a suppressed one. Marks the opening handled.
    fn admit(&mut self, opening: u64, now: Instant) -> bool {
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

fn join_csv(values: &[i64]) -> String {
    values
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Numbers-only fields of one `scoreboard_false_open_suspect` event (no pixels, ids or names).
#[derive(Debug, Clone, PartialEq)]
struct FalseOpenSuspect {
    opening: u64,
    opening_age_ms: i64,
    since_previous_opening_ms: i64,
    reads_in_opening: u32,
    hero_rows: usize,
    rows_pass: usize,
    rows_clear: usize,
    /// Per row 0-9: gap-strip luminance mean (rounded), -1 when masked.
    row_mean: Vec<i64>,
    /// Per row 0-9: gap-strip luminance standard deviation x10 (rounded), -1 when masked.
    row_sd_x10: Vec<i64>,
    /// Per row 0-9: `pass`, `fail_mean`, `fail_sd`, `fail_mean_sd` or `masked`.
    row_rule: Vec<&'static str>,
}

impl FalseOpenSuspect {
    fn new(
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
struct PanelStripCsv {
    mean: String,
    sd_x10: String,
}

impl PanelStripCsv {
    fn new(stats: &[crate::scoreboard_reader::PanelRowStat; SLOT_COUNT]) -> Self {
        let suspect = FalseOpenSuspect::new(stats, 0, 0, 0, Duration::ZERO, None);
        Self {
            mean: join_csv(&suspect.row_mean),
            sd_x10: join_csv(&suspect.row_sd_x10),
        }
    }
}

impl<S, C, A, R, E, H> CaptureHostWorker<S, C, A, R, E, H>
where
    S: FrameSource,
    C: CaptureAccess,
    A: FrameAnalyzer,
    R: RiskAccess,
    E: EventSink,
    H: FrameHeaderCodec,
{
    fn new(source: S, services: WorkerServices<A, R, E, H>, now: Instant) -> Self {
        let (config, config_revision, retry_generation, commands) = services.config.snapshot();
        Self {
            source,
            controller: None,
            analyzer: services.analyzer,
            risk: services.risk,
            events: services.events,
            header_codec: services.header_codec,
            gsi: services.gsi,
            resources: services.resources,
            config: services.config,
            proposer: services.proposer,
            started: now,
            capture_enabled: services.capture_enabled,
            source_open: false,
            grab_buffer: Vec::new(),
            topbar_buffer: Vec::new(),
            topbar_reader: None,
            topbar_session_epoch: None,
            next_topbar_sample_at: now,
            proposal_buffer: Vec::new(),
            proposal_search_rect: None,
            proposal_frames_seen: 0,
            proposal_best: None,
            #[cfg(feature = "lab")]
            stage_diag_armed_at: None,
            #[cfg(feature = "lab")]
            stage_diag: None,
            next_sequence: 0,
            next_open_at: now,
            retry: RetryBackoff::default(),
            unsupported_reason: None,
            user_invalidated: false,
            lost: false,
            phase_reason: None,
            phase_detail: None,
            paused: false,
            active_crop: config.crop,
            config_revision,
            retry_generation,
            command_generation: commands.generation,
            session_epoch: None,
            game_phase: None,
            #[cfg(feature = "lab")]
            recorder_snapshot: None,
            draft_mode: false,
            draft: Arc::new(Mutex::new(DraftBarMemory::default())),
            draft_references: DraftBarMatcher::empty,
            draft_duration: DurationWindow::default(),
            recalibration_pending: false,
            occlusion: None,
            occlusion_rect: None,
            next_occlusion_check: now,
            output: None,
            profile_rect: None,
            profile_name: None,
            environment: None,
            latest_admitted: LatestValue::new(),
            capture_rate: {
                let mut rate = RateWindow::default();
                rate.start(now);
                rate
            },
            grab_timeouts: {
                let mut rate = RateWindow::default();
                rate.start(now);
                rate
            },
            resource_failure_active: false,
            grab_total: 0,
            grab_duration: DurationWindow::default(),
            analysis_duration: DurationWindow::default(),
            cycle_duration: DurationWindow::default(),
            lookup_duration: DurationWindow::default(),
            display: DisplayLimiter::new(now),
            next_analysis: now,
            next_status: now,
            next_resource: now,
            last_logged_status: None,
            last_info_summary: now,
            last_debug_summary: now,
            consecutive_passes: 0,
            last_risk_payload: None,
            last_risk_emit_ms: None,
            last_risk_sources: None,
            admission: crate::risk_admission::AdmissionGate::new(),
            last_admission_active: false,
            seen_gsi_event_keys: HashSet::new(),
            gsi_event_order: VecDeque::new(),
            seen_gsi_epoch: None,
            draft_log_state: None,
            draft_log_identified: None,
            draft_log_scores: None,
            draft_log_roster: None,
            draft_log_identify: None,
            draft_slot_change_log: SlotChangeLog::default(),
            roster_duplicate_log: None,
            scoreboard_buffer: Vec::new(),
            scoreboard: crate::scoreboard_reader::ScoreboardTracker::default(),
            scoreboard_refs_epoch: None,
            scoreboard_refs_pending: None,
            scoreboard_log: None,
            scoreboard_diag: ScoreboardDiag::default(),
            scoreboard_suspect: FalseOpenSuspectLog::default(),
            scoreboard_roster_log: RosterStateLog::default(),
            scoreboard_scores_log: SlotScoresLog::default(),
            scoreboard_conflict_log: RosterConflictLog::default(),
            level_templates: || None,
            scoreboard_levels: None,
            scoreboard_levels_requested: false,
            scoreboard_levels_pending: None,
        }
    }

    /// Per-slot best match score (hundredths) and reason, on change and at most every 5 s, so a
    /// live test shows how close 5b matching gets. No hero names.
    fn log_draft_scores(&mut self, frame: bool) {
        const SCORE_LOG_INTERVAL: Duration = Duration::from_secs(5);
        if !frame {
            return;
        }
        let Some(slots) = lock(&self.draft).slot_scores() else {
            return;
        };
        let scores: Vec<u8> = slots.iter().map(|(score, _, _)| *score).collect();
        let now = Instant::now();
        if self.draft_log_scores.as_ref().is_some_and(|(last, at)| {
            *last == scores || now.saturating_duration_since(*at) < SCORE_LOG_INTERVAL
        }) {
            return;
        }
        // The logger keeps scalar fields only, so the ten values are space-separated strings.
        let join = |values: Vec<String>| values.join(" ");
        crate::log_info!(
            "capture_host",
            "draft_bar_scores",
            "draft bar 5b best score per slot",
            scores = join(scores.iter().map(u8::to_string).collect()),
            margins = join(
                slots
                    .iter()
                    .map(|(_, margin, _)| margin.to_string())
                    .collect()
            ),
            reasons = join(
                slots
                    .iter()
                    .map(|(_, _, reason)| (*reason).to_owned())
                    .collect()
            ),
            threshold = 82,
            margin_threshold = 8
        );
        self.draft_log_scores = Some((scores, now));
    }

    /// Info logs for the live draft, on change only: capture started or skipped with the
    /// first blocking reason, and the Draft Bar 5b identified-slot count. Reasons are codes or
    /// geometry text; hero names, pixels and identifiers never reach the log.
    fn log_draft_capture(&mut self, gsi: Option<&GsiSnapshot>) {
        let in_draft = gsi.is_some_and(|snapshot| snapshot.game_phase == Some(GamePhase::Draft));
        if !in_draft {
            if self.draft_log_state.take().is_some() {
                crate::log_info!(
                    "capture_host",
                    "draft_capture_ended",
                    "draft bar capture ended with the draft phase"
                );
            }
            self.draft_log_identified = None;
            self.draft_log_scores = None;
            self.draft_log_roster = None;
            self.draft_log_identify = None;
            return;
        }
        if let Some(snapshot) = gsi.filter(|snapshot| draft_gate(snapshot).is_ok()) {
            if self.draft_log_identify != Some(snapshot.draft_screen) {
                crate::log_info!(
                    "capture_host",
                    "draft_identify_gate",
                    "draft bar identification gate changed (frames are scored only on the hero-selection and strategy-time screens)",
                    identify = snapshot.draft_screen.is_some(),
                    draft_screen = snapshot.draft_screen.unwrap_or("none")
                );
                self.draft_log_identify = Some(snapshot.draft_screen);
            }
        }
        let (frame, detail, identified) = {
            let memory = lock(&self.draft);
            let (frame, detail, identified) = memory.log_summary();
            (frame, detail.map(str::to_owned), identified)
        };
        let state = match gsi.map(draft_gate) {
            Some(Err(reason)) => ("skipped", reason.to_owned()),
            None => ("skipped", "no_gsi".to_owned()),
            Some(Ok(_)) => match detail {
                Some(reason) => ("skipped", reason),
                None if frame => ("started", String::new()),
                None => ("skipped", "awaiting_frame".to_owned()),
            },
        };
        if self.draft_log_state.as_ref() != Some(&state) {
            if state.0 == "started" {
                crate::log_info!(
                    "capture_host",
                    "draft_capture_started",
                    "draft bar capture started"
                );
            } else {
                crate::log_info!(
                    "capture_host",
                    "draft_capture_skipped",
                    "draft bar capture skipped",
                    reason = state.1.clone()
                );
            }
            self.draft_log_state = Some(state);
        }
        if frame && self.draft_log_identified != Some(identified) {
            crate::log_info!(
                "capture_host",
                "draft_bar_identified",
                "draft bar 5b identified slots changed",
                identified = identified,
                slots = 10
            );
            self.draft_log_identified = Some(identified);
        }
        self.log_draft_scores(frame);
        let counts = lock(&self.draft).roster().counts();
        if frame && self.draft_log_roster != Some(counts) {
            crate::log_info!(
                "capture_host",
                "draft_roster_changed",
                "draft slot roster changed",
                heroes = counts.heroes,
                colours = counts.colours,
                lanes = counts.lanes,
                own_slot_known = counts.own_slot_known
            );
            self.draft_log_roster = Some(counts);
        }
    }

    fn run(&mut self) {
        let mut deadline = Instant::now();
        let mut waiter = DeadlineWaiter::new();
        while !HOST_STOP.load(Ordering::Acquire) {
            let now = Instant::now();
            let now_ms = self.elapsed_ms(now);
            if catch_unwind(AssertUnwindSafe(|| self.cycle_at(now, now_ms))).is_err() {
                crate::log_error!(
                    "capture_host",
                    "capture_loop_panicked",
                    "capture cycle panicked"
                );
                self.handle_panic(now, now_ms);
            }
            let cycle_finished = Instant::now();
            self.cycle_duration.record(
                cycle_finished,
                cycle_finished.saturating_duration_since(now),
            );
            let config = self.config.get();
            let period = if config.paused
                || !self.capture_enabled
                || !game_phase_allows_capture(self.game_phase)
                || self.occlusion == Some(true)
                || self.user_invalidated
                || !self.source_open
                || self.unsupported_reason.is_some()
            {
                ANALYSIS_INTERVAL
            } else {
                display_interval(config.display_fps).unwrap_or(ANALYSIS_INTERVAL)
            };
            deadline = next_deadline(deadline, Instant::now(), period);
            waiter.wait_until(deadline);
        }
        lock(&self.draft).observe(None, true, false);
        self.close_source("app_exit");
    }

    fn elapsed_ms(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.started)
            .as_millis()
            .min(u128::from(u64::MAX)) as u64
    }

    fn cycle_at(&mut self, now: Instant, now_ms: u64) {
        let config = self.invalidate_for_user(now_ms);
        if let Some(interval) = display_interval(config.display_fps) {
            self.display.set_interval(interval);
        }
        self.paused = config.paused;
        #[cfg(feature = "lab")]
        let (gsi, recorder_snapshot) =
            catch_unwind(AssertUnwindSafe(|| self.gsi.read_with_minimap_recorder()))
                .map(|(snapshot, recorder)| (Some(snapshot), recorder))
                .unwrap_or((None, None));
        #[cfg(feature = "lab")]
        {
            self.recorder_snapshot = recorder_snapshot;
        }
        #[cfg(not(feature = "lab"))]
        let gsi = catch_unwind(AssertUnwindSafe(|| self.gsi.read())).ok();
        let was_game_capture_allowed = game_phase_allows_capture(self.game_phase);
        self.game_phase = gsi.as_ref().and_then(|snapshot| snapshot.game_phase);
        let observed_topbar_epoch = gsi.as_ref().and_then(|snapshot| snapshot.session_epoch);
        if observed_topbar_epoch != self.topbar_session_epoch {
            self.clear_topbar("epoch_changed", true);
            self.topbar_session_epoch = observed_topbar_epoch;
        }
        if self.game_phase == Some(GamePhase::PostGame) {
            self.clear_topbar("match_ended", true);
            self.topbar_session_epoch = None;
        }
        let game_capture_allowed = game_phase_allows_capture(self.game_phase);
        let draft_epoch = gsi.as_ref().and_then(draft_epoch);
        let draft_mode = draft_epoch.is_some();
        {
            let mut draft = lock(&self.draft);
            draft.observe(
                gsi.as_ref().and_then(|snapshot| snapshot.session_epoch),
                self.game_phase == Some(GamePhase::PostGame),
                draft_mode,
            );
            draft.set_own(
                gsi.as_ref().and_then(|snapshot| snapshot.own_side),
                gsi.as_ref()
                    .and_then(|snapshot| snapshot.own_hero_key.clone()),
            );
        }
        if self.draft_mode != draft_mode {
            if self.source_open {
                self.close_source("capture_region_changed");
            }
            self.next_open_at = now;
            self.retry.reset();
            self.phase_detail = None;
            self.draft_duration = DurationWindow::default();
        }
        self.draft_mode = draft_mode;
        if !game_capture_allowed || !was_game_capture_allowed {
            self.recalibration_pending = true;
            self.clear_frames();
        }
        if !game_capture_allowed {
            if !draft_mode {
                self.phase_detail = None;
            }
            self.set_occlusion(None);
            self.occlusion_rect = None;
            if !draft_mode && self.source_open {
                self.close_source("game_phase_blocked");
            }
            self.proposal_search_rect = None;
            self.proposal_frames_seen = 0;
            self.proposal_best = None;
            if config.proposal_status == ProposalStatus::Searching {
                self.config.set_proposal(None, ProposalStatus::None);
            }
        }
        if let Some(epoch) = draft_epoch {
            let draft_started = Instant::now();
            if !self.capture_enabled || self.paused || self.user_invalidated {
                let reason = if !self.capture_enabled {
                    "capture_disabled"
                } else if self.paused {
                    "paused"
                } else {
                    "capture_invalidated"
                };
                lock(&self.draft).withdraw(Some(reason.to_owned()));
                if self.source_open {
                    self.close_source("draft_capture_disabled");
                }
            } else {
                self.capture_draft(now, epoch);
                let finished = Instant::now();
                self.draft_duration
                    .record(finished, finished.saturating_duration_since(draft_started));
            }
        } else if self.paused
            || !self.capture_enabled
            || self.user_invalidated
            || !game_capture_allowed
        {
            self.clear_frames();
        } else {
            self.ensure_source(now);
            if self.source_open {
                self.refresh_capture_profile(now, now_ms, gsi.as_ref());
                if self.source_open {
                    self.update_occlusion(now);
                }
                if self.source_open && self.occlusion != Some(true) && !self.recalibration_pending {
                    self.start_proposal_if_requested();
                    let proposal_grab_due = self.proposal_search_rect.is_some();
                    if proposal_grab_due {
                        self.capture_proposal_frame(now, now_ms);
                    }
                    if !proposal_grab_due
                        && self.unsupported_reason.is_none()
                        && self.session_epoch.is_some()
                    {
                        self.capture_one(now, now_ms, gsi.as_ref());
                    }
                }
            }
        }
        self.scoreboard_watchdog(now, gsi.as_ref());
        self.update_dead_enemy_marks(now_ms, gsi.as_ref());
        self.log_draft_capture(gsi.as_ref());
        self.log_roster_duplicates(gsi.as_ref());

        if now >= self.next_analysis {
            self.analysis_tick(now_ms, gsi.as_ref());
            self.next_analysis = next_deadline(self.next_analysis, now, ANALYSIS_INTERVAL);
        }
        self.publish_frame(now, now_ms);
        if now >= self.next_status {
            self.publish_status(now, now_ms);
            self.next_status = next_deadline(self.next_status, now, STATUS_INTERVAL);
        }
        if now >= self.next_resource {
            self.publish_resource(now, now_ms);
            self.next_resource = next_deadline(self.next_resource, now, RESOURCE_INTERVAL);
        }
    }

    /// Consume one coherent command snapshot; never write an observed invalidation
    /// back into the store, since a newer retry may already have cleared it.
    fn invalidate_for_user(&mut self, now_ms: u64) -> CaptureConfig {
        let (config, revision, retry_generation, commands) = self.config.snapshot();
        if retry_generation != self.retry_generation {
            self.retry_generation = retry_generation;
            self.user_invalidated = false;
            self.unsupported_reason = None;
            self.profile_rect = None;
            self.clear_frames();
            if let Some(controller) = self.controller.as_mut() {
                controller.invalidate_user(now_ms);
            }
            self.lost = false;
            self.phase_reason = Some("calibrating");
            self.phase_detail = None;
            self.next_open_at = self
                .started
                .checked_add(Duration::from_millis(now_ms))
                .unwrap_or(self.started);
            self.proposal_search_rect = None;
            self.proposal_best = None;
            self.proposal_frames_seen = 0;
            if config.proposal_status == ProposalStatus::Searching {
                self.config.set_proposal(None, ProposalStatus::None);
            }
        }
        if commands.invalidated
            && (!self.user_invalidated || commands.generation != self.command_generation)
        {
            if let Some(controller) = self.controller.as_mut() {
                controller.invalidate_user(now_ms);
            }
            self.clear_frames();
        }
        self.user_invalidated = commands.invalidated;
        self.command_generation = commands.generation;

        if revision != self.config_revision {
            if config.crop != self.active_crop {
                self.profile_rect = None;
                self.clear_frames();
                self.proposal_search_rect = None;
                self.proposal_frames_seen = 0;
                self.proposal_best = None;
                if config.proposal_status == ProposalStatus::Searching {
                    self.config.set_proposal(None, ProposalStatus::None);
                }
            }
            self.active_crop = config.crop;
            self.config_revision = revision;
        }
        self.paused = config.paused;
        config
    }

    fn ensure_source(&mut self, now: Instant) {
        if self.source_open || now < self.next_open_at {
            return;
        }
        self.phase_reason = Some("reopening");
        self.phase_detail = None;
        match self.source.open() {
            Ok(()) => {
                self.source_open = true;
                self.output = self.source.output();
                self.phase_reason = Some("calibrating");
                crate::log_info!("capture_host", "grabber_opened", "frame grabber opened");
            }
            Err(error) => {
                crate::log_warn!(
                    "capture_host",
                    "grabber_open_failed",
                    format!("{error:?}"),
                    error = format!("{error:?}")
                );
                self.mark_lost(now);
                self.unsupported_reason = match error {
                    OpenError::NoGameWindow => Some("no_game_window"),
                    OpenError::Unsupported(message) => {
                        self.phase_detail = Some(message);
                        Some("capture_unavailable")
                    }
                    OpenError::Os(_) => None,
                };
                self.schedule_retry(now);
            }
        }
    }

    fn schedule_retry(&mut self, now: Instant) {
        let delay = self.retry.delay();
        self.next_open_at = now + delay;
    }

    fn close_source(&mut self, reason: &'static str) {
        let was_open = self.source_open;
        self.source.close();
        self.source_open = false;
        if was_open {
            crate::log_info!(
                "capture_host",
                "grabber_closed",
                "frame grabber closed",
                reason = reason
            );
        }
    }

    fn mark_lost(&mut self, now: Instant) {
        self.lost = true;
        self.phase_reason = Some("reopening");
        let now_ms = self.elapsed_ms(now);
        if let Some(controller) = self.controller.as_mut() {
            controller.record_cycle(now_ms, CycleOutcome::AccessLost);
        }
        self.clear_frames();
    }

    fn refresh_capture_profile(&mut self, now: Instant, now_ms: u64, gsi: Option<&GsiSnapshot>) {
        self.invalidate_for_user(now_ms);
        let Some(output) = self.source.output() else {
            self.clear_topbar("output_unavailable", true);
            self.mark_lost(now);
            self.close_source("output_unavailable");
            self.schedule_retry(now);
            return;
        };
        self.phase_detail = None;
        let lookup_started = Instant::now();
        let window_rect = self.source.game_window();
        let lookup_finished = Instant::now();
        self.lookup_duration.record(
            lookup_finished,
            lookup_finished.saturating_duration_since(lookup_started),
        );
        let Some(window_rect) = window_rect else {
            self.unsupported_reason = Some("no_game_window");
            self.clear_topbar("no_game_window", true);
            self.clear_frames();
            return;
        };
        let Some((rect, profile)) = self.source.profile_rect(&output) else {
            self.unsupported_reason = Some("unsupported_resolution");
            self.clear_topbar("unsupported_output", true);
            self.profile_rect = None;
            self.profile_name = None;
            self.config.clear_profile();
            self.clear_frames();
            // OutputInfo is cached by the native grabber. Reopen after backoff so a
            // restored resolution/DPI can be observed without restarting the app.
            self.close_source("unsupported_resolution");
            self.schedule_retry(now);
            return;
        };
        let (config, geometry_changed) = self.config.set_profile(rect, output);
        if geometry_changed && self.proposal_search_rect.is_some() {
            self.proposal_search_rect = None;
            self.proposal_frames_seen = 0;
            self.proposal_best = None;
            self.config.set_proposal(None, ProposalStatus::NotFound);
        }
        let Some(effective_rect) = config.effective_rect.map(Rect::from) else {
            self.unsupported_reason = Some("crop_out_of_bounds");
            self.clear_topbar("unsupported_output", true);
            self.profile_rect = None;
            self.profile_name = Some(profile);
            self.clear_frames();
            return;
        };
        let was_unsupported = self.unsupported_reason.is_some();

        self.unsupported_reason = None;
        if was_unsupported {
            self.phase_reason = Some("calibrating");
        }
        let environment = Environment {
            output: kohbor_capture::OutputGeometry {
                output_id: output.output_id,
                width: output.width,
                height: output.height,
                dpi: output.dpi,
            },
            monitor_id: output.output_id,
            window_rect,
            minimap_layout: profile.clone(),
        };
        self.output = Some(output);
        let new_rect = self.profile_rect != Some(effective_rect);
        let new_profile = self.profile_name.as_deref() != Some(profile.as_str());
        let new_environment = self.environment.as_ref() != Some(&environment);
        let changed = self.recalibration_pending
            || was_unsupported
            || new_rect
            || new_profile
            || new_environment;
        self.profile_rect = Some(effective_rect);
        self.profile_name = Some(profile.clone());

        let next_epoch = gsi.and_then(|snapshot| snapshot.session_epoch);
        if next_epoch != self.session_epoch {
            self.session_epoch = next_epoch;
            self.clear_frames();
            self.consecutive_passes = 0;
            if let (Some(controller), Some(epoch)) = (self.controller.as_mut(), next_epoch) {
                controller.set_session_epoch(epoch);
            }
        }
        let Some(session_epoch) = next_epoch else {
            self.environment = Some(environment);
            self.clear_topbar("session_unknown", true);
            self.clear_frames();
            return;
        };

        if self.controller.is_none() {
            self.controller = Some(C::new(session_epoch));
        }
        let Some(controller) = self.controller.as_mut() else {
            return;
        };
        if changed {
            controller.observe_environment(&environment);
            if !controller.begin(environment.clone(), effective_rect, profile) {
                self.unsupported_reason = Some("crop_out_of_bounds");
                self.clear_frames();
                return;
            }
            self.recalibration_pending = false;
            self.phase_reason = Some("calibrating");
            self.clear_frames();
            self.consecutive_passes = 0;
        } else if matches!(
            controller.calibration_phase(),
            CalibrationPhase::Uncalibrated | CalibrationPhase::RecalibrationNeeded
        ) {
            if !controller.begin(environment.clone(), effective_rect, profile) {
                self.unsupported_reason = Some("crop_out_of_bounds");
                self.clear_frames();
                return;
            }
            self.consecutive_passes = 0;
        }
        self.environment = Some(environment);
    }

    /// Structural validation mode. The untouched v3 default crop includes the grey HUD frame and
    /// uses the border-based Framed check. The v2 inner profile and any crop the user has moved
    /// or resized may exclude the frame, so they use texture-only Inner validation; the user's
    /// "confirm layout" click is then the real check that the rectangle is the map.
    fn structural_mode(&self) -> StructuralMode {
        if self.profile_name.as_deref() == Some(INNER_PROFILE_NAME)
            || self.active_crop != CropOffsets::default()
        {
            StructuralMode::Inner
        } else {
            StructuralMode::Framed
        }
    }

    /// Arms the in-memory stage observer for the next ordinary Auto-find request (Lab only).
    #[cfg(feature = "lab")]
    #[allow(dead_code)]
    pub(crate) fn arm_stage_diagnostic(&mut self, now: Instant) {
        self.stage_diag_armed_at = Some(now);
    }

    #[cfg(feature = "lab")]
    #[allow(dead_code)]
    pub(crate) fn stage_report(&self) -> Option<&stage_diag::Report> {
        self.stage_diag.as_ref()
    }

    #[cfg(feature = "lab")]
    fn diag_begin_request(&mut self) {
        let armed = self
            .stage_diag_armed_at
            .take()
            .is_some_and(|at| at.elapsed() <= Duration::from_secs(stage_diag::ARM_TTL_SECS));
        self.stage_diag = armed.then(stage_diag::Report::default);
    }

    #[cfg(feature = "lab")]
    fn diag_request(&mut self, outcome: stage_diag::RequestOutcome) {
        if let Some(report) = self.stage_diag.as_mut() {
            report.request = Some(outcome);
            if outcome != stage_diag::RequestOutcome::Started {
                report.finished = true;
            }
        }
    }

    #[cfg(feature = "lab")]
    fn diag_active(&self) -> bool {
        self.stage_diag
            .as_ref()
            .is_some_and(|report| !report.finished)
    }

    #[cfg(feature = "lab")]
    fn diag_blocked(&mut self, blocked: stage_diag::Blocked) {
        if let Some(report) = self.stage_diag.as_mut().filter(|report| !report.finished) {
            report.last_blocked = Some(blocked);
        }
    }

    #[cfg(feature = "lab")]
    fn diag_push(
        &mut self,
        outcome: stage_diag::AttemptOutcome,
        cv: Option<kohbor_minimap_cv::StageTrace>,
    ) {
        if let Some(report) = self.stage_diag.as_mut().filter(|report| !report.finished) {
            if report.attempts.len() < stage_diag::MAX_ATTEMPTS {
                report.attempts.push(stage_diag::Attempt { outcome, cv });
            }
        }
    }

    #[cfg(feature = "lab")]
    fn diag_finish(&mut self, found: bool) {
        if let Some(report) = self.stage_diag.as_mut() {
            report.finished = true;
            report.found = found;
        }
    }

    /// The only call site of the proposer. Without the `lab` feature this is the original call.
    #[cfg(not(feature = "lab"))]
    fn run_proposer(&mut self, width: u32, height: u32, stride: u32) -> Option<FrameProposal> {
        self.proposer
            .propose(&self.proposal_buffer, width, height, stride)
    }

    #[cfg(feature = "lab")]
    fn run_proposer(&mut self, width: u32, height: u32, stride: u32) -> Option<FrameProposal> {
        if !self.diag_active() {
            return self
                .proposer
                .propose(&self.proposal_buffer, width, height, stride);
        }
        let mut trace = kohbor_minimap_cv::StageTrace::default();
        let proposal =
            self.proposer
                .propose_traced(&self.proposal_buffer, width, height, stride, &mut trace);
        let outcome = match proposal {
            None => stage_diag::AttemptOutcome::Cv(trace.terminal(false)),
            Some(found) if found.confidence_milli <= CROP_PROPOSAL_MIN_CONFIDENCE => {
                stage_diag::AttemptOutcome::ConfidenceRecheckFailed
            }
            Some(found) => match (self.proposal_search_rect, self.output) {
                (Some(search), Some(output))
                    if absolute_proposal(search, output, found).is_some() =>
                {
                    stage_diag::AttemptOutcome::Candidate
                }
                _ => stage_diag::AttemptOutcome::GeometryRejected,
            },
        };
        self.diag_push(outcome, Some(trace));
        proposal
    }

    fn start_proposal_if_requested(&mut self) {
        if !self.config.take_proposal_request() {
            return;
        }
        #[cfg(feature = "lab")]
        self.diag_begin_request();
        let config = self.config.get();
        let Some(profile) = config.profile_rect.map(Rect::from) else {
            #[cfg(feature = "lab")]
            self.diag_request(stage_diag::RequestOutcome::NoProfile);
            self.config.set_proposal(None, ProposalStatus::NotFound);
            return;
        };
        let Some(output) = self.output.or_else(|| self.source.output()) else {
            #[cfg(feature = "lab")]
            self.diag_request(stage_diag::RequestOutcome::NoOutput);
            self.config.set_proposal(None, ProposalStatus::NotFound);
            return;
        };
        let Some(search) = inflated_search_rect(profile, output) else {
            #[cfg(feature = "lab")]
            self.diag_request(stage_diag::RequestOutcome::NoSearchRect);
            self.config.set_proposal(None, ProposalStatus::NotFound);
            return;
        };
        #[cfg(feature = "lab")]
        {
            self.diag_request(stage_diag::RequestOutcome::Started);
            if let Some(report) = self.stage_diag.as_mut() {
                report.output = Some((output.width, output.height));
                report.search = Some((search.x, search.y, search.width, search.height));
            }
        }
        self.proposal_search_rect = Some(search);
        self.proposal_frames_seen = 0;
        self.proposal_best = None;
    }

    fn capture_proposal_frame(&mut self, now: Instant, now_ms: u64) {
        let command_generation = self.config.command_generation.load(Ordering::Acquire);
        if !game_phase_allows_capture(self.game_phase)
            || self.recalibration_pending
            || self.paused
            || self.user_invalidated
            || command_generation != self.command_generation
        {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::PhaseOrInvalidated);
            self.clear_frames();
            return;
        }
        if self.occlusion == Some(true) {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::Occluded);
            return;
        }
        let (Some(search_rect), Some(output)) = (self.proposal_search_rect, self.output) else {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::NoSearchRegion);
            return;
        };
        if self.proposal_frames_seen >= CROP_SEARCH_MAX_FRAMES {
            self.finish_proposal_search();
            return;
        }
        self.proposal_buffer.clear();
        self.proposal_frames_seen = self.proposal_frames_seen.saturating_add(1);
        let grab_started = Instant::now();
        let result = self
            .source
            .grab(search_rect, CAPTURE_TIMEOUT_MS, &mut self.proposal_buffer);
        let grab_finished = Instant::now();
        self.grab_duration.record(
            grab_finished,
            grab_finished.saturating_duration_since(grab_started),
        );
        if self.config.command_generation.load(Ordering::Acquire) != command_generation {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::PhaseOrInvalidated);
            self.clear_frames();
            return;
        }
        match result {
            Grab::Frame {
                width,
                height,
                stride,
                ..
            } => {
                let expected_len = usize::try_from(height)
                    .ok()
                    .and_then(|height| height.checked_mul(stride as usize));
                #[cfg(feature = "lab")]
                if !(width == search_rect.width
                    && height == search_rect.height
                    && stride == width.saturating_mul(4)
                    && expected_len == Some(self.proposal_buffer.len()))
                {
                    self.diag_push(stage_diag::AttemptOutcome::FrameShapeMismatch, None);
                }
                if width == search_rect.width
                    && height == search_rect.height
                    && stride == width.saturating_mul(4)
                    && expected_len == Some(self.proposal_buffer.len())
                {
                    self.record_grab(now);
                    self.retry.reset();
                    if let Some(proposal) = self.run_proposer(width, height, stride) {
                        if proposal.confidence_milli > CROP_PROPOSAL_MIN_CONFIDENCE {
                            if let Some(absolute) = absolute_proposal(search_rect, output, proposal)
                            {
                                let replace = self.proposal_best.is_none_or(|(_, confidence)| {
                                    confidence < proposal.confidence_milli
                                });
                                if replace {
                                    self.proposal_best =
                                        Some((absolute, proposal.confidence_milli));
                                }
                            }
                        }
                    }
                }
            }
            Grab::Timeout => {
                #[cfg(feature = "lab")]
                self.diag_push(stage_diag::AttemptOutcome::Timeout, None);
                self.grab_timeouts.record(now);
                if let Some(controller) = self.controller.as_mut() {
                    controller.record_cycle(now_ms, CycleOutcome::HealthyTimeout);
                }
            }
            Grab::AccessLost | Grab::Failed(_) => {
                #[cfg(feature = "lab")]
                {
                    self.diag_push(stage_diag::AttemptOutcome::AccessLost, None);
                    self.diag_finish(false);
                }
                self.config.set_proposal(None, ProposalStatus::NotFound);
                self.proposal_search_rect = None;
                if let Some(controller) = self.controller.as_mut() {
                    controller.record_cycle(now_ms, CycleOutcome::AccessLost);
                }
                self.close_source("proposal_capture_lost");
                self.schedule_retry(now);
                self.lost = true;
                self.phase_reason = Some("access_lost");
                self.clear_frames();
                return;
            }
        }
        if self.proposal_frames_seen >= CROP_SEARCH_MAX_FRAMES {
            self.finish_proposal_search();
        }
    }

    fn finish_proposal_search(&mut self) {
        let proposal = self.proposal_best.take().map(|(rect, _)| rect);
        let status = if proposal.is_some() {
            ProposalStatus::Found
        } else {
            ProposalStatus::NotFound
        };
        #[cfg(feature = "lab")]
        self.diag_finish(proposal.is_some());
        self.config.set_proposal(proposal, status);
        self.proposal_search_rect = None;
        self.proposal_frames_seen = 0;
    }

    fn record_grab(&mut self, now: Instant) {
        self.capture_rate.record(now);
        self.grab_total = self.grab_total.saturating_add(1);
    }

    fn capture_draft(&mut self, now: Instant, epoch: u64) {
        let draft = self.draft.clone();
        if !self.source_open && now < self.next_open_at {
            return;
        }
        self.ensure_source(now);
        if !self.source_open {
            let reason = self
                .phase_detail
                .as_deref()
                .or(self.unsupported_reason)
                .unwrap_or("capture_reopening");
            lock(&draft).withdraw(Some(reason.to_owned()));
            return;
        }
        let Some(output) = self.source.output() else {
            lock(&draft).withdraw(Some("output_unavailable".to_owned()));
            self.close_source("output_unavailable");
            self.schedule_retry(now);
            return;
        };
        let geometry = if output.dpi == 96 {
            draft_bar_geometry(output.width, output.height, 100).map_err(|err| err.reason)
        } else {
            Err(format!(
                "Draft bar requires 96 DPI (100%). Observed {} DPI at {}x{}",
                output.dpi, output.width, output.height
            ))
        };
        let geometry = match geometry {
            Ok(geometry) => geometry,
            Err(reason) => {
                lock(&draft).withdraw(Some(reason));
                self.close_source("draft_output_unsupported");
                self.schedule_retry(now);
                return;
            }
        };
        let Some(window) = self.source.game_window() else {
            lock(&draft).withdraw(Some("no_game_window".to_owned()));
            return;
        };
        if self.source.output_screen_rect() != Some(window) {
            lock(&draft).withdraw(Some("draft_window_not_aligned".to_owned()));
            self.close_source("draft_window_not_aligned");
            self.schedule_retry(now);
            return;
        }
        let rect = geometry.strip_rect;
        if self.source.crop_occluded(rect) != Some(false) {
            lock(&draft).withdraw(Some("draft_window_visibility_unconfirmed".to_owned()));
            return;
        }
        if lock(&draft).needs_references() {
            let matcher = (self.draft_references)();
            lock(&draft).install_references(matcher);
            // Recheck geometry and GSI on the next cycle after reading the archive.
            return;
        }
        let command_generation = self.command_generation;
        let mut scratch = DraftPixels::default();
        let started = Instant::now();
        let result = self.source.grab(rect, CAPTURE_TIMEOUT_MS, &mut scratch.0);
        let finished = Instant::now();
        self.grab_duration
            .record(finished, finished.saturating_duration_since(started));
        match result {
            Grab::Frame {
                width,
                height,
                stride,
                ..
            } if width == rect.width
                && height == rect.height
                && stride == width * 4
                && scratch.0.len() == (stride * height) as usize =>
            {
                let fresh = self.gsi.read();
                if draft_epoch(&fresh) == Some(epoch)
                    && self.config.command_generation.load(Ordering::Acquire) == command_generation
                    && !self.config.get().paused
                    && !HOST_STOP.load(Ordering::Acquire)
                    && self.source.game_window() == Some(window)
                    && self.source.crop_occluded(rect) == Some(false)
                {
                    // Owner 2026-12-11: score and merge only hero-selection and strategy-time
                    // frames. TEAM_SHOWCASE frames are kept for display only.
                    if let Some(screen) = fresh.draft_screen {
                        let changes = lock(&draft).accept(&scratch.0, &geometry, finished);
                        for change in changes {
                            self.log_draft_slot_change(&change, epoch, screen, fresh.game_clock_s);
                        }
                    } else {
                        lock(&draft).accept_display_only(&scratch.0, finished);
                    }
                    self.record_grab(now);
                    self.retry.reset();
                } else {
                    lock(&draft).withdraw(None);
                }
            }
            Grab::Timeout => {
                self.grab_timeouts.record(now);
            }
            Grab::AccessLost | Grab::Failed(_) | Grab::Frame { .. } => {
                lock(&draft).withdraw(Some("draft_grab_unavailable".to_owned()));
                self.close_source("draft_grab_unavailable");
                self.schedule_retry(now);
            }
        }
    }

    fn capture_one(&mut self, now: Instant, now_ms: u64, gsi: Option<&GsiSnapshot>) {
        // A scoreboard crop left by an early return of the previous cycle never outlives it.
        self.scoreboard_buffer.fill(0);
        self.scoreboard_buffer.clear();
        let command_generation = self.config.command_generation.load(Ordering::Acquire);
        if !game_phase_allows_capture(self.game_phase)
            || !self.capture_enabled
            || self.recalibration_pending
            || self.paused
            || self.user_invalidated
            || command_generation != self.command_generation
        {
            self.clear_frames();
            return;
        }
        if self.occlusion == Some(true) {
            return;
        }
        let (Some(rect), Some(output), Some(session_epoch)) =
            (self.profile_rect, self.output, self.session_epoch)
        else {
            return;
        };
        if crate::topbar_cv::topbar_geometry(
            output.width,
            output.height,
            if output.dpi == 96 { 100 } else { 0 },
        )
        .is_err()
        {
            self.clear_topbar("unsupported_output", true);
        }
        let setting_enabled = TOPBAR_READER_ENABLED.load(Ordering::Acquire);
        if !setting_enabled {
            self.clear_topbar("setting_disabled", true);
        }
        let capture_active = self.capture_enabled
            && !self.recalibration_pending
            && !self.paused
            && !self.user_invalidated
            && self.occlusion != Some(true)
            && command_generation == self.command_generation;
        let topbar_context = topbar_read_context(
            Some(output),
            gsi,
            session_epoch,
            setting_enabled,
            capture_active,
        );
        let scoreboard_mask = self.scoreboard_sample_due(
            now,
            output,
            gsi,
            session_epoch,
            capture_active,
            command_generation,
        );
        let scoreboard_due = scoreboard_mask.is_some();
        // One secondary crop per acquired frame: a due scoreboard read takes this frame and the
        // top-bar sample follows on the next cycle (its schedule is not advanced).
        let topbar_due =
            !scoreboard_due && topbar_context.is_some() && now >= self.next_topbar_sample_at;
        let topbar_rect = topbar_due.then(|| topbar_context.expect("checked above").geometry.band);
        if topbar_due {
            self.next_topbar_sample_at = now + TOPBAR_SAMPLE_INTERVAL;
        }
        self.grab_buffer.clear();
        self.topbar_buffer.clear();
        let grab_started = Instant::now();
        let (grab, topbar_grab) = if scoreboard_due {
            self.source.grab_pair(
                rect,
                Some(crate::scoreboard_reader::GRAB_RECT),
                CAPTURE_TIMEOUT_MS,
                &mut self.grab_buffer,
                &mut self.scoreboard_buffer,
            )
        } else {
            self.source.grab_pair(
                rect,
                topbar_rect,
                CAPTURE_TIMEOUT_MS,
                &mut self.grab_buffer,
                &mut self.topbar_buffer,
            )
        };
        let (topbar_grab, scoreboard_grab) = if scoreboard_due {
            (None, topbar_grab)
        } else {
            (topbar_grab, None)
        };
        let grab_finished = Instant::now();
        self.grab_duration.record(
            grab_finished,
            grab_finished.saturating_duration_since(grab_started),
        );
        match grab {
            Grab::Timeout => {
                self.grab_timeouts.record(now);
                if let Some(controller) = self.controller.as_mut() {
                    controller.record_cycle(now_ms, CycleOutcome::HealthyTimeout);
                }
            }
            Grab::AccessLost => {
                if let Some(controller) = self.controller.as_mut() {
                    controller.record_cycle(now_ms, CycleOutcome::AccessLost);
                }
                self.close_source("access_lost");
                self.schedule_retry(now);
                self.lost = true;
                self.phase_reason = Some("access_lost");
                self.clear_frames();
            }
            Grab::Failed(_error) => {
                if let Some(controller) = self.controller.as_mut() {
                    controller.record_cycle(now_ms, CycleOutcome::AccessLost);
                }
                self.close_source("grab_failed");
                self.schedule_retry(now);
                self.lost = true;
                self.phase_reason = Some("reopening");
                self.clear_frames();
            }
            Grab::Frame {
                width,
                height,
                stride,
                acquired_us: _,
            } => {
                let Some(min_stride) = width.checked_mul(4) else {
                    self.record_malformed_frame(now, now_ms);
                    return;
                };
                let expected_len = usize::try_from(height)
                    .ok()
                    .and_then(|height| height.checked_mul(stride as usize));
                if width == 0
                    || height == 0
                    || stride != min_stride
                    || expected_len != Some(self.grab_buffer.len())
                {
                    if topbar_due {
                        self.clear_topbar("frame_unqualified", false);
                    }
                    self.record_malformed_frame(now, now_ms);
                    return;
                }
                self.record_grab(now);
                if self.config.command_generation.load(Ordering::Acquire) != command_generation {
                    self.clear_frames();
                    return;
                }
                self.retry.reset();
                self.lost = false;
                self.phase_reason = Some("calibrating");
                // Profile IDs carry crop semantics: v2 excludes the HUD frame. Other
                // profiles retain Framed validation, including future framed profiles.
                let mode = self.structural_mode();
                let structural_ok =
                    self.analyzer
                        .structural_check(&self.grab_buffer, width, height, stride, mode);
                if topbar_due && !structural_ok {
                    self.clear_topbar("frame_unqualified", false);
                }
                let was_crop_visible = self
                    .controller
                    .as_ref()
                    .is_some_and(CaptureAccess::crop_visible);
                let calibration_phase = self
                    .controller
                    .as_ref()
                    .map(CaptureAccess::calibration_phase);
                if let Some(controller) = self.controller.as_mut() {
                    controller.structural_frame(structural_ok);
                }
                if calibration_phase == Some(CalibrationPhase::Calibrating) {
                    if structural_ok {
                        self.consecutive_passes = self
                            .consecutive_passes
                            .saturating_add(1)
                            .min(STRUCTURAL_PASS_FRAMES);
                    } else {
                        self.consecutive_passes = 0;
                    }
                }
                let mut crop_visible = self
                    .controller
                    .as_ref()
                    .is_some_and(CaptureAccess::crop_visible);
                if was_crop_visible && !crop_visible {
                    self.latest_admitted.clear();
                    self.consecutive_passes = 0;
                }
                if !crop_visible && self.consecutive_passes >= STRUCTURAL_PASS_FRAMES {
                    let confirmed = self
                        .controller
                        .as_mut()
                        .is_some_and(|controller| controller.confirm_profile(now_ms));
                    crop_visible = confirmed
                        || self
                            .controller
                            .as_ref()
                            .is_some_and(CaptureAccess::crop_visible);
                }
                if crop_visible {
                    self.phase_reason = None;
                }
                let Some(sequence) = self.next_sequence.checked_add(1) else {
                    self.mark_lost(now);
                    self.close_source("sequence_exhausted");
                    self.schedule_retry(now);
                    return;
                };
                self.next_sequence = sequence;
                let candidate = CandidateFrame {
                    command_generation,
                    output_id: output.output_id,
                    session_epoch,
                    sequence,
                    acquired_at_ms: now_ms,
                    width,
                    height,
                    stride,
                    bgra: Arc::from(self.grab_buffer.as_slice()),
                    structural_ok,
                };
                if let (
                    Some(context),
                    Some(Grab::Frame {
                        width,
                        height,
                        stride,
                        ..
                    }),
                ) = (topbar_due.then_some(topbar_context).flatten(), topbar_grab)
                {
                    if structural_ok {
                        self.observe_topbar(TopbarReadObservation {
                            context,
                            width,
                            height,
                            stride,
                            frame_generation: sequence,
                            observed_at_ms: now_ms,
                            session_epoch,
                        });
                    }
                } else if topbar_due && structural_ok {
                    self.clear_topbar("paired_crop_unavailable", false);
                }
                if let Some(Grab::Frame {
                    width,
                    height,
                    stride,
                    ..
                }) = scoreboard_grab
                {
                    if structural_ok {
                        let game_clock_s = gsi.and_then(|snapshot| snapshot.game_clock_s);
                        self.observe_scoreboard(
                            ScoreboardGrab {
                                width,
                                height,
                                stride,
                                occluded_rows: scoreboard_mask.unwrap_or([true; SLOT_COUNT]),
                            },
                            session_epoch,
                            now,
                            game_clock_s,
                        );
                    }
                }
                if crop_visible {
                    self.admit_candidate(candidate, now_ms);
                }
            }
        }
    }

    fn record_malformed_frame(&mut self, now: Instant, now_ms: u64) {
        if let Some(controller) = self.controller.as_mut() {
            controller.structural_frame(false);
            controller.record_cycle(now_ms, CycleOutcome::AccessLost);
        }
        self.consecutive_passes = 0;
        self.close_source("profile_changed");
        self.schedule_retry(now);
        self.lost = true;
        self.phase_reason = Some("reopening");
        self.clear_frames();
    }

    /// Scoreboard panel sample gate. A sample (one grab of the scoreboard region) is due about
    /// 3 times per second only while ALL hold: supported output (1920x1080, 100 %), capture
    /// active, phase Live or Pregame with `in_match`, fresh GSI of this session epoch, the draft
    /// memory bound to the same epoch, and the occlusion of the grab region known. It runs on
    /// every opening, also after the roster is complete. No input hooks: the panel is detected
    /// from pixels only. References for hero identity are built once per epoch in the
    /// background; the other fields do not need them.
    ///
    /// Returns the per-row occlusion mask of a due sample. A window over the grab (e.g. the
    /// enemy timers strip of a Dire player over Radiant row 0, or the HUD band) masks only the
    /// rows whose read band it covers; those rows abstain and the panel check still runs on the
    /// others. When the occlusion is unknown or too few rows remain for the panel check, no grab
    /// is taken and a closed sample is fed instead (unknown is never "open").
    fn scoreboard_sample_due(
        &mut self,
        now: Instant,
        output: OutputInfo,
        gsi: Option<&GsiSnapshot>,
        session_epoch: u64,
        capture_active: bool,
        command_generation: u64,
    ) -> Option<[bool; SLOT_COUNT]> {
        self.poll_scoreboard_references();
        self.poll_level_templates();
        if self.scoreboard.bind(session_epoch) {
            self.publish_scoreboard();
        }
        let (memory_epoch, has_matcher) = {
            let memory = lock(&self.draft);
            (memory.session_epoch(), memory.has_matcher())
        };
        self.scoreboard_diag.evaluated = true;
        if let Some(reason) = scoreboard_gate_failure(
            Some(output),
            gsi,
            session_epoch,
            capture_active && command_generation == self.command_generation,
            memory_epoch,
        ) {
            self.scoreboard_diag.skip(reason);
            if self.scoreboard.suspend() {
                self.publish_scoreboard();
            }
            return None;
        }
        self.request_level_templates();
        if !has_matcher {
            self.request_scoreboard_references(session_epoch);
        }
        if !self.scoreboard.take_sample_slot(now) {
            return None;
        }
        self.scoreboard_diag.samples_attempted += 1;
        let mask = match self
            .source
            .scoreboard_crop_occluded(crate::scoreboard_reader::GRAB_RECT)
        {
            Some(false) => Some([false; SLOT_COUNT]),
            None => {
                self.scoreboard_diag.skip("occlusion_unknown");
                None
            }
            Some(true) => {
                let mask: [bool; SLOT_COUNT] = std::array::from_fn(|slot| {
                    self.source
                        .scoreboard_crop_occluded(crate::scoreboard_reader::row_read_rect(slot))
                        != Some(false)
                });
                let clear = mask.iter().filter(|occluded| !**occluded).count();
                self.scoreboard_diag.last_sample_rows_clear = Some(clear);
                if !crate::scoreboard_reader::panel_detectable(&mask) {
                    self.scoreboard_diag.skip("rows_occluded");
                }
                crate::scoreboard_reader::panel_detectable(&mask).then_some(mask)
            }
        };
        if mask == Some([false; SLOT_COUNT]) {
            self.scoreboard_diag.last_sample_rows_clear = Some(SLOT_COUNT);
        }
        if mask.is_some() {
            self.scoreboard_diag.samples_due += 1;
        }
        if mask.is_none() {
            let (event, _) = self.scoreboard.sample(false, now);
            if event != crate::scoreboard_reader::EdgeEvent::None {
                self.publish_scoreboard();
            }
        }
        mask
    }

    /// The published panel state never outlives its conditions: it is cleared at once when the
    /// GSI context of the scoreboard gate no longer holds (phase not Live/Pregame, not in a
    /// match, stale GSI, another session epoch) and when no panel sample arrived for
    /// `STALE_SAMPLE_AFTER` (e.g. capture paused, minimap occluded, grabs failing).
    fn scoreboard_watchdog(&mut self, now: Instant, gsi: Option<&GsiSnapshot>) {
        let bound_epoch = self.scoreboard.snapshot().map(|snapshot| snapshot.epoch);
        let context_holds = gsi.is_some_and(|snapshot| {
            matches!(
                snapshot.game_phase,
                Some(GamePhase::Live | GamePhase::Pregame)
            ) && snapshot.in_match
                && snapshot
                    .age_ms
                    .is_some_and(|age| age <= kohbor_gsi::FRESH_MAX_AGE_MS)
                && snapshot.session_epoch.is_some()
                && snapshot.session_epoch == bound_epoch
        });
        if (!context_holds || self.scoreboard.open_but_stale(now)) && self.scoreboard.suspend() {
            self.publish_scoreboard();
        }
        self.log_scoreboard_diag(now, gsi);
    }

    /// Count-only diagnostics of the scoreboard sampler, one line every `SCOREBOARD_DIAG_INTERVAL`
    /// while the GSI phase is Live, emitted from the cycle itself so it also appears when every
    /// sample is skipped (or the sampler is never reached). Counts cover the last interval.
    fn log_scoreboard_diag(&mut self, now: Instant, gsi: Option<&GsiSnapshot>) {
        let live = gsi.is_some_and(|snapshot| snapshot.game_phase == Some(GamePhase::Live));
        let diag = &mut self.scoreboard_diag;
        if live && !diag.evaluated {
            diag.skip("not_reached");
        }
        diag.evaluated = false;
        if !live {
            *diag = ScoreboardDiag::default();
            return;
        }
        let started = *diag.window_started.get_or_insert(now);
        if now.saturating_duration_since(started) < SCOREBOARD_DIAG_INTERVAL {
            return;
        }
        let snapshot = self.scoreboard.snapshot();
        let (panel_open, reads, openings) = snapshot.map_or((false, 0, 0), |s| {
            (s.panel_open, s.reads_total, s.openings_total)
        });
        let d = std::mem::take(&mut self.scoreboard_diag);
        let skipped = |name: &str| {
            d.skipped
                .iter()
                .find(|(reason, _)| *reason == name)
                .map_or(0, |(_, count)| *count)
        };
        crate::log_info!(
            "capture_host",
            "scoreboard_diag",
            "scoreboard sampler counts",
            samples_attempted = d.samples_attempted,
            samples_due = d.samples_due,
            samples_taken = d.samples_taken,
            panel_open = panel_open,
            reads_total = reads,
            openings_total = openings,
            last_sample_rows_clear = d.last_sample_rows_clear.map_or(-1, |n| n as i64),
            panel_flat_rejects = d.panel_flat_rejects,
            reads_skipped_frame_closed = d.reads_skipped_frame_closed
        );
        // Split from `scoreboard_diag` (19 fields there exceeded the logger's 16-field cap and
        // dropped the last three keys in sort order). Same window, same counts.
        crate::log_info!(
            "capture_host",
            "scoreboard_diag_skips",
            "scoreboard sampler skip counts",
            skipped_by_gate_not_reached = skipped("not_reached"),
            skipped_by_gate_no_gsi = skipped("no_gsi"),
            skipped_by_gate_output = skipped("output"),
            skipped_by_gate_capture_inactive = skipped("capture_inactive"),
            skipped_by_gate_phase = skipped("phase"),
            skipped_by_gate_in_match = skipped("in_match"),
            skipped_by_gate_gsi_stale = skipped("gsi_stale"),
            skipped_by_gate_epoch = skipped("epoch"),
            skipped_by_gate_memory_epoch = skipped("memory_epoch"),
            skipped_by_gate_occlusion_unknown = skipped("occlusion_unknown"),
            skipped_by_gate_rows_occluded = skipped("rows_occluded"),
            skipped_by_gate_frame_unusable = d.samples_due.saturating_sub(d.samples_taken)
        );
        self.scoreboard_diag.window_started = Some(now);
    }

    /// Build references off the capture thread, once per session epoch (the VPK read must not
    /// stall the Live minimap loop). Draft references, when the draft was seen, are reused.
    fn request_scoreboard_references(&mut self, epoch: u64) {
        if self.scoreboard_refs_epoch == Some(epoch) || self.scoreboard_refs_pending.is_some() {
            return;
        }
        self.scoreboard_refs_epoch = Some(epoch);
        let (sender, receiver) = std::sync::mpsc::channel();
        let build = self.draft_references;
        let spawned = thread::Builder::new()
            .name("kohbor-scoreboard-refs".to_owned())
            .spawn(move || {
                let _ = sender.send(build());
            });
        if spawned.is_ok() {
            self.scoreboard_refs_pending = Some((epoch, receiver));
        }
    }

    /// Render the level templates off the capture thread, once per worker.
    fn request_level_templates(&mut self) {
        if self.scoreboard_levels_requested {
            return;
        }
        self.scoreboard_levels_requested = true;
        let (sender, receiver) = std::sync::mpsc::channel();
        let build = self.level_templates;
        let spawned = thread::Builder::new()
            .name("kohbor-scoreboard-levels".to_owned())
            .spawn(move || {
                let _ = sender.send(build());
            });
        if spawned.is_ok() {
            self.scoreboard_levels_pending = Some(receiver);
        }
    }

    fn poll_level_templates(&mut self) {
        let Some(receiver) = self.scoreboard_levels_pending.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok(templates) => {
                self.scoreboard_levels_pending = None;
                self.scoreboard_levels = templates;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.scoreboard_levels_pending = None;
            }
        }
    }

    fn poll_scoreboard_references(&mut self) {
        let Some((epoch, receiver)) = self.scoreboard_refs_pending.as_ref() else {
            return;
        };
        let epoch = *epoch;
        match receiver.try_recv() {
            Ok(matcher) => {
                self.scoreboard_refs_pending = None;
                // Installed only if the memory still holds that session and has no references.
                let _ = lock(&self.draft).install_scoreboard_references(epoch, matcher);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.scoreboard_refs_pending = None;
            }
        }
    }

    /// One panel sample: debounce the open/closed state from the grabbed crop and, when a read
    /// is due (opening edge, refresh, re-read while open), read the rows, merge heroes into the
    /// roster under the hold rule and update the held snapshot. Pixels are zeroed afterwards;
    /// only counts are logged.
    fn observe_scoreboard(
        &mut self,
        grab: ScoreboardGrab,
        session_epoch: u64,
        now: Instant,
        game_clock_s: Option<i64>,
    ) {
        let fresh_epoch = self.gsi.read().session_epoch == Some(session_epoch);
        let frame = crate::scoreboard_reader::ScoreboardFrame {
            pixels: &self.scoreboard_buffer,
            width: grab.width,
            height: grab.height,
            stride: grab.stride,
            occluded_rows: grab.occluded_rows,
        };
        self.scoreboard_diag.samples_taken += 1;
        let check = crate::scoreboard_reader::panel_check(&frame);
        if fresh_epoch && check.rejected_by_flat_clause() {
            self.scoreboard_diag.panel_flat_rejects += 1;
        }
        let open = fresh_epoch && check.open();
        let (event, read) = self.scoreboard.sample_read(open, now);
        // A due read is taken only on a frame whose own panel check passed; on a failing frame
        // (the panel closing before the 2-sample debounce ends) it is skipped and stays due.
        let read_due = read == crate::scoreboard_reader::SampleRead::Read;
        if read == crate::scoreboard_reader::SampleRead::SkippedFrameClosed {
            self.scoreboard_diag.reads_skipped_frame_closed += 1;
        }
        // LAB-002 (Lab builds, KOHBOR_LAB_DEBUG_CLIPS=1 only): copy this crop into the debug
        // clip ring before the buffer is zeroed. A no-op when the service is off.
        #[cfg(feature = "lab")]
        crate::lab::debug_clips::on_scoreboard_sample(
            &frame,
            check,
            event,
            read_due,
            fresh_epoch,
            session_epoch,
            game_clock_s,
            now,
        );
        self.scoreboard_suspect.bind(session_epoch);
        if event == crate::scoreboard_reader::EdgeEvent::Opened {
            self.scoreboard_suspect.opened(now);
        }
        let mut log = None;
        let mut suspect = None;
        let mut roster_log = None;
        let mut scores_log = None;
        let mut conflicts_log = Vec::new();
        if read_due {
            let rows = crate::scoreboard_reader::read_rows(&frame, self.scoreboard_levels.as_ref());
            let (merge, confirmed, accepted, roster_state, slot_scores, conflicts) = {
                let mut memory = lock(&self.draft);
                let scored = memory.scoreboard_matcher().map(|matcher| {
                    crate::scoreboard_reader::read_portraits_scored(matcher, &frame)
                });
                let readings = scored.as_ref().map(|rows| {
                    rows.iter()
                        .map(|(hero, _)| hero.clone())
                        .collect::<Vec<_>>()
                });
                let accepted = readings
                    .as_ref()
                    .map(|readings| readings.iter().flatten().count());
                let merge = readings
                    .as_ref()
                    .and_then(|readings| memory.observe_scoreboard(session_epoch, readings));
                let roster_state = readings
                    .as_ref()
                    .filter(|_| merge.is_some())
                    .map(|readings| RosterState::new(&memory.roster().slots, readings));
                // A hero counts as observed only when the roster now holds what this read saw
                // (accepted or agreed); conflicts and duplicates change nothing. A hero held in
                // two or more slots is unknown, so it is never confirmed (owner 2026-12-11).
                let confirmed: Vec<Option<String>> = (0..crate::draft_bar::SLOT_COUNT)
                    .map(|slot| {
                        let reading = readings.as_ref()?.get(slot)?.as_ref()?;
                        let held = crate::draft_roster::output_hero(&memory.roster().slots, slot)?;
                        (merge.is_some() && held == reading.hero_id)
                            .then(|| reading.hero_id.clone())
                    })
                    .collect();
                let slot_scores = scored.map(|rows| {
                    slot_scores_after_merge(
                        rows.iter().map(|(_, score)| *score).collect(),
                        merge.is_some(),
                        &confirmed,
                    )
                });
                // Log-only: rows the matcher accepted that the hold rule refused because the
                // slot holds a different hero. Nothing here changes the roster.
                let conflicts = match (&slot_scores, &readings) {
                    (Some(scores), Some(readings)) if merge.is_some() => {
                        let held: Vec<Option<&str>> = memory
                            .roster()
                            .slots
                            .iter()
                            .map(|profile| profile.hero.value.as_deref())
                            .collect();
                        roster_conflicts(scores, readings, &held)
                    }
                    _ => Vec::new(),
                };
                (
                    merge,
                    confirmed,
                    accepted,
                    roster_state,
                    slot_scores,
                    conflicts,
                )
            };
            for conflict in conflicts {
                if self
                    .scoreboard_conflict_log
                    .admit(session_epoch, conflict.row, now)
                {
                    conflicts_log.push((conflict, self.scoreboard_conflict_log.emitted));
                }
            }
            // Indicator fields and levels are stored only from a confirmed read (owner
            // 2026-12-11); an unconfirmed one still logs what it read.
            let read_confirmed = crate::scoreboard_reader::read_confirmed(accepted);
            let fields =
                self.scoreboard
                    .apply_read(now, game_clock_s, &confirmed, &rows, read_confirmed);
            if let Some(accepted) = accepted {
                self.scoreboard.note_identity_read(accepted);
            }
            let snapshot = self.scoreboard.snapshot();
            // The panel check passed but the read found no scoreboard portrait: a suspected
            // false opening. Numbers of the panel check only (no pixels), once per opening.
            if accepted == Some(0) {
                if let Some((snapshot, stats)) =
                    snapshot.zip(crate::scoreboard_reader::panel_row_stats(&frame))
                {
                    if self.scoreboard_suspect.admit(snapshot.openings_total, now) {
                        let opened_at = snapshot.opened_at.unwrap_or(now);
                        suspect = Some(FalseOpenSuspect::new(
                            &stats,
                            snapshot.openings_total,
                            0,
                            snapshot.opening_reads,
                            now.saturating_duration_since(opened_at),
                            self.scoreboard_suspect
                                .previous_opening_at
                                .map(|at| opened_at.saturating_duration_since(at)),
                        ));
                    }
                }
            }
            let confirmed = snapshot.is_some_and(|snapshot| snapshot.panel_confirmed(now));
            if let Some(state) = roster_state {
                if self
                    .scoreboard_roster_log
                    .admit(session_epoch, confirmed, now)
                {
                    roster_log = Some(state);
                }
            }
            if let Some(scores) = slot_scores {
                // Confirmed or not: failing reads (all rows abstain) are the ones to diagnose.
                // Separate budgets per kind, so false openings never starve a confirmed line.
                if self
                    .scoreboard_scores_log
                    .admit(session_epoch, scores.len(), confirmed, now)
                {
                    let opening = self.scoreboard.snapshot().map_or(0, |s| s.openings_total);
                    // Log-only luminance of the portrait boxes, computed only for an admitted
                    // line and before the buffer is zeroed below; numbers only, no pixels kept.
                    let luma = crate::scoreboard_reader::portrait_luma(&frame);
                    // Log-only: the panel-check strip numbers of this read, so confirmed (real)
                    // and unconfirmed (false) openings can be compared. Same rule, unchanged.
                    let panel = crate::scoreboard_reader::panel_row_stats(&frame)
                        .map(|stats| PanelStripCsv::new(&stats))
                        .unwrap_or_default();
                    scores_log = Some((scores, luma, panel, opening, confirmed));
                }
            }
            log = Some(ScoreboardLog {
                merge,
                fields,
                confirmed,
            });
        }
        self.scoreboard_buffer.fill(0);
        self.scoreboard_buffer.clear();
        if event != crate::scoreboard_reader::EdgeEvent::None || log.is_some() {
            self.publish_scoreboard();
        }
        if let Some(log) = log {
            self.log_scoreboard(log);
        }
        if let Some(suspect) = suspect {
            #[cfg(feature = "lab")]
            let opening = suspect.opening;
            self.log_false_open_suspect(suspect, game_clock_s);
            #[cfg(feature = "lab")]
            crate::lab::debug_clips::trigger(
                crate::lab::debug_clips::Trigger::false_open_suspect(
                    self.scoreboard_suspect.emitted,
                    opening,
                    game_clock_s,
                ),
                session_epoch,
                now,
            );
        }
        if let Some(state) = roster_log {
            #[cfg(feature = "lab")]
            let abstained = state.abstained_mask != 0;
            self.log_roster_state(state, game_clock_s);
            #[cfg(feature = "lab")]
            if abstained {
                crate::lab::debug_clips::trigger(
                    crate::lab::debug_clips::Trigger::abstained_rows(
                        self.scoreboard_roster_log.emitted,
                        self.scoreboard.snapshot().map_or(0, |s| s.openings_total),
                        game_clock_s,
                    ),
                    session_epoch,
                    now,
                );
            }
        }
        if let Some((scores, luma, panel, opening, confirmed)) = scores_log {
            self.log_slot_scores(&scores, &luma, &panel, opening, confirmed, game_clock_s);
            #[cfg(feature = "lab")]
            if !confirmed {
                crate::lab::debug_clips::trigger(
                    crate::lab::debug_clips::Trigger::unconfirmed_read(
                        self.scoreboard_scores_log.emitted(false),
                        opening,
                        game_clock_s,
                    ),
                    session_epoch,
                    now,
                );
            }
        }
        for (conflict, emitted) in conflicts_log {
            Self::log_roster_conflict(&conflict, emitted, game_clock_s);
        }
    }

    /// One `draft_slot_hero_changed` line (owner 2026-12-11): a draft-strip reading set or
    /// replaced a slot's roster hero. Hero ids are game facts; no pixels or player data. At most
    /// `SLOT_CHANGE_LOG_MAX` lines per session epoch; the line number is `emitted`.
    fn log_draft_slot_change(
        &mut self,
        change: &crate::draft_roster::HeroChange,
        epoch: u64,
        draft_screen: &'static str,
        game_clock_s: Option<i64>,
    ) {
        if !self.draft_slot_change_log.admit(epoch) {
            return;
        }
        let hundredths = |value: f32| (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        crate::log_info!(
            "capture_host",
            "draft_slot_hero_changed",
            "draft strip set or replaced a slot hero in the roster",
            slot = change.slot,
            old_hero_id = change.old_hero_id.as_deref().unwrap_or("none"),
            new_hero_id = change.new_hero_id.as_str(),
            score_x100 = hundredths(change.confidence),
            margin_x100 = hundredths(change.margin),
            draft_screen = draft_screen,
            game_clock_s = game_clock_s.unwrap_or(-1),
            emitted = self.draft_slot_change_log.emitted
        );
    }

    /// One `draft_roster_duplicate_heroes` line whenever the set of slots holding a hero that
    /// another slot also holds changes (session included). Those slots are unknown for every
    /// output; the roster memory is unchanged. Hero ids are game facts; no pixels.
    fn log_roster_duplicates(&mut self, gsi: Option<&GsiSnapshot>) {
        let (epoch, mask, heroes) = {
            let memory = lock(&self.draft);
            let slots = &memory.roster().slots;
            (
                memory.session_epoch(),
                crate::draft_roster::duplicate_hero_mask(slots),
                crate::draft_roster::duplicated_heroes(slots).join(","),
            )
        };
        let previous = self.roster_duplicate_log;
        if previous.is_none_or(|(_, last)| last == 0) && mask == 0 {
            self.roster_duplicate_log = Some((epoch, 0));
            return;
        }
        if previous == Some((epoch, mask)) {
            return;
        }
        self.roster_duplicate_log = Some((epoch, mask));
        crate::log_info!(
            "capture_host",
            "draft_roster_duplicate_heroes",
            "roster slots holding a hero held in another slot changed; those slots are unknown for output",
            slots_mask = mask,
            slots = mask.count_ones(),
            hero_ids = heroes,
            game_clock_s = gsi.and_then(|snapshot| snapshot.game_clock_s).unwrap_or(-1)
        );
    }

    /// One `scoreboard_roster_conflict` line: a row the matcher accepted (score and margin
    /// passed) that the roster refused because the slot holds a different hero. Hero ids are game
    /// facts; no pixels. Rate-limited per row by `RosterConflictLog`.
    fn log_roster_conflict(conflict: &RosterConflict, emitted: u32, game_clock_s: Option<i64>) {
        let hundredths = |value: f32| (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        crate::log_info!(
            "capture_host",
            "scoreboard_roster_conflict",
            "scoreboard row accepted by the matcher but refused by the roster hold rule",
            row = conflict.row,
            held_hero_id = conflict.held_hero_id.as_str(),
            read_hero_id = conflict.read_hero_id.as_str(),
            best_x100 = hundredths(conflict.best),
            margin_x100 = hundredths(conflict.margin),
            game_clock_s = game_clock_s.unwrap_or(-1),
            emitted = emitted
        );
    }

    /// One `scoreboard_slot_scores` line after a scored read, confirmed or not (`confirmed`
    /// 0/1): per row the best score, the runner-up, the margin (hundredths, -1 = no score) and a
    /// coded reason (see `SlotScoreReason`), plus the panel-check strip mean and SD x10 per row.
    /// Numbers only: no hero ids, names or pixels. 15 of the logger's 16 fields.
    fn log_slot_scores(
        &self,
        scores: &[crate::scoreboard_reader::SlotScore],
        luma: &crate::scoreboard_reader::PortraitLuma,
        panel: &PanelStripCsv,
        opening: u64,
        confirmed: bool,
        game_clock_s: Option<i64>,
    ) {
        let line = crate::scoreboard_reader::encode_slot_scores(scores);
        crate::log_info!(
            "capture_host",
            "scoreboard_slot_scores",
            "scoreboard row scores after a scoreboard read",
            best_x100 = line.best_x100,
            second_x100 = line.second_x100,
            margin_x100 = line.margin_x100,
            reasons = line.reasons,
            flat_mask = line.flat_mask,
            // Portrait-box mean luminance 0..255 per row (-1 = occluded), row 0 top/bottom
            // half means and top-half SD: tooltip over row 0 (dark, flat top) vs a portrait.
            portrait_luma = luma.rows.as_str(),
            row0_top_luma = luma.row0_top,
            row0_bottom_luma = luma.row0_bottom,
            row0_top_sd = luma.row0_top_sd,
            // Panel-check gap strip per row (-1 = masked): mean 0..255 and SD x10.
            panel_mean = panel.mean.as_str(),
            panel_sd_x10 = panel.sd_x10.as_str(),
            opening = opening,
            confirmed = u8::from(confirmed),
            game_clock_s = game_clock_s.unwrap_or(-1),
            // Count within this line's kind (confirmed and unconfirmed have separate budgets).
            emitted = self.scoreboard_scores_log.emitted(confirmed)
        );
    }

    /// One `scoreboard_roster_state` line: which roster slots still lack a hero after a confirmed
    /// read and which abstained in it. Counts and slot bitmasks only (bit n = slot n).
    fn log_roster_state(&self, state: RosterState, game_clock_s: Option<i64>) {
        let own_side = self
            .gsi
            .read()
            .team
            .as_deref()
            .and_then(crate::hero_stats::counters::Side::from_slot_team)
            .map(|side| match side {
                crate::hero_stats::counters::Side::Radiant => "radiant",
                crate::hero_stats::counters::Side::Dire => "dire",
            });
        crate::log_info!(
            "capture_host",
            "scoreboard_roster_state",
            "roster slots after a confirmed scoreboard read",
            radiant_known = state.radiant_known,
            dire_known = state.dire_known,
            unknown_slots_mask = state.unknown_mask,
            abstained_slots_mask = state.abstained_mask,
            own_side = own_side,
            enemy_known = own_side.and_then(|side| state.enemy_known(side)),
            game_clock_s = game_clock_s.unwrap_or(-1),
            emitted = self.scoreboard_roster_log.emitted
        );
    }

    /// One `scoreboard_false_open_suspect` line: numbers of the panel check that passed on a
    /// frame whose read accepted no portrait. Counts and luminance statistics only.
    fn log_false_open_suspect(&self, suspect: FalseOpenSuspect, game_clock_s: Option<i64>) {
        crate::log_info!(
            "capture_host",
            "scoreboard_false_open_suspect",
            "scoreboard panel check passed but the read found no portrait",
            opening = suspect.opening,
            opening_age_ms = suspect.opening_age_ms,
            since_previous_opening_ms = suspect.since_previous_opening_ms,
            reads_in_opening = suspect.reads_in_opening,
            hero_rows = suspect.hero_rows,
            rows_pass = suspect.rows_pass,
            rows_clear = suspect.rows_clear,
            // Joined strings: the logger drops array values.
            row_mean = join_csv(&suspect.row_mean),
            row_sd_x10 = join_csv(&suspect.row_sd_x10),
            row_rule = suspect.row_rule.join(","),
            game_clock_s = game_clock_s.unwrap_or(-1),
            suspects_emitted = self.scoreboard_suspect.emitted,
            suspects_suppressed = self.scoreboard_suspect.suppressed
        );
    }

    fn publish_scoreboard(&self) {
        *lock(&SCOREBOARD_SNAPSHOT) = self.scoreboard.snapshot().cloned();
    }

    /// Counts only, on change and at most every 10 s otherwise. No hero ids, names or pixels.
    fn log_scoreboard(&mut self, read: ScoreboardLog) {
        const SCOREBOARD_LOG_INTERVAL: Duration = Duration::from_secs(10);
        let now = Instant::now();
        if self.scoreboard_log.as_ref().is_some_and(|(last, at)| {
            *last == read && now.saturating_duration_since(*at) < SCOREBOARD_LOG_INTERVAL
        }) {
            return;
        }
        let heroes = lock(&self.draft).roster().counts().heroes;
        let merge = read.merge.unwrap_or_default();
        let (reads, openings) = self
            .scoreboard
            .snapshot()
            .map_or((0, 0), |s| (s.reads_total, s.openings_total));
        crate::log_info!(
            "capture_host",
            "scoreboard_read",
            "scoreboard read",
            accepted = merge.accepted,
            agreed = merge.agreed,
            abstained = merge.abstained,
            conflicts = merge.conflicts,
            duplicates = merge.duplicates,
            heroes = heroes,
            hero_rows = read.fields.heroes,
            scepter_rows = read.fields.scepter,
            shard_rows = read.fields.shard,
            talent_rows = read.fields.talents,
            ult_rows = read.fields.ult,
            level_rows = read.fields.level,
            reads = reads,
            openings = openings,
            slots = 10,
            confirmed = read.confirmed
        );
        self.scoreboard_log = Some((read, now));
    }

    fn clear_topbar(&mut self, reason: &'static str, drop_templates: bool) {
        if let Some(reader) = self.topbar_reader.as_mut() {
            reader.clear(drop_templates);
        }
        lock(&self.draft).clear_topbar(reason);
    }

    fn observe_topbar(&mut self, observation: TopbarReadObservation) {
        let TopbarReadObservation {
            context,
            width,
            height,
            stride,
            frame_generation,
            observed_at_ms,
            session_epoch,
        } = observation;
        if self
            .topbar_reader
            .as_ref()
            .is_none_or(|reader| *reader.geometry() != context.geometry)
        {
            self.topbar_reader = Some(crate::topbar_cv::TopbarReader::new(context.geometry));
        }

        let occluded = std::array::from_fn(|index| {
            let slot = context.geometry.slots[index];
            let left = slot.portrait.x.min(slot.timer.x);
            let top = slot.portrait.y.min(slot.timer.y);
            let right = (slot.portrait.x + slot.portrait.width as i32)
                .max(slot.timer.x + slot.timer.width as i32);
            let bottom = (slot.portrait.y + slot.portrait.height as i32)
                .max(slot.timer.y + slot.timer.height as i32);
            let crop = Rect {
                x: left,
                y: top,
                width: u32::try_from(right - left).unwrap_or_default(),
                height: u32::try_from(bottom - top).unwrap_or_default(),
            };
            self.source
                .topbar_crop_occluded(crop)
                .is_none_or(|occluded| occluded)
        });
        let input = crate::topbar_cv::TopbarInput {
            session_epoch,
            frame_generation,
            observed_at_ms,
            game_clock_s: context.game_clock_s,
            occluded,
            force_recompute: false,
        };
        let frame = crate::topbar_cv::TopbarFrame {
            pixels: &self.topbar_buffer,
            width,
            height,
            stride,
        };
        let snapshot = catch_unwind(AssertUnwindSafe(|| {
            self.topbar_reader
                .as_mut()
                .expect("top-bar reader is initialized")
                .observe(&frame, &input)
        }));
        match snapshot {
            Ok(snapshot) => lock(&self.draft).observe_topbar(&snapshot),
            Err(_) => {
                self.topbar_reader = None;
                lock(&self.draft).clear_topbar("reader_failed");
            }
        }
    }

    fn update_dead_enemy_marks(&self, now_ms: u64, gsi: Option<&GsiSnapshot>) {
        let command_generation = self.config.command_generation.load(Ordering::Acquire);
        let capture_active = self.capture_enabled
            && !self.recalibration_pending
            && !self.paused
            && !self.user_invalidated
            && self.occlusion != Some(true)
            && command_generation == self.command_generation;
        let (Some(output), Some(session_epoch)) = (self.output, self.session_epoch) else {
            return;
        };
        let Some(context) = topbar_read_context(
            Some(output),
            gsi,
            session_epoch,
            TOPBAR_READER_ENABLED.load(Ordering::Acquire),
            capture_active,
        ) else {
            return;
        };
        let dead_enemy_keys = {
            let draft = lock(&self.draft);
            draft.dead_enemy_hero_keys(Some(context.live_team), now_ms, session_epoch)
        };
        self.gsi
            .remove_dead_enemy_marks(&dead_enemy_keys, context.live_team, session_epoch);
    }

    fn admit_candidate(&mut self, candidate: CandidateFrame, now_ms: u64) -> bool {
        let _invalidate_gate = lock(&FRAME_INVALIDATE_GATE);
        if !game_phase_allows_capture(self.game_phase)
            || self.recalibration_pending
            || self.user_invalidated
            || candidate.command_generation
                != self.config.command_generation.load(Ordering::Acquire)
        {
            self.latest_admitted.clear();
            return false;
        }
        if self.occlusion == Some(true) {
            return false;
        }
        let Some(controller) = self.controller.as_mut() else {
            return false;
        };
        let Some(calibration_generation) = controller.generation() else {
            return false;
        };
        let header = FrameHeader {
            source: CaptureSource::Dxgi,
            session_epoch: candidate.session_epoch,
            calibration_generation,
            output_id: candidate.output_id,
            sequence: candidate.sequence,
            acquired_at_ms: candidate.acquired_at_ms,
        };
        if controller.admit(&header, now_ms).is_err() {
            return false;
        }
        self.lost = false;
        self.latest_admitted
            .replace(AdmittedPixels { candidate, header });
        true
    }

    fn analysis_tick(&mut self, now_ms: u64, gsi: Option<&GsiSnapshot>) {
        let commands = self.config.invalidation_state();
        let externally_invalidated =
            commands.invalidated || commands.generation != self.command_generation;
        let enemy = fresh_enemy_team(gsi);
        let crop_visible = self
            .controller
            .as_ref()
            .is_some_and(CaptureAccess::crop_visible)
            && game_phase_allows_capture(self.game_phase)
            && !self.recalibration_pending
            && !externally_invalidated
            && !self.user_invalidated;
        let latest_admitted = crop_visible.then(|| self.latest_admitted.read()).flatten();

        let mut coverage = if !game_phase_allows_capture(self.game_phase)
            || self.paused
            || externally_invalidated
            || self.user_invalidated
            || !self.capture_enabled
            || self.unsupported_reason.is_some()
            || self.recalibration_pending
            || self.lost
        {
            Coverage::Unavailable
        } else if self.occlusion == Some(true) {
            Coverage::Stale
        } else {
            self.controller
                .as_ref()
                .map_or(Coverage::Unavailable, |controller| {
                    controller.coverage(now_ms)
                })
        };

        // Hand the already-admitted minimap crop to Lab's bounded queue. This hook performs
        // no crop, encode, filesystem work, or blocking send on the capture thread.
        #[cfg(feature = "lab")]
        if coverage == Coverage::Valid
            && self.game_phase == Some(GamePhase::Live)
            && self.config.crop_confirmed()
            && self.recorder_snapshot.is_some()
            && gsi.as_ref().is_some_and(|snapshot| {
                snapshot.game_phase == Some(GamePhase::Live)
                    && snapshot.age_ms.is_some_and(|age| age <= 2_000)
            })
        {
            if let (
                Some(snapshot),
                Some(recorder_snapshot),
                Some(frame),
                Some(crop_rect),
                Some(output),
            ) = (
                gsi.as_ref(),
                self.recorder_snapshot.as_ref(),
                latest_admitted.as_ref(),
                self.profile_rect,
                self.output,
            ) {
                let candidate = &frame.candidate;
                if candidate.structural_ok
                    && snapshot.session_epoch == Some(candidate.session_epoch)
                    && recorder_snapshot.session_epoch == candidate.session_epoch
                {
                    let (ally_hero_ids, enemy_hero_ids) = self
                        .draft
                        .try_lock()
                        .ok()
                        .map(|draft| draft.recorder_lineups(recorder_snapshot.team_side))
                        .unwrap_or((None, None));
                    let team_side = recorder_snapshot.team_side.map(|side| match side {
                        crate::hero_stats::counters::Side::Radiant => "radiant".to_owned(),
                        crate::hero_stats::counters::Side::Dire => "dire".to_owned(),
                    });
                    let sample = crate::lab::minimap_recorder::FrameSample {
                        pixels: Arc::clone(&candidate.bgra),
                        width: candidate.width,
                        height: candidate.height,
                        stride: candidate.stride,
                        metadata: crate::lab::minimap_recorder::FrameMetadata {
                            session_epoch: candidate.session_epoch,
                            match_hash: recorder_snapshot.match_hash.clone(),
                            game_clock_seconds: recorder_snapshot.game_clock_seconds,
                            phase: "live".to_owned(),
                            capture_age_ms: now_ms.saturating_sub(candidate.acquired_at_ms),
                            crop_rect: crate::lab::minimap_recorder::RectData {
                                x: crop_rect.x,
                                y: crop_rect.y,
                                width: crop_rect.width,
                                height: crop_rect.height,
                            },
                            capture_size: crate::lab::minimap_recorder::Dimensions {
                                width: output.width,
                                height: output.height,
                            },
                            stale: false,
                            crop_confirmed: true,
                            game_build: None,
                            own_hero: if recorder_snapshot.own_hero_x.is_some()
                                || recorder_snapshot.own_hero_y.is_some()
                                || recorder_snapshot.own_hero_alive.is_some()
                                || recorder_snapshot.map_paused.is_some()
                            {
                                Some(crate::lab::minimap_recorder::OwnHeroFrameData {
                                    x: recorder_snapshot.own_hero_x,
                                    y: recorder_snapshot.own_hero_y,
                                    alive: recorder_snapshot.own_hero_alive,
                                    paused: recorder_snapshot.map_paused,
                                })
                            } else {
                                None
                            },
                            resolution: Some(crate::lab::minimap_recorder::Dimensions {
                                width: output.width,
                                height: output.height,
                            }),
                            dpi: Some(output.dpi),
                            capture_profile: self.profile_name.clone(),
                            dota_minimap_settings: Default::default(),
                            team_side,
                            ally_hero_ids,
                            enemy_hero_ids,
                        },
                    };
                    let _ = crate::lab::minimap_recorder::submit_from_capture_host(sample, now_ms);
                }
            }
        }

        let visible = latest_admitted.as_ref().and_then(|frame| {
            if coverage != Coverage::Valid
                || !frame.candidate.structural_ok
                || frame.candidate.command_generation != commands.generation
            {
                return None;
            }
            let pixels = &frame.candidate;
            let started = Instant::now();
            let mut report = self.analyzer.analyze(
                &pixels.bgra,
                pixels.width,
                pixels.height,
                pixels.stride,
                enemy,
            );
            // Inner crops have no HUD border. Their admitted structural state, rather
            // than analyze()'s Framed diagnostic, authorizes counts for this valid tick.
            if self.structural_mode() == StructuralMode::Inner {
                report.structural_ok = pixels.structural_ok;
            }
            let finished = Instant::now();
            self.analysis_duration
                .record(finished, finished.duration_since(started));
            if self.config.command_generation.load(Ordering::Acquire) != pixels.command_generation {
                return None;
            }
            visible_count(Some(&report), enemy, coverage)
        });
        if self.config.command_generation.load(Ordering::Acquire) != commands.generation {
            coverage = Coverage::Unavailable;
        }
        let vision_reason = if visible.is_some() {
            None
        } else if coverage != Coverage::Valid {
            Some(match coverage {
                Coverage::Stale => "coverage_stale",
                _ => "coverage_unavailable",
            })
        } else {
            Some(match latest_admitted.as_ref() {
                None => "no_admitted_frame",
                Some(frame) if !frame.candidate.structural_ok => "structural_not_ok",
                Some(frame) if frame.candidate.command_generation != commands.generation => {
                    "command_generation_changed"
                }
                Some(_) if enemy.is_none() => "enemy_team_unknown",
                Some(_) => "count_unavailable",
            })
        };
        let gsi_events = self.new_gsi_events(gsi);
        let input = TickInput {
            now_ms,
            coverage,
            visible,
            own: own_gsi(gsi),
            gsi_events,
        };
        let output = self.risk.tick(&input);
        self.log_risk_sources(risk_source_state(&output, coverage, gsi, vision_reason));
        log_risk_events(&output, gsi);
        if let Some(notice) = group_missing_notice_for_test_cue(&output, coverage, gsi) {
            crate::risk_test_cue::offer(notice);
        }
        let admission = self.admission.tick(&admission_input(now_ms, coverage, gsi));
        self.log_admission(&admission);
        let mut payload = risk_payload(&output);
        payload["admitted_alert"] = json!(admission.alert_active);
        let changed = self.last_risk_payload.as_ref() != Some(&payload);
        let heartbeat_due = self
            .last_risk_emit_ms
            .and_then(|last_ms| now_ms.checked_sub(last_ms))
            .is_some_and(|elapsed_ms| elapsed_ms >= RISK_HEARTBEAT_MS);
        if changed || heartbeat_due {
            self.events.emit_value("risk://state", payload.clone());
            self.last_risk_payload = Some(payload);
            self.last_risk_emit_ms = Some(now_ms);
        }
    }

    /// Logs an admission, a correction and every change of the admitted alert state. The fields are
    /// the gate result only: no hero, player or account data.
    fn log_admission(&mut self, step: &crate::risk_admission::AdmissionStep) -> bool {
        if !step.admitted && !step.revised && step.alert_active == self.last_admission_active {
            return false;
        }
        let gate = match step.gate {
            kohbor_risk::admission::Gate::Admit => "admit",
            kohbor_risk::admission::Gate::Blocked(reason) => reason.as_str(),
        };
        crate::log_info!(
            "capture_host",
            "risk_admission",
            "risk admission changed",
            gate = gate,
            admitted = step.admitted,
            revised = step.revised,
            alert_active = step.alert_active,
            player_relative_gate = crate::risk_admission::M3_PLAYER_RELATIVE_GATE,
        );
        self.last_admission_active = step.alert_active;
        true
    }

    /// Logs the risk sources when they change (not every tick), so a live log shows
    /// which source kept the meter unknown. Returns true when a line was written.
    fn log_risk_sources(&mut self, state: RiskSourceState) -> bool {
        if self.last_risk_sources.as_ref() == Some(&state) {
            return false;
        }
        crate::log_info!(
            "capture_host",
            "risk_sources",
            "risk sources changed",
            gsi_source = state.gsi_source,
            vision_source = state.vision_source,
            coverage = state.coverage,
            meter = state.meter,
            gsi_reason = state.gsi_reason,
            vision_reason = state.vision_reason,
            meter_reason = state.meter_reason,
        );
        self.last_risk_sources = Some(state);
        true
    }

    fn new_gsi_events(&mut self, gsi: Option<&GsiSnapshot>) -> Vec<&'static str> {
        let mut new_events = Vec::new();
        let Some(snapshot) = gsi else {
            return new_events;
        };
        // A different match (session epoch) starts a fresh key space.
        if snapshot.session_epoch != self.seen_gsi_epoch {
            self.seen_gsi_epoch = snapshot.session_epoch;
            self.seen_gsi_event_keys.clear();
            self.gsi_event_order.clear();
        }
        // Stale GSI is unknown: do not consume events the risk engine would ignore.
        if snapshot.age_ms.is_none_or(|age| age > 2000) {
            return new_events;
        }
        for event in &snapshot.recent_events {
            if !matches!(event.id, "health_low" | "health_danger") {
                continue;
            }
            let key = (event.id, event.at_ms);
            if self.seen_gsi_event_keys.insert(key) {
                self.gsi_event_order.push_back(key);
                new_events.push(event.id);
                while self.gsi_event_order.len() > MAX_SEEN_GSI_EVENT_KEYS {
                    if let Some(expired) = self.gsi_event_order.pop_front() {
                        self.seen_gsi_event_keys.remove(&expired);
                    }
                }
            }
        }
        new_events
    }

    fn clear_frames(&mut self) {
        self.latest_admitted.clear();
        self.consecutive_passes = 0;
    }

    fn set_occlusion(&mut self, occlusion: Option<bool>) {
        if self.occlusion == occlusion {
            return;
        }
        self.occlusion = occlusion;
        let state = match occlusion {
            Some(true) => "occluded",
            Some(false) => "visible",
            None => "unknown",
        };
        crate::log_info!(
            "capture_host",
            "occlusion_changed",
            "capture occlusion state changed",
            state = state
        );
    }

    /// Occlusion scans are bounded to one call per 500 ms, including across crop and
    /// phase changes. A newly appearing occluder can remain unseen until that poll.
    fn update_occlusion(&mut self, now: Instant) {
        let Some(rect) = self
            .profile_rect
            .filter(|_| self.unsupported_reason.is_none())
        else {
            self.set_occlusion(None);
            self.occlusion_rect = None;
            return;
        };
        if self.occlusion_rect != Some(rect) {
            // A result for an old crop says nothing about the new crop. Geometry
            // changes already start their own fresh calibration in refresh_capture_profile.
            self.occlusion_rect = Some(rect);
            self.set_occlusion(None);
        }
        if now < self.next_occlusion_check {
            return;
        }
        let was_occluded = self.occlusion == Some(true);
        let result = self.source.crop_occluded(rect);
        // Unknown never releases a known occlusion: only a definite Some(false) does.
        let occlusion = if was_occluded && result.is_none() {
            Some(true)
        } else {
            result
        };
        self.set_occlusion(occlusion);
        self.next_occlusion_check = now + OCCLUSION_INTERVAL;
        if was_occluded && self.occlusion != Some(true) {
            self.clear_frames();
            self.recalibration_pending = true;
            self.phase_reason = Some("calibrating");
        } else if self.occlusion == Some(true) {
            self.consecutive_passes = 0;
        }
    }

    fn phase(&self, now_ms: u64) -> &'static str {
        let commands = self.config.invalidation_state();
        if !self.capture_enabled {
            return "unsupported";
        }
        if self.paused {
            return "paused";
        }
        if commands.invalidated {
            return "unsupported";
        }
        if !game_phase_allows_capture(self.game_phase) {
            return capture_phase_label(None);
        }
        if self.unsupported_reason.is_some() {
            return "unsupported";
        }
        if self.lost {
            return "lost";
        }
        if self.occlusion == Some(true) {
            return "stale";
        }
        if commands.generation != self.command_generation || self.recalibration_pending {
            return "calibrating";
        }
        if self.session_epoch.is_none() {
            return "unknown";
        }
        self.controller.as_ref().map_or("unknown", |controller| {
            capture_phase_label(Some(controller.phase(now_ms)))
        })
    }

    fn phase_reason(&self, now_ms: u64) -> Option<&'static str> {
        let commands = self.config.invalidation_state();
        let calibrating = self.recalibration_pending
            || commands.generation != self.command_generation
            || self.controller.as_ref().is_none_or(|controller| {
                matches!(
                    controller.phase(now_ms),
                    CapturePhase::Calibrating | CapturePhase::RecalibrationNeeded
                )
            });
        resolve_phase_reason(PhaseReasonInputs {
            capture_enabled: self.capture_enabled,
            paused: self.paused,
            user_invalidated: commands.invalidated,
            waiting_for_game: !game_phase_allows_capture(self.game_phase),
            no_game_window: self.unsupported_reason == Some("no_game_window"),
            unsupported_reason: self.unsupported_reason,
            occluded: self.occlusion == Some(true),
            lost: self.lost,
            previous_reason: self.phase_reason,
            calibrating,
        })
    }

    fn frame_age_ms(&self, now_ms: u64) -> Option<u64> {
        self.latest_admitted
            .read()
            .and_then(|frame| now_ms.checked_sub(frame.candidate.acquired_at_ms))
    }

    fn publish_frame(&mut self, now: Instant, now_ms: u64) {
        let mut subscribers = lock(frame_subscribers());
        self.publish_frame_to(now, now_ms, &mut subscribers);
    }

    fn publish_frame_to<Sink: FrameSink>(
        &mut self,
        now: Instant,
        now_ms: u64,
        subscribers: &mut Vec<Sink>,
    ) {
        if self.paused
            || !game_phase_allows_capture(self.game_phase)
            || self.occlusion == Some(true)
            || self.recalibration_pending
        {
            return;
        }
        let _invalidate_gate = lock(&FRAME_INVALIDATE_GATE);
        if self.user_invalidated {
            return;
        }
        let Some(frame) = self.latest_admitted.read() else {
            return;
        };
        if frame.candidate.command_generation
            != self.config.command_generation.load(Ordering::Acquire)
        {
            return;
        }
        let crop_visible = self
            .controller
            .as_ref()
            .is_some_and(CaptureAccess::crop_visible);
        send_frame(
            &frame,
            crop_visible,
            now,
            now_ms,
            &self.header_codec,
            &mut self.display,
            subscribers,
        );
    }

    fn publish_status(&mut self, now: Instant, now_ms: u64) {
        let config = self.config.get();
        let phase = self.phase(now_ms);
        let phase_reason = self.phase_reason(now_ms);
        let mut payload = status_payload(
            phase,
            self.display.sent_rate.rate(now),
            self.frame_age_ms(now_ms),
            self.profile_name.as_deref(),
            self.controller.as_ref().and_then(CaptureAccess::generation),
        );
        payload["crop_confirmed"] = json!(config.crop_confirmed);
        payload["grab_fps"] = json!(self.capture_rate.rate(now));
        payload["grab_timeouts_per_s"] = json!(self.grab_timeouts.rate(now));
        payload["sent_total"] = json!(self.display.sent_total);
        payload["grab_total"] = json!(self.grab_total);
        payload["display_fps"] = json!(config.display_fps);
        payload["paused"] = json!(config.paused);
        payload["phase_reason"] = json!(phase_reason);
        payload["phase_detail"] = json!(self.phase_detail.as_deref());
        payload["grab_ms_mean"] = json!(self.grab_duration.mean_ms(now));
        payload["analysis_ms_mean"] = json!(self.analysis_duration.mean_ms(now));
        #[cfg(feature = "lab")]
        {
            payload["minimap_recording"] = json!(crate::lab::minimap_recorder::recording_enabled());
        }
        if self.last_logged_status != Some((phase, phase_reason)) {
            self.last_logged_status = Some((phase, phase_reason));
            crate::log_info!(
                "capture_host",
                "status_changed",
                "capture status changed",
                phase = phase,
                phase_reason = phase_reason
            );
        }
        if now.saturating_duration_since(self.last_info_summary) >= Duration::from_secs(30) {
            crate::log_info!(
                "capture_host",
                "summary",
                "capture host 30 second summary",
                sent_fps = self.display.sent_rate.rate(now),
                grab_fps = self.capture_rate.rate(now),
                grab_ms_mean = self.grab_duration.mean_ms(now),
                analysis_ms_mean = self.analysis_duration.mean_ms(now),
                cycle_ms_mean = self.cycle_duration.mean_ms(now),
                cycle_ms_max = self.cycle_duration.max_ms(now),
                lookup_ms_mean = self.lookup_duration.mean_ms(now),
                timeouts_per_s = self.grab_timeouts.rate(now),
                phase = phase
            );
            self.last_info_summary = now;
        }
        if now.saturating_duration_since(self.last_debug_summary) >= Duration::from_secs(5) {
            crate::log_debug!(
                "capture_host",
                "summary",
                "capture host 5 second summary",
                sent_fps = self.display.sent_rate.rate(now),
                grab_fps = self.capture_rate.rate(now),
                grab_ms_mean = self.grab_duration.mean_ms(now),
                analysis_ms_mean = self.analysis_duration.mean_ms(now),
                cycle_ms_mean = self.cycle_duration.mean_ms(now),
                cycle_ms_max = self.cycle_duration.max_ms(now),
                lookup_ms_mean = self.lookup_duration.mean_ms(now),
                timeouts_per_s = self.grab_timeouts.rate(now),
                phase = phase
            );
            self.last_debug_summary = now;
        }
        *lock(capture_status_slot()) = Some(payload.clone());
        self.events.emit_value("capture://status", payload);
    }

    fn publish_resource(&mut self, now: Instant, now_ms: u64) {
        let sample_result = catch_unwind(AssertUnwindSafe(|| self.resources.read()));
        let mut sampler_failed = sample_result.is_err();
        let sample = sample_result.ok();
        let gpu_local_bytes = if self.source_open {
            let gpu_result = catch_unwind(AssertUnwindSafe(|| self.source.gpu_local_bytes()));
            sampler_failed |= gpu_result.is_err();
            gpu_result.ok().flatten()
        } else {
            None
        };
        if sampler_failed && !self.resource_failure_active {
            crate::log_warn!("resources", "sampler_failed", "resource sampler panicked");
        } else if !sampler_failed && self.resource_failure_active {
            crate::log_info!(
                "resources",
                "sampler_recovered",
                "resource sampler recovered"
            );
        }
        self.resource_failure_active = sampler_failed;
        let mut payload = resource_payload(
            sample,
            gpu_local_bytes,
            self.capture_rate.rate(now),
            self.frame_age_ms(now_ms),
        );
        payload["draft_bar_cycle_ms_mean"] = json!(self.draft_duration.mean_ms(now));
        self.events.emit_value("resource://sample", payload);
    }

    fn handle_panic(&mut self, now: Instant, now_ms: u64) {
        self.phase_detail = None;
        self.lost = true;
        self.phase_reason = Some("reopening");
        self.clear_frames();
        lock(&self.draft).withdraw(Some("capture_reopening".to_owned()));
        let _ = catch_unwind(AssertUnwindSafe(|| self.close_source("capture_panic")));
        self.schedule_retry(now);
        let config = self.config.get();
        let mut payload = status_payload(
            "lost",
            self.display.sent_rate.rate(now),
            self.frame_age_ms(now_ms),
            self.profile_name.as_deref(),
            self.controller.as_ref().and_then(CaptureAccess::generation),
        );
        payload["crop_confirmed"] = json!(config.crop_confirmed);
        payload["grab_fps"] = json!(self.capture_rate.rate(now));
        payload["grab_timeouts_per_s"] = json!(self.grab_timeouts.rate(now));
        payload["sent_total"] = json!(self.display.sent_total);
        payload["grab_total"] = json!(self.grab_total);
        payload["display_fps"] = json!(config.display_fps);
        payload["paused"] = json!(config.paused);
        payload["phase_reason"] = json!(self.phase_reason(now_ms));
        payload["phase_detail"] = json!(self.phase_detail.as_deref());
        payload["grab_ms_mean"] = json!(self.grab_duration.mean_ms(now));
        payload["analysis_ms_mean"] = json!(self.analysis_duration.mean_ms(now));
        *lock(capture_status_slot()) = Some(payload.clone());
    }
}

fn run_capture_host(
    app: tauri::AppHandle,
    gsi: GsiView,
    resources: ResourceView,
    config: Arc<CaptureConfigStore>,
    draft: Arc<Mutex<DraftBarMemory>>,
) {
    let capture_enabled = std::env::var("KOHBOR_CAPTURE").ok().as_deref() != Some("0");
    let now = Instant::now();
    let services = WorkerServices {
        analyzer: MinimapAnalyzer,
        risk: RiskEngine::new(),
        events: app,
        header_codec: MvpFrameHeaderCodec,
        gsi,
        resources,
        capture_enabled,
        config,
        proposer: Box::new(CvFrameProposer),
    };
    let mut worker = CaptureHostWorker::<
        NativeFrameSource,
        CaptureControllerAccess,
        MinimapAnalyzer,
        RiskEngine,
        tauri::AppHandle,
        MvpFrameHeaderCodec,
    >::new(NativeFrameSource::new(), services, now);
    worker.draft = draft;
    worker.draft_references = load_draft_references;
    worker.level_templates = load_level_templates;
    worker.run();
}

/// Render the scoreboard level templates from the installed game fonts and log the outcome:
/// counts and a failure code only, never a path.
fn load_level_templates() -> Option<crate::scoreboard_reader::LevelTemplates> {
    let result = crate::intake::locate_game()
        .map_err(|_| "game_not_found")
        .and_then(|game| crate::scoreboard_reader::LevelTemplates::from_game(&game));
    match result {
        Ok(templates) => {
            crate::log_info!(
                "capture_host",
                "scoreboard_level_templates",
                "scoreboard level templates built",
                templates = templates.len(),
                failure = "none"
            );
            Some(templates)
        }
        Err(failure) => {
            crate::log_info!(
                "capture_host",
                "scoreboard_level_templates",
                "scoreboard level templates not built",
                templates = 0,
                failure = failure
            );
            None
        }
    }
}

/// Build 5b references from the installed game and log the outcome: counts, a failure code and
/// the bounded internal `npc_dota_hero_*` ids that have no reference image (game data, not player
/// data); never a path (paths contain the Windows user name) or a display name.
fn load_draft_references() -> DraftBarMatcher {
    let Ok(game) = crate::intake::locate_game() else {
        crate::log_info!(
            "capture_host",
            "draft_references_built",
            "draft bar references not built",
            built = 0,
            failure = "game_not_found"
        );
        return DraftBarMatcher::empty();
    };
    let Ok(vpk) = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")) else {
        crate::log_info!(
            "capture_host",
            "draft_references_built",
            "draft bar references not built",
            built = 0,
            failure = "vpk_unreadable"
        );
        return DraftBarMatcher::empty();
    };
    let (matcher, report) = DraftBarMatcher::from_vpk_with_report(&vpk);
    crate::log_info!(
        "capture_host",
        "draft_references_built",
        "draft bar references built",
        roster = report.roster,
        built = report.built,
        ycocg = report.ycocg,
        missing = report.missing,
        missing_ids = report.missing_ids_field(),
        unreadable = report.unreadable,
        decode_failed = report.decode_failed,
        templates = report.templates(),
        alternates_added = report.alternates_added,
        heroes_with_alternates = report.heroes_with_alternates,
        failure = report.failure
    );
    matcher
}

/// An intake health event with its original observation timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GsiEvent {
    pub id: &'static str,
    pub at_ms: u64,
}

/// Phase supplied by the intake, separate from the risk engine's Live-only in_match flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePhase {
    Draft,
    Pregame,
    Live,
    PostGame,
}

impl From<kohbor_gsi::Phase> for GamePhase {
    fn from(phase: kohbor_gsi::Phase) -> Self {
        match phase {
            kohbor_gsi::Phase::Draft => Self::Draft,
            kohbor_gsi::Phase::Pregame => Self::Pregame,
            kohbor_gsi::Phase::Live => Self::Live,
            kohbor_gsi::Phase::PostGame => Self::PostGame,
        }
    }
}

fn game_phase_allows_capture(phase: Option<GamePhase>) -> bool {
    matches!(phase, Some(GamePhase::Pregame | GamePhase::Live))
}

#[derive(Clone, Copy)]
struct TopbarReadContext {
    geometry: crate::topbar_cv::TopbarGeometry,
    live_team: crate::hero_stats::counters::Side,
    game_clock_s: Option<i32>,
}

struct TopbarReadObservation {
    context: TopbarReadContext,
    width: u32,
    height: u32,
    stride: u32,
    frame_generation: u64,
    observed_at_ms: u64,
    session_epoch: u64,
}

/// The top-bar reader is admitted only for the supported output and a fresh Live GSI snapshot
/// from the same session. Its setting and the capture host's pause/invalidation gates are passed
/// explicitly so a caller cannot accidentally widen the read window.
fn topbar_read_context(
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
struct ScoreboardGrab {
    width: u32,
    height: u32,
    stride: u32,
    occluded_rows: [bool; SLOT_COUNT],
}

/// Pure scoreboard gate: the first failed condition as a fixed, log-safe name, or `None` when the
/// read may proceed: supported output, active capture, Live or Pregame with `in_match`, fresh GSI
/// of `session_epoch` and draft memory bound to the same epoch. It does not stop once the roster
/// is complete (owner clarification 2026-12-09: every opening is read).
fn scoreboard_gate_failure(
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
struct ScoreboardDiag {
    window_started: Option<Instant>,
    /// The sampler was evaluated in the current cycle.
    evaluated: bool,
    samples_attempted: u64,
    samples_due: u64,
    samples_taken: u64,
    skipped: Vec<(&'static str, u64)>,
    last_sample_rows_clear: Option<usize>,
    /// Samples the coarse panel rule would have opened but the stricter flat-dark clause
    /// rejected (`scoreboard_reader::PanelCheck::rejected_by_flat_clause`). Log-only.
    panel_flat_rejects: u64,
    /// Samples where a read was due but the frame failed the panel check, so it was not read
    /// (`scoreboard_reader::SampleRead::SkippedFrameClosed`). Log-only.
    reads_skipped_frame_closed: u64,
}

impl ScoreboardDiag {
    fn skip(&mut self, reason: &'static str) {
        match self.skipped.iter_mut().find(|(name, _)| *name == reason) {
            Some((_, count)) => *count += 1,
            None => self.skipped.push((reason, 1)),
        }
    }
}

const SCOREBOARD_DIAG_INTERVAL: Duration = Duration::from_secs(5);

pub(crate) fn draft_epoch(snapshot: &GsiSnapshot) -> Option<u64> {
    draft_gate(snapshot).ok()
}

/// Draft Bar capture gate with the first failed condition as a log-safe reason code.
fn draft_gate(snapshot: &GsiSnapshot) -> Result<u64, &'static str> {
    if snapshot.game_phase != Some(GamePhase::Draft) {
        return Err("not_draft_phase");
    }
    if !snapshot.draft_bar_allowed {
        return Err("draft_bar_not_allowed");
    }
    if snapshot
        .draft_age_ms
        .is_none_or(|age| age > kohbor_gsi::FRESH_MAX_AGE_MS)
    {
        return Err("gsi_not_fresh");
    }
    snapshot.session_epoch.ok_or("no_session_epoch")
}

/// Own-hero facts read from the intake snapshot. Unknown fields remain unknown unless observed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GsiSnapshot {
    /// "radiant" or "dire".
    pub team: Option<String>,
    /// The admitted match/session generation, if one is present in the read model.
    pub session_epoch: Option<u64>,
    pub alive: Option<bool>,
    pub hp_pct: Option<u8>,
    /// Set by the intake producer only while its phase is Live.
    pub in_match: bool,
    /// Current intake phase. Unknown/no GSI must not authorize screen capture.
    pub game_phase: Option<GamePhase>,
    /// Native-only eligibility for the three draft screens.
    pub draft_bar_allowed: bool,
    pub age_ms: Option<u64>,
    /// Age of the latest admitted payload, read from intake for the draft gate only. The own
    /// snapshot withholds `source.age_ms` outside Pregame/Live, so `age_ms` is always unknown
    /// during the draft and cannot gate Draft Bar capture.
    pub draft_age_ms: Option<u64>,
    /// Own team and own hero key (`npc_dota_hero_*`) from verified GSI in a draft screen, for
    /// the roster's own slot. Unknown otherwise.
    pub own_side: Option<crate::hero_stats::counters::Side>,
    pub own_hero_key: Option<String>,
    /// Exact draft screen ("hero_selection" | "strategy_time") from verified GSI while the
    /// Draft Bar is allowed; `None` otherwise, including TEAM_SHOWCASE. Draft Bar frames are
    /// scored and merged into the roster only while this is known (owner 2026-12-11).
    pub draft_screen: Option<&'static str>,
    /// Health events detected in the recent GSI window. Defaults to empty.
    pub recent_events: Vec<GsiEvent>,
    /// Game clock in seconds (`map.clock_time.value`, negative before the horn); evidence log only.
    pub game_clock_s: Option<i64>,
}

impl GsiSnapshot {
    /// Parses an own-snapshot 2.0.0 value. Missing or invalid fields stay `None`.
    pub fn from_snapshot(snapshot: &Value) -> Self {
        let own = &snapshot["own"];
        let value = |name: &str| &own["fields"][name]["value"];
        let hp = value("hp").as_u64();
        let max_hp = value("max_hp").as_u64();
        let hp_pct = match (hp, max_hp) {
            (Some(hp), Some(max)) if max > 0 => {
                Some(((u128::from(hp) * 100) / u128::from(max)).min(100) as u8)
            }
            _ => None,
        };
        Self {
            team: own["team"].as_str().map(str::to_owned),
            session_epoch: snapshot["session_epoch"].as_u64(),
            alive: value("alive").as_bool(),
            hp_pct,
            in_match: false,
            game_phase: None,
            draft_bar_allowed: false,
            age_ms: snapshot["source"]["age_ms"].as_u64(),
            draft_age_ms: None,
            own_side: None,
            own_hero_key: None,
            draft_screen: None,
            recent_events: Vec::new(),
            game_clock_s: snapshot["map"]["clock_time"]["value"].as_i64(),
        }
    }
}

/// GSI snapshot plus the Lab recorder's intake snapshot, read together.
#[cfg(feature = "lab")]
type RecorderRead = Arc<
    dyn Fn() -> (
            GsiSnapshot,
            Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
        ) + Send
        + Sync,
>;

/// Read-only accessor for the own-hero facts.
type DeadMarkSink = dyn Fn(&[String], crate::hero_stats::counters::Side, u64) + Send + Sync;

#[derive(Clone)]
pub struct GsiView {
    read: Arc<dyn Fn() -> GsiSnapshot + Send + Sync>,
    dead_mark: Arc<DeadMarkSink>,
    #[cfg(feature = "lab")]
    recorder_read: Option<RecorderRead>,
}

impl GsiView {
    // A Lab build wires the host through `with_minimap_recorder`; tests still use `new`.
    #[cfg_attr(feature = "lab", allow(dead_code))]
    pub fn new(read: impl Fn() -> GsiSnapshot + Send + Sync + 'static) -> Self {
        Self {
            read: Arc::new(read),
            dead_mark: Arc::new(|_, _, _| {}),
            #[cfg(feature = "lab")]
            recorder_read: None,
        }
    }

    /// Attach the intake-owned mark sink. Keys are passed only after the capture host has
    /// released the roster lock, so the intake callback never participates in nested locking.
    pub fn with_dead_mark_sink(
        mut self,
        sink: impl Fn(&[String], crate::hero_stats::counters::Side, u64) + Send + Sync + 'static,
    ) -> Self {
        self.dead_mark = Arc::new(sink);
        self
    }

    fn remove_dead_enemy_marks(
        &self,
        keys: &[String],
        live_team: crate::hero_stats::counters::Side,
        session_epoch: u64,
    ) {
        if !keys.is_empty() {
            (self.dead_mark)(keys, live_team, session_epoch);
        }
    }

    #[cfg(feature = "lab")]
    pub fn with_minimap_recorder(
        read: impl Fn() -> (
                GsiSnapshot,
                Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
            ) + Send
            + Sync
            + 'static,
    ) -> Self {
        let paired: Arc<
            dyn Fn() -> (
                    GsiSnapshot,
                    Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
                ) + Send
                + Sync,
        > = Arc::new(read);
        let gsi_read = Arc::clone(&paired);
        Self {
            read: Arc::new(move || gsi_read().0),
            dead_mark: Arc::new(|_, _, _| {}),
            recorder_read: Some(paired),
        }
    }

    pub fn read(&self) -> GsiSnapshot {
        (self.read)()
    }

    #[cfg(feature = "lab")]
    fn read_with_minimap_recorder(
        &self,
    ) -> (
        GsiSnapshot,
        Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
    ) {
        self.recorder_read
            .as_ref()
            .map(|read| read())
            .unwrap_or_else(|| ((self.read)(), None))
    }
}

/// App-group resource sample (the same one `runtime_get_status` uses). `None` is unknown, never 0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ResourceSample {
    pub cpu_percent: Option<f64>,
    pub working_set_bytes: Option<u64>,
}

/// Read-only accessor. Monitoring only: no code path may use it to admit, throttle or refuse anything.
#[derive(Clone)]
pub struct ResourceView(Arc<dyn Fn() -> ResourceSample + Send + Sync>);

impl ResourceView {
    pub fn new(read: impl Fn() -> ResourceSample + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }
    pub fn read(&self) -> ResourceSample {
        (self.0)()
    }
}

/// Starts the capture host on a dedicated, below-normal-priority thread.
pub fn start(app: tauri::AppHandle, gsi: GsiView, resources: ResourceView, data_dir: PathBuf) {
    if HOST_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let config = CAPTURE_CONFIG
        .get_or_init(|| Arc::new(CaptureConfigStore::open(data_dir)))
        .clone();
    let worker_app = app.clone();
    let draft = Arc::new(Mutex::new(DraftBarMemory::default()));
    let _ = DRAFT_BAR.set(DraftBarAccess {
        memory: draft.clone(),
        gsi: gsi.clone(),
        config: config.clone(),
    });
    match thread::Builder::new()
        .name("capture-host".to_owned())
        .spawn(move || {
            crate::host::set_current_thread_priority(crate::host::ThreadPriority::BelowNormal);
            run_capture_host(worker_app, gsi, resources, config, draft);
        }) {
        Ok(worker) => *lock(&HOST_THREAD) = Some(worker),
        Err(error) => {
            let status = status_payload("lost", None, None, None, None);
            *lock(capture_status_slot()) = Some(status.clone());
            app.emit_value("capture://status", status);
            crate::log_error!(
                "capture_host",
                "thread_start_failed",
                format!("capture-host unavailable: {error}")
            );
        }
    }
}

/// Called only after the host has persisted the user's setting. Disabling it clears the shared
/// top-bar fields synchronously; the capture worker drops its private templates on its next tick.
pub(crate) fn set_topbar_reader_enabled(enabled: bool) {
    TOPBAR_READER_ENABLED.store(enabled, Ordering::Release);
    if !enabled {
        if let Some(draft) = DRAFT_BAR.get() {
            lock(&draft.memory).clear_topbar("setting_disabled");
        }
    }
}

pub(crate) fn stop() {
    HOST_STOP.store(true, Ordering::Release);
    let worker = lock(&HOST_THREAD).take();
    if let Some(worker) = worker {
        let _ = worker.join();
    }
    if let Some(draft) = DRAFT_BAR.get() {
        lock(&draft.memory).observe(None, true, false);
    }
}

fn draft_bar_window_allowed(label: &str) -> bool {
    label == "control"
}

#[tauri::command(async)]
pub(crate) fn draft_bar_read(
    webview: tauri::Webview,
    expected_epoch: u64,
) -> CommandResult<tauri::ipc::Response> {
    if !draft_bar_window_allowed(webview.label()) {
        return Err("draft bar is available only in the control window".into());
    }
    let Some(draft) = DRAFT_BAR.get() else {
        return DraftBarMemory::default()
            .packet(None, Instant::now(), false)
            .map(tauri::ipc::Response::new)
            .map_err(CommandError::from);
    };
    let memory = lock(&draft.memory);
    let snapshot = draft.gsi.read();
    let epoch = if HOST_STOP.load(Ordering::Acquire) {
        None
    } else {
        draft_epoch(&snapshot).filter(|epoch| *epoch == expected_epoch)
    };
    let (config, _, _, commands) = draft.config.snapshot();
    memory
        .packet(
            epoch,
            Instant::now(),
            !config.paused && !commands.invalidated,
        )
        .map(tauri::ipc::Response::new)
        .map_err(CommandError::from)
}

/// Read only the fresh, identified hero keys from the existing 5b memory packet. The packet's
/// pixels and other metadata remain local and are not returned to the draft-column host.
pub(crate) fn draft_bar_snapshot() -> crate::hero_stats::host::DraftBarObservation {
    let Some(draft) = DRAFT_BAR.get() else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let memory = lock(&draft.memory);
    let snapshot = draft.gsi.read();
    let epoch = if HOST_STOP.load(Ordering::Acquire) {
        None
    } else {
        draft_epoch(&snapshot)
    };
    let Some(epoch) = epoch else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let (config, _, _, commands) = draft.config.snapshot();
    let display_enabled = !config.paused && !commands.invalidated;
    let Ok(packet) = memory.packet(Some(epoch), Instant::now(), display_enabled) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let Some(header) = packet.get(..4) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let metadata_len = u32::from_le_bytes(header.try_into().unwrap_or_default()) as usize;
    let Some(metadata) = packet.get(4..4usize.saturating_add(metadata_len)) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let Ok(metadata) = serde_json::from_slice::<Value>(metadata) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let available = metadata.get("active").and_then(Value::as_bool) == Some(true)
        && metadata.get("has_frame").and_then(Value::as_bool) == Some(true)
        && display_enabled;
    if !available {
        return crate::hero_stats::host::DraftBarObservation::default();
    }
    let slots: Vec<crate::hero_stats::counters::IdentifiedSlot> = metadata
        .get("slots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|slot| slot.get("reason").and_then(Value::as_str) == Some("identified"))
        .filter_map(|slot| {
            let key = slot.get("hero_id").and_then(Value::as_str)?;
            (key.starts_with("npc_dota_hero_") && key.len() <= 128).then(|| {
                crate::hero_stats::counters::IdentifiedSlot {
                    hero_key: key.to_owned(),
                    side: slot
                        .get("team")
                        .and_then(Value::as_str)
                        .and_then(crate::hero_stats::counters::Side::from_slot_team),
                }
            })
        })
        .collect();
    crate::hero_stats::host::DraftBarObservation {
        available,
        hero_keys: slots.iter().map(|slot| slot.hero_key.clone()).collect(),
        slots,
    }
}

/// The five enemy slots in strip order (the roster's own slot order, Radiant 0-4 or Dire 5-9),
/// each with its held hero or `None` when that slot is still unknown, only from the current,
/// fresh Live GSI session. The roster is held in match-local draft memory; no pixels or other
/// fields leave this accessor. `Err("ROSTER_UNKNOWN")` when a session precondition fails or when no
/// enemy hero is known. A hero held in two or more of the ten slots (either team) is `None` in
/// every slot that holds it (unknown beats wrong, owner 2026-12-11).
/// A consumer that needs all five heroes must check that every slot is `Some` itself.
pub(crate) fn enemy_roster_snapshot() -> Result<Vec<Option<String>>, &'static str> {
    let Some(draft) = DRAFT_BAR.get() else {
        return Err("ROSTER_UNKNOWN");
    };
    let memory = lock(&draft.memory);
    let snapshot = draft.gsi.read();
    enemy_roster_slots(
        EnemyRosterGate {
            gsi_epoch: snapshot.session_epoch,
            memory_epoch: memory.session_epoch(),
            live: snapshot.game_phase == Some(GamePhase::Live),
            in_match: snapshot.in_match,
            fresh: snapshot
                .age_ms
                .is_some_and(|age| age <= kohbor_gsi::FRESH_MAX_AGE_MS),
            team: snapshot.team.as_deref(),
        },
        &memory.roster().slots,
    )
}

/// Session preconditions of [`enemy_roster_slots`], read from the GSI snapshot and draft memory.
#[derive(Clone, Copy, Debug)]
struct EnemyRosterGate<'a> {
    gsi_epoch: Option<u64>,
    memory_epoch: Option<u64>,
    live: bool,
    in_match: bool,
    fresh: bool,
    team: Option<&'a str>,
}

/// Pure core of [`enemy_roster_snapshot`]: the five enemy slots in roster order with `None` for
/// an unknown (or malformed) hero or a hero held in two or more of the ten slots; `Err` when a
/// precondition fails or no enemy is known.
fn enemy_roster_slots(
    gate: EnemyRosterGate<'_>,
    slots: &[crate::draft_roster::SlotProfile],
) -> Result<Vec<Option<String>>, &'static str> {
    let epoch = gate.gsi_epoch.ok_or("ROSTER_UNKNOWN")?;
    if !gate.live || !gate.in_match || !gate.fresh || gate.memory_epoch != Some(epoch) {
        return Err("ROSTER_UNKNOWN");
    }
    let own_side = gate
        .team
        .and_then(crate::hero_stats::counters::Side::from_slot_team)
        .ok_or("ROSTER_UNKNOWN")?;
    let own_side_name = match own_side {
        crate::hero_stats::counters::Side::Radiant => "radiant",
        crate::hero_stats::counters::Side::Dire => "dire",
    };
    // A hero held in two or more of the ten slots (either team) is unknown in every slot that
    // holds it (owner 2026-12-11); the roster memory is unchanged.
    let heroes = crate::draft_roster::output_heroes(slots);
    let enemies: Vec<Option<String>> = slots
        .iter()
        .zip(&heroes)
        .filter(|(slot, _)| slot.side != own_side_name)
        .map(|(_, hero)| {
            hero.filter(|hero| hero.starts_with("npc_dota_hero_") && hero.len() <= 128)
                .map(str::to_owned)
        })
        .collect();
    let known: Vec<&String> = enemies.iter().flatten().collect();
    let unique = known.iter().collect::<std::collections::HashSet<_>>();
    if enemies.len() != 5 || known.is_empty() || unique.len() != known.len() {
        return Err("ROSTER_UNKNOWN");
    }
    Ok(enemies)
}

#[tauri::command(async)]
pub(crate) async fn capture_get_config() -> CaptureConfig {
    CAPTURE_CONFIG
        .get()
        .map_or_else(CaptureConfig::default, |store| store.get())
}

#[tauri::command(async)]
pub(crate) async fn capture_set_config(patch: Value) -> CommandResult<CaptureConfig> {
    let config = test_config_store()?.set(parse_config_patch(patch)?)?;
    crate::log_info!(
        "capture_host",
        "config_changed",
        "capture configuration changed",
        crop_dx = config.crop.dx,
        crop_dy = config.crop.dy,
        crop_dw = config.crop.dw,
        crop_dh = config.crop.dh,
        display_fps = config.display_fps,
        paused = config.paused
    );
    Ok(config)
}

#[tauri::command(async)]
pub(crate) async fn capture_reset_crop() -> CommandResult<CaptureConfig> {
    let config = test_config_store()?.reset_crop()?;
    crate::log_info!(
        "capture_host",
        "crop_reset",
        "capture crop reset",
        crop_dx = config.crop.dx,
        crop_dy = config.crop.dy,
        crop_dw = config.crop.dw,
        crop_dh = config.crop.dh
    );
    Ok(config)
}

#[tauri::command(async)]
pub(crate) async fn capture_propose_crop() -> CommandResult<CaptureConfig> {
    let config = test_config_store()?.request_proposal();
    crate::log_info!(
        "capture_host",
        "crop_proposal_requested",
        "crop proposal requested"
    );
    Ok(config)
}

#[tauri::command(async)]
pub(crate) async fn capture_accept_proposal() -> CommandResult<CaptureConfig> {
    let config = test_config_store()?.accept_proposal()?;
    crate::log_info!(
        "capture_host",
        "crop_proposal_accepted",
        "crop proposal accepted",
        crop_dx = config.crop.dx,
        crop_dy = config.crop.dy,
        crop_dw = config.crop.dw,
        crop_dh = config.crop.dh
    );
    Ok(config)
}

#[tauri::command(async)]
pub(crate) async fn capture_confirm_crop() -> CommandResult<CaptureConfig> {
    let config = test_config_store()?.confirm_crop()?;
    crate::log_info!(
        "capture_host",
        "crop_confirmed",
        "capture crop confirmed",
        crop_dx = config.crop.dx,
        crop_dy = config.crop.dy,
        crop_dw = config.crop.dw,
        crop_dh = config.crop.dh
    );
    Ok(config)
}

#[tauri::command(async)]
pub(crate) async fn capture_retry() -> CommandResult<CaptureConfig> {
    let config = test_config_store()?.retry();
    crate::log_info!("capture_host", "retry_requested", "capture retry requested");
    Ok(config)
}

#[tauri::command(async)]
pub(crate) fn minimap_subscribe(on_frame: Channel<InvokeResponseBody>) -> CommandResult<()> {
    let mut subscribers = lock(frame_subscribers());
    subscribers.push(on_frame);
    // No unsubscribe path exists: keep only the newest subscribers so a remounting
    // renderer cannot grow this list without bound while no frames are sent.
    while subscribers.len() > MAX_FRAME_SUBSCRIBERS {
        subscribers.remove(0);
    }
    Ok(())
}

#[tauri::command(async)]
pub(crate) fn capture_status() -> Value {
    lock(capture_status_slot())
        .clone()
        .unwrap_or_else(unknown_capture_status)
}

#[tauri::command(async)]
pub(crate) fn capture_invalidate() -> CommandResult<()> {
    test_config_store()?.invalidate_user();
    crate::log_info!("capture_host", "invalidated", "capture invalidated by user");
    Ok(())
}

#[cfg(test)]
mod tests;

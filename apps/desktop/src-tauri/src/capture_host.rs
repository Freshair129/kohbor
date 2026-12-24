//! MVP-1 W3 host capture loop, frame transport, and observation/risk event bridge.

use crate::command_error::{CommandError, CommandResult};
use crate::draft_bar::{draft_bar_geometry, DraftBarMatcher, DraftBarMemory, SLOT_COUNT};
use crate::util::lock;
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
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::Emitter;
use tauri::{Listener as _, Manager as _};

mod config;
mod draft_bar;
mod gsi_view;
mod pacing;
mod roster_log;
mod topbar_scoreboard;
mod worker_analysis;
mod worker_diag;
mod worker_draft;
mod worker_proposal;
mod worker_publish;
mod worker_scoreboard;
use config::CaptureConfigStore;
#[cfg(test)]
use config::ScreenRect;
pub use config::{CaptureConfig, CaptureConfigPatch, CropOffsets, ProposalStatus};
pub(crate) use draft_bar::*;
pub use gsi_view::*;
use pacing::*;
use roster_log::*;
use topbar_scoreboard::*;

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
static FRAME_SUBSCRIBERS: OnceLock<Mutex<Vec<FrameSubscriber<Channel<InvokeResponseBody>>>>> =
    OnceLock::new();
static FRAME_ACK_LISTENER: std::sync::Once = std::sync::Once::new();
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

fn frame_subscribers() -> &'static Mutex<Vec<FrameSubscriber<Channel<InvokeResponseBody>>>> {
    FRAME_SUBSCRIBERS.get_or_init(|| Mutex::new(Vec::new()))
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
    /// `Ok(false)` means the frame was skipped and the subscriber stays.
    fn send_raw(&mut self, bytes: &[u8]) -> Result<bool, ()>;
}

impl FrameSink for Channel<InvokeResponseBody> {
    fn send_raw(&mut self, bytes: &[u8]) -> Result<bool, ()> {
        self.send(InvokeResponseBody::Raw(bytes.to_vec()))
            .map(|()| true)
            .map_err(|_| ())
    }
}

/// Frames a webview may hold unacknowledged. Tauri keeps each sent frame until the webview
/// fetches it, with no limit of its own, so the limit has to be here.
const MAX_FRAMES_IN_FLIGHT: u32 = 3;
/// The renderer emits this once per frame it received; the payload is its webview label.
const FRAME_ACK_EVENT: &str = "kohbor://minimap-ack";

struct FrameSubscriber<S> {
    webview: String,
    sink: S,
    in_flight: u32,
    skipped: u64,
}

impl<S: FrameSink> FrameSink for FrameSubscriber<S> {
    fn send_raw(&mut self, bytes: &[u8]) -> Result<bool, ()> {
        if self.in_flight >= MAX_FRAMES_IN_FLIGHT {
            self.skipped = self.skipped.saturating_add(1);
            return Ok(false);
        }
        let handed_over = self.sink.send_raw(bytes)?;
        if handed_over {
            self.in_flight += 1;
        }
        Ok(handed_over)
    }
}

fn subscribe_frames<S>(subscribers: &mut Vec<FrameSubscriber<S>>, webview: &str, sink: S) {
    // A webview shows one map at a time, so its newest channel replaces the older one.
    // Dropping the old channel also releases what the renderer buffered for it.
    subscribers.retain(|subscriber| subscriber.webview != webview);
    subscribers.push(FrameSubscriber {
        webview: webview.to_owned(),
        sink,
        in_flight: 0,
        skipped: 0,
    });
    while subscribers.len() > MAX_FRAME_SUBSCRIBERS {
        subscribers.remove(0);
    }
}

fn ack_frame<S>(subscribers: &mut [FrameSubscriber<S>], webview: &str) {
    for subscriber in subscribers.iter_mut().filter(|s| s.webview == webview) {
        subscriber.in_flight = subscriber.in_flight.saturating_sub(1);
    }
}

/// (subscribers, frames in flight, frames skipped); numbers only, for the log.
fn stream_counts<S>(subscribers: &[FrameSubscriber<S>]) -> (usize, u32, u64) {
    (
        subscribers.len(),
        subscribers
            .iter()
            .map(|subscriber| subscriber.in_flight)
            .sum(),
        subscribers
            .iter()
            .map(|subscriber| subscriber.skipped)
            .sum(),
    )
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

fn frame_message(header: &[u8; FRAME_HEADER_LEN], bgra: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(FRAME_HEADER_LEN.saturating_add(bgra.len()));
    message.extend_from_slice(header);
    message.extend_from_slice(bgra);
    message
}

fn broadcast_frame<S: FrameSink>(subscribers: &mut Vec<S>, message: &[u8]) -> bool {
    let mut sent = false;
    subscribers.retain_mut(|subscriber| match subscriber.send_raw(message) {
        Ok(handed_over) => {
            sent |= handed_over;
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

    fn run(&mut self) {
        let mut deadline = Instant::now();
        let mut waiter = DeadlineWaiter::new();
        while !HOST_STOP.load(Ordering::Acquire) {
            let now = Instant::now();
            let now_ms = self.elapsed_ms(now);
            let grabbed_before = self.grab_total;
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
            if self.grab_total > grabbed_before {
                let cycle = cycle_finished.saturating_duration_since(now);
                crate::measure::perf::frame(cycle.as_secs_f64() * 1000.0);
            }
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

// Synchronous on purpose: these run in the order the renderer sent them. On the async
// pool two quick subscribes can finish in reverse order, and the disposed channel would
// then replace the live one.
#[tauri::command]
pub(crate) fn minimap_subscribe(
    webview: tauri::Webview,
    on_frame: Channel<InvokeResponseBody>,
) -> CommandResult<()> {
    FRAME_ACK_LISTENER.call_once(|| {
        webview.app_handle().listen_any(FRAME_ACK_EVENT, |event| {
            if let Ok(label) = serde_json::from_str::<String>(event.payload()) {
                ack_frame(&mut lock(frame_subscribers()), &label);
            }
        });
    });
    subscribe_frames(&mut lock(frame_subscribers()), webview.label(), on_frame);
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

//! MVP-1 W3 host capture loop, frame transport, and observation/risk event bridge.

use crate::draft_bar::{draft_bar_geometry, DraftBarMatcher, DraftBarMemory, SLOT_COUNT};
use kohbor_capture::{
    AdmittedFrame, CalibrationMethod, CalibrationPhase, CaptureController, CapturePhase,
    CaptureSource, Coverage, CycleOutcome, Environment, FrameHeader, InvalidationReason, Rect,
    Reject, STRUCTURAL_PASS_FRAMES,
};
use kohbor_capture_native::{Grab, MinimapGrabber, OpenError, OutputInfo};
use kohbor_minimap_cv::{FrameProposal, PixelReport, StructuralMode, Team};
use kohbor_risk::{Meter, OwnGsi, RiskEngine, RiskEvent, RiskOutput, TickInput};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::Emitter;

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
const CAPTURE_CONFIG_WRITE_FAILED: &str = "CAPTURE_CONFIG_WRITE_FAILED";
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

/// Held level of scoreboard row `slot` (Radiant 0-4, Dire 5-9) and how old that observation is,
/// or `None` while unknown. A held level is never current by itself: callers must check the age.
pub(crate) fn scoreboard_level(slot: usize) -> Option<(u8, Duration)> {
    let now = Instant::now();
    let snapshot = lock(&SCOREBOARD_SNAPSHOT);
    let level = snapshot.as_ref()?.slots.get(slot)?.level.as_ref()?;
    Some((level.value, level.age(now)))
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

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CropOffsets {
    pub dx: i32,
    pub dy: i32,
    pub dw: i32,
    pub dh: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    None,
    Searching,
    Found,
    NotFound,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<Rect> for ScreenRect {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<ScreenRect> for Rect {
    fn from(rect: ScreenRect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CaptureConfig {
    pub schema_version: u32,
    pub crop: CropOffsets,
    pub display_fps: u8,
    pub paused: bool,
    pub profile_rect: Option<ScreenRect>,
    pub effective_rect: Option<ScreenRect>,
    pub proposal: Option<ScreenRect>,
    pub proposal_status: ProposalStatus,
    pub crop_confirmed: bool,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            crop: CropOffsets::default(),
            display_fps: DEFAULT_DISPLAY_FPS,
            paused: false,
            profile_rect: None,
            effective_rect: None,
            proposal: None,
            proposal_status: ProposalStatus::None,
            crop_confirmed: false,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CaptureConfigPatch {
    pub crop: Option<CropOffsets>,
    pub display_fps: Option<u8>,
    pub paused: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedCaptureConfig {
    schema_version: u32,
    #[serde(default)]
    profile: Option<String>,
    crop: CropOffsets,
    display_fps: u8,
    crop_confirmed: bool,
}

#[derive(Debug)]
struct CaptureConfigState {
    config: CaptureConfig,
    output: Option<OutputInfo>,
    proposal_search_pending: bool,
    revision: u64,
    retry_generation: u64,
    invalidation: InvalidationState,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct InvalidationState {
    invalidated: bool,
    generation: u64,
}

struct CaptureConfigStore {
    data_dir: PathBuf,
    state: Mutex<CaptureConfigState>,
    command_generation: AtomicU64,
    crop_confirmed: AtomicBool,
}

impl CaptureConfigStore {
    fn open(data_dir: PathBuf) -> Self {
        let persisted = fs::read(data_dir.join(CAPTURE_CONFIG_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<PersistedCaptureConfig>(&bytes).ok())
            .filter(|config| {
                config.schema_version == 1 && display_interval(config.display_fps).is_some()
            });
        let config = persisted.map_or_else(CaptureConfig::default, |persisted| {
            let matching_crop = persisted.profile.as_deref() == Some(DEFAULT_PROFILE_NAME)
                && validate_crop_offsets(persisted.crop)
                && persisted.crop.dw.abs_diff(persisted.crop.dh) <= 1
                && [persisted.crop.dw, persisted.crop.dh]
                    .into_iter()
                    .all(|delta| {
                        (64..=400).contains(&(i64::from(DEFAULT_PROFILE_SIDE) + i64::from(delta)))
                    });
            CaptureConfig {
                crop: if matching_crop {
                    persisted.crop
                } else {
                    CropOffsets::default()
                },
                display_fps: persisted.display_fps,
                crop_confirmed: matching_crop && persisted.crop_confirmed,
                ..CaptureConfig::default()
            }
        });
        let crop_confirmed = config.crop_confirmed;
        Self {
            data_dir,
            state: Mutex::new(CaptureConfigState {
                config,
                output: None,
                proposal_search_pending: false,
                revision: 0,
                retry_generation: 0,
                invalidation: InvalidationState::default(),
            }),
            command_generation: AtomicU64::new(0),
            crop_confirmed: AtomicBool::new(crop_confirmed),
        }
    }

    /// Read only by the Lab minimap recorder hook; the live crop state is the atomic copy.
    #[cfg(feature = "lab")]
    fn crop_confirmed(&self) -> bool {
        self.crop_confirmed.load(Ordering::Acquire)
    }

    fn get(&self) -> CaptureConfig {
        lock(&self.state).config.clone()
    }

    fn snapshot(&self) -> (CaptureConfig, u64, u64, InvalidationState) {
        let state = lock(&self.state);
        (
            state.config.clone(),
            state.revision,
            state.retry_generation,
            state.invalidation,
        )
    }

    fn invalidation_state(&self) -> InvalidationState {
        lock(&self.state).invalidation
    }

    fn invalidate_user(&self) {
        let mut state = lock(&self.state);
        let _gate = lock(&FRAME_INVALIDATE_GATE);
        state.invalidation.invalidated = true;
        self.advance_command_generation(&mut state);
    }

    // Called while both state and the frame gate are held. The release store is the
    // command's frame-fencing point; readers can compare it without taking state.
    fn advance_command_generation(&self, state: &mut CaptureConfigState) {
        state.invalidation.generation = state.invalidation.generation.saturating_add(1);
        self.command_generation
            .store(state.invalidation.generation, Ordering::Release);
    }

    fn begin_retry(&self, state: &mut CaptureConfigState) {
        let _gate = lock(&FRAME_INVALIDATE_GATE);
        state.retry_generation = state.retry_generation.saturating_add(1);
        state.invalidation.invalidated = false;
        self.advance_command_generation(state);
    }

    fn retry(&self) -> CaptureConfig {
        let mut state = lock(&self.state);
        self.begin_retry(&mut state);
        state.config.clone()
    }

    fn set(&self, patch: CaptureConfigPatch) -> Result<CaptureConfig, String> {
        let layout_action = patch.crop.is_some();
        let mut state = lock(&self.state);
        let mut next = state.config.clone();
        if let Some(crop) = patch.crop {
            next.crop = crop;
            if crop != state.config.crop {
                next.crop_confirmed = false;
                next.proposal = None;
                next.proposal_status = ProposalStatus::None;
            }
        }
        if let Some(display_fps) = patch.display_fps {
            next.display_fps = display_fps;
        }
        if let Some(paused) = patch.paused {
            next.paused = paused;
        }
        if !validate_crop_offsets(next.crop) || display_interval(next.display_fps).is_none() {
            return Err(CAPTURE_CONFIG_INVALID.to_owned());
        }
        if let (Some(profile), Some(output)) = (next.profile_rect, state.output) {
            next.effective_rect = Some(
                effective_rect(profile.into(), next.crop, output)
                    .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?
                    .into(),
            );
        } else {
            // The only supported profile is square (280 px, p1080-default-v3), even before its
            // output is observed; keep the resulting side inside the contract bounds.
            let side = |delta: i32| i64::from(DEFAULT_PROFILE_SIDE) + i64::from(delta);
            if next.crop.dw.abs_diff(next.crop.dh) > 1
                || !(64..=400).contains(&side(next.crop.dw))
                || !(64..=400).contains(&side(next.crop.dh))
            {
                return Err(CAPTURE_CONFIG_INVALID.to_owned());
            }
        }
        if next == state.config {
            // Nothing changed: do not write (an ignored corrupt file stays untouched).
            if layout_action {
                self.begin_retry(&mut state);
            }
            return Ok(next);
        }
        self.persist(&next)?;
        if next.crop != state.config.crop {
            state.proposal_search_pending = false;
        }
        state.config = next;
        self.crop_confirmed
            .store(state.config.crop_confirmed, Ordering::Release);
        state.revision = state.revision.saturating_add(1);
        if layout_action {
            self.begin_retry(&mut state);
        }
        Ok(state.config.clone())
    }

    fn reset_crop(&self) -> Result<CaptureConfig, String> {
        let mut state = lock(&self.state);
        let mut next = state.config.clone();
        next.crop = CropOffsets::default();
        next.crop_confirmed = false;
        next.proposal = None;
        next.proposal_status = ProposalStatus::None;
        if let (Some(profile), Some(output)) = (next.profile_rect, state.output) {
            next.effective_rect = Some(
                effective_rect(profile.into(), next.crop, output)
                    .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?
                    .into(),
            );
        }
        self.persist(&next)?;
        state.config = next;
        self.crop_confirmed.store(false, Ordering::Release);
        state.proposal_search_pending = false;
        state.revision = state.revision.saturating_add(1);
        self.begin_retry(&mut state);
        Ok(state.config.clone())
    }

    fn confirm_crop(&self) -> Result<CaptureConfig, String> {
        let mut state = lock(&self.state);
        let mut next = state.config.clone();
        next.crop_confirmed = true;
        self.persist(&next)?;
        state.config = next;
        self.crop_confirmed.store(true, Ordering::Release);
        state.revision = state.revision.saturating_add(1);
        self.begin_retry(&mut state);
        Ok(state.config.clone())
    }

    fn set_profile(&self, profile: Rect, output: OutputInfo) -> (CaptureConfig, bool) {
        let mut state = lock(&self.state);
        let effective = effective_rect(profile, state.config.crop, output);
        let changed = state.config.profile_rect != Some(profile.into())
            || state.config.effective_rect != effective.map(Into::into);
        state.config.profile_rect = Some(profile.into());
        state.config.effective_rect = effective.map(Into::into);
        state.output = Some(output);
        (state.config.clone(), changed)
    }

    fn clear_profile(&self) {
        let mut state = lock(&self.state);
        state.config.profile_rect = None;
        state.config.effective_rect = None;
        state.output = None;
    }

    fn request_proposal(&self) -> CaptureConfig {
        let mut state = lock(&self.state);
        state.config.proposal = None;
        state.config.proposal_status = ProposalStatus::Searching;
        state.proposal_search_pending = true;
        state.revision = state.revision.saturating_add(1);
        state.config.clone()
    }

    fn take_proposal_request(&self) -> bool {
        let mut state = lock(&self.state);
        std::mem::take(&mut state.proposal_search_pending)
    }

    fn set_proposal(&self, proposal: Option<Rect>, status: ProposalStatus) {
        let mut state = lock(&self.state);
        state.config.proposal = proposal.map(Into::into);
        state.config.proposal_status = status;
        state.proposal_search_pending = false;
        state.revision = state.revision.saturating_add(1);
    }

    fn accept_proposal(&self) -> Result<CaptureConfig, String> {
        let mut state = lock(&self.state);
        let proposal = state
            .config
            .proposal
            .filter(|_| state.config.proposal_status == ProposalStatus::Found)
            .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?;
        let profile = state
            .config
            .profile_rect
            .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?;
        let output = state
            .output
            .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?;
        let crop = CropOffsets {
            dx: proposal
                .x
                .checked_sub(profile.x)
                .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
            dy: proposal
                .y
                .checked_sub(profile.y)
                .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
            dw: i32::try_from(proposal.width)
                .ok()
                .and_then(|width| width.checked_sub(i32::try_from(profile.width).ok()?))
                .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
            dh: i32::try_from(proposal.height)
                .ok()
                .and_then(|height| height.checked_sub(i32::try_from(profile.height).ok()?))
                .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
        };
        if !validate_crop_offsets(crop) || effective_rect(profile.into(), crop, output).is_none() {
            return Err(CAPTURE_CONFIG_INVALID.to_owned());
        }
        let mut next = state.config.clone();
        next.crop = crop;
        next.crop_confirmed = true;
        next.effective_rect = effective_rect(profile.into(), crop, output).map(Into::into);
        next.proposal = None;
        next.proposal_status = ProposalStatus::None;
        self.persist(&next)?;
        state.config = next;
        self.crop_confirmed.store(true, Ordering::Release);
        state.proposal_search_pending = false;
        state.revision = state.revision.saturating_add(1);
        self.begin_retry(&mut state);
        Ok(state.config.clone())
    }

    fn persist(&self, config: &CaptureConfig) -> Result<(), String> {
        let persisted = PersistedCaptureConfig {
            schema_version: 1,
            profile: Some(DEFAULT_PROFILE_NAME.to_owned()),
            crop: config.crop,
            display_fps: config.display_fps,
            crop_confirmed: config.crop_confirmed,
        };
        let bytes = serde_json::to_vec_pretty(&persisted)
            .map_err(|_| CAPTURE_CONFIG_WRITE_FAILED.to_owned())?;
        fs::create_dir_all(&self.data_dir).map_err(|_| CAPTURE_CONFIG_WRITE_FAILED.to_owned())?;
        crate::atomic::write(&self.data_dir.join(CAPTURE_CONFIG_FILE), &bytes)
            .map_err(|_| CAPTURE_CONFIG_WRITE_FAILED.to_owned())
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
const DEFAULT_PROFILE_NAME: &str = "p1080-default-v3";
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

/// Pure scoreboard gate: supported output, active capture, Live or Pregame with `in_match`, fresh
/// GSI of `session_epoch` and draft memory bound to the same epoch. It does not stop once the
/// roster is complete (owner clarification 2026-12-09: every opening is read).
fn scoreboard_gate(
    output: Option<OutputInfo>,
    snapshot: Option<&GsiSnapshot>,
    session_epoch: u64,
    capture_active: bool,
    memory_epoch: Option<u64>,
) -> bool {
    scoreboard_gate_failure(
        output,
        snapshot,
        session_epoch,
        capture_active,
        memory_epoch,
    )
    .is_none()
}

/// The first failed condition of [`scoreboard_gate`] as a fixed, log-safe name.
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
    } else if !snapshot
        .age_ms
        .is_some_and(|age| age <= kohbor_gsi::FRESH_MAX_AGE_MS)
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
) -> Result<tauri::ipc::Response, String> {
    if !draft_bar_window_allowed(webview.label()) {
        return Err("draft bar is available only in the control window".to_owned());
    }
    let Some(draft) = DRAFT_BAR.get() else {
        return DraftBarMemory::default()
            .packet(None, Instant::now(), false)
            .map(tauri::ipc::Response::new);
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
pub(crate) async fn capture_set_config(patch: Value) -> Result<CaptureConfig, String> {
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
pub(crate) async fn capture_reset_crop() -> Result<CaptureConfig, String> {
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
pub(crate) async fn capture_propose_crop() -> Result<CaptureConfig, String> {
    let config = test_config_store()?.request_proposal();
    crate::log_info!(
        "capture_host",
        "crop_proposal_requested",
        "crop proposal requested"
    );
    Ok(config)
}

#[tauri::command(async)]
pub(crate) async fn capture_accept_proposal() -> Result<CaptureConfig, String> {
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
pub(crate) async fn capture_confirm_crop() -> Result<CaptureConfig, String> {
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
pub(crate) async fn capture_retry() -> Result<CaptureConfig, String> {
    let config = test_config_store()?.retry();
    crate::log_info!("capture_host", "retry_requested", "capture retry requested");
    Ok(config)
}

#[tauri::command(async)]
pub(crate) fn minimap_subscribe(on_frame: Channel<InvokeResponseBody>) -> Result<(), String> {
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
pub(crate) fn capture_invalidate() -> Result<(), String> {
    test_config_store()?.invalidate_user();
    crate::log_info!("capture_host", "invalidated", "capture invalidated by user");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_capture::STRUCTURAL_FAIL_FRAMES;
    use kohbor_minimap_cv::Blob;
    use serde_json::json;

    static STATUS_TEST_GATE: Mutex<()> = Mutex::new(());

    #[test]
    fn topbar_read_context_requires_fresh_live_supported_enabled_capture() {
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let live = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(kohbor_gsi::FRESH_MAX_AGE_MS),
            game_clock_s: Some(321),
            ..GsiSnapshot::default()
        };

        assert!(topbar_read_context(Some(output), Some(&live), 7, true, true).is_some());
        assert!(topbar_read_context(Some(output), Some(&live), 7, false, true).is_none());
        assert!(topbar_read_context(Some(output), Some(&live), 7, true, false).is_none());
        assert!(topbar_read_context(None, Some(&live), 7, true, true).is_none());

        for phase in [GamePhase::Draft, GamePhase::Pregame, GamePhase::PostGame] {
            let mut outside_live = live.clone();
            outside_live.game_phase = Some(phase);
            assert!(
                topbar_read_context(Some(output), Some(&outside_live), 7, true, true).is_none()
            );
        }
        let mut stale = live.clone();
        stale.age_ms = Some(kohbor_gsi::FRESH_MAX_AGE_MS + 1);
        assert!(topbar_read_context(Some(output), Some(&stale), 7, true, true).is_none());
        let mut wrong_epoch = live.clone();
        wrong_epoch.session_epoch = Some(8);
        assert!(topbar_read_context(Some(output), Some(&wrong_epoch), 7, true, true).is_none());
        let mut no_live_match = live.clone();
        no_live_match.in_match = false;
        assert!(topbar_read_context(Some(output), Some(&no_live_match), 7, true, true).is_none());
        let mut unknown_team = live.clone();
        unknown_team.team = Some("unknown".to_owned());
        assert!(topbar_read_context(Some(output), Some(&unknown_team), 7, true, true).is_none());
        assert!(topbar_read_context(Some(output), None, 7, true, true).is_none());

        for unsupported in [
            OutputInfo {
                width: 2560,
                height: 1440,
                ..output
            },
            OutputInfo { dpi: 120, ..output },
        ] {
            assert!(topbar_read_context(Some(unsupported), Some(&live), 7, true, true).is_none());
        }
    }

    #[test]
    fn capture_pairs_the_band_only_with_a_fresh_live_minimap_frame() {
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
        let band = crate::topbar_cv::topbar_geometry(1920, 1080, 100)
            .unwrap()
            .band;
        let mut worker = worker_with_profile(Instant::now(), profile);
        worker.game_phase = Some(GamePhase::Live);
        worker.session_epoch = Some(7);
        worker.controller.as_mut().unwrap().validated = true;
        worker.source.topbar_occlusion_result = Some(false);
        worker
            .source
            .queue_sized_frame(profile.width, profile.height, 1);
        worker.source.queue_topbar_frame();
        let live = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(0),
            game_clock_s: Some(321),
            ..GsiSnapshot::default()
        };

        worker.capture_one(Instant::now(), 100, Some(&live));

        assert_eq!(worker.source.topbar_requests, [Some(band)]);
        assert_eq!(worker.source.pair_calls, 1);
        assert_eq!(
            worker.source.grab_calls, 1,
            "one frame acquisition serves both crops"
        );
        assert_eq!(worker.source.topbar_occlusion_checks.get(), 10);
        let draft = lock(&worker.draft);
        assert_eq!(draft.roster().slots[0].life_state.frame_generation, Some(1));
        assert_eq!(draft.roster().slots[0].life_state.session_epoch, Some(7));
        assert_eq!(draft.roster().slots[0].life_state.observed_at_ms, Some(100));
        drop(draft);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);

        for (phase, age, unsupported) in [
            (GamePhase::Pregame, Some(0), false),
            (GamePhase::Live, Some(2_001), false),
            (GamePhase::Live, Some(0), true),
            (GamePhase::Draft, Some(0), false),
            (GamePhase::PostGame, Some(0), false),
        ] {
            let start = Instant::now();
            let mut worker = worker_with_profile(start, profile);
            worker.game_phase = Some(phase);
            worker.session_epoch = Some(7);
            worker.controller.as_mut().unwrap().validated = true;
            if unsupported {
                worker.output = Some(OutputInfo {
                    width: 2560,
                    height: 1440,
                    ..output
                });
            }
            worker
                .source
                .queue_sized_frame(profile.width, profile.height, 2);
            let gsi = GsiSnapshot {
                team: Some("radiant".to_owned()),
                session_epoch: Some(7),
                in_match: phase == GamePhase::Live,
                game_phase: Some(phase),
                age_ms: age,
                ..GsiSnapshot::default()
            };
            worker.capture_one(start, 200, Some(&gsi));
            let expected = if game_phase_allows_capture(Some(phase)) {
                vec![None]
            } else {
                Vec::new()
            };
            assert_eq!(worker.source.topbar_requests, expected, "{phase:?}");
            assert_eq!(worker.source.topbar_occlusion_checks.get(), 0, "{phase:?}");
            let _ = std::fs::remove_dir_all(&worker.config.data_dir);
        }
    }

    #[test]
    fn scoreboard_false_open_suspects_are_once_per_opening_spaced_capped_and_numbers_only() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut log = FalseOpenSuspectLog::default();
        log.bind(1);
        log.opened(at(0));
        assert!(log.admit(1, at(0)));
        assert!(!log.admit(1, at(5_000)), "one per opening");
        log.opened(at(1_000));
        assert!(!log.admit(2, at(1_000)), "within 2 s of the last one");
        assert_eq!(log.suppressed, 1);
        assert!(log.admit(3, at(2_000)));
        assert_eq!(
            log.previous_opening_at
                .map(|p| log.current_opening_at.unwrap() - p),
            Some(Duration::from_secs(1))
        );
        // Session cap.
        for opening in 4..400_u64 {
            log.admit(opening, at(opening * 2_000));
        }
        assert_eq!(log.emitted, FALSE_OPEN_SUSPECT_MAX);
        // A new session starts again.
        log.bind(2);
        assert_eq!((log.emitted, log.suppressed), (0, 0));
        assert!(log.admit(1, at(900_000)));

        let mut stats = [crate::scoreboard_reader::PanelRowStat::default(); SLOT_COUNT];
        stats[1].mean_sd = Some((35.4, 0.84));
        stats[2].mean_sd = Some((140.0, 30.0));
        let suspect = FalseOpenSuspect::new(
            &stats,
            7,
            0,
            1,
            Duration::from_millis(300),
            Some(Duration::from_millis(4_250)),
        );
        assert_eq!(suspect.row_mean[..3], [-1, 35, 140]);
        assert_eq!(suspect.row_sd_x10[..3], [-1, 8, 300]);
        assert_eq!(suspect.row_rule[..3], ["masked", "pass", "fail_mean_sd"]);
        assert_eq!((suspect.rows_pass, suspect.rows_clear), (1, 2));
        assert_eq!(
            (suspect.opening_age_ms, suspect.since_previous_opening_ms),
            (300, 4_250)
        );
    }

    #[test]
    fn panel_strip_csv_is_per_row_mean_and_sd_x10_with_masked_rows() {
        let mut stats = [crate::scoreboard_reader::PanelRowStat::default(); SLOT_COUNT];
        stats[1].mean_sd = Some((35.4, 0.84));
        stats[9].mean_sd = Some((22.5, 0.0));
        let csv = PanelStripCsv::new(&stats);
        assert_eq!(csv.mean, "-1,35,-1,-1,-1,-1,-1,-1,-1,23");
        assert_eq!(csv.sd_x10, "-1,8,-1,-1,-1,-1,-1,-1,-1,0");
        assert_eq!(
            PanelStripCsv::default().mean,
            "",
            "malformed grab: empty fields"
        );
    }

    #[test]
    fn scoreboard_gate_requires_live_or_pregame_fresh_and_bound_epoch() {
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let live = GsiSnapshot {
            team: Some("dire".to_owned()),
            session_epoch: Some(7),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(kohbor_gsi::FRESH_MAX_AGE_MS),
            ..GsiSnapshot::default()
        };
        let gate =
            |output: Option<OutputInfo>,
             gsi: Option<&GsiSnapshot>,
             active: bool,
             memory: Option<u64>,
             _complete: bool| { scoreboard_gate(output, gsi, 7, active, memory) };
        assert!(gate(Some(output), Some(&live), true, Some(7), false));
        let pregame = GsiSnapshot {
            game_phase: Some(GamePhase::Pregame),
            ..live.clone()
        };
        assert!(gate(Some(output), Some(&pregame), true, Some(7), false));
        // Every opening is read: a complete roster does not stop the reader.
        assert!(gate(Some(output), Some(&live), true, Some(7), true));
        assert!(
            !gate(Some(output), Some(&live), false, Some(7), false),
            "inactive"
        );
        assert!(
            !gate(Some(output), Some(&live), true, None, false),
            "unbound memory"
        );
        assert!(
            !gate(Some(output), Some(&live), true, Some(6), false),
            "other epoch"
        );
        assert!(!gate(None, Some(&live), true, Some(7), false));
        assert!(!gate(Some(output), None, true, Some(7), false));
        for phase in [GamePhase::Draft, GamePhase::PostGame] {
            let outside = GsiSnapshot {
                game_phase: Some(phase),
                ..live.clone()
            };
            assert!(!gate(Some(output), Some(&outside), true, Some(7), false));
        }
        let not_in_match = GsiSnapshot {
            in_match: false,
            ..live.clone()
        };
        assert!(!gate(
            Some(output),
            Some(&not_in_match),
            true,
            Some(7),
            false
        ));
        let stale = GsiSnapshot {
            age_ms: Some(kohbor_gsi::FRESH_MAX_AGE_MS + 1),
            ..live.clone()
        };
        assert!(!gate(Some(output), Some(&stale), true, Some(7), false));
        let no_age = GsiSnapshot {
            age_ms: None,
            ..live.clone()
        };
        assert!(!gate(Some(output), Some(&no_age), true, Some(7), false));
        let other_epoch = GsiSnapshot {
            session_epoch: Some(8),
            ..live.clone()
        };
        assert!(!gate(
            Some(output),
            Some(&other_epoch),
            true,
            Some(7),
            false
        ));
        for unsupported in [
            OutputInfo {
                width: 2560,
                height: 1440,
                ..output
            },
            OutputInfo { dpi: 120, ..output },
        ] {
            assert!(!gate(Some(unsupported), Some(&live), true, Some(7), false));
        }
        // The diagnostic names the first failed condition.
        let reason = |gsi: &GsiSnapshot, active: bool, memory: Option<u64>| {
            scoreboard_gate_failure(Some(output), Some(gsi), 7, active, memory)
        };
        assert_eq!(reason(&live, true, Some(7)), None);
        assert_eq!(reason(&live, false, Some(7)), Some("capture_inactive"));
        assert_eq!(reason(&not_in_match, true, Some(7)), Some("in_match"));
        assert_eq!(reason(&stale, true, Some(7)), Some("gsi_stale"));
        assert_eq!(reason(&other_epoch, true, Some(7)), Some("epoch"));
        assert_eq!(reason(&live, true, Some(6)), Some("memory_epoch"));
        assert_eq!(
            scoreboard_gate_failure(Some(output), None, 7, true, Some(7)),
            Some("no_gsi")
        );
        assert_eq!(
            scoreboard_gate_failure(None, Some(&live), 7, true, Some(7)),
            Some("output")
        );
    }

    #[test]
    fn scoreboard_read_shares_the_frame_fills_unknown_slots_and_holds_them() {
        use crate::scoreboard_reader::{portrait_rect, GRAB_RECT};
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
        let band = crate::topbar_cv::topbar_geometry(1920, 1080, 100)
            .unwrap()
            .band;
        let start = Instant::now();
        let mut worker = worker_with_profile(start, profile);
        worker.game_phase = Some(GamePhase::Live);
        worker.session_epoch = Some(7);
        worker.controller.as_mut().unwrap().validated = true;
        worker.source.topbar_occlusion_result = Some(false);
        worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
        let live = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        let read = live.clone();
        worker.gsi = GsiView::new(move || read.clone());
        lock(&worker.draft).observe(Some(7), false, false);
        let stride = GRAB_RECT.width as usize * 4;
        let board = |paint: &[(usize, u32)]| {
            let mut pixels = vec![24_u8; stride * GRAB_RECT.height as usize];
            for (slot, seed) in paint {
                let rect = portrait_rect(*slot);
                let local = Rect {
                    x: rect.x - GRAB_RECT.x,
                    y: rect.y - GRAB_RECT.y,
                    ..rect
                };
                crate::draft_bar::tests::paint_reference_art(&mut pixels, stride, local, *seed);
            }
            pixels
        };

        let closed = || {
            // Textured terrain: no flat dark panel strip.
            let mut state = 0x1234_5678_u32;
            (0..stride * GRAB_RECT.height as usize / 4)
                .flat_map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let value = 40 + (state >> 25) as u8;
                    [value, value, value, 255]
                })
                .collect::<Vec<u8>>()
        };
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut cycle = 0_u64;
        let mut sample = |worker: &mut CaptureHostWorker<
            FakeFrameSource,
            FakeCaptureAccess,
            FakeAnalyzer,
            FakeRisk,
            FakeEvents,
            MvpFrameHeaderCodec,
        >,
                          ms: u64,
                          pixels: Option<Vec<u8>>| {
            cycle += 1;
            worker
                .source
                .queue_sized_frame(profile.width, profile.height, cycle);
            match pixels {
                Some(pixels) => worker.source.paired_frames.push_back(pixels),
                None => worker.source.queue_topbar_frame(),
            }
            worker.capture_one(at(ms), ms, Some(&live));
            *worker.source.topbar_requests.last().unwrap()
        };

        // First sample: the panel is open but one sample is not an opening. References for hero
        // identity are requested in the background; sampling does not wait for them.
        assert_eq!(
            sample(&mut worker, 0, Some(board(&[(5, 1), (7, 2)]))),
            Some(GRAB_RECT)
        );
        assert_eq!(worker.source.grab_calls, 1, "one acquisition per cycle");
        assert_eq!(worker.scoreboard.snapshot().unwrap().reads_total, 0);
        for _ in 0..400 {
            worker.poll_scoreboard_references();
            if lock(&worker.draft).scoreboard_matcher().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(lock(&worker.draft).scoreboard_matcher().is_some());
        assert!(worker.scoreboard_buffer.is_empty(), "pixels are not kept");

        // Within the sample interval the frame serves the top bar.
        assert_eq!(sample(&mut worker, 100, None), Some(band));

        // Second consecutive open sample: the opening edge, read at once.
        assert_eq!(
            sample(&mut worker, 300, Some(board(&[(5, 1), (7, 2)]))),
            Some(GRAB_RECT)
        );
        {
            let draft = lock(&worker.draft);
            let slots = &draft.roster().slots;
            assert_eq!(
                slots[5].hero.value.as_deref(),
                Some("npc_dota_hero_synthetic_one")
            );
            assert_eq!(slots[5].hero.source, "scoreboard");
            assert_eq!(
                slots[7].hero.value.as_deref(),
                Some("npc_dota_hero_synthetic_two")
            );
            assert!(slots
                .iter()
                .enumerate()
                .all(|(slot, p)| [5, 7].contains(&slot) || p.hero.value.is_none()));
        }
        assert!(worker.scoreboard_buffer.is_empty(), "pixels are not kept");
        let snapshot = worker.scoreboard.snapshot().unwrap().clone();
        assert_eq!(
            (
                snapshot.epoch,
                snapshot.reads_total,
                snapshot.openings_total
            ),
            (7, 1, 1)
        );
        assert!(snapshot.panel_open);
        let hero5 = snapshot.slots[5].hero.clone().unwrap();
        assert_eq!(hero5.value, "npc_dota_hero_synthetic_one");
        assert_eq!(hero5.observed_at, at(300));
        assert!(snapshot.slots[0].hero.is_none());
        // Only 2 portraits were accepted (fewer than CONFIRM_MIN_HERO_ROWS): an unconfirmed read.
        // Its indicator fields (dark Aghanim on the flat rows) are read and counted but not
        // stored (owner 2026-12-11); the confirmed path is covered in `scoreboard_reader`.
        assert!(snapshot.slots[0].aghs_scepter.is_none());
        assert!(snapshot.slots[0].talents_learned.is_none());
        assert!(snapshot.slots[0].ult_ready.is_none() && snapshot.slots[0].level.is_none());

        // Still open: sampled, but not read again before the refresh about 1 s after the edge.
        assert_eq!(
            sample(&mut worker, 600, Some(board(&[(5, 2)]))),
            Some(GRAB_RECT)
        );
        assert_eq!(worker.scoreboard.snapshot().unwrap().reads_total, 1);
        // The refresh: a different reading for held slot 5 is a conflict, the hold stays and
        // the snapshot hero keeps its older observation (age grows).
        assert_eq!(
            sample(&mut worker, 1300, Some(board(&[(5, 2)]))),
            Some(GRAB_RECT)
        );
        let snapshot = worker.scoreboard.snapshot().unwrap().clone();
        assert_eq!(snapshot.reads_total, 2);
        assert_eq!(
            lock(&worker.draft).roster().slots[5].hero.value.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        assert_eq!(
            snapshot.slots[5].hero.as_ref().unwrap().observed_at,
            at(300)
        );
        assert_eq!(
            snapshot.last_read_age(at(1500)),
            Some(Duration::from_millis(200))
        );

        // Two closed samples close it; the next opening is read again (roster state does not
        // matter).
        sample(&mut worker, 1600, Some(closed()));
        sample(&mut worker, 1900, Some(closed()));
        assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
        sample(&mut worker, 2200, Some(board(&[(5, 1), (7, 2)])));
        sample(&mut worker, 2500, Some(board(&[(5, 1), (7, 2)])));
        let snapshot = worker.scoreboard.snapshot().unwrap().clone();
        assert_eq!((snapshot.reads_total, snapshot.openings_total), (3, 2));
        assert_eq!(
            snapshot.slots[5].hero.as_ref().unwrap().observed_at,
            at(2500)
        );

        // A window over Radiant row 0 only (the Dire player's enemy timers strip): the region is
        // still grabbed, the panel is still detected (9 rows) and row 0 abstains.
        sample(&mut worker, 2800, Some(closed()));
        sample(&mut worker, 3100, Some(closed()));
        assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
        for ms in [3400, 3700] {
            worker
                .source
                .topbar_occlusion_results
                .borrow_mut()
                .extend([Some(true), Some(true)].into_iter().chain([Some(false); 9]));
            assert_eq!(
                sample(&mut worker, ms, Some(board(&[(5, 1), (7, 2)]))),
                Some(GRAB_RECT)
            );
        }
        let snapshot = worker.scoreboard.snapshot().unwrap().clone();
        assert!(
            snapshot.panel_open,
            "opened within two samples despite the strip"
        );
        assert_eq!((snapshot.reads_total, snapshot.openings_total), (4, 3));
        let observed = |slot: usize| {
            snapshot.slots[slot]
                .aghs_scepter
                .as_ref()
                .map(|o| o.observed_at)
        };
        // Every read here is unconfirmed (2 portraits), so no indicator was ever stored.
        assert_eq!(observed(0), None, "the occluded row stays unknown");
        assert_eq!(observed(1), None, "unconfirmed reads store no indicator");

        // The panel flag clears at once when the GSI context ends, and when samples stop.
        let mut ended = live.clone();
        ended.game_phase = Some(GamePhase::PostGame);
        worker.scoreboard_watchdog(at(3750), Some(&ended));
        assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
        for ms in [4000, 4300] {
            sample(&mut worker, ms, Some(board(&[(5, 1)])));
        }
        assert!(worker.scoreboard.snapshot().unwrap().panel_open);
        worker.scoreboard_watchdog(at(5000), Some(&live));
        assert!(
            worker.scoreboard.snapshot().unwrap().panel_open,
            "a sample 700 ms ago is not stale"
        );
        worker.scoreboard_watchdog(at(5400), Some(&live));
        assert!(
            !worker.scoreboard.snapshot().unwrap().panel_open,
            "no sample for over 1 s"
        );
        let mut next_epoch = live.clone();
        next_epoch.session_epoch = Some(8);
        for ms in [5700, 6000] {
            sample(&mut worker, ms, Some(board(&[(5, 1)])));
        }
        assert!(worker.scoreboard.snapshot().unwrap().panel_open);
        worker.scoreboard_watchdog(at(6010), Some(&next_epoch));
        assert!(
            !worker.scoreboard.snapshot().unwrap().panel_open,
            "another epoch clears the flag"
        );

        // Unknown occlusion, or too few unoccluded rows for the panel check: no grab, and a
        // closed sample is fed instead.
        for ms in [6300, 6600] {
            sample(&mut worker, ms, Some(board(&[(5, 1)])));
        }
        assert!(worker.scoreboard.snapshot().unwrap().panel_open);
        worker.source.topbar_occlusion_result = Some(true);
        assert_ne!(sample(&mut worker, 6900, None), Some(GRAB_RECT));
        assert_ne!(sample(&mut worker, 7200, None), Some(GRAB_RECT));
        assert!(
            !worker.scoreboard.snapshot().unwrap().panel_open,
            "two unreadable samples close it"
        );
        worker.source.topbar_occlusion_result = None;
        assert_ne!(sample(&mut worker, 7500, None), Some(GRAB_RECT));

        // Diagnostics count every skip, also when the sampler is never reached, and reset
        // after each 5 s line (and outside Live).
        let diag = &worker.scoreboard_diag;
        assert!(diag.samples_attempted >= 1 && diag.samples_taken >= 1);
        let count = |worker: &CaptureHostWorker<_, _, _, _, _, _>, name: &str| {
            worker
                .scoreboard_diag
                .skipped
                .iter()
                .find(|(reason, _)| *reason == name)
                .map_or(0, |(_, n)| *n)
        };
        assert!(count(&worker, "occlusion_unknown") >= 1);
        assert!(count(&worker, "rows_occluded") >= 2);
        worker.scoreboard_diag = ScoreboardDiag::default();
        worker.scoreboard_watchdog(at(8000), Some(&live));
        worker.scoreboard_watchdog(at(8100), Some(&live));
        assert_eq!(count(&worker, "not_reached"), 2);
        worker.scoreboard_watchdog(at(13_100), Some(&live));
        assert_eq!(count(&worker, "not_reached"), 0, "emitted and reset");
        assert_eq!(worker.scoreboard_diag.window_started, Some(at(13_100)));
        worker.scoreboard_watchdog(at(13_200), Some(&ended));
        assert!(worker.scoreboard_diag.window_started.is_none());

        // A new session epoch clears the snapshot.
        assert!(worker.scoreboard.bind(8));
        assert_eq!(worker.scoreboard.snapshot().unwrap().reads_total, 0);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    /// Owner 2026-12-11 (clip_0006 / log 06:14:29.447Z): a read that falls due on a frame whose
    /// own panel check fails (the panel already closed, debounce not yet ended) is skipped and
    /// counted, and taken on the next passing frame.
    #[test]
    fn scoreboard_read_due_on_a_closed_frame_is_skipped_and_taken_on_the_next_open_one() {
        use crate::scoreboard_reader::{portrait_rect, GRAB_RECT};
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
        let start = Instant::now();
        let mut worker = worker_with_profile(start, profile);
        worker.game_phase = Some(GamePhase::Live);
        worker.session_epoch = Some(7);
        worker.controller.as_mut().unwrap().validated = true;
        worker.source.topbar_occlusion_result = Some(false);
        worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
        let live = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        let read = live.clone();
        worker.gsi = GsiView::new(move || read.clone());
        lock(&worker.draft).observe(Some(7), false, false);
        let stride = GRAB_RECT.width as usize * 4;
        let board = || {
            let mut pixels = vec![24_u8; stride * GRAB_RECT.height as usize];
            let rect = portrait_rect(5);
            let local = Rect {
                x: rect.x - GRAB_RECT.x,
                y: rect.y - GRAB_RECT.y,
                ..rect
            };
            crate::draft_bar::tests::paint_reference_art(&mut pixels, stride, local, 1);
            pixels
        };
        let closed = || {
            let mut state = 0x1234_5678_u32;
            (0..stride * GRAB_RECT.height as usize / 4)
                .flat_map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let value = 40 + (state >> 25) as u8;
                    [value, value, value, 255]
                })
                .collect::<Vec<u8>>()
        };
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut cycle = 0_u64;
        let mut sample = |worker: &mut CaptureHostWorker<
            FakeFrameSource,
            FakeCaptureAccess,
            FakeAnalyzer,
            FakeRisk,
            FakeEvents,
            MvpFrameHeaderCodec,
        >,
                          ms: u64,
                          pixels: Vec<u8>| {
            cycle += 1;
            worker
                .source
                .queue_sized_frame(profile.width, profile.height, cycle);
            worker.source.paired_frames.push_back(pixels);
            worker.capture_one(at(ms), ms, Some(&live));
        };
        let reads = |worker: &CaptureHostWorker<_, _, _, _, _, _>| {
            worker.scoreboard.snapshot().unwrap().reads_total
        };

        // Opening edge at 300 ms: read on that (passing) frame, exactly as before.
        sample(&mut worker, 0, board());
        sample(&mut worker, 300, board());
        assert_eq!(reads(&worker), 1);
        assert_eq!(worker.scoreboard_diag.reads_skipped_frame_closed, 0);
        // 1300 ms: the refresh is due but the frame fails the panel check. Still open (one
        // failing sample), no read, counted once.
        sample(&mut worker, 1300, closed());
        assert!(worker.scoreboard.snapshot().unwrap().panel_open);
        assert_eq!(reads(&worker), 1, "no read on a closed frame");
        assert_eq!(worker.scoreboard_diag.reads_skipped_frame_closed, 1);
        assert!(worker.scoreboard_buffer.is_empty(), "pixels are not kept");
        // 1600 ms: the next passing frame takes the refresh that stayed due.
        sample(&mut worker, 1600, board());
        assert_eq!(reads(&worker), 2);
        assert_eq!(
            worker.scoreboard.snapshot().unwrap().last_read_at,
            Some(at(1600))
        );
        // Two failing frames: the first is not due (the refresh was taken), the second closes.
        sample(&mut worker, 1900, closed());
        sample(&mut worker, 2200, closed());
        assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
        assert_eq!(reads(&worker), 2);
        assert_eq!(worker.scoreboard_diag.reads_skipped_frame_closed, 1);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn capture_pause_and_invalidation_skip_topbar_pairing() {
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
        for paused in [true, false] {
            let start = Instant::now();
            let mut worker = worker_with_profile(start, profile);
            worker.game_phase = Some(GamePhase::Live);
            worker.session_epoch = Some(7);
            worker.controller.as_mut().unwrap().validated = true;
            worker.paused = paused;
            worker.user_invalidated = !paused;
            worker
                .source
                .queue_sized_frame(profile.width, profile.height, 1);
            let gsi = GsiSnapshot {
                team: Some("radiant".to_owned()),
                session_epoch: Some(7),
                in_match: true,
                game_phase: Some(GamePhase::Live),
                age_ms: Some(0),
                ..GsiSnapshot::default()
            };
            worker.capture_one(start, 0, Some(&gsi));
            assert!(worker.source.topbar_requests.is_empty());
            assert_eq!(worker.source.topbar_occlusion_checks.get(), 0);
            let _ = std::fs::remove_dir_all(&worker.config.data_dir);
        }
    }

    #[test]
    fn topbar_occlusion_is_applied_per_slot_and_remains_unknown() {
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
        let start = Instant::now();
        let mut worker = worker_with_profile(start, profile);
        worker.game_phase = Some(GamePhase::Live);
        worker.session_epoch = Some(7);
        worker.controller.as_mut().unwrap().validated = true;
        *worker.source.topbar_occlusion_results.borrow_mut() =
            (0..10).map(|slot| Some(slot == 4)).collect();
        worker
            .source
            .queue_sized_frame(profile.width, profile.height, 1);
        worker.source.queue_topbar_frame();
        let gsi = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };

        worker.capture_one(start, 100, Some(&gsi));

        let draft = lock(&worker.draft);
        assert_eq!(draft.roster().slots[4].life_state.reason, Some("occluded"));
        assert_ne!(draft.roster().slots[3].life_state.reason, Some("occluded"));
        drop(draft);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    fn test_config_dir(name: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        std::env::temp_dir().join(format!(
            "kohbor-capture-config-{}-{name}-{nonce}",
            std::process::id()
        ))
    }

    #[derive(Clone)]
    struct FakeFrameSource {
        output: Option<OutputInfo>,
        profile: Option<(Rect, String)>,
        window: Option<Rect>,
        gpu_local: Option<u64>,
        open_error: Option<OpenError>,
        opened: bool,
        open_calls: usize,
        grabs: VecDeque<(Grab, Vec<u8>)>,
        paired_frames: VecDeque<Vec<u8>>,
        grabbed_rects: Vec<Rect>,
        topbar_requests: Vec<Option<Rect>>,
        grab_calls: usize,
        pair_calls: usize,
        grab_buffer_addresses: Vec<usize>,
        grab_buffer_capacities_on_entry: Vec<usize>,
        after_grab: Option<Arc<dyn Fn() + Send + Sync>>,
        occlusion_result: Option<bool>,
        occlusion_checks: std::cell::Cell<usize>,
        topbar_occlusion_result: Option<bool>,
        topbar_occlusion_results: std::cell::RefCell<VecDeque<Option<bool>>>,
        topbar_occlusion_checks: std::cell::Cell<usize>,
    }

    impl FakeFrameSource {
        fn supported() -> Self {
            Self {
                output: Some(OutputInfo {
                    output_id: 4,
                    width: 1920,
                    height: 1080,
                    dpi: 96,
                }),
                profile: Some((
                    Rect {
                        x: 0,
                        y: 0,
                        width: 1,
                        height: 1,
                    },
                    "fake-profile".to_owned(),
                )),
                window: Some(Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                }),
                gpu_local: None,
                open_error: None,
                opened: false,
                open_calls: 0,
                grabs: VecDeque::new(),
                paired_frames: VecDeque::new(),
                grabbed_rects: Vec::new(),
                topbar_requests: Vec::new(),
                grab_calls: 0,
                pair_calls: 0,
                grab_buffer_addresses: Vec::new(),
                grab_buffer_capacities_on_entry: Vec::new(),
                after_grab: None,
                occlusion_result: None,
                occlusion_checks: std::cell::Cell::new(0),
                topbar_occlusion_result: None,
                topbar_occlusion_results: std::cell::RefCell::new(VecDeque::new()),
                topbar_occlusion_checks: std::cell::Cell::new(0),
            }
        }

        fn queue_frame(&mut self, sequence: u64) {
            self.grabs.push_back((
                Grab::Frame {
                    width: 1,
                    height: 1,
                    stride: 4,
                    acquired_us: sequence * 1000,
                },
                vec![sequence as u8, 2, 3, 255],
            ));
        }

        fn queue_sized_frame(&mut self, width: u32, height: u32, sequence: u64) {
            let stride = width.saturating_mul(4);
            let len = usize::try_from(height)
                .ok()
                .and_then(|height| height.checked_mul(stride as usize))
                .unwrap_or_default();
            self.grabs.push_back((
                Grab::Frame {
                    width,
                    height,
                    stride,
                    acquired_us: sequence.saturating_mul(1000),
                },
                vec![sequence as u8; len],
            ));
        }

        fn queue_topbar_frame(&mut self) {
            let bytes = (crate::topbar_cv::BAND_WIDTH * crate::topbar_cv::BAND_HEIGHT * 4) as usize;
            self.paired_frames.push_back(vec![0; bytes]);
        }
    }

    impl FrameSource for FakeFrameSource {
        fn open(&mut self) -> Result<(), OpenError> {
            self.open_calls += 1;
            if let Some(error) = self.open_error.clone() {
                return Err(error);
            }
            self.opened = true;
            Ok(())
        }

        fn output(&self) -> Option<OutputInfo> {
            self.opened.then_some(self.output).flatten()
        }

        fn profile_rect(&self, _output: &OutputInfo) -> Option<(Rect, String)> {
            self.profile.clone()
        }

        fn game_window(&self) -> Option<Rect> {
            self.window
        }

        fn output_screen_rect(&self) -> Option<Rect> {
            self.output.map(|output| Rect {
                x: 0,
                y: 0,
                width: output.width,
                height: output.height,
            })
        }

        fn crop_occluded(&self, _rect: Rect) -> Option<bool> {
            self.occlusion_checks.set(self.occlusion_checks.get() + 1);
            self.occlusion_result
        }

        fn topbar_crop_occluded(&self, _rect: Rect) -> Option<bool> {
            self.topbar_occlusion_checks
                .set(self.topbar_occlusion_checks.get() + 1);
            self.topbar_occlusion_results
                .borrow_mut()
                .pop_front()
                .unwrap_or(self.topbar_occlusion_result)
        }

        // The fake scripts both secondary-crop occlusion queries from the same queue.
        fn scoreboard_crop_occluded(&self, rect: Rect) -> Option<bool> {
            self.topbar_crop_occluded(rect)
        }

        fn grab(&mut self, rect: Rect, _timeout_ms: u32, out: &mut Vec<u8>) -> Grab {
            self.grab_calls += 1;
            self.grabbed_rects.push(rect);
            let Some((result, pixels)) = self.grabs.pop_front() else {
                return Grab::Timeout;
            };
            if matches!(result, Grab::Frame { .. }) {
                self.grab_buffer_capacities_on_entry.push(out.capacity());
                out.extend_from_slice(&pixels);
                self.grab_buffer_addresses.push(out.as_ptr() as usize);
            }
            if let Some(hook) = self.after_grab.take() {
                hook();
            }
            result
        }

        fn grab_pair(
            &mut self,
            primary: Rect,
            secondary: Option<Rect>,
            timeout_ms: u32,
            primary_out: &mut Vec<u8>,
            secondary_out: &mut Vec<u8>,
        ) -> (Grab, Option<Grab>) {
            self.pair_calls += 1;
            self.topbar_requests.push(secondary);
            let primary_result = self.grab(primary, timeout_ms, primary_out);
            let acquired_us = match &primary_result {
                Grab::Frame { acquired_us, .. } => *acquired_us,
                _ => return (primary_result, None),
            };
            let Some(secondary) = secondary else {
                return (primary_result, None);
            };
            self.grabbed_rects.push(secondary);
            let Some(pixels) = self.paired_frames.pop_front() else {
                return (primary_result, None);
            };
            secondary_out.extend_from_slice(&pixels);
            (
                primary_result,
                Some(Grab::Frame {
                    width: secondary.width,
                    height: secondary.height,
                    stride: secondary.width.saturating_mul(4),
                    acquired_us,
                }),
            )
        }

        fn gpu_local_bytes(&self) -> Option<u64> {
            self.gpu_local
        }

        fn close(&mut self) {
            self.opened = false;
        }
    }

    struct FakeCaptureAccess {
        reject_begin: bool,
        epoch: u64,
        generation: u64,
        validated: bool,
        invalidated: bool,
        unsupported: bool,
        lost: bool,
        structural_passes: u32,
        structural_failures: u32,
        last_healthy_ms: Option<u64>,
    }

    impl FakeCaptureAccess {
        fn unvalidated(epoch: u64) -> Self {
            Self {
                reject_begin: false,
                epoch,
                generation: 0,
                validated: false,
                invalidated: false,
                unsupported: false,
                lost: false,
                structural_passes: 0,
                structural_failures: 0,
                last_healthy_ms: None,
            }
        }
    }

    impl CaptureAccess for FakeCaptureAccess {
        fn new(session_epoch: u64) -> Self {
            Self::unvalidated(session_epoch)
        }

        fn set_session_epoch(&mut self, epoch: u64) {
            self.epoch = epoch;
        }

        fn begin(&mut self, _environment: Environment, _rect: Rect, _profile: String) -> bool {
            if self.reject_begin {
                return false;
            }
            self.generation += 1;
            self.validated = false;
            self.invalidated = false;
            self.unsupported = false;
            self.structural_passes = 0;
            self.structural_failures = 0;
            true
        }

        fn observe_environment(&mut self, _environment: &Environment) {}

        fn structural_frame(&mut self, passed: bool) {
            if self.validated {
                if passed {
                    self.structural_failures = 0;
                } else {
                    self.structural_failures = self.structural_failures.saturating_add(1);
                    if self.structural_failures >= STRUCTURAL_FAIL_FRAMES {
                        self.validated = false;
                        self.lost = true;
                        self.generation += 1;
                    }
                }
            } else if passed {
                self.structural_passes = self
                    .structural_passes
                    .saturating_add(1)
                    .min(STRUCTURAL_PASS_FRAMES);
            } else {
                self.structural_passes = 0;
            }
        }

        fn confirm_profile(&mut self, _now_ms: u64) -> bool {
            if self.structural_passes < 30 || self.invalidated {
                return false;
            }
            self.validated = true;
            true
        }

        fn generation(&self) -> Option<u64> {
            (self.generation != 0).then_some(self.generation)
        }

        fn admit(&mut self, header: &FrameHeader, now_ms: u64) -> Result<(), Reject> {
            if header.session_epoch != self.epoch {
                return Err(Reject::WrongSession);
            }
            if !self.validated || self.invalidated || self.unsupported {
                return Err(Reject::NotValidated);
            }
            if header.acquired_at_ms > now_ms {
                return Err(Reject::OutOfOrder);
            }
            self.lost = false;
            self.last_healthy_ms = Some(header.acquired_at_ms);
            Ok(())
        }

        fn record_cycle(&mut self, now_ms: u64, outcome: CycleOutcome) {
            match outcome {
                CycleOutcome::HealthyTimeout => self.last_healthy_ms = Some(now_ms),
                CycleOutcome::AccessLost => {
                    self.lost = true;
                    self.validated = false;
                    self.invalidated = true;
                    self.generation += 1;
                    self.last_healthy_ms = None;
                }
                CycleOutcome::Failed => {}
                CycleOutcome::Unsupported => self.unsupported = true,
            }
        }

        fn phase(&self, now_ms: u64) -> CapturePhase {
            if self.unsupported || self.invalidated {
                return CapturePhase::Unsupported;
            }
            if self.lost {
                return CapturePhase::Lost;
            }
            if !self.validated {
                return CapturePhase::Calibrating;
            }
            match self.last_healthy_ms.and_then(|at| now_ms.checked_sub(at)) {
                None => CapturePhase::CoverageUnavailable,
                Some(age) if age > 5000 => CapturePhase::CoverageUnavailable,
                Some(age) if age > 2000 => CapturePhase::Stale,
                Some(_) => CapturePhase::Live,
            }
        }

        fn coverage(&self, now_ms: u64) -> Coverage {
            match self.phase(now_ms) {
                CapturePhase::Live | CapturePhase::Lite => Coverage::Valid,
                CapturePhase::Stale => Coverage::Stale,
                _ => Coverage::Unavailable,
            }
        }

        fn crop_visible(&self) -> bool {
            self.validated && !self.invalidated && !self.unsupported
        }

        fn invalidate_user(&mut self, _now_ms: u64) {
            self.invalidated = true;
            self.unsupported = true;
            self.validated = false;
            self.generation += 1;
        }

        fn calibration_phase(&self) -> CalibrationPhase {
            if self.validated {
                CalibrationPhase::Validated
            } else if self.invalidated {
                CalibrationPhase::RecalibrationNeeded
            } else {
                CalibrationPhase::Calibrating
            }
        }
    }

    #[derive(Default)]
    struct FakeAnalyzer {
        calls: usize,
        input_sizes: Vec<(u32, u32, u32)>,
        input_first_bytes: Vec<Option<u8>>,
        structural_calls: usize,
        structural_input_sizes: Vec<(u32, u32, u32)>,
        structural_modes: Vec<StructuralMode>,
        structural_results: VecDeque<bool>,
    }

    impl FrameAnalyzer for FakeAnalyzer {
        fn structural_check(
            &mut self,
            _bgra: &[u8],
            width: u32,
            height: u32,
            stride: u32,
            mode: StructuralMode,
        ) -> bool {
            self.structural_calls += 1;
            self.structural_input_sizes.push((width, height, stride));
            self.structural_modes.push(mode);
            self.structural_results.pop_front().unwrap_or(true)
        }

        fn analyze(
            &mut self,
            bgra: &[u8],
            width: u32,
            height: u32,
            stride: u32,
            _enemy: Option<Team>,
        ) -> PixelReport {
            self.calls += 1;
            self.input_sizes.push((width, height, stride));
            self.input_first_bytes.push(bgra.first().copied());
            PixelReport {
                structural_ok: true,
                enemy_blobs: vec![Blob {
                    x_milli: 500,
                    y_milli: 500,
                    area: 4,
                }],
            }
        }
    }

    struct FakeFrameProposer {
        proposals: Arc<Mutex<VecDeque<Option<FrameProposal>>>>,
        inputs: Arc<Mutex<Vec<(u32, u32, u32)>>>,
    }

    impl Default for FakeFrameProposer {
        fn default() -> Self {
            Self {
                proposals: Arc::new(Mutex::new(VecDeque::new())),
                inputs: Arc::new(Mutex::new(Vec::new())),
            }
        }
    }

    impl FrameProposer for FakeFrameProposer {
        fn propose(
            &mut self,
            _bgra: &[u8],
            width: u32,
            height: u32,
            stride: u32,
        ) -> Option<FrameProposal> {
            lock(&self.inputs).push((width, height, stride));
            lock(&self.proposals).pop_front().flatten()
        }
    }

    #[derive(Clone)]
    struct FakeRisk {
        seen_visible: Arc<Mutex<Vec<Option<u8>>>>,
        seen_gsi_events: Arc<Mutex<Vec<Vec<&'static str>>>>,
        seen_coverage: Arc<Mutex<Vec<Coverage>>>,
    }

    impl RiskAccess for FakeRisk {
        fn tick(&mut self, input: &TickInput) -> RiskOutput {
            lock(&self.seen_visible).push(input.visible);
            lock(&self.seen_gsi_events).push(input.gsi_events.clone());
            lock(&self.seen_coverage).push(input.coverage);
            RiskOutput {
                meter: if input.own.is_some() {
                    Meter::Level(1)
                } else {
                    Meter::Unknown
                },
                gsi_source: input.own.is_some(),
                vision_source: input.visible.is_some(),
                visible: input.visible,
                baseline: None,
                events: Vec::new(),
            }
        }
    }

    #[derive(Clone)]
    struct FakeEvents(Arc<Mutex<Vec<(String, Value)>>>);

    impl EventSink for FakeEvents {
        fn emit_value(&self, event: &str, value: Value) {
            lock(&self.0).push((event.to_owned(), value));
        }
    }

    #[derive(Default)]
    struct FakeFrameSink {
        messages: Vec<Vec<u8>>,
        fail: bool,
    }

    impl FrameSink for FakeFrameSink {
        fn send_raw(&mut self, bytes: &[u8]) -> Result<(), ()> {
            if self.fail {
                return Err(());
            }
            self.messages.push(bytes.to_vec());
            Ok(())
        }
    }

    fn fake_worker(
        source: FakeFrameSource,
        capture_enabled: bool,
        now: Instant,
        events: FakeEvents,
    ) -> CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        FakeAnalyzer,
        FakeRisk,
        FakeEvents,
        MvpFrameHeaderCodec,
    > {
        let mut worker = CaptureHostWorker::new(
            source,
            WorkerServices {
                analyzer: FakeAnalyzer::default(),
                risk: FakeRisk {
                    seen_visible: Arc::new(Mutex::new(Vec::new())),
                    seen_gsi_events: Arc::new(Mutex::new(Vec::new())),
                    seen_coverage: Arc::new(Mutex::new(Vec::new())),
                },
                events,
                header_codec: MvpFrameHeaderCodec,
                gsi: GsiView::new(|| GsiSnapshot {
                    game_phase: Some(GamePhase::Pregame),
                    ..GsiSnapshot::default()
                }),
                resources: ResourceView::new(ResourceSample::default),
                capture_enabled,
                config: Arc::new(CaptureConfigStore::open(test_config_dir("worker"))),
                proposer: Box::new(FakeFrameProposer::default()),
            },
            now,
        );
        // Existing frame/controller fixtures represent capture during an eligible phase.
        worker.game_phase = Some(GamePhase::Pregame);
        worker
    }

    fn calibrating_worker(
        now: Instant,
        frame_count: usize,
        structural_results: impl IntoIterator<Item = bool>,
    ) -> CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        FakeAnalyzer,
        FakeRisk,
        FakeEvents,
        MvpFrameHeaderCodec,
    > {
        let mut source = FakeFrameSource::supported();
        for sequence in 1..=frame_count {
            source.queue_frame(sequence as u64);
        }
        source.opened = true;
        let mut worker = fake_worker(source, true, now, events());
        worker.source_open = true;
        worker.output = Some(OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        });
        let rect = Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        worker.profile_rect = Some(rect);
        worker.session_epoch = Some(7);
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.begin(
            Environment {
                output: kohbor_capture::OutputGeometry {
                    output_id: 4,
                    width: 1920,
                    height: 1080,
                    dpi: 96,
                },
                monitor_id: 4,
                window_rect: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                minimap_layout: "fake-profile".to_owned(),
            },
            rect,
            "fake-profile".to_owned(),
        );
        worker.controller = Some(controller);
        worker.analyzer.structural_results = structural_results.into_iter().collect();
        worker
    }

    fn worker_with_profile(
        now: Instant,
        profile: Rect,
    ) -> CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        FakeAnalyzer,
        FakeRisk,
        FakeEvents,
        MvpFrameHeaderCodec,
    > {
        let mut source = FakeFrameSource::supported();
        source.profile = Some((profile, "fake-profile".to_owned()));
        source.opened = true;
        let mut worker = fake_worker(source, true, now, events());
        worker.source_open = true;
        worker.output = Some(OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        });
        let gsi = GsiSnapshot {
            session_epoch: Some(7),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.refresh_capture_profile(now, 0, Some(&gsi));
        worker
    }

    fn events() -> FakeEvents {
        FakeEvents(Arc::new(Mutex::new(Vec::new())))
    }

    fn phase_source() -> FakeFrameSource {
        let mut source = FakeFrameSource::supported();
        source.profile.as_mut().unwrap().0.width = 64;
        source.profile.as_mut().unwrap().0.height = 64;
        source
    }

    fn install_game_phase(
        worker: &mut CaptureHostWorker<
            FakeFrameSource,
            FakeCaptureAccess,
            FakeAnalyzer,
            FakeRisk,
            FakeEvents,
            MvpFrameHeaderCodec,
        >,
        phase: Option<GamePhase>,
    ) -> Arc<Mutex<Option<GamePhase>>> {
        let phase = Arc::new(Mutex::new(phase));
        let feed = phase.clone();
        worker.gsi = GsiView::new(move || GsiSnapshot {
            game_phase: *lock(&feed),
            session_epoch: Some(7),
            age_ms: Some(0),
            team: Some("radiant".to_owned()),
            ..GsiSnapshot::default()
        });
        phase
    }

    fn latest_capture_status(events: &FakeEvents) -> Value {
        lock(&events.0)
            .iter()
            .rev()
            .find(|(event, _)| event == "capture://status")
            .expect("worker emits capture status")
            .1
            .clone()
    }

    fn clean_occlusion_worker(start: Instant) -> Fix2Worker {
        let mut worker = fix2_worker(start);
        fix2_assert_revalidated(&mut worker, start, 0, 0);
        worker
    }

    fn occlude(worker: &mut Fix2Worker, start: Instant) {
        worker.source.occlusion_result = Some(true);
        worker.cycle_at(start + Duration::from_millis(1100), 1100);
    }

    #[test]
    fn occlusion_stops_grabs_and_keeps_the_last_clean_admission() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        let clean = worker.latest_admitted.read().unwrap();
        let grabs = worker.source.grabbed_rects.len();
        worker
            .source
            .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 99);

        occlude(&mut worker, start);

        assert_eq!(worker.source.grabbed_rects.len(), grabs);
        assert_eq!(worker.latest_admitted.read().unwrap().header, clean.header);
    }

    #[test]
    fn occlusion_blocks_publication_even_without_a_prior_send() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        occlude(&mut worker, start);
        // A subscriber without any prior send must not receive the held frame as fresh.
        worker.display.last_sequence = None;
        let mut sinks = vec![FakeFrameSink::default()];

        worker.publish_frame_to(start + Duration::from_millis(1200), 1200, &mut sinks);

        assert!(sinks[0].messages.is_empty());
    }

    #[test]
    fn occlusion_status_is_stale_and_preserves_the_clean_frame_age() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        let acquired_at = worker
            .latest_admitted
            .read()
            .unwrap()
            .candidate
            .acquired_at_ms;
        occlude(&mut worker, start);

        worker.publish_status(start + Duration::from_millis(1600), 1600);

        let status = latest_capture_status(&worker.events);
        assert_eq!(status["phase"], "stale");
        assert_eq!(status["phase_reason"], "occluded");
        assert_eq!(status["frame_age_ms"], 1600 - acquired_at);
    }

    #[test]
    fn occlusion_sends_stale_coverage_and_unknown_visibility_without_analysis() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        let analyses = worker.analyzer.calls;

        occlude(&mut worker, start);

        assert_eq!(
            lock(&worker.risk.seen_coverage).last(),
            Some(&Coverage::Stale)
        );
        assert_eq!(lock(&worker.risk.seen_visible).last(), Some(&None));
        assert_eq!(worker.analyzer.calls, analyses);
    }

    fn assert_occlusion_recovery(next_result: Option<bool>) {
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        occlude(&mut worker, start);
        worker.source.occlusion_result = next_result;

        worker.cycle_at(start + Duration::from_millis(1600), 1600);

        assert_ne!(worker.phase(1600), "live");
        assert!(worker.latest_admitted.read().is_none());
        fix2_assert_revalidated(&mut worker, start, 1700, generation);
    }

    #[test]
    fn occlusion_false_restarts_calibration_with_a_new_generation() {
        let _gate = lock(&STATUS_TEST_GATE);
        assert_occlusion_recovery(Some(false));
    }

    #[test]
    fn occlusion_unknown_after_true_stays_occluded_until_a_definite_false() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        occlude(&mut worker, start);
        worker.source.occlusion_result = None;

        worker.cycle_at(start + Duration::from_millis(1600), 1600);

        assert_eq!(worker.occlusion, Some(true));
        assert_eq!(worker.phase_reason(1600), Some("occluded"));
        assert_eq!(worker.phase(1600), "stale");
    }

    #[test]
    fn occlusion_unknown_does_not_block_normal_capture() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let worker = clean_occlusion_worker(start);
        assert_eq!(worker.source.occlusion_result, None);
        assert_eq!(worker.phase(986), "live");
        assert!(worker.latest_admitted.read().is_some());
    }

    #[test]
    fn occlusion_checks_are_limited_to_two_per_second() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fake_worker(phase_source(), true, start, events());
        install_game_phase(&mut worker, Some(GamePhase::Pregame));
        for ms in [0, 100, 200, 499] {
            worker.cycle_at(start + Duration::from_millis(ms), ms);
        }
        assert_eq!(worker.source.occlusion_checks.get(), 1);
        for ms in [500, 600, 999] {
            worker.cycle_at(start + Duration::from_millis(ms), ms);
        }
        assert_eq!(worker.source.occlusion_checks.get(), 2);
        worker.cycle_at(start + Duration::from_millis(1000), 1000);
        assert_eq!(worker.source.occlusion_checks.get(), 3);
    }

    #[test]
    fn occlusion_cache_is_used_until_the_next_half_second_check() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        worker.source.occlusion_result = Some(false);
        worker.cycle_at(start + Duration::from_millis(1100), 1100);
        let checks = worker.source.occlusion_checks.get();
        worker.source.occlusion_result = Some(true);
        worker.cycle_at(start + Duration::from_millis(1200), 1200);
        assert_eq!(worker.source.occlusion_checks.get(), checks);
        assert_eq!(worker.phase(1200), "live");
        worker.cycle_at(start + Duration::from_millis(1600), 1600);
        assert_eq!(worker.source.occlusion_checks.get(), checks + 1);
        assert_eq!(worker.phase(1600), "stale");
    }

    #[test]
    fn occlusion_reason_follows_geometry_and_user_controls_in_precedence() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        occlude(&mut worker, start);
        assert_eq!(worker.phase_reason(1100), Some("occluded"));
        for reason in [
            "crop_out_of_bounds",
            "unsupported_resolution",
            "no_game_window",
        ] {
            worker.unsupported_reason = Some(reason);
            assert_eq!(worker.phase_reason(1100), Some(reason));
        }
        worker.game_phase = None;
        assert_eq!(worker.phase_reason(1100), Some("waiting_for_game"));
        worker.config.invalidate_user();
        assert_eq!(worker.phase_reason(1100), Some("user_invalidated"));
        worker.paused = true;
        assert_eq!(worker.phase_reason(1100), Some("paused"));
        worker.capture_enabled = false;
        assert_eq!(worker.phase_reason(1100), Some("capture_disabled"));
    }

    #[test]
    fn occlusion_does_not_override_the_phase_gate_or_retain_frames_in_draft() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        occlude(&mut worker, start);
        let checks = worker.source.occlusion_checks.get();
        worker.gsi = GsiView::new(|| GsiSnapshot {
            game_phase: Some(GamePhase::Draft),
            ..GsiSnapshot::default()
        });

        worker.cycle_at(start + Duration::from_millis(1200), 1200);

        assert_eq!(worker.phase(1200), "idle");
        assert_eq!(worker.phase_reason(1200), Some("waiting_for_game"));
        assert!(worker.latest_admitted.read().is_none());
        assert_eq!(worker.source.occlusion_checks.get(), checks);
    }

    #[test]
    fn occlusion_timeout_status_is_null_before_one_second() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = calibrating_worker(start, 0, []);
        worker.capture_one(start, 0, None);
        worker.publish_status(start + Duration::from_millis(999), 999);
        let status = latest_capture_status(&worker.events);
        assert!(status.get("grab_timeouts_per_s").is_some());
        assert!(status["grab_timeouts_per_s"].is_null());
    }

    #[test]
    fn occlusion_timeout_status_counts_timeouts_only_in_the_last_second() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = calibrating_worker(start, 0, []);
        worker.capture_one(start, 0, None);
        worker.capture_one(start + Duration::from_millis(400), 400, None);
        worker.source.queue_frame(1);
        worker.capture_one(start + Duration::from_millis(500), 500, None);
        worker.capture_one(start + Duration::from_millis(900), 900, None);
        worker.publish_status(start + Duration::from_millis(1500), 1500);
        assert_eq!(
            latest_capture_status(&worker.events)["grab_timeouts_per_s"],
            1
        );
        worker.publish_status(start + Duration::from_millis(2000), 2000);
        assert_eq!(
            latest_capture_status(&worker.events)["grab_timeouts_per_s"],
            0
        );
    }

    #[test]
    fn occlusion_timeout_status_is_zero_after_one_second_without_a_timeout() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fake_worker(phase_source(), true, start, events());
        worker.publish_status(start + Duration::from_secs(1), 1000);
        assert_eq!(
            latest_capture_status(&worker.events)["grab_timeouts_per_s"],
            0
        );
    }

    #[test]
    fn occlusion_timeout_counter_includes_proposal_wait_timeouts() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = worker_with_profile(start, phase_source().profile.unwrap().0);
        worker.proposal_search_rect = worker.profile_rect;
        worker.source.grabs.push_back((Grab::Timeout, Vec::new()));
        worker.capture_proposal_frame(start + Duration::from_millis(100), 100);
        worker.publish_status(start + Duration::from_millis(1000), 1000);
        assert_eq!(
            latest_capture_status(&worker.events)["grab_timeouts_per_s"],
            1
        );
    }

    #[test]
    fn occlusion_cache_is_not_reused_for_a_different_crop() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = clean_occlusion_worker(start);
        occlude(&mut worker, start);
        let checks = worker.source.occlusion_checks.get();
        worker
            .config
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dx: 1,
                    ..CropOffsets::default()
                }),
                ..CaptureConfigPatch::default()
            })
            .unwrap();

        worker.cycle_at(start + Duration::from_millis(1200), 1200);

        assert_eq!(worker.source.occlusion_checks.get(), checks);
        assert_eq!(worker.phase(1200), "calibrating");
        assert_ne!(worker.phase_reason(1200), Some("occluded"));
    }

    fn admitted_pixels(sequence: u64, at_ms: u64) -> AdmittedPixels {
        let candidate = CandidateFrame {
            command_generation: 0,
            output_id: 4,
            session_epoch: 7,
            sequence,
            acquired_at_ms: at_ms,
            width: 1,
            height: 1,
            stride: 4,
            bgra: Arc::from([1_u8, 2, 3, 255]),
            structural_ok: true,
        };
        AdmittedPixels {
            candidate,
            header: FrameHeader {
                source: CaptureSource::Dxgi,
                session_epoch: 7,
                calibration_generation: 1,
                output_id: 4,
                sequence,
                acquired_at_ms: at_ms,
            },
        }
    }

    #[test]
    fn unknown_snapshot_gives_unknown_fields() {
        let s = GsiSnapshot::from_snapshot(&json!({"own": null, "source": {"age_ms": null}}));
        assert_eq!(s, GsiSnapshot::default());
    }

    #[test]
    fn snapshot_fields_are_read_and_hp_percent_is_derived() {
        let s = GsiSnapshot::from_snapshot(&json!({
            "own": {"team": "dire", "fields": {
                "hp": {"value": 150, "availability": "fresh"},
                "max_hp": {"value": 600, "availability": "fresh"},
                "alive": {"value": true, "availability": "fresh"}}},
            "source": {"age_ms": 120},
            "session_epoch": 8
        }));
        assert_eq!(s.team.as_deref(), Some("dire"));
        assert_eq!(s.session_epoch, Some(8));
        assert_eq!(s.hp_pct, Some(25));
        assert_eq!(s.alive, Some(true));
        assert!(!s.in_match);
        assert_eq!(s.age_ms, Some(120));
        assert!(s.recent_events.is_empty());
    }

    #[test]
    fn zero_max_hp_is_unknown_not_zero_percent() {
        let s = GsiSnapshot::from_snapshot(&json!({
            "own": {"fields": {"hp": {"value": 0}, "max_hp": {"value": 0}}}, "source": {}
        }));
        assert_eq!(s.hp_pct, None);
    }

    #[test]
    fn capture_status_is_unknown_until_the_worker_publishes_a_sample() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        *lock(capture_status_slot()) = None;
        let status = super::capture_status();

        assert_eq!(status["phase"], "unknown");
        assert!(status["fps_measured"].is_null());
        assert!(status["frame_age_ms"].is_null());
    }

    #[test]
    fn capture_phase_labels_match_the_renderer_contract() {
        let allowed = [
            "idle",
            "unsupported",
            "calibrating",
            "live",
            "stale",
            "coverage_unavailable",
            "lost",
            "unknown",
        ];
        let labels = [
            CapturePhase::Unsupported,
            CapturePhase::Calibrating,
            CapturePhase::RecalibrationNeeded,
            CapturePhase::Live,
            CapturePhase::Lite,
            CapturePhase::Stale,
            CapturePhase::CoverageUnavailable,
            CapturePhase::Lost,
        ]
        .map(|phase| capture_phase_label(Some(phase)));

        assert!(labels.iter().all(|label| allowed.contains(label)));
        assert!(allowed.contains(&"unknown"));
        assert_eq!(capture_phase_label(None), "idle");
    }

    #[test]
    fn capture_stays_idle_during_draft_then_grabs_in_pregame() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut source = phase_source();
        source.queue_sized_frame(64, 64, 1);
        let mut worker = fake_worker(source, true, start, events());
        let phase = install_game_phase(&mut worker, Some(GamePhase::Draft));

        worker.cycle_at(start, 0);
        assert!(worker.source.grabbed_rects.is_empty());
        assert_eq!(worker.source.open_calls, 0);

        *lock(&phase) = Some(GamePhase::Pregame);
        worker.cycle_at(start + Duration::from_millis(100), 100);

        assert_eq!(worker.source.grabbed_rects.len(), 1);
        assert_eq!(worker.analyzer.structural_calls, 1);
    }

    #[test]
    fn approved_draft_crop_reaches_only_the_control_packet() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let rect = geometry.strip_rect;
        let mut source = phase_source();
        source.occlusion_result = Some(false);
        let mut pixels = crate::draft_bar::tests::synthetic_strip(&geometry);
        let marker = b"SYNTHETIC_PRIVATE_LABEL";
        let label_start = 80 * rect.width as usize * 4;
        pixels[label_start..label_start + marker.len()].copy_from_slice(marker);
        source.grabs.push_back((
            Grab::Frame {
                width: rect.width,
                height: rect.height,
                stride: rect.width * 4,
                acquired_us: 0,
            },
            pixels,
        ));
        let events = events();
        let published = events.0.clone();
        let mut worker = fake_worker(source, true, start, events);
        worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
        let feed = Arc::new(Mutex::new(GsiSnapshot {
            game_phase: Some(GamePhase::Draft),
            draft_bar_allowed: true,
            draft_screen: Some("strategy_time"),
            session_epoch: Some(7),
            draft_age_ms: Some(0),
            ..GsiSnapshot::default()
        }));
        let input = feed.clone();
        worker.gsi = GsiView::new(move || lock(&input).clone());
        let logs = crate::logging::collect_test_logs(|| {
            worker.cycle_at(start, 0);
            worker.cycle_at(start + Duration::from_secs(1), 1000);
        });
        assert_eq!(worker.source.grabbed_rects, [rect]);
        assert_eq!(worker.analyzer.structural_calls, 0);
        let mut minimap_sinks = vec![FakeFrameSink {
            messages: Vec::new(),
            fail: false,
        }];
        worker.publish_frame_to(start + Duration::from_secs(1), 1000, &mut minimap_sinks);
        assert!(minimap_sinks[0].messages.is_empty());
        let packet = lock(&worker.draft)
            .packet(Some(7), Instant::now(), true)
            .unwrap();
        let hero = b"npc_dota_hero_synthetic_one";
        assert!(packet.windows(hero.len()).any(|part| part == hero));
        assert!(packet.windows(marker.len()).any(|part| part == marker));
        assert!(draft_bar_window_allowed("control"));
        for label in ["main", "overlay", "hud", ""] {
            assert!(!draft_bar_window_allowed(label));
        }
        let events: Vec<&str> = logs.iter().map(|entry| entry.event.as_str()).collect();
        assert!(events.contains(&"draft_capture_started"), "{events:?}");
        let identified = logs
            .iter()
            .find(|entry| entry.event == "draft_bar_identified")
            .expect("5b count is logged");
        assert!(identified.fields["identified"].as_u64().unwrap() >= 1);
        assert_eq!(identified.fields["slots"], 10);
        let scores = logs
            .iter()
            .find(|entry| entry.event == "draft_bar_scores")
            .expect("per-slot best scores are logged");
        let values: Vec<u64> = scores.fields["scores"]
            .as_str()
            .unwrap()
            .split(' ')
            .map(|value| value.parse().unwrap())
            .collect();
        assert_eq!(values.len(), 10);
        assert!(values.iter().all(|value| *value <= 100));
        assert_eq!(
            scores.fields["reasons"]
                .as_str()
                .unwrap()
                .split(' ')
                .count(),
            10
        );
        let margins: Vec<u64> = scores.fields["margins"]
            .as_str()
            .unwrap()
            .split(' ')
            .map(|value| value.parse().unwrap())
            .collect();
        assert_eq!(margins.len(), 10, "top-1 margin per slot, numbers only");
        assert!(margins.iter().all(|value| *value <= 100));
        assert_eq!(scores.fields["margin_threshold"], 8);
        assert!(!scores.fields.to_string().contains("synthetic_one"));
        let roster = logs
            .iter()
            .find(|entry| entry.event == "draft_roster_changed")
            .expect("roster counts are logged");
        assert!(roster.fields["heroes"].as_u64().unwrap() >= 1);
        assert!(roster.fields["colours"].is_u64() && roster.fields["lanes"].is_u64());
        assert!(!roster.fields.to_string().contains("synthetic_one"));
        assert_eq!(scores.fields["threshold"], 82);
        // Owner 2026-12-11: `draft_slot_hero_changed` logs hero ids (game facts) of slot
        // changes; no other line carries a hero id, and no line carries player data.
        let change = logs
            .iter()
            .find(|entry| entry.event == "draft_slot_hero_changed")
            .expect("the first identification of a slot is logged");
        assert_eq!(change.fields["old_hero_id"], "none");
        assert_eq!(change.fields["draft_screen"], "strategy_time");
        assert!(change.fields["score_x100"].as_i64().unwrap() >= 82);
        assert_eq!(change.fields["emitted"], 1);
        for entry in logs {
            let serialized = serde_json::to_string(&entry).unwrap();
            assert!(!serialized.contains("PRIVATE_LABEL"));
            if entry.event != "draft_slot_hero_changed" {
                assert!(!serialized.contains("synthetic_one"), "{serialized}");
            }
        }
        let emitted = lock(&published);
        assert!(emitted
            .iter()
            .any(|(name, body)| name == "resource://sample"
                && body["draft_bar_cycle_ms_mean"].is_number()));
        for (name, body) in emitted.iter() {
            assert!(!name.contains("draft"));
            let serialized = body.to_string();
            assert!(!serialized.contains("synthetic_one") && !serialized.contains("PRIVATE_LABEL"));
            assert!(!serialized.contains("hero_id") && !serialized.contains("pixels"));
        }
        drop(emitted);
        assert!(!worker.config.data_dir.join(CAPTURE_CONFIG_FILE).exists());

        lock(&feed).game_phase = Some(GamePhase::PostGame);
        worker.cycle_at(start + Duration::from_secs(2), 2000);
        assert_eq!(worker.source.grabbed_rects, [rect]);
        let ended = lock(&worker.draft)
            .packet(None, Instant::now(), true)
            .unwrap();
        assert!(!ended.windows(hero.len()).any(|part| part == hero));
        assert!(!ended.windows(marker.len()).any(|part| part == marker));
    }

    #[test]
    fn draft_gate_requires_fresh_gsi_and_a_session_epoch() {
        let mut snapshot = GsiSnapshot {
            game_phase: Some(GamePhase::Draft),
            draft_bar_allowed: true,
            session_epoch: Some(7),
            draft_age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        assert_eq!(draft_epoch(&snapshot), Some(7));
        assert!(!game_phase_allows_capture(snapshot.game_phase));
        // The own snapshot has no age during the draft; only the intake draft age counts.
        snapshot.age_ms = None;
        assert_eq!(draft_epoch(&snapshot), Some(7));
        snapshot.draft_age_ms = Some(kohbor_gsi::FRESH_MAX_AGE_MS + 1);
        assert_eq!(draft_gate(&snapshot), Err("gsi_not_fresh"));
        snapshot.draft_age_ms = None;
        assert_eq!(draft_gate(&snapshot), Err("gsi_not_fresh"));
        snapshot.draft_age_ms = Some(0);
        snapshot.session_epoch = None;
        assert_eq!(draft_gate(&snapshot), Err("no_session_epoch"));
        snapshot.session_epoch = Some(7);
        snapshot.draft_bar_allowed = false;
        assert_eq!(draft_gate(&snapshot), Err("draft_bar_not_allowed"));
        snapshot.game_phase = Some(GamePhase::Pregame);
        assert_eq!(draft_gate(&snapshot), Err("not_draft_phase"));
    }

    /// Owner 2026-12-11: during TEAM_SHOWCASE (`draft_bar_allowed` but no exact draft screen)
    /// the strip is still grabbed for the control-window display, but no frame is scored and the
    /// roster stays as it was. Evidence class: synthetic.
    #[test]
    fn team_showcase_frames_are_grabbed_for_display_but_never_identified() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
        let rect = geometry.strip_rect;
        let mut source = phase_source();
        source.occlusion_result = Some(false);
        source.grabs.push_back((
            Grab::Frame {
                width: rect.width,
                height: rect.height,
                stride: rect.width * 4,
                acquired_us: 0,
            },
            crate::draft_bar::tests::synthetic_strip(&geometry),
        ));
        let mut worker = fake_worker(source, true, start, events());
        worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
        worker.gsi = GsiView::new(|| GsiSnapshot {
            game_phase: Some(GamePhase::Draft),
            draft_bar_allowed: true,
            draft_screen: None,
            session_epoch: Some(7),
            draft_age_ms: Some(0),
            ..GsiSnapshot::default()
        });
        let logs = crate::logging::collect_test_logs(|| {
            worker.cycle_at(start, 0);
            worker.cycle_at(start + Duration::from_secs(1), 1000);
        });
        assert_eq!(worker.source.grabbed_rects, [rect]);
        assert_eq!(worker.grab_total, 1);
        let memory = lock(&worker.draft);
        assert_eq!(memory.roster().counts().heroes, 0);
        let (has_frame, _, identified) = memory.log_summary();
        assert!(
            has_frame,
            "the showcase frame is kept for the strip display"
        );
        assert_eq!(identified, 0);
        drop(memory);
        let events: Vec<&str> = logs.iter().map(|entry| entry.event.as_str()).collect();
        assert!(!events.contains(&"draft_slot_hero_changed"), "{events:?}");
        let gate = logs
            .iter()
            .find(|entry| entry.event == "draft_identify_gate")
            .expect("the identification gate is logged");
        assert_eq!(gate.fields["identify"], false);
        assert_eq!(gate.fields["draft_screen"], "none");
    }

    /// Evidence class: synthetic. The slot-change log stops at 60 lines per session epoch and
    /// starts again for a new epoch.
    #[test]
    fn slot_change_log_is_capped_per_session() {
        let mut log = SlotChangeLog::default();
        for _ in 0..SLOT_CHANGE_LOG_MAX {
            assert!(log.admit(3));
        }
        assert!(!log.admit(3));
        assert_eq!(log.emitted, 60);
        assert!(log.admit(4));
        assert_eq!(log.emitted, 1);
    }

    /// Evidence class: synthetic. The duplicate-hero line is written once per change of the slot
    /// mask, not on every cycle, and once more when the duplicate is gone.
    #[test]
    fn roster_duplicate_line_is_logged_once_per_change() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fake_worker(phase_source(), true, start, events());
        {
            let mut memory = lock(&worker.draft);
            memory.observe(Some(7), false, false);
        }
        let draft = worker.draft.clone();
        let set = |slot: usize, hero: &str| {
            lock(&draft).roster_mut().slots[slot].hero.value = Some(hero.to_owned());
        };
        let logs = crate::logging::collect_test_logs(|| {
            worker.log_roster_duplicates(None);
            set(2, "npc_dota_hero_queenofpain");
            set(6, "npc_dota_hero_queenofpain");
            worker.log_roster_duplicates(None);
            worker.log_roster_duplicates(None);
            set(6, "npc_dota_hero_omniknight");
            worker.log_roster_duplicates(None);
            worker.log_roster_duplicates(None);
        });
        let lines: Vec<_> = logs
            .iter()
            .filter(|entry| entry.event == "draft_roster_duplicate_heroes")
            .collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[0].fields["slots_mask"], (1 << 2) | (1 << 6));
        assert_eq!(lines[0].fields["slots"], 2);
        assert_eq!(lines[0].fields["hero_ids"], "npc_dota_hero_queenofpain");
        assert_eq!(lines[1].fields["slots_mask"], 0);
    }

    /// Owner 2026-12-11: a hero held in one enemy slot and one ally slot is unknown in the
    /// enemy roster; the other enemies stay known. Evidence class: synthetic.
    #[test]
    fn enemy_roster_hides_a_hero_also_held_in_an_ally_slot() {
        // The 2026-12-10 case: own side Dire, Queen of Pain held in Radiant 2 and Dire 6.
        let roster = roster_with(&[
            (0, "npc_dota_hero_rubick"),
            (1, "npc_dota_hero_skeleton_king"),
            (2, "npc_dota_hero_queenofpain"),
            (3, "npc_dota_hero_shadow_shaman"),
            (4, "npc_dota_hero_bex"),
            (6, "npc_dota_hero_queenofpain"),
            (9, "npc_dota_hero_sniper"),
        ]);
        let slots = enemy_roster_slots(partial_roster_gate("dire"), &roster.slots).unwrap();
        assert_eq!(slots[2], None);
        assert_eq!(slots[0].as_deref(), Some("npc_dota_hero_rubick"));
        assert_eq!(slots[4].as_deref(), Some("npc_dota_hero_bex"));
        // The memory still holds both copies.
        assert_eq!(
            roster.slots[2].hero.value.as_deref(),
            Some("npc_dota_hero_queenofpain")
        );
        // A duplicate within the enemy team is unknown in both slots, the rest stays known.
        let roster = roster_with(&[
            (5, "npc_dota_hero_axe"),
            (6, "npc_dota_hero_bane"),
            (8, "npc_dota_hero_axe"),
        ]);
        let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
        assert_eq!(
            slots,
            vec![
                None,
                Some("npc_dota_hero_bane".to_owned()),
                None,
                None,
                None
            ]
        );
        // The roster-state line counts duplicated slots as unknown.
        let state = RosterState::new(&roster.slots, &[]);
        assert_eq!(state.dire_known, 1);
        assert_eq!(
            state.unknown_mask & ((1 << 5) | (1 << 8)),
            (1 << 5) | (1 << 8)
        );
    }

    #[test]
    fn draft_capture_drops_pixels_when_the_match_ends_during_the_grab() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut source = phase_source();
        let rect = draft_bar_geometry(1920, 1080, 100).unwrap().strip_rect;
        source.occlusion_result = Some(false);
        source.queue_sized_frame(rect.width, rect.height, 1);
        let phase = Arc::new(Mutex::new(GamePhase::Draft));
        let change = phase.clone();
        source.after_grab = Some(Arc::new(move || *lock(&change) = GamePhase::PostGame));
        let mut worker = fake_worker(source, true, start, events());
        worker.gsi = GsiView::new(move || GsiSnapshot {
            game_phase: Some(*lock(&phase)),
            draft_bar_allowed: true,
            session_epoch: Some(7),
            draft_age_ms: Some(0),
            ..GsiSnapshot::default()
        });
        worker.cycle_at(start, 0);
        worker.cycle_at(start + Duration::from_millis(100), 100);
        assert_eq!(worker.source.grabbed_rects, [rect]);
        assert_eq!(worker.grab_total, 0);
        let packet = lock(&worker.draft)
            .packet(Some(7), Instant::now(), true)
            .unwrap();
        let len = u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize;
        assert_eq!(packet.len(), 4 + len);
    }

    #[test]
    fn live_to_postgame_stops_grabs() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut source = phase_source();
        source.queue_sized_frame(64, 64, 1);
        source.queue_sized_frame(64, 64, 2);
        let mut worker = fake_worker(source, true, start, events());
        let phase = install_game_phase(&mut worker, Some(GamePhase::Live));

        worker.cycle_at(start, 0);
        assert_eq!(worker.source.grabbed_rects.len(), 1);

        *lock(&phase) = Some(GamePhase::PostGame);
        worker.cycle_at(start + Duration::from_millis(100), 100);

        assert_eq!(worker.source.grabbed_rects.len(), 1);
    }

    #[test]
    fn unknown_game_phase_never_grabs_or_runs_vision_analysis() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut source = phase_source();
        source.queue_sized_frame(64, 64, 1);
        let mut worker = fake_worker(source, true, start, events());
        install_game_phase(&mut worker, None);

        worker.cycle_at(start, 0);

        assert!(worker.source.grabbed_rects.is_empty());
        assert_eq!(worker.analyzer.structural_calls, 0);
        assert_eq!(worker.analyzer.calls, 0);
        assert_eq!(
            lock(&worker.risk.seen_coverage).as_slice(),
            &[Coverage::Unavailable]
        );
        assert_eq!(lock(&worker.risk.seen_visible).as_slice(), &[None]);
    }

    #[test]
    fn idle_phase_clears_admitted_frames_before_publication() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fake_worker(phase_source(), true, start, events());
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        worker.controller = Some(controller);
        worker.latest_admitted.replace(admitted_pixels(1, 0));
        worker.consecutive_passes = 29;
        install_game_phase(&mut worker, None);

        worker.cycle_at(start + Duration::from_millis(100), 100);
        let mut sinks = vec![FakeFrameSink::default()];
        worker.publish_frame_to(start + Duration::from_millis(100), 100, &mut sinks);

        assert!(worker.latest_admitted.read().is_none());
        assert_eq!(worker.consecutive_passes, 0);
        assert!(sinks[0].messages.is_empty());
    }

    #[test]
    fn idle_status_reports_waiting_for_game() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let sink = events();
        let mut worker = fake_worker(phase_source(), true, start, sink.clone());
        install_game_phase(&mut worker, Some(GamePhase::Draft));

        worker.cycle_at(start, 0);

        let status = latest_capture_status(&sink);
        assert_eq!(status["phase"], "idle");
        assert_eq!(status["phase_reason"], "waiting_for_game");
    }

    #[test]
    fn phase_reason_precedence_is_explicit_and_stable() {
        let cases = [
            (
                false,
                true,
                true,
                true,
                None,
                true,
                Some("access_lost"),
                true,
                Some("capture_disabled"),
            ),
            (
                true,
                true,
                true,
                true,
                None,
                true,
                Some("access_lost"),
                true,
                Some("paused"),
            ),
            (
                true,
                false,
                true,
                true,
                Some("no_game_window"),
                false,
                None,
                true,
                Some("user_invalidated"),
            ),
            (
                true,
                false,
                false,
                true,
                Some("no_game_window"),
                false,
                None,
                true,
                Some("waiting_for_game"),
            ),
            (
                true,
                false,
                false,
                false,
                Some("no_game_window"),
                false,
                None,
                true,
                Some("no_game_window"),
            ),
            (
                true,
                false,
                false,
                false,
                Some("crop_out_of_bounds"),
                false,
                None,
                true,
                Some("crop_out_of_bounds"),
            ),
            (
                true,
                false,
                false,
                false,
                Some("unsupported_resolution"),
                false,
                None,
                true,
                Some("unsupported_resolution"),
            ),
            (
                true,
                false,
                false,
                false,
                None,
                false,
                None,
                true,
                Some("calibrating"),
            ),
            (
                true,
                false,
                false,
                false,
                None,
                true,
                Some("access_lost"),
                false,
                Some("access_lost"),
            ),
            (true, false, false, false, None, false, None, false, None),
        ];

        for (
            enabled,
            paused,
            invalidated,
            waiting,
            unsupported,
            lost,
            previous,
            calibrating,
            expected,
        ) in cases
        {
            assert_eq!(
                resolve_phase_reason(PhaseReasonInputs {
                    capture_enabled: enabled,
                    paused,
                    user_invalidated: invalidated,
                    waiting_for_game: waiting,
                    no_game_window: unsupported == Some("no_game_window"),
                    unsupported_reason: unsupported,
                    occluded: false,
                    lost,
                    previous_reason: previous,
                    calibrating,
                }),
                expected
            );
        }
        for geometry_reason in ["crop_out_of_bounds", "unsupported_resolution"] {
            assert_eq!(
                resolve_phase_reason(PhaseReasonInputs {
                    capture_enabled: true,
                    paused: false,
                    user_invalidated: false,
                    waiting_for_game: false,
                    no_game_window: true,
                    unsupported_reason: Some(geometry_reason),
                    occluded: false,
                    lost: false,
                    previous_reason: None,
                    calibrating: true,
                }),
                Some("no_game_window")
            );
        }
    }

    #[test]
    fn phase_flap_restarts_calibration_before_frames_can_go_live() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut source = phase_source();
        for sequence in 1..=32 {
            source.queue_sized_frame(64, 64, sequence);
        }
        let mut worker = fake_worker(source, true, start, events());
        let phase = install_game_phase(&mut worker, Some(GamePhase::Pregame));

        for index in 0..30_u64 {
            let at = start + Duration::from_millis(index * 100);
            worker.cycle_at(at, index * 100);
        }
        assert!(worker.controller.as_ref().unwrap().crop_visible());
        let first_generation = worker.controller.as_ref().unwrap().generation;

        *lock(&phase) = Some(GamePhase::Draft);
        worker.cycle_at(start + Duration::from_secs(3), 3000);
        assert!(worker.latest_admitted.read().is_none());

        *lock(&phase) = Some(GamePhase::Pregame);
        worker.cycle_at(start + Duration::from_millis(3100), 3100);

        let controller = worker.controller.as_ref().unwrap();
        assert!(controller.generation > first_generation);
        assert!(!controller.crop_visible());
        assert!(worker.latest_admitted.read().is_none());
        assert_eq!(worker.phase(3100), "calibrating");
    }

    #[test]
    fn capture_disabled_reason_beats_waiting_for_game() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let sink = events();
        let mut worker = fake_worker(phase_source(), false, start, sink.clone());
        install_game_phase(&mut worker, None);

        worker.cycle_at(start, 0);

        let status = latest_capture_status(&sink);
        assert_eq!(status["phase"], "unsupported");
        assert_eq!(status["phase_reason"], "capture_disabled");
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn paused_reason_beats_waiting_for_game() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let sink = events();
        let mut worker = fake_worker(phase_source(), true, start, sink.clone());
        worker
            .config
            .set(CaptureConfigPatch {
                paused: Some(true),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        install_game_phase(&mut worker, None);

        worker.cycle_at(start, 0);

        let status = latest_capture_status(&sink);
        assert_eq!(status["phase"], "paused");
        assert_eq!(status["phase_reason"], "paused");
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn user_invalidation_reason_beats_waiting_for_game() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let sink = events();
        let mut worker = fake_worker(phase_source(), true, start, sink.clone());
        worker.config.invalidate_user();
        install_game_phase(&mut worker, None);

        worker.cycle_at(start, 0);

        let status = latest_capture_status(&sink);
        assert_eq!(status["phase"], "unsupported");
        assert_eq!(status["phase_reason"], "user_invalidated");
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn active_phase_preserves_no_game_window_reason() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let sink = events();
        let mut source = phase_source();
        source.window = None;
        let mut worker = fake_worker(source, true, start, sink.clone());
        install_game_phase(&mut worker, Some(GamePhase::Pregame));

        worker.cycle_at(start, 0);

        let status = latest_capture_status(&sink);
        assert_eq!(status["phase"], "unsupported");
        assert_eq!(status["phase_reason"], "no_game_window");
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn missing_window_reason_precedes_geometry_errors() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        for resolution_error in [false, true] {
            let start = Instant::now();
            let mut source = phase_source();
            source.window = None;
            if resolution_error {
                source.profile = None;
            } else {
                source.profile.as_mut().unwrap().0.width = 1;
            }
            let mut worker = fake_worker(source, true, start, events());
            install_game_phase(&mut worker, Some(GamePhase::Pregame));

            worker.cycle_at(start, 0);

            assert_eq!(worker.phase_reason(0), Some("no_game_window"));
            assert!(worker.source.grabbed_rects.is_empty());
        }
    }

    #[test]
    fn idle_risk_and_resource_ticks_continue_with_unavailable_vision() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let sink = events();
        let mut worker = fake_worker(phase_source(), true, start, sink.clone());
        install_game_phase(&mut worker, None);

        worker.cycle_at(start, 0);
        worker.cycle_at(start + Duration::from_millis(100), 100);

        assert_eq!(
            lock(&worker.risk.seen_coverage).as_slice(),
            &[Coverage::Unavailable; 2]
        );
        assert_eq!(lock(&worker.risk.seen_visible).as_slice(), &[None, None]);
        assert!(lock(&sink.0)
            .iter()
            .any(|(event, _)| event == "resource://sample"));
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn game_phase_mapping_is_one_to_one_and_snapshots_start_unknown() {
        let phases = [
            (kohbor_gsi::Phase::Draft, GamePhase::Draft),
            (kohbor_gsi::Phase::Pregame, GamePhase::Pregame),
            (kohbor_gsi::Phase::Live, GamePhase::Live),
            (kohbor_gsi::Phase::PostGame, GamePhase::PostGame),
        ];
        for (intake, capture) in phases {
            assert_eq!(GamePhase::from(intake), capture);
        }
        assert_eq!(GsiSnapshot::default().game_phase, None);
        assert_eq!(GsiSnapshot::from_snapshot(&json!({})).game_phase, None);
    }

    #[test]
    fn occluded_cache_has_stale_status_and_waits_for_an_eligible_phase() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let sink = events();
        let mut worker = fake_worker(phase_source(), true, start, sink.clone());
        assert_ne!(worker.phase_reason(0), Some(PHASE_REASON_OCCLUDED));

        worker.occlusion = Some(true);
        worker.publish_status(start, 0);
        let status = latest_capture_status(&sink);
        assert_eq!(status["phase"], "stale");
        assert_eq!(status["phase_reason"], "occluded");

        worker.game_phase = Some(GamePhase::Draft);
        worker.publish_status(start, 0);
        assert_eq!(
            latest_capture_status(&sink)["phase_reason"],
            "waiting_for_game"
        );
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn idle_phase_blocks_proposal_grabs() {
        let start = Instant::now();
        let mut worker = fake_worker(phase_source(), true, start, events());
        worker.game_phase = None;
        worker.proposal_search_rect = worker.source.profile.as_ref().map(|(rect, _)| *rect);
        worker.output = worker.source.output;

        worker.capture_proposal_frame(start, 0);

        assert!(worker.source.grabbed_rects.is_empty());
        assert_eq!(worker.proposal_frames_seen, 0);
    }

    #[test]
    fn idle_phase_rejects_candidate_admission() {
        let start = Instant::now();
        let mut worker = fake_worker(phase_source(), true, start, events());
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.generation = 1;
        worker.controller = Some(controller);
        worker.game_phase = None;

        assert!(!worker.admit_candidate(admitted_pixels(1, 0).candidate, 0));
        assert!(worker.latest_admitted.read().is_none());
    }

    #[test]
    fn frame_message_preserves_the_32_byte_header_and_appends_bgra_rows() {
        let header = [0xA5; FRAME_HEADER_LEN];
        let bgra = [1, 2, 3, 4, 5, 6, 7, 8];
        let message = frame_message(&header, &bgra);

        assert_eq!(message.len(), FRAME_HEADER_LEN + bgra.len());
        assert_eq!(&message[..FRAME_HEADER_LEN], &header);
        assert_eq!(&message[FRAME_HEADER_LEN..], &bgra);
    }

    #[test]
    fn production_header_matches_the_authoritative_little_endian_layout() {
        let mut frame = admitted_pixels(0x99AA_BBCC, 0);
        frame.candidate.width = 2;
        frame.candidate.height = 3;
        frame.candidate.stride = 8;
        frame.candidate.session_epoch = 0x1122_3344;
        frame.candidate.bgra = Arc::from(vec![0xAB; 24]);
        frame.header.session_epoch = 0x1122_3344;
        frame.header.calibration_generation = 0x5566_7788;
        let header = MvpFrameHeaderCodec
            .encode_header(&frame, 0xDDEE_FF00)
            .unwrap();
        let expected = [
            0x50, 0x41, 0x4D, 0x4B, // magic u32
            0x01, 0x00, // version u16
            0x00, 0x00, // flags u16
            0x02, 0x00, // width u16
            0x03, 0x00, // height u16
            0x08, 0x00, 0x00, 0x00, // stride u32
            0x44, 0x33, 0x22, 0x11, // session_epoch u32
            0x88, 0x77, 0x66, 0x55, // calibration_generation u32
            0xCC, 0xBB, 0xAA, 0x99, // frame_seq u32
            0x00, 0xFF, 0xEE, 0xDD, // age_ms u32
        ];
        assert_eq!(header, expected);
        let message = frame_message(&header, &frame.candidate.bgra);
        assert_eq!(message.len(), FRAME_HEADER_LEN + 24);
        let start = Instant::now();
        let mut limiter = DisplayLimiter::new(start);
        let mut sinks = vec![FakeFrameSink::default()];
        assert!(send_frame(
            &frame,
            true,
            start,
            0xDDEE_FF00,
            &MvpFrameHeaderCodec,
            &mut limiter,
            &mut sinks,
        ));
        assert_eq!(&sinks[0].messages[0][..FRAME_HEADER_LEN], &expected);
        assert_eq!(sinks[0].messages[0].len(), FRAME_HEADER_LEN + 24);
        assert_eq!(&sinks[0].messages[0][FRAME_HEADER_LEN..], &[0xAB; 24]);
    }

    #[test]
    fn display_limiter_never_sends_above_30_fps() {
        let start = Instant::now();
        let mut limiter = DisplayLimiter::new(start);
        let codec = MvpFrameHeaderCodec;
        let mut sinks = vec![FakeFrameSink::default()];
        for millisecond in 0..1000_u64 {
            let now = start + Duration::from_millis(millisecond);
            let frame = admitted_pixels(millisecond + 1, millisecond);
            send_frame(
                &frame,
                true,
                now,
                millisecond,
                &codec,
                &mut limiter,
                &mut sinks,
            );
        }

        assert_eq!(sinks[0].messages.len(), 30);
        assert_eq!(
            limiter.sent_rate.rate(start + Duration::from_secs(1)),
            Some(30)
        );
    }

    #[test]
    fn frame_sender_withholds_frames_until_crop_is_validated_and_after_invalidation() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
        worker.controller = Some(FakeCaptureAccess::unvalidated(7));
        worker.latest_admitted.replace(admitted_pixels(1, 0));
        let mut sinks = vec![FakeFrameSink::default()];

        worker.publish_frame_to(start, 0, &mut sinks);
        assert!(sinks[0].messages.is_empty());

        let controller = worker.controller.as_mut().unwrap();
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        worker.publish_frame_to(start + DISPLAY_INTERVAL, 33, &mut sinks);
        assert_eq!(sinks[0].messages.len(), 1);

        worker.config.invalidate_user();
        worker.invalidate_for_user(33);
        worker.publish_frame_to(start + DISPLAY_INTERVAL + DISPLAY_INTERVAL, 66, &mut sinks);
        assert_eq!(sinks[0].messages.len(), 1);
    }

    #[test]
    fn user_invalidation_clears_admitted_pixels_and_stays_unsupported() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        worker.controller = Some(controller);
        worker.latest_admitted.replace(admitted_pixels(1, 0));

        worker.config.invalidate_user();
        worker.invalidate_for_user(10);

        assert!(worker.user_invalidated);
        assert_eq!(worker.phase(10), "unsupported");
        assert!(worker.latest_admitted.read().is_none());
        assert!(!worker.controller.as_ref().unwrap().crop_visible());
    }

    #[test]
    fn user_invalidation_prevents_later_frame_publication() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        worker.controller = Some(controller);
        worker.latest_admitted.replace(admitted_pixels(1, 0));
        worker.config.invalidate_user();
        worker.cycle_at(start, 10);
        let mut sinks = vec![FakeFrameSink::default()];

        worker.publish_frame_to(start, 10, &mut sinks);

        assert!(sinks[0].messages.is_empty());
        assert!(worker.user_invalidated);
        assert_eq!(worker.phase(10), "unsupported");
        assert!(worker.latest_admitted.read().is_none());
    }

    #[test]
    fn timeout_refreshes_health_then_stale_and_unavailable_boundaries_apply() {
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.last_healthy_ms = Some(100);
        controller.record_cycle(2100, CycleOutcome::HealthyTimeout);

        assert_eq!(controller.phase(4100), CapturePhase::Live);
        assert_eq!(controller.phase(4101), CapturePhase::Stale);
        assert_eq!(controller.phase(7101), CapturePhase::CoverageUnavailable);
    }

    #[test]
    fn fake_frame_source_timeout_keeps_live_phase_until_stale_thresholds() {
        let start = Instant::now();
        let mut source = FakeFrameSource::supported();
        source.opened = true;
        let mut worker = fake_worker(source, true, start, events());
        worker.source_open = true;
        worker.output = Some(OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        });
        worker.profile_rect = Some(Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        });
        worker.session_epoch = Some(7);
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.last_healthy_ms = Some(100);
        worker.controller = Some(controller);

        worker.capture_one(start + Duration::from_millis(2100), 2100, None);

        let controller = worker.controller.as_ref().unwrap();
        assert_eq!(controller.phase(4100), CapturePhase::Live);
        assert_eq!(controller.phase(4101), CapturePhase::Stale);
        assert_eq!(controller.phase(7101), CapturePhase::CoverageUnavailable);
    }

    #[test]
    fn thirty_fake_structural_passes_admit_the_first_frame() {
        let start = Instant::now();
        let mut worker = calibrating_worker(start, 30, std::iter::repeat_n(true, 30));
        let gsi = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            ..GsiSnapshot::default()
        };

        for index in 0..30_u64 {
            let at = start + Duration::from_millis(index * 33);
            worker.capture_one(at, index * 33, Some(&gsi));
            if index % 3 == 0 {
                worker.analysis_tick(index * 100, Some(&gsi));
            }
        }

        assert!(worker
            .controller
            .as_ref()
            .is_some_and(CaptureAccess::crop_visible));
        assert!(worker.latest_admitted.read().is_some());
        assert_eq!(worker.analyzer.structural_calls, 30);
        assert_eq!(worker.analyzer.calls, 0);
    }

    #[test]
    fn a_structural_failure_resets_calibration_on_that_frame() {
        let start = Instant::now();
        let mut results = vec![true; 29];
        results.push(false);
        let mut worker = calibrating_worker(start, 30, results);
        let gsi = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            ..GsiSnapshot::default()
        };

        for index in 0..30_u64 {
            let at_ms = index * 33;
            worker.capture_one(start + Duration::from_millis(at_ms), at_ms, Some(&gsi));
            if index % 3 == 0 {
                worker.analysis_tick(at_ms, Some(&gsi));
            }
        }

        assert_eq!(worker.analyzer.structural_calls, 30);
        assert_eq!(worker.analyzer.calls, 0);
        assert_eq!(worker.controller.as_ref().unwrap().structural_passes, 0);
        assert!(!worker.controller.as_ref().unwrap().crop_visible());
        assert!(worker.latest_admitted.read().is_none());
    }

    #[test]
    fn unknown_team_keeps_visible_count_unknown() {
        let report = PixelReport {
            structural_ok: true,
            enemy_blobs: vec![Blob {
                x_milli: 400,
                y_milli: 600,
                area: 5,
            }],
        };
        assert_eq!(enemy_team(None), None);
        assert_eq!(visible_count(Some(&report), None, Coverage::Valid), None);
    }

    #[test]
    fn unknown_team_reaches_risk_engine_as_unknown_visibility() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        worker.controller = Some(controller);
        worker.latest_admitted.replace(admitted_pixels(1, 0));
        let visible_samples = worker.risk.seen_visible.clone();

        worker.analysis_tick(0, Some(&GsiSnapshot::default()));

        assert_eq!(&*lock(&visible_samples), &[None]);
    }

    #[test]
    fn stale_gsi_keeps_enemy_visibility_unknown() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        worker.controller = Some(controller);
        worker.latest_admitted.replace(admitted_pixels(1, 0));
        let visible_samples = worker.risk.seen_visible.clone();

        worker.analysis_tick(
            0,
            Some(&GsiSnapshot {
                team: Some("radiant".to_owned()),
                age_ms: Some(2000),
                ..GsiSnapshot::default()
            }),
        );
        worker.analysis_tick(
            100,
            Some(&GsiSnapshot {
                team: Some("radiant".to_owned()),
                age_ms: None,
                ..GsiSnapshot::default()
            }),
        );
        worker.analysis_tick(
            200,
            Some(&GsiSnapshot {
                team: Some("radiant".to_owned()),
                age_ms: Some(2001),
                ..GsiSnapshot::default()
            }),
        );

        assert_eq!(&*lock(&visible_samples), &[Some(1), None, None]);
    }

    #[test]
    fn missing_resource_inputs_serialize_as_null() {
        let sample = resource_payload(None, None, None, None);

        for field in [
            "working_set_bytes",
            "cpu_percent",
            "gpu_local_bytes",
            "gpu_group_bytes",
            "gpu_util",
            "capture_fps",
            "frame_age_ms",
        ] {
            assert!(sample[field].is_null(), "{field} must remain unknown");
        }
    }

    #[test]
    fn unsupported_output_still_emits_resource_samples() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut source = FakeFrameSource::supported();
        source.profile = None;
        source.opened = true;
        let captured_events = events();
        let event_records = captured_events.0.clone();
        let mut worker = fake_worker(source, true, start, captured_events);
        worker.source_open = true;
        worker.refresh_capture_profile(start, 0, None);
        assert_eq!(worker.phase(0), "unsupported");
        let mut sinks = vec![FakeFrameSink::default()];
        worker.publish_frame_to(start + STATUS_INTERVAL, 500, &mut sinks);
        assert!(sinks[0].messages.is_empty());
        worker.publish_status(start + STATUS_INTERVAL, STATUS_INTERVAL.as_millis() as u64);
        worker.publish_resource(start + RESOURCE_INTERVAL, 1000);

        let records = lock(&event_records);
        let status = records
            .iter()
            .find(|(event, _)| event == "capture://status")
            .map(|(_, payload)| payload)
            .expect("unsupported capture still publishes status");
        assert_eq!(status["phase"], "unsupported");
        let resource = records
            .iter()
            .find(|(event, _)| event == "resource://sample")
            .map(|(_, payload)| payload)
            .expect("unsupported capture still publishes resource state");
        assert!(resource["working_set_bytes"].is_null());
        assert!(resource["cpu_percent"].is_null());
    }

    #[test]
    fn disabled_capture_stays_unsupported_without_opening_the_source() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let captured_events = events();
        let event_records = captured_events.0.clone();
        let mut worker = fake_worker(FakeFrameSource::supported(), false, start, captured_events);

        worker.cycle_at(start, 0);

        assert_eq!(worker.phase(0), "unsupported");
        assert!(!worker.source_open);
        assert!(!worker.source.opened);
        let records = lock(&event_records);
        assert!(records.iter().any(|(event, _)| event == "capture://status"));
        assert!(records
            .iter()
            .any(|(event, _)| event == "resource://sample"));
    }

    #[test]
    fn risk_state_is_emitted_on_change_and_each_second_while_unsupported() {
        let start = Instant::now();
        let captured_events = events();
        let event_records = captured_events.0.clone();
        let mut worker = fake_worker(FakeFrameSource::supported(), false, start, captured_events);

        worker.analysis_tick(0, Some(&GsiSnapshot::default()));
        worker.analysis_tick(
            100,
            Some(&GsiSnapshot {
                alive: Some(true),
                age_ms: Some(0),
                in_match: true,
                ..GsiSnapshot::default()
            }),
        );
        worker.analysis_tick(
            200,
            Some(&GsiSnapshot {
                alive: Some(true),
                age_ms: Some(0),
                ..GsiSnapshot::default()
            }),
        );
        worker.analysis_tick(
            1099,
            Some(&GsiSnapshot {
                alive: Some(true),
                age_ms: Some(0),
                ..GsiSnapshot::default()
            }),
        );
        worker.analysis_tick(
            1100,
            Some(&GsiSnapshot {
                alive: Some(true),
                age_ms: Some(0),
                in_match: true,
                ..GsiSnapshot::default()
            }),
        );

        let records = lock(&event_records);
        let risk_records = records
            .iter()
            .filter(|(event, _)| event == "risk://state")
            .collect::<Vec<_>>();
        assert_eq!(risk_records.len(), 3);
        assert_eq!(risk_records[1].1["meter"], 1);
        assert_eq!(risk_records[1].1["sources"], json!(["gsi"]));
        assert_eq!(risk_records[1].1["gsi_source"], true);
        assert_eq!(risk_records[1].1["vision_source"], false);
    }

    fn golden_risk_output(case: &Value) -> RiskOutput {
        let output = &case["output"];
        let event = |name: &str| match name {
            "enemy_missing" => RiskEvent::EnemyMissing,
            "risk_alert" => RiskEvent::RiskAlert,
            "risk_revision" => RiskEvent::RiskRevision,
            "risk_unavailable" => RiskEvent::RiskUnavailable,
            other => panic!("unknown golden event {other}"),
        };
        RiskOutput {
            meter: output["meter"]
                .as_u64()
                .map_or(Meter::Unknown, |level| Meter::Level(level as u8)),
            gsi_source: output["gsi_source"].as_bool().unwrap(),
            vision_source: output["vision_source"].as_bool().unwrap(),
            visible: output["visible"].as_u64().map(|v| v as u8),
            baseline: output["baseline"].as_u64().map(|v| v as u8),
            events: output["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|name| event(name.as_str().unwrap()))
                .collect(),
        }
    }

    /// Regression (fix/risk-hud-unavailable): the host emitted `meter: "unknown"` and
    /// only a `sources` array, which the webview's parseRiskState rejects, so the HUD
    /// pill read "Data not ready" for whole matches. The same golden file is parsed
    /// by apps/desktop/tests/live.test.ts.
    #[test]
    fn risk_payload_matches_the_golden_shape_the_webview_parses() {
        let golden: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/risk-state-payloads.json"
        ))
        .unwrap();
        let cases = golden["cases"].as_array().unwrap();
        assert!(cases.len() >= 5);
        for case in cases {
            assert_eq!(
                risk_payload(&golden_risk_output(case)),
                case["payload"],
                "{}",
                case["name"]
            );
        }
    }

    #[test]
    fn risk_source_state_names_the_reason_a_source_is_unknown() {
        let unknown = RiskOutput {
            meter: Meter::Unknown,
            gsi_source: false,
            vision_source: false,
            visible: None,
            baseline: None,
            events: Vec::new(),
        };
        let fresh = GsiSnapshot {
            alive: Some(true),
            age_ms: Some(0),
            in_match: true,
            ..GsiSnapshot::default()
        };
        let state = |gsi: Option<&GsiSnapshot>| {
            risk_source_state(
                &unknown,
                Coverage::Unavailable,
                gsi,
                Some("coverage_unavailable"),
            )
        };
        assert_eq!(state(None).gsi_reason, Some("gsi_absent"));
        let mut s = fresh.clone();
        s.alive = None;
        assert_eq!(state(Some(&s)).gsi_reason, Some("alive_unknown"));
        let mut s = fresh.clone();
        s.age_ms = None;
        assert_eq!(state(Some(&s)).gsi_reason, Some("age_unknown"));
        let mut s = fresh.clone();
        s.in_match = false;
        assert_eq!(state(Some(&s)).gsi_reason, Some("not_in_match"));
        let mut s = fresh.clone();
        s.age_ms = Some(kohbor_risk::rules::GSI_STALE_MS + 1);
        assert_eq!(state(Some(&s)).gsi_reason, Some("gsi_stale"));
        let blind = state(Some(&fresh));
        assert_eq!(blind.coverage, "unavailable");
        assert_eq!(blind.vision_reason, Some("coverage_unavailable"));
        assert_eq!(blind.meter_reason, Some("gsi_source_false"));

        let gsi_no_hp = RiskOutput {
            gsi_source: true,
            ..unknown.clone()
        };
        let state = risk_source_state(&gsi_no_hp, Coverage::Valid, Some(&fresh), None);
        assert_eq!(state.gsi_reason, None);
        assert_eq!(state.vision_reason, Some("count_unavailable"));
        assert_eq!(state.meter_reason, Some("no_hp_and_no_signal"));

        let known = RiskOutput {
            meter: Meter::Level(0),
            gsi_source: true,
            vision_source: true,
            visible: Some(4),
            baseline: Some(4),
            events: Vec::new(),
        };
        let state = risk_source_state(&known, Coverage::Valid, Some(&fresh), None);
        assert_eq!(
            (
                state.gsi_reason,
                state.vision_reason,
                state.meter_reason,
                state.meter
            ),
            (None, None, None, Some(0))
        );
    }

    #[test]
    fn each_risk_event_occurrence_gets_one_line_with_clock_and_meter() {
        let output = RiskOutput {
            meter: Meter::Level(2),
            gsi_source: true,
            vision_source: true,
            visible: Some(2),
            baseline: Some(4),
            events: vec![
                RiskEvent::EnemyMissing,
                RiskEvent::RiskAlert,
                RiskEvent::RiskRevision,
                RiskEvent::RiskUnavailable,
            ],
        };
        let gsi = GsiSnapshot {
            game_clock_s: Some(754),
            age_ms: Some(120),
            ..GsiSnapshot::default()
        };
        let lines = risk_event_lines(&output, Some(&gsi));
        assert_eq!(
            lines.iter().map(|line| line.event).collect::<Vec<_>>(),
            [
                "enemy_missing",
                "risk_alert",
                "risk_revision",
                "risk_unavailable"
            ]
        );
        for line in &lines {
            assert_eq!(
                line,
                &RiskEventLine {
                    event: line.event,
                    meter: Some(2),
                    game_clock_s: Some(754),
                    gsi_age_ms: Some(120),
                    visible: Some(2),
                    baseline: Some(4),
                }
            );
        }
        // The names match the `risk://state` payload the webview reads.
        assert_eq!(
            risk_payload(&output)["events"],
            json!([
                "enemy_missing",
                "risk_alert",
                "risk_revision",
                "risk_unavailable"
            ])
        );

        // Unknown stays unknown: no meter, no GSI, no clock, never 0.
        let unknown = RiskOutput {
            meter: Meter::Unknown,
            visible: None,
            baseline: None,
            events: vec![RiskEvent::RiskUnavailable],
            ..output.clone()
        };
        assert_eq!(
            risk_event_lines(&unknown, None),
            [RiskEventLine {
                event: "risk_unavailable",
                meter: None,
                game_clock_s: None,
                gsi_age_ms: None,
                visible: None,
                baseline: None,
            }]
        );

        // No event, no line; one line per event otherwise.
        let quiet = RiskOutput {
            events: Vec::new(),
            ..output.clone()
        };
        assert_eq!(log_risk_events(&quiet, Some(&gsi)), 0);
        assert_eq!(log_risk_events(&output, Some(&gsi)), 4);
    }

    #[test]
    fn snapshot_game_clock_is_read_and_negative_before_the_horn() {
        let clock = |value: Value| {
            GsiSnapshot::from_snapshot(
                &json!({"map": {"clock_time": {"value": value, "availability": "fresh"}}}),
            )
            .game_clock_s
        };
        assert_eq!(clock(json!(754)), Some(754));
        assert_eq!(clock(json!(-75)), Some(-75));
        assert_eq!(clock(Value::Null), None);
        assert_eq!(
            GsiSnapshot::from_snapshot(&json!({"map": null})).game_clock_s,
            None
        );
    }

    #[test]
    fn risk_sources_are_logged_on_change_only() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
        let known = RiskOutput {
            meter: Meter::Level(0),
            gsi_source: true,
            vision_source: true,
            visible: Some(4),
            baseline: Some(4),
            events: Vec::new(),
        };
        let state = risk_source_state(&known, Coverage::Valid, None, None);
        assert!(worker.log_risk_sources(state.clone()));
        assert!(!worker.log_risk_sources(state.clone()));
        assert!(!worker.log_risk_sources(state));
        let blind = RiskOutput {
            meter: Meter::Unknown,
            vision_source: false,
            visible: None,
            baseline: None,
            ..known
        };
        let state = risk_source_state(&blind, Coverage::Stale, None, Some("coverage_stale"));
        assert!(worker.log_risk_sources(state.clone()));
        assert!(!worker.log_risk_sources(state));
    }

    #[test]
    fn gsi_events_are_passed_once_per_key_without_refreshing_duplicates() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
        let gsi_event_batches = worker.risk.seen_gsi_events.clone();
        let original = GsiSnapshot {
            recent_events: vec![
                GsiEvent {
                    id: "health_low",
                    at_ms: 90,
                },
                GsiEvent {
                    id: "health_danger",
                    at_ms: 95,
                },
            ],
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };

        worker.analysis_tick(100, Some(&original));
        worker.analysis_tick(4000, Some(&original));
        let with_new_occurrence = GsiSnapshot {
            recent_events: vec![
                GsiEvent {
                    id: "health_low",
                    at_ms: 90,
                },
                GsiEvent {
                    id: "health_danger",
                    at_ms: 95,
                },
                GsiEvent {
                    id: "health_low",
                    at_ms: 3990,
                },
            ],
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.analysis_tick(4000, Some(&with_new_occurrence));

        assert_eq!(
            &*lock(&gsi_event_batches),
            &[
                vec!["health_low", "health_danger"],
                vec![],
                vec!["health_low"],
            ]
        );
    }

    #[test]
    fn stale_gsi_does_not_consume_events_and_a_new_epoch_readmits_a_key() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
        let batches = worker.risk.seen_gsi_events.clone();
        let event = GsiEvent {
            id: "health_low",
            at_ms: 90,
        };
        let stale = GsiSnapshot {
            recent_events: vec![event],
            age_ms: Some(2001),
            session_epoch: Some(1),
            ..GsiSnapshot::default()
        };
        let fresh = GsiSnapshot {
            age_ms: Some(0),
            ..stale.clone()
        };
        let next_match = GsiSnapshot {
            session_epoch: Some(2),
            ..fresh.clone()
        };

        worker.analysis_tick(100, Some(&stale));
        worker.analysis_tick(200, Some(&fresh));
        worker.analysis_tick(300, Some(&fresh));
        worker.analysis_tick(400, Some(&next_match));

        assert_eq!(
            &*lock(&batches),
            &[vec![], vec!["health_low"], vec![], vec!["health_low"]]
        );
    }

    #[test]
    fn frame_subscribers_are_capped() {
        assert_eq!(MAX_FRAME_SUBSCRIBERS, 8);
    }

    #[test]
    fn gsi_event_dedupe_set_is_bounded() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
        let recent_events = (700..1000)
            .map(|at_ms| GsiEvent {
                id: "health_low",
                at_ms,
            })
            .collect();
        let snapshot = GsiSnapshot {
            recent_events,
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };

        worker.analysis_tick(1000, Some(&snapshot));

        assert_eq!(worker.seen_gsi_event_keys.len(), MAX_SEEN_GSI_EVENT_KEYS);
    }

    #[test]
    fn only_supported_health_events_are_passed_to_risk() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
        let gsi_event_batches = worker.risk.seen_gsi_events.clone();
        let snapshot = GsiSnapshot {
            recent_events: vec![
                GsiEvent {
                    id: "health_low",
                    at_ms: 100,
                },
                GsiEvent {
                    id: "health_danger",
                    at_ms: 200,
                },
                GsiEvent {
                    id: "other",
                    at_ms: 300,
                },
            ],
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };

        worker.analysis_tick(500, Some(&snapshot));

        assert_eq!(
            &*lock(&gsi_event_batches),
            &[vec!["health_low", "health_danger"]]
        );
    }

    #[test]
    fn open_success_does_not_reset_retry_until_a_frame_grab_succeeds() {
        let start = Instant::now();
        let mut source = FakeFrameSource::supported();
        source.queue_frame(1);
        let mut worker = fake_worker(source, true, start, events());
        worker.retry.next = Some(Duration::from_secs(2));

        worker.ensure_source(start);

        assert_eq!(worker.retry.next, Some(Duration::from_secs(2)));
        worker.profile_rect = Some(Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        });
        worker.session_epoch = Some(7);
        worker.retry.next = Some(Duration::from_secs(4));
        worker.capture_one(start, 0, None);
        assert_eq!(worker.retry.next, None);
    }

    #[test]
    fn capture_loop_reuses_the_bgra_grab_buffer() {
        let start = Instant::now();
        let mut source = FakeFrameSource::supported();
        source.queue_frame(1);
        source.queue_frame(2);
        let mut worker = fake_worker(source, true, start, events());
        worker.ensure_source(start);
        worker.profile_rect = Some(Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        });
        worker.session_epoch = Some(7);

        worker.capture_one(start, 0, None);
        worker.capture_one(start + Duration::from_millis(33), 33, None);

        assert_eq!(worker.source.grab_buffer_addresses.len(), 2);
        assert_eq!(worker.source.grab_buffer_capacities_on_entry[0], 0);
        assert!(worker.source.grab_buffer_capacities_on_entry[1] >= 4);
        assert_eq!(
            worker.source.grab_buffer_addresses[0],
            worker.source.grab_buffer_addresses[1]
        );
    }

    #[test]
    fn dead_frame_subscribers_are_removed() {
        let mut subscribers = vec![
            FakeFrameSink {
                messages: Vec::new(),
                fail: true,
            },
            FakeFrameSink::default(),
        ];

        assert!(broadcast_frame(&mut subscribers, &[1, 2, 3]));
        assert_eq!(subscribers.len(), 1);
        assert_eq!(subscribers[0].messages, [vec![1, 2, 3]]);
    }

    #[test]
    fn retry_backoff_doubles_and_caps_at_five_seconds() {
        let mut backoff = RetryBackoff::default();
        let delays = (0..6).map(|_| backoff.delay()).collect::<Vec<_>>();

        assert_eq!(
            delays,
            [
                Duration::from_millis(500),
                Duration::from_secs(1),
                Duration::from_secs(2),
                Duration::from_secs(4),
                Duration::from_secs(5),
                Duration::from_secs(5),
            ]
        );
        backoff.reset();
        assert_eq!(backoff.delay(), Duration::from_millis(500));
    }

    #[test]
    fn capture_config_defaults_keep_unknown_geometry_and_proposal_unknown() {
        let config = CaptureConfig::default();
        assert_eq!(config.schema_version, 1);
        assert_eq!(config.crop, CropOffsets::default());
        assert_eq!(config.display_fps, 30);
        assert!(!config.paused);
        assert!(config.profile_rect.is_none());
        assert!(config.effective_rect.is_none());
        assert!(config.proposal.is_none());
        assert_eq!(config.proposal_status, ProposalStatus::None);
        assert!(!config.crop_confirmed);
    }

    #[test]
    fn crop_offset_limits_are_inclusive_and_reject_outside_values() {
        assert!(validate_crop_offsets(CropOffsets {
            dx: 200,
            dy: -200,
            dw: 200,
            dh: -200,
        }));
        assert!(!validate_crop_offsets(CropOffsets {
            dx: 201,
            ..CropOffsets::default()
        }));
        assert!(!validate_crop_offsets(CropOffsets {
            dh: -201,
            ..CropOffsets::default()
        }));
    }

    #[test]
    fn display_fps_accepts_only_the_three_contract_values() {
        assert_eq!(display_interval(10), Some(Duration::from_millis(100)));
        assert_eq!(display_interval(15), Some(Duration::from_nanos(66_666_667)));
        assert_eq!(display_interval(30), Some(Duration::from_nanos(33_333_334)));
        assert_eq!(display_interval(0), None);
        assert_eq!(display_interval(60), None);
    }

    #[test]
    fn effective_crop_applies_offsets_to_profile_rect() {
        let profile = Rect {
            x: 0,
            y: 800,
            width: 280,
            height: 280,
        };
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        assert_eq!(
            effective_rect(
                profile,
                CropOffsets {
                    dx: 0,
                    dy: -1,
                    dw: -4,
                    dh: -4,
                },
                output,
            ),
            Some(Rect {
                x: 0,
                y: 799,
                width: 276,
                height: 276,
            })
        );
    }

    #[test]
    fn effective_crop_rejects_small_large_and_out_of_output_rectangles() {
        let profile = Rect {
            x: 1800,
            y: 900,
            width: 292,
            height: 292,
        };
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        assert_eq!(
            effective_rect(
                profile,
                CropOffsets {
                    dw: -229,
                    dh: -229,
                    ..CropOffsets::default()
                },
                output
            ),
            None
        );
        assert_eq!(
            effective_rect(
                profile,
                CropOffsets {
                    dw: 109,
                    dh: 109,
                    ..CropOffsets::default()
                },
                output
            ),
            None
        );
        assert_eq!(
            effective_rect(profile, CropOffsets::default(), output),
            None
        );
    }

    #[test]
    fn effective_crop_accepts_square_boundary_sizes_with_one_pixel_tolerance() {
        let profile = Rect {
            x: 100,
            y: 100,
            width: 200,
            height: 200,
        };
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        assert_eq!(
            effective_rect(
                profile,
                CropOffsets {
                    dw: -136,
                    dh: -135,
                    ..CropOffsets::default()
                },
                output,
            ),
            Some(Rect {
                x: 100,
                y: 100,
                width: 64,
                height: 65,
            })
        );
        assert_eq!(
            effective_rect(
                profile,
                CropOffsets {
                    dw: 200,
                    dh: 199,
                    ..CropOffsets::default()
                },
                output,
            ),
            Some(Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 399,
            })
        );
    }

    #[test]
    fn config_patch_parser_rejects_null_unknown_and_wrongly_typed_fields() {
        for patch in [
            json!([]),
            json!({"paused": null}),
            json!({"display_fps": "15"}),
            json!({"crop": {"dx": 0, "dy": 0, "dw": 0, "dh": 0, "extra": 1}}),
            json!({"unknown": true}),
        ] {
            assert_eq!(
                parse_config_patch(patch),
                Err(CAPTURE_CONFIG_INVALID.to_owned())
            );
        }
        assert_eq!(
            parse_config_patch(json!({})),
            Ok(CaptureConfigPatch::default())
        );
    }

    #[test]
    fn config_store_round_trip_persists_only_user_settings() {
        let dir = test_config_dir("round-trip");
        let store = CaptureConfigStore::open(dir.clone());
        let configured = store
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dy: 12,
                    dw: -12,
                    dh: -12,
                    ..CropOffsets::default()
                }),
                display_fps: Some(30),
                paused: Some(true),
            })
            .unwrap();
        store.set_proposal(
            Some(Rect {
                x: 4,
                y: 5,
                width: 280,
                height: 280,
            }),
            ProposalStatus::Found,
        );

        let loaded = CaptureConfigStore::open(dir.clone()).get();
        assert_eq!(loaded.crop, configured.crop);
        assert_eq!(loaded.display_fps, 30);
        assert!(!loaded.paused);
        assert!(loaded.proposal.is_none());
        assert_eq!(loaded.proposal_status, ProposalStatus::None);
        assert!(!loaded.crop_confirmed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_config_is_ignored_without_rewriting_the_file() {
        let dir = test_config_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(CAPTURE_CONFIG_FILE);
        std::fs::write(&path, b"not json").unwrap();
        let loaded = CaptureConfigStore::open(dir.clone()).get();
        assert_eq!(loaded, CaptureConfig::default());
        assert_eq!(std::fs::read(&path).unwrap(), b"not json");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unsupported_config_schema_is_ignored_without_rewriting_the_file() {
        let dir = test_config_dir("unsupported-schema");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(CAPTURE_CONFIG_FILE);
        let bytes = br#"{"schema_version":2,"display_fps":30}"#;
        std::fs::write(&path, bytes).unwrap();
        let loaded = CaptureConfigStore::open(dir.clone()).get();
        assert_eq!(loaded, CaptureConfig::default());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn config_store_rejects_invalid_fps_without_persisting_it() {
        let dir = test_config_dir("invalid-fps");
        let store = CaptureConfigStore::open(dir.clone());
        assert_eq!(
            store.set(CaptureConfigPatch {
                display_fps: Some(60),
                ..CaptureConfigPatch::default()
            }),
            Err(CAPTURE_CONFIG_INVALID.to_owned())
        );
        assert!(!dir.join(CAPTURE_CONFIG_FILE).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn config_store_bounds_the_effective_size_before_the_output_is_known() {
        let dir = test_config_dir("bounds-unknown-output");
        let store = CaptureConfigStore::open(dir.clone());
        for (dw, dh) in [(200, 200), (-217, -217), (-217, -216)] {
            assert_eq!(
                store.set(CaptureConfigPatch {
                    crop: Some(CropOffsets {
                        dx: 0,
                        dy: 0,
                        dw,
                        dh
                    }),
                    ..CaptureConfigPatch::default()
                }),
                Err(CAPTURE_CONFIG_INVALID.to_owned()),
                "dw={dw} dh={dh}"
            );
        }
        assert!(!dir.join(CAPTURE_CONFIG_FILE).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn config_store_empty_patch_does_not_overwrite_an_ignored_file() {
        let dir = test_config_dir("empty-patch");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(CAPTURE_CONFIG_FILE), b"not json").unwrap();
        let store = CaptureConfigStore::open(dir.clone());
        assert!(store.set(CaptureConfigPatch::default()).is_ok());
        assert_eq!(
            std::fs::read(dir.join(CAPTURE_CONFIG_FILE)).unwrap(),
            b"not json"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn config_store_clears_crop_confirmation_when_crop_changes() {
        let dir = test_config_dir("confirmation-reset");
        let store = CaptureConfigStore::open(dir.clone());
        store.confirm_crop().unwrap();
        let changed = store
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dy: 1,
                    ..CropOffsets::default()
                }),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        assert!(!changed.crop_confirmed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn config_snapshot_returns_settings_and_revision_under_one_state_lock() {
        let dir = test_config_dir("snapshot");
        let store = CaptureConfigStore::open(dir.clone());
        let (_, initial_revision, _, _) = store.snapshot();
        let changed = store
            .set(CaptureConfigPatch {
                display_fps: Some(15),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        let (snapshot, revision, _, _) = store.snapshot();
        assert_eq!(snapshot, changed);
        assert_eq!(snapshot.display_fps, 15);
        assert_eq!(revision, initial_revision + 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn next_deadline_keeps_the_previous_phase_without_drift() {
        let start = Instant::now();
        let period = Duration::from_nanos(33_333_334);
        assert_eq!(
            next_deadline(start, start + Duration::from_millis(30), period),
            start + period
        );
    }

    #[test]
    fn next_deadline_skips_expired_slots_to_the_first_future_tick() {
        let start = Instant::now();
        let period = Duration::from_millis(10);
        assert_eq!(
            next_deadline(start, start + Duration::from_millis(35), period),
            start + Duration::from_millis(40)
        );
    }

    #[test]
    fn display_limiter_accepts_ninety_percent_of_the_selected_interval() {
        let start = Instant::now();
        let interval = Duration::from_millis(100);
        assert!(!display_ready(
            Some(start),
            start + Duration::from_millis(89),
            interval
        ));
        assert!(display_ready(
            Some(start),
            start + Duration::from_millis(90),
            interval
        ));
    }

    #[test]
    fn duration_window_reports_only_observed_samples_in_the_last_second() {
        let start = Instant::now();
        let mut window = DurationWindow::default();
        assert_eq!(window.mean_ms(start), None);
        window.record(start, Duration::from_millis(3));
        window.record(start + Duration::from_millis(300), Duration::from_millis(7));
        assert_eq!(
            window.mean_ms(start + Duration::from_millis(500)),
            Some(5.0)
        );
        assert_eq!(window.mean_ms(start + Duration::from_secs(2)), None);
    }

    #[test]
    fn crop_override_is_used_for_grab_analysis_and_transport_dimensions() {
        let start = Instant::now();
        let base = Rect {
            x: 100,
            y: 200,
            width: 100,
            height: 100,
        };
        let mut worker = worker_with_profile(start, base);
        worker
            .config
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dx: 20,
                    dy: 30,
                    dw: -10,
                    dh: -10,
                }),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        let gsi = GsiSnapshot {
            session_epoch: Some(7),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.refresh_capture_profile(start, 0, Some(&gsi));
        let effective = Rect {
            x: 120,
            y: 230,
            width: 90,
            height: 90,
        };
        for sequence in 1..=STRUCTURAL_PASS_FRAMES {
            worker
                .source
                .queue_sized_frame(effective.width, effective.height, u64::from(sequence));
            let elapsed_ms = u64::from(sequence) * 33;
            worker.capture_one(
                start + Duration::from_millis(elapsed_ms),
                elapsed_ms,
                Some(&gsi),
            );
        }

        assert_eq!(
            worker.source.grabbed_rects.len(),
            STRUCTURAL_PASS_FRAMES as usize
        );
        assert!(worker
            .source
            .grabbed_rects
            .iter()
            .all(|rect| *rect == effective));
        assert_eq!(
            worker.analyzer.structural_input_sizes.last(),
            Some(&(90, 90, 360))
        );
        assert_eq!(worker.analyzer.calls, 0);
        worker.analysis_tick(1000, Some(&gsi));
        assert_eq!(worker.analyzer.input_sizes.last(), Some(&(90, 90, 360)));
        let admitted = worker
            .latest_admitted
            .read()
            .expect("validated crop admitted");
        let header = worker
            .header_codec
            .encode_header(&admitted, 0)
            .expect("effective dimensions fit transport header");
        assert_eq!(u16::from_le_bytes([header[8], header[9]]), 90);
        assert_eq!(u16::from_le_bytes([header[10], header[11]]), 90);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn changing_crop_starts_a_new_generation_and_withholds_frames_until_validation() {
        let start = Instant::now();
        let profile = Rect {
            x: 100,
            y: 100,
            width: 64,
            height: 64,
        };
        let mut worker = worker_with_profile(start, profile);
        let gsi = GsiSnapshot {
            session_epoch: Some(7),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        for sequence in 1..=STRUCTURAL_PASS_FRAMES {
            worker.source.queue_sized_frame(64, 64, u64::from(sequence));
            let elapsed_ms = u64::from(sequence) * 33;
            worker.capture_one(
                start + Duration::from_millis(elapsed_ms),
                elapsed_ms,
                Some(&gsi),
            );
        }
        let old_generation = worker.controller.as_ref().unwrap().generation().unwrap();
        assert!(worker.latest_admitted.read().is_some());

        worker
            .config
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dx: 10,
                    ..CropOffsets::default()
                }),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        worker.refresh_capture_profile(start + Duration::from_secs(2), 2000, Some(&gsi));
        let new_generation = worker.controller.as_ref().unwrap().generation().unwrap();
        assert!(new_generation > old_generation);
        assert!(worker.latest_admitted.read().is_none());
        for sequence in 1..STRUCTURAL_PASS_FRAMES {
            worker
                .source
                .queue_sized_frame(64, 64, u64::from(sequence + 30));
            let elapsed_ms = 2000 + u64::from(sequence) * 33;
            worker.capture_one(
                start + Duration::from_millis(elapsed_ms),
                elapsed_ms,
                Some(&gsi),
            );
        }
        assert!(!worker.controller.as_ref().unwrap().crop_visible());
        assert!(worker.latest_admitted.read().is_none());

        worker.source.queue_sized_frame(64, 64, 100);
        worker.capture_one(start + Duration::from_millis(3000), 3000, Some(&gsi));

        assert!(worker.controller.as_ref().unwrap().crop_visible());
        assert!(worker.latest_admitted.read().is_some());
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn one_bad_structural_frame_does_not_reset_live_crop_or_confirm_streak() {
        let start = Instant::now();
        let rect = Rect {
            x: 20,
            y: 30,
            width: 64,
            height: 64,
        };
        let mut worker = worker_with_profile(start, rect);
        let controller = worker.controller.as_mut().unwrap();
        controller.validated = true;
        controller.generation = 3;
        controller.last_healthy_ms = Some(0);
        worker.consecutive_passes = STRUCTURAL_PASS_FRAMES;
        worker.analyzer.structural_results = (0..30).map(|index| index != 14).collect();
        for sequence in 1_u64..=30 {
            worker.source.queue_sized_frame(64, 64, sequence);
            let elapsed_ms = sequence * 33;
            worker.capture_one(start + Duration::from_millis(elapsed_ms), elapsed_ms, None);
        }

        assert!(worker.controller.as_ref().unwrap().crop_visible());
        assert_eq!(worker.consecutive_passes, STRUCTURAL_PASS_FRAMES);
        assert_eq!(worker.phase(990), "live");
        assert_eq!(worker.controller.as_ref().unwrap().structural_failures, 0);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn sixty_one_bad_structural_frames_invalidate_the_live_crop() {
        let start = Instant::now();
        let rect = Rect {
            x: 20,
            y: 30,
            width: 64,
            height: 64,
        };
        let mut worker = worker_with_profile(start, rect);
        let controller = worker.controller.as_mut().unwrap();
        controller.validated = true;
        controller.generation = 3;
        controller.last_healthy_ms = Some(0);
        worker.analyzer.structural_results = std::iter::repeat_n(false, 61).collect();
        for sequence in 1_u64..=61 {
            worker.source.queue_sized_frame(64, 64, sequence);
            let elapsed_ms = sequence * 33;
            worker.capture_one(start + Duration::from_millis(elapsed_ms), elapsed_ms, None);
        }

        assert_eq!(STRUCTURAL_FAIL_FRAMES, 60);
        assert!(!worker.controller.as_ref().unwrap().crop_visible());
        assert!(worker.latest_admitted.read().is_none());
        assert_eq!(worker.phase(2013), "lost");
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn access_lost_recovery_stays_unavailable_until_thirty_passes() {
        let start = Instant::now();
        let rect = Rect {
            x: 20,
            y: 30,
            width: 64,
            height: 64,
        };
        let mut worker = worker_with_profile(start, rect);
        let controller = worker.controller.as_mut().unwrap();
        controller.validated = true;
        controller.generation = 3;
        controller.last_healthy_ms = Some(0);
        worker
            .source
            .grabs
            .push_back((Grab::AccessLost, Vec::new()));
        worker.capture_one(start, 10, None);
        assert_eq!(worker.phase_reason(10), Some("access_lost"));
        assert!(!worker.source_open);

        let reopened_at = start + Duration::from_millis(500);
        worker.ensure_source(reopened_at);
        let gsi = GsiSnapshot {
            session_epoch: Some(7),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.refresh_capture_profile(reopened_at, 500, Some(&gsi));
        for sequence in 1..STRUCTURAL_PASS_FRAMES {
            worker.source.queue_sized_frame(64, 64, u64::from(sequence));
            let elapsed_ms = 500 + u64::from(sequence) * 33;
            worker.capture_one(
                start + Duration::from_millis(elapsed_ms),
                elapsed_ms,
                Some(&gsi),
            );
        }
        assert!(!worker.controller.as_ref().unwrap().crop_visible());
        assert!(worker.latest_admitted.read().is_none());

        worker.source.queue_sized_frame(64, 64, 100);
        worker.capture_one(start + Duration::from_millis(1600), 1600, Some(&gsi));
        assert!(worker.controller.as_ref().unwrap().crop_visible());
        assert!(worker.latest_admitted.read().is_some());
        assert_eq!(worker.phase(1600), "live");
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn missing_game_window_recovers_to_calibrating_when_it_returns() {
        let start = Instant::now();
        let rect = Rect {
            x: 20,
            y: 30,
            width: 64,
            height: 64,
        };
        let mut worker = worker_with_profile(start, rect);
        worker.source.window = None;
        let gsi = GsiSnapshot {
            session_epoch: Some(7),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.refresh_capture_profile(start + Duration::from_millis(10), 10, Some(&gsi));
        assert_eq!(worker.phase(10), "unsupported");
        assert_eq!(worker.phase_reason(10), Some("no_game_window"));

        worker.source.window = Some(Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        });
        worker.refresh_capture_profile(start + Duration::from_millis(20), 20, Some(&gsi));

        assert_eq!(worker.phase(20), "calibrating");
        assert_eq!(worker.phase_reason(20), Some("calibrating"));
        assert!(!worker.controller.as_ref().unwrap().crop_visible());
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn open_errors_back_off_and_a_good_frame_resets_the_next_failure_delay() {
        let start = Instant::now();
        let mut source = FakeFrameSource::supported();
        source.profile = Some((
            Rect {
                x: 20,
                y: 30,
                width: 64,
                height: 64,
            },
            "fake-profile".to_owned(),
        ));
        source.open_error = Some(OpenError::Os("fake open error".to_owned()));
        let mut worker = fake_worker(source, true, start, events());
        worker.ensure_source(start);
        assert_eq!(worker.next_open_at, start + Duration::from_millis(500));
        worker.ensure_source(start + Duration::from_millis(499));
        assert_eq!(worker.source.open_calls, 1);
        worker.ensure_source(start + Duration::from_millis(500));
        assert_eq!(worker.next_open_at, start + Duration::from_millis(1500));
        assert_eq!(worker.retry.next, Some(Duration::from_secs(2)));

        worker.source.open_error = None;
        let reopened_at = start + Duration::from_millis(1500);
        worker.ensure_source(reopened_at);
        let gsi = GsiSnapshot {
            session_epoch: Some(7),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.refresh_capture_profile(reopened_at, 1500, Some(&gsi));
        worker.source.queue_sized_frame(64, 64, 1);
        worker.capture_one(reopened_at, 1500, Some(&gsi));
        assert_eq!(worker.retry.next, None);

        worker
            .source
            .grabs
            .push_back((Grab::AccessLost, Vec::new()));
        worker.capture_one(reopened_at + Duration::from_millis(10), 1510, Some(&gsi));
        assert_eq!(
            worker.next_open_at,
            reopened_at + Duration::from_millis(510)
        );
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn crop_proposal_uses_highest_confidence_above_threshold_without_applying_it() {
        let start = Instant::now();
        let profile = Rect {
            x: 100,
            y: 200,
            width: 64,
            height: 64,
        };
        let mut worker = worker_with_profile(start, profile);
        let old_crop = worker.config.get().crop;
        worker.config.request_proposal();
        worker.start_proposal_if_requested();
        let search = Rect {
            x: 52,
            y: 152,
            width: 160,
            height: 160,
        };
        let proposals = Arc::new(Mutex::new(VecDeque::from([
            Some(FrameProposal {
                x: 5,
                y: 10,
                width: 64,
                height: 64,
                confidence_milli: 650,
            }),
            Some(FrameProposal {
                x: 10,
                y: 20,
                width: 70,
                height: 64,
                confidence_milli: 850,
            }),
            Some(FrameProposal {
                x: 1,
                y: 1,
                width: 64,
                height: 64,
                confidence_milli: 600,
            }),
            Some(FrameProposal {
                x: 20,
                y: 20,
                width: 64,
                height: 64,
                confidence_milli: 810,
            }),
            None,
        ])));
        let inputs = Arc::new(Mutex::new(Vec::new()));
        worker.proposer = Box::new(FakeFrameProposer {
            proposals,
            inputs: inputs.clone(),
        });
        for sequence in 1..=CROP_SEARCH_MAX_FRAMES {
            worker
                .source
                .queue_sized_frame(160, 160, u64::from(sequence));
            worker.capture_proposal_frame(
                start + Duration::from_millis(u64::from(sequence) * 10),
                u64::from(sequence) * 10,
            );
        }

        let config = worker.config.get();
        assert_eq!(config.proposal_status, ProposalStatus::Found);
        assert_eq!(
            config.proposal,
            Some(ScreenRect {
                x: 62,
                y: 172,
                width: 64,
                height: 64,
            })
        );
        assert_eq!(config.crop, old_crop);
        assert_eq!(worker.grab_total, 5);
        assert_eq!(
            worker.source.grabbed_rects,
            vec![search; CROP_SEARCH_MAX_FRAMES as usize]
        );
        assert_eq!(
            lock(&inputs).as_slice(),
            &vec![(160, 160, 640); CROP_SEARCH_MAX_FRAMES as usize]
        );
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn crop_proposal_keeps_the_saved_confirmed_crop_when_no_frame_qualifies() {
        let start = Instant::now();
        let profile = Rect {
            x: 0,
            y: 800,
            width: 280,
            height: 280,
        };
        let mut worker = worker_with_profile(start, profile);
        let crop = CropOffsets {
            dx: 2,
            dy: 0,
            dw: -2,
            dh: -2,
        };
        worker
            .config
            .set(CaptureConfigPatch {
                crop: Some(crop),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        let confirmed = worker.config.confirm_crop().unwrap();
        worker.invalidate_for_user(0);
        let gsi = GsiSnapshot {
            session_epoch: Some(7),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.refresh_capture_profile(start, 0, Some(&gsi));
        assert_eq!(
            worker.profile_rect.map(ScreenRect::from),
            confirmed.effective_rect
        );
        let settings_path = worker.config.data_dir.join(CAPTURE_CONFIG_FILE);
        let mut original_bytes = std::fs::read(&settings_path).unwrap();
        // Distinguish no write from an atomic rewrite of the same settings.
        original_bytes.push(b'\n');
        std::fs::write(&settings_path, &original_bytes).unwrap();

        let searching = worker.config.request_proposal();
        assert_eq!(searching.proposal_status, ProposalStatus::Searching);
        assert!(searching.proposal.is_none());
        assert_eq!(searching.crop, crop);
        assert!(searching.crop_confirmed);
        assert_eq!(searching.effective_rect, confirmed.effective_rect);
        assert_eq!(std::fs::read(&settings_path).unwrap(), original_bytes);

        worker.start_proposal_if_requested();
        let marginal = |confidence_milli| {
            Some(FrameProposal {
                x: 0,
                y: 48,
                width: 280,
                height: 280,
                confidence_milli,
            })
        };
        let proposals = Arc::new(Mutex::new(VecDeque::from([
            marginal(600),
            marginal(379),
            None,
            None,
            None,
        ])));
        worker.proposer = Box::new(FakeFrameProposer {
            proposals,
            inputs: Arc::new(Mutex::new(Vec::new())),
        });
        for sequence in 1..=CROP_SEARCH_MAX_FRAMES {
            worker
                .source
                .queue_sized_frame(328, 328, u64::from(sequence));
            worker.capture_proposal_frame(start, u64::from(sequence));
        }

        let config = worker.config.get();
        assert_eq!(config.proposal_status, ProposalStatus::NotFound);
        assert!(config.proposal.is_none());
        assert_eq!(worker.grab_total, u64::from(CROP_SEARCH_MAX_FRAMES));
        assert_eq!(config.crop, crop);
        assert!(config.crop_confirmed);
        assert_eq!(config.effective_rect, confirmed.effective_rect);
        assert_eq!(
            worker.profile_rect.map(ScreenRect::from),
            confirmed.effective_rect
        );
        assert_eq!(std::fs::read(&settings_path).unwrap(), original_bytes);
        let reopened = CaptureConfigStore::open(worker.config.data_dir.clone()).get();
        assert_eq!(reopened.crop, crop);
        assert!(reopened.crop_confirmed);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn accepting_crop_proposal_applies_offsets_and_confirms_crop() {
        let dir = test_config_dir("accept-proposal");
        let store = CaptureConfigStore::open(dir.clone());
        let profile = Rect {
            x: 100,
            y: 200,
            width: 64,
            height: 64,
        };
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        store.set_profile(profile, output);
        store.set_proposal(
            Some(Rect {
                x: 62,
                y: 172,
                width: 64,
                height: 64,
            }),
            ProposalStatus::Found,
        );

        let accepted = store.accept_proposal().unwrap();

        assert_eq!(
            accepted.crop,
            CropOffsets {
                dx: -38,
                dy: -28,
                dw: 0,
                dh: 0
            }
        );
        assert_eq!(
            accepted.effective_rect,
            Some(ScreenRect {
                x: 62,
                y: 172,
                width: 64,
                height: 64,
            })
        );
        assert!(accepted.crop_confirmed);
        assert!(accepted.proposal.is_none());
        assert_eq!(accepted.proposal_status, ProposalStatus::None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn proposal_search_rectangle_is_inflated_and_clamped_to_output() {
        let profile = Rect {
            x: 0,
            y: 1000,
            width: 64,
            height: 64,
        };
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        assert_eq!(
            inflated_search_rect(profile, output),
            Some(Rect {
                x: 0,
                y: 952,
                width: 112,
                height: 128,
            })
        );
    }

    #[test]
    fn paused_capture_sends_no_frames_reports_unavailable_and_keeps_resource_samples() {
        let start = Instant::now();
        let rect = Rect {
            x: 20,
            y: 30,
            width: 64,
            height: 64,
        };
        let mut worker = worker_with_profile(start, rect);
        worker
            .config
            .set(CaptureConfigPatch {
                display_fps: Some(10),
                paused: Some(true),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        worker.source.queue_sized_frame(64, 64, 1);
        let records = worker.events.0.clone();

        worker.cycle_at(start, 0);
        let mut sinks = vec![FakeFrameSink::default()];
        worker.publish_frame_to(start, 0, &mut sinks);

        assert!(worker.source.grabbed_rects.is_empty());
        assert!(sinks[0].messages.is_empty());
        assert_eq!(
            lock(&worker.risk.seen_coverage).as_slice(),
            &[Coverage::Unavailable]
        );
        let records = lock(&records);
        assert!(records
            .iter()
            .any(|(event, _)| event == "resource://sample"));
        let status = records
            .iter()
            .find(|(event, _)| event == "capture://status")
            .map(|(_, payload)| payload)
            .expect("paused status is emitted");
        assert_eq!(status["display_fps"], 10);
        assert_eq!(status["paused"], true);
        assert_eq!(status["phase_reason"], "paused");
        assert!(status["grab_ms_mean"].is_null());
        assert!(status["analysis_ms_mean"].is_null());
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn unknown_status_keeps_capture_measurements_null() {
        let status = unknown_capture_status();
        assert_eq!(status["crop_confirmed"], false);
        assert_eq!(status["display_fps"], 30);
        assert_eq!(status["paused"], false);
        assert!(status["phase_reason"].is_null());
        assert!(status["grab_ms_mean"].is_null());
        assert!(status["analysis_ms_mean"].is_null());
        assert!(status["grab_fps"].is_null());
        assert!(status["sent_total"].is_null());
        assert!(status["grab_total"].is_null());
    }

    #[test]
    fn resetting_crop_clears_confirmation_even_when_offsets_are_already_zero() {
        let dir = test_config_dir("reset-crop");
        let store = CaptureConfigStore::open(dir.clone());
        store.confirm_crop().unwrap();
        let reset = store.reset_crop().unwrap();
        assert_eq!(reset.crop, CropOffsets::default());
        assert!(!reset.crop_confirmed);
        assert_eq!(reset.proposal_status, ProposalStatus::None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn preview_pacing_sustains_twenty_eight_fps_with_windows_timer_jitter() {
        // Pure simulation of the fallback waiter: sleep rounds up to a 15.6 ms quantum,
        // then the final <= 2 ms tail spins. Grab work cycles through 2..=16 ms.
        let start = Instant::now();
        let period = display_interval(30).unwrap();
        let quantum_ns = Duration::from_micros(15_600).as_nanos();
        let mut now = start;
        let mut deadline = start;
        let mut limiter = DisplayLimiter::new(start);
        let mut grabs = 0_u64;
        let mut sent = 0_u64;
        while now.duration_since(start) < Duration::from_secs(10) {
            grabs += 1;
            if limiter.can_send(now, grabs, true) {
                limiter.record_sent(now, grabs);
                sent += 1;
            }
            let finished = now + Duration::from_millis(2 + (grabs * 7) % 15);
            deadline = next_deadline(deadline, finished, period);
            let sleep_ns = deadline
                .saturating_duration_since(finished)
                .saturating_sub(PACER_SPIN_TAIL)
                .as_nanos();
            let rounded_sleep_ns = sleep_ns.div_ceil(quantum_ns) * quantum_ns;
            let wake = finished + Duration::from_nanos(rounded_sleep_ns as u64);
            now = wake.max(deadline);
        }
        crate::log_info!(
            "capture_host",
            "preview_simulation",
            format!(
                "preview simulation: grabs={grabs}, sent={sent}, fps={:.1}, seconds=10",
                sent as f64 / 10.0
            )
        );
        assert!(
            sent >= 280,
            "only {sent} frames sent in 10 simulated seconds"
        );
    }

    #[test]
    fn non_square_config_is_rejected_before_and_after_output_is_known() {
        let dir = test_config_dir("non-square");
        let store = CaptureConfigStore::open(dir.clone());
        let patch = CaptureConfigPatch {
            crop: Some(CropOffsets {
                dw: -12,
                dh: -18,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        };
        assert_eq!(
            store.set(patch.clone()),
            Err(CAPTURE_CONFIG_INVALID.to_owned())
        );
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let (profile, name) = kohbor_capture_native::profile_rect(&output).unwrap();
        assert_eq!(name, "p1080-default-v3");
        assert_eq!(
            profile,
            Rect {
                x: 0,
                y: 800,
                width: 280,
                height: 280
            }
        );
        store.set_profile(profile, output);
        store.request_proposal();
        let before = store.snapshot();
        assert_eq!(store.set(patch), Err(CAPTURE_CONFIG_INVALID.to_owned()));
        assert_eq!(store.snapshot(), before);
        assert!(store.take_proposal_request());
        let valid = store
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dw: -12,
                    dh: -11,
                    ..CropOffsets::default()
                }),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        assert_eq!(valid.effective_rect.unwrap().width, 268);
        assert_eq!(valid.effective_rect.unwrap().height, 269);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn non_square_persisted_crop_is_ignored_without_rewriting() {
        let dir = test_config_dir("non-square-persisted");
        std::fs::create_dir_all(&dir).unwrap();
        let bytes = br#"{"schema_version":1,"crop":{"dx":0,"dy":0,"dw":-12,"dh":-18},"display_fps":30,"crop_confirmed":true}"#;
        let path = dir.join(CAPTURE_CONFIG_FILE);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(
            CaptureConfigStore::open(dir.clone()).get(),
            CaptureConfig::default()
        );
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn proposal_squaring_shrinks_to_shorter_side_and_preserves_top_left() {
        let search = Rect {
            x: 0,
            y: 749,
            width: 328,
            height: 328,
        };
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        for (width, height, expected_width, expected_height) in [
            (280, 274, 274, 274),
            (274, 280, 274, 274),
            (280, 279, 280, 279),
        ] {
            assert_eq!(
                absolute_proposal(
                    search,
                    output,
                    FrameProposal {
                        x: 2,
                        y: 48,
                        width,
                        height,
                        confidence_milli: 900,
                    }
                ),
                Some(Rect {
                    x: 2,
                    y: 797,
                    width: expected_width,
                    height: expected_height
                })
            );
        }
    }

    #[test]
    fn full_analysis_runs_at_ten_hz_on_latest_admitted_pixels() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = worker_with_profile(
            start,
            Rect {
                x: 100,
                y: 200,
                width: 64,
                height: 64,
            },
        );
        let controller = worker.controller.as_mut().unwrap();
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        worker.gsi = GsiView::new(|| GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            game_phase: Some(GamePhase::Pregame),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        });
        let period = display_interval(30).unwrap();
        for index in 0..30_u32 {
            worker
                .source
                .queue_sized_frame(64, 64, u64::from(index + 1));
            let at = start + period * index;
            worker.cycle_at(at, at.duration_since(start).as_millis() as u64);
        }
        assert_eq!(worker.analyzer.structural_calls, 30);
        assert_eq!(worker.analyzer.calls, 10);
        assert_eq!(
            worker.analyzer.input_first_bytes,
            (0..10).map(|index| Some(1 + index * 3)).collect::<Vec<_>>()
        );
        assert_eq!(worker.grab_total, 30);
        worker.paused = true;
        worker.analysis_tick(1000, None);
        assert_eq!(worker.analyzer.calls, 10);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn timeout_produces_no_new_grab_or_send_and_totals_survive_frame_reset() {
        let _status_gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = worker_with_profile(
            start,
            Rect {
                x: 100,
                y: 200,
                width: 64,
                height: 64,
            },
        );
        let controller = worker.controller.as_mut().unwrap();
        controller.validated = true;
        controller.last_healthy_ms = Some(0);
        let mut sinks = vec![FakeFrameSink::default()];
        worker.source.queue_sized_frame(64, 64, 1);
        worker.capture_one(start, 0, None);
        worker.publish_frame_to(start, 0, &mut sinks);
        worker.capture_one(start + DISPLAY_INTERVAL, 33, None);
        worker.publish_frame_to(start + DISPLAY_INTERVAL, 33, &mut sinks);
        worker.publish_status(start + Duration::from_secs(1), 1000);
        let status = lock(&worker.events.0).last().unwrap().1.clone();
        assert_eq!(status["grab_fps"], 1);
        assert_eq!(status["fps_measured"], 1);
        assert_eq!(status["grab_total"], 1);
        assert_eq!(status["sent_total"], 1);
        worker.clear_frames();
        worker.source.queue_sized_frame(64, 64, 2);
        worker.capture_one(start + Duration::from_millis(1100), 1100, None);
        worker.publish_frame_to(start + Duration::from_millis(1100), 1100, &mut sinks);
        worker.publish_status(start + Duration::from_millis(2100), 2100);
        let status = lock(&worker.events.0).last().unwrap().1.clone();
        assert_eq!(status["grab_total"], 2);
        assert_eq!(status["sent_total"], 2);
        assert_eq!(sinks[0].messages.len(), 2);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    type Fix2Worker = CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        FakeAnalyzer,
        FakeRisk,
        FakeEvents,
        MvpFrameHeaderCodec,
    >;

    fn fix2_worker(start: Instant) -> Fix2Worker {
        let output = OutputInfo {
            output_id: 4,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let (rect, name) = kohbor_capture_native::profile_rect(&output).unwrap();
        let mut worker = worker_with_profile(start, rect);
        worker.source.profile.as_mut().unwrap().1 = name.to_owned();
        worker.gsi = GsiView::new(|| GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            game_phase: Some(GamePhase::Pregame),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        });
        worker
    }

    fn fix2_assert_revalidated(
        worker: &mut Fix2Worker,
        start: Instant,
        at_ms: u64,
        old_generation: u64,
    ) {
        let mut sinks = vec![FakeFrameSink::default()];
        for index in 0..30_u64 {
            let profile = worker.source.profile.as_ref().unwrap().0;
            worker
                .source
                .queue_sized_frame(profile.width, profile.height, 100 + index);
            let ms = at_ms + index * 34;
            worker.cycle_at(start + Duration::from_millis(ms), ms);
            worker.publish_frame_to(start + Duration::from_millis(ms), ms, &mut sinks);
            if index < 29 {
                assert_ne!(worker.phase(ms), "live");
                assert!(worker.latest_admitted.read().is_none());
                assert!(sinks[0].messages.is_empty());
            }
        }
        assert_eq!(worker.phase(at_ms + 29 * 34), "live");
        assert!(worker.controller.as_ref().unwrap().generation().unwrap() > old_generation);
        assert_eq!(sinks[0].messages.len(), 1);
    }

    #[test]
    fn fake_capture_frames_do_not_emit_per_frame_log_lines() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);

        // The fake source supplies thirty frames while the worker completes its
        // crop revalidation; only one admitted frame is published at the end.
        let entries =
            crate::logging::collect_test_logs(|| fix2_assert_revalidated(&mut worker, start, 0, 0));
        let capture_entries: Vec<_> = entries
            .iter()
            .filter(|entry| entry.module == "capture_host")
            .collect();
        assert!(capture_entries
            .iter()
            .any(|entry| entry.event == "status_changed"));
        assert!(capture_entries.len() < 30);
        assert!(capture_entries
            .iter()
            .all(|entry| !entry.event.contains("frame")));
        let _ = fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn occlusion_logs_changes_including_reset_to_unknown_only_once() {
        let start = Instant::now();
        let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
        let entries = crate::logging::collect_test_logs(|| {
            worker.set_occlusion(Some(true));
            worker.set_occlusion(Some(true));
            worker.set_occlusion(Some(false));
            worker.set_occlusion(None);
            worker.set_occlusion(None);
        });
        let states: Vec<_> = entries
            .iter()
            .filter(|entry| entry.event == "occlusion_changed")
            .map(|entry| entry.fields["state"].as_str().unwrap())
            .collect();
        assert_eq!(states, ["occluded", "visible", "unknown"]);
    }

    #[test]
    fn fix2_owner_invalidate_nudge_confirm_recovers_after_thirty_passes() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        fix2_assert_revalidated(&mut worker, start, 0, 0);
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.config.invalidate_user();
        worker.invalidate_for_user(1100);
        worker.cycle_at(start + Duration::from_millis(1100), 1100);
        assert_eq!(worker.phase(1100), "unsupported");
        assert_eq!(worker.phase_reason(1100), Some("user_invalidated"));
        worker
            .config
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dx: 1,
                    ..CropOffsets::default()
                }),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        worker.config.confirm_crop().unwrap();
        fix2_assert_revalidated(&mut worker, start, 1200, generation);
    }

    #[test]
    fn fix2_no_game_window_has_distinct_reason_and_recovers() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        let window = worker.source.window.take();
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase(0), "unsupported");
        assert_eq!(worker.phase_reason(0), Some("no_game_window"));
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.source.window = window;
        fix2_assert_revalidated(&mut worker, start, 100, generation);
    }

    #[test]
    fn fix2_invalid_crop_for_output_has_distinct_reason_and_reset_recovers() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.config.clear_profile();
        worker
            .config
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dx: -100,
                    ..CropOffsets::default()
                }),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase(0), "unsupported");
        assert_eq!(worker.phase_reason(0), Some("crop_out_of_bounds"));
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.config.reset_crop().unwrap();
        fix2_assert_revalidated(&mut worker, start, 100, generation);
    }

    #[test]
    fn fix2_1440p_has_distinct_reason_and_resolution_return_recovers() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        let output = worker.source.output;
        let profile = worker.source.profile.take();
        worker.source.output = Some(OutputInfo {
            width: 2560,
            height: 1440,
            ..output.unwrap()
        });
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase(0), "unsupported");
        assert_eq!(worker.phase_reason(0), Some("unsupported_resolution"));
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.source.output = output;
        worker.source.profile = profile;
        fix2_assert_revalidated(&mut worker, start, 600, generation);
        assert!(worker.source.open_calls > 0);
    }

    #[test]
    fn fix2_controller_rejection_has_crop_reason_and_recovers() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.controller.as_mut().unwrap().reject_begin = true;
        worker.profile_rect = None;
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase_reason(0), Some("crop_out_of_bounds"));
        worker.controller.as_mut().unwrap().reject_begin = false;
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        fix2_assert_revalidated(&mut worker, start, 100, generation);
    }

    #[test]
    fn fix2_disabled_capture_has_distinct_reason() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.capture_enabled = false;
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase(0), "unsupported");
        assert_eq!(worker.phase_reason(0), Some("capture_disabled"));
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn fix2_each_layout_action_retries_even_when_crop_is_unchanged() {
        let _gate = lock(&STATUS_TEST_GATE);
        for action in ["retry", "same_crop", "reset", "accept", "confirm"] {
            let start = Instant::now();
            let mut worker = fix2_worker(start);
            worker.config.confirm_crop().unwrap();
            fix2_assert_revalidated(&mut worker, start, 0, 0);
            let generation = worker.controller.as_ref().unwrap().generation().unwrap();
            worker.config.invalidate_user();
            worker.cycle_at(start + Duration::from_millis(1100), 1100);
            assert_eq!(
                worker.phase_reason(1100),
                Some("user_invalidated"),
                "{action}"
            );
            match action {
                "retry" => {
                    worker.config.retry();
                }
                "same_crop" => {
                    worker
                        .config
                        .set(CaptureConfigPatch {
                            crop: Some(CropOffsets::default()),
                            ..CaptureConfigPatch::default()
                        })
                        .unwrap();
                }
                "reset" => {
                    worker.config.reset_crop().unwrap();
                }
                "accept" => {
                    let profile = worker.source.profile.as_ref().unwrap().0;
                    worker
                        .config
                        .set_proposal(Some(profile), ProposalStatus::Found);
                    worker.config.accept_proposal().unwrap();
                }
                "confirm" => {
                    worker.config.confirm_crop().unwrap();
                }
                _ => unreachable!(),
            }
            assert_eq!(worker.config.get().crop, CropOffsets::default());
            fix2_assert_revalidated(&mut worker, start, 1200, generation);
            let _ = std::fs::remove_dir_all(&worker.config.data_dir);
        }
    }

    #[test]
    fn fix2_fps_pause_and_rejected_patch_do_not_clear_user_invalidation() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.config.invalidate_user();
        worker
            .config
            .set(CaptureConfigPatch {
                display_fps: Some(15),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase_reason(0), Some("user_invalidated"));
        worker
            .config
            .set(CaptureConfigPatch {
                paused: Some(true),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        worker.cycle_at(start + Duration::from_millis(100), 100);
        assert_eq!(worker.phase_reason(100), Some("paused"));
        worker
            .config
            .set(CaptureConfigPatch {
                paused: Some(false),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        assert!(worker
            .config
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dx: -200,
                    ..CropOffsets::default()
                }),
                ..CaptureConfigPatch::default()
            })
            .is_err());
        worker.cycle_at(start + Duration::from_millis(200), 200);
        assert_eq!(worker.phase_reason(200), Some("user_invalidated"));
        assert!(worker.source.grabbed_rects.is_empty());
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[test]
    fn fix2_open_errors_have_distinct_reasons_and_recover_after_backoff() {
        let _gate = lock(&STATUS_TEST_GATE);
        for (error, reason) in [
            (OpenError::NoGameWindow, "no_game_window"),
            (
                OpenError::Unsupported("2560x1440".to_owned()),
                "capture_unavailable",
            ),
        ] {
            let start = Instant::now();
            let mut worker = fix2_worker(start);
            worker.source.close();
            worker.source_open = false;
            worker.source.open_error = Some(error);
            worker.cycle_at(start, 0);
            assert_eq!(worker.phase(0), "unsupported");
            assert_eq!(worker.phase_reason(0), Some(reason));
            let generation = worker.controller.as_ref().unwrap().generation().unwrap();
            worker.source.open_error = None;
            fix2_assert_revalidated(&mut worker, start, 600, generation);
        }
    }

    #[test]
    fn fix2_retry_keeps_capture_disabled() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.capture_enabled = false;
        worker.config.invalidate_user();
        worker.config.retry();
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase(0), "unsupported");
        assert_eq!(worker.phase_reason(0), Some("capture_disabled"));
        assert!(worker.source.grabbed_rects.is_empty());
    }

    #[test]
    fn fix2_profile_name_selects_inner_or_framed_checks() {
        let _gate = lock(&STATUS_TEST_GATE);
        for (name, mode) in [
            ("p1080-default-v2", StructuralMode::Inner),
            ("p1080-default-v3", StructuralMode::Framed),
            ("future-framed", StructuralMode::Framed),
        ] {
            let start = Instant::now();
            let mut worker = fix2_worker(start);
            worker.source.profile.as_mut().unwrap().1 = name.to_owned();
            let rect = worker.source.profile.as_ref().unwrap().0;
            worker.source.queue_sized_frame(rect.width, rect.height, 1);
            worker.cycle_at(start, 0);
            assert_eq!(worker.analyzer.structural_modes, [mode]);
        }
    }

    #[test]
    fn user_moved_crop_on_v3_uses_inner_validation_and_the_default_uses_framed() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        assert_eq!(worker.structural_mode(), StructuralMode::Framed);
        worker.active_crop = CropOffsets {
            dx: 4,
            ..CropOffsets::default()
        };
        assert_eq!(worker.structural_mode(), StructuralMode::Inner);
        worker.active_crop = CropOffsets::default();
        worker.profile_name = Some(INNER_PROFILE_NAME.to_owned());
        assert_eq!(worker.structural_mode(), StructuralMode::Inner);
    }

    #[test]
    fn fix2_inner_crop_goes_live_even_when_full_analyze_reports_no_frame() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut fake = fix2_worker(start);
        // The Inner structural mode belongs to the v2 (inner-map) profile.
        fake.source.profile.as_mut().unwrap().1 = INNER_PROFILE_NAME.to_owned();
        let services = WorkerServices {
            analyzer: MinimapAnalyzer,
            risk: fake.risk,
            events: fake.events,
            header_codec: fake.header_codec,
            gsi: fake.gsi,
            resources: fake.resources,
            capture_enabled: true,
            config: fake.config,
            proposer: fake.proposer,
        };
        let mut worker = CaptureHostWorker::<_, CaptureControllerAccess, _, _, _, _>::new(
            fake.source,
            services,
            start,
        );
        let side = DEFAULT_PROFILE_SIDE;
        let mut pixels = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let value = if x < 3 || y < 3 || x >= side - 3 || y >= side - 3 {
                    180
                } else if (x + y) % 2 == 0 {
                    60
                } else {
                    100
                };
                pixels.extend_from_slice(&[value, value, value, 255]);
            }
        }
        assert!(
            !kohbor_minimap_cv::analyze(&pixels, side, side, side * 4, Team::Dire).structural_ok
        );
        for index in 0..30_u64 {
            worker.source.grabs.push_back((
                Grab::Frame {
                    width: side,
                    height: side,
                    stride: side * 4,
                    acquired_us: index * 1000,
                },
                pixels.clone(),
            ));
            worker.cycle_at(start + Duration::from_millis(index * 34), index * 34);
            if index < 29 {
                assert_ne!(worker.phase(index * 34), "live");
            }
        }
        let gsi = worker.gsi.read();
        worker.analysis_tick(1000, Some(&gsi));
        assert_eq!(worker.phase(1000), "live");
        assert!(worker.latest_admitted.read().is_some());
    }

    #[test]
    fn fix2_pending_invalidation_blocks_status_and_frames_before_the_next_cycle() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        fix2_assert_revalidated(&mut worker, start, 0, 0);
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.config.invalidate_user();
        let mut sinks = vec![FakeFrameSink::default()];
        worker.publish_frame_to(start + Duration::from_millis(1100), 1100, &mut sinks);
        assert!(sinks[0].messages.is_empty());
        worker.publish_status(start + Duration::from_millis(1100), 1100);
        let status = lock(&worker.events.0).last().unwrap().1.clone();
        assert_eq!(status["phase_reason"], "user_invalidated");
        assert_eq!(status["phase"], "unsupported");
        // Even an invalidate/retry pair arriving between cycles must fence the old frame.
        worker.config.retry();
        fix2_assert_revalidated(&mut worker, start, 1200, generation);
    }

    #[test]
    fn fix2r2_admitted_inner_rings_reach_risk_as_a_known_count() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut fake = fix2_worker(start);
        // The Inner structural mode belongs to the v2 (inner-map) profile.
        fake.source.profile.as_mut().unwrap().1 = INNER_PROFILE_NAME.to_owned();
        // The drawn ring sizes assume the 260 px inner-map geometry of the v2 profile.
        fake.source.profile.as_mut().unwrap().0 = Rect {
            x: 10,
            y: 811,
            width: 260,
            height: 260,
        };
        let services = WorkerServices {
            analyzer: MinimapAnalyzer,
            risk: fake.risk,
            events: fake.events,
            header_codec: fake.header_codec,
            gsi: fake.gsi,
            resources: fake.resources,
            capture_enabled: true,
            config: fake.config,
            proposer: fake.proposer,
        };
        let mut worker = CaptureHostWorker::<_, CaptureControllerAccess, _, _, _, _>::new(
            fake.source,
            services,
            start,
        );
        let side = 260_u32;
        let mut pixels = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let color = if x < 3 || y < 3 || x >= side - 3 || y >= side - 3 {
                    [50, 90, 40, 255]
                } else if (x / 32 + y / 32) % 2 == 0 {
                    [18, 24, 14, 255]
                } else {
                    [35, 44, 29, 255]
                };
                pixels.extend_from_slice(&color);
            }
        }
        for (cx, cy) in [(50_i32, 50_i32), (110, 150)] {
            for dy in -9_i32..=9 {
                for dx in -9_i32..=9 {
                    if (25..=81).contains(&(dx * dx + dy * dy)) {
                        let offset = (((cy + dy) as u32 * side + (cx + dx) as u32) * 4) as usize;
                        pixels[offset..offset + 4].copy_from_slice(&[41, 41, 219, 255]);
                    }
                }
            }
        }
        let report = kohbor_minimap_cv::analyze(&pixels, side, side, side * 4, Team::Dire);
        assert!(!report.structural_ok);
        assert_eq!(report.enemy_blobs.len(), 2);
        for index in 0..30_u64 {
            worker.source.grabs.push_back((
                Grab::Frame {
                    width: side,
                    height: side,
                    stride: side * 4,
                    acquired_us: index * 1000,
                },
                pixels.clone(),
            ));
            worker.cycle_at(start + Duration::from_millis(index * 34), index * 34);
        }
        let gsi = worker.gsi.read();
        worker.analysis_tick(1000, Some(&gsi));
        assert_eq!(worker.phase(1000), "live");
        assert_eq!(lock(&worker.risk.seen_visible).last(), Some(&Some(2)));
    }

    #[test]
    fn fix2r2_commands_during_grab_drop_pixels_and_require_revalidation() {
        let _gate = lock(&STATUS_TEST_GATE);
        for action in [
            "invalidate_retry",
            "retry",
            "same_crop",
            "reset",
            "confirm",
            "accept",
        ] {
            let start = Instant::now();
            let mut worker = fix2_worker(start);
            fix2_assert_revalidated(&mut worker, start, 0, 0);
            let generation = worker.controller.as_ref().unwrap().generation().unwrap();
            let config = worker.config.clone();
            worker.source.after_grab = Some(Arc::new(move || match action {
                "invalidate_retry" => {
                    config.invalidate_user();
                    config.retry();
                }
                "retry" => {
                    config.retry();
                }
                "same_crop" => {
                    config
                        .set(CaptureConfigPatch {
                            crop: Some(CropOffsets::default()),
                            ..CaptureConfigPatch::default()
                        })
                        .unwrap();
                }
                "reset" => {
                    config.reset_crop().unwrap();
                }
                "confirm" => {
                    config.confirm_crop().unwrap();
                }
                "accept" => {
                    config.set_proposal(
                        config.get().profile_rect.map(Into::into),
                        ProposalStatus::Found,
                    );
                    config.accept_proposal().unwrap();
                }
                _ => unreachable!(),
            }));
            worker
                .source
                .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 200);
            worker.cycle_at(start + Duration::from_millis(1100), 1100);
            let mut sinks = vec![FakeFrameSink::default()];
            worker.publish_frame_to(start + Duration::from_millis(1100), 1100, &mut sinks);
            assert!(
                worker.latest_admitted.read().is_none(),
                "stale pixels admitted after {action}"
            );
            assert!(
                sinks[0].messages.is_empty(),
                "stale pixels published after {action}"
            );
            fix2_assert_revalidated(&mut worker, start, 1200, generation);
            let _ = std::fs::remove_dir_all(&worker.config.data_dir);
        }
    }

    #[test]
    fn fix2r2_invalidate_during_grab_drops_old_and_new_pixels() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        fix2_assert_revalidated(&mut worker, start, 0, 0);
        let config = worker.config.clone();
        worker.source.after_grab = Some(Arc::new(move || config.invalidate_user()));
        worker
            .source
            .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 200);
        worker.cycle_at(start + Duration::from_millis(1100), 1100);
        assert!(worker.latest_admitted.read().is_none());
        assert_eq!(worker.phase_reason(1100), Some("user_invalidated"));
    }

    #[test]
    fn fix2r2_retry_between_admit_and_publish_suppresses_old_frame() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        fix2_assert_revalidated(&mut worker, start, 0, 0);
        worker
            .source
            .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 200);
        worker.capture_one(start + Duration::from_millis(1100), 1100, None);
        worker.config.retry();
        let mut sinks = vec![FakeFrameSink::default()];
        worker.publish_frame_to(start + Duration::from_millis(1101), 1101, &mut sinks);
        assert!(sinks[0].messages.is_empty());
    }

    #[test]
    fn fix2r2_deferred_invalidation_does_not_reassert_after_retry() {
        let _gate = lock(&STATUS_TEST_GATE);
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.config.invalidate_user();
        worker.config.retry();
        // Model the worker consuming an earlier invalidation after the retry command.
        worker.invalidate_for_user(0);
        assert_ne!(worker.phase_reason(0), Some("user_invalidated"));
        fix2_assert_revalidated(&mut worker, start, 100, 0);
    }

    #[test]
    fn fix2r2_legacy_or_other_profile_keeps_fps_but_resets_crop_without_rewriting() {
        for profile in [None, Some("p1080-default-v1"), Some("future-other-profile")] {
            let dir = test_config_dir("profile-migration");
            std::fs::create_dir_all(&dir).unwrap();
            let mut saved = json!({"schema_version": 1, "crop": {"dx": 3, "dy": -1, "dw": -2, "dh": -2}, "display_fps": 15, "crop_confirmed": true});
            if let Some(profile) = profile {
                saved["profile"] = json!(profile);
            }
            let bytes = serde_json::to_vec(&saved).unwrap();
            let path = dir.join(CAPTURE_CONFIG_FILE);
            std::fs::write(&path, &bytes).unwrap();
            let store = CaptureConfigStore::open(dir.clone());
            assert_eq!(store.get().display_fps, 15, "{profile:?}");
            assert_eq!(store.get().crop, CropOffsets::default(), "{profile:?}");
            assert!(!store.get().crop_confirmed);
            store.retry();
            store.set(CaptureConfigPatch::default()).unwrap();
            store
                .set(CaptureConfigPatch {
                    crop: Some(CropOffsets::default()),
                    ..CaptureConfigPatch::default()
                })
                .unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            store
                .set(CaptureConfigPatch {
                    display_fps: Some(30),
                    ..CaptureConfigPatch::default()
                })
                .unwrap();
            let rewritten: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(rewritten["profile"], "p1080-default-v3");
            assert_eq!(rewritten["schema_version"], 1);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn fix2r2_matching_profile_round_trip_keeps_crop_and_confirmation() {
        let dir = test_config_dir("profile-round-trip");
        let store = CaptureConfigStore::open(dir.clone());
        let crop = CropOffsets {
            dx: 3,
            dy: -1,
            dw: -2,
            dh: -2,
        };
        store
            .set(CaptureConfigPatch {
                crop: Some(crop),
                display_fps: Some(15),
                paused: None,
            })
            .unwrap();
        store.confirm_crop().unwrap();
        let bytes = std::fs::read(dir.join(CAPTURE_CONFIG_FILE)).unwrap();
        let saved: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved["profile"], "p1080-default-v3");
        let loaded = CaptureConfigStore::open(dir.clone()).get();
        assert_eq!(loaded.crop, crop);
        assert!(loaded.crop_confirmed);
        assert_eq!(loaded.display_fps, 15);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fix2r2_native_unsupported_reports_unavailable_with_detail_and_recovers() {
        let _gate = lock(&STATUS_TEST_GATE);
        for message in [
            "DXGI format is not BGRA",
            "duplication API unavailable",
            "2560x1440 unsupported",
        ] {
            let start = Instant::now();
            let mut worker = fix2_worker(start);
            worker.source.close();
            worker.source_open = false;
            worker.source.open_error = Some(OpenError::Unsupported(message.to_owned()));
            worker.cycle_at(start, 0);
            worker.publish_status(start, 0);
            let status = lock(&worker.events.0).last().unwrap().1.clone();
            assert_eq!(status["phase"], "unsupported");
            assert_eq!(status["phase_reason"], "capture_unavailable");
            assert_eq!(status["phase_detail"], message);
            let generation = worker.controller.as_ref().unwrap().generation().unwrap();
            worker.source.open_error = None;
            fix2_assert_revalidated(&mut worker, start, 600, generation);
            worker.publish_status(start + Duration::from_millis(1600), 1600);
            assert!(lock(&worker.events.0).last().unwrap().1["phase_detail"].is_null());
        }
    }

    #[test]
    fn fix2r2_resolution_reason_requires_observed_geometry_and_detail_is_nullable() {
        let _gate = lock(&STATUS_TEST_GATE);
        let unknown = unknown_capture_status();
        assert!(unknown.as_object().unwrap().contains_key("phase_detail"));
        assert!(unknown["phase_detail"].is_null());
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.source.output.as_mut().unwrap().width = 2560;
        worker.source.output.as_mut().unwrap().height = 1440;
        worker.source.profile = None;
        worker.cycle_at(start, 0);
        worker.publish_status(start, 0);
        let status = lock(&worker.events.0).last().unwrap().1.clone();
        assert_eq!(status["phase_reason"], "unsupported_resolution");
        assert!(status.as_object().unwrap().contains_key("phase_detail"));
        assert!(status["phase_detail"].is_null());
    }

    #[test]
    fn duration_window_max_covers_only_the_last_second() {
        let start = Instant::now();
        let mut window = DurationWindow::default();
        assert_eq!(window.max_ms(start), None);
        window.record(start, Duration::from_millis(40));
        window.record(start + Duration::from_millis(100), Duration::from_millis(3));
        assert_eq!(
            window.max_ms(start + Duration::from_millis(100)),
            Some(40.0)
        );
        // The 40 ms sample is older than one second here; only the 3 ms sample remains.
        assert_eq!(
            window.max_ms(start + Duration::from_millis(1050)),
            Some(3.0)
        );
        assert_eq!(window.max_ms(start + Duration::from_secs(3)), None);
    }

    #[test]
    fn game_window_lookup_time_is_recorded_for_the_summary() {
        let start = Instant::now();
        let mut worker = worker_with_profile(
            start,
            Rect {
                x: 0,
                y: 800,
                width: 280,
                height: 280,
            },
        );
        // worker_with_profile already ran one profile refresh, which looks the window up once.
        let now = Instant::now();
        assert!(worker.lookup_duration.mean_ms(now).is_some());
        assert_eq!(worker.lookup_duration.samples.len(), 1);
        assert!(worker.cycle_duration.samples.is_empty());
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }

    #[cfg(feature = "lab")]
    mod stage_diag_cases {
        use super::*;
        use stage_diag::{Attempt, AttemptOutcome, Blocked, RequestOutcome};

        const SIDE: u32 = 328;
        const BORDER: u32 = 3;

        fn put(pixels: &mut [u8], x: u32, y: u32, bgra: [u8; 4]) {
            let offset = ((y * SIDE + x) * 4) as usize;
            pixels[offset..offset + 4].copy_from_slice(&bgra);
        }

        fn paint(pixels: &mut [u8], r: (u32, u32, u32, u32), border: [u8; 4], texture: [u8; 2]) {
            let (rx, ry, rw, rh) = r;
            for y in ry..ry + rh {
                for x in rx..rx + rw {
                    let on_border = x < rx + BORDER
                        || y < ry + BORDER
                        || x >= rx + rw - BORDER
                        || y >= ry + rh - BORDER;
                    let pixel = if on_border {
                        border
                    } else if ((x / 8) + (y / 8)) % 2 == 0 {
                        [texture[0], texture[0], texture[0], 255]
                    } else {
                        [texture[1], texture[1], texture[1], 255]
                    };
                    put(pixels, x, y, pixel);
                }
            }
        }

        fn nested_frame() -> Vec<u8> {
            let mut pixels = [35, 55, 83, 255].repeat((SIDE * SIDE) as usize);
            paint(&mut pixels, (0, 48, 280, 280), [80, 80, 80, 255], [22, 48]);
            paint(&mut pixels, (30, 108, 160, 160), [255; 4], [0, 100]);
            pixels
        }

        fn marginal_frame() -> Vec<u8> {
            let mut pixels = vec![0; (SIDE * SIDE * 4) as usize];
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let noise =
                        ((x.wrapping_mul(37) ^ y.wrapping_mul(71) ^ x.wrapping_mul(y)) % 29) as u8;
                    put(&mut pixels, x, y, [35 + noise, 55 + noise, 83 + noise, 255]);
                }
            }
            paint(
                &mut pixels,
                (0, 48, 280, 280),
                [170, 170, 170, 255],
                [22, 48],
            );
            pixels
        }

        fn uniform_frame() -> Vec<u8> {
            [35, 55, 83, 255].repeat((SIDE * SIDE) as usize)
        }

        fn frame(pixels: Vec<u8>) -> (Grab, Vec<u8>) {
            (
                Grab::Frame {
                    width: SIDE,
                    height: SIDE,
                    stride: SIDE * 4,
                    acquired_us: 1000,
                },
                pixels,
            )
        }

        struct Outcome {
            status: ProposalStatus,
            proposal: Option<ScreenRect>,
            crop_unchanged: bool,
            report: Option<stage_diag::Report>,
            grab_total: u64,
        }

        fn search(grabs: Vec<(Grab, Vec<u8>)>, armed: bool, occluded: bool) -> Outcome {
            let start = Instant::now();
            let profile = Rect {
                x: 0,
                y: 800,
                width: 280,
                height: 280,
            };
            let mut worker = worker_with_profile(start, profile);
            let crop_before = worker.config.get().crop;
            if armed {
                worker.arm_stage_diagnostic(Instant::now());
            }
            worker.config.request_proposal();
            worker.start_proposal_if_requested();
            worker.proposer = Box::new(CvFrameProposer);
            if occluded {
                worker.occlusion = Some(true);
            }
            for grab in grabs {
                worker.source.grabs.push_back(grab);
            }
            for sequence in 1..=CROP_SEARCH_MAX_FRAMES {
                worker.capture_proposal_frame(
                    start + Duration::from_millis(u64::from(sequence) * 10),
                    u64::from(sequence) * 10,
                );
            }
            let config = worker.config.get();
            let outcome = Outcome {
                status: config.proposal_status,
                proposal: config.proposal,
                crop_unchanged: config.crop == crop_before,
                report: worker.stage_report().cloned(),
                grab_total: worker.grab_total,
            };
            let _ = std::fs::remove_dir_all(&worker.config.data_dir);
            outcome
        }

        fn five(make: impl Fn() -> (Grab, Vec<u8>)) -> Vec<(Grab, Vec<u8>)> {
            (0..CROP_SEARCH_MAX_FRAMES).map(|_| make()).collect()
        }

        #[test]
        fn observer_on_and_off_give_the_same_proposal_and_keep_the_crop() {
            for make in [
                nested_frame as fn() -> Vec<u8>,
                marginal_frame,
                uniform_frame,
            ] {
                let off = search(five(|| frame(make())), false, false);
                let on = search(five(|| frame(make())), true, false);
                assert_eq!(off.status, on.status);
                assert_eq!(off.proposal, on.proposal);
                assert_eq!(off.grab_total, on.grab_total);
                assert!(off.crop_unchanged && on.crop_unchanged);
                assert!(off.report.is_none(), "unarmed search must record nothing");
                assert!(on.report.is_some());
            }
        }

        #[test]
        fn strong_inner_frame_is_found_and_every_attempt_is_a_candidate() {
            let outcome = search(five(|| frame(nested_frame())), true, false);
            assert_eq!(outcome.status, ProposalStatus::Found);
            let report = outcome.report.expect("report");
            assert_eq!(report.request, Some(RequestOutcome::Started));
            assert_eq!(report.output, Some((1920, 1080)));
            assert_eq!(report.search, Some((0, 752, 328, 328)));
            assert!(report.finished && report.found);
            assert_eq!(report.attempts.len(), 5);
            for Attempt { outcome, cv } in &report.attempts {
                assert_eq!(*outcome, AttemptOutcome::Candidate);
                assert_eq!(cv.expect("trace").max_score_milli, 1000);
            }
        }

        #[test]
        fn marginal_frame_is_not_found_at_the_confidence_filter() {
            let outcome = search(five(|| frame(marginal_frame())), true, false);
            assert_eq!(outcome.status, ProposalStatus::NotFound);
            assert!(outcome.crop_unchanged);
            let report = outcome.report.expect("report");
            assert!(report.finished && !report.found);
            assert_eq!(report.attempts.len(), 5);
            for attempt in &report.attempts {
                assert_eq!(
                    attempt.outcome,
                    AttemptOutcome::Cv(kohbor_minimap_cv::CvTerminal::ConfidenceNotAboveMinimum)
                );
                assert_eq!(attempt.cv.expect("trace").max_score_milli, 379);
            }
        }

        #[test]
        fn uniform_frame_is_not_found_before_any_scoring() {
            let outcome = search(five(|| frame(uniform_frame())), true, false);
            let report = outcome.report.expect("report");
            assert!(report
                .attempts
                .iter()
                .all(|a| a.outcome == AttemptOutcome::Cv(kohbor_minimap_cv::CvTerminal::NoEdges)));
        }

        #[test]
        fn wrong_shape_timeout_and_access_loss_are_distinct_outcomes() {
            let shaped = five(|| {
                (
                    Grab::Frame {
                        width: 100,
                        height: 100,
                        stride: 400,
                        acquired_us: 1000,
                    },
                    vec![0; 400 * 100],
                )
            });
            let report = search(shaped, true, false).report.expect("report");
            assert!(report
                .attempts
                .iter()
                .all(|a| a.outcome == AttemptOutcome::FrameShapeMismatch));

            let timeouts = five(|| (Grab::Timeout, Vec::new()));
            let report = search(timeouts, true, false).report.expect("report");
            assert!(report
                .attempts
                .iter()
                .all(|a| a.outcome == AttemptOutcome::Timeout));
            assert!(report.finished && !report.found);

            let lost = vec![(Grab::AccessLost, Vec::new())];
            let outcome = search(lost, true, false);
            let report = outcome.report.expect("report");
            assert_eq!(report.attempts.len(), 1);
            assert_eq!(report.attempts[0].outcome, AttemptOutcome::AccessLost);
            assert!(report.finished && !report.found);
            assert_eq!(outcome.status, ProposalStatus::NotFound);
        }

        #[test]
        fn occlusion_is_a_block_not_an_attempt() {
            let outcome = search(five(|| frame(nested_frame())), true, true);
            let report = outcome.report.expect("report");
            assert!(report.attempts.is_empty());
            assert_eq!(report.last_blocked, Some(Blocked::Occluded));
            assert!(
                !report.finished,
                "a blocked search has not reached a terminal outcome"
            );
            assert!(outcome.crop_unchanged);
        }

        #[test]
        fn request_level_failures_and_expired_arms_are_recorded_or_ignored() {
            let start = Instant::now();
            // No profile: ends immediately with zero attempts.
            let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
            worker.arm_stage_diagnostic(Instant::now());
            worker.config.request_proposal();
            worker.start_proposal_if_requested();
            let report = worker.stage_report().cloned().expect("report");
            assert_eq!(report.request, Some(RequestOutcome::NoProfile));
            assert!(report.finished && report.attempts.is_empty());
            let _ = std::fs::remove_dir_all(&worker.config.data_dir);

            // An arm older than the TTL does not observe the request.
            let mut worker = worker_with_profile(
                start,
                Rect {
                    x: 0,
                    y: 800,
                    width: 280,
                    height: 280,
                },
            );
            if let Some(old) =
                Instant::now().checked_sub(Duration::from_secs(stage_diag::ARM_TTL_SECS + 1))
            {
                worker.arm_stage_diagnostic(old);
                worker.config.request_proposal();
                worker.start_proposal_if_requested();
                assert!(worker.stage_report().is_none());
            }
            let _ = std::fs::remove_dir_all(&worker.config.data_dir);
        }
    }

    // ---- Presence-only vision path (DATA-005, VISION-002, ALERT-006) through the real RiskEngine ----
    // The host feeds anonymous blob counts (no track key, no identity) into kohbor-risk. These tests drive
    // analysis_tick end to end with a scripted analyzer, so the host gating and the engine rules are
    // checked together. Synthetic evidence only.

    /// Returns a fixed sequence of anonymous blob counts, one per analysis call; repeats the last.
    #[derive(Default)]
    struct ScriptedCounts {
        counts: VecDeque<usize>,
        last: usize,
    }

    impl FrameAnalyzer for ScriptedCounts {
        fn structural_check(
            &mut self,
            _bgra: &[u8],
            _width: u32,
            _height: u32,
            _stride: u32,
            _mode: StructuralMode,
        ) -> bool {
            true
        }

        fn analyze(
            &mut self,
            _bgra: &[u8],
            _width: u32,
            _height: u32,
            _stride: u32,
            _enemy: Option<Team>,
        ) -> PixelReport {
            if let Some(next) = self.counts.pop_front() {
                self.last = next;
            }
            PixelReport {
                structural_ok: true,
                enemy_blobs: (0..self.last)
                    .map(|index| Blob {
                        x_milli: 100 + 150 * index as u16,
                        y_milli: 700,
                        area: 6,
                    })
                    .collect(),
            }
        }
    }

    type PresenceWorker = CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        ScriptedCounts,
        RiskEngine,
        FakeEvents,
        MvpFrameHeaderCodec,
    >;

    type Emitted = Arc<Mutex<Vec<(String, Value)>>>;

    fn presence_worker(counts: impl IntoIterator<Item = usize>) -> (PresenceWorker, Emitted) {
        let emitted: Emitted = Arc::new(Mutex::new(Vec::new()));
        let mut worker = CaptureHostWorker::new(
            FakeFrameSource::supported(),
            WorkerServices {
                analyzer: ScriptedCounts {
                    counts: counts.into_iter().collect(),
                    last: 0,
                },
                risk: RiskEngine::new(),
                events: FakeEvents(Arc::clone(&emitted)),
                header_codec: MvpFrameHeaderCodec,
                gsi: GsiView::new(GsiSnapshot::default),
                resources: ResourceView::new(ResourceSample::default),
                capture_enabled: true,
                config: Arc::new(CaptureConfigStore::open(test_config_dir("presence"))),
                proposer: Box::new(FakeFrameProposer::default()),
            },
            Instant::now(),
        );
        worker.game_phase = Some(GamePhase::Live);
        let mut controller = FakeCaptureAccess::unvalidated(7);
        controller.validated = true;
        worker.controller = Some(controller);
        (worker, emitted)
    }

    fn in_match_gsi() -> GsiSnapshot {
        GsiSnapshot {
            team: Some("radiant".to_owned()),
            alive: Some(true),
            hp_pct: Some(100),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        }
    }

    /// One analysis tick with a healthy admitted frame acquired at `now_ms`.
    fn covered_tick(worker: &mut PresenceWorker, sequence: u64, now_ms: u64, gsi: &GsiSnapshot) {
        worker.controller.as_mut().unwrap().last_healthy_ms = Some(now_ms);
        worker
            .latest_admitted
            .replace(admitted_pixels(sequence, now_ms));
        worker.analysis_tick(now_ms, Some(gsi));
    }

    fn risk_payloads(emitted: &Emitted) -> Vec<Value> {
        lock(emitted)
            .iter()
            .filter(|(event, _)| event == "risk://state")
            .map(|(_, value)| value.clone())
            .collect()
    }

    fn has_event(payload: &Value, name: &str) -> bool {
        payload["events"]
            .as_array()
            .is_some_and(|events| events.iter().any(|event| event == name))
    }

    #[test]
    fn dec_risk_detail_anonymous_group_drop_is_never_an_admitted_alert() {
        // Five enemies seen, then three vanish together and stay gone: the anonymous rule may raise
        // its experimental alert, but with no certified identity the gate-B admission never admits,
        // so the UI-008 frame has nothing critical to show.
        let gsi = in_match_gsi();
        let counts = std::iter::repeat_n(5, 60).chain(std::iter::repeat_n(2, 400));
        let (mut worker, emitted) = presence_worker(counts);
        for (index, now_ms) in (0..=40_000_u64).step_by(100).enumerate() {
            covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
        }
        let all = risk_payloads(&emitted);
        assert!(!all.is_empty());
        for payload in &all {
            assert_eq!(payload["admitted_alert"], false, "{payload}");
        }
    }

    #[test]
    fn vision_002_coverage_loss_after_presence_manufactures_no_missing_and_no_all_clear() {
        let gsi = in_match_gsi();
        let (mut worker, emitted) = presence_worker([3; 11]);
        for (index, now_ms) in (0..=1_000_u64).step_by(100).enumerate() {
            covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
        }
        let seen = risk_payloads(&emitted);
        assert_eq!(seen.last().unwrap()["visible"], 3, "enemies were observed");
        let before_loss = seen.len();

        // The camera stops yielding valid frames: no new admitted frame and no healthy cycle. The last
        // frame stays valid coverage for its 2000 ms freshness window, then coverage turns stale and,
        // after 5000 ms, unavailable.
        for now_ms in (1_100..=3_000_u64).step_by(100) {
            worker.analysis_tick(now_ms, Some(&gsi));
        }
        let fresh_window = risk_payloads(&emitted).len();
        for now_ms in (3_100..=8_000_u64).step_by(100) {
            worker.analysis_tick(now_ms, Some(&gsi));
        }
        let all = risk_payloads(&emitted);
        assert!(
            !all[before_loss..]
                .iter()
                .any(|payload| has_event(payload, "enemy_missing")),
            "no missing episode from absent frames"
        );
        let after = &all[fresh_window..];
        assert!(!after.is_empty(), "the coverage change is published");
        for payload in after {
            assert_eq!(
                payload["visible"],
                Value::Null,
                "no count, and never 0: {payload}"
            );
            assert_eq!(payload["baseline"], Value::Null, "{payload}");
            assert_eq!(payload["vision_source"], false, "{payload}");
        }
        assert!(
            after
                .iter()
                .any(|payload| has_event(payload, "risk_unavailable")),
            "coverage becomes unavailable rather than safe"
        );
    }

    #[test]
    fn alert_006_missing_notice_is_strictly_after_5000ms_of_covered_absence_and_once_per_episode() {
        // Five covered counts of 3 build the baseline; from t=500 one enemy leaves the map. The median
        // reaches 2 at t=700, so the absence episode starts there.
        let gsi = in_match_gsi();
        let counts = std::iter::repeat_n(3, 5).chain(std::iter::repeat_n(2, 200));
        let (mut worker, emitted) = presence_worker(counts);
        let mut sequence = 0_u64;
        for now_ms in (0..=5_700_u64).step_by(100) {
            sequence += 1;
            covered_tick(&mut worker, sequence, now_ms, &gsi);
        }
        let at_5000 = risk_payloads(&emitted);
        assert!(
            !at_5000
                .iter()
                .any(|payload| has_event(payload, "enemy_missing")),
            "no threshold event at exactly 5000 ms of absence"
        );
        let mark = at_5000.len();

        sequence += 1;
        covered_tick(&mut worker, sequence, 5_701, &gsi);
        let all = risk_payloads(&emitted);
        assert!(
            all[mark..]
                .iter()
                .any(|payload| has_event(payload, "enemy_missing")),
            "an eligible event after 5000 ms"
        );

        for now_ms in (5_800..=12_000_u64).step_by(100) {
            sequence += 1;
            covered_tick(&mut worker, sequence, now_ms, &gsi);
        }
        let total = risk_payloads(&emitted)
            .iter()
            .filter(|payload| has_event(payload, "enemy_missing"))
            .count();
        assert_eq!(total, 1, "once per absence episode");
    }

    /// Drives a scripted anonymous-count scenario (`plan` is `(ticks, count)` runs at 100 ms per
    /// tick; the last count repeats) and returns what the test-only audible cue was offered, the
    /// number of `enemy_missing` notices and the number of `risk_alert` events on `risk://state`.
    fn run_group_scenario(
        plan: &[(usize, usize)],
        gsi: &GsiSnapshot,
        until_ms: u64,
    ) -> (Vec<crate::risk_test_cue::GroupMissingNotice>, usize, usize) {
        let mut counts: Vec<usize> = plan
            .iter()
            .flat_map(|&(ticks, count)| std::iter::repeat_n(count, ticks))
            .collect();
        counts.extend(std::iter::repeat_n(plan.last().map_or(0, |run| run.1), 600));
        let (mut worker, emitted) = presence_worker(counts);
        crate::risk_test_cue::take_offered_for_test();
        for (index, now_ms) in (0..=until_ms).step_by(100).enumerate() {
            covered_tick(&mut worker, index as u64 + 1, now_ms, gsi);
        }
        let payloads = risk_payloads(&emitted);
        let count = |name: &str| {
            payloads
                .iter()
                .filter(|payload| has_event(payload, name))
                .count()
        };
        (
            crate::risk_test_cue::take_offered_for_test(),
            count("enemy_missing"),
            count("risk_alert"),
        )
    }

    /// Baseline 3, two enemies leave together and stay away.
    fn run_group_missing_scenario(
        gsi: &GsiSnapshot,
        until_ms: u64,
    ) -> Vec<crate::risk_test_cue::GroupMissingNotice> {
        run_group_scenario(&[(5, 3), (400, 1)], gsi, until_ms).0
    }

    #[test]
    fn test_cue_is_never_offered_for_a_single_missing_enemy() {
        let mut gsi = in_match_gsi();
        gsi.game_clock_s = Some(612);
        let (offered, notices, alerts) = run_group_scenario(&[(5, 3), (600, 2)], &gsi, 60_000);
        assert_eq!(
            notices, 1,
            "ALERT-006 notice behaviour on risk://state is unchanged"
        );
        assert_eq!(alerts, 0, "one missing enemy is never a group alert");
        assert!(
            offered.is_empty(),
            "no sound for one missing enemy: {offered:?}"
        );
    }

    #[test]
    fn test_cue_is_offered_once_for_two_enemies_missing_together_and_never_before() {
        let mut gsi = in_match_gsi();
        gsi.game_clock_s = Some(612);
        let before = run_group_missing_scenario(&gsi, 5_500);
        assert!(
            before.is_empty(),
            "no sound at or before 5000 ms of a coordinated drop: {before:?}"
        );

        let offered = run_group_missing_scenario(&gsi, 25_000);
        assert_eq!(
            offered,
            vec![crate::risk_test_cue::GroupMissingNotice {
                game_clock_s: Some(612),
                visible: Some(1),
                baseline: Some(3),
            }],
            "one cue per group drop, with counts and clock only"
        );

        let (offered, _, alerts) = run_group_scenario(&[(5, 4), (400, 2)], &gsi, 25_000);
        assert_eq!(alerts, 1);
        assert_eq!(offered.len(), 1, "baseline 4, two leave: {offered:?}");
        assert_eq!(
            (offered[0].visible, offered[0].baseline),
            (Some(2), Some(4))
        );

        // Two enemies leave one after the other, still inside the 3 s window: one cue.
        let (offered, _, alerts) = run_group_scenario(&[(5, 3), (15, 2), (400, 1)], &gsi, 25_000);
        assert_eq!(
            (alerts, offered.len()),
            (1, 1),
            "staggered inside 3 s: {offered:?}"
        );
    }

    #[test]
    fn test_cue_is_not_offered_when_the_count_recovers_before_five_seconds() {
        let gsi = in_match_gsi();
        // Two leave at 0.5 s and the count is back at 3 s later (well under the 5 s hold).
        let (offered, _, alerts) = run_group_scenario(&[(5, 3), (40, 1), (600, 3)], &gsi, 30_000);
        assert_eq!(alerts, 0);
        assert!(offered.is_empty(), "{offered:?}");
    }

    #[test]
    fn test_cue_respects_the_thirty_second_alert_cooldown() {
        let gsi = in_match_gsi();
        // Group drop at 0.5 s (cue near 5.6 s), full recovery at 7 s, second group drop at 10 s.
        let plan = [(5, 3), (65, 1), (30, 3), (600, 1)];
        let (offered, _, alerts) = run_group_scenario(&plan, &gsi, 30_000);
        assert_eq!(
            alerts, 1,
            "second drop inside the 30 s cooldown raises no second alert"
        );
        assert_eq!(offered.len(), 1, "{offered:?}");
    }

    #[test]
    fn test_cue_is_never_offered_for_unknown_stale_or_non_live_data() {
        let stale = GsiSnapshot {
            age_ms: Some(kohbor_risk::rules::GSI_STALE_MS + 1),
            ..in_match_gsi()
        };
        let unknown_age = GsiSnapshot {
            age_ms: None,
            ..in_match_gsi()
        };
        let not_in_match = GsiSnapshot {
            in_match: false,
            ..in_match_gsi()
        };
        let pregame = GsiSnapshot {
            game_phase: Some(GamePhase::Pregame),
            ..in_match_gsi()
        };
        let no_own_hero = GsiSnapshot {
            alive: None,
            ..in_match_gsi()
        };
        let post_game = GsiSnapshot {
            game_phase: Some(GamePhase::PostGame),
            ..in_match_gsi()
        };
        for (label, gsi) in [
            ("stale", stale),
            ("unknown age", unknown_age),
            ("not in match", not_in_match),
            ("pregame", pregame),
            ("no own hero (replay or spectate)", no_own_hero),
            ("post game", post_game),
        ] {
            let offered = run_group_missing_scenario(&gsi, 25_000);
            assert!(offered.is_empty(), "{label}: {offered:?}");
        }
    }

    #[test]
    fn test_cue_guard_refuses_interrupted_coverage_and_a_missing_snapshot() {
        let output = |events: Vec<RiskEvent>| RiskOutput {
            meter: Meter::Unknown,
            gsi_source: true,
            vision_source: true,
            visible: Some(2),
            baseline: Some(3),
            events,
        };
        let gsi = in_match_gsi();
        let missing = output(vec![RiskEvent::RiskAlert]);
        assert!(group_missing_notice_for_test_cue(&missing, Coverage::Valid, Some(&gsi)).is_some());
        for coverage in [Coverage::Stale, Coverage::Unavailable] {
            assert!(group_missing_notice_for_test_cue(&missing, coverage, Some(&gsi)).is_none());
        }
        assert!(group_missing_notice_for_test_cue(&missing, Coverage::Valid, None).is_none());
        for other in [
            RiskEvent::EnemyMissing,
            RiskEvent::RiskRevision,
            RiskEvent::RiskUnavailable,
        ] {
            let quiet = output(vec![other]);
            assert!(
                group_missing_notice_for_test_cue(&quiet, Coverage::Valid, Some(&gsi)).is_none(),
                "only the count-based group risk_alert triggers the test cue (one missing enemy never does): {other:?}"
            );
        }
    }

    #[test]
    fn data_005_risk_payload_carries_only_anonymous_counts_never_position_or_identity() {
        let gsi = in_match_gsi();
        let (mut worker, emitted) = presence_worker([2, 2, 2, 2, 2, 1, 1, 1]);
        for (index, now_ms) in (0..800_u64).step_by(100).enumerate() {
            covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
        }
        let allowed = [
            "meter",
            "gsi_source",
            "vision_source",
            "sources",
            "visible",
            "baseline",
            "events",
            // DEC-RISK-DETAIL: a boolean admission state, no position or identity.
            "admitted_alert",
        ];
        let payloads = risk_payloads(&emitted);
        assert!(!payloads.is_empty());
        for payload in payloads {
            for key in payload.as_object().unwrap().keys() {
                assert!(allowed.contains(&key.as_str()), "unexpected field {key}");
            }
            let text = payload.to_string();
            for forbidden in [
                "x_milli", "y_milli", "hero", "track", "identity", "class", "hp",
            ] {
                assert!(!text.contains(forbidden), "{forbidden} in {text}");
            }
        }
    }

    #[test]
    fn data_005_unknown_enemy_team_never_counts_sightings_even_with_blobs() {
        let gsi = GsiSnapshot {
            team: None,
            ..in_match_gsi()
        };
        let (mut worker, emitted) = presence_worker([4; 6]);
        for (index, now_ms) in (0..600_u64).step_by(100).enumerate() {
            covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
        }
        let payloads = risk_payloads(&emitted);
        assert!(!payloads.is_empty());
        for payload in payloads {
            assert_eq!(payload["visible"], Value::Null, "{payload}");
            assert!(!has_event(&payload, "enemy_missing"));
        }
    }

    fn partial_roster_gate(team: &str) -> EnemyRosterGate<'_> {
        EnemyRosterGate {
            gsi_epoch: Some(9),
            memory_epoch: Some(9),
            live: true,
            in_match: true,
            fresh: true,
            team: Some(team),
        }
    }

    fn roster_with(heroes: &[(usize, &str)]) -> crate::draft_roster::SlotRoster {
        let mut roster = crate::draft_roster::SlotRoster::default();
        for (slot, hero) in heroes {
            roster.slots[*slot].hero.value = Some((*hero).to_owned());
        }
        roster
    }

    const DIRE_FIVE: [(usize, &str); 5] = [
        (5, "npc_dota_hero_axe"),
        (6, "npc_dota_hero_bane"),
        (7, "npc_dota_hero_chen"),
        (8, "npc_dota_hero_dazzle"),
        (9, "npc_dota_hero_enigma"),
    ];

    /// Evidence class: synthetic. Five known enemies come back in roster (strip) order.
    #[test]
    fn enemy_roster_returns_five_known_enemies_in_strip_order() {
        let mut heroes = DIRE_FIVE.to_vec();
        heroes.push((0, "npc_dota_hero_bex"));
        let roster = roster_with(&heroes);
        let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
        assert_eq!(
            slots,
            DIRE_FIVE
                .iter()
                .map(|(_, hero)| Some((*hero).to_owned()))
                .collect::<Vec<_>>()
        );
    }

    /// Evidence class: synthetic. One unread enemy keeps its column index as `None`.
    #[test]
    fn enemy_roster_keeps_an_unknown_slot_at_its_index() {
        let roster = roster_with(&[DIRE_FIVE[0], DIRE_FIVE[1], DIRE_FIVE[3], DIRE_FIVE[4]]);
        let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
        assert_eq!(slots.len(), 5);
        assert_eq!(slots[0].as_deref(), Some("npc_dota_hero_axe"));
        assert_eq!(slots[1].as_deref(), Some("npc_dota_hero_bane"));
        assert_eq!(slots[2], None);
        assert_eq!(slots[3].as_deref(), Some("npc_dota_hero_dazzle"));
        assert_eq!(slots[4].as_deref(), Some("npc_dota_hero_enigma"));
        // A Dire player sees the Radiant slots 0-4 in the same order.
        let roster = roster_with(&[(1, "npc_dota_hero_axe"), (4, "npc_dota_hero_bane")]);
        let slots = enemy_roster_slots(partial_roster_gate("dire"), &roster.slots).unwrap();
        assert_eq!(
            slots,
            vec![
                None,
                Some("npc_dota_hero_axe".to_owned()),
                None,
                None,
                Some("npc_dota_hero_bane".to_owned())
            ]
        );
    }

    /// Evidence class: synthetic. No known enemy, a duplicate or a malformed id is not a roster.
    #[test]
    fn enemy_roster_rejects_none_known_and_duplicates() {
        let roster = roster_with(&[(0, "npc_dota_hero_bex")]);
        assert_eq!(
            enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots),
            Err("ROSTER_UNKNOWN")
        );
        let roster = roster_with(&[(5, "npc_dota_hero_axe"), (8, "npc_dota_hero_axe")]);
        assert_eq!(
            enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots),
            Err("ROSTER_UNKNOWN")
        );
        // A malformed id is treated as unknown, not as a hero.
        let roster = roster_with(&[(5, "axe"), (6, "npc_dota_hero_bane")]);
        let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
        assert_eq!(slots[0], None);
        assert_eq!(slots[1].as_deref(), Some("npc_dota_hero_bane"));
    }

    /// Evidence class: synthetic. Every session precondition still gates the roster.
    #[test]
    fn enemy_roster_keeps_every_session_precondition() {
        let roster = roster_with(&DIRE_FIVE);
        let base = partial_roster_gate("radiant");
        assert!(enemy_roster_slots(base, &roster.slots).is_ok());
        let failing = [
            EnemyRosterGate {
                memory_epoch: Some(8),
                ..base
            },
            EnemyRosterGate {
                memory_epoch: None,
                ..base
            },
            EnemyRosterGate {
                gsi_epoch: None,
                ..base
            },
            EnemyRosterGate {
                live: false,
                ..base
            },
            EnemyRosterGate {
                in_match: false,
                ..base
            },
            EnemyRosterGate {
                fresh: false,
                ..base
            },
            EnemyRosterGate { team: None, ..base },
            EnemyRosterGate {
                team: Some("spectator"),
                ..base
            },
        ];
        for gate in failing {
            assert_eq!(
                enemy_roster_slots(gate, &roster.slots),
                Err("ROSTER_UNKNOWN"),
                "{gate:?}"
            );
        }
    }

    /// Evidence class: synthetic. Roster-state counts and masks carry slot numbers only.
    #[test]
    fn roster_state_counts_sides_and_masks_unknown_and_abstained_slots() {
        let roster = roster_with(&[
            (0, "npc_dota_hero_bex"),
            (1, "npc_dota_hero_axe"),
            (5, "npc_dota_hero_bane"),
            (6, "npc_dota_hero_chen"),
            (7, "npc_dota_hero_dazzle"),
            (9, "npc_dota_hero_enigma"),
        ]);
        let mut readings: Vec<Option<crate::scoreboard_reader::ScoreboardHero>> = (0..10)
            .map(|_| {
                Some(crate::scoreboard_reader::ScoreboardHero {
                    hero_id: "npc_dota_hero_x".to_owned(),
                    confidence: 1.0,
                })
            })
            .collect();
        readings[8] = None;
        readings[3] = None;
        let state = RosterState::new(&roster.slots, &readings);
        assert_eq!(state.radiant_known, 2);
        assert_eq!(state.dire_known, 4);
        assert_eq!(
            state.unknown_mask,
            (1 << 2) | (1 << 3) | (1 << 4) | (1 << 8)
        );
        assert_eq!(state.abstained_mask, (1 << 3) | (1 << 8));
        assert_eq!(state.enemy_known("radiant"), Some(4));
        assert_eq!(state.enemy_known("dire"), Some(2));
        assert_eq!(state.enemy_known("spectator"), None);
    }

    /// Evidence class: synthetic. The roster-state line needs a confirmed panel, waits 5 s
    /// between lines, stops at 120 per session and starts over for a new session.
    #[test]
    fn roster_state_log_is_rate_limited_per_session() {
        let start = Instant::now();
        let mut log = RosterStateLog::default();
        assert!(!log.admit(1, false, start));
        assert!(log.admit(1, true, start));
        assert!(!log.admit(1, true, start + Duration::from_secs(4)));
        assert!(log.admit(1, true, start + Duration::from_secs(5)));
        for step in 2..200u64 {
            log.admit(1, true, start + Duration::from_secs(5 * step));
        }
        assert_eq!(log.emitted, ROSTER_STATE_MAX);
        assert!(!log.admit(1, true, start + Duration::from_secs(5_000)));
        assert!(log.admit(2, true, start + Duration::from_secs(5_000)));
        assert_eq!(log.emitted, 1);
    }

    /// Evidence class: synthetic. The unconfirmed slot-scores line needs scored rows, waits 5 s
    /// between lines, stops at 60 per session and starts over for a new session.
    #[test]
    fn slot_scores_log_is_rate_limited_per_session() {
        let start = Instant::now();
        let mut log = SlotScoresLog::default();
        assert!(!log.admit(1, 0, false, start));
        assert_eq!(log.emitted(false), 0);
        assert!(log.admit(1, 10, false, start));
        assert!(!log.admit(1, 10, false, start + Duration::from_millis(4_999)));
        assert!(log.admit(1, 10, false, start + Duration::from_secs(5)));
        for step in 2..200u64 {
            log.admit(1, 10, false, start + Duration::from_secs(5 * step));
        }
        assert_eq!(log.emitted(false), SLOT_SCORES_UNCONFIRMED_MAX);
        assert_eq!(SLOT_SCORES_UNCONFIRMED_MAX, 60);
        assert_eq!(log.emitted(true), 0);
        assert!(!log.admit(1, 10, false, start + Duration::from_secs(5_000)));
        assert!(log.admit(2, 10, false, start + Duration::from_secs(5_000)));
        assert_eq!(log.emitted(false), 1);
    }

    /// Evidence class: synthetic. The 2026-12-10 20:11 match: false openings used the whole
    /// unconfirmed budget, yet a confirmed read later in the session (and right after an
    /// unconfirmed line) is still admitted, because the kinds have separate budgets and spacing.
    #[test]
    fn slot_scores_confirmed_line_is_not_starved_by_unconfirmed_lines() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut log = SlotScoresLog::default();
        for step in 0..SLOT_SCORES_UNCONFIRMED_MAX as u64 {
            assert!(log.admit(1, 10, false, at(5 * step)));
        }
        let last = 5 * (SLOT_SCORES_UNCONFIRMED_MAX as u64 - 1);
        assert!(
            !log.admit(1, 10, false, at(last + 5)),
            "unconfirmed budget used up"
        );
        // Same instant as the last unconfirmed line: spacing is per kind.
        assert!(log.admit(1, 10, true, at(last)));
        assert_eq!(log.emitted(true), 1);
        assert_eq!(log.emitted(false), SLOT_SCORES_UNCONFIRMED_MAX);
        // A confirmed read without scored rows still uses no budget.
        assert!(!log.admit(1, 0, true, at(last + 100)));
        assert_eq!(log.emitted(true), 1);
    }

    /// Evidence class: synthetic. Confirmed lines wait 5 s between them (independent of
    /// unconfirmed ones), stop at 30 per session and start over for a new session.
    #[test]
    fn slot_scores_confirmed_budget_is_capped_and_spaced() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut log = SlotScoresLog::default();
        assert!(log.admit(1, 10, true, at(0)));
        assert!(!log.admit(1, 10, true, at(4_999)), "confirmed spacing");
        assert!(
            log.admit(1, 10, false, at(1_000)),
            "unconfirmed not held by confirmed"
        );
        assert!(!log.admit(1, 10, false, at(5_999)), "unconfirmed spacing");
        assert!(log.admit(1, 10, true, at(5_000)));
        for step in 2..200u64 {
            log.admit(1, 10, true, at(5_000 * step));
        }
        assert_eq!(log.emitted(true), SLOT_SCORES_CONFIRMED_MAX);
        assert_eq!(SLOT_SCORES_CONFIRMED_MAX, 30);
        assert!(!log.admit(1, 10, true, at(5_000_000)));
        assert_eq!(log.emitted(false), 1);
        assert!(
            log.admit(1, 10, false, at(5_000_000)),
            "unconfirmed budget unaffected"
        );
        assert!(log.admit(2, 10, true, at(5_000_000)));
        assert_eq!((log.emitted(true), log.emitted(false)), (1, 0));
    }

    /// Evidence class: synthetic. An unconfirmed read where all 10 rows abstain (the 2026-12-10
    /// 16:12 match) is admitted (from the unconfirmed budget), and the merge keeps abstain
    /// codes (no row turns into code 3).
    #[test]
    fn slot_scores_are_admitted_for_unconfirmed_all_abstain_reads() {
        use crate::scoreboard_reader::{SlotScore, SlotScoreReason as R};
        let abstain = SlotScore {
            best: Some(0.41),
            margin: Some(0.03),
            reason: R::BelowThreshold,
            flat: false,
        };
        let none: Vec<Option<String>> = vec![None; 10];
        let scores = slot_scores_after_merge(vec![abstain; 10], true, &none);
        assert!(scores.iter().all(|s| s.reason == R::BelowThreshold));
        let start = Instant::now();
        let mut log = SlotScoresLog::default();
        assert!(log.admit(7, scores.len(), false, start));
        assert!(!log.admit(7, scores.len(), false, start + Duration::from_secs(1)));
        assert!(log.admit(7, scores.len(), false, start + Duration::from_secs(5)));
        assert_eq!(log.emitted(false), 2);
        let line = crate::scoreboard_reader::encode_slot_scores(&scores);
        assert_eq!(line.reasons, "1111111111");
        assert_eq!(line.best_x100, "41,41,41,41,41,41,41,41,41,41");
        assert_eq!(line.second_x100, "38,38,38,38,38,38,38,38,38,38");
    }

    /// Evidence class: synthetic. A row the matcher accepted but the roster did not take from
    /// this read is coded 3; other codes and an unmerged read are left alone.
    #[test]
    fn slot_scores_mark_roster_rejected_rows_only_after_a_merge() {
        use crate::scoreboard_reader::{SlotScore, SlotScoreReason as R};
        let row = |reason| SlotScore {
            best: Some(0.9),
            margin: Some(0.2),
            reason,
            flat: false,
        };
        let scores = vec![row(R::ReadOk), row(R::ReadOk), row(R::BelowThreshold)];
        let confirmed = vec![Some("a".to_owned()), None, None];
        let reasons = |scores: Vec<SlotScore>| scores.iter().map(|s| s.reason).collect::<Vec<_>>();
        assert_eq!(
            reasons(slot_scores_after_merge(scores.clone(), true, &confirmed)),
            vec![R::ReadOk, R::RosterRejected, R::BelowThreshold]
        );
        assert_eq!(
            reasons(slot_scores_after_merge(scores, false, &confirmed)),
            vec![R::ReadOk, R::ReadOk, R::BelowThreshold]
        );
    }

    /// Evidence class: synthetic. Only rows coded 3 whose slot holds a DIFFERENT hero are
    /// conflicts; duplicates (slot empty), agreements and other codes are not.
    #[test]
    fn roster_conflicts_are_reason_3_rows_held_by_another_hero() {
        use crate::scoreboard_reader::{ScoreboardHero, SlotScore, SlotScoreReason as R};
        let row = |reason, best| SlotScore {
            best: Some(best),
            margin: Some(0.38),
            reason,
            flat: false,
        };
        let read = |id: &str| {
            Some(ScoreboardHero {
                hero_id: id.to_owned(),
                confidence: 0.93,
            })
        };
        let scores = vec![
            row(R::ReadOk, 0.9),          // agreed
            row(R::RosterRejected, 0.93), // conflict
            row(R::RosterRejected, 0.88), // duplicate: slot empty
            row(R::BelowThreshold, 0.5),  // abstained, slot held
            row(R::RosterRejected, 0.91), // reason 3 but same hero held: not a conflict
        ];
        let readings = vec![read("a"), read("b"), read("c"), None, read("e")];
        let held = vec![Some("a"), Some("x"), None, Some("d"), Some("e")];
        let conflicts = roster_conflicts(&scores, &readings, &held);
        assert_eq!(
            conflicts,
            vec![RosterConflict {
                row: 1,
                held_hero_id: "x".to_owned(),
                read_hero_id: "b".to_owned(),
                best: 0.93,
                margin: 0.38,
            }]
        );
        // Short inputs never panic.
        assert!(roster_conflicts(&scores, &readings[..1], &held).is_empty());
    }

    /// Evidence class: synthetic. Conflict lines: one per row per 30 s (other rows independent),
    /// at most 20 per session, counters reset for a new session.
    #[test]
    fn roster_conflict_log_is_rate_limited_per_row_and_session() {
        let start = Instant::now();
        let mut log = RosterConflictLog::default();
        assert!(log.admit(1, 1, start));
        assert!(!log.admit(1, 1, start + Duration::from_millis(29_999)));
        assert!(log.admit(1, 2, start + Duration::from_secs(1)));
        assert!(log.admit(1, 1, start + Duration::from_secs(30)));
        assert!(!log.admit(1, crate::draft_bar::SLOT_COUNT, start));
        assert_eq!(log.emitted, 3);
        for step in 2..100u64 {
            log.admit(1, 0, start + Duration::from_secs(30 * step));
        }
        assert_eq!(log.emitted, ROSTER_CONFLICT_MAX);
        assert_eq!(ROSTER_CONFLICT_MAX, 20);
        assert!(!log.admit(1, 9, start + Duration::from_secs(10_000)));
        assert!(log.admit(2, 1, start + Duration::from_secs(10_000)));
        assert_eq!(log.emitted, 1);
    }

    /// Evidence class: synthetic. Array log values are dropped by the logger, so the false-open
    /// rows are joined into one string.
    #[test]
    fn join_csv_keeps_negative_markers() {
        assert_eq!(join_csv(&[12, -1, 3]), "12,-1,3");
        assert_eq!(join_csv(&[]), "");
    }
}

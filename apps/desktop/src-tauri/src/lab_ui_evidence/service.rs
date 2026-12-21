//! Dependency-injected worker service for LAB-003 UI evidence sets.

use super::budget::{
    BudgetConfig, BudgetEvent, BudgetOutcome, BudgetState, PendingSet, SkipReason, TriggerRequest,
};
use super::config::{effective_enabled, ConfigLoad, Effective, EffectiveSource, UiEvidenceConfig};
use super::ids::{ArtifactId, EvidenceId, EvidenceSequence, RandomSource, RunId};
use super::index::{self, IndexWriter};
use super::ledger::{CapDecision, CapLedger, DEFAULT_RUN_CAP_BYTES, DEFAULT_TOTAL_CAP_BYTES};
use super::model::{
    self, Agreement, AgreementRecord, ArtifactMethod, ArtifactRecord, ArtifactRole, BudgetRecord,
    BuildFeatures, BuildProfile, BuildRecord, ConfigRecord, ContainedRole, DotaProcessState,
    DotaStateRecord, DotaWindowState, ExeSha256State, FullscreenHint, HostCaptureRecord,
    HostGsiRecord, HostPhase, HostStateRecord, IndexLine, KohborWindowRecord, LedgerRecord,
    LogRecord, MachineRecord, Nullable, OverlayStateRecord, PhaseSince, PriorRunRecord, Rect,
    RendererReportState, RendererStateRecord, RunBudgetWhich, RunRecord, SetRecord, Size,
    StateRecord, SteamStateRecord, SwitchEnvironment, SwitchesRecord, TimingRecord, TopologyClass,
    TriggerKind, TriggerSource, UiEvidenceEnabledBy, UnavailableReason, UnavailableRecord,
    WindowState, EVIDENCE_ROLE_TEXT, EVIDENCE_TEXT, REDACTION_TEXT,
};
use super::screen_copy::{self, CopiedFrame, CopyRequest, EncodedImage, ScreenSource};
use super::topology::{
    self, ControlWindowFact, DotaWindowFact, QueryError, TopologySnapshot, TopologySource,
    TopologyTracker,
};
use super::view_capture::{self, ViewImage, ViewSource, VIEW_TIMEOUT_MS};
use super::viewer::{self, ViewerRun, ViewerRunEnd, ViewerSet, VIEWER_FILE_NAME};
use serde::Serialize;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const QUEUE: usize = 8;
const SET_METADATA_BOUND: u64 = 256 * 1024;
const INDEX_AND_CLOSE_BOUND: u64 = 64 * 1024;
const RUN_START_BOUND_BYTES: u64 = 64 * 1024;
const PNG_PER_PIXEL_OVERHEAD: u64 = 64 * 1024;
const RENDERER_STALE_MS: u64 = 7_500;
const SETS_DIR_NAME: &str = "sets";
const RUNS_DIR_NAME: &str = "runs";
const LEDGER_FILE_NAME: &str = "ledger.json";

type IndexSink = IndexWriter<Box<dyn Write + Send>>;

mod helpers;
mod worker;
use helpers::*;
use worker::{EvidenceStore, FsEvidenceStore, Worker};

static GLOBAL_HANDLE: OnceLock<Handle> = OnceLock::new();

pub(crate) trait Clock: super::budget::MonotonicClock + Send + Sync {
    fn wall_utc(&self) -> String;
    fn unix_ms(&self) -> u64;
}

pub(crate) struct SystemClock {
    origin: Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl super::budget::MonotonicClock for SystemClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

impl Clock for SystemClock {
    fn wall_utc(&self) -> String {
        format_utc(self.unix_ms())
    }

    fn unix_ms(&self) -> u64 {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
    }
}

fn format_utc(unix_ms: u64) -> String {
    let Ok(seconds) = i64::try_from(unix_ms / 1_000) else {
        return "1970-01-01T00:00:00.000Z".to_owned();
    };
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    let hour = seconds_of_day / 3_600;
    let minute = seconds_of_day.rem_euclid(3_600) / 60;
    let second = seconds_of_day.rem_euclid(60);
    let millis = unix_ms % 1_000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

pub(crate) trait HostFactsSource: Send + Sync {
    fn host_facts(&self) -> HostFacts;
    fn renderer_report(&self) -> RendererReport;
}

#[derive(Clone, Debug)]
pub(crate) struct HostFacts {
    pub(crate) phase: Option<HostPhase>,
    pub(crate) phase_age_ms: Option<u64>,
    pub(crate) session_epoch: Option<u64>,
    pub(crate) draft_screen: Option<model::DraftScreen>,
    pub(crate) gsi: Option<HostGsiRecord>,
    pub(crate) steam: Option<SteamStateRecord>,
    pub(crate) capture: Option<HostCaptureRecord>,
    pub(crate) game_clock_s: Option<i64>,
    pub(crate) control: Option<ControlFacts>,
    pub(crate) dota: Option<DotaFacts>,
    /// Derived from KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE, which the host can always read.
    /// W6b must provide this required host fact rather than treating it as unknown.
    pub(crate) overlays_visible_to_capture: bool,
    /// `None` is treated as names displayed for all Kohbor-side images.
    pub(crate) player_names_displayed: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ControlFacts {
    pub(crate) client_rect: Option<Rect>,
    pub(crate) inner_size: Option<Size>,
    pub(crate) scale_factor: Option<f64>,
    pub(crate) foreground: Option<bool>,
    pub(crate) maximized: Option<bool>,
    pub(crate) spans_monitors: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DotaFacts {
    pub(crate) process_state: Option<DotaProcessState>,
    pub(crate) window_state: Option<DotaWindowState>,
    pub(crate) fullscreen_hint: Option<FullscreenHint>,
    pub(crate) foreground: Option<bool>,
    pub(crate) occluded: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct RendererReport {
    pub(crate) age_ms: Option<u64>,
    pub(crate) record: Option<RendererStateRecord>,
}

#[derive(Clone, Debug)]
pub(crate) struct BuildInfo {
    pub(crate) app_version: String,
    pub(crate) git_sha_short: Option<String>,
    pub(crate) git_dirty: Option<bool>,
    pub(crate) source_revision_full: Option<String>,
    pub(crate) build_date: Option<String>,
    pub(crate) profile: BuildProfile,
    pub(crate) exe_sha256: Option<String>,
    pub(crate) exe_bytes: Option<u64>,
    pub(crate) machine_tag: Option<String>,
    pub(crate) os_build: Option<String>,
    pub(crate) environment: SwitchEnvironment,
    pub(crate) minimap_recorder_enabled: Option<bool>,
    pub(crate) debug_clips_enabled: bool,
}

#[derive(Clone)]
pub(crate) struct ServiceDeps {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn RandomSource + Send + Sync>,
    pub(crate) topology: Arc<dyn TopologySource + Send + Sync>,
    pub(crate) screen: Arc<dyn ScreenSource + Send + Sync>,
    pub(crate) view: Arc<dyn ViewSource + Send + Sync>,
    pub(crate) host_facts: Arc<dyn HostFactsSource>,
    pub(crate) root: PathBuf,
    pub(crate) build: BuildInfo,
    pub(crate) set_priority: fn(),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StatusSnapshot {
    pub(crate) enabled: bool,
    pub(crate) source: String,
    pub(crate) environment_notice: Option<String>,
    pub(crate) run_id: Option<String>,
    pub(crate) sets_saved: u64,
    pub(crate) bytes_this_run: u64,
    pub(crate) total_bytes: u64,
    pub(crate) total_cap_bytes: u64,
    pub(crate) skip_counts: BTreeMap<String, u64>,
    pub(crate) last_error: Option<String>,
    pub(crate) internal_error_count: u64,
    pub(crate) last_set_time: Option<String>,
    pub(crate) current_topology_class: Option<String>,
    pub(crate) run_budget_reached: bool,
    pub(crate) cap_reached: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LogLevel {
    Info,
    Warn,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LogField {
    pub(crate) key: &'static str,
    pub(crate) value: String,
}

pub(crate) trait LogSink: Send + Sync {
    fn write(&self, level: LogLevel, event: &'static str, fields: &[LogField]);
}

pub(crate) struct NullLog;

impl LogSink for NullLog {
    fn write(&self, _level: LogLevel, _event: &'static str, _fields: &[LogField]) {}
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SubmitResult {
    Accepted,
    Busy,
    Disabled,
    Invalid,
    Stopped,
    NoService,
}

enum Message {
    Trigger(TriggerRequest),
    Stop,
    #[cfg(test)]
    SeedBudgetForTest(Box<BudgetState>),
}

struct SharedStatus {
    snapshot: RwLock<StatusSnapshot>,
    busy_skips: AtomicU64,
    busy_reflected: AtomicU64,
}

struct Control {
    // Sequentially consistent admission/count operations make Stop a barrier for accepted sends.
    accepting: AtomicBool,
    submissions_in_flight: AtomicUsize,
    join: Mutex<Option<JoinHandle<()>>>,
}

struct SubmissionPermit<'a> {
    in_flight: &'a AtomicUsize,
}

impl Drop for SubmissionPermit<'_> {
    fn drop(&mut self) {
        let _ = self
            .in_flight
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                Some(count.saturating_sub(1))
            });
    }
}

#[derive(Clone)]
pub(crate) struct Handle {
    sender: SyncSender<Message>,
    shared: Arc<SharedStatus>,
    control: Arc<Control>,
}

impl Handle {
    /// A bounded, non-blocking hand-over. Queue-full skips are recorded atomically and logged by
    /// the worker after it next drains the queue.
    pub(crate) fn submit(&self, request: TriggerRequest) -> SubmitResult {
        if !self.control.accepting.load(Ordering::SeqCst) {
            return SubmitResult::Stopped;
        }
        let request = match sanitize_request(request) {
            Some(request) => request,
            None => return SubmitResult::Invalid,
        };
        if self
            .control
            .submissions_in_flight
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                count.checked_add(1)
            })
            .is_err()
        {
            return SubmitResult::Stopped;
        }
        let permit = SubmissionPermit {
            in_flight: &self.control.submissions_in_flight,
        };
        if !self.control.accepting.load(Ordering::SeqCst) {
            drop(permit);
            return SubmitResult::Stopped;
        }
        let result = match self.sender.try_send(Message::Trigger(request)) {
            Ok(()) => SubmitResult::Accepted,
            Err(TrySendError::Full(_)) => {
                let _ = self.shared.busy_skips.fetch_update(
                    Ordering::AcqRel,
                    Ordering::Acquire,
                    |count| Some(count.saturating_add(1)),
                );
                SubmitResult::Busy
            }
            Err(TrySendError::Disconnected(_)) => SubmitResult::Stopped,
        };
        drop(permit);
        result
    }

    pub(crate) fn status(&self) -> StatusSnapshot {
        let mut status = self
            .shared
            .snapshot
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let busy = self.shared.busy_skips.load(Ordering::Acquire);
        let reflected = self.shared.busy_reflected.load(Ordering::Acquire);
        let pending = busy.saturating_sub(reflected);
        if pending > 0 {
            let key = skip_name(SkipReason::Busy).to_owned();
            let count = status.skip_counts.get(&key).copied().unwrap_or(0);
            status
                .skip_counts
                .insert(key, count.saturating_add(pending));
        }
        status
    }

    /// Stop admissions, queue a stop behind already accepted triggers, and join the worker.
    pub(crate) fn shutdown(&self) {
        if self.control.accepting.swap(false, Ordering::SeqCst) {
            while self.control.submissions_in_flight.load(Ordering::SeqCst) != 0 {
                thread::yield_now();
            }
            let _ = self.sender.send(Message::Stop);
        }
        let join = self
            .control
            .join
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(join) = join {
            if join.join().is_err() {
                set_last_error(&self.shared, "worker_panicked");
            }
        }
    }
}

pub(crate) fn start(
    config: UiEvidenceConfig,
    effective: Effective,
    deps: ServiceDeps,
    log: Arc<dyn LogSink>,
) -> Result<Option<Handle>, StartError> {
    if !effective.enabled {
        return Ok(None);
    }
    start_with_store(
        config,
        effective,
        deps,
        log,
        Arc::new(FsEvidenceStore),
        BudgetConfig::default(),
    )
    .map(Some)
}

/// Starts from the saved configuration and an injected launch environment value.
pub(crate) fn start_loaded(
    load: ConfigLoad,
    environment_value: Option<&str>,
    deps: ServiceDeps,
    log: Arc<dyn LogSink>,
) -> Result<Option<Handle>, StartError> {
    let problem = load.problem.map(|problem| problem.code());
    let effective = effective_enabled(load.config.enabled, environment_value);
    let handle = start(load.config, effective, deps, log)?;
    if let (Some(handle), Some(problem)) = (handle.as_ref(), problem) {
        set_last_error(&handle.shared, problem);
    }
    Ok(handle)
}

pub(crate) fn install(handle: Handle) -> Result<(), Handle> {
    GLOBAL_HANDLE.set(handle)
}

pub(crate) fn get() -> Option<Handle> {
    GLOBAL_HANDLE.get().cloned()
}

pub(crate) fn submit(request: TriggerRequest) -> SubmitResult {
    match GLOBAL_HANDLE.get() {
        Some(handle) => handle.submit(request),
        None => SubmitResult::NoService,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StartError {
    WorkerThreadUnavailable,
}

impl StartError {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::WorkerThreadUnavailable => "worker_thread_unavailable",
        }
    }
}

fn start_with_store(
    config: UiEvidenceConfig,
    effective: Effective,
    deps: ServiceDeps,
    log: Arc<dyn LogSink>,
    store: Arc<dyn EvidenceStore>,
    budget_config: BudgetConfig,
) -> Result<Handle, StartError> {
    let (sender, receiver) = mpsc::sync_channel(QUEUE);
    let startup_error = worker::startup_root_error(&deps.root);
    let source = match effective.source {
        EffectiveSource::SavedSetting => "saved_setting",
        EffectiveSource::Environment => "environment",
    };
    let environment_notice = effective.status_notice().map(str::to_owned);
    let shared = Arc::new(SharedStatus {
        snapshot: RwLock::new(StatusSnapshot {
            enabled: effective.enabled,
            source: source.to_owned(),
            environment_notice,
            last_error: startup_error.map(str::to_owned),
            total_cap_bytes: DEFAULT_TOTAL_CAP_BYTES,
            ..StatusSnapshot::default()
        }),
        busy_skips: AtomicU64::new(0),
        busy_reflected: AtomicU64::new(0),
    });
    let worker_shared = Arc::clone(&shared);
    let join = thread::Builder::new()
        .name(view_capture::EVIDENCE_WORKER_THREAD_NAME.to_owned())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let worker = Worker::new(
                    config.normalize(),
                    effective,
                    deps,
                    log,
                    store,
                    Arc::clone(&worker_shared),
                    budget_config,
                );
                worker.run(receiver);
            }));
            if result.is_err() {
                set_last_error(&worker_shared, "worker_panicked");
            }
        })
        .map_err(|_| StartError::WorkerThreadUnavailable)?;
    Ok(Handle {
        sender,
        shared,
        control: Arc::new(Control {
            accepting: AtomicBool::new(true),
            submissions_in_flight: AtomicUsize::new(0),
            join: Mutex::new(Some(join)),
        }),
    })
}

fn set_last_error(shared: &SharedStatus, code: &str) {
    let mut status = shared
        .snapshot
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    status.last_error = Some(code.to_owned());
}

#[cfg(test)]
mod tests;

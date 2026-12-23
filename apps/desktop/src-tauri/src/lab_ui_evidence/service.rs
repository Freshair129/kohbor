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
use super::observer::{ObserverFailureSink, ObserverHandle};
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
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const QUEUE: usize = 8;
const SET_METADATA_BOUND: u64 = 256 * 1024;
const INDEX_AND_CLOSE_BOUND: u64 = 64 * 1024;
const RUN_START_BOUND_BYTES: u64 = 64 * 1024;
const PNG_PER_PIXEL_OVERHEAD: u64 = 64 * 1024;
const RENDERER_STALE_MS: u64 = 7_500;
const UI_EVIDENCE_OBSERVER_FAILED: &str = "UI_EVIDENCE_OBSERVER_FAILED";
const OBSERVER_UNINSTALL_JOIN_TIMEOUT: Duration = Duration::from_secs(5);
const SETS_DIR_NAME: &str = "sets";
const RUNS_DIR_NAME: &str = "runs";
const LEDGER_FILE_NAME: &str = "ledger.json";

type IndexSink = IndexWriter<Box<dyn Write + Send>>;

mod helpers;
mod worker;
use helpers::*;
use worker::{EvidenceStore, FsEvidenceStore, Worker};

static GLOBAL_SLOT: ServiceSlot = ServiceSlot::new();
static VIEWER_STALE: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
pub(crate) static GLOBAL_SLOT_TEST_LOCK: Mutex<()> = Mutex::new(());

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

impl BuildInfo {
    /// The build fields every Lab record carries (LAB-003, LAB-004).
    pub(crate) fn record(&self) -> BuildRecord {
        let sha_known = self.git_sha_short.is_some() && self.git_dirty.is_some();
        BuildRecord {
            app_version: self.app_version.clone(),
            git_sha_short: Nullable(self.git_sha_short.clone().filter(|_| sha_known)),
            git_dirty: Nullable(self.git_dirty.filter(|_| sha_known)),
            source_revision_full: Nullable(self.source_revision_full.clone()),
            build_date: Nullable(self.build_date.clone()),
            profile: self.profile,
            features: BuildFeatures {
                lab: true,
                demo: true,
            },
            exe_sha256: Nullable(self.exe_sha256.clone()),
            exe_sha256_state: if self.exe_sha256.is_some() {
                ExeSha256State::Hashed
            } else {
                ExeSha256State::Unreadable
            },
            exe_bytes: Nullable(self.exe_bytes),
        }
    }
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
    pub(crate) observer_error: Option<String>,
    pub(crate) internal_error_count: u64,
    pub(crate) last_set_time: Option<String>,
    pub(crate) current_topology_class: Option<String>,
    pub(crate) run_budget_reached: bool,
    pub(crate) cap_reached: bool,
    pub(crate) viewer_stale: bool,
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
    Spacing,
    RunBudgetReached,
    Disabled,
    Invalid,
    Stopped,
    NoService,
}

impl SubmitResult {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Busy => "busy",
            Self::Spacing => "spacing",
            Self::RunBudgetReached => "run_budget_reached",
            Self::Disabled => "disabled",
            Self::Invalid => "invalid",
            Self::Stopped => "stopped",
            Self::NoService => "no_service",
        }
    }
}

/// Replaceable process-wide service slot. Submissions take the atomic off path first and then a
/// non-blocking read lock; lifecycle commands may briefly take the write lock to swap handles.
struct ServiceSlot {
    installed: AtomicBool,
    handle: RwLock<Option<Handle>>,
    busy_skips: AtomicU64,
}

impl ServiceSlot {
    const fn new() -> Self {
        Self {
            installed: AtomicBool::new(false),
            handle: RwLock::new(None),
            busy_skips: AtomicU64::new(0),
        }
    }

    #[cfg(test)]
    fn install(&self, handle: Handle) -> Option<Handle> {
        let mut slot = self
            .handle
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous = slot.replace(handle);
        self.busy_skips.store(0, Ordering::Release);
        self.installed.store(true, Ordering::Release);
        previous
    }

    fn install_if_empty(&self, handle: Handle) -> Result<(), Handle> {
        let mut slot = self
            .handle
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            return Err(handle);
        }
        *slot = Some(handle);
        self.busy_skips.store(0, Ordering::Release);
        self.installed.store(true, Ordering::Release);
        Ok(())
    }

    fn uninstall(&self) -> Option<Handle> {
        // Close the fast path before waiting for the short slot lock. A submit which already
        // holds a read guard can finish its try_send; shutdown then drains that accepted send.
        self.installed.store(false, Ordering::Release);
        let mut slot = self
            .handle
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous = slot.take();
        self.installed.store(false, Ordering::Release);
        self.busy_skips.store(0, Ordering::Release);
        previous
    }

    fn get(&self) -> Option<Handle> {
        if !self.installed.load(Ordering::Acquire) {
            return None;
        }
        self.handle
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn try_submit(&self, request: TriggerRequest) -> SubmitResult {
        if !self.installed.load(Ordering::Acquire) {
            return SubmitResult::NoService;
        }
        match self.handle.try_read() {
            Ok(slot) => slot
                .as_ref()
                .map_or(SubmitResult::NoService, |handle| handle.submit(request)),
            Err(std::sync::TryLockError::Poisoned(error)) => error
                .into_inner()
                .as_ref()
                .map_or(SubmitResult::NoService, |handle| handle.submit(request)),
            Err(std::sync::TryLockError::WouldBlock) => {
                increment(&self.busy_skips);
                SubmitResult::Busy
            }
        }
    }

    fn try_submit_manual(&self) -> SubmitResult {
        if !self.installed.load(Ordering::Acquire) {
            return SubmitResult::NoService;
        }
        match self.handle.try_read() {
            Ok(slot) => slot
                .as_ref()
                .map_or(SubmitResult::NoService, Handle::submit_manual_now),
            Err(std::sync::TryLockError::Poisoned(error)) => error
                .into_inner()
                .as_ref()
                .map_or(SubmitResult::NoService, Handle::submit_manual_now),
            Err(std::sync::TryLockError::WouldBlock) => {
                increment(&self.busy_skips);
                SubmitResult::Busy
            }
        }
    }

    fn status(&self) -> Option<StatusSnapshot> {
        let handle = self.get()?;
        let mut status = handle.status();
        let busy = self.busy_skips.load(Ordering::Acquire);
        if busy > 0 {
            let count = status.skip_counts.get("busy").copied().unwrap_or(0);
            status
                .skip_counts
                .insert("busy".to_owned(), count.saturating_add(busy));
        }
        Some(status)
    }
}

fn increment(counter: &AtomicU64) {
    let _ = counter.fetch_update(Ordering::AcqRel, Ordering::Acquire, |value| {
        Some(value.saturating_add(1))
    });
}

struct ManualAdmission<'a>(&'a AtomicBool);

impl Drop for ManualAdmission<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct ManualGate {
    busy: AtomicBool,
    has_accepted: AtomicBool,
    last_accepted_ms: AtomicU64,
    accepted: AtomicU64,
    spacing_skips: AtomicU64,
    budget_skips: AtomicU64,
    origin: Instant,
}

impl ManualGate {
    fn new() -> Self {
        Self {
            busy: AtomicBool::new(false),
            has_accepted: AtomicBool::new(false),
            last_accepted_ms: AtomicU64::new(0),
            accepted: AtomicU64::new(0),
            spacing_skips: AtomicU64::new(0),
            budget_skips: AtomicU64::new(0),
            origin: Instant::now(),
        }
    }
}

enum Message {
    Trigger(TriggerRequest),
    DeleteRun {
        run_id: RunId,
        reply: mpsc::SyncSender<Result<RemovedRun, &'static str>>,
    },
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
    stop_sent: AtomicBool,
    shutdown_gate: Mutex<()>,
    join: Mutex<Option<JoinHandle<()>>>,
    observer: Mutex<Option<ObserverHandle>>,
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
    manual_gate: Arc<ManualGate>,
    started_mono_ms: u64,
}

impl Handle {
    pub(crate) fn started_mono_ms(&self) -> u64 {
        self.started_mono_ms
    }

    pub(crate) fn attach_observer(&self, observer: ObserverHandle) -> Result<(), ObserverHandle> {
        let mut slot = self
            .control
            .observer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            Err(observer)
        } else {
            *slot = Some(observer);
            Ok(())
        }
    }

    pub(crate) fn observer_failure_sink(&self) -> ObserverFailureSink {
        let shared = Arc::downgrade(&self.shared);
        Arc::new(move || {
            if let Some(shared) = shared.upgrade() {
                mark_observer_failed(&shared);
            }
        })
    }

    fn stop_observer_until(&self, deadline: Option<Instant>) -> bool {
        let mut slot = self
            .control
            .observer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(observer) = slot.as_mut() else {
            return true;
        };
        let stopped = match deadline {
            Some(deadline) => {
                observer.shutdown_timeout(deadline.saturating_duration_since(Instant::now()))
            }
            None => {
                observer.shutdown();
                true
            }
        };
        if stopped {
            slot.take();
        }
        stopped
    }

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
        let spacing = self.manual_gate.spacing_skips.load(Ordering::Acquire);
        if spacing > 0 {
            let count = status.skip_counts.get("spacing").copied().unwrap_or(0);
            status
                .skip_counts
                .insert("spacing".to_owned(), count.saturating_add(spacing));
        }
        let manual_budget = self.manual_gate.budget_skips.load(Ordering::Acquire);
        if manual_budget > 0 {
            let count = status.skip_counts.get("manual_sets").copied().unwrap_or(0);
            status.skip_counts.insert(
                "manual_sets".to_owned(),
                count.saturating_add(manual_budget),
            );
        }
        if self.manual_gate.accepted.load(Ordering::Acquire) >= super::budget::MANUAL_SET_CAP {
            status.run_budget_reached = true;
        }
        status
    }

    /// Manual capture admission answers from atomics and `try_send`; it never waits for the
    /// worker to process a button press.
    pub(crate) fn submit_manual_now(&self) -> SubmitResult {
        if !self.control.accepting.load(Ordering::SeqCst) {
            return SubmitResult::Stopped;
        }
        if self
            .manual_gate
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            increment(&self.shared.busy_skips);
            return SubmitResult::Busy;
        }
        let _admission = ManualAdmission(&self.manual_gate.busy);
        if self.manual_gate.accepted.load(Ordering::Acquire) >= super::budget::MANUAL_SET_CAP {
            increment(&self.manual_gate.budget_skips);
            return SubmitResult::RunBudgetReached;
        }
        let now_ms =
            u64::try_from(self.manual_gate.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.manual_gate.has_accepted.load(Ordering::Acquire)
            && now_ms.saturating_sub(self.manual_gate.last_accepted_ms.load(Ordering::Acquire))
                < BudgetConfig::default().manual_spacing_ms
        {
            increment(&self.manual_gate.spacing_skips);
            return SubmitResult::Spacing;
        }
        let request = TriggerRequest {
            trigger: model::TriggerRecord {
                kind: TriggerKind::Manual,
                source: TriggerSource::Manual,
                fired_mono_ms: now_ms,
                detail: BTreeMap::from([(
                    "control".to_owned(),
                    Value::String("button".to_owned()),
                )]),
            },
            dedupe_key: None,
            transition: None,
            worst_case_bytes: 8 * 1024 * 1024,
        };
        let result = self.submit(request);
        if result == SubmitResult::Accepted {
            self.manual_gate
                .last_accepted_ms
                .store(now_ms, Ordering::Release);
            self.manual_gate.has_accepted.store(true, Ordering::Release);
            increment(&self.manual_gate.accepted);
        }
        result
    }

    /// Serialize run deletion on the evidence worker so a trigger cannot start writing the same
    /// folder between the active-run check and the filesystem operation.
    pub(crate) fn delete_run_now(&self, run_id: RunId) -> Result<RemovedRun, &'static str> {
        let (reply, result) = mpsc::sync_channel(1);
        self.sender
            .send(Message::DeleteRun { run_id, reply })
            .map_err(|_| "UI_EVIDENCE_SERVICE_STOPPED")?;
        result.recv().map_err(|_| "UI_EVIDENCE_SERVICE_STOPPED")?
    }

    fn request_stop_until(&self, deadline: Option<Instant>) -> bool {
        self.control.accepting.store(false, Ordering::SeqCst);
        while self.control.submissions_in_flight.load(Ordering::SeqCst) != 0 {
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return false;
            }
            thread::yield_now();
        }
        if self.control.stop_sent.load(Ordering::Acquire) {
            return true;
        }
        loop {
            match self.sender.try_send(Message::Stop) {
                Ok(()) | Err(TrySendError::Disconnected(_)) => {
                    self.control.stop_sent.store(true, Ordering::Release);
                    return true;
                }
                Err(TrySendError::Full(_)) => {
                    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                        return false;
                    }
                    thread::yield_now();
                }
            }
        }
    }

    /// Stop admissions, queue a stop behind accepted triggers, then join the worker without a
    /// time limit. Lifecycle commands use `shutdown_timeout` so a wedged capture cannot stall the
    /// Lab command handler forever.
    pub(crate) fn shutdown(&self) {
        let _gate = self
            .control
            .shutdown_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = self.stop_observer_until(None);
        let _ = self.request_stop_until(None);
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

    /// Request a drain and return false if the worker has not exited by `timeout`. The join handle
    /// stays in the control block on timeout, so a later retry can still join the same worker.
    pub(crate) fn shutdown_timeout(&self, timeout: Duration) -> bool {
        let _gate = match self.control.shutdown_gate.try_lock() {
            Ok(gate) => gate,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return false,
        };
        let deadline = Instant::now().checked_add(timeout);
        if !self.stop_observer_until(deadline) {
            return false;
        }
        if !self.request_stop_until(deadline) {
            return false;
        }
        let mut join_slot = self
            .control
            .join
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            let Some(join) = join_slot.as_ref() else {
                return true;
            };
            if join.is_finished() {
                let join = join_slot
                    .take()
                    .expect("finished worker handle remains present");
                if join.join().is_err() {
                    set_last_error(&self.shared, "worker_panicked");
                }
                return true;
            }
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return false;
            }
            thread::sleep(Duration::from_millis(2));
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

pub(crate) fn install_if_empty(handle: Handle) -> Result<(), Handle> {
    GLOBAL_SLOT.install_if_empty(handle)
}

pub(crate) fn uninstall() -> Option<Handle> {
    let handle = GLOBAL_SLOT.uninstall();
    if let Some(handle) = handle.as_ref() {
        let gate = match handle.control.shutdown_gate.try_lock() {
            Ok(gate) => Some(gate),
            Err(std::sync::TryLockError::Poisoned(error)) => Some(error.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        };
        if let Some(_gate) = gate {
            let deadline = Instant::now().checked_add(OBSERVER_UNINSTALL_JOIN_TIMEOUT);
            let _ = handle.stop_observer_until(deadline);
        }
    }
    handle
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RemovedRun {
    pub(crate) sets: u64,
    pub(crate) bytes: u64,
    pub(crate) viewer_rebuilt: bool,
}

pub(crate) fn ensure_evidence_root(root: &Path, create_missing: bool) -> Result<(), &'static str> {
    worker::ensure_service_root(root, create_missing).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")
}

pub(crate) fn viewer_is_ready(root: &Path) -> bool {
    viewer_is_ready_with_stale(root, VIEWER_STALE.load(Ordering::Acquire))
}

pub(crate) fn viewer_is_ready_with_stale(root: &Path, viewer_stale: bool) -> bool {
    !viewer_stale && worker::viewer_is_ready(root)
}

pub(crate) fn record_viewer_rebuild(viewer_rebuilt: bool) {
    VIEWER_STALE.store(!viewer_rebuilt, Ordering::Release);
}

pub(crate) fn delete_run(root: &Path, run_id: &str) -> Result<RemovedRun, &'static str> {
    let removed = delete_run_if_not_active(root, run_id, None)?;
    record_viewer_rebuild(removed.viewer_rebuilt);
    Ok(removed)
}

fn delete_run_if_not_active(
    root: &Path,
    run_id: &str,
    active_run_id: Option<&str>,
) -> Result<RemovedRun, &'static str> {
    let store = FsEvidenceStore;
    delete_run_if_not_active_with_store(root, run_id, active_run_id, &store)
}

fn delete_run_if_not_active_with_store(
    root: &Path,
    run_id: &str,
    active_run_id: Option<&str>,
    store: &dyn EvidenceStore,
) -> Result<RemovedRun, &'static str> {
    let run_id = RunId::parse(run_id).map_err(|_| "UI_EVIDENCE_RUN_ID_INVALID")?;
    if active_run_id == Some(run_id.as_str()) {
        return Err("UI_EVIDENCE_RUN_ACTIVE");
    }
    worker::delete_run_from_disk(root, &run_id, SystemClock::default().wall_utc(), store)
}

#[cfg(test)]
pub(crate) fn delete_run_if_not_active_for_test(
    root: &Path,
    run_id: &str,
    active_run_id: Option<&str>,
) -> Result<RemovedRun, &'static str> {
    delete_run_if_not_active(root, run_id, active_run_id)
}

pub(crate) fn get() -> Option<Handle> {
    GLOBAL_SLOT.get()
}

pub(crate) fn status() -> Option<StatusSnapshot> {
    GLOBAL_SLOT.status()
}

pub(crate) fn is_installed() -> bool {
    GLOBAL_SLOT.installed.load(Ordering::Acquire)
}

pub(crate) fn submit(request: TriggerRequest) -> SubmitResult {
    GLOBAL_SLOT.try_submit(request)
}

pub(crate) fn state_agreements(
    facts: &HostFacts,
    report: &RendererReport,
) -> (Agreement, Agreement) {
    let renderer = make_renderer_state(report);
    helpers::state_agreements(facts, &renderer)
}

pub(crate) fn submit_manual_now() -> SubmitResult {
    GLOBAL_SLOT.try_submit_manual()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StartError {
    WorkerThreadUnavailable,
    UnsupportedPlatform,
}

impl StartError {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::WorkerThreadUnavailable => "worker_thread_unavailable",
            Self::UnsupportedPlatform => "platform_not_supported",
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
    let started_mono_ms = view_capture::monotonic_ms();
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
            viewer_stale: VIEWER_STALE.load(Ordering::Acquire),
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
            stop_sent: AtomicBool::new(false),
            shutdown_gate: Mutex::new(()),
            join: Mutex::new(Some(join)),
            observer: Mutex::new(None),
        }),
        manual_gate: Arc::new(ManualGate::new()),
        started_mono_ms,
    })
}

fn mark_observer_failed(shared: &SharedStatus) {
    let mut status = shared
        .snapshot
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    status.observer_error = Some(UI_EVIDENCE_OBSERVER_FAILED.to_owned());
    status.last_error = Some(UI_EVIDENCE_OBSERVER_FAILED.to_owned());
    status.internal_error_count = status.internal_error_count.saturating_add(1);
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

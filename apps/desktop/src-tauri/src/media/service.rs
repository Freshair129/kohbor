//! Bounded command bridge and single-owner package-store thread.

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use kohbor_events::EventId;
use kohbor_pack::catalog::Catalog;
use kohbor_pack::container;
use kohbor_pack::store::{
    ActivationPolicy, ActivationState, InstallRequest, LoadoutDesired, LoadoutResult,
    LoadoutStatus, NoHook, Status, Store, StoreError, MAX_EQUIPPED_PACKS,
};
use kohbor_pack::{limits::MAX_CONTAINER_BYTES, Limits};
use serde_json::{json, Value};

use crate::audio::lanes::{
    AuditionRefusal, AuditionRequest, Control, EngineShared, EngineTx, AUDITION_ADMISSION_TIMEOUT,
};
use crate::audio::resolve::{BindingLookup, PrewarmTable};
use crate::media::inventory::{facts_from_table, MediaFacts};
use crate::media::prewarm::{build_table, VisualEntry, VisualIndexHandle};
use crate::media::probe::{ProbeItem, ProbeRequest, ProbeState};

pub type ProbeEmitter = Arc<dyn Fn(Value) + Send + Sync>;

pub type FactsHandle = Arc<Mutex<MediaFacts>>;

pub const DEFAULT_RESUME_INTERVAL_MS: u64 = 2_000;
const JOB_CAPACITY: usize = 4;
pub const DEFAULT_JOB_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_INSPECT_PATH_CHARS: usize = 1_024;

pub fn new_facts_handle() -> FactsHandle {
    Arc::new(Mutex::new(MediaFacts {
        unauthorized: Vec::new(),
        store_ok: false,
        critical: Vec::new(),
    }))
}

pub struct ServiceConfig {
    pub root: PathBuf,
    pub catalog: Catalog,
    pub engine: EngineTx,
    pub engine_shared: Arc<EngineShared>,
    pub visual_index: VisualIndexHandle,
    pub facts: FactsHandle,
    pub probe: Arc<dyn Fn(EventId) -> Option<bool> + Send + Sync>,
    pub match_active: Arc<dyn Fn() -> bool + Send + Sync>,
    pub sleeper: Box<dyn FnMut(u64) + Send>,
    /// Set to `DEFAULT_RESUME_INTERVAL_MS` in production; injectable for tests.
    pub resume_interval_ms: u64,
    /// How long a caller waits for its reply. Set to `DEFAULT_JOB_TIMEOUT` in production.
    /// The service thread is not stopped: a job that outlives this wait still completes.
    /// A pack check and every job that changes the packs wait for their real result instead
    /// (see `JobKind::waits_for_result`); this is then only how often they look for a shutdown.
    pub job_timeout: Duration,
    /// Zero disables loader sleeps in tests. A positive value enables the 25%
    /// duty-cycle sleep and acts as its minimum millisecond delay.
    pub pause_ms_per_key: u64,
    /// Built-in announcer packs installed at start (DEC-BUILTIN-PACKS-20261130); `None` skips them.
    pub builtin: Option<BuiltinPacksConfig>,
}

/// Where the shipped pack files are and where the host remembers what it installed.
#[derive(Clone)]
pub struct BuiltinPacksConfig {
    /// `<resource dir>/builtin-packs`; `None` when the resource directory is unknown.
    pub dir: Option<PathBuf>,
    pub state_path: PathBuf,
}

#[derive(Clone)]
pub struct MediaHandle {
    jobs: SyncSender<Job>,
    job_timeout: Duration,
    shutdown_requested: Arc<AtomicBool>,
    service_stopped: Arc<AtomicBool>,
    probe_emitter: Arc<Mutex<Option<ProbeEmitter>>>,
}

impl MediaHandle {
    pub fn inspect(&self, source_path: &str) -> Result<Value, String> {
        self.request(JobKind::Inspect(source_path.to_owned()))
    }

    pub fn summarize_package(&self, source_path: &str) -> Result<Value, String> {
        self.request(JobKind::SummarizePackage(source_path.to_owned()))
    }

    pub fn package_bytes(
        &self,
        bytes: &[u8],
        install: Option<(String, String)>,
    ) -> Result<Value, String> {
        if bytes.len() as u64 > Limits::default().container_bytes {
            return Err("PACKAGE_TOO_LARGE".to_owned());
        }
        self.request(JobKind::PackageBytes {
            bytes: bytes.to_vec(),
            install,
        })
    }

    pub fn install(&self, request_json: &[u8]) -> Result<Value, String> {
        self.request(JobKind::Install(request_json.to_vec()))
    }

    pub fn uninstall(&self, install_id: &str) -> Result<Value, String> {
        self.request(JobKind::Uninstall(install_id.to_owned()))
    }

    pub fn activate(
        &self,
        request_id: &str,
        install_id: &str,
        policy: ActivationPolicy,
    ) -> Result<Value, String> {
        self.request(JobKind::Activate {
            request_id: request_id.to_owned(),
            install_id: install_id.to_owned(),
            policy,
        })
    }

    pub fn cancel_pending_activation(&self, install_id: &str) -> Result<Value, String> {
        self.request(JobKind::CancelPendingActivation(install_id.to_owned()))
    }

    pub fn loadout(&self) -> Result<Value, String> {
        self.request(JobKind::LoadoutGet)
    }

    pub fn set_loadout(&self, request: &Value) -> Result<Value, String> {
        let bytes = serde_json::to_vec(request).map_err(|_| "MEDIA_INVALID".to_owned())?;
        self.request(JobKind::LoadoutSet(bytes))
    }

    pub fn cancel_loadout(&self) -> Result<Value, String> {
        self.request(JobKind::LoadoutCancel)
    }

    pub fn list(&self) -> Result<Value, String> {
        self.request(JobKind::List)
    }

    pub fn pack_summaries(&self) -> Result<Value, String> {
        self.request(JobKind::PackSummaries)
    }

    pub fn audition_installed_variant(
        &self,
        install_id: &str,
        event_id: &str,
        tier: Option<u8>,
        variant_id: &str,
        session_epoch: u64,
    ) -> Result<(), String> {
        self.request(JobKind::PreviewAudition {
            install_id: install_id.to_owned(),
            event_id: event_id.to_owned(),
            tier,
            variant_id: variant_id.to_owned(),
            session_epoch,
        })?;
        Ok(())
    }

    pub fn variant_visual_url(
        &self,
        install_id: &str,
        event_id: &str,
        tier: Option<u8>,
        variant_id: &str,
    ) -> Result<Value, String> {
        self.request(JobKind::PreviewVisualUrl {
            install_id: install_id.to_owned(),
            event_id: event_id.to_owned(),
            tier,
            variant_id: variant_id.to_owned(),
        })
    }

    /// Read-only: the ACTIVE revision's verified bindings (no absolute paths).
    pub fn active_bindings(&self) -> Result<Value, String> {
        self.request(JobKind::ActiveBindings)
    }

    /// Versioned host-owned event and tier map for the current active revision.
    pub fn event_map(&self) -> Result<Value, String> {
        self.request(JobKind::EventMap)
    }

    pub fn installed_event_map(&self, install_id: &str) -> Result<Value, String> {
        self.request(JobKind::InstalledEventMap(install_id.to_owned()))
    }

    pub fn probe_report(
        &self,
        install_id: &str,
        revision: u64,
        path_sha256: &str,
        ok: bool,
        duration_ms: u64,
    ) -> Result<Value, String> {
        self.request(JobKind::ProbeReport {
            install_id: install_id.to_owned(),
            revision,
            path_sha256: path_sha256.to_owned(),
            ok,
            duration_ms,
        })
    }

    pub fn probe_pending(&self) -> Result<Value, String> {
        self.request(JobKind::ProbePending)
    }

    pub fn reemit_probe(&self) {
        if self.shutdown_requested.load(Ordering::Acquire)
            || self.service_stopped.load(Ordering::Acquire)
        {
            return;
        }
        let _ = self.jobs.try_send(Job {
            kind: JobKind::ReemitProbe,
            reply: None,
        });
    }

    /// Install the host's nonblocking publisher bridge after the service starts.
    /// A renderer can recover an early startup request with `probe_pending`.
    pub fn set_probe_emitter(&self, emitter: ProbeEmitter) {
        let mut guard = lock_recover(&self.probe_emitter);
        *guard = Some(emitter);
    }

    pub fn clear_probe_emitter(&self) {
        let mut guard = lock_recover(&self.probe_emitter);
        *guard = None;
    }

    /// Stop accepting work and wake the service thread for an orderly exit.
    pub fn shutdown(&self) {
        self.shutdown_requested.store(true, Ordering::Release);
        let job = Job {
            kind: JobKind::Shutdown,
            reply: None,
        };
        let _ = self.jobs.try_send(job);
    }

    fn request(&self, kind: JobKind) -> Result<Value, String> {
        if self.shutdown_requested.load(Ordering::Acquire) {
            return Err("CANCELLED".to_owned());
        }
        if self.service_stopped.load(Ordering::Acquire) {
            return Err("CAPABILITY_UNAVAILABLE".to_owned());
        }
        let waits_for_result = kind.waits_for_result();
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let job = Job {
            kind,
            reply: Some(reply_tx),
        };
        match self.jobs.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => return Err("CAPABILITY_UNAVAILABLE".to_owned()),
            Err(TrySendError::Disconnected(_)) => {
                return Err(if self.shutdown_requested.load(Ordering::Acquire) {
                    "CANCELLED".to_owned()
                } else {
                    "CAPABILITY_UNAVAILABLE".to_owned()
                });
            }
        }
        let mut reply = reply_rx.recv_timeout(self.job_timeout);
        while waits_for_result && matches!(reply, Err(mpsc::RecvTimeoutError::Timeout)) {
            if self.shutdown_requested.load(Ordering::Acquire) {
                return Err("CANCELLED".to_owned());
            }
            reply = reply_rx.recv_timeout(self.job_timeout);
        }
        match reply {
            Ok(_) if self.shutdown_requested.load(Ordering::Acquire) => Err("CANCELLED".to_owned()),
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if self.shutdown_requested.load(Ordering::Acquire) {
                    Err("CANCELLED".to_owned())
                } else {
                    Err("CAPABILITY_UNAVAILABLE".to_owned())
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Err("CAPABILITY_UNAVAILABLE".to_owned()),
        }
    }
}

pub fn spawn_media_service(
    config: ServiceConfig,
) -> std::io::Result<(MediaHandle, JoinHandle<()>)> {
    let (jobs_tx, jobs_rx) = mpsc::sync_channel(JOB_CAPACITY);
    let shutdown_requested = Arc::new(AtomicBool::new(false));
    let service_stopped = Arc::new(AtomicBool::new(false));
    let probe_emitter = Arc::new(Mutex::new(None));
    let handle = MediaHandle {
        jobs: jobs_tx,
        job_timeout: config.job_timeout,
        shutdown_requested: shutdown_requested.clone(),
        service_stopped: service_stopped.clone(),
        probe_emitter: probe_emitter.clone(),
    };
    let join = thread::Builder::new()
        .name("media-service".to_owned())
        .spawn(move || {
            run_service(
                config,
                jobs_rx,
                shutdown_requested,
                service_stopped,
                probe_emitter,
            );
        })?;
    Ok((handle, join))
}

enum JobKind {
    Inspect(String),
    SummarizePackage(String),
    PackageBytes {
        bytes: Vec<u8>,
        install: Option<(String, String)>,
    },
    Install(Vec<u8>),
    Uninstall(String),
    Activate {
        request_id: String,
        install_id: String,
        policy: ActivationPolicy,
    },
    CancelPendingActivation(String),
    LoadoutGet,
    LoadoutSet(Vec<u8>),
    LoadoutCancel,
    List,
    PackSummaries,
    PreviewAudition {
        install_id: String,
        event_id: String,
        tier: Option<u8>,
        variant_id: String,
        session_epoch: u64,
    },
    PreviewVisualUrl {
        install_id: String,
        event_id: String,
        tier: Option<u8>,
        variant_id: String,
    },
    ActiveBindings,
    EventMap,
    InstalledEventMap(String),
    ProbeReport {
        install_id: String,
        revision: u64,
        path_sha256: String,
        ok: bool,
        duration_ms: u64,
    },
    ProbePending,
    ReemitProbe,
    Shutdown,
}

impl JobKind {
    /// The pack check and the jobs that change the installed packs or the loadout. A slow disk, or
    /// another job in front, can take any time, and the job finishes even if its caller gave up:
    /// answering "unavailable" would report a failure that did not happen. The thread always
    /// answers or drops the reply. Reads keep the bounded wait: pages load them at any time.
    fn waits_for_result(&self) -> bool {
        matches!(
            self,
            Self::SummarizePackage(_)
                | Self::PackageBytes { .. }
                | Self::Install(_)
                | Self::Uninstall(_)
                | Self::Activate { .. }
                | Self::CancelPendingActivation(_)
                | Self::LoadoutSet(_)
                | Self::LoadoutCancel
        )
    }
}

struct Job {
    kind: JobKind,
    reply: Option<SyncSender<Result<Value, String>>>,
}

struct ServiceState {
    config: ServiceConfig,
    store: Option<Store<NoHook>>,
    table: Arc<PrewarmTable>,
    probe_state: ProbeState,
    probe_request: Option<ProbeRequest>,
    probe_emitter: Arc<Mutex<Option<ProbeEmitter>>>,
    stripped_visuals: Vec<EventId>,
}

/// Kind and reason of a failed `Store::open`, for the local log. The store's messages name
/// the step and the OS error (for example "create staging: Access is denied. (os error 5)"),
/// never a file path; the reason is capped so a long message cannot flood the log.
fn store_open_failure(error: &StoreError) -> (&'static str, String) {
    const MAX_REASON_CHARS: usize = 240;
    let (kind, reason) = match error {
        StoreError::Io(message) => ("io", message.clone()),
        StoreError::Corrupt(message) => ("corrupt", message.clone()),
        StoreError::Interrupted(step) => ("interrupted", format!("{step:?}")),
        StoreError::UninstallRefused(_) => ("uninstall_refused", String::new()),
    };
    (kind, reason.chars().take(MAX_REASON_CHARS).collect())
}

fn run_service(
    config: ServiceConfig,
    jobs: Receiver<Job>,
    shutdown_requested: Arc<AtomicBool>,
    service_stopped: Arc<AtomicBool>,
    probe_emitter: Arc<Mutex<Option<ProbeEmitter>>>,
) {
    let mut state = ServiceState {
        config,
        store: None,
        table: PrewarmTable::empty(),
        probe_state: ProbeState::new(),
        probe_request: None,
        probe_emitter,
        stripped_visuals: Vec::new(),
    };
    state.publish_empty_visual();

    match Store::open(
        &state.config.root,
        state.config.catalog.clone(),
        Limits::default(),
    ) {
        Ok(mut store) => {
            if let Some(builtin) = state.config.builtin.clone() {
                let activation = ActivationState {
                    match_active: (state.config.match_active)(),
                    leased_install_ids: Vec::new(),
                };
                let report = catch_unwind(AssertUnwindSafe(|| {
                    crate::media::builtin::sync(
                        &mut store,
                        crate::media::builtin::shipped(),
                        builtin.dir.as_deref(),
                        &builtin.state_path,
                        &activation,
                    )
                }));
                if let Ok(report) = report {
                    crate::media::builtin::log_report(&report);
                }
            }
            state.store = Some(store);
            let initialized = catch_unwind(AssertUnwindSafe(|| state.initialize()));
            if initialized.is_err() {
                state.publish_current_facts(true);
            }
        }
        Err(error) => {
            let (kind, reason) = store_open_failure(&error);
            crate::log_warn!(
                "audio",
                "media_store_open_failed",
                "the announcer pack store could not be opened",
                kind = kind,
                reason = reason,
            );
            replace_mutex_value(
                &state.config.facts,
                MediaFacts {
                    unauthorized: Vec::new(),
                    store_ok: false,
                    critical: Vec::new(),
                },
            );
        }
    }

    let interval_ms = if state.config.resume_interval_ms == 0 {
        DEFAULT_RESUME_INTERVAL_MS
    } else {
        state.config.resume_interval_ms
    };
    let interval = Duration::from_millis(interval_ms);

    loop {
        if shutdown_requested.load(Ordering::Acquire) {
            break;
        }
        match jobs.recv_timeout(interval) {
            Ok(job) => {
                if shutdown_requested.load(Ordering::Acquire)
                    || matches!(&job.kind, JobKind::Shutdown)
                {
                    shutdown_requested.store(true, Ordering::Release);
                    if let Some(reply) = job.reply {
                        let _ = reply.send(Err("CANCELLED".to_owned()));
                    }
                    break;
                }
                run_job(job, &mut state);
            }
            Err(RecvTimeoutError::Timeout) => {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    state.tick_probes();
                    state.resume_deferred();
                }));
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    while let Ok(job) = jobs.try_recv() {
        if let Some(reply) = job.reply {
            let _ = reply.send(Err("CANCELLED".to_owned()));
        }
    }
    service_stopped.store(true, Ordering::Release);
}

fn run_job(job: Job, state: &mut ServiceState) {
    let Job { kind, reply } = job;
    let Some(reply) = reply else {
        if matches!(&kind, JobKind::ReemitProbe) {
            let _ = catch_unwind(AssertUnwindSafe(|| state.execute(kind)));
        }
        return;
    };
    let result = match catch_unwind(AssertUnwindSafe(|| state.execute(kind))) {
        Ok(result) => result,
        Err(_) => Err("CAPABILITY_UNAVAILABLE".to_owned()),
    };
    let _ = reply.send(result);
}

impl ServiceState {
    fn initialize(&mut self) {
        let active = self.store.as_ref().and_then(Store::active);
        if active.is_some() {
            if self.prewarm_and_swap().is_err() {
                self.publish_current_facts(true);
            }
        } else {
            self.publish_current_facts(true);
        }
    }

    fn execute(&mut self, kind: JobKind) -> Result<Value, String> {
        if let JobKind::ProbeReport {
            install_id,
            revision,
            path_sha256,
            ok,
            duration_ms,
        } = &kind
        {
            let accepted = self.probe_state.report(
                install_id,
                *revision,
                path_sha256,
                *ok,
                *duration_ms,
                self.now_ms(),
            );
            if accepted {
                self.publish_current_facts(self.store.is_some());
                self.sync_visual_filter();
            }
            return Ok(json!({"accepted": accepted}));
        }
        if matches!(&kind, JobKind::ProbePending) {
            return Ok(self.pending_probe_json());
        }
        if matches!(&kind, JobKind::ReemitProbe) {
            self.emit_probe_request();
            return Ok(Value::Null);
        }
        if let JobKind::Inspect(source_path) = &kind {
            return inspect(source_path);
        }
        if let JobKind::SummarizePackage(source_path) = &kind {
            if source_path.chars().count() > MAX_INSPECT_PATH_CHARS {
                return Err("MEDIA_INVALID".to_owned());
            }
            let store = self
                .store
                .as_mut()
                .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
            return store
                .summarize_package(Path::new(source_path))
                .map_err(|_| "MEDIA_INVALID".to_owned());
        }
        if matches!(&kind, JobKind::Uninstall(_)) && (self.config.match_active)() {
            return Err("MATCH_ACTIVE".to_owned());
        }
        if self.store.is_none() {
            return Err("MEDIA_INVALID".to_owned());
        }
        match kind {
            JobKind::PackageBytes { bytes, install } => {
                let store = self
                    .store
                    .as_mut()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                match install {
                    Some((request_id, digest)) => store
                        .install_package_bytes(&bytes, request_id, digest)
                        .map(|result| result.to_json()),
                    None => store.summarize_package_bytes(&bytes),
                }
                .map_err(|_| "MEDIA_INVALID".to_owned())
            }
            JobKind::Install(request_bytes) => {
                let request = InstallRequest::from_json(&request_bytes)
                    .map_err(|_| "MEDIA_INVALID".to_owned())?;
                let store = self
                    .store
                    .as_mut()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                let result = store
                    .install(&request)
                    .map_err(|_| "MEDIA_INVALID".to_owned())?;
                Ok(result.to_json())
            }
            JobKind::Uninstall(install_id) => {
                let result = self
                    .store
                    .as_mut()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?
                    .uninstall(&install_id);
                match result {
                    Ok(()) => {}
                    Err(StoreError::UninstallRefused(reason)) => {
                        return Err(reason.as_str().to_owned());
                    }
                    Err(_) => return Err("MEDIA_INVALID".to_owned()),
                }
                let store = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                let (_, covers) = pack_summaries_json(store);
                let mut index = lock_recover(&self.config.visual_index);
                Arc::make_mut(&mut *index).covers = Arc::new(covers);
                Ok(json!({"install_id": install_id, "removed": true}))
            }
            JobKind::Activate {
                request_id,
                install_id,
                policy,
            } => {
                let activation_state = self.activation_state();
                let result = {
                    let store = self
                        .store
                        .as_mut()
                        .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                    store
                        .activate(&request_id, &install_id, policy, &activation_state)
                        .map_err(|_| "MEDIA_INVALID".to_owned())?
                };
                if result.status == Status::Active {
                    self.prewarm_and_swap()?;
                }
                Ok(result.to_json())
            }
            JobKind::CancelPendingActivation(install_id) => {
                let cancelled = self
                    .store
                    .as_mut()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?
                    .cancel_pending_activation(&install_id)
                    .map_err(|_| "MEDIA_INVALID".to_owned())?;
                Ok(json!({
                    "schema_version": "1.0.0",
                    "install_id": install_id,
                    "cancelled": cancelled,
                }))
            }
            JobKind::LoadoutGet => {
                let store = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                Ok(loadout_json(store))
            }
            JobKind::LoadoutSet(request_bytes) => {
                let (request_id, desired, policy) = parse_loadout_request(&request_bytes)?;
                let activation_state = self.activation_state();
                let (result, changed) = {
                    let store = self
                        .store
                        .as_mut()
                        .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                    let previous_generation = store.loadout().generation;
                    let result = store
                        .set_loadout(&request_id, &desired, policy, &activation_state)
                        .map_err(|_| "MEDIA_INVALID".to_owned())?;
                    let changed = result.status == LoadoutStatus::Active
                        && store.loadout().generation != previous_generation;
                    (result, changed)
                };
                if changed {
                    self.prewarm_and_swap()?;
                }
                Ok(loadout_result_json(&result))
            }
            JobKind::LoadoutCancel => {
                let store = self
                    .store
                    .as_mut()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                let cancelled = store
                    .cancel_pending_loadout()
                    .map_err(|_| "MEDIA_INVALID".to_owned())?;
                Ok(json!({ "cancelled": cancelled, "loadout": loadout_value(store.loadout()) }))
            }
            JobKind::List => {
                let store = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                Ok(list_json(store))
            }
            JobKind::PackSummaries => {
                let store = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                let (reply, covers) = pack_summaries_json(store);
                let mut index = lock_recover(&self.config.visual_index);
                Arc::make_mut(&mut *index).covers = Arc::new(covers);
                Ok(reply)
            }
            JobKind::PreviewVisualUrl {
                install_id,
                event_id,
                tier,
                variant_id,
            } => {
                let visual_url =
                    self.preview_visual_url(&install_id, &event_id, tier, &variant_id)?;
                Ok(json!({"visual_url": visual_url}))
            }
            JobKind::PreviewAudition {
                install_id,
                event_id,
                tier,
                variant_id,
                session_epoch,
            } => {
                self.preview_audition(&install_id, &event_id, tier, &variant_id, session_epoch)?;
                Ok(json!({"accepted": true}))
            }
            JobKind::ActiveBindings => {
                let store = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                let mut bindings = active_bindings_json(store, &self.config.catalog, &self.table);
                bindings["media_match_active"] = json!((self.config.match_active)());
                Ok(bindings)
            }
            JobKind::EventMap => {
                let store = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                let mut event_map = active_event_map_json(store, &self.config.catalog, &self.table);
                event_map["media_match_active"] = json!((self.config.match_active)());
                Ok(event_map)
            }
            JobKind::InstalledEventMap(install_id) => {
                let store = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
                let mut event_map = installed_event_map_json(
                    store,
                    &self.config.catalog,
                    &self.table,
                    &install_id,
                )?;
                event_map["media_match_active"] = json!((self.config.match_active)());
                Ok(event_map)
            }
            JobKind::Inspect(_)
            | JobKind::SummarizePackage(_)
            | JobKind::ProbeReport { .. }
            | JobKind::ProbePending
            | JobKind::ReemitProbe => Ok(Value::Null),
            JobKind::Shutdown => Err("CANCELLED".to_owned()),
        }
    }

    fn preview_visual_url(
        &mut self,
        install_id: &str,
        event_id: &str,
        tier: Option<u8>,
        variant_id: &str,
    ) -> Result<Option<String>, String> {
        let is_equipped = self
            .table
            .equipped
            .iter()
            .any(|id| id.as_ref() == install_id);
        if !is_equipped {
            return self
                .prepare_preview(install_id, event_id, tier, variant_id)
                .map(|(_, url)| url);
        }
        if (self.config.match_active)() || self.config.engine.audition_match_active() {
            return Err(AuditionRefusal::MatchActive.code().to_owned());
        }
        let event = media_demo_event(event_id, tier)
            .map_err(|_| AuditionRefusal::EventUnavailable.code().to_owned())?;
        let selected = table_variant(&self.table, event.id, tier, variant_id, install_id)?;
        if (self.config.match_active)() || self.config.engine.audition_match_active() {
            return Err(AuditionRefusal::MatchActive.code().to_owned());
        }
        Ok(selected.media.visual_url.as_deref().map(str::to_owned))
    }

    fn prepare_preview(
        &mut self,
        install_id: &str,
        event_id: &str,
        tier: Option<u8>,
        variant_id: &str,
    ) -> Result<(crate::audio::resolve::SelectedClip, Option<String>), String> {
        if (self.config.match_active)() || self.config.engine.audition_match_active() {
            return Err(AuditionRefusal::MatchActive.code().to_owned());
        }
        let store = self
            .store
            .as_ref()
            .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
        let event = media_demo_event(event_id, tier)
            .map_err(|_| AuditionRefusal::EventUnavailable.code().to_owned())?;
        if !event.id.voiced() {
            return Err(AuditionRefusal::EventUnavailable.code().to_owned());
        }
        if self
            .table
            .equipped
            .iter()
            .any(|id| id.as_ref() == install_id)
        {
            let selected = table_variant(&self.table, event.id, tier, variant_id, install_id)?;
            let visual = selected.media.visual_url.as_deref().map(str::to_owned);
            return Ok((selected, visual));
        }
        let preview =
            crate::media::prewarm::build_preview_variant(store, install_id, event, variant_id)
                .map_err(str::to_owned)?;
        if (self.config.match_active)() || self.config.engine.audition_match_active() {
            return Err(AuditionRefusal::MatchActive.code().to_owned());
        }
        let visual_url = if let Some(visual) = preview.visual {
            let mut index = lock_recover(&self.config.visual_index);
            let index = Arc::make_mut(&mut *index);
            if index.preview_entries.len() >= 64 {
                index.preview_entries.clear();
            }
            index.preview_entries.insert(visual.route, visual.entry);
            Some(visual.url)
        } else {
            None
        };
        Ok((preview.selected, visual_url))
    }

    fn preview_audition(
        &mut self,
        install_id: &str,
        event_id: &str,
        tier: Option<u8>,
        variant_id: &str,
        session_epoch: u64,
    ) -> Result<(), String> {
        let (mut selected, _) = self.prepare_preview(install_id, event_id, tier, variant_id)?;
        selected.media.visual_url = None;
        selected.media.visual_tail_ms = 0;
        let (reply, receiver) = mpsc::sync_channel(1);
        self.config
            .engine
            .offer_audition(AuditionRequest {
                event: media_demo_event(event_id, tier)
                    .map_err(|_| AuditionRefusal::EventUnavailable.code().to_owned())?,
                variant_id: Some(variant_id.to_owned()),
                install_id: install_id.to_owned(),
                selected: Some(selected),
                overlay: false,
                session_epoch: session_epoch.max(1),
                sequence: crate::host::next_audition_sequence(),
                expires_at: Instant::now() + AUDITION_ADMISSION_TIMEOUT,
                reply,
            })
            .map_err(|reason| reason.code().to_owned())?;
        receiver
            .recv_timeout(AUDITION_ADMISSION_TIMEOUT)
            .map_err(|_| AuditionRefusal::Busy.code().to_owned())?
            .map_err(|reason| reason.code().to_owned())
    }

    fn now_ms(&self) -> u64 {
        self.config
            .engine_shared
            .heartbeat_ms
            .load(Ordering::Acquire)
    }

    fn pending_probe_json(&mut self) -> Value {
        let items = self.probe_state.pending(self.now_ms());
        self.publish_current_facts(self.store.is_some());
        self.sync_visual_filter();
        let Some(request) = self.probe_request.as_ref() else {
            return Value::Array(Vec::new());
        };
        Value::Array(
            items
                .into_iter()
                .map(|item| {
                    json!({
                        "install_id": item.owner(&request.install_id),
                        "revision": request.revision,
                        "path_sha256": item.path_sha256,
                        "url": item.url,
                        "duration_ms": item.duration_ms,
                        "visual_tail_ms": item.visual_tail_ms,
                    })
                })
                .collect(),
        )
    }

    fn tick_probes(&mut self) {
        self.probe_state.tick(self.now_ms());
        self.publish_current_facts(self.store.is_some());
        self.sync_visual_filter();
    }

    fn activation_state(&self) -> ActivationState {
        let match_active = (self.config.match_active)();
        let leased_install_ids = if self
            .config
            .engine_shared
            .lease_active
            .load(Ordering::Acquire)
        {
            self.table
                .equipped
                .iter()
                .map(|install_id| install_id.to_string())
                .collect()
        } else {
            Vec::new()
        };
        ActivationState {
            match_active,
            leased_install_ids,
        }
    }

    fn resume_deferred(&mut self) {
        let state = self.activation_state();
        let (results, loadout_changed) = {
            let Some(store) = self.store.as_mut() else {
                return;
            };
            if store.pending_activations().is_empty() && store.pending_loadout().is_none() {
                return;
            }
            let previous_generation = store.loadout().generation;
            let result = store.resume_deferred(&state);
            let changed = store.loadout().generation != previous_generation;
            (result, changed)
        };
        if results.is_ok_and(|results| {
            loadout_changed || results.iter().any(|result| result.status == Status::Active)
        }) {
            let _ = self.prewarm_and_swap();
        }
    }

    fn prewarm_and_swap(&mut self) -> Result<(), String> {
        let Some(store) = self.store.as_ref() else {
            return Err("MEDIA_INVALID".to_owned());
        };
        let expected_loadout = store.loadout().clone();
        if expected_loadout.equipped.is_empty() {
            let table = Arc::new(PrewarmTable::new_loadout(
                expected_loadout.generation,
                Vec::new(),
                expected_loadout.match_consistency,
                Vec::new(),
            ));
            let visuals = Arc::new(crate::media::prewarm::VisualIndex::default());
            self.probe_state.clear();
            self.probe_request = None;
            self.stripped_visuals.clear();
            let facts = self.facts_from_table(&table, true);
            self.publish(table, visuals, facts);
            return Ok(());
        }

        let (table, visuals) = self.build_active_table();
        let expected_ids: Vec<_> = expected_loadout
            .equipped
            .iter()
            .map(|pack| pack.install_id.as_str())
            .collect();
        let table_ids: Vec<_> = table
            .equipped
            .iter()
            .map(|install_id| install_id.as_ref())
            .collect();
        if table.fence != expected_loadout.generation || table_ids != expected_ids {
            return Err("CAPABILITY_UNAVAILABLE".to_owned());
        }
        let still_current = self.store.as_ref().is_some_and(|store| {
            store.loadout().generation == expected_loadout.generation
                && store
                    .loadout()
                    .equipped
                    .iter()
                    .map(|pack| pack.install_id.as_str())
                    .eq(expected_ids.iter().copied())
        });
        if !still_current {
            return Err("CAPABILITY_UNAVAILABLE".to_owned());
        }
        // Evaluate injected probe/test dependencies before queuing a swap, so a
        // contained service failure cannot leave the engine on a table whose
        // readiness facts were never published.
        let preflight_probe_state = ProbeState::new();
        let facts = self.facts_from_table_with_probe(&table, true, &preflight_probe_state);
        let mut message = Some(Control::SwapTable {
            table: table.clone(),
        });
        let mut sent = false;
        for attempt in 0..=20 {
            let Some(control) = message.take() else {
                break;
            };
            match self.config.engine.control(control) {
                Ok(()) => {
                    sent = true;
                    break;
                }
                Err(returned) => {
                    message = Some(returned);
                    if attempt < 20 {
                        (self.config.sleeper)(250);
                    }
                }
            }
        }
        if !sent {
            return Err("CAPABILITY_UNAVAILABLE".to_owned());
        }

        self.probe_state.clear();
        self.probe_request = probe_request(&table).map(|request| {
            self.probe_state.begin(
                &request.install_id,
                request.revision,
                request.items.clone(),
                self.now_ms(),
            )
        });
        self.stripped_visuals.clear();
        self.publish(table, Arc::new(visuals), facts);
        self.emit_probe_request();
        Ok(())
    }

    fn build_active_table(&mut self) -> (Arc<PrewarmTable>, crate::media::prewarm::VisualIndex) {
        let Some(store) = self.store.as_ref() else {
            return (
                PrewarmTable::empty(),
                crate::media::prewarm::VisualIndex::default(),
            );
        };
        let catalog = &self.config.catalog;
        let minimum_pause = self.config.pause_ms_per_key;
        let sleeper = &mut self.config.sleeper;
        let mut previous_key_started: Option<Instant> = None;
        let mut pause = || {
            if let Some(previous_started) = previous_key_started {
                if minimum_pause > 0 {
                    let nanos = previous_started.elapsed().as_nanos().saturating_mul(3);
                    let delay_ms = nanos.saturating_add(999_999) / 1_000_000;
                    let dynamic_delay = u64::try_from(delay_ms).unwrap_or(u64::MAX);
                    (sleeper)(minimum_pause.max(dynamic_delay));
                }
            }
            previous_key_started = Some(Instant::now());
        };
        build_table(store, catalog, &mut pause)
    }

    fn publish(
        &mut self,
        table: Arc<PrewarmTable>,
        visuals: Arc<crate::media::prewarm::VisualIndex>,
        facts: MediaFacts,
    ) {
        self.table = table;
        {
            let mut index = lock_recover(&self.config.visual_index);
            let mut next = visuals;
            Arc::make_mut(&mut next).covers = Arc::clone(&index.covers);
            *index = next;
        }
        replace_mutex_value(&self.config.facts, facts);
    }

    fn publish_current_facts(&mut self, store_ok: bool) {
        let table = self.table.clone();
        let facts = self.facts_from_table(&table, store_ok);
        replace_mutex_value(&self.config.facts, facts);
    }

    fn publish_empty_visual(&self) {
        replace_mutex_value(
            &self.config.visual_index,
            Arc::new(crate::media::prewarm::VisualIndex::default()),
        );
    }

    fn facts_from_table(&self, table: &PrewarmTable, store_ok: bool) -> MediaFacts {
        self.facts_from_table_with_probe(table, store_ok, &self.probe_state)
    }

    fn facts_from_table_with_probe(
        &self,
        table: &PrewarmTable,
        store_ok: bool,
        probe_state: &ProbeState,
    ) -> MediaFacts {
        let injected_probe = &self.config.probe;
        let mut facts = facts_from_table(
            table,
            &|id| {
                probe_token(table, id)
                    .and_then(|token| probe_state.result(&token))
                    .or_else(|| injected_probe(id))
            },
            store_ok,
        );
        // A failed visual remains a failed readiness fact even after the engine
        // receives an audio-only table copy for that event.
        for media in &mut facts.critical {
            let Some(id) = crate::media::inventory::available_critical()
                .into_iter()
                .find(|id| id.as_str() == media.event_id)
            else {
                continue;
            };
            if probe_token(table, id).and_then(|token| probe_state.result(&token)) == Some(false) {
                media.probe_ok = Some(false);
            }
        }
        facts
    }

    fn emit_probe_request(&self) {
        let Some(request) = self.probe_request.as_ref() else {
            return;
        };
        let guard = lock_recover(&self.probe_emitter);
        if let Some(emitter) = guard.as_ref() {
            for owned in request.by_owner() {
                emitter(owned.to_json());
            }
        }
    }

    fn sync_visual_filter(&mut self) {
        let failed = failed_visual_events(&self.table, &self.probe_state);
        if failed == self.stripped_visuals {
            return;
        }
        let table = self.table.without_visuals(&failed);
        let mut message = Some(Control::SwapTable { table });
        let mut sent = false;
        for attempt in 0..=20 {
            let Some(control) = message.take() else {
                break;
            };
            match self.config.engine.control(control) {
                Ok(()) => {
                    sent = true;
                    break;
                }
                Err(returned) => {
                    message = Some(returned);
                    if attempt < 20 {
                        (self.config.sleeper)(250);
                    }
                }
            }
        }
        if sent {
            self.stripped_visuals = failed;
        }
    }
}

fn probe_request(table: &PrewarmTable) -> Option<ProbeRequest> {
    let install_id = table.install_id.as_deref()?;
    if table.fence == 0 {
        return None;
    }
    let mut items = Vec::new();
    for id in crate::media::inventory::available_critical() {
        let crate::audio::resolve::Lookup::Ready(clip) = table.lookup(id, None) else {
            continue;
        };
        let Some(url) = clip.visual_url.as_deref() else {
            continue;
        };
        let Some(path_sha256) = url.rsplit('/').next() else {
            continue;
        };
        if path_sha256.len() != 64
            || !path_sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            || clip.audio_ms == 0
        {
            continue;
        }
        items.push(ProbeItem {
            path_sha256: path_sha256.to_owned(),
            url: url.to_owned(),
            duration_ms: clip.audio_ms,
            visual_tail_ms: clip.visual_tail_ms,
        });
    }
    if items.is_empty() {
        return None;
    }
    Some(ProbeRequest {
        install_id: install_id.to_owned(),
        revision: table.fence,
        items,
    })
}

fn probe_token(table: &PrewarmTable, id: EventId) -> Option<String> {
    let crate::audio::resolve::Lookup::Ready(clip) = table.lookup(id, None) else {
        return None;
    };
    let url = clip.visual_url.as_deref()?;
    let token = url.rsplit('/').next()?;
    (token.len() == 64
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
    .then(|| token.to_owned())
}

fn failed_visual_events(table: &PrewarmTable, probes: &ProbeState) -> Vec<EventId> {
    crate::media::inventory::available_critical()
        .into_iter()
        .filter(|id| probe_token(table, *id).and_then(|token| probes.result(&token)) == Some(false))
        .collect()
}

fn lock_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn replace_mutex_value<T>(handle: &Mutex<T>, value: T) {
    let mut guard = match handle.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = value;
}

fn inspect(source_path: &str) -> Result<Value, String> {
    inspect_with_limit(source_path, MAX_CONTAINER_BYTES)
}

/// Follows symlinks because the path is user-selected; installation re-verifies
/// the package hash before committing it.
fn inspect_with_limit(source_path: &str, limit: u64) -> Result<Value, String> {
    if source_path.chars().count() > MAX_INSPECT_PATH_CHARS {
        return Err("MEDIA_INVALID".to_owned());
    }
    let path = Path::new(source_path);
    let before = std::fs::metadata(path).map_err(|_| "MEDIA_INVALID".to_owned())?;
    if !before.is_file() || before.len() > limit {
        return Err("MEDIA_INVALID".to_owned());
    }
    let (container_sha256, bytes_hashed) =
        container::sha256_file_limited(path, limit).map_err(|_| "MEDIA_INVALID".to_owned())?;
    let after = std::fs::metadata(path).map_err(|_| "MEDIA_INVALID".to_owned())?;
    if !after.is_file()
        || after.len() > limit
        || after.len() != before.len()
        || bytes_hashed != before.len()
        || bytes_hashed != after.len()
    {
        return Err("MEDIA_INVALID".to_owned());
    }
    Ok(json!({
        "container_sha256": container_sha256,
        "size_bytes": after.len(),
    }))
}

/// Every voiced event/tier binding of the active revision, resolved and re-verified through the
/// same prewarmed table and `Store::resolve_variants` used by playback. No payload paths are exposed.
fn active_bindings_json(store: &Store<NoHook>, catalog: &Catalog, table: &PrewarmTable) -> Value {
    let active_revision = store.active();
    let active = active_revision.as_ref().map(|active| {
        json!({
            "install_id": active.install_id,
            "package_id": active.package_id,
            "revision": active.revision,
        })
    });
    let table_matches_active = active_revision
        .as_ref()
        .is_some_and(|active| table.install_id.as_deref() == Some(active.install_id.as_str()));
    let bindings = crate::media::prewarm::cabinet_key_space(catalog)
        .into_iter()
        .map(|(id, tier)| {
            let tier_json = tier.map(u32::from);
            let row = |mapped, duration_ms, has_visual, state| {
                json!({
                    "event_id": id.as_str(),
                    "tier": tier_json,
                    "mapped": mapped,
                    "duration_ms": duration_ms,
                    "has_visual": has_visual,
                    "state": state,
                })
            };
            if active_revision.is_none() {
                return row(false, Value::Null, false, "unknown");
            }
            if !table_matches_active {
                return row(false, Value::Null, false, "unknown");
            }
            let (bound_tier, binding) = match table.lookup_binding(id, tier) {
                BindingLookup::Variants {
                    bound_tier,
                    binding,
                } => (bound_tier, binding),
                BindingLookup::Unmapped => return row(false, Value::Null, false, "unmapped"),
                BindingLookup::Ready { .. } | BindingLookup::Invalid => {
                    return row(false, Value::Null, false, "unknown");
                }
            };
            let clip = store
                .resolve_variants(id.as_str(), bound_tier.map(u32::from))
                .ok()
                .and_then(|resolved| {
                    binding.variants.iter().find_map(|candidate| {
                        let clip = candidate.media.as_ref().ok()?;
                        resolved
                            .iter()
                            .any(|variant| {
                                variant.variant_id == candidate.variant_id && variant.media.is_ok()
                            })
                            .then_some(clip)
                    })
                });
            clip.map_or_else(
                || row(false, Value::Null, false, "unknown"),
                |clip| {
                    row(
                        true,
                        json!(clip.audio_ms),
                        clip.visual_url.is_some(),
                        "ready",
                    )
                },
            )
        })
        .collect::<Vec<_>>();
    json!({"active": active, "bindings": bindings})
}

/// One host-owned row for every active catalog event and each of its declared tiers.
/// Test-only catalog entries are excluded by `Catalog::from_json`; no renderer-side
/// catalog comparison is needed to decide which rows exist.
fn active_event_map_json(store: &Store<NoHook>, catalog: &Catalog, table: &PrewarmTable) -> Value {
    let active = store.active().map(|active| {
        json!({
            "install_id": active.install_id,
            "package_id": active.package_id,
            "revision": active.revision,
        })
    });
    let loadout = store.loadout();
    let loadout_json = loadout_value(loadout);
    let pending = store.pending_loadout().map(loadout_value);
    let table_matches_loadout = loadout.generation == table.fence
        && loadout
            .equipped
            .iter()
            .map(|pack| pack.install_id.as_str())
            .eq(table.equipped.iter().map(|install_id| install_id.as_ref()));
    event_map_json(
        catalog,
        active,
        loadout_json,
        pending,
        table,
        |event, tier| event_map_row(event, tier, loadout, table, table_matches_loadout),
    )
}

fn media_demo_event(id: &str, tier: Option<u8>) -> Result<kohbor_events::Event, &'static str> {
    if let Ok(event) = crate::demo::demo_event(id, tier) {
        return Ok(event);
    }
    let event_id = [
        EventId::ClutchKill,
        EventId::PosthumousKill,
        EventId::ComebackKill,
    ]
    .into_iter()
    .find(|event_id| event_id.as_str() == id)
    .ok_or("DEMO_EVENT_UNAVAILABLE")?;
    if tier.is_some() {
        return Err("DEMO_EVENT_UNAVAILABLE");
    }
    Ok(kohbor_events::Event {
        id: event_id,
        tier: None,
        at_ms: 0,
        payload: None,
    })
}

fn installed_event_map_json(
    store: &Store<NoHook>,
    catalog: &Catalog,
    table: &PrewarmTable,
    install_id: &str,
) -> Result<Value, String> {
    if store
        .active()
        .is_some_and(|active| active.install_id == install_id)
    {
        return Ok(active_event_map_json(store, catalog, table));
    }
    let record = store
        .records()
        .into_iter()
        .find(|record| record.install_id == install_id)
        .ok_or_else(|| "UNKNOWN_INSTALL".to_owned())?;
    let bindings = store
        .resolve_installed_bindings(install_id)
        .map_err(|_| "MEDIA_INVALID".to_owned())?;
    let selected_pack = json!({
        "install_id": record.install_id,
        "package_id": record.package_id,
        "revision": record.revision,
    });
    let single_loadout = json!({"generation": 0, "equipped": [{
        "install_id": record.install_id, "package_id": record.package_id, "revision": record.revision,
        "container_sha256": record.container_sha256,
    }], "event_locks": {}, "match_consistency": false});
    let install_id = record.install_id.as_str();
    let package_id = record.package_id.as_str();
    Ok(event_map_json(
        catalog,
        Some(selected_pack),
        single_loadout,
        None,
        table,
        |event, tier| {
            let matching_bindings: Vec<_> = bindings
                .iter()
                .filter(|binding| {
                    binding.event_id == event.id && binding.tier == tier.map(u32::from)
                })
                .collect();
            let selection = matching_bindings
                .first()
                .and_then(|binding| binding.selection)
                .map(|selection| selection.as_str());
            let variants: Vec<_> = matching_bindings
                .iter()
                .flat_map(|binding| {
                    binding.variants.iter().filter_map(move |variant| {
                        let media = variant.media.as_ref().ok()?;
                        let mut value = json!({
                            "variant_id": variant.variant_id,
                            "duration_ms": media.duration_ms,
                            "has_visual": media.silent_visual.is_some(),
                            "install_id": install_id,
                            "package_id": package_id,
                            "equipped_slot": 0,
                            "state": "ready",
                            "reason": "NONE",
                        });
                        if let Some(clip_id) = variant.clip_id.as_ref() {
                            value["clip_id"] = json!(clip_id);
                        }
                        if let Some(caption) = variant.caption.as_ref() {
                            value["caption"] = json!(caption);
                        }
                        if let Some(hero) = binding.hero.as_ref() {
                            value["hero"] = json!(hero);
                        }
                        Some(value)
                    })
                })
                .collect();
            let (state, reason) = if !event.media_mappable {
                ("not_voiced", "NOT_VOICED")
            } else if crate::media::inventory::EVENTS_PENDING_LIVE_CAPTURE
                .iter()
                .any(|id| id.as_str() == event.id.as_str())
            {
                ("detector_unavailable", "LIVE_CAPTURE_REQUIRED")
            } else if media_demo_event(&event.id, tier).is_err() {
                ("detector_unavailable", "DETECTOR_UNAVAILABLE")
            } else if matching_bindings.is_empty() {
                ("unmapped", "MEDIA_UNMAPPED")
            } else if variants.is_empty() {
                ("invalid_media", "MEDIA_INVALID")
            } else {
                ("ready", "NONE")
            };
            let sources = if variants.is_empty() {
                Vec::new()
            } else {
                vec![json!({
                    "slot": 0, "install_id": record.install_id, "package_id": record.package_id,
                    "variant_count": variants.len(), "state": if variants.is_empty() { "invalid_media" } else { "ready" },
                })]
            };
            event_map_binding(
                event,
                tier,
                state,
                reason,
                None,
                selection,
                Value::Array(variants),
                Value::Array(sources),
                Value::Null,
                "none",
            )
        },
    ))
}

fn event_map_json(
    catalog: &Catalog,
    selected_pack: Option<Value>,
    loadout: Value,
    pending_loadout: Option<Value>,
    table: &PrewarmTable,
    row: impl Fn(&kohbor_pack::catalog::CatalogEvent, Option<u8>) -> Value,
) -> Value {
    let events = catalog
        .events
        .iter()
        .flat_map(|event| {
            let tiers: Vec<Option<u8>> = event
                .tier_range
                .map(|(minimum, maximum)| {
                    (minimum..=maximum)
                        .filter_map(|tier| u8::try_from(tier).ok())
                        .map(Some)
                        .collect()
                })
                .unwrap_or_else(|| vec![None]);
            tiers
                .into_iter()
                .map(|tier| row(event, tier))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    json!({
        "schema_version": "1.3.0",
        "active": selected_pack,
        "loadout": loadout,
        "pending_loadout": pending_loadout,
        "prewarm": {
            "used_samples": table.used_samples,
            "cap_samples": crate::media::prewarm::MAX_PREWARMED_SAMPLES,
            "skipped_variants": table.skipped_variants,
        },
        "events": events,
    })
}

#[allow(clippy::too_many_arguments)] // flat argument list is the established call shape here; a params struct would change every call site
fn event_map_binding(
    event: &kohbor_pack::catalog::CatalogEvent,
    tier: Option<u8>,
    state: &str,
    reason: &str,
    resolved_from_tier: Option<u8>,
    selection: Option<&str>,
    variants: Value,
    sources: Value,
    lock: Value,
    lock_state: &str,
) -> Value {
    json!({
        "event_id": event.id.as_str(),
        "event_group": event.event_group.as_str(),
        "tier": tier,
        "state": state,
        "reason": reason,
        "resolved_from_tier": resolved_from_tier,
        "selection": selection,
        "variants": variants,
        "sources": sources,
        "lock": lock,
        "lock_state": lock_state,
    })
}

fn event_map_variant(
    variant: &crate::audio::resolve::VariantMedia,
    duration_ms: u32,
    has_visual: bool,
) -> Value {
    let mut value = json!({
        "variant_id": variant.variant_id,
        "duration_ms": duration_ms,
        "has_visual": has_visual,
    });
    if let Some(clip_id) = variant.clip_id.as_ref() {
        value["clip_id"] = json!(clip_id);
    }
    if let Some(caption) = variant.caption.as_ref() {
        value["caption"] = json!(caption);
    }
    if let Some(hero) = variant.hero.as_ref() {
        value["hero"] = json!(hero);
    }
    if let Some(source) = variant.source.as_ref() {
        value["install_id"] = json!(source.install_id);
        value["package_id"] = json!(source.package_id);
        value["equipped_slot"] = json!(source.slot);
    }
    if let Err(reason) = variant.media.as_ref() {
        value["state"] = json!(if *reason == crate::audio::resolve::PREWARM_CAP_REASON {
            "not_loaded"
        } else {
            "invalid_media"
        });
        value["reason"] = json!(reason.to_ascii_uppercase());
    } else {
        value["state"] = json!("ready");
        value["reason"] = json!("NONE");
    }
    value
}

fn event_map_row(
    event: &kohbor_pack::catalog::CatalogEvent,
    tier: Option<u8>,
    loadout: &kohbor_pack::store::Loadout,
    table: &PrewarmTable,
    table_matches_loadout: bool,
) -> Value {
    let detector = crate::media::inventory::ALL_EVENTS
        .iter()
        .copied()
        .find(|candidate| candidate.as_str() == event.id.as_str());
    let empty_variants = || Value::Array(Vec::new());
    let row = |state: &str,
               reason: &str,
               resolved_from_tier: Option<u8>,
               selection: Option<&str>,
               variants: Value,
               sources: Value,
               lock: Value,
               lock_state: &str| {
        event_map_binding(
            event,
            tier,
            state,
            reason,
            resolved_from_tier,
            selection,
            variants,
            sources,
            lock,
            lock_state,
        )
    };

    if !event.media_mappable || detector.is_some_and(|id| !id.voiced()) {
        return row(
            "not_voiced",
            "NOT_VOICED",
            None,
            None,
            empty_variants(),
            empty_variants(),
            Value::Null,
            "none",
        );
    }
    let Some(id) = detector else {
        return row(
            "detector_unavailable",
            "DETECTOR_UNAVAILABLE",
            None,
            None,
            empty_variants(),
            empty_variants(),
            Value::Null,
            "none",
        );
    };
    let detector_unavailable = crate::intake::EVENT_UNAVAILABLE.contains(&id)
        || crate::media::inventory::EVENTS_PENDING_LIVE_CAPTURE.contains(&id);
    let unavailable_reason = if detector_unavailable {
        if crate::media::inventory::EVENTS_PENDING_LIVE_CAPTURE.contains(&id) {
            "LIVE_CAPTURE_REQUIRED"
        } else {
            "EVENT_UNAVAILABLE"
        }
    } else {
        "DETECTOR_UNAVAILABLE"
    };
    if detector_unavailable && (!table_matches_loadout || loadout.equipped.is_empty()) {
        return row(
            "detector_unavailable",
            unavailable_reason,
            None,
            None,
            empty_variants(),
            empty_variants(),
            Value::Null,
            "none",
        );
    }
    if !table_matches_loadout {
        return row(
            "unknown",
            "MEDIA_STATE_UNKNOWN",
            None,
            None,
            empty_variants(),
            empty_variants(),
            Value::Null,
            "none",
        );
    }

    let lock = loadout.event_locks.get(event.id.as_str()).cloned();
    let lock_json = lock.clone().map_or(Value::Null, |package| json!(package));
    let lock_state = if lock.is_some() {
        "unsatisfied"
    } else {
        "none"
    };

    let (bound_tier, selection, variants, sources, lock_state) = match table
        .lookup_binding(id, tier)
    {
        BindingLookup::Unmapped => {
            return if detector_unavailable {
                row(
                    "detector_unavailable",
                    unavailable_reason,
                    None,
                    None,
                    empty_variants(),
                    empty_variants(),
                    lock_json.clone(),
                    lock_state,
                )
            } else {
                row(
                    "unmapped",
                    "MEDIA_UNMAPPED",
                    None,
                    None,
                    empty_variants(),
                    empty_variants(),
                    lock_json.clone(),
                    lock_state,
                )
            };
        }
        BindingLookup::Invalid => {
            return if detector_unavailable {
                row(
                    "detector_unavailable",
                    unavailable_reason,
                    None,
                    None,
                    empty_variants(),
                    empty_variants(),
                    lock_json.clone(),
                    lock_state,
                )
            } else {
                row(
                    "invalid_media",
                    "MEDIA_INVALID",
                    None,
                    None,
                    empty_variants(),
                    empty_variants(),
                    lock_json.clone(),
                    lock_state,
                )
            };
        }
        BindingLookup::Ready { bound_tier, clip } => {
            if clip.pcm.is_empty() {
                return if detector_unavailable {
                    row(
                        "detector_unavailable",
                        unavailable_reason,
                        None,
                        None,
                        empty_variants(),
                        empty_variants(),
                        lock_json.clone(),
                        lock_state,
                    )
                } else {
                    row(
                        "invalid_media",
                        "MEDIA_INVALID",
                        None,
                        None,
                        empty_variants(),
                        empty_variants(),
                        lock_json.clone(),
                        lock_state,
                    )
                };
            }
            let (sources, value) = table.equipped.first().and_then(|install_id| {
                loadout.equipped.first().map(|pack| {
                    let source = json!({ "slot": 0, "install_id": install_id, "package_id": pack.package_id,
                        "variant_count": 1, "state": "ready" });
                    let variant = json!({ "variant_id": "v1", "duration_ms": clip.audio_ms,
                        "has_visual": clip.visual_url.is_some(), "install_id": install_id,
                        "package_id": pack.package_id, "equipped_slot": 0, "state": "ready", "reason": "NONE" });
                    (Value::Array(vec![source]), variant)
                })
            }).unwrap_or_else(|| (empty_variants(), json!({"variant_id":"v1", "duration_ms":clip.audio_ms,
                "has_visual":clip.visual_url.is_some(), "state":"ready", "reason":"NONE"})));
            let lock_honored = lock.as_ref().is_some_and(|package| {
                loadout
                    .equipped
                    .first()
                    .is_some_and(|pack| pack.package_id.as_str() == package.as_str())
            });
            let effective_lock_state = if lock.is_none() {
                "none"
            } else if lock_honored {
                "honored"
            } else {
                "unsatisfied"
            };
            (
                bound_tier,
                None,
                Value::Array(vec![value]),
                sources,
                effective_lock_state,
            )
        }
        BindingLookup::Variants {
            bound_tier,
            binding,
        } => {
            let variants = binding
                .variants
                .iter()
                .map(|candidate| {
                    let duration = candidate
                        .media
                        .as_ref()
                        .map(|clip| clip.audio_ms)
                        .unwrap_or(0);
                    let has_visual = candidate
                        .media
                        .as_ref()
                        .is_ok_and(|clip| clip.visual_url.is_some());
                    event_map_variant(candidate, duration, has_visual)
                })
                .collect::<Vec<_>>();
            let sources = binding.variants.iter().fold(std::collections::BTreeMap::<(u8, String, String), (usize, bool, bool)>::new(), |mut map, variant| {
                if let Some(source) = variant.source.as_ref() {
                    let item = map.entry((source.slot, source.install_id.to_string(), source.package_id.to_string())).or_default();
                    item.0 += 1;
                    item.1 |= variant.media.is_ok();
                    item.2 |= variant.media.as_ref().err().is_some_and(|reason| *reason == crate::audio::resolve::PREWARM_CAP_REASON);
                }
                map
            }).into_iter().map(|((slot, install_id, package_id), (variant_count, ready, not_loaded))| json!({
                "slot": slot, "install_id": install_id, "package_id": package_id, "variant_count": variant_count,
                "state": if ready {"ready"} else if not_loaded {"not_loaded"} else {"invalid_media"},
            })).collect::<Vec<_>>();
            let lock_honored = lock.as_ref().is_some_and(|package| {
                sources
                    .iter()
                    .any(|source| source["package_id"].as_str() == Some(package.as_str()))
            });
            let effective_lock_state = if lock.is_none() {
                "none"
            } else if lock_honored {
                "honored"
            } else {
                "unsatisfied"
            };
            if variants.iter().all(|variant| variant["state"] != "ready") {
                return if detector_unavailable {
                    row(
                        "detector_unavailable",
                        unavailable_reason,
                        None,
                        None,
                        empty_variants(),
                        Value::Array(sources),
                        lock_json.clone(),
                        effective_lock_state,
                    )
                } else if !variants.is_empty()
                    && variants
                        .iter()
                        .all(|variant| variant["state"] == "not_loaded")
                {
                    row(
                        "not_loaded",
                        "PREWARM_CAP",
                        None,
                        binding.selection.map(|selection| selection.as_str()),
                        Value::Array(variants),
                        Value::Array(sources),
                        lock_json.clone(),
                        effective_lock_state,
                    )
                } else {
                    row(
                        "invalid_media",
                        "MEDIA_INVALID",
                        None,
                        None,
                        Value::Array(variants),
                        Value::Array(sources),
                        lock_json.clone(),
                        effective_lock_state,
                    )
                };
            }
            (
                bound_tier,
                binding.selection.map(|selection| selection.as_str()),
                Value::Array(variants),
                Value::Array(sources),
                effective_lock_state,
            )
        }
    };

    if detector_unavailable {
        return row(
            "detector_unavailable",
            unavailable_reason,
            None,
            selection,
            variants,
            sources,
            lock_json,
            lock_state,
        );
    }
    let inherited = bound_tier != tier;
    row(
        if inherited { "inherited" } else { "ready" },
        if inherited { "TIER_FALLBACK" } else { "NONE" },
        if inherited { bound_tier } else { None },
        selection,
        variants,
        sources,
        lock_json,
        lock_state,
    )
}

fn parse_loadout_request(
    bytes: &[u8],
) -> Result<(String, LoadoutDesired, ActivationPolicy), String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| "MEDIA_INVALID".to_owned())?;
    let object = value
        .as_object()
        .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
    let required = [
        "schema_version",
        "request_id",
        "install_ids",
        "event_locks",
        "match_consistency",
        "policy",
    ];
    if object.len() != required.len()
        || required.iter().any(|key| !object.contains_key(*key))
        || object.get("schema_version").and_then(Value::as_str) != Some("1.0.0")
    {
        return Err("MEDIA_INVALID".to_owned());
    }
    let request_id = object
        .get("request_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "MEDIA_INVALID".to_owned())?
        .to_owned();
    let install_ids = object
        .get("install_ids")
        .and_then(Value::as_array)
        .ok_or_else(|| "MEDIA_INVALID".to_owned())?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "MEDIA_INVALID".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let locks = object
        .get("event_locks")
        .and_then(Value::as_object)
        .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
    let mut event_locks = std::collections::BTreeMap::new();
    for (event, package) in locks {
        let package = package.as_str().ok_or_else(|| "MEDIA_INVALID".to_owned())?;
        event_locks.insert(event.clone(), package.to_owned());
    }
    let match_consistency = object
        .get("match_consistency")
        .and_then(Value::as_bool)
        .ok_or_else(|| "MEDIA_INVALID".to_owned())?;
    let policy = match object.get("policy").and_then(Value::as_str) {
        Some("now_if_idle") => ActivationPolicy::NowIfIdle,
        Some("after_match") => ActivationPolicy::AfterMatch,
        _ => return Err("MEDIA_INVALID".to_owned()),
    };
    Ok((
        request_id,
        LoadoutDesired {
            install_ids,
            event_locks,
            match_consistency,
        },
        policy,
    ))
}

fn loadout_value(loadout: &kohbor_pack::store::Loadout) -> Value {
    json!({
        "generation": loadout.generation,
        "equipped": loadout.equipped.iter().map(|pack| json!({
            "install_id": pack.install_id,
            "package_id": pack.package_id,
            "revision": pack.revision,
            "container_sha256": pack.container_sha256,
        })).collect::<Vec<_>>(),
        "event_locks": loadout.event_locks,
        "match_consistency": loadout.match_consistency,
    })
}

fn loadout_json(store: &Store<NoHook>) -> Value {
    json!({
        "schema_version": "1.0.0",
        "loadout": loadout_value(store.loadout()),
        "pending": store.pending_loadout().map(loadout_value),
        "pending_request_id": store.pending_loadout_request_id(),
        "max_equipped": MAX_EQUIPPED_PACKS,
    })
}

fn loadout_result_json(result: &LoadoutResult) -> Value {
    json!({
        "schema_version": "1.0.0",
        "request_id": result.request_id,
        "status": result.status.as_str(),
        "reason": result.reason,
        "loadout": loadout_value(&result.loadout),
        "pending": result.pending.as_ref().map(loadout_value),
    })
}

fn table_variant(
    table: &PrewarmTable,
    event_id: EventId,
    tier: Option<u8>,
    variant_id: &str,
    install_id: &str,
) -> Result<crate::audio::resolve::SelectedClip, String> {
    match table.lookup_binding(event_id, tier) {
        BindingLookup::Unmapped => Err("AUDITION_UNMAPPED".to_owned()),
        BindingLookup::Invalid => Err("AUDITION_MEDIA_INVALID".to_owned()),
        BindingLookup::Ready { bound_tier, clip } => {
            if variant_id != "v1" || table.install_id.as_deref() != Some(install_id) {
                return Err("AUDITION_VARIANT_UNAVAILABLE".to_owned());
            }
            Ok(crate::audio::resolve::SelectedClip {
                event_id,
                bound_tier,
                variant_index: 0,
                variant_id: "v1".to_owned(),
                clip_id: None,
                selection: None,
                source: None,
                match_consistency: table.match_consistency,
                media: clip.clone(),
            })
        }
        BindingLookup::Variants {
            bound_tier,
            binding,
        } => {
            let (index, variant) = binding
                .variants
                .iter()
                .enumerate()
                .find(|(_, variant)| {
                    variant.variant_id == variant_id
                        && variant
                            .source
                            .as_ref()
                            .is_some_and(|source| source.install_id.as_ref() == install_id)
                })
                .ok_or_else(|| "AUDITION_VARIANT_UNAVAILABLE".to_owned())?;
            let media = variant
                .media
                .as_ref()
                .map_err(|_| "AUDITION_MEDIA_INVALID".to_owned())?;
            Ok(crate::audio::resolve::SelectedClip {
                event_id,
                bound_tier,
                variant_index: index,
                variant_id: variant.variant_id.clone(),
                clip_id: variant.clip_id.clone(),
                selection: variant.authored_selection.or(binding.selection),
                source: variant.source.clone(),
                match_consistency: table.match_consistency,
                media: media.clone(),
            })
        }
    }
}

fn pack_summaries_json(store: &Store<NoHook>) -> (Value, HashMap<String, VisualEntry>) {
    let active = store.active();
    let pending: HashSet<_> = store.pending_activations().into_iter().collect();
    let pending_loadout: HashSet<_> = store
        .pending_loadout()
        .into_iter()
        .flat_map(|loadout| &loadout.equipped)
        .map(|pack| pack.install_id.as_str())
        .collect();
    let equipped_slots: HashMap<_, _> = store
        .loadout()
        .equipped
        .iter()
        .enumerate()
        .map(|(slot, pack)| (pack.install_id.as_str(), slot))
        .collect();
    let mut covers = HashMap::new();
    let records: Vec<_> = store.records().into_iter().map(|record| {
        let summary = store.installed_pack_summary(&record.install_id);
        let mut row = json!({
            "install_id": record.install_id,
            "package_id": record.package_id,
            "revision": record.revision,
            "active": active.as_ref().is_some_and(|active| active.install_id == record.install_id),
            "pending": pending.contains(&record.install_id) || pending_loadout.contains(record.install_id.as_str()),
            "equipped_slot": equipped_slots.get(record.install_id.as_str()).copied(),
            "pack_kind": "unknown",
            "display_name": null,
            "problem": "METADATA_UNAVAILABLE",
            "cover_url": null,
            "event_count": null,
            "binding_count": null,
            "variant_count": null,
            "banner_count": null,
            "bindings": [],
            "authority_class": record.authority_class.as_str(),
            "builtin": crate::media::builtin::is_builtin(&record.container_sha256),
            "publisher_claim": null,
            "installed_at": record.installed_at,
            "size_bytes": record.size_bytes,
            "game_id": "dota2",
            "presentation": null,
        });
        let Ok(summary) = summary else { return row };
        row["display_name"] = json!(summary.display_name);
        row["publisher_claim"] = json!(summary.publisher_claim);
        row["presentation"] = summary.presentation.as_ref().map_or(Value::Null, |presentation| json!({
            "description": presentation.description,
            "author": presentation.author,
            "languages": presentation.languages,
            "cover_url": null,
        }));
        row["problem"] = Value::Null;
        row["pack_kind"] = json!(summary.pack_kind.as_str());
        row["event_count"] = json!(summary.bindings.iter().map(|binding| &binding.event_id).collect::<HashSet<_>>().len());
        row["binding_count"] = json!(summary.bindings.len());
        row["variant_count"] = json!(summary.bindings.iter().map(|binding| binding.variant_count).sum::<usize>());
        row["banner_count"] = json!(summary.bindings.iter().map(|binding| binding.banner_count).sum::<usize>());
        row["bindings"] = json!(summary.bindings.iter().map(|binding| json!({
            "event_id": binding.event_id,
            "tier": binding.tier,
            "selection": binding.selection.map(|selection| selection.as_str()),
            "variant_count": binding.variant_count,
            "banner_count": binding.banner_count,
        })).collect::<Vec<_>>());
        match summary.cover {
            Ok(Some(cover)) => {
                let path = format!("/v1/cover/{}/{}", record.install_id, cover.sha256);
                let url = format!("kohbor-media://localhost{path}");
                row["cover_url"] = json!(&url);
                row["presentation"]["cover_url"] = json!(url);
                covers.insert(path, VisualEntry {
                    path: cover.path,
                    size_bytes: cover.size_bytes,
                    modified: cover.modified,
                    content_type: cover.content_type,
                });
            }
            Ok(None) => {}
            Err(_) => row["problem"] = json!("COVER_INVALID"),
        }
        row
    }).collect();
    (
        json!({"schema_version": "1.3.0", "records": records}),
        covers,
    )
}

fn list_json(store: &Store<NoHook>) -> Value {
    let active = store.active().map(|active| {
        json!({
            "install_id": active.install_id,
            "package_id": active.package_id,
            "revision": active.revision,
        })
    });
    let records: Vec<Value> = store
        .records()
        .into_iter()
        .map(|record| {
            json!({
                "install_id": record.install_id,
                "package_id": record.package_id,
                "revision": record.revision,
                "container_sha256": record.container_sha256,
                "authority_class": record.authority_class.as_str(),
                "publisher_claim": record.publisher_claim.as_str(),
            })
        })
        .collect();
    json!({
        "active": active,
        "records": records,
        "pending": store.pending_activations(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn store_open_failure_names_the_kind_and_caps_the_reason() {
        use super::{store_open_failure, StoreError};
        let denied = "create staging: Access is denied. (os error 5)";
        assert_eq!(
            store_open_failure(&StoreError::Io(denied.to_owned())),
            ("io", denied.to_owned())
        );
        let not_dir = StoreError::Corrupt("store root is not a real directory".to_owned());
        assert_eq!(store_open_failure(&not_dir).0, "corrupt");
        let (kind, reason) = store_open_failure(&StoreError::Io("x".repeat(1000)));
        assert_eq!(kind, "io");
        assert_eq!(reason.chars().count(), 240);
    }

    fn png_fixture(width: u32, height: u32) -> Vec<u8> {
        fn chunk(output: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            output.extend_from_slice(&(data.len() as u32).to_be_bytes());
            output.extend_from_slice(kind);
            output.extend_from_slice(data);
            output.extend_from_slice(&[0; 4]);
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut header = Vec::new();
        header.extend_from_slice(&width.to_be_bytes());
        header.extend_from_slice(&height.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &header);
        chunk(&mut png, b"IDAT", &[]);
        chunk(&mut png, b"IEND", &[]);
        png
    }

    #[test]
    fn installed_summary_counts_bindings_and_serves_an_inactive_verified_cover() {
        let temp = TempDir::new("installed-summary");
        let mut store = Store::open(
            &temp.path().join("store"),
            catalog(),
            kohbor_pack::Limits::default(),
        )
        .unwrap();
        let cover_bytes = png_fixture(640, 360);
        let fixture = crate::media::prewarm::test_support::package_with_cover(
            &temp,
            "summary.pack",
            &[
                BindingSpec {
                    event_id: "health_danger",
                    tier: None,
                    samples: 480,
                    visual: true,
                    visual_tail_ms: 900,
                },
                BindingSpec {
                    event_id: "hero_kill",
                    tier: None,
                    samples: 480,
                    visual: true,
                    visual_tail_ms: 900,
                },
            ],
            &cover_bytes,
        );
        let installed = install(&mut store, &fixture, "req-summary-install");
        let id = installed.record.unwrap().install_id;
        let (reply, covers) = super::pack_summaries_json(&store);
        let row = &reply["records"][0];
        assert_eq!(reply["schema_version"], "1.3.0");
        assert_eq!(
            row["builtin"], false,
            "a file import is not a built-in pack"
        );
        assert_eq!(row["display_name"], "Synthetic media service fixture");
        assert_eq!(row["event_count"], 2);
        assert_eq!(row["binding_count"], 2);
        assert_eq!(row["variant_count"], 2);
        assert_eq!(row["banner_count"], 2);
        assert_eq!(row["active"], false);
        assert_eq!(row["authority_class"], "local_import");
        assert_eq!(row["equipped_slot"], Value::Null);
        assert_eq!(row["pack_kind"], "basic");
        assert_eq!(row["game_id"], "dota2");
        assert!(row["installed_at"].as_u64().is_some());
        assert!(row["size_bytes"].as_u64().is_some());
        assert!(row["publisher_claim"].is_null());
        assert_eq!(
            row["presentation"]["description"],
            "Synthetic cover fixture"
        );
        assert_eq!(row["presentation"]["author"], "Kohbor test");
        assert_eq!(row["presentation"]["languages"][0], "en-US");
        let cover = row["cover_url"].as_str().unwrap();
        let path = cover.strip_prefix("kohbor-media://localhost").unwrap();
        let index = crate::media::prewarm::VisualIndex {
            covers: Arc::new(covers),
            ..Default::default()
        };
        let served = crate::media::protocol::serve(
            &crate::media::protocol::ProtocolRequest {
                method: "GET".into(),
                path: path.into(),
                query: None,
                range: None,
            },
            &index,
        );
        assert_eq!(served.status, 200);
        assert_eq!(served.body, cover_bytes);
        assert!(served
            .headers
            .iter()
            .any(|(name, value)| name == "Content-Type" && value == "image/png"));
        assert!(!reply.to_string().contains("hero_kill.webm"));
        let playback_path = path.replace("/v1/cover/", "/v1/");
        let inactive_playback = crate::media::protocol::serve(
            &crate::media::protocol::ProtocolRequest {
                method: "GET".into(),
                path: playback_path,
                query: None,
                range: None,
            },
            &index,
        );
        assert_eq!(inactive_playback.status, 404);
        let digest = format!("{:x}", Sha256::digest(&cover_bytes));
        assert_eq!(path, format!("/v1/cover/{id}/{digest}"));
        let cover = index.covers.get(path).expect("verified cover route");
        assert_eq!(
            cover.path,
            store
                .root()
                .join("revisions")
                .join(&id)
                .join("cover")
                .join(format!("{digest}.png"))
        );
        fs::remove_file(&cover.path).unwrap();
        let (reply, covers) = super::pack_summaries_json(&store);
        assert_eq!(reply["records"][0]["problem"], "COVER_INVALID");
        assert!(reply["records"][0]["cover_url"].is_null());
        assert!(covers.is_empty());
    }

    #[test]
    fn installed_summary_groups_tiers_and_keeps_missing_descriptor_local_to_one_pack() {
        let temp = TempDir::new("installed-summary-tiers");
        let mut store = Store::open(
            &temp.path().join("store"),
            catalog(),
            kohbor_pack::Limits::default(),
        )
        .unwrap();
        let multi = |tier| BindingSpec {
            event_id: "multi_kill",
            tier: Some(tier),
            samples: 480,
            visual: true,
            visual_tail_ms: 900,
        };
        let with_visual = package(&temp, "tiers.pack", &[multi(4), multi(2)]);
        let id = install(&mut store, &with_visual, "req-summary-tiers")
            .record
            .unwrap()
            .install_id;
        let without_visual = wav_fixture(&temp, "audio.only", "hero_kill");
        let audio_id = install(&mut store, &without_visual, "req-summary-audio")
            .record
            .unwrap()
            .install_id;
        activate(&mut store, "req-summary-active", &audio_id);
        let deferred = store
            .activate(
                "req-summary-defer",
                &id,
                ActivationPolicy::AfterMatch,
                &kohbor_pack::store::ActivationState {
                    match_active: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(deferred.status.as_str(), "deferred");
        let (reply, covers) = super::pack_summaries_json(&store);
        assert_eq!(reply["records"][0]["event_count"], 1);
        assert_eq!(reply["records"][0]["binding_count"], 2);
        assert_eq!(reply["records"][0]["banner_count"], 2);
        assert_eq!(reply["records"][0]["pending"], true);
        assert!(
            covers.is_empty(),
            "legacy packs without presentation covers keep a null cover URL"
        );
        assert!(reply["records"][0]["cover_url"].is_null());
        assert_eq!(reply["records"][1]["active"], true);
        assert_eq!(reply["records"][1]["pending"], false);
        assert!(reply["records"][1]["cover_url"].is_null());
        assert!(reply["records"][1]["problem"].is_null());

        fs::write(
            store
                .root()
                .join("revisions")
                .join(id)
                .join("descriptor.json"),
            b"{}",
        )
        .unwrap();
        let (reply, covers) = super::pack_summaries_json(&store);
        assert_eq!(reply["records"][0]["problem"], "METADATA_UNAVAILABLE");
        assert!(reply["records"][0]["event_count"].is_null());
        assert_eq!(reply["records"][1]["event_count"], 1);
        assert!(covers.is_empty());
    }

    #[test]
    fn drawer_visual_url_requires_verified_nonactive_media_and_match_blocks_preview() {
        let temp = TempDir::new("drawer-preview-route");
        let match_active = Arc::new(AtomicBool::new(false));
        let observed_match = match_active.clone();
        let service = setup(
            &temp.path().join("store"),
            Arc::new(move || observed_match.load(Ordering::Acquire)),
            passing_probe(),
            Box::new(|_| {}),
            DEFAULT_RESUME_INTERVAL_MS,
            0,
        );
        let active_package = wav_fixture(&temp, "active-pack", "health_danger");
        let active_id = install_via_service(&service.handle, &active_package, "req-active-0001");
        service
            .handle
            .activate("req-active-0002", &active_id, ActivationPolicy::NowIfIdle)
            .expect("activate first pack");
        let _ = receive_swap(&service.engine_rx);

        let inactive_package = package(
            &temp,
            "inactive-pack",
            &[BindingSpec {
                event_id: "hero_kill",
                tier: None,
                samples: 480,
                visual: true,
                visual_tail_ms: 900,
            }],
        );
        let inactive_id =
            install_via_service(&service.handle, &inactive_package, "req-inactive-0001");
        assert_eq!(
            service
                .handle
                .variant_visual_url(&active_id, "health_danger", None, "v1"),
            Ok(json!({"visual_url": null})),
            "verified active audio-only variants have no visual URL"
        );
        let response = service
            .handle
            .variant_visual_url(&inactive_id, "hero_kill", None, "v1")
            .expect("verified installed variant returns a visual route");
        let url = response["visual_url"].as_str().expect("visual url");
        assert!(url.starts_with("kohbor-media://localhost/v1/ins_0000000002/"));
        assert!(!response.to_string().contains("visual-0.webm"));
        let route = url.strip_prefix("kohbor-media://localhost").unwrap();
        let index = service.visuals.lock().unwrap().clone();
        let served = crate::media::protocol::serve(
            &crate::media::protocol::ProtocolRequest {
                method: "GET".into(),
                path: route.to_owned(),
                query: None,
                range: None,
            },
            &index,
        );
        assert_eq!(served.status, 200);
        assert!(served
            .headers
            .iter()
            .any(|(name, value)| name == "Content-Type" && value == "video/webm"));
        let entry = index.preview_entries.get(route).unwrap();
        fs::write(&entry.path, b"tampered").unwrap();
        let tampered = crate::media::protocol::serve(
            &crate::media::protocol::ProtocolRequest {
                method: "GET".into(),
                path: route.to_owned(),
                query: None,
                range: None,
            },
            &index,
        );
        assert_eq!(tampered.status, 404, "changed media is no longer served");

        match_active.store(true, Ordering::Release);
        let map = service.handle.installed_event_map(&inactive_id).unwrap();
        assert_eq!(map["active"]["install_id"], inactive_id);
        assert_eq!(map["media_match_active"], true);
        assert_eq!(
            service
                .handle
                .variant_visual_url(&inactive_id, "hero_kill", None, "v1"),
            Err("AUDITION_MATCH_ACTIVE".to_owned())
        );
        assert_eq!(
            service
                .handle
                .audition_installed_variant(&inactive_id, "hero_kill", None, "v1", 1,),
            Err("AUDITION_MATCH_ACTIVE".to_owned())
        );
        assert!(matches!(
            service.engine_rx.audition.try_recv(),
            Err(TryRecvError::Empty)
        ));
        finish(service);
    }

    #[test]
    fn installed_map_reads_verified_variants_without_changing_active_pack_or_visual_index() {
        let temp = TempDir::new("installed-event-map");
        let service = default_service(&temp.path().join("store"));
        let active = package(
            &temp,
            "active-visual",
            &[BindingSpec {
                event_id: "hero_kill",
                tier: None,
                samples: 480,
                visual: true,
                visual_tail_ms: 900,
            }],
        );
        let active_id = install_via_service(&service.handle, &active, "req-map-active-1");
        service
            .handle
            .activate("req-map-active-2", &active_id, ActivationPolicy::NowIfIdle)
            .unwrap();
        let _ = receive_swap(&service.engine_rx);
        let other = crate::media::prewarm::test_support::package_with_caption(
            &temp,
            "other-visual",
            BindingSpec {
                event_id: "hero_kill",
                tier: None,
                samples: 480,
                visual: true,
                visual_tail_ms: 900,
            },
            "On the move!",
        );
        let other_id = install_via_service(&service.handle, &other, "req-map-other-1");
        let before = service.handle.list().unwrap();
        let index = service.visuals.lock().unwrap().clone();
        let map = service.handle.installed_event_map(&other_id).unwrap();
        assert_eq!(map["schema_version"], "1.3.0");
        assert_eq!(map["active"]["install_id"], other_id);
        assert_eq!(map["media_match_active"], false);
        let voice = map["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["event_id"] == "hero_kill")
            .unwrap();
        assert_eq!(voice["state"], "ready");
        assert_eq!(
            voice["variants"][0],
            json!({
                "variant_id": "v1", "clip_id": "kohbor-en-0001", "caption": "On the move!",
                "duration_ms": 10, "has_visual": true, "install_id": other_id,
                "package_id": "other-visual", "equipped_slot": 0,
                "state": "ready", "reason": "NONE"
            })
        );
        assert_eq!(voice["event_group"], "basic");
        assert_eq!(voice["sources"][0]["install_id"], other_id);
        assert_eq!(voice["sources"][0]["state"], "ready");
        assert_eq!(service.handle.list().unwrap(), before);
        assert!(Arc::ptr_eq(&index, &service.visuals.lock().unwrap()));
        assert!(matches!(
            service.engine_rx.audition.try_recv(),
            Err(TryRecvError::Empty)
        ));
        assert_eq!(
            service.handle.installed_event_map("ins_9999999999"),
            Err("UNKNOWN_INSTALL".to_owned())
        );
        assert_eq!(
            service.handle.installed_event_map(&active_id).unwrap(),
            service.handle.event_map().unwrap()
        );
        let active_visual = service
            .handle
            .variant_visual_url(&active_id, "hero_kill", None, "v1")
            .unwrap();
        assert!(active_visual["visual_url"]
            .as_str()
            .unwrap()
            .starts_with(&format!("kohbor-media://localhost/v1/{active_id}/")));
        let visual_url = service
            .handle
            .variant_visual_url(&other_id, "hero_kill", None, "v1")
            .unwrap();
        let url = visual_url["visual_url"].as_str().unwrap();
        let route = url.strip_prefix("kohbor-media://localhost").unwrap();
        let visual_path = service.visuals.lock().unwrap().preview_entries[route]
            .path
            .clone();
        fs::write(visual_path, b"tampered").unwrap();
        let map = service.handle.installed_event_map(&other_id).unwrap();
        let voice = map["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["event_id"] == "hero_kill")
            .unwrap();
        assert_eq!(voice["state"], "invalid_media");
        assert_eq!(voice["variants"], json!([]));
        finish(service);
    }

    use std::fs;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::{self, TryRecvError};
    use std::sync::{Arc, Barrier};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use kohbor_pack::store::{ActivationPolicy, Store};
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};

    use super::{
        new_facts_handle, spawn_media_service, FactsHandle, MediaHandle, ServiceConfig,
        DEFAULT_JOB_TIMEOUT, DEFAULT_RESUME_INTERVAL_MS,
    };
    use crate::audio::lanes::{lanes, Control, EngineRx, EngineShared, CONTROL_LANE};
    use crate::audio::resolve::PrewarmTable;
    use crate::media::inventory::{media_status, MediaFacts};
    use crate::media::prewarm::test_support::{
        activate, catalog, install, install_request_json, package, webm, BindingSpec, Package,
        TempDir,
    };
    use crate::media::prewarm::{new_visual_index_handle, VisualIndexHandle};

    struct RunningService {
        handle: MediaHandle,
        join: JoinHandle<()>,
        shared: Arc<EngineShared>,
        facts: FactsHandle,
        visuals: VisualIndexHandle,
        engine_rx: EngineRx,
    }

    fn setup(
        root: &std::path::Path,
        match_active: Arc<dyn Fn() -> bool + Send + Sync>,
        probe: Arc<dyn Fn(kohbor_events::EventId) -> Option<bool> + Send + Sync>,
        sleeper: Box<dyn FnMut(u64) + Send>,
        resume_interval_ms: u64,
        pause_ms_per_key: u64,
    ) -> RunningService {
        setup_with_job_timeout(
            root,
            match_active,
            probe,
            sleeper,
            resume_interval_ms,
            pause_ms_per_key,
            EVENT_WAIT,
        )
    }

    fn setup_with_job_timeout(
        root: &std::path::Path,
        match_active: Arc<dyn Fn() -> bool + Send + Sync>,
        probe: Arc<dyn Fn(kohbor_events::EventId) -> Option<bool> + Send + Sync>,
        sleeper: Box<dyn FnMut(u64) + Send>,
        resume_interval_ms: u64,
        pause_ms_per_key: u64,
        job_timeout: Duration,
    ) -> RunningService {
        let shared = Arc::new(EngineShared::new());
        let (engine, engine_rx) = lanes(thread::current(), shared.clone());
        let facts = new_facts_handle();
        let visuals = new_visual_index_handle();
        let config = ServiceConfig {
            root: root.to_path_buf(),
            catalog: catalog(),
            engine,
            engine_shared: shared.clone(),
            visual_index: visuals.clone(),
            facts: facts.clone(),
            probe,
            match_active,
            sleeper,
            resume_interval_ms,
            job_timeout,
            pause_ms_per_key,
            builtin: None,
        };
        let (handle, join) = spawn_media_service(config).expect("spawn named media service thread");
        RunningService {
            handle,
            join,
            shared,
            facts,
            visuals,
            engine_rx,
        }
    }

    fn idle_match() -> Arc<dyn Fn() -> bool + Send + Sync> {
        Arc::new(|| false)
    }

    fn passing_probe() -> Arc<dyn Fn(kohbor_events::EventId) -> Option<bool> + Send + Sync> {
        Arc::new(|_| Some(true))
    }

    fn default_service(root: &std::path::Path) -> RunningService {
        setup(
            root,
            idle_match(),
            passing_probe(),
            Box::new(|_| {}),
            DEFAULT_RESUME_INTERVAL_MS,
            0,
        )
    }

    fn install_via_service(service: &MediaHandle, package: &Package, request_id: &str) -> String {
        let request = install_request_json(package, request_id, "never");
        let result = service
            .install(&request)
            .expect("service installs generated package");
        assert_eq!(
            result["status"], "installed",
            "install command never activates the revision"
        );
        result["record"]["install_id"]
            .as_str()
            .expect("install result carries install id")
            .to_owned()
    }

    /// Wait bound for events a test EXPECTS to happen (table swap, probe request, join). The service
    /// thread has to be scheduled and decode fixtures; under heavy parallel load a 2 s bound expired
    /// before the thread ran. It is also the job timeout of every service these tests start: the pack
    /// store flushes each file and directory, and on a busy hard disk one install took longer than the
    /// production ten seconds. This is a hang guard, not a latency requirement: the tests that assert
    /// bounded behaviour (full channel, "within two seconds after release") keep their own bounds.
    const EVENT_WAIT: Duration = Duration::from_secs(120);

    fn receive_swap(receiver: &EngineRx) -> Arc<PrewarmTable> {
        match receiver
            .control
            .recv_timeout(EVENT_WAIT)
            .expect("service sends a control message")
        {
            Control::SwapTable { table } => table,
            _ => panic!("service sends a table swap for active media"),
        }
    }

    fn snapshot_facts(handle: &FactsHandle) -> MediaFacts {
        handle.lock().expect("facts lock is available").clone()
    }

    /// Creating the store flushes to disk. A test that stops the service right after starting it
    /// waits here first, so that the two-second bound in `finish` measures the shutdown only.
    fn await_store_open(handle: &MediaHandle) {
        assert!(handle.list().is_ok(), "list waits behind the store open");
    }

    fn finish(service: RunningService) {
        service.handle.shutdown();
        assert_eq!(
            service.handle.list(),
            Err("CANCELLED".to_owned()),
            "calls after shutdown are cancelled"
        );
        let (joined_tx, joined_rx) = mpsc::sync_channel(1);
        let waiter = thread::spawn(move || {
            let joined = service.join.join().is_ok();
            let _ = joined_tx.send(joined);
        });
        assert_eq!(
            joined_rx.recv_timeout(Duration::from_secs(2)),
            Ok(true),
            "media service joins before its two-second deadline"
        );
        assert!(
            waiter.join().is_ok(),
            "bounded join waiter exits after service thread"
        );
    }

    fn wav_fixture(temp: &TempDir, package_id: &str, event_id: &'static str) -> Package {
        package(
            temp,
            package_id,
            &[BindingSpec {
                event_id,
                tier: None,
                samples: 480,
                visual: false,
                visual_tail_ms: 0,
            }],
        )
    }

    #[test]
    fn facts_handle_starts_unavailable_and_empty() {
        let facts = new_facts_handle();
        let snapshot = snapshot_facts(&facts);
        assert!(!snapshot.store_ok, "facts start with store unavailable");
        assert!(
            snapshot.critical.is_empty(),
            "facts start without fabricated critical rows"
        );
    }

    #[test]
    fn production_resume_cadence_constant_is_two_seconds() {
        assert_eq!(
            DEFAULT_RESUME_INTERVAL_MS, 2_000,
            "production deferred-resume cadence is two seconds"
        );
    }

    #[test]
    fn production_job_timeout_constant_is_ten_seconds() {
        assert_eq!(
            DEFAULT_JOB_TIMEOUT,
            Duration::from_secs(10),
            "production callers wait ten seconds for a media job that has a bounded wait"
        );
    }

    #[test]
    fn a_job_that_outlives_the_configured_timeout_is_unavailable_and_the_service_recovers() {
        let temp = TempDir::new("job-timeout");
        let (service, release, install_id) = held_service(&temp);
        let started = std::time::Instant::now();
        assert_eq!(
            service.handle.list(),
            Err("CAPABILITY_UNAVAILABLE".to_owned())
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the caller waits for the configured timeout, not the production one"
        );

        let _ = release.send(());
        let table = receive_swap(&service.engine_rx);
        assert_eq!(table.install_id.as_deref(), Some(install_id.as_str()));
        finish(service);
    }

    /// A service whose thread is held in the startup prewarm of an active pack, so every job
    /// outlives the 50 ms job timeout until the returned sender is used or dropped.
    fn held_service(temp: &TempDir) -> (RunningService, mpsc::SyncSender<()>, String) {
        let root = temp.path().join("store");
        let pkg = wav_fixture(temp, "held-active-pack", "health_danger");
        let mut store = Store::open(&root, catalog(), kohbor_pack::Limits::default())
            .expect("open held fixture store");
        let install_id = install(&mut store, &pkg, "req-held-install-0001")
            .record
            .expect("fixture returns install record")
            .install_id;
        activate(&mut store, "req-held-active-0001", &install_id);
        drop(store);

        let (release_tx, release_rx) = mpsc::sync_channel(1);
        let mut blocked = false;
        let service = setup_with_job_timeout(
            &root,
            idle_match(),
            passing_probe(),
            Box::new(move |_| {
                if !std::mem::replace(&mut blocked, true) {
                    let _ = release_rx.recv();
                }
            }),
            DEFAULT_RESUME_INTERVAL_MS,
            1,
            Duration::from_millis(50),
        );
        (service, release_tx, install_id)
    }

    #[test]
    fn a_slow_pack_check_install_or_activation_reports_its_real_result() {
        let temp = TempDir::new("slow-install");
        let pkg = wav_fixture(&temp, "slow-install-pack", "health_danger");
        let source = pkg.package_path.to_string_lossy().into_owned();
        let request = install_request_json(&pkg, "req-slow-install-0001", "never");
        let (service, release, active_id) = held_service(&temp);

        let (result_tx, result_rx) = mpsc::channel();
        let mut callers = Vec::new();
        for step in ["check", "install", "activate"] {
            let (handle, tx) = (service.handle.clone(), result_tx.clone());
            let (source, request, active_id) = (source.clone(), request.clone(), active_id.clone());
            callers.push(thread::spawn(move || {
                let result = match step {
                    "check" => handle.summarize_package(&source),
                    "install" => handle.install(&request),
                    _ => handle.activate(
                        "req-slow-activate-0001",
                        &active_id,
                        ActivationPolicy::NowIfIdle,
                    ),
                };
                let _ = tx.send((step, result));
            }));
        }
        assert_eq!(
            result_rx.recv_timeout(Duration::from_millis(500)),
            Err(mpsc::RecvTimeoutError::Timeout),
            "no step answers while its job is still waiting to run"
        );
        assert_eq!(
            service.handle.list(),
            Err("CAPABILITY_UNAVAILABLE".to_owned()),
            "a plain read keeps the bounded wait"
        );

        let _ = release.send(());
        let mut statuses = std::collections::BTreeMap::new();
        for _ in 0..3 {
            let (step, result) = result_rx
                .recv_timeout(EVENT_WAIT)
                .expect("each step answers after the service is free");
            statuses.insert(step, result.map(|value| value["status"].clone()));
        }
        assert_eq!(statuses["check"], Ok(json!("valid")));
        assert_eq!(statuses["install"], Ok(json!("installed")));
        assert_eq!(statuses["activate"], Ok(json!("active")));
        for caller in callers {
            assert!(caller.join().is_ok(), "caller exits after its result");
        }
        finish(service);
    }

    #[test]
    fn a_slow_removal_or_loadout_change_reports_its_real_result() {
        let temp = TempDir::new("slow-loadout");
        let (service, release, active_id) = held_service(&temp);

        let (result_tx, result_rx) = mpsc::channel();
        let mut callers = Vec::new();
        for step in ["remove", "loadout", "cancel loadout", "cancel activation"] {
            let (handle, tx) = (service.handle.clone(), result_tx.clone());
            let active_id = active_id.clone();
            callers.push(thread::spawn(move || {
                let result = match step {
                    "remove" => handle.uninstall(&active_id),
                    "loadout" => handle.set_loadout(&json!({
                        "schema_version": "1.0.0",
                        "request_id": "req-slow-loadout-0001",
                        "install_ids": [active_id],
                        "event_locks": {},
                        "match_consistency": false,
                        "policy": "now_if_idle",
                    })),
                    "cancel loadout" => handle.cancel_loadout(),
                    _ => handle.cancel_pending_activation(&active_id),
                };
                let _ = tx.send((step, result));
            }));
        }
        assert_eq!(
            result_rx.recv_timeout(Duration::from_millis(500)),
            Err(mpsc::RecvTimeoutError::Timeout),
            "no change answers while its job is still waiting to run"
        );

        let _ = release.send(());
        let mut results = std::collections::BTreeMap::new();
        for _ in 0..callers.len() {
            let (step, result) = result_rx
                .recv_timeout(EVENT_WAIT)
                .expect("each change answers after the service is free");
            results.insert(step, result);
        }
        let refusal = results["remove"].clone().expect_err("the pack is in use");
        assert!(refusal.starts_with("UNINSTALL_"), "{refusal}");
        assert_eq!(
            results["loadout"].as_ref().map(|v| v["status"].clone()),
            Ok(json!("active"))
        );
        for step in ["cancel loadout", "cancel activation"] {
            assert_eq!(
                results[step].as_ref().map(|v| v["cancelled"].clone()),
                Ok(json!(false)),
                "{step}"
            );
        }
        for caller in callers {
            assert!(caller.join().is_ok(), "caller exits after its result");
        }
        finish(service);
    }

    #[test]
    fn shutdown_ends_the_wait_for_a_slow_install() {
        let temp = TempDir::new("slow-install-shutdown");
        let pkg = wav_fixture(&temp, "slow-shutdown-pack", "health_danger");
        let request = install_request_json(&pkg, "req-slow-shutdown-0001", "never");
        let (service, release, _) = held_service(&temp);

        let (result_tx, result_rx) = mpsc::channel();
        let handle = service.handle.clone();
        let caller = thread::spawn(move || {
            let _ = result_tx.send(handle.install(&request));
        });
        assert_eq!(
            result_rx.recv_timeout(Duration::from_millis(500)),
            Err(mpsc::RecvTimeoutError::Timeout),
            "the install is still waiting"
        );
        service.handle.shutdown();
        assert_eq!(
            result_rx.recv_timeout(Duration::from_secs(5)),
            Ok(Err("CANCELLED".to_owned())),
            "shutdown answers the caller while the service thread is still busy"
        );
        assert!(caller.join().is_ok(), "caller exits after its result");
        let _ = release.send(());
        let _ = receive_swap(&service.engine_rx);
        finish(service);
    }

    #[test]
    fn available_store_publishes_store_ok_with_empty_initial_inventory() {
        let temp = TempDir::new("initial-facts");
        let service = default_service(&temp.path().join("store"));
        let listing = service
            .handle
            .list()
            .expect("list waits behind successful store open");
        assert!(
            listing["active"].is_null(),
            "new store has no active revision"
        );
        let event_map = service
            .handle
            .event_map()
            .expect("event map waits behind successful store open");
        assert_eq!(event_map["schema_version"], "1.3.0");
        assert!(event_map["events"].is_array());
        let facts = snapshot_facts(&service.facts);
        assert!(facts.store_ok, "successful Store::open publishes store_ok");
        assert_eq!(
            facts.critical.first().map(|fact| fact.mapped),
            Some(false),
            "no active table publishes an unmapped critical fact"
        );
        finish(service);
    }

    #[test]
    fn uninstall_command_preserves_a_pack_and_refuses_during_a_match() {
        let temp = TempDir::new("uninstall-match-guard");
        let match_active = Arc::new(AtomicBool::new(false));
        let observed_match = match_active.clone();
        let service = setup(
            &temp.path().join("store"),
            Arc::new(move || observed_match.load(Ordering::Acquire)),
            passing_probe(),
            Box::new(|_| {}),
            0,
            0,
        );
        let package = wav_fixture(&temp, "uninstall-match", "first_blood");
        let install_id = install_via_service(&service.handle, &package, "uninstall-match-001");
        match_active.store(true, Ordering::Release);

        assert_eq!(
            service.handle.uninstall(&install_id),
            Err("MATCH_ACTIVE".to_owned())
        );
        let listing = service.handle.list().expect("library remains readable");
        assert!(listing["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|record| { record["install_id"].as_str() == Some(install_id.as_str()) }));
        finish(service);
    }

    #[test]
    fn uninstall_command_returns_typed_store_refusal_codes() {
        let temp = TempDir::new("uninstall-typed-refusal");
        let service = default_service(&temp.path().join("store"));
        let package = wav_fixture(&temp, "uninstall-active", "first_blood");
        let install_id = install_via_service(&service.handle, &package, "uninstall-active-001");
        let activation = service
            .handle
            .activate(
                "uninstall-activate-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("activate fixture pack");
        assert_eq!(activation["status"], "active");

        assert_eq!(
            service.handle.uninstall(&install_id),
            Err("UNINSTALL_ACTIVE".to_owned())
        );
        finish(service);
    }

    #[test]
    fn failing_store_returns_media_invalid_for_every_command() {
        let temp = TempDir::new("unavailable-store");
        let file = temp.path().join("not-a-directory");
        fs::write(&file, b"store root is a file").expect("create invalid store-root file");
        let service = default_service(&file);
        assert_eq!(
            service.handle.inspect("missing.media"),
            Err("MEDIA_INVALID".to_owned()),
            "unavailable store rejects inspect command"
        );
        assert_eq!(
            service.handle.install(b"{}"),
            Err("MEDIA_INVALID".to_owned()),
            "unavailable store rejects install command"
        );
        assert_eq!(
            service.handle.activate(
                "req-activate-001",
                "ins_0000000001",
                ActivationPolicy::NowIfIdle
            ),
            Err("MEDIA_INVALID".to_owned()),
            "unavailable store rejects activation command"
        );
        assert_eq!(
            service.handle.list(),
            Err("MEDIA_INVALID".to_owned()),
            "unavailable store rejects list command"
        );
        let facts = snapshot_facts(&service.facts);
        assert!(!facts.store_ok, "failed store open keeps store_ok false");
        assert!(
            facts.critical.is_empty(),
            "failed store open publishes no critical facts"
        );
        service.shared.heartbeat_ms.store(10, Ordering::Release);
        service
            .shared
            .device_available
            .store(true, Ordering::Release);
        assert_eq!(
            media_status(&facts, &service.shared, 10),
            ("not_ready", Some("MEDIA_INVALID")),
            "healthy engine reports the unavailable media store as not ready"
        );
        finish(service);
    }

    #[test]
    fn inspect_returns_hash_and_size_without_installing_package() {
        let temp = TempDir::new("inspect-valid");
        let pkg = wav_fixture(&temp, "inspect-valid-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let result = service
            .handle
            .inspect(pkg.package_path.to_str().expect("test path is Unicode"))
            .expect("bounded inspect reads package container");
        assert_eq!(
            result["container_sha256"], pkg.digest,
            "inspect reports the package container hash"
        );
        assert_eq!(
            result["size_bytes"].as_u64(),
            fs::metadata(&pkg.package_path)
                .ok()
                .map(|metadata| metadata.len()),
            "inspect reports actual package size"
        );
        let listing = service
            .handle
            .list()
            .expect("list confirms inspect has no store side effect");
        assert!(
            listing["records"]
                .as_array()
                .expect("records is array")
                .is_empty(),
            "inspect does not install a record"
        );
        finish(service);
    }

    #[test]
    fn inspect_of_missing_file_returns_media_invalid() {
        let temp = TempDir::new("inspect-missing");
        let service = default_service(&temp.path().join("store"));
        assert_eq!(
            service.handle.inspect(
                temp.path()
                    .join("missing.zip")
                    .to_str()
                    .expect("path is Unicode")
            ),
            Err("MEDIA_INVALID".to_owned()),
            "missing source cannot be inspected"
        );
        finish(service);
    }

    #[test]
    fn event_map_has_unavailable_and_not_voiced_catalog_rows() {
        let temp = TempDir::new("event-map-catalog-rows");
        let catalog = catalog();
        let store = Store::open(
            &temp.path().join("store"),
            catalog.clone(),
            kohbor_pack::Limits::default(),
        )
        .expect("open empty media store");
        let event_map = super::active_event_map_json(&store, &catalog, &PrewarmTable::empty());
        let rows = event_map["events"]
            .as_array()
            .expect("event map exposes an array");
        assert_eq!(event_map["schema_version"], "1.3.0");
        let mut expected_keys = Vec::new();
        for event in &catalog.events {
            if let Some((first, last)) = event.tier_range {
                expected_keys.extend((first..=last).map(|tier| (event.id.as_str(), json!(tier))));
            } else {
                expected_keys.push((event.id.as_str(), Value::Null));
            }
        }
        let actual_keys: Vec<_> = rows
            .iter()
            .map(|row| {
                let id = row["event_id"].as_str().expect("row has an event ID");
                let tier = row.get("tier").expect("row has a nullable tier");
                (id, tier.clone())
            })
            .collect();
        assert_eq!(actual_keys, expected_keys, "one row per active catalog key");

        let row = |event_id: &str, tier: Option<u64>| {
            rows.iter().find(|row| {
                row["event_id"] == event_id
                    && row["tier"].as_u64() == tier
                    && (tier.is_some() || row["tier"].is_null())
            })
        };
        let first_blood = row("first_blood", None).expect("unavailable event is listed");
        assert_eq!(first_blood["state"], "detector_unavailable");
        assert_eq!(first_blood["reason"], "EVENT_UNAVAILABLE");
        assert_eq!(first_blood["variants"], json!([]));

        let respawn = row("hero_respawn", None).expect("not-voiced event is listed");
        assert_eq!(respawn["state"], "not_voiced");
        assert_eq!(respawn["reason"], "NOT_VOICED");
        assert_eq!(respawn["variants"], json!([]));

        for event_id in ["clutch_kill", "posthumous_kill", "comeback_kill"] {
            let special = row(event_id, None).expect("proposed special event is listed");
            assert_eq!(special["event_group"], "special");
            assert_eq!(special["state"], "detector_unavailable");
            assert_eq!(special["reason"], "LIVE_CAPTURE_REQUIRED");
        }

        assert!(
            row("latency_probe", None).is_none(),
            "test-only events stay out of the production map"
        );
    }

    #[test]
    fn inspect_with_limit_accepts_files_at_and_under_limit_and_rejects_over() {
        let temp = TempDir::new("inspect-limit");
        let limit = 4;
        for (name, bytes, expected_size) in [
            ("under.bin", &b"abc"[..], Some(3)),
            ("at.bin", &b"abcd"[..], Some(4)),
            ("over.bin", &b"abcde"[..], None),
        ] {
            let path = temp.path().join(name);
            fs::write(&path, bytes).expect("write small inspect fixture");
            let result =
                super::inspect_with_limit(path.to_str().expect("test path is Unicode"), limit);

            match expected_size {
                Some(size) => assert_eq!(
                    result.expect("file at or under the limit is inspectable")["size_bytes"]
                        .as_u64(),
                    Some(size)
                ),
                None => assert_eq!(result, Err("MEDIA_INVALID".to_owned())),
            }
        }
    }

    #[test]
    fn inspect_with_limit_rejects_a_directory() {
        let temp = TempDir::new("inspect-directory");
        let directory = temp.path().join("directory");
        fs::create_dir(&directory).expect("create inspect directory fixture");

        assert_eq!(
            super::inspect_with_limit(directory.to_str().expect("test path is Unicode"), 4),
            Err("MEDIA_INVALID".to_owned())
        );
    }

    #[test]
    fn inspect_refuses_paths_longer_than_1024_characters() {
        let temp = TempDir::new("inspect-long");
        let service = default_service(&temp.path().join("store"));
        let too_long = "x".repeat(1_025);
        assert_eq!(
            service.handle.inspect(&too_long),
            Err("MEDIA_INVALID".to_owned()),
            "path character limit is enforced before file access"
        );
        finish(service);
    }

    #[test]
    fn package_summary_reports_valid_package_contents_without_install_side_effects() {
        let temp = TempDir::new("package-summary-valid");
        let pkg = package(
            &temp,
            "summary-valid-pack",
            &[
                BindingSpec {
                    event_id: "health_danger",
                    tier: None,
                    samples: 480,
                    visual: true,
                    visual_tail_ms: 900,
                },
                BindingSpec {
                    event_id: "hero_kill",
                    tier: None,
                    samples: 480,
                    visual: false,
                    visual_tail_ms: 0,
                },
            ],
        );
        let store_root = temp.path().join("store");
        let service = default_service(&store_root);

        let summary = service
            .handle
            .summarize_package(pkg.package_path.to_str().expect("test path is Unicode"))
            .expect("valid package is summarized through staging");

        assert_eq!(summary["status"], "valid");
        assert_eq!(summary["display_name"], "Synthetic media service fixture");
        assert_eq!(summary["package_id"], pkg.package_id);
        assert_eq!(summary["revision"], 1);
        assert_eq!(summary["event_count"], 2);
        assert_eq!(summary["binding_count"], 2);
        assert_eq!(summary["variant_count"], 2);
        assert_eq!(summary["banner_count"], 1);
        assert_eq!(summary["container_sha256"], pkg.digest);
        assert_eq!(summary["signature_state"], "unavailable");
        assert_eq!(summary["trust_state"], "local_import");
        assert_eq!(summary["publisher_claim"], "none");
        assert!(summary["rejection_reason"].is_null());
        assert_eq!(
            summary["size_bytes"],
            fs::metadata(&pkg.package_path)
                .expect("package metadata is readable")
                .len()
        );

        let listing = service
            .handle
            .list()
            .expect("summary leaves store listable");
        assert_eq!(listing["records"], json!([]));
        assert!(listing["active"].is_null());
        assert_eq!(
            fs::read_dir(store_root.join("staging"))
                .expect("store staging root is readable")
                .count(),
            0,
            "summary removes its temporary staging directory"
        );
        finish(service);
    }

    #[test]
    fn package_summary_returns_a_specific_reason_for_a_rejected_package() {
        let temp = TempDir::new("package-summary-rejected");
        let source = temp.path().join("invalid.zip");
        fs::write(&source, b"not a zip").expect("write invalid package fixture");
        let store_root = temp.path().join("store");
        let service = default_service(&store_root);

        let summary = service
            .handle
            .summarize_package(source.to_str().expect("test path is Unicode"))
            .expect("invalid package receives a read-only rejection summary");

        assert_eq!(summary["status"], "rejected");
        assert_eq!(summary["rejection_reason"], "not_a_zip");
        assert_eq!(summary["size_bytes"], 9);
        assert_eq!(summary["signature_state"], "not_assessed");
        assert_eq!(summary["trust_state"], "not_assessed");
        assert!(summary["display_name"].is_null());
        let listing = service
            .handle
            .list()
            .expect("rejected summary leaves store listable");
        assert_eq!(listing["records"], json!([]));
        assert_eq!(
            fs::read_dir(store_root.join("staging"))
                .expect("store staging root is readable")
                .count(),
            0,
            "rejected summary removes partial staging files"
        );
        finish(service);
    }

    #[test]
    fn picker_bytes_reuse_validation_and_install_and_clean_up_each_temporary_upload() {
        let temp = TempDir::new("picker-bytes");
        let pkg = wav_fixture(&temp, "picker-bytes-pack", "hero_kill");
        let bytes = fs::read(&pkg.package_path).expect("read fixture as a picker would");
        let root = temp.path().join("store");
        let service = default_service(&root);
        let check_clean = || {
            assert!(fs::read_dir(root.join("staging"))
                .expect("read store staging")
                .next()
                .is_none());
        };

        let valid = service.handle.package_bytes(&bytes, None).unwrap();
        assert_eq!(valid["status"], "valid");
        assert_eq!(valid["container_sha256"], pkg.digest);
        assert_eq!(service.handle.list().unwrap()["records"], json!([]));
        check_clean();

        let invalid = service.handle.package_bytes(b"bad ZIP", None).unwrap();
        assert_eq!(invalid["rejection_reason"], "not_a_zip");
        check_clean();

        let mismatch = service
            .handle
            .package_bytes(
                &bytes,
                Some(("req-picker-wrong-digest".into(), "0".repeat(64))),
            )
            .unwrap();
        assert_eq!(mismatch["status"], "rejected");
        assert_eq!(mismatch["reason"], "SOURCE_INVALID");
        assert_eq!(service.handle.list().unwrap()["records"], json!([]));
        check_clean();

        let installed = service
            .handle
            .package_bytes(&bytes, Some(("req-picker-install".into(), pkg.digest)))
            .unwrap();
        assert_eq!(installed["status"], "installed");
        assert!(service.handle.list().unwrap()["active"].is_null());
        check_clean();
        finish(service);
    }

    #[test]
    fn picker_bytes_above_store_limit_never_create_an_upload() {
        let temp = TempDir::new("picker-bytes-size-limit");
        let root = temp.path().join("store");
        let limits = kohbor_pack::Limits {
            container_bytes: 4,
            ..kohbor_pack::Limits::default()
        };
        let mut store = Store::open(&root, catalog(), limits).unwrap();
        assert!(store.summarize_package_bytes(b"abcde").is_err());
        assert!(store
            .install_package_bytes(b"abcde", "req-picker-over-limit".into(), "0".repeat(64))
            .is_err());
        assert_eq!(
            store.summarize_package_bytes(b"abcd").unwrap()["rejection_reason"],
            "not_a_zip"
        );
        assert!(fs::read_dir(root.join("staging")).unwrap().next().is_none());
        assert!(store.records().is_empty());
    }

    #[test]
    fn install_stages_package_without_swapping_engine_table() {
        let temp = TempDir::new("install-only");
        let pkg = wav_fixture(&temp, "install-only-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let install_id = install_via_service(&service.handle, &pkg, "req-install-only-001");
        assert!(
            install_id.starts_with("ins_"),
            "install returns a generated install id"
        );
        assert!(
            matches!(
                service.engine_rx.control.try_recv(),
                Err(TryRecvError::Empty)
            ),
            "install never activates or swaps the table"
        );
        let listing = service
            .handle
            .list()
            .expect("installed package is listable");
        assert!(
            listing["active"].is_null(),
            "install leaves active selection empty"
        );
        finish(service);
    }

    #[test]
    fn install_with_hostile_digest_returns_rejected_without_table_change() {
        let temp = TempDir::new("hostile-digest");
        let pkg = wav_fixture(&temp, "hostile-digest-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let mut request: Value =
            serde_json::from_slice(&install_request_json(&pkg, "req-hostile-001", "never"))
                .expect("valid request fixture parses");
        request["expected_container_sha256"] = json!("0".repeat(64));
        let result = service
            .handle
            .install(&serde_json::to_vec(&request).expect("hostile request serializes"))
            .expect("store returns rejected result as JSON");
        assert_eq!(
            result["status"], "rejected",
            "digest mismatch is a rejected result"
        );
        let listing = service
            .handle
            .list()
            .expect("list follows rejected install");
        assert!(
            listing["active"].is_null(),
            "hostile package does not activate a revision"
        );
        assert!(
            listing["records"]
                .as_array()
                .expect("records are an array")
                .is_empty(),
            "hostile package is absent from installed records"
        );
        assert!(
            matches!(
                service.engine_rx.control.try_recv(),
                Err(TryRecvError::Empty)
            ),
            "rejected install leaves engine table untouched"
        );
        finish(service);
    }

    #[test]
    fn activation_sends_one_consistent_table_swap_with_install_fence() {
        let temp = TempDir::new("activate-swap");
        let pkg = wav_fixture(&temp, "activate-swap-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let install_id = install_via_service(&service.handle, &pkg, "req-activate-install-001");
        let result = service
            .handle
            .activate(
                "req-activate-swap-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("activation prewarms and queues table");
        assert_eq!(
            result["status"], "active",
            "activation result reports active status"
        );
        let table = receive_swap(&service.engine_rx);
        assert_eq!(table.fence, 1, "swap message fence equals install number");
        assert_eq!(
            table.install_id.as_deref(),
            Some(install_id.as_str()),
            "swap message holds the activated revision id"
        );
        assert!(
            matches!(
                service.engine_rx.control.try_recv(),
                Err(TryRecvError::Empty)
            ),
            "activation sends exactly one swap control message"
        );
        finish(service);
    }

    #[test]
    fn active_bindings_lists_verified_rows_without_paths_and_is_empty_without_an_active_pack() {
        let temp = TempDir::new("active-bindings");
        let pkg = wav_fixture(&temp, "bindings-pack", "health_danger");
        let catalog = catalog();
        let mut store = kohbor_pack::store::Store::open(
            &temp.path().join("store"),
            catalog.clone(),
            kohbor_pack::Limits::default(),
        )
        .expect("open store");
        let installed = install(&mut store, &pkg, "req-bindings-install-001");
        let install_id = installed.record.expect("install record").install_id;
        let empty = super::active_bindings_json(&store, &catalog, &PrewarmTable::empty());
        assert_eq!(empty["active"], serde_json::Value::Null);
        let empty_rows = empty["bindings"].as_array().expect("catalog rows");
        assert_eq!(
            empty_rows.len(),
            crate::media::prewarm::cabinet_key_space(&catalog).len()
        );
        assert!(empty_rows.iter().all(|row| {
            row["mapped"] == false && row["duration_ms"].is_null() && row["state"] == "unknown"
        }));
        assert!(!empty_rows
            .iter()
            .any(|row| row["event_id"] == "hero_respawn"));
        activate(&mut store, "req-bindings-active-001", &install_id);
        let mut pause = || {};
        let (table, _) = crate::media::prewarm::build_table(&store, &catalog, &mut pause);
        let listed = super::active_bindings_json(&store, &catalog, &table);
        assert_eq!(listed["active"]["install_id"], json!(install_id));
        assert_eq!(listed["active"]["package_id"], "bindings-pack");
        let rows = listed["bindings"].as_array().expect("rows");
        assert_eq!(
            rows.len(),
            crate::media::prewarm::cabinet_key_space(&catalog).len(),
            "{listed}"
        );
        let mapped = rows
            .iter()
            .find(|row| row["event_id"] == "health_danger")
            .expect("health danger cabinet row");
        assert_eq!(mapped["tier"], serde_json::Value::Null);
        assert_eq!(mapped["mapped"], true);
        assert_eq!(mapped["state"], "ready");
        assert!(mapped["duration_ms"].as_u64().is_some());
        assert_eq!(mapped["has_visual"], false);
        let unmapped = rows
            .iter()
            .find(|row| row["event_id"] == "hero_kill")
            .expect("unmapped event row");
        assert_eq!(unmapped["mapped"], false);
        assert_eq!(unmapped["state"], "unmapped");
        let text = listed.to_string();
        assert!(
            !text.contains(temp.path().to_str().unwrap()),
            "no absolute path: {text}"
        );
    }

    #[test]
    fn active_bindings_command_includes_the_live_media_match_flag() {
        let temp = TempDir::new("active-bindings-match");
        let match_flag = Arc::new(AtomicBool::new(false));
        let sampled_flag = match_flag.clone();
        let service = setup(
            temp.path(),
            Arc::new(move || sampled_flag.load(Ordering::Relaxed)),
            passing_probe(),
            Box::new(|_| {}),
            DEFAULT_RESUME_INTERVAL_MS,
            0,
        );

        assert_eq!(
            service.handle.active_bindings().unwrap()["media_match_active"],
            false
        );
        match_flag.store(true, Ordering::Relaxed);
        assert_eq!(
            service.handle.active_bindings().unwrap()["media_match_active"],
            true
        );
        finish(service);
    }

    #[test]
    fn active_startup_revision_is_preloaded_and_swapped_before_commands() {
        let temp = TempDir::new("startup-active");
        let pkg = wav_fixture(&temp, "startup-active-pack", "health_danger");
        let mut store = kohbor_pack::store::Store::open(
            &temp.path().join("store"),
            catalog(),
            kohbor_pack::Limits::default(),
        )
        .expect("open startup fixture store");
        let installed = install(&mut store, &pkg, "req-startup-install-001");
        let install_id = installed
            .record
            .expect("startup fixture returns install record")
            .install_id;
        let active = activate(&mut store, "req-startup-active-001", &install_id);
        assert_eq!(
            active.status.as_str(),
            "active",
            "startup fixture revision activates before service spawn"
        );
        drop(store);
        let service = default_service(&temp.path().join("store"));
        let table = receive_swap(&service.engine_rx);
        assert_eq!(
            table.install_id.as_deref(),
            Some(install_id.as_str()),
            "startup prewarm uses the active store revision"
        );
        assert!(
            service
                .handle
                .list()
                .expect("service is open after startup")["active"]
                .is_object(),
            "active startup revision is visible to list command"
        );
        assert!(
            snapshot_facts(&service.facts).store_ok,
            "successful startup publishes store readiness"
        );
        finish(service);
    }

    #[test]
    fn list_exposes_host_local_active_records_and_pending_shape() {
        let temp = TempDir::new("list-shape");
        let pkg = wav_fixture(&temp, "list-shape-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let install_id = install_via_service(&service.handle, &pkg, "req-list-install-001");
        let listing = service
            .handle
            .list()
            .expect("installed store lists successfully");
        assert!(
            listing["active"].is_null(),
            "active is null before activation"
        );
        assert_eq!(
            listing["records"].as_array().map(Vec::len),
            Some(1),
            "list includes the installed record"
        );
        assert_eq!(
            listing["records"][0]["install_id"], install_id,
            "record identifies generated install"
        );
        assert!(
            listing["records"][0]["package_id"].is_string(),
            "record includes package id"
        );
        assert!(
            listing["records"][0]["revision"].is_number(),
            "record includes descriptor revision"
        );
        assert!(
            listing["pending"]
                .as_array()
                .expect("pending is an array")
                .is_empty(),
            "pending list starts empty"
        );
        finish(service);
    }

    #[test]
    fn deferred_match_activation_resumes_after_match_barrier_clears() {
        let temp = TempDir::new("deferred-match");
        // A match only defers a switch away from an active revision, so start with one.
        let first = wav_fixture(&temp, "deferred-match-first", "health_danger");
        let pkg = wav_fixture(&temp, "deferred-match-pack", "health_danger");
        let store_root = temp.path().join("store");
        let mut store =
            kohbor_pack::store::Store::open(&store_root, catalog(), kohbor_pack::Limits::default())
                .expect("open deferred-match fixture store");
        let first_id = install(&mut store, &first, "req-deferred-first-inst-001")
            .record
            .expect("first install returns record")
            .install_id;
        let _ = activate(&mut store, "req-deferred-first-act-001", &first_id);
        drop(store);
        let match_flag = Arc::new(AtomicBool::new(true));
        let match_probe = match_flag.clone();
        let service = setup(
            &store_root,
            Arc::new(move || match_probe.load(Ordering::Acquire)),
            passing_probe(),
            Box::new(|_| {}),
            20,
            0,
        );
        let initial = receive_swap(&service.engine_rx);
        assert_eq!(initial.install_id.as_deref(), Some(first_id.as_str()));
        let install_id = install_via_service(&service.handle, &pkg, "req-deferred-install-001");
        let result = service
            .handle
            .activate(
                "req-deferred-match-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("store records deferred activation");
        assert_eq!(
            result["status"], "deferred",
            "active match barrier defers package activation"
        );
        assert!(
            matches!(
                service.engine_rx.control.try_recv(),
                Err(TryRecvError::Empty)
            ),
            "deferred activation does not swap the table"
        );
        match_flag.store(false, Ordering::Release);
        let table = receive_swap(&service.engine_rx);
        assert_eq!(
            table.install_id.as_deref(),
            Some(install_id.as_str()),
            "deferred resume swaps the newly active revision"
        );
        let listing = service
            .handle
            .list()
            .expect("resumed activation remains listable");
        assert_eq!(
            listing["active"]["install_id"], install_id,
            "resume updates Store active pointer"
        );
        finish(service);
    }

    #[test]
    fn pending_match_activation_can_be_cancelled_without_uninstalling_the_pack() {
        let temp = TempDir::new("cancel-pending-activation");
        let active_package = wav_fixture(&temp, "cancel-active-pack", "health_danger");
        let pending_package = wav_fixture(&temp, "cancel-pending-pack", "hero_kill");
        let store_root = temp.path().join("store");
        let mut store = Store::open(&store_root, catalog(), kohbor_pack::Limits::default())
            .expect("open cancellation fixture store");
        let active_id = install(&mut store, &active_package, "req-cancel-active-inst-001")
            .record
            .expect("active package installs")
            .install_id;
        assert_eq!(
            activate(&mut store, "req-cancel-active-act-001", &active_id)
                .status
                .as_str(),
            "active"
        );
        drop(store);

        let match_active = Arc::new(AtomicBool::new(true));
        let match_probe = match_active.clone();
        let service = setup(
            &store_root,
            Arc::new(move || match_probe.load(Ordering::Acquire)),
            passing_probe(),
            Box::new(|_| {}),
            20,
            0,
        );
        let _ = receive_swap(&service.engine_rx);
        let pending_id = install_via_service(
            &service.handle,
            &pending_package,
            "req-cancel-pending-inst-001",
        );
        let deferred = service
            .handle
            .activate(
                "req-cancel-pending-act-001",
                &pending_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("in-match activation is deferred");
        assert_eq!(deferred["status"], "deferred");
        assert_eq!(
            service
                .handle
                .list()
                .expect("pending activation is listable")["pending"],
            json!([pending_id.clone()])
        );

        let cancelled = service
            .handle
            .cancel_pending_activation(&pending_id)
            .expect("host cancels the deferred activation");
        assert_eq!(cancelled["cancelled"], true);
        assert_eq!(cancelled["install_id"], pending_id);
        assert_eq!(
            service
                .handle
                .list()
                .expect("cancelled pack remains installed")["pending"],
            json!([])
        );
        assert_eq!(
            service.handle.list().expect("active pack remains selected")["active"]["install_id"],
            active_id
        );
        assert_eq!(
            service
                .handle
                .cancel_pending_activation(&pending_id)
                .expect("repeat cancellation is safe")["cancelled"],
            false
        );

        match_active.store(false, Ordering::Release);
        thread::sleep(Duration::from_millis(60));
        assert_eq!(
            service
                .handle
                .list()
                .expect("cancelled activation stays cancelled")["active"]["install_id"],
            active_id
        );
        assert!(
            matches!(
                service.engine_rx.control.try_recv(),
                Err(TryRecvError::Empty)
            ),
            "cancelled activation is never resumed into an engine table swap"
        );
        finish(service);
    }

    #[test]
    fn lease_defers_replacement_until_the_old_revision_is_released() {
        let temp = TempDir::new("deferred-lease");
        let first = wav_fixture(&temp, "lease-first-pack", "health_danger");
        let second = package(
            &temp,
            "lease-second-pack",
            &[BindingSpec {
                event_id: "hero_kill",
                tier: None,
                samples: 480,
                visual: false,
                visual_tail_ms: 0,
            }],
        );
        let store_root = temp.path().join("store");
        let mut store =
            kohbor_pack::store::Store::open(&store_root, catalog(), kohbor_pack::Limits::default())
                .expect("open lease fixture store");
        let first_installed = install(&mut store, &first, "req-lease-first-inst-001");
        let first_id = first_installed
            .record
            .expect("first install returns record")
            .install_id;
        let _ = activate(&mut store, "req-lease-first-act-001", &first_id);
        drop(store);
        let service = setup(
            &store_root,
            idle_match(),
            passing_probe(),
            Box::new(|_| {}),
            20,
            0,
        );
        let initial = receive_swap(&service.engine_rx);
        assert_eq!(
            initial.install_id.as_deref(),
            Some(first_id.as_str()),
            "startup table begins with leased revision"
        );
        service.shared.lease_active.store(true, Ordering::Release);
        let second_id = install_via_service(&service.handle, &second, "req-lease-second-inst-001");
        let deferred = service
            .handle
            .activate(
                "req-lease-second-act-001",
                &second_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("active playback lease defers replacement");
        assert_eq!(
            deferred["status"], "deferred",
            "lease on current install blocks revision switch"
        );
        let pending = service
            .handle
            .list()
            .expect("lease-deferred activation remains listable");
        assert_eq!(
            pending["pending"],
            json!([second_id.clone()]),
            "lease-deferred install is recorded for resume"
        );
        assert!(
            matches!(
                service.engine_rx.control.try_recv(),
                Err(TryRecvError::Empty)
            ),
            "leased old revision remains the only sent table"
        );
        service.shared.lease_active.store(false, Ordering::Release);
        let resumed = receive_swap(&service.engine_rx);
        assert_eq!(
            resumed.install_id.as_deref(),
            Some(second_id.as_str()),
            "released lease allows deferred replacement"
        );
        finish(service);
    }

    #[test]
    fn activation_publishes_facts_and_visual_index_only_after_swap_is_queued() {
        let temp = TempDir::new("publish-after-swap");
        let pkg = wav_fixture(&temp, "publish-after-swap-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let install_id = install_via_service(&service.handle, &pkg, "req-publish-install-001");
        let _ = service
            .handle
            .activate(
                "req-publish-active-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("activate and prewarm");
        let _ = receive_swap(&service.engine_rx);
        let facts = snapshot_facts(&service.facts);
        assert!(
            facts.store_ok,
            "published facts retain successful store state"
        );
        assert!(
            facts
                .critical
                .iter()
                .any(|fact| fact.event_id == "health_danger" && fact.prewarmed),
            "facts follow the newly prewarmed table"
        );
        let visuals = service
            .visuals
            .lock()
            .expect("visual handle lock is available")
            .clone();
        assert_eq!(
            visuals.install_id.as_deref(),
            Some(install_id.as_str()),
            "visual index is swapped with the table revision"
        );
        finish(service);
    }

    #[test]
    fn healthy_engine_reports_verified_but_unauthorized_critical_audio_not_ready() {
        let temp = TempDir::new("healthy-readiness");
        let pkg = wav_fixture(&temp, "healthy-readiness-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let install_id = install_via_service(&service.handle, &pkg, "req-healthy-install-001");
        let _ = service
            .handle
            .activate(
                "req-healthy-active-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("activation prewarms critical audio");
        let _ = receive_swap(&service.engine_rx);
        service.shared.heartbeat_ms.store(50, Ordering::Release);
        service
            .shared
            .device_available
            .store(true, Ordering::Release);
        let facts = snapshot_facts(&service.facts);
        // DEC-CRITICAL-MEDIA amendment (2026-11-30): the synthetic fixture clip is verified and
        // prewarmed but not on the authorized list, so a healthy engine still reports not ready.
        assert_eq!(facts.unauthorized, vec!["health_danger".to_owned()]);
        assert_eq!(
            media_status(&facts, &service.shared, 50),
            ("not_ready", Some("MEDIA_UNAUTHORIZED")),
            "a verified but unlisted critical clip is not ready, even with a healthy engine and device"
        );
        finish(service);
    }

    #[test]
    fn full_engine_control_lane_retries_then_preserves_unswapped_facts() {
        let temp = TempDir::new("control-full");
        let pkg = wav_fixture(&temp, "control-full-pack", "health_danger");
        let shared = Arc::new(EngineShared::new());
        let (engine, engine_rx) = lanes(thread::current(), shared.clone());
        for epoch in 0..CONTROL_LANE {
            assert!(
                engine
                    .control(Control::Session {
                        epoch: epoch as u64
                    })
                    .is_ok(),
                "pre-fill engine control lane slot {epoch}"
            );
        }
        let sleeps = Arc::new(AtomicUsize::new(0));
        let sleep_counter = sleeps.clone();
        let facts = new_facts_handle();
        let visuals = new_visual_index_handle();
        let config = ServiceConfig {
            root: temp.path().join("store"),
            catalog: catalog(),
            engine,
            engine_shared: shared,
            visual_index: visuals.clone(),
            facts: facts.clone(),
            probe: passing_probe(),
            match_active: idle_match(),
            sleeper: Box::new(move |_| {
                sleep_counter.fetch_add(1, Ordering::Relaxed);
            }),
            resume_interval_ms: 20,
            job_timeout: EVENT_WAIT,
            pause_ms_per_key: 0,
            builtin: None,
        };
        let (handle, join) =
            spawn_media_service(config).expect("spawn service with saturated control lane");
        let install_id = install_via_service(&handle, &pkg, "req-control-install-001");
        assert_eq!(
            handle.activate(
                "req-control-active-001",
                &install_id,
                ActivationPolicy::NowIfIdle
            ),
            Err("CAPABILITY_UNAVAILABLE".to_owned()),
            "failed control send reports capability unavailable"
        );
        assert_eq!(
            sleeps.load(Ordering::Relaxed),
            20,
            "failed swap waits through exactly twenty injected retry intervals"
        );
        let listing = handle
            .list()
            .expect("store remains queryable after swap-lane failure");
        assert_eq!(
            listing["active"]["install_id"], install_id,
            "store active pointer is preserved after the engine lane stays full"
        );
        assert_eq!(
            snapshot_facts(&facts)
                .critical
                .first()
                .map(|fact| fact.mapped),
            Some(false),
            "facts still describe the empty engine-held table"
        );
        for _ in 0..CONTROL_LANE {
            assert!(
                matches!(engine_rx.control.try_recv(), Ok(Control::Session { .. })),
                "full lane contains only its original control messages"
            );
        }
        assert!(
            matches!(engine_rx.control.try_recv(), Err(TryRecvError::Empty)),
            "failed swap did not append a table control message"
        );
        finish(RunningService {
            handle,
            join,
            shared: Arc::new(EngineShared::new()),
            facts,
            visuals,
            engine_rx,
        });
    }

    #[test]
    fn full_job_channel_returns_capability_unavailable() {
        let temp = TempDir::new("job-full");
        let pkg = wav_fixture(&temp, "job-full-pack", "health_danger");
        let (sleep_started_tx, sleep_started_rx) = mpsc::sync_channel(1);
        let (release_tx, release_rx) = mpsc::sync_channel(1);
        let entered = Arc::new(AtomicBool::new(false));
        let entered_sleep = entered.clone();
        let sleeper = Box::new(move |_| {
            if !entered_sleep.swap(true, Ordering::AcqRel) {
                let _ = sleep_started_tx.send(());
                let _ = release_rx.recv();
            }
        });
        let service = setup(
            &temp.path().join("store"),
            idle_match(),
            passing_probe(),
            sleeper,
            20,
            1,
        );
        let install_id = install_via_service(&service.handle, &pkg, "req-jobfull-install-001");
        let activation_handle = service.handle.clone();
        let activation_id = install_id.clone();
        let (activation_tx, activation_rx) = mpsc::sync_channel(1);
        let activation_thread = thread::spawn(move || {
            let result = activation_handle.activate(
                "req-jobfull-active-001",
                &activation_id,
                ActivationPolicy::NowIfIdle,
            );
            let _ = activation_tx.send(result);
        });
        assert_eq!(
            sleep_started_rx.recv_timeout(EVENT_WAIT),
            Ok(()),
            "activation reaches injected prewarm sleeper"
        );

        let barrier = Arc::new(Barrier::new(6));
        let mut callers = Vec::new();
        let (caller_tx, caller_rx) = mpsc::channel();
        for _ in 0..5 {
            let barrier = barrier.clone();
            let handle = service.handle.clone();
            let tx = caller_tx.clone();
            callers.push(thread::spawn(move || {
                barrier.wait();
                let result = handle.list();
                let _ = tx.send(result);
            }));
        }
        barrier.wait();
        match caller_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Err(code)) if code == "CAPABILITY_UNAVAILABLE" => {}
            other => {
                panic!("one caller observes the full bounded channel before release: {other:?}")
            }
        }
        let _ = release_tx.send(());
        for _ in 0..4 {
            match caller_rx.recv_timeout(Duration::from_secs(2)) {
                Ok(Ok(_)) => {}
                other => panic!(
                    "four queued commands finish within two seconds after release: {other:?}"
                ),
            }
        }
        for caller in callers {
            assert!(
                caller.join().is_ok(),
                "job-channel caller exits after receiving a reply"
            );
        }
        assert_eq!(
            activation_rx
                .recv_timeout(Duration::from_secs(2))
                .map(|result| result.map(|value| value["status"].clone())),
            Ok(Ok(json!("active"))),
            "unblocked activation completes"
        );
        assert!(
            activation_thread.join().is_ok(),
            "activation caller exits after result"
        );
        let _ = receive_swap(&service.engine_rx);
        finish(service);
    }

    #[test]
    fn one_visual_package_covers_prepared_url_index_probe_and_job_panic() {
        let temp = TempDir::new("visual-service");
        assert!(
            kohbor_pack::media::inspect_webm(&webm()).is_ok(),
            "hand-built fixture has one valid VP9 video track"
        );
        let visual = package(
            &temp,
            "visual-service-pack",
            &[BindingSpec {
                event_id: "health_danger",
                tier: None,
                samples: 480,
                visual: true,
                visual_tail_ms: 900,
            }],
        );
        let panic_probe = Arc::new(AtomicBool::new(false));
        let probe_state = panic_probe.clone();
        let service = setup(
            &temp.path().join("store"),
            idle_match(),
            Arc::new(move |_| {
                if probe_state.load(Ordering::Acquire) {
                    panic!("injected renderer probe panic");
                }
                Some(false)
            }),
            Box::new(|_| {}),
            20,
            0,
        );
        let install_id = install_via_service(&service.handle, &visual, "req-visual-inst-001");
        let initial_index = service
            .visuals
            .lock()
            .expect("visual index lock is available before activation")
            .clone();
        assert!(
            initial_index.install_id.is_none() && initial_index.entries.is_empty(),
            "installing the visual package does not preload renderer files"
        );

        let revision = temp
            .path()
            .join("store")
            .join("revisions")
            .join(&install_id);
        let descriptor: Value = serde_json::from_slice(
            &fs::read(revision.join("descriptor.json")).expect("installed descriptor is readable"),
        )
        .expect("installed descriptor parses");
        let relative = descriptor["bindings"][0]["silent_visual_path"]
            .as_str()
            .expect("descriptor binds its silent visual");
        let token = format!("{:x}", Sha256::digest(relative.as_bytes()));
        let visual_path = revision.join(relative);

        let activated = service
            .handle
            .activate(
                "req-visual-active-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("service activates and prewarms visual package");
        assert_eq!(activated["status"], "active", "visual package is active");
        let table = receive_swap(&service.engine_rx);
        assert_eq!(table.fence, 1, "visual table carries the install fence");
        assert_eq!(
            table.install_id.as_deref(),
            Some(install_id.as_str()),
            "visual table and fence identify one active revision"
        );
        match table.lookup(kohbor_events::EventId::HealthDanger, None) {
            crate::audio::resolve::Lookup::Ready(clip) => {
                assert_eq!(clip.pcm.len(), 480, "prewarm decodes the generated audio");
                assert_eq!(clip.visual_tail_ms, 900, "binding visual tail is preserved");
                let expected_url = format!("kohbor-media://localhost/v1/{install_id}/{token}");
                assert_eq!(
                    clip.visual_url.as_deref(),
                    Some(expected_url.as_str()),
                    "clip contains logical URL with independently hashed descriptor path"
                );
            }
            crate::audio::resolve::Lookup::Invalid | crate::audio::resolve::Lookup::Unmapped => {
                panic!("valid visual fixture should have a ready clip")
            }
        }
        let index = service
            .visuals
            .lock()
            .expect("visual index lock is available after activation")
            .clone();
        assert_eq!(
            index.install_id.as_deref(),
            Some(install_id.as_str()),
            "visual index is scoped to the active install"
        );
        let visual_entry = index
            .entries
            .get(&(install_id.clone(), token.clone()))
            .expect("SHA-256 token indexes the visual file");
        assert_eq!(
            visual_entry.path, visual_path,
            "visual index points at the descriptor-relative file"
        );
        assert_eq!(
            visual_entry.size_bytes,
            fs::metadata(&visual_path)
                .expect("visual file metadata is readable")
                .len(),
            "visual index captures current file size"
        );
        let facts = snapshot_facts(&service.facts);
        assert_eq!(
            facts
                .critical
                .iter()
                .find(|fact| fact.event_id == "health_danger")
                .map(|fact| fact.probe_ok),
            Some(Some(false)),
            "visual readiness preserves the injected failed probe result"
        );

        panic_probe.store(true, Ordering::Release);
        assert_eq!(
            service.handle.activate(
                "req-visual-panic-001",
                &install_id,
                ActivationPolicy::NowIfIdle
            ),
            Err("CAPABILITY_UNAVAILABLE".to_owned()),
            "panicking visual probe fails only the current activation job"
        );
        assert!(
            service.handle.list().is_ok(),
            "service remains alive and accepts a command after a panic"
        );
        assert!(
            matches!(
                service.engine_rx.control.try_recv(),
                Err(TryRecvError::Empty)
            ),
            "probe panic occurs before a second table swap"
        );

        panic_probe.store(false, Ordering::Release);
        fs::remove_file(&visual_path).expect("remove visual file to simulate post-install loss");
        let rebuilt = service
            .handle
            .activate(
                "req-visual-missing-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("active revision remains available after visual file loss");
        assert_eq!(
            rebuilt["status"], "active",
            "active revision is returned while unavailable visual is rebuilt as invalid"
        );
        let invalid_table = receive_swap(&service.engine_rx);
        assert!(
            matches!(
                invalid_table.lookup(kohbor_events::EventId::HealthDanger, None),
                crate::audio::resolve::Lookup::Invalid
            ),
            "missing visual metadata makes its clip invalid"
        );
        assert!(
            service
                .visuals
                .lock()
                .expect("visual index lock remains available")
                .entries
                .is_empty(),
            "missing visual is omitted from the served allowlist"
        );
        service.shared.heartbeat_ms.store(50, Ordering::Release);
        service
            .shared
            .device_available
            .store(true, Ordering::Release);
        assert_eq!(
            media_status(&snapshot_facts(&service.facts), &service.shared, 50),
            ("not_ready", Some("MEDIA_INVALID")),
            "missing critical visual metadata prevents media readiness"
        );
        finish(service);
    }

    #[test]
    fn visual_probe_request_timeout_pending_and_report_use_engine_time() {
        let temp = TempDir::new("probe-flow");
        let visual = package(
            &temp,
            "probe-flow-pack",
            &[BindingSpec {
                event_id: "health_danger",
                tier: None,
                samples: 480,
                visual: true,
                visual_tail_ms: 300,
            }],
        );
        let service = setup(
            &temp.path().join("store"),
            idle_match(),
            Arc::new(|_| None),
            Box::new(|_| {}),
            DEFAULT_RESUME_INTERVAL_MS,
            0,
        );
        let (probe_tx, probe_rx) = mpsc::sync_channel(1);
        service.handle.set_probe_emitter(Arc::new(move |request| {
            let _ = probe_tx.try_send(request);
        }));
        let install_id = install_via_service(&service.handle, &visual, "req-probe-flow-install");
        let activated = service
            .handle
            .activate(
                "req-probe-flow-active",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("visual revision activates before decode probe");
        assert_eq!(activated["status"], "active");
        let _ = receive_swap(&service.engine_rx);

        let request = probe_rx
            .recv_timeout(EVENT_WAIT)
            .expect("table swap emits one renderer probe request");
        let items = request["items"].as_array().expect("probe items are listed");
        assert_eq!(request["install_id"], install_id);
        assert_eq!(request["revision"], 1);
        assert_eq!(items.len(), 1);
        let token = items[0]["path_sha256"]
            .as_str()
            .expect("probe item includes path hash")
            .to_owned();

        service.shared.heartbeat_ms.store(5_001, Ordering::Release);
        let pending = service
            .handle
            .probe_pending()
            .expect("timed out probe can be reissued");
        let pending_items = pending.as_array().expect("pending response is an array");
        assert_eq!(pending_items.len(), 1);
        assert_eq!(pending_items[0]["install_id"], install_id);
        assert_eq!(pending_items[0]["revision"], 1);
        assert_eq!(pending_items[0]["path_sha256"], token);
        assert_eq!(pending_items[0]["duration_ms"], 10);
        assert_eq!(pending_items[0]["visual_tail_ms"], 300);

        let report = service
            .handle
            .probe_report(&install_id, 1, &token, true, 10)
            .expect("current decode report is accepted");
        assert_eq!(report, json!({"accepted": true}));
        let facts = snapshot_facts(&service.facts);
        assert_eq!(
            facts
                .critical
                .iter()
                .find(|fact| fact.event_id == "health_danger")
                .map(|fact| fact.probe_ok),
            Some(Some(true))
        );
        assert_eq!(
            service
                .handle
                .probe_pending()
                .expect("success is not reissued"),
            json!([])
        );
        finish(service);
    }

    #[test]
    fn a_visual_from_a_later_loadout_slot_is_probed_under_its_own_pack() {
        let temp = TempDir::new("probe-second-slot");
        let first = package(
            &temp,
            "probe-first-slot-pack",
            &[BindingSpec {
                event_id: "hero_kill",
                tier: None,
                samples: 480,
                visual: false,
                visual_tail_ms: 0,
            }],
        );
        let second = package(
            &temp,
            "probe-second-slot-pack",
            &[BindingSpec {
                event_id: "health_danger",
                tier: None,
                samples: 480,
                visual: true,
                visual_tail_ms: 300,
            }],
        );
        let service = setup(
            &temp.path().join("store"),
            idle_match(),
            Arc::new(|_| None),
            Box::new(|_| {}),
            DEFAULT_RESUME_INTERVAL_MS,
            0,
        );
        let (probe_tx, probe_rx) = mpsc::sync_channel(4);
        service.handle.set_probe_emitter(Arc::new(move |request| {
            let _ = probe_tx.try_send(request);
        }));
        let first_id = install_via_service(&service.handle, &first, "req-slot-first-install");
        let second_id = install_via_service(&service.handle, &second, "req-slot-second-install");
        service
            .handle
            .set_loadout(&json!({
                "schema_version": "1.0.0",
                "request_id": "req-slot-loadout-0001",
                "install_ids": [first_id, second_id],
                "event_locks": {},
                "match_consistency": false,
                "policy": "now_if_idle",
            }))
            .expect("two packs equip");
        let _ = receive_swap(&service.engine_rx);

        let request = probe_rx
            .recv_timeout(EVENT_WAIT)
            .expect("table swap emits a probe request");
        // The renderer drops any item whose URL names another pack than the request.
        let parsed = crate::media::probe::ProbeRequest::from_value(&request)
            .expect("request passes the strict renderer shape");
        assert_eq!(parsed.install_id, second_id);
        assert_eq!(parsed.items.len(), 1);

        let pending = service.handle.probe_pending().expect("pending items");
        assert_eq!(pending[0]["install_id"], second_id);

        let report = service
            .handle
            .probe_report(
                &second_id,
                parsed.revision,
                &parsed.items[0].path_sha256,
                true,
                10,
            )
            .expect("report for the owning pack");
        assert_eq!(report, json!({"accepted": true}));
        assert_eq!(
            snapshot_facts(&service.facts)
                .critical
                .iter()
                .find(|fact| fact.event_id == "health_danger")
                .map(|fact| fact.probe_ok),
            Some(Some(true))
        );
        finish(service);
    }

    #[test]
    fn shutdown_stops_thread_and_returns_cancelled_to_later_jobs() {
        let temp = TempDir::new("shutdown");
        let service = default_service(&temp.path().join("store"));
        let handle = service.handle.clone();
        await_store_open(&handle);
        finish(service);
        assert_eq!(
            handle.list(),
            Err("CANCELLED".to_owned()),
            "retained handle is cancelled after service shutdown"
        );
    }

    #[test]
    fn list_records_deferred_activation_until_resume() {
        let temp = TempDir::new("pending-list");
        let first = wav_fixture(&temp, "pending-list-first", "health_danger");
        let pkg = wav_fixture(&temp, "pending-list-pack", "health_danger");
        let store_root = temp.path().join("store");
        let mut store =
            kohbor_pack::store::Store::open(&store_root, catalog(), kohbor_pack::Limits::default())
                .expect("open pending-list fixture store");
        let first_id = install(&mut store, &first, "req-pending-first-inst-001")
            .record
            .expect("first install returns record")
            .install_id;
        let _ = activate(&mut store, "req-pending-first-act-001", &first_id);
        drop(store);
        let active = Arc::new(AtomicBool::new(true));
        let flag = active.clone();
        let service = setup(
            &store_root,
            Arc::new(move || flag.load(Ordering::Acquire)),
            passing_probe(),
            Box::new(|_| {}),
            20,
            0,
        );
        let _ = receive_swap(&service.engine_rx);
        let install_id = install_via_service(&service.handle, &pkg, "req-pending-install-001");
        let deferred = service
            .handle
            .activate(
                "req-pending-act-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("match-active activation defers");
        assert_eq!(
            deferred["status"], "deferred",
            "activation reports deferred status"
        );
        let listing = service.handle.list().expect("pending state is listable");
        assert_eq!(
            listing["pending"],
            json!([install_id]),
            "list exposes deferred install id"
        );
        assert_eq!(
            listing["active"]["install_id"], first_id,
            "deferred revision is not active until resumed"
        );
        active.store(false, Ordering::Release);
        let _ = receive_swap(&service.engine_rx);
        finish(service);
    }

    #[test]
    fn first_activation_mid_match_swaps_the_table_at_once() {
        let temp = TempDir::new("first-mid-match");
        let pkg = wav_fixture(&temp, "first-mid-match-pack", "health_danger");
        let service = setup(
            &temp.path().join("store"),
            Arc::new(|| true),
            passing_probe(),
            Box::new(|_| {}),
            20,
            0,
        );
        let install_id = install_via_service(&service.handle, &pkg, "req-first-mid-inst-001");
        let result = service
            .handle
            .activate(
                "req-first-mid-act-001",
                &install_id,
                ActivationPolicy::NowIfIdle,
            )
            .expect("first activation during a match");
        assert_eq!(
            result["status"], "active",
            "with no active revision a match does not defer"
        );
        let table = receive_swap(&service.engine_rx);
        assert_eq!(table.install_id.as_deref(), Some(install_id.as_str()));
        let listing = service.handle.list().expect("listable");
        assert_eq!(listing["active"]["install_id"], install_id);
        assert_eq!(listing["pending"], json!([]));
        finish(service);
    }

    #[test]
    fn inspect_path_limit_counts_unicode_characters() {
        let temp = TempDir::new("inspect-unicode-limit");
        let service = default_service(&temp.path().join("store"));
        let path = "é".repeat(1_025);
        assert_eq!(
            service.handle.inspect(&path),
            Err("MEDIA_INVALID".to_owned()),
            "path length is measured in characters rather than UTF-8 bytes"
        );
        finish(service);
    }

    #[test]
    fn inspect_is_available_when_store_open_fails() {
        let temp = TempDir::new("inspect-without-store");
        let source = temp.path().join("bounded-source.bin");
        let bytes = b"inspection does not require an open package store";
        fs::write(&source, bytes).expect("write bounded inspection input");
        let store_path = temp.path().join("store-is-a-file");
        fs::write(&store_path, b"not a store directory").expect("block Store::open");
        let service = setup(
            &store_path,
            idle_match(),
            passing_probe(),
            Box::new(|_| {}),
            DEFAULT_RESUME_INTERVAL_MS,
            0,
        );

        let result = service
            .handle
            .inspect(source.to_str().unwrap_or_default())
            .expect("bounded inspect does not depend on Store::open");
        assert_eq!(result["size_bytes"], bytes.len() as u64);
        assert_eq!(
            result["container_sha256"],
            format!("{:x}", Sha256::digest(bytes))
        );
        assert!(!snapshot_facts(&service.facts).store_ok);
        assert_eq!(service.handle.list(), Err("MEDIA_INVALID".to_owned()));
        finish(service);
    }

    #[test]
    fn service_visual_index_stays_empty_until_revision_is_activated() {
        let temp = TempDir::new("audio-install-only");
        let pkg = wav_fixture(&temp, "audio-install-only-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let _ = install_via_service(&service.handle, &pkg, "req-visual-install-only-001");
        let index = service
            .visuals
            .lock()
            .expect("visual index lock remains available")
            .clone();
        assert!(
            index.install_id.is_none(),
            "installation without activation leaves visual index unbound"
        );
        assert!(
            index.entries.is_empty(),
            "audio-only installation does not create visual rows"
        );
        finish(service);
    }

    #[test]
    fn command_reply_preserves_media_install_result_schema_version() {
        let temp = TempDir::new("install-json-version");
        let pkg = wav_fixture(&temp, "install-json-version-pack", "health_danger");
        let service = default_service(&temp.path().join("store"));
        let result = service
            .handle
            .install(&install_request_json(&pkg, "req-json-version-001", "never"))
            .expect("install result is returned as JSON");
        assert_eq!(
            result["schema_version"], "1.0.0",
            "host returns the Store install result contract version"
        );
        finish(service);
    }

    #[test]
    fn request_after_service_gone_reports_capability_unavailable() {
        let temp = TempDir::new("gone-service");
        let service = default_service(&temp.path().join("store"));
        let handle = service.handle.clone();
        await_store_open(&handle);
        finish(service);
        assert_eq!(
            handle.list(),
            Err("CANCELLED".to_owned()),
            "intentional shutdown is distinguished from an unexpected disconnect"
        );
    }
}

//! Lab host adapters for LAB-003.

use super::budget::TriggerRequest;
use super::config::{self, ConfigLoad, UiEvidenceConfig};
use super::model::{
    self, BuildProfile, DraftScreen, GsiOwnership, HostCaptureRecord, HostGsiRecord, HostPhase,
    Nullable, SteamStateRecord, SwitchEnvironment, TriggerKind, TriggerRecord, TriggerSource,
};
use super::observer::PreparedObserver;
use super::service::{
    self, BuildInfo, ControlFacts, DotaFacts, HostFacts, HostFactsSource, LogField, LogLevel,
    LogSink, RendererReport, ServiceDeps, StartError, StatusSnapshot, SubmitResult, SystemClock,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

const TRIGGER_FIELDS: [(&str, TriggerKind); 11] = [
    ("phaseChanged", TriggerKind::PhaseChanged),
    ("draftScreenChanged", TriggerKind::DraftScreenChanged),
    ("idleHeadlineChanged", TriggerKind::IdleHeadlineChanged),
    ("liveLayoutChanged", TriggerKind::LiveLayoutChanged),
    ("windowSettled", TriggerKind::WindowSettled),
    ("popoverOpened", TriggerKind::PopoverOpened),
    ("topologyChanged", TriggerKind::TopologyChanged),
    ("stateDisagreement", TriggerKind::StateDisagreement),
    ("rendererSilent", TriggerKind::RendererSilent),
    ("manual", TriggerKind::Manual),
    ("interval", TriggerKind::Interval),
];

/// One Lab-side lifecycle lock guards service start, stop, and replacement commands.
pub(crate) struct LifecycleLock<T>(Mutex<T>);

impl<T> LifecycleLock<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, T> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Source values are all observations or explicit unknowns. The mapper below never fills a
/// missing host fact with a plausible default.
#[derive(Clone, Debug)]
pub(crate) struct HostStateSample {
    pub(crate) phase: Option<HostPhase>,
    pub(crate) phase_age_ms: Option<u64>,
    pub(crate) session_epoch: Option<u64>,
    pub(crate) draft_screen: Option<DraftScreen>,
    pub(crate) gsi: Option<HostGsiRecord>,
    pub(crate) steam: Option<SteamStateRecord>,
    pub(crate) capture: Option<HostCaptureRecord>,
    pub(crate) game_clock_s: Option<i64>,
    pub(crate) control: Option<ControlFacts>,
    pub(crate) dota: Option<DotaFacts>,
    pub(crate) overlays_visible_to_capture: bool,
    pub(crate) player_names_displayed: Option<bool>,
}

pub(crate) trait HostStateSource: Send + Sync {
    fn read(&self) -> HostStateSample;
}

pub(crate) struct HostFactsAdapter {
    source: Arc<dyn HostStateSource>,
    renderer_reports: Arc<super::report::RendererReportStore>,
}

pub(crate) struct StartedService {
    pub(crate) handle: service::Handle,
    pub(crate) observer: PreparedObserver,
}

impl HostFactsAdapter {
    pub(crate) fn new(source: Arc<dyn HostStateSource>) -> Self {
        Self::with_report_store(source, super::report::global_store())
    }

    fn with_report_store(
        source: Arc<dyn HostStateSource>,
        renderer_reports: Arc<super::report::RendererReportStore>,
    ) -> Self {
        Self {
            source,
            renderer_reports,
        }
    }

    fn renderer_report_at(&self, now_ms: u64) -> RendererReport {
        self.renderer_reports.snapshot(now_ms)
    }
}

impl HostFactsSource for HostFactsAdapter {
    fn host_facts(&self) -> HostFacts {
        let sample = self.source.read();
        HostFacts {
            phase: sample.phase,
            phase_age_ms: sample.phase_age_ms,
            session_epoch: sample.session_epoch,
            draft_screen: sample.draft_screen,
            gsi: sample.gsi,
            steam: sample.steam,
            capture: sample.capture,
            game_clock_s: sample.game_clock_s,
            control: sample.control,
            dota: sample.dota,
            overlays_visible_to_capture: sample.overlays_visible_to_capture,
            player_names_displayed: sample.player_names_displayed,
        }
    }

    fn renderer_report(&self) -> RendererReport {
        self.renderer_report_at(super::view_capture::monotonic_ms())
    }
}

pub(crate) fn status_value(
    load: &ConfigLoad,
    environment_value: Option<&str>,
    snapshot: Option<StatusSnapshot>,
    evidence_root: &Path,
    viewer_ready: bool,
) -> Value {
    let effective = config::effective_enabled(load.config.enabled, environment_value);
    let triggers = trigger_value(&load.config);
    let root_name = evidence_root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ui-evidence");
    let running = snapshot.map(|status| {
        json!({
            "snapshot": status,
            "evidenceRootName": root_name,
            "viewerReady": viewer_ready,
        })
    });
    let report_status = super::report::global_store().status();
    json!({
        "config": {
            "enabled": load.config.enabled,
            "triggers": triggers,
            "intervalSeconds": load.config.interval_seconds,
        },
        "effective": {
            "enabled": effective.enabled,
            "source": match effective.source {
                config::EffectiveSource::SavedSetting => "saved",
                config::EffectiveSource::Environment => "environment",
            },
            "environmentNotice": effective.status_notice(),
        },
        "configProblem": load.problem.map(config::ConfigProblem::code),
        "rendererReportsRejected": report_status.rejected,
        "rendererReportRejectionReason": report_status.last_reason.map(|reason| reason.as_str()),
        "service": running,
    })
}

fn trigger_value(config: &UiEvidenceConfig) -> Value {
    let mut triggers = Map::new();
    for (field, kind) in TRIGGER_FIELDS {
        triggers.insert(field.to_owned(), Value::Bool(config.trigger_enabled(kind)));
    }
    Value::Object(triggers)
}

pub(crate) fn validate_set(
    enabled: bool,
    triggers: &Value,
) -> Result<UiEvidenceConfig, &'static str> {
    let object = triggers.as_object().ok_or("UI_EVIDENCE_CONFIG_INVALID")?;
    if object.len() != TRIGGER_FIELDS.len() + 1
        || object.keys().any(|key| {
            key != "intervalSeconds" && !TRIGGER_FIELDS.iter().any(|(name, _)| key == name)
        })
    {
        return Err("UI_EVIDENCE_CONFIG_INVALID");
    }
    let interval_seconds = object
        .get("intervalSeconds")
        .and_then(Value::as_u64)
        .filter(|seconds| *seconds >= config::MIN_INTERVAL_SECONDS)
        .ok_or("UI_EVIDENCE_CONFIG_INVALID")?;
    let mut switches = BTreeMap::new();
    for (field, kind) in TRIGGER_FIELDS {
        let enabled = object
            .get(field)
            .and_then(Value::as_bool)
            .ok_or("UI_EVIDENCE_CONFIG_INVALID")?;
        switches.insert(kind, enabled);
    }
    Ok(UiEvidenceConfig {
        enabled,
        triggers: switches,
        interval_seconds,
        ..UiEvidenceConfig::default()
    }
    .normalize())
}

pub(crate) fn save_set(
    path: &Path,
    enabled: bool,
    triggers: &Value,
) -> Result<UiEvidenceConfig, &'static str> {
    let config = validate_set(enabled, triggers)?;
    config::save(path, &config).map_err(|error| error.code())?;
    Ok(config)
}

/// Command-level config application with injectable lifecycle operations for tests.
#[allow(clippy::too_many_arguments)] // every argument is an input or a test seam of one transaction
pub(crate) fn apply_saved_config(
    path: &Path,
    previous: &ConfigLoad,
    previous_bytes: Option<&[u8]>,
    next: &UiEvidenceConfig,
    effective_enabled: bool,
    service_running: bool,
    restart: bool,
    stop: impl FnMut() -> Result<(), &'static str>,
    start: impl FnMut(&UiEvidenceConfig) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    apply_saved_config_with_restore(
        path,
        previous,
        previous_bytes,
        next,
        effective_enabled,
        service_running,
        restart,
        stop,
        start,
        |path, bytes| config::restore_saved_bytes(path, bytes).map_err(|error| error.code()),
    )
}

#[allow(clippy::too_many_arguments)] // keep the restore writer injectable for rollback tests
fn apply_saved_config_with_restore(
    path: &Path,
    previous: &ConfigLoad,
    previous_bytes: Option<&[u8]>,
    next: &UiEvidenceConfig,
    effective_enabled: bool,
    service_running: bool,
    restart: bool,
    mut stop: impl FnMut() -> Result<(), &'static str>,
    mut start: impl FnMut(&UiEvidenceConfig) -> Result<(), &'static str>,
    mut restore: impl FnMut(&Path, &[u8]) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    if !effective_enabled {
        config::save(path, next).map_err(|error| error.code())?;
        if service_running {
            stop().map_err(|_| "UI_EVIDENCE_STOP_TIMEOUT")?;
        }
        return Ok(());
    }

    if service_running && !restart {
        config::save(path, next).map_err(|error| error.code())?;
        return Ok(());
    }

    if service_running {
        stop().map_err(|_| "UI_EVIDENCE_STOP_TIMEOUT")?;
    }
    if let Err(error) = config::save(path, next) {
        if service_running {
            let _ = start(&previous.config);
        }
        return Err(error.code());
    }
    if let Err(start_error) = start(next) {
        let restored = match previous_bytes {
            Some(bytes) => restore(path, bytes).is_ok(),
            None => config::save(path, &UiEvidenceConfig::default()).is_ok(),
        };
        if !restored {
            return Err("UI_EVIDENCE_CONFIG_ROLLBACK_FAILED");
        }
        if start_error == "UI_EVIDENCE_STOP_TIMEOUT" {
            return Err(start_error);
        }
        if service_running {
            let _ = start(&previous.config);
        }
        return Err("UI_EVIDENCE_START_FAILED");
    }
    Ok(())
}

/// Select the safe deletion path while the caller holds the service lifecycle lock. A pending
/// shutdown means the worker was uninstalled but has not joined, so neither the direct path nor a
/// stale slot lookup is safe.
pub(crate) fn delete_run_route<T>(
    shutdown_pending: bool,
    worker_available: bool,
    worker_delete: impl FnOnce() -> Result<T, &'static str>,
    direct_delete: impl FnOnce() -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    if shutdown_pending {
        return Err("UI_EVIDENCE_BUSY");
    }
    if worker_available {
        worker_delete()
    } else {
        direct_delete()
    }
}

fn steam_state_from_value(value: &Value) -> Option<SteamStateRecord> {
    let steam_running = value.get("steam_running").and_then(Value::as_bool);
    let dota_running = value.get("dota_running").and_then(Value::as_bool);
    let launch_pending = value.get("launch_pending").and_then(Value::as_bool);
    let any_observed =
        steam_running.is_some() || dota_running.is_some() || launch_pending == Some(true);
    any_observed.then_some(SteamStateRecord {
        steam_running: Nullable(steam_running),
        dota_running: Nullable(dota_running),
        launch_pending: Nullable(launch_pending),
    })
}

pub(crate) fn phase_changed_request(
    from: Option<kohbor_gsi::Phase>,
    to: Option<kohbor_gsi::Phase>,
    session_epoch: Option<u64>,
    fired_mono_ms: u64,
) -> TriggerRequest {
    let from = phase_name(from);
    let to = phase_name(to);
    TriggerRequest {
        trigger: TriggerRecord {
            kind: TriggerKind::PhaseChanged,
            source: TriggerSource::Host,
            fired_mono_ms,
            detail: BTreeMap::from([
                ("from".to_owned(), Value::String(from.to_owned())),
                ("to".to_owned(), Value::String(to.to_owned())),
                (
                    "session_epoch".to_owned(),
                    session_epoch.map_or(Value::Null, |epoch| json!(epoch)),
                ),
            ]),
        },
        dedupe_key: Some(format!(
            "phase:{from}:{to}:{}",
            session_epoch.map_or_else(|| "none".to_owned(), |epoch| epoch.to_string())
        )),
        transition: Some((from.to_owned(), to.to_owned())),
        worst_case_bytes: 8 * 1024 * 1024,
    }
}

pub(crate) fn draft_screen_changed_request(
    from: kohbor_gsi::admission::DraftScreen,
    to: kohbor_gsi::admission::DraftScreen,
    session_epoch: u64,
    fired_mono_ms: u64,
) -> TriggerRequest {
    let screen_name = |screen| match screen {
        kohbor_gsi::admission::DraftScreen::HeroSelection => "hero_selection",
        kohbor_gsi::admission::DraftScreen::StrategyTime => "strategy_time",
    };
    let from = screen_name(from);
    let to = screen_name(to);
    TriggerRequest {
        trigger: TriggerRecord {
            kind: TriggerKind::DraftScreenChanged,
            source: TriggerSource::Host,
            fired_mono_ms,
            detail: BTreeMap::from([
                ("from".to_owned(), Value::String(from.to_owned())),
                ("to".to_owned(), Value::String(to.to_owned())),
                ("session_epoch".to_owned(), json!(session_epoch)),
            ]),
        },
        dedupe_key: Some(format!("draft:{from}:{to}:{session_epoch}")),
        transition: Some((from.to_owned(), to.to_owned())),
        worst_case_bytes: 8 * 1024 * 1024,
    }
}

const fn phase_name(phase: Option<kohbor_gsi::Phase>) -> &'static str {
    match phase {
        Some(kohbor_gsi::Phase::Draft) => "draft",
        Some(kohbor_gsi::Phase::Pregame) => "pregame",
        Some(kohbor_gsi::Phase::Live) => "live",
        Some(kohbor_gsi::Phase::PostGame) => "post_game",
        None => "none",
    }
}

/// Intake hook. The service slot's atomic fast path makes a disabled run return before allocating
/// the request; an enabled path uses only the bounded channel's try_send hand-over.
pub(crate) fn submit_phase_changed(
    from: Option<kohbor_gsi::Phase>,
    to: Option<kohbor_gsi::Phase>,
    session_epoch: Option<u64>,
) -> Option<SubmitResult> {
    if !service::is_installed() {
        return None;
    }
    Some(service::submit(phase_changed_request(
        from,
        to,
        session_epoch,
        super::view_capture::monotonic_ms(),
    )))
}

pub(crate) fn submit_draft_screen_changed(
    from: kohbor_gsi::admission::DraftScreen,
    to: kohbor_gsi::admission::DraftScreen,
    session_epoch: u64,
) -> Option<SubmitResult> {
    if !service::is_installed() {
        return None;
    }
    Some(service::submit(draft_screen_changed_request(
        from,
        to,
        session_epoch,
        super::view_capture::monotonic_ms(),
    )))
}

pub(crate) const fn manual_result_code(result: SubmitResult) -> &'static str {
    if matches!(result, SubmitResult::NoService) {
        "NOT_ENABLED"
    } else {
        result.code()
    }
}

pub(crate) fn capture_now_value(result: SubmitResult, status: Value) -> Value {
    json!({
        "result": manual_result_code(result),
        "status": status,
    })
}

pub(crate) fn log_sink() -> Arc<dyn LogSink> {
    Arc::new(HostLogSink)
}

struct LaunchEnvironment {
    lab: Option<String>,
    debug_clips: Option<String>,
    ui_evidence: Option<String>,
    demo: Option<String>,
    capture: Option<String>,
    hide_overlays: Option<String>,
}

static LAUNCH_ENVIRONMENT: OnceLock<LaunchEnvironment> = OnceLock::new();

fn launch_environment() -> &'static LaunchEnvironment {
    LAUNCH_ENVIRONMENT.get_or_init(|| LaunchEnvironment {
        lab: std::env::var("KOHBOR_LAB").ok(),
        debug_clips: std::env::var("KOHBOR_LAB_DEBUG_CLIPS").ok(),
        ui_evidence: std::env::var("KOHBOR_LAB_UI_EVIDENCE").ok(),
        demo: std::env::var("KOHBOR_DEMO").ok(),
        capture: std::env::var("KOHBOR_CAPTURE").ok(),
        hide_overlays: std::env::var("KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE").ok(),
    })
}

pub(crate) fn ui_evidence_launch_value() -> Option<&'static str> {
    launch_environment().ui_evidence.as_deref()
}

struct HostLogSink;

impl LogSink for HostLogSink {
    fn write(&self, level: LogLevel, event: &'static str, fields: &[LogField]) {
        let field_value = |key: &str| {
            fields
                .iter()
                .find(|field| field.key == key)
                .map(|field| field.value.as_str())
        };
        match (level, event) {
            (LogLevel::Info, "lab_ui_evidence_skipped") => crate::log_info!(
                "lab_ui_evidence",
                event,
                "UI evidence trigger skipped",
                reason = field_value("reason").unwrap_or("unknown"),
                count = field_value("count").unwrap_or("0"),
            ),
            (LogLevel::Warn, "lab_ui_evidence_run_budget_reached") => crate::log_warn!(
                "lab_ui_evidence",
                event,
                "UI evidence run budget reached",
                which = field_value("which").unwrap_or("unknown"),
            ),
            (LogLevel::Warn, "lab_ui_evidence_cap_reached") => crate::log_warn!(
                "lab_ui_evidence",
                event,
                "UI evidence storage cap reached",
                cap_bytes = field_value("cap_bytes").unwrap_or("0"),
            ),
            (LogLevel::Info, _) => {
                crate::log_info!("lab_ui_evidence", event, "UI evidence service event")
            }
            (LogLevel::Warn, _) => {
                crate::log_warn!("lab_ui_evidence", event, "UI evidence service warning")
            }
        }
    }
}

pub(crate) fn start_loaded(
    app: &tauri::AppHandle,
    root: std::path::PathBuf,
    load: ConfigLoad,
    environment_value: Option<&str>,
) -> Result<Option<StartedService>, StartError> {
    let effective = config::effective_enabled(load.config.enabled, environment_value);
    if !effective.enabled {
        return Ok(None);
    }
    #[cfg(windows)]
    {
        let deps = windows::dependencies(app.clone(), root);
        let observer = PreparedObserver::from_service_sources(
            Arc::clone(&deps.topology),
            Arc::clone(&deps.host_facts),
            &load.config,
        );
        let handle = service::start_loaded(load, environment_value, deps, log_sink())?;
        Ok(handle.map(|handle| StartedService { handle, observer }))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, root, load, environment_value);
        Err(StartError::UnsupportedPlatform)
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::lab::ui_evidence::topology::{ControlWindowFact, QueryError};
    use crate::lab::ui_evidence::view_capture::{ViewError, ViewOutcome, ViewSource};
    use crate::lab::ui_evidence::windows_topology::{ComposedTopologySource, WindowsMonitorSource};
    use crate::lab::ui_evidence::{ids::OsRandom, screen_copy::GdiScreenSource};
    use std::time::Instant;
    use tauri::Manager;

    #[derive(Clone)]
    struct ControlObservation {
        fact: ControlWindowFact,
        facts: ControlFacts,
    }

    struct RuntimeStateSource {
        runtime: Arc<crate::intake::Runtime>,
        control: Arc<Mutex<Option<ControlObservation>>>,
    }

    impl HostStateSource for RuntimeStateSource {
        fn read(&self) -> HostStateSample {
            let now = Instant::now();
            let intake_facts = self.runtime.shared.try_lock().ok().map(|shared| {
                let capture_snapshot = shared.capture_gsi_snapshot_at(now);
                let phase = capture_snapshot.game_phase.map(|phase| match phase {
                    crate::capture_host::GamePhase::Draft => HostPhase::Draft,
                    crate::capture_host::GamePhase::Pregame => HostPhase::Pregame,
                    crate::capture_host::GamePhase::Live => HostPhase::Live,
                    crate::capture_host::GamePhase::PostGame => HostPhase::PostGame,
                });
                let draft_screen = capture_snapshot
                    .draft_screen
                    .and_then(|screen| match screen {
                        "hero_selection" => Some(DraftScreen::HeroSelection),
                        "strategy_time" => Some(DraftScreen::StrategyTime),
                        _ => None,
                    });
                let intake_state = match &shared.state {
                    crate::intake::IntakeState::NotConfigured(_) => {
                        Some("not_configured".to_owned())
                    }
                    crate::intake::IntakeState::Listening => Some("listening".to_owned()),
                    crate::intake::IntakeState::Unavailable(_) => Some("unavailable".to_owned()),
                };
                let ownership = match shared.ownership {
                    Some(kohbor_gsi::Ownership::Verified) => GsiOwnership::Verified,
                    Some(kohbor_gsi::Ownership::Unverified) => GsiOwnership::Unverified,
                    Some(kohbor_gsi::Ownership::Mismatch) => GsiOwnership::Mismatch,
                    None => GsiOwnership::Unknown,
                };
                let gsi = HostGsiRecord {
                    intake_state: Nullable(intake_state),
                    last_admitted_age_ms: Nullable(shared.last_age_ms_at(now)),
                    ownership,
                };
                (
                    phase,
                    shared.epoch,
                    draft_screen,
                    gsi,
                    capture_snapshot.game_clock_s,
                )
            });
            let (phase, epoch, draft_screen, gsi, game_clock_s) = intake_facts
                .map(|(phase, epoch, draft, gsi, clock)| (phase, epoch, draft, Some(gsi), clock))
                .unwrap_or((None, None, None, None, None));
            let control = self
                .control
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
                .map(|observation| {
                    let _ = observation.fact;
                    observation.facts
                });
            let capture_status = crate::capture_host::capture_status();
            let capture_phase = capture_status
                .get("phase")
                .and_then(Value::as_str)
                .filter(|phase| !phase.is_empty() && *phase != "unknown")
                .map(str::to_owned);
            let capture = capture_phase.map(|phase| HostCaptureRecord {
                phase: Nullable::some(phase),
                paused: Nullable(capture_status.get("paused").and_then(Value::as_bool)),
                phase_reason: Nullable(
                    capture_status
                        .get("phase_reason")
                        .and_then(Value::as_str)
                        .filter(|reason| !reason.is_empty())
                        .map(str::to_owned),
                ),
            });
            let steam_value = serde_json::to_value(crate::steam::steam_status()).ok();
            let steam = steam_value.as_ref().and_then(steam_state_from_value);
            let dota_running = steam.as_ref().and_then(|status| status.dota_running.0);
            HostStateSample {
                phase,
                // Intake exposes GSI age, but it does not retain the instant a phase began.
                phase_age_ms: None,
                session_epoch: epoch,
                draft_screen,
                gsi,
                steam,
                capture,
                game_clock_s,
                control,
                dota: Some(DotaFacts {
                    process_state: dota_running.map(|running| {
                        if running {
                            model::DotaProcessState::Running
                        } else {
                            model::DotaProcessState::NotRunning
                        }
                    }),
                    ..DotaFacts::default()
                }),
                overlays_visible_to_capture:
                    !crate::overlay_capture_exclusion::hide_from_capture_requested(),
                // No other player's name can be on a Kohbor window: the roster's player_name is
                // not built. Work that builds it must supply the real value here (design item 8,
                // option b); `tests/lab_ui_evidence_release_gate.rs` fails until then.
                player_names_displayed: Some(false),
            }
        }
    }

    struct AppViewSource {
        app: tauri::AppHandle,
    }

    impl ViewSource for AppViewSource {
        fn capture_png(&self, timeout_ms: u64) -> ViewOutcome {
            match self.app.get_webview_window("control") {
                Some(window) => window.capture_png(timeout_ms),
                None => ViewOutcome {
                    result: Err(ViewError::Unsupported(
                        "control_window_unavailable".to_owned(),
                    )),
                    main_thread_us: None,
                    finished_mono_ms: super::super::view_capture::monotonic_ms(),
                },
            }
        }
    }

    pub(super) fn dependencies(app: tauri::AppHandle, root: std::path::PathBuf) -> ServiceDeps {
        // Warm the process monotonic origin before installing the slot. Intake hooks can then
        // read it without taking OnceLock's one-time initialization path.
        let _ = super::super::view_capture::monotonic_ms();
        let control = Arc::new(Mutex::new(None));
        let control_probe = Arc::clone(&control);
        let app_for_probe = app.clone();
        let topology = ComposedTopologySource {
            windows: WindowsMonitorSource,
            control: Box::new(move || {
                let result = probe_control(&app_for_probe, &control_probe);
                result.map(|observation| observation.fact)
            }),
        };
        let runtime = app.state::<crate::AppState>().runtime.clone();
        ServiceDeps {
            clock: Arc::new(SystemClock::default()),
            random: Arc::new(OsRandom),
            topology: Arc::new(topology),
            screen: Arc::new(GdiScreenSource),
            view: Arc::new(AppViewSource { app }),
            host_facts: Arc::new(HostFactsAdapter::new(Arc::new(RuntimeStateSource {
                runtime,
                control,
            }))),
            root,
            build: build_info(),
            set_priority: || {
                crate::host::set_current_thread_priority(crate::host::ThreadPriority::BelowNormal)
            },
        }
    }

    fn probe_control(
        app: &tauri::AppHandle,
        cache: &Mutex<Option<ControlObservation>>,
    ) -> Result<ControlObservation, QueryError> {
        *cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        let Some(window) = app.get_webview_window("control") else {
            return Err(QueryError);
        };
        let position = window.outer_position().map_err(|_| QueryError)?;
        let outer = window.outer_size().map_err(|_| QueryError)?;
        let inner_position = window.inner_position().map_err(|_| QueryError)?;
        let inner = window.inner_size().map_err(|_| QueryError)?;
        let scale = window.scale_factor().map_err(|_| QueryError)?;
        let minimized = window.is_minimized().map_err(|_| QueryError)?;
        let visible = window.is_visible().map_err(|_| QueryError)?;
        let focused = window.is_focused().map_err(|_| QueryError)?;
        let maximized = window.is_maximized().map_err(|_| QueryError)?;
        let _native_monitor = window.current_monitor().map_err(|_| QueryError)?;
        let rect = model::Rect {
            x: i64::from(position.x),
            y: i64::from(position.y),
            width: outer.width,
            height: outer.height,
        };
        let fact = if minimized {
            ControlWindowFact::Minimized
        } else if !visible {
            ControlWindowFact::Hidden
        } else {
            ControlWindowFact::Visible(rect.clone())
        };
        let observation = ControlObservation {
            fact,
            facts: ControlFacts {
                client_rect: Some(model::Rect {
                    x: i64::from(inner_position.x),
                    y: i64::from(inner_position.y),
                    width: inner.width,
                    height: inner.height,
                }),
                inner_size: Some(model::Size {
                    width: inner.width,
                    height: inner.height,
                }),
                scale_factor: Some(scale),
                foreground: Some(focused),
                maximized: Some(maximized),
                spans_monitors: None,
            },
        };
        *cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(observation.clone());
        Ok(observation)
    }
}

/// SHA-256 and size of the running executable, read once: an evidence run is bound to its artifact by these.
fn exe_identity() -> (Option<String>, Option<u64>) {
    static IDENTITY: OnceLock<(Option<String>, Option<u64>)> = OnceLock::new();
    IDENTITY
        .get_or_init(|| match std::env::current_exe().and_then(std::fs::read) {
            Ok(bytes) => (
                Some(crate::util::sha256_hex(&bytes)),
                Some(bytes.len() as u64),
            ),
            Err(_) => (None, None),
        })
        .clone()
}

/// The `BuildRecord` of this process, for the other Lab recorders.
pub(crate) fn build_record() -> model::BuildRecord {
    build_info().record()
}

fn build_info() -> BuildInfo {
    let version = crate::version::AppVersion::current();
    let git = version.git_commit.as_deref();
    let git_dirty = git.map(|value| value.ends_with("-dirty"));
    let git_sha_short = git.map(|value| value.strip_suffix("-dirty").unwrap_or(value).to_owned());
    let (exe_sha256, exe_bytes) = exe_identity();
    BuildInfo {
        app_version: version.version.to_owned(),
        git_sha_short,
        git_dirty,
        source_revision_full: None,
        build_date: version.build_date,
        profile: if version.profile == "release" {
            BuildProfile::Release
        } else {
            BuildProfile::Debug
        },
        exe_sha256,
        exe_bytes,
        machine_tag: None,
        os_build: None,
        environment: SwitchEnvironment {
            kohbor_lab: Nullable(launch_environment().lab.clone()),
            kohbor_lab_debug_clips: Nullable(launch_environment().debug_clips.clone()),
            kohbor_lab_ui_evidence: Nullable(launch_environment().ui_evidence.clone()),
            kohbor_demo: Nullable(launch_environment().demo.clone()),
            kohbor_capture: Nullable(launch_environment().capture.clone()),
            kohbor_hide_overlays_from_capture: Nullable(launch_environment().hide_overlays.clone()),
        },
        minimap_recorder_enabled: None,
        debug_clips_enabled: crate::lab::debug_clips::requested(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::thread;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            loop {
                let path = std::env::temp_dir().join(format!(
                    "kohbor-ui-evidence-host-{label}-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("create owned temp directory: {error}"),
                }
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct FakeSource(HostStateSample);

    impl HostStateSource for FakeSource {
        fn read(&self) -> HostStateSample {
            self.0.clone()
        }
    }

    fn unknown_sample() -> HostStateSample {
        HostStateSample {
            phase: None,
            phase_age_ms: None,
            session_epoch: None,
            draft_screen: None,
            gsi: None,
            steam: None,
            capture: None,
            game_clock_s: None,
            control: None,
            dota: None,
            overlays_visible_to_capture: true,
            player_names_displayed: None,
        }
    }

    fn trigger_payload() -> Value {
        let mut value = Map::new();
        for (name, _) in TRIGGER_FIELDS {
            value.insert(name.to_owned(), Value::Bool(true));
        }
        value.insert("intervalSeconds".to_owned(), json!(30));
        Value::Object(value)
    }

    #[test]
    fn lifecycle_lock_keeps_competing_set_operations_serial() {
        let lifecycle = Arc::new(LifecycleLock::new(()));
        let first_guard = lifecycle.lock();
        let (attempted, attempted_rx) = mpsc::channel();
        let (entered, entered_rx) = mpsc::channel();
        let contender_lifecycle = Arc::clone(&lifecycle);
        let contender = thread::spawn(move || {
            attempted
                .send(())
                .expect("notify before waiting for lifecycle lock");
            let _guard = contender_lifecycle.lock();
            entered
                .send(())
                .expect("notify after entering lifecycle lock");
        });
        attempted_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("contender attempted the serialized transition");
        assert!(entered_rx.try_recv().is_err());
        drop(first_guard);
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("contender enters after the first transition releases the lock");
        contender.join().expect("lifecycle contender exits");
    }

    #[test]
    fn concurrent_saved_config_sets_wait_for_the_active_lifecycle_transition() {
        let directory = TempDir::new("concurrent-config-set");
        let target = directory.0.join("ui-evidence.json");
        let lifecycle = Arc::new(LifecycleLock::new(()));
        let (started, started_rx) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let first_lifecycle = Arc::clone(&lifecycle);
        let first_target = target.clone();
        let first = thread::spawn(move || {
            let _guard = first_lifecycle.lock();
            let previous = config::load(&first_target);
            let enabled = UiEvidenceConfig {
                enabled: true,
                ..UiEvidenceConfig::default()
            };
            apply_saved_config(
                &first_target,
                &previous,
                None,
                &enabled,
                true,
                false,
                false,
                || panic!("no service exists to stop"),
                |_| {
                    started.send(()).expect("signal first set entered start");
                    release_rx
                        .recv_timeout(std::time::Duration::from_secs(2))
                        .expect("release first set transition");
                    Ok(())
                },
            )
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("first set is inside its lifecycle transition");

        let second_lifecycle = Arc::clone(&lifecycle);
        let second_target = target.clone();
        let (attempted, attempted_rx) = mpsc::channel();
        let (completed, completed_rx) = mpsc::channel();
        let second = thread::spawn(move || {
            attempted.send(()).expect("signal second set attempt");
            let _guard = second_lifecycle.lock();
            let previous = config::load(&second_target);
            let previous_bytes = config::read_saved_bytes(&second_target)
                .expect("read config inside second transition");
            apply_saved_config(
                &second_target,
                &previous,
                previous_bytes.as_deref(),
                &UiEvidenceConfig::default(),
                false,
                false,
                false,
                || panic!("no service exists to stop"),
                |_| panic!("disable must not start a service"),
            )
            .expect("second set applies after acquiring lifecycle lock");
            completed.send(()).expect("notify second set completed");
        });
        attempted_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("second set attempted the lifecycle transition");
        assert!(completed_rx.try_recv().is_err());
        release.send(()).expect("release first set transition");
        first
            .join()
            .expect("first set thread exits")
            .expect("first set starts injected worker");
        completed_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("second set applies after first releases the lifecycle lock");
        second.join().expect("second set thread exits");
        assert!(!config::load(&target).config.enabled);
    }

    #[test]
    fn saved_config_helper_enables_then_disables_service() {
        let directory = TempDir::new("apply-enabled-disabled");
        let target = directory.0.join("ui-evidence.json");
        let previous = config::load(&target);
        let enabled = UiEvidenceConfig {
            enabled: true,
            ..UiEvidenceConfig::default()
        };
        let running = std::cell::Cell::new(false);
        apply_saved_config(
            &target,
            &previous,
            None,
            &enabled,
            true,
            false,
            false,
            || panic!("an absent service must not be stopped"),
            |next| {
                assert!(next.enabled);
                running.set(true);
                Ok(())
            },
        )
        .expect("enable starts the injected service");
        assert!(running.get());
        assert!(config::load(&target).config.enabled);

        let previous = config::load(&target);
        let disabled = UiEvidenceConfig::default();
        let previous_bytes =
            config::read_saved_bytes(&target).expect("read saved config before disable");
        apply_saved_config(
            &target,
            &previous,
            previous_bytes.as_deref(),
            &disabled,
            false,
            true,
            true,
            || {
                assert!(!config::load(&target).config.enabled);
                running.set(false);
                Ok(())
            },
            |_| panic!("disable must not start a service"),
        )
        .expect("disable saves off then stops the injected service");
        assert!(!running.get());
        assert!(!config::load(&target).config.enabled);
    }

    #[test]
    fn saved_config_helper_writes_disabled_config_when_no_previous_file_exists() {
        let directory = TempDir::new("apply-start-failure");
        let target = directory.0.join("ui-evidence.json");
        let previous = config::load(&target);
        let enabled = UiEvidenceConfig {
            enabled: true,
            ..UiEvidenceConfig::default()
        };
        assert_eq!(
            apply_saved_config(
                &target,
                &previous,
                None,
                &enabled,
                true,
                false,
                false,
                || panic!("an absent service must not be stopped"),
                |_| Err("worker_thread_unavailable"),
            ),
            Err("UI_EVIDENCE_START_FAILED")
        );
        assert!(
            target.exists(),
            "missing previous config restores as saved off"
        );
        assert_eq!(config::load(&target).config, UiEvidenceConfig::default());
    }

    #[test]
    fn saved_config_helper_does_not_replace_bytes_when_restore_fails() {
        let directory = TempDir::new("apply-start-restore-failure");
        let target = directory.0.join("ui-evidence.json");
        fs::write(&target, br#"{ "enabled": false }"#).expect("write prior config bytes");
        let previous = config::load(&target);
        let previous_bytes = config::read_saved_bytes(&target).expect("read prior config");
        let enabled = UiEvidenceConfig {
            enabled: true,
            ..UiEvidenceConfig::default()
        };
        let mut bytes_left_by_failed_writer = Vec::new();

        assert_eq!(
            apply_saved_config_with_restore(
                &target,
                &previous,
                previous_bytes.as_deref(),
                &enabled,
                true,
                false,
                false,
                || panic!("no service exists to stop"),
                |_| Err("worker_thread_unavailable"),
                |path, _previous| {
                    fs::write(path, b"SENTINEL_FAILED_RESTORE_BYTES")
                        .expect("injected writer leaves test-owned bytes");
                    bytes_left_by_failed_writer =
                        fs::read(path).expect("capture bytes left by failed writer");
                    Err("config_write_failed")
                },
            ),
            Err("UI_EVIDENCE_CONFIG_ROLLBACK_FAILED")
        );
        assert_eq!(
            fs::read(&target).expect("failed restore bytes remain untouched"),
            bytes_left_by_failed_writer
        );
        assert_eq!(
            bytes_left_by_failed_writer.as_slice(),
            b"SENTINEL_FAILED_RESTORE_BYTES"
        );
    }

    #[test]
    fn delete_requested_during_pending_worker_drain_is_refused() {
        let lifecycle = Arc::new(LifecycleLock::new(None::<()>));
        let (pending, pending_rx) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let stopping_lifecycle = Arc::clone(&lifecycle);
        let stopping = thread::spawn(move || {
            let mut state = stopping_lifecycle.lock();
            *state = Some(());
            pending
                .send(())
                .expect("report worker retained for shutdown retry");
            release_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .expect("release lifecycle transition");
        });
        pending_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("shutdown has uninstalled but not joined its worker");

        let deleting_lifecycle = Arc::clone(&lifecycle);
        let (attempted, attempted_rx) = mpsc::channel();
        let (result_sender, result_receiver) = mpsc::channel();
        let worker_called = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let direct_called = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_called_in_thread = Arc::clone(&worker_called);
        let direct_called_in_thread = Arc::clone(&direct_called);
        let deleting = thread::spawn(move || {
            attempted.send(()).expect("report delete attempt");
            let state = deleting_lifecycle.lock();
            let result = delete_run_route(
                state.is_some(),
                false,
                || {
                    worker_called_in_thread.store(true, std::sync::atomic::Ordering::Release);
                    Ok(())
                },
                || {
                    direct_called_in_thread.store(true, std::sync::atomic::Ordering::Release);
                    Ok(())
                },
            );
            result_sender.send(result).expect("report delete result");
        });
        attempted_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("delete attempts while shutdown owns lifecycle lock");
        assert!(result_receiver.try_recv().is_err());
        release.send(()).expect("finish shutdown transition");
        stopping.join().expect("shutdown transition exits");
        assert_eq!(
            result_receiver
                .recv_timeout(std::time::Duration::from_secs(1))
                .expect("delete checks pending worker after acquiring lock"),
            Err("UI_EVIDENCE_BUSY")
        );
        deleting.join().expect("delete command path exits");
        assert!(!worker_called.load(std::sync::atomic::Ordering::Acquire));
        assert!(!direct_called.load(std::sync::atomic::Ordering::Acquire));
    }

    #[test]
    fn saved_config_helper_restores_exact_previous_bytes_after_start_failure() {
        let directory = TempDir::new("apply-start-restore-bytes");
        let target = directory.0.join("ui-evidence.json");
        let original = br#"{ "enabled": false, "interval_seconds": 45 }"#;
        fs::write(&target, original).expect("write prior config bytes");
        let previous = config::load(&target);
        let previous_bytes = config::read_saved_bytes(&target).expect("read prior config");
        let enabled = UiEvidenceConfig {
            enabled: true,
            ..previous.config.clone()
        };

        assert_eq!(
            apply_saved_config(
                &target,
                &previous,
                previous_bytes.as_deref(),
                &enabled,
                true,
                false,
                false,
                || panic!("an absent service must not be stopped"),
                |_| Err("worker_thread_unavailable"),
            ),
            Err("UI_EVIDENCE_START_FAILED")
        );
        assert_eq!(fs::read(&target).expect("restored config bytes"), original);
    }

    #[test]
    fn disable_saves_off_and_reports_timeout_while_a_set_is_pending() {
        let directory = TempDir::new("disable-pending-set");
        let target = directory.0.join("ui-evidence.json");
        let enabled = UiEvidenceConfig {
            enabled: true,
            ..UiEvidenceConfig::default()
        };
        config::save(&target, &enabled).expect("write enabled prior config");
        let previous = config::load(&target);
        let previous_bytes = config::read_saved_bytes(&target).expect("read enabled config");
        let disabled = UiEvidenceConfig::default();
        let stop_pending = std::cell::Cell::new(true);

        assert_eq!(
            apply_saved_config(
                &target,
                &previous,
                previous_bytes.as_deref(),
                &disabled,
                false,
                true,
                true,
                || {
                    assert!(config::load(&target).problem.is_none());
                    assert!(!config::load(&target).config.enabled);
                    if stop_pending.replace(false) {
                        Err("UI_EVIDENCE_STOP_TIMEOUT")
                    } else {
                        Ok(())
                    }
                },
                |_| panic!("disabling during pending work must not start a worker"),
            ),
            Err("UI_EVIDENCE_STOP_TIMEOUT")
        );
        assert!(!config::load(&target).config.enabled);
    }

    #[test]
    fn capture_now_wrapper_reports_closed_result_codes_with_status() {
        let status = json!({"ready": true});
        for (result, expected) in [
            (SubmitResult::Accepted, "accepted"),
            (SubmitResult::NoService, "NOT_ENABLED"),
            (SubmitResult::Spacing, "spacing"),
        ] {
            let response = capture_now_value(result, status.clone());
            assert_eq!(response["result"], expected);
            assert_eq!(response["status"], status);
        }
    }

    #[test]
    fn host_adapter_preserves_unknown_fields_as_unknown() {
        let adapter = HostFactsAdapter::new(Arc::new(FakeSource(unknown_sample())));
        let facts = adapter.host_facts();
        assert_eq!(facts.phase, None);
        assert_eq!(facts.phase_age_ms, None);
        assert_eq!(facts.session_epoch, None);
        assert_eq!(facts.draft_screen, None);
        assert_eq!(facts.gsi, None);
        assert_eq!(facts.steam, None);
        assert_eq!(facts.capture, None);
        assert_eq!(facts.game_clock_s, None);
        assert!(facts.control.is_none());
        assert!(facts.dota.is_none());
        assert_eq!(facts.player_names_displayed, None);
        assert!(adapter.renderer_report().record.is_none());
    }

    #[test]
    fn host_adapter_exposes_latest_renderer_report_with_age_at_read_time() {
        let reports = Arc::new(super::super::report::RendererReportStore::new());
        reports
            .submit(
                &super::super::report::valid_report_value_for_test(7),
                "control",
                true,
                100,
            )
            .expect("valid renderer report is accepted");
        let adapter =
            HostFactsAdapter::with_report_store(Arc::new(FakeSource(unknown_sample())), reports);
        let report = adapter.renderer_report_at(375);
        assert_eq!(report.age_ms, Some(275));
        assert_eq!(report.record.as_ref().unwrap().report_seq.0, Some(7));
        assert_eq!(report.record.as_ref().unwrap().source, "renderer_reported");
    }

    #[test]
    fn phase_hook_request_uses_host_source_model_phase_and_epoch() {
        let request = phase_changed_request(
            Some(kohbor_gsi::Phase::Draft),
            Some(kohbor_gsi::Phase::Live),
            Some(42),
            123,
        );
        assert_eq!(request.trigger.kind, TriggerKind::PhaseChanged);
        assert_eq!(request.trigger.source, TriggerSource::Host);
        assert_eq!(request.trigger.fired_mono_ms, 123);
        assert_eq!(request.trigger.detail["from"], "draft");
        assert_eq!(request.trigger.detail["to"], "live");
        assert_eq!(request.trigger.detail["session_epoch"], 42);
        assert_eq!(
            request
                .transition
                .as_ref()
                .map(|(from, to)| (from.as_str(), to.as_str())),
            Some(("draft", "live"))
        );
    }

    #[test]
    fn draft_screen_hook_request_uses_known_screen_transition_and_epoch() {
        let request = draft_screen_changed_request(
            kohbor_gsi::admission::DraftScreen::HeroSelection,
            kohbor_gsi::admission::DraftScreen::StrategyTime,
            42,
            124,
        );
        assert_eq!(request.trigger.kind, TriggerKind::DraftScreenChanged);
        assert_eq!(request.trigger.source, TriggerSource::Host);
        assert_eq!(request.trigger.detail["from"], "hero_selection");
        assert_eq!(request.trigger.detail["to"], "strategy_time");
        assert_eq!(request.trigger.detail["session_epoch"], 42);
    }

    #[test]
    fn steam_host_mapping_keeps_only_running_flags_and_preserves_unknown() {
        let unknown = steam_state_from_value(&json!({
            "steam_running": null,
            "dota_running": null,
            "launch_pending": false,
            "persona_name": "SENTINEL_PLAYER_NAME",
        }));
        assert!(unknown.is_none());

        let observed = steam_state_from_value(&json!({
            "steam_running": true,
            "dota_running": false,
            "launch_pending": false,
            "persona_name": "SENTINEL_PLAYER_NAME",
        }))
        .expect("running state was observed");
        assert_eq!(observed.steam_running.0, Some(true));
        assert_eq!(observed.dota_running.0, Some(false));
        let serialized = serde_json::to_string(&observed).expect("serialize closed facts");
        assert!(!serialized.contains("SENTINEL_PLAYER_NAME"));
    }

    #[test]
    fn phase_hook_does_nothing_when_the_service_slot_is_empty() {
        let _slot_guard = service::GLOBAL_SLOT_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let old = service::uninstall();
        if let Some(old) = old {
            old.shutdown();
        }
        assert_eq!(
            submit_phase_changed(None, Some(kohbor_gsi::Phase::Draft), None),
            None
        );
        assert_eq!(manual_result_code(SubmitResult::NoService), "NOT_ENABLED");
        assert_eq!(manual_result_code(SubmitResult::Busy), "busy");
    }

    #[test]
    fn status_values_report_default_corrupt_and_environment_wins_without_paths_or_titles() {
        let directory = TempDir::new("status");
        let evidence_root = directory.0.join("SENTINEL_HOME_PATH").join("ui-evidence");
        let config_path = directory.0.join("ui-evidence.json");
        let missing = config::load(&config_path);
        let value = status_value(&missing, None, None, &evidence_root, false);
        assert_eq!(value["config"]["enabled"], false);
        assert_eq!(value["effective"]["source"], "saved");

        fs::write(&config_path, b"not-json").expect("write corrupt config fixture");
        let corrupt = config::load(&config_path);
        let value = status_value(&corrupt, None, None, &evidence_root, false);
        assert_eq!(value["config"]["enabled"], false);
        assert_eq!(value["configProblem"], "config_invalid");

        let saved_true = ConfigLoad {
            config: UiEvidenceConfig {
                enabled: true,
                ..UiEvidenceConfig::default()
            },
            problem: None,
        };
        let forced_off = status_value(&saved_true, Some("0"), None, &evidence_root, false);
        assert_eq!(forced_off["effective"]["enabled"], false);
        assert_eq!(forced_off["effective"]["source"], "environment");
        assert!(forced_off["effective"]["environmentNotice"]
            .as_str()
            .is_some_and(|notice| notice.contains("forces capture off")));
        let env_one = status_value(&missing, Some("1"), None, &evidence_root, false);
        assert_eq!(env_one["effective"]["enabled"], false);
        assert_eq!(env_one["effective"]["source"], "saved");
        assert!(env_one["effective"]["environmentNotice"].is_string());

        let running = StatusSnapshot {
            enabled: true,
            run_id: Some("20261221T123456Z-uie-nosha-01234".to_owned()),
            total_bytes: 765,
            ..StatusSnapshot::default()
        };
        let value = status_value(&saved_true, None, Some(running), &evidence_root, true);
        assert_eq!(value["service"]["snapshot"]["totalBytes"], 765);
        assert_eq!(value["service"]["evidenceRootName"], "ui-evidence");
        assert_eq!(value["service"]["viewerReady"], true);
        let serialized = value.to_string();
        assert!(!serialized.contains("SENTINEL_HOME_PATH"));
        assert!(!serialized.contains("SENTINEL_WINDOW_TITLE"));
    }

    #[test]
    fn the_run_record_is_bound_to_the_running_executable() {
        let build = build_info();
        let exe = std::env::current_exe().expect("test executable path");
        let bytes = fs::read(&exe).expect("test executable is readable");
        assert_eq!(build.exe_bytes, Some(bytes.len() as u64));
        assert_eq!(
            build.exe_sha256.as_deref(),
            Some(crate::util::sha256_hex(&bytes).as_str())
        );
    }

    #[test]
    fn status_value_is_the_reply_the_screen_parser_is_tested_against() {
        let load = ConfigLoad {
            config: UiEvidenceConfig {
                enabled: true,
                ..UiEvidenceConfig::default()
            },
            problem: None,
        };
        // Every field is named, so a new one does not compile until the shared fixture has it too.
        let snapshot = StatusSnapshot {
            enabled: true,
            source: "saved_setting".to_owned(),
            environment_notice: None,
            run_id: Some("20261223T000000Z-uie-nosha-01234".to_owned()),
            sets_saved: 3,
            bytes_this_run: 1_500_000,
            total_bytes: 12_000_000,
            total_cap_bytes: 1_000_000_000,
            skip_counts: [
                "disabled",
                "duplicate",
                "kind_cap",
                "spacing",
                "rate",
                "busy",
                "auto_sets",
                "manual_sets",
                "run_bytes",
                "total_cap",
                "flap_suppressed",
                "no_capture",
            ]
            .into_iter()
            .map(|reason| (reason.to_owned(), 1))
            .collect(),
            last_error: Some("UI_EVIDENCE_OBSERVER_FAILED".to_owned()),
            observer_error: Some("UI_EVIDENCE_OBSERVER_FAILED".to_owned()),
            internal_error_count: 1,
            last_set_time: Some("2026-12-23T00:00:00.000Z".to_owned()),
            current_topology_class: Some("kohbor_only".to_owned()),
            run_budget_reached: false,
            cap_reached: false,
            viewer_stale: false,
        };
        let mut value = status_value(&load, None, Some(snapshot), Path::new("ui-evidence"), true);
        // The rejection counters come from a process-wide store that other tests also write.
        value["rendererReportsRejected"] = json!(0);
        value["rendererReportRejectionReason"] = Value::Null;
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/lab-ui-evidence-status.json"
        ))
        .expect("status fixture is JSON");
        assert_eq!(value, fixture);
    }

    #[test]
    fn strict_set_validation_rejects_bad_payloads_without_writing() {
        let directory = TempDir::new("strict-set");
        let target = directory.0.join("ui-evidence.json");
        let valid = trigger_payload();
        let mut unknown = valid.clone();
        unknown["unexpected"] = json!(true);
        let mut wrong_type = valid.clone();
        wrong_type["manual"] = json!("yes");
        let mut below_minimum = valid.clone();
        below_minimum["intervalSeconds"] = json!(29);
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove("topologyChanged");
        for invalid in [unknown, wrong_type, below_minimum, missing] {
            assert_eq!(
                save_set(&target, true, &invalid),
                Err("UI_EVIDENCE_CONFIG_INVALID")
            );
            assert!(!target.exists());
        }
        save_set(&target, true, &valid).expect("valid set saves");
        let loaded = config::load(&target);
        assert_eq!(loaded.problem, None);
        assert!(loaded.config.enabled);
        assert!(loaded.config.trigger_enabled(TriggerKind::Manual));
        assert!(loaded.config.trigger_enabled(TriggerKind::TopologyChanged));
        assert_eq!(loaded.config.interval_seconds, 30);
    }

    #[test]
    fn active_run_delete_is_refused_before_touching_its_folder() {
        let directory = TempDir::new("active-delete");
        let evidence_root = directory.0.join("lab").join("ui-evidence");
        fs::create_dir_all(&evidence_root).expect("create test evidence root");
        let run_id = "20261221T123456Z-uie-nosha-01234";
        let runs = evidence_root.join("runs");
        fs::create_dir(&runs).expect("create runs directory");
        let run = runs.join(run_id);
        fs::create_dir(&run).expect("create run directory");
        assert_eq!(
            service::delete_run_if_not_active_for_test(&evidence_root, run_id, Some(run_id)),
            Err("UI_EVIDENCE_RUN_ACTIVE")
        );
        assert!(run.is_dir());
    }
}

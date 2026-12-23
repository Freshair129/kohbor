//! P-HEALTH product-health measurement, host side (MEASURE-001 to MEASURE-003; DEC-MEASURE-HEALTH-20261221).
//!
//! The rules live in `crates/kohbor-measure`; this module only supplies what the crate refuses to touch: the
//! clock, the game phase, the state file, the HTTPS request and the Settings commands. Default off. Nothing is
//! sent unless the player switched the purpose on, a retention record is present, the game phase allows it and
//! the request goes to the one fixed recipient (`transport::ENDPOINT_HOST`).
//!
//! The worker reports a panic of the previous run, GSI and update failures (`failures`) and the performance
//! summary of the previous run (`perf`).
//!
//! Not wired, on purpose: detection failures (no code of its own yet) and GPU, RAM and screen buckets
//! (reported as `unknown`; unknown is a real state).

mod failures;
pub(crate) mod perf;
mod phase;
mod service;
mod store;
mod transport;
pub(crate) mod usage;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use kohbor_measure::{
    Channel, Context, CrashCode, CrashModule, GamePhase, GpuTier, GpuVendor, HealthData,
    HealthEvent, RamBucket, ScreenBucket,
};
use serde_json::Value;
use tauri::Manager;

use crate::command_error::{CommandError, CommandResult};
use crate::intake::{self, Runtime};

pub(crate) use phase::{map_phase, phase_label};
pub(crate) use service::Service;

/// How often the worker looks for something to send. A request is made only when the crate allows it.
const TICK: Duration = Duration::from_secs(5);
/// The performance summary is rewritten once per this many ticks (one minute).
const PERF_SAVE_TICKS: u32 = 12;

struct HostEnv {
    started: Instant,
    runtime: Arc<Runtime>,
}

impl service::Env for HostEnv {
    fn now_secs(&self) -> u64 {
        crate::util::unix_ms() / 1000
    }

    fn phase(&self) -> GamePhase {
        let shared = intake::lock(&self.runtime.shared);
        phase::map_phase(
            &shared.state,
            shared.phase,
            self.started.elapsed().as_secs(),
        )
    }
}

/// The channel of this build, from the build features and the version suffix.
pub(crate) fn channel() -> Channel {
    if cfg!(feature = "lab") {
        Channel::Lab
    } else if env!("CARGO_PKG_VERSION").contains("-alpha") {
        Channel::Alpha
    } else {
        Channel::Stable
    }
}

#[cfg(windows)]
pub(crate) fn windows_build() -> Option<u32> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let text: String = key.get_value("CurrentBuildNumber").ok()?;
    text.trim().parse().ok()
}

#[cfg(not(windows))]
pub(crate) fn windows_build() -> Option<u32> {
    None
}

/// The shared context of an event. `None` when the Windows build cannot be read: the event is not made.
fn context() -> Option<Context> {
    Some(Context {
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        windows_build: windows_build()?,
        channel: channel(),
        gpu_vendor: GpuVendor::Unknown,
        gpu_tier: GpuTier::Unknown,
        ram_bucket: RamBucket::Unknown,
        screen_bucket: ScreenBucket::Unknown,
    })
}

/// Turns the summary a previous run left into one `perf_session` event; dropped unless the purpose is on.
fn record_previous_run(service: &Service, store: &store::Store, mut context: Context) {
    let Some((summary, app_version)) = store
        .take_perf()
        .and_then(|text| perf::Summary::from_json(&text))
    else {
        return;
    };
    context.app_version = app_version;
    service.record(&HealthEvent {
        context,
        data: HealthData::PerfSession {
            cpu_pct: summary.cpu_pct,
            ram_mb: summary.ram_mb,
            frame_ms: summary.frame_ms,
            detect_ms: summary.detect_ms,
        },
    });
}

/// A panic leaves a marker; the next start records one `panic_3` crash event, if the purpose is on.
fn install_panic_marker(dir: &Path) {
    let dir = dir.to_path_buf();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        store::write_crash_marker(&dir);
        previous(info);
    }));
}

pub(crate) fn start(app: &tauri::App<tauri::Wry>, settings_dir: &Path, runtime: Arc<Runtime>) {
    let resource_dir = app.path().resource_dir().ok();
    let mut dirs: Vec<&Path> = Vec::new();
    if let Some(dir) = resource_dir.as_deref() {
        dirs.push(dir);
    }
    dirs.push(settings_dir);
    let retention = store::Store::read_retention(&dirs);
    let runtime_for_failures = runtime.clone();
    let service = Arc::new(Service::open(
        store::Store::new(settings_dir),
        retention,
        Box::new(HostEnv {
            started: Instant::now(),
            runtime,
        }),
        Box::new(transport::WinHttpTransport(transport::ENDPOINT_PATH)),
    ));
    if store::Store::new(settings_dir).take_crash_marker() {
        if let Some(context) = context() {
            service.record(&HealthEvent {
                context,
                data: HealthData::Crash {
                    module: CrashModule::Host,
                    code: CrashCode::Panic3,
                },
            });
        }
    }
    let perf_store = store::Store::new(settings_dir);
    if let Some(context) = context() {
        record_previous_run(&service, &perf_store, context);
    }
    perf::set_sampling(service.is_on());
    let usage = Arc::new(usage::UsageService::open(
        settings_dir,
        kohbor_measure::UsageContext {
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            channel: channel(),
        },
        store::Store::read_retention(&dirs),
        Box::new(HostEnv {
            started: Instant::now(),
            runtime: runtime_for_failures.clone(),
        }),
        Box::new(transport::WinHttpTransport(transport::USAGE_ENDPOINT_PATH)),
    ));
    let usage_worker = usage.clone();
    install_panic_marker(settings_dir);
    let worker = service.clone();
    let handle = app.handle().clone();
    let intake = runtime_for_failures;
    let spawned = std::thread::Builder::new()
        .name("measure-health".to_owned())
        .spawn(move || {
            let mut reporter = failures::Reporter::default();
            let mut ticks = 0_u32;
            loop {
                std::thread::sleep(TICK);
                if let Some(context) = context() {
                    let gsi = match intake::lock(&intake.shared).state {
                        intake::IntakeState::Unavailable(code) => Some(code),
                        _ => None,
                    };
                    let update = handle
                        .try_state::<crate::AppState>()
                        .and_then(|state| state.updater.failure());
                    reporter.observe(&worker, &context, gsi, update);
                }
                let on = worker.is_on();
                perf::set_sampling(on);
                ticks = ticks.wrapping_add(1);
                if !on {
                    perf_store.remove_perf();
                } else if ticks.is_multiple_of(PERF_SAVE_TICKS) {
                    if let Some(summary) = perf::summary() {
                        let text = summary.to_json(env!("CARGO_PKG_VERSION"));
                        if perf_store.write_perf(&text).is_err() {
                            crate::log_warn!(
                                "measure",
                                "perf_write_failed",
                                "performance summary could not be stored"
                            );
                        }
                    }
                }
                worker.tick();
                // Run length is counted in whole minutes.
                if ticks.is_multiple_of(PERF_SAVE_TICKS) {
                    usage_worker.add_run_seconds(TICK.as_secs() * u64::from(PERF_SAVE_TICKS));
                }
                usage_worker.tick();
            }
        });
    if spawned.is_err() {
        crate::log_warn!(
            "measure",
            "worker_not_started",
            "measurement worker did not start"
        );
    }
    app.manage(service);
    app.manage(usage);
}

fn require_control(webview: &tauri::Webview) -> CommandResult<()> {
    if webview.label() == "control" {
        Ok(())
    } else {
        Err("MEASURE_CONTROL_WINDOW_ONLY".into())
    }
}

#[tauri::command]
pub(crate) fn measure_health_status(
    webview: tauri::Webview,
    service: tauri::State<'_, Arc<Service>>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    Ok(service.view())
}

/// One click. The renderer shows the consent text beside the switch; nothing else grants consent.
#[tauri::command]
pub(crate) fn measure_health_grant(
    webview: tauri::Webview,
    service: tauri::State<'_, Arc<Service>>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    service.grant().map_err(|error| match error {
        kohbor_measure::GrantError::SwitchHidden => CommandError::from("MEASURE_SWITCH_HIDDEN"),
        kohbor_measure::GrantError::DeletePending => CommandError::from("MEASURE_DELETE_PENDING"),
    })?;
    Ok(service.view())
}

/// Revoke; with `delete` the server is asked to delete this installation's rows and the id rotates once it answered.
#[tauri::command]
pub(crate) fn measure_health_revoke(
    webview: tauri::Webview,
    service: tauri::State<'_, Arc<Service>>,
    delete: bool,
) -> CommandResult<Value> {
    require_control(&webview)?;
    service.revoke(delete);
    perf::set_sampling(false);
    Ok(service.view())
}

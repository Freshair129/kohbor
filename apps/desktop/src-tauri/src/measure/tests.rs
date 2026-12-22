//! Host-module tests with a fake clock, a fake phase and a fake transport. Synthetic evidence only: no
//! native run, no real network, no real game phase (TP-20 stays NOT_RUN).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use kohbor_measure::{
    Channel, Context, CrashCode, CrashModule, GamePhase, GpuTier, GpuVendor, GrantError,
    HealthData, HealthEvent, RamBucket, RecordOutcome, RetentionCheck, ScreenBucket, SendError,
};

use super::service::{Env, Service};
use super::store::{Store, RETENTION_FILE};
use super::transport::Transport;

const T0: u64 = 1_800_000_000;

struct FakeEnv {
    now: AtomicU64,
    phase: Mutex<GamePhase>,
}

impl FakeEnv {
    fn new(phase: GamePhase) -> Arc<Self> {
        Arc::new(Self {
            now: AtomicU64::new(T0),
            phase: Mutex::new(phase),
        })
    }
    fn set_phase(&self, phase: GamePhase) {
        *self.phase.lock().unwrap() = phase;
    }
    fn advance(&self, secs: u64) {
        self.now.fetch_add(secs, Ordering::SeqCst);
    }
}

struct SharedEnv(Arc<FakeEnv>);

impl Env for SharedEnv {
    fn now_secs(&self) -> u64 {
        self.0.now.load(Ordering::SeqCst)
    }
    fn phase(&self) -> GamePhase {
        *self.0.phase.lock().unwrap()
    }
}

#[derive(Default)]
struct FakeNet {
    bodies: Mutex<Vec<String>>,
    /// Answers handed out in order; once empty every request succeeds.
    answers: Mutex<Vec<Result<(), SendError>>>,
    /// Runs inside the request, to model a revoke that lands while a request is in flight.
    during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl FakeNet {
    fn sent(&self) -> Vec<String> {
        self.bodies.lock().unwrap().clone()
    }
}

struct SharedNet(Arc<FakeNet>);

impl Transport for SharedNet {
    fn post(&self, body: &str) -> Result<(), SendError> {
        self.0.bodies.lock().unwrap().push(body.to_owned());
        if let Some(hook) = self.0.during.lock().unwrap().take() {
            hook();
        }
        let mut answers = self.0.answers.lock().unwrap();
        if answers.is_empty() {
            Ok(())
        } else {
            answers.remove(0)
        }
    }
}

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("kohbor-measure-svc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn retention() -> RetentionCheck {
    RetentionCheck::parse(
        r#"{"plan":"free","platform_log_days":1,"checked_on":"2026-12-21","dashboard_inspected":false}"#,
    )
    .unwrap()
}

fn event() -> HealthEvent {
    HealthEvent {
        context: Context {
            app_version: "0.4.0-alpha.5".to_owned(),
            windows_build: 26100,
            channel: Channel::Alpha,
            gpu_vendor: GpuVendor::Unknown,
            gpu_tier: GpuTier::Unknown,
            ram_bucket: RamBucket::Unknown,
            screen_bucket: ScreenBucket::Unknown,
        },
        data: HealthData::Crash {
            module: CrashModule::Host,
            code: CrashCode::Panic3,
        },
    }
}

fn open(
    dir: &std::path::Path,
    retention: Option<RetentionCheck>,
    env: &Arc<FakeEnv>,
    net: &Arc<FakeNet>,
) -> Service {
    Service::open(
        Store::new(dir),
        retention,
        Box::new(SharedEnv(env.clone())),
        Box::new(SharedNet(net.clone())),
    )
}

#[test]
fn fresh_install_is_off_hides_the_switch_and_sends_nothing() {
    let dir = temp("fresh");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    let service = open(&dir, None, &env, &net);
    let view = service.view();
    assert_eq!(view["switchVisible"], false);
    assert_eq!(view["on"], false);
    assert!(view["copy"].is_null());
    assert_eq!(service.grant(), Err(GrantError::SwitchHidden));
    assert_eq!(
        service.record(&event()),
        RecordOutcome::Dropped(kohbor_measure::DroppedBecause::NotConsented)
    );
    for _ in 0..5 {
        service.tick();
        env.advance(60);
    }
    assert!(net.sent().is_empty());
}

#[test]
fn with_a_retention_record_the_switch_shows_but_stays_off_until_granted() {
    let dir = temp("visible");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    let service = open(&dir, Some(retention()), &env, &net);
    let view = service.view();
    assert_eq!(view["switchVisible"], true);
    assert_eq!(view["on"], false);
    assert_eq!(view["recipientHost"], "wmmvawvfnwdfzxvumlfc.supabase.co");
    let copy = &view["copy"];
    assert!(copy["draftNotice"].as_str().unwrap().contains("ร่าง"));
    assert!(copy["providerIp"].as_str().unwrap().contains("1 วัน"));
    assert!(copy["fields"].as_str().unwrap().contains("installation_id"));
    service.tick();
    assert!(net.sent().is_empty(), "no request before consent");
}

#[test]
fn nothing_is_sent_during_draft_pregame_live_or_unknown_then_it_goes_when_idle() {
    let dir = temp("gate");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    let service = open(&dir, Some(retention()), &env, &net);
    service.grant().unwrap();
    assert_eq!(service.record(&event()), RecordOutcome::Queued);
    for phase in [
        GamePhase::Draft,
        GamePhase::Pregame,
        GamePhase::Live,
        GamePhase::Unknown,
    ] {
        env.set_phase(phase);
        service.tick();
        assert!(net.sent().is_empty(), "no request during {phase:?}");
    }
    env.set_phase(GamePhase::PostMatch);
    service.tick();
    assert_eq!(net.sent().len(), 1, "the consent notice goes first");
    assert!(net.sent()[0].contains("\"kind\":\"consent\""));
    service.tick();
    assert_eq!(net.sent().len(), 2);
    assert!(net.sent()[1].contains("\"event\":\"crash\""));
    let log = service.view()["sentLog"].clone();
    let logged: Vec<String> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["body"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        logged,
        net.sent(),
        "the sent-log shows exactly the bytes handed to the network"
    );
    assert_eq!(service.view()["queued"], 0);
}

#[test]
fn consent_survives_a_restart_and_a_failed_send_backs_off() {
    let dir = temp("restart");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    {
        let service = open(&dir, Some(retention()), &env, &net);
        service.grant().unwrap();
        service.record(&event());
        net.answers.lock().unwrap().push(Err(SendError::Network));
        service.tick();
        assert_eq!(net.sent().len(), 1);
        service.tick();
        assert_eq!(net.sent().len(), 1, "back-off holds the next request");
    }
    let again = open(&dir, Some(retention()), &env, &net);
    assert_eq!(again.view()["on"], true);
    assert_eq!(again.view()["queued"], 1);
    env.advance(31);
    again.tick();
    assert!(net.sent().len() >= 2);
}

#[test]
fn a_changed_retention_record_switches_the_purpose_off_on_open() {
    let dir = temp("retention-change");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    open(&dir, Some(retention()), &env, &net).grant().unwrap();
    let mut changed = retention();
    changed.platform_log_days = 7;
    changed.plan = "pro".to_owned();
    let again = open(&dir, Some(changed), &env, &net);
    assert_eq!(again.view()["on"], false);
    // and a missing record hides the switch altogether
    let hidden = open(&dir, None, &env, &net);
    assert_eq!(hidden.view()["switchVisible"], false);
    assert_eq!(hidden.view()["on"], false);
}

#[test]
fn revoke_stops_sending_and_a_late_response_changes_nothing() {
    let dir = temp("revoke");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    let service = Arc::new(open(&dir, Some(retention()), &env, &net));
    service.grant().unwrap();
    service.tick(); // consent notice
    service.record(&event());
    let slot: Arc<OnceLock<Arc<Service>>> = Arc::new(OnceLock::new());
    slot.set(service.clone()).ok();
    let hook_slot = slot.clone();
    *net.during.lock().unwrap() = Some(Box::new(move || {
        hook_slot.get().unwrap().revoke(false);
    }));
    service.tick(); // the event request is in flight when the player revokes
    assert_eq!(service.view()["on"], false);
    assert_eq!(service.view()["queued"], 0, "revoke clears the queue");
    let sent_before = net.sent().len();
    service.tick(); // sends the revoke notice
    let bodies = net.sent();
    assert_eq!(bodies.len(), sent_before + 1);
    assert!(bodies.last().unwrap().contains("\"state\":\"revoked\""));
    service.tick();
    assert_eq!(
        net.sent().len(),
        sent_before + 1,
        "nothing more after the notice"
    );
    assert_eq!(
        service.record(&event()),
        RecordOutcome::Dropped(kohbor_measure::DroppedBecause::NotConsented)
    );
}

#[test]
fn delete_revoke_rotates_the_id_only_after_the_server_answered() {
    let dir = temp("delete");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    let service = open(&dir, Some(retention()), &env, &net);
    let id_before = service.with_measure(|m| m.installation_id().to_owned());
    service.grant().unwrap();
    service.tick();
    service.revoke(true);
    net.answers.lock().unwrap().push(Err(SendError::Network));
    service.tick();
    let view = service.view();
    assert_eq!(view["deleteFailed"], true, "a failed delete is shown");
    assert_eq!(view["deletePending"], true);
    assert_eq!(
        service.with_measure(|m| m.installation_id().to_owned()),
        id_before
    );
    assert_eq!(service.grant(), Err(GrantError::DeletePending));
    env.advance(31);
    service.tick();
    let view = service.view();
    assert_eq!(view["deleteFailed"], false);
    assert_eq!(view["deletePending"], false);
    assert_ne!(
        service.with_measure(|m| m.installation_id().to_owned()),
        id_before
    );
    assert!(net.sent().iter().any(|b| b.contains("\"kind\":\"delete\"")));
}

#[test]
fn the_retention_file_is_what_shows_the_switch() {
    let dir = temp("file");
    assert!(Store::read_retention(&[dir.as_path()]).is_none());
    std::fs::write(
        dir.join(RETENTION_FILE),
        br#"{"plan":"free","platform_log_days":1,"checked_on":"2026-12-21","dashboard_inspected":false}"#,
    )
    .unwrap();
    assert!(Store::read_retention(&[dir.as_path()]).is_some());
}

/// The owner checked the value on the provider dashboard and confirmed it (2026-12-22, Free plan, 1 day).
/// A different plan or number needs a new owner check, then a change to the record and to this test.
#[test]
fn the_shipped_retention_record_is_the_owner_checked_one() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let record =
        Store::read_retention(&[root.join("resources").as_path()]).expect("shipped record");
    assert_eq!(record.plan, "free");
    assert_eq!(record.platform_log_days, 1);
    assert_eq!(record.checked_on, "2026-12-22");
    assert!(record.dashboard_inspected);
    for relative in ["data", "."] {
        assert!(
            !root.join(relative).join(RETENTION_FILE).exists(),
            "{relative}"
        );
    }
}

#[test]
fn a_gsi_or_update_failure_is_queued_once_and_only_with_consent() {
    let dir = temp("failures");
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    let service = open(&dir, Some(retention()), &env, &net);
    let mut reporter = super::failures::Reporter::default();
    let context = event().context;
    let gsi = Some("GSI_PORT_EXHAUSTED");
    let update = Some(crate::update::NETWORK);
    reporter.observe(&service, &context, gsi, update);
    service.grant().unwrap();
    reporter.observe(&service, &context, gsi, update);
    reporter.observe(&service, &context, gsi, update);
    for _ in 0..6 {
        service.tick();
        env.advance(60);
    }
    let failures: Vec<String> = net
        .sent()
        .into_iter()
        .filter(|body| body.contains("\"event\":\"failure\""))
        .collect();
    assert_eq!(failures.len(), 2, "one per code, none from before consent");
    assert!(failures[0].contains("\"reason\":\"gsi_port_exhausted\""));
    assert!(failures[1].contains("\"reason\":\"update_network\""));
}

#[test]
fn a_previous_run_is_reported_once_and_only_with_consent() {
    let dir = temp("perf");
    let store = Store::new(&dir);
    let env = FakeEnv::new(GamePhase::Idle);
    let net = Arc::new(FakeNet::default());
    let service = open(&dir, Some(retention()), &env, &net);
    let saved = r#"{"app_version":"0.4.0-alpha.6","cpu_pct":[2.0,9.0],"ram_mb":[410.0,480.0],"frame_ms":[4.0,9.5],"detect_ms":[6.0,12.0]}"#;

    store.write_perf(saved).unwrap();
    super::record_previous_run(&service, &store, event().context);
    service.grant().unwrap();
    super::record_previous_run(&service, &store, event().context);
    for _ in 0..4 {
        service.tick();
    }
    assert!(net.sent().iter().all(|body| !body.contains("perf_session")));

    store.write_perf(saved).unwrap();
    super::record_previous_run(&service, &store, event().context);
    super::record_previous_run(&service, &store, event().context);
    for _ in 0..4 {
        service.tick();
    }
    let sent: Vec<String> = net
        .sent()
        .into_iter()
        .filter(|body| body.contains("perf_session"))
        .collect();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("0.4.0-alpha.6"));
}

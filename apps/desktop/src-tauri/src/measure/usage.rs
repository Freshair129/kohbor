//! P-USAGE, host side: the files, the clock, the send loop and the commands around
//! [`kohbor_measure::UsageCollector`], which owns every rule (consent, what is counted, queue, delete).
//!
//! Off by default, and no screen turns it on yet: the terms text and the decision record come first. While it
//! is off nothing is counted and nothing is sent. The receiving function is not deployed.
//!
//! Not wired: module states, AI totals and the first-run day (unknown is not guessed).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kohbor_measure::{
    FinishOutcome, GrantError, Page, RetentionCheck, UsageCollector, UsageContext,
    USAGE_CONSENT_VERSION,
};
use serde_json::{json, Value};

use super::service::Env;
use super::transport::Transport;
use crate::command_error::{CommandError, CommandResult};

const STATE_FILE: &str = "measure-usage-state.json";
const TALLY_FILE: &str = "measure-usage-tally.json";
/// The longest stretch one page report may claim.
const PAGE_REPORT_MAX_SECS: u64 = 600;

struct Inner {
    collector: UsageCollector,
    written_tally: String,
    delete_failed: bool,
}

pub(crate) struct UsageService {
    inner: Mutex<Inner>,
    dir: PathBuf,
    env: Box<dyn Env>,
    transport: Box<dyn Transport>,
}

impl UsageService {
    pub(crate) fn open(
        dir: &Path,
        context: UsageContext,
        retention: Option<RetentionCheck>,
        env: Box<dyn Env>,
        transport: Box<dyn Transport>,
    ) -> Self {
        let state = std::fs::read_to_string(dir.join(STATE_FILE)).ok();
        let tally = std::fs::read_to_string(dir.join(TALLY_FILE)).ok();
        let collector =
            UsageCollector::open(state.as_deref(), tally.as_deref(), context, retention);
        let service = Self {
            inner: Mutex::new(Inner {
                collector,
                written_tally: tally.unwrap_or_default(),
                delete_failed: false,
            }),
            dir: dir.to_path_buf(),
            env,
            transport,
        };
        let now = service.env.now_secs();
        // Whether this is the first start ever is unknown here, so it is not claimed.
        service.with(|c| c.start_run(now, false));
        service
    }

    /// Runs `f` on the collector and stores what changed.
    fn with<R>(&self, f: impl FnOnce(&mut UsageCollector) -> R) -> R {
        let mut inner = crate::util::lock(&self.inner);
        let result = f(&mut inner.collector);
        self.persist(&mut inner);
        result
    }

    fn persist(&self, inner: &mut Inner) {
        let mut failed = false;
        if inner.collector.engine().take_dirty() {
            let text = inner.collector.engine().persisted().to_json();
            failed |= crate::atomic::write(&self.dir.join(STATE_FILE), text.as_bytes()).is_err();
        }
        if !inner.collector.engine().is_on() {
            let _ = std::fs::remove_file(self.dir.join(TALLY_FILE));
            inner.written_tally.clear();
        } else {
            let text = inner.collector.tally().to_json();
            if text != inner.written_tally {
                if crate::atomic::write(&self.dir.join(TALLY_FILE), text.as_bytes()).is_ok() {
                    inner.written_tally = text;
                } else {
                    failed = true;
                }
            }
        }
        if failed {
            crate::log_warn!(
                "measure",
                "usage_write_failed",
                "usage measurement files could not be stored"
            );
        }
    }

    pub(crate) fn add_run_seconds(&self, seconds: u64) {
        let now = self.env.now_secs();
        self.with(|c| c.add_run_seconds(seconds, now));
    }

    pub(crate) fn add_page_seconds(&self, page: Page, seconds: u64) {
        let now = self.env.now_secs();
        self.with(|c| c.add_page_seconds(page, seconds.min(PAGE_REPORT_MAX_SECS), now));
    }

    pub(crate) fn grant(&self) -> Result<(), GrantError> {
        let now = self.env.now_secs();
        self.with(|c| {
            c.engine().grant(now)?;
            c.roll(now);
            Ok(())
        })
    }

    pub(crate) fn revoke(&self, delete: bool) {
        let now = self.env.now_secs();
        let mut inner = crate::util::lock(&self.inner);
        inner.collector.revoke(delete, now);
        if delete {
            inner.delete_failed = false;
        }
        self.persist(&mut inner);
    }

    /// One send cycle: at most one request, made without holding the lock.
    pub(crate) fn tick(&self) {
        let now = self.env.now_secs();
        let phase = self.env.phase();
        let Some(ticket) = self.with(|c| c.engine().next_send(phase, true, now)) else {
            return;
        };
        let result = self.transport.post(&ticket.body);
        let done = self.env.now_secs();
        let mut inner = crate::util::lock(&self.inner);
        match inner.collector.engine().finish(&ticket, result, done) {
            FinishOutcome::DeleteFailed { .. } => inner.delete_failed = true,
            FinishOutcome::DeleteDone => inner.delete_failed = false,
            _ => {}
        }
        self.persist(&mut inner);
    }

    pub(crate) fn view(&self) -> Value {
        let mut inner = crate::util::lock(&self.inner);
        let delete_failed = inner.delete_failed;
        let engine = inner.collector.engine();
        let sent_log: Vec<Value> = engine
            .sent_log()
            .into_iter()
            .map(|r| json!({"time": r.time, "kind": r.kind, "body": r.body}))
            .collect();
        json!({
            "switchVisible": engine.switch_visible(),
            "on": engine.is_on(),
            "deletePending": engine.delete_pending(),
            "deleteFailed": delete_failed,
            "queued": engine.queued(),
            "consentVersion": USAGE_CONSENT_VERSION,
            "recipientHost": super::transport::ENDPOINT_HOST,
            "sentLog": sent_log,
        })
    }
}

type State<'a> = tauri::State<'a, Arc<UsageService>>;

#[tauri::command]
pub(crate) fn measure_usage_status(
    webview: tauri::Webview,
    service: State<'_>,
) -> CommandResult<Value> {
    super::require_control(&webview)?;
    Ok(service.view())
}

/// The renderer shows the terms beside the action that calls this; nothing else grants consent.
#[tauri::command]
pub(crate) fn measure_usage_grant(
    webview: tauri::Webview,
    service: State<'_>,
) -> CommandResult<Value> {
    super::require_control(&webview)?;
    service.grant().map_err(|error| match error {
        GrantError::SwitchHidden => CommandError::from("MEASURE_SWITCH_HIDDEN"),
        GrantError::DeletePending => CommandError::from("MEASURE_DELETE_PENDING"),
    })?;
    Ok(service.view())
}

#[tauri::command]
pub(crate) fn measure_usage_revoke(
    webview: tauri::Webview,
    service: State<'_>,
    delete: bool,
) -> CommandResult<Value> {
    super::require_control(&webview)?;
    service.revoke(delete);
    Ok(service.view())
}

/// The control window reports how long a page was in front. Ignored while the purpose is off.
#[tauri::command]
pub(crate) fn measure_usage_page(
    webview: tauri::Webview,
    service: State<'_>,
    page: Page,
    seconds: u64,
) -> CommandResult<()> {
    super::require_control(&webview)?;
    service.add_page_seconds(page, seconds);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use kohbor_measure::{Channel, GamePhase, SendError};

    use super::*;

    const DAY: u64 = 86_400;
    const T0: u64 = 20_000 * DAY + 3600;

    struct FakeEnv(Arc<AtomicU64>);
    impl Env for FakeEnv {
        fn now_secs(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
        fn phase(&self) -> GamePhase {
            GamePhase::Idle
        }
    }

    struct FakeTransport(Arc<Mutex<Vec<String>>>);
    impl Transport for FakeTransport {
        fn post(&self, body: &str) -> Result<(), SendError> {
            self.0.lock().unwrap().push(body.to_owned());
            Ok(())
        }
    }

    fn open(dir: &Path, now: &Arc<AtomicU64>, sent: &Arc<Mutex<Vec<String>>>) -> UsageService {
        UsageService::open(
            dir,
            UsageContext {
                app_version: "0.4.0-alpha.9".into(),
                channel: Channel::Alpha,
            },
            RetentionCheck::parse(
                r#"{"plan":"free","platform_log_days":1,"checked_on":"2026-12-22","dashboard_inspected":true}"#,
            ),
            Box::new(FakeEnv(now.clone())),
            Box::new(FakeTransport(sent.clone())),
        )
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kohbor-usage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn switched_off_it_keeps_no_counts_and_sends_nothing() {
        let dir = temp("off");
        let now = Arc::new(AtomicU64::new(T0));
        let sent = Arc::default();
        let service = open(&dir, &now, &sent);
        service.add_run_seconds(60);
        service.add_page_seconds(Page::Live, 30);
        service.tick();
        assert!(sent.lock().unwrap().is_empty());
        assert!(!dir.join(TALLY_FILE).exists());
    }

    #[test]
    fn counts_survive_a_restart_and_revoke_removes_them() {
        let dir = temp("restart");
        let now = Arc::new(AtomicU64::new(T0));
        let sent: Arc<Mutex<Vec<String>>> = Arc::default();
        let service = open(&dir, &now, &sent);
        service.grant().unwrap();
        service.add_run_seconds(120);
        service.add_page_seconds(Page::Live, 90_000);
        drop(service);

        now.store(T0 + DAY, Ordering::SeqCst);
        let service = open(&dir, &now, &sent);
        for _ in 0..8 {
            service.tick();
        }
        let bodies = sent.lock().unwrap().clone();
        let all = bodies.join("\n");
        assert!(
            all.contains("\"app_run\"") && all.contains("\"minutes\":2"),
            "{all}"
        );
        assert!(
            all.contains("\"seconds\":600"),
            "page report is capped: {all}"
        );

        service.add_page_seconds(Page::Packs, 10);
        service.revoke(true);
        assert!(!dir.join(TALLY_FILE).exists());
        service.tick();
        assert!(sent.lock().unwrap().last().unwrap().contains("\"delete\""));
    }
}

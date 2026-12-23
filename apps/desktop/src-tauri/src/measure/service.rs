//! The P-HEALTH host service (MEASURE-001 to MEASURE-003): owns the crate's [`Measure`], persists every change,
//! and drives sends. The clock, the game phase and the network call are injected, so tests use fakes.
//!
//! It adds no rules of its own: consent, the send gate, the queue, the sent-log, revoke and delete are the
//! crate's. This file only moves its state to disk and its tickets to the transport.

use std::sync::Mutex;

use kohbor_measure::{
    consent_copy, FinishOutcome, GamePhase, GrantError, HealthEvent, Limits, Measure, Persisted,
    RecordOutcome, RetentionCheck, SendError, CONSENT_VERSION,
};
use serde_json::{json, Value};

use super::store::Store;
use super::transport::Transport;

/// Where the service gets time and the game phase.
pub(crate) trait Env: Send + Sync {
    fn now_secs(&self) -> u64;
    fn phase(&self) -> GamePhase;
}

struct Inner {
    measure: Measure,
    /// The last delete request failed and has not been answered since: the player is told (MEASURE-003).
    delete_failed: bool,
}

pub(crate) struct Service {
    inner: Mutex<Inner>,
    store: Store,
    env: Box<dyn Env>,
    transport: Box<dyn Transport>,
}

impl Service {
    pub(crate) fn open(
        store: Store,
        retention: Option<RetentionCheck>,
        env: Box<dyn Env>,
        transport: Box<dyn Transport>,
    ) -> Self {
        let persisted = Persisted::load(
            store.read_state().as_deref(),
            kohbor_measure::random_installation_id,
        );
        let measure = Measure::new(
            persisted,
            Limits::default(),
            retention,
            Box::new(kohbor_measure::random_installation_id),
        );
        let service = Self {
            inner: Mutex::new(Inner {
                measure,
                delete_failed: false,
            }),
            store,
            env,
            transport,
        };
        service.persist_if_dirty();
        service
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        crate::util::lock(&self.inner)
    }

    fn persist_if_dirty(&self) {
        let mut inner = self.lock();
        if inner.measure.take_dirty() && self.store.write_state(inner.measure.persisted()).is_err()
        {
            crate::log_warn!(
                "measure",
                "state_write_failed",
                "measurement state could not be stored"
            );
        }
    }

    /// Records an event; dropped unless consent is on. The caller builds the event from the crate's closed types.
    pub(crate) fn record(&self, event: &HealthEvent) -> RecordOutcome {
        let outcome = self.lock().measure.record(event, self.env.now_secs());
        self.persist_if_dirty();
        outcome
    }

    pub(crate) fn is_on(&self) -> bool {
        self.lock().measure.is_on()
    }

    pub(crate) fn grant(&self) -> Result<(), GrantError> {
        let result = self.lock().measure.grant(self.env.now_secs());
        self.persist_if_dirty();
        result
    }

    pub(crate) fn revoke(&self, delete: bool) {
        {
            let mut inner = self.lock();
            inner.measure.revoke(delete, self.env.now_secs());
            if delete {
                inner.delete_failed = false;
            }
        }
        self.persist_if_dirty();
    }

    /// One send cycle: at most one request. The lock is not held across the network call; a revoke that
    /// lands meanwhile bumps the generation, so the late result changes nothing (crate rule).
    pub(crate) fn tick(&self) {
        let now = self.env.now_secs();
        let phase = self.env.phase();
        let ticket = self.lock().measure.next_send(phase, true, now);
        self.persist_if_dirty();
        let Some(ticket) = ticket else { return };
        let result: Result<(), SendError> = self.transport.post(&ticket.body);
        let outcome = {
            let mut inner = self.lock();
            let outcome = inner.measure.finish(&ticket, result, self.env.now_secs());
            match outcome {
                FinishOutcome::DeleteFailed { .. } => inner.delete_failed = true,
                FinishOutcome::DeleteDone => inner.delete_failed = false,
                _ => {}
            }
            outcome
        };
        self.persist_if_dirty();
        if matches!(
            outcome,
            FinishOutcome::Retry { .. } | FinishOutcome::DeleteFailed { .. }
        ) {
            crate::log_info!(
                "measure",
                "send_retry",
                "a measurement request failed; it will be retried"
            );
        }
    }

    /// The Settings view. Carries the consent text only when the switch is visible.
    pub(crate) fn view(&self) -> Value {
        let inner = self.lock();
        let m = &inner.measure;
        let retention = m.retention();
        let copy = retention.map(|r| {
            let c = consent_copy(r);
            json!({
                "title": c.title, "draftNotice": c.draft_notice, "why": c.why, "fields": c.fields,
                "never": c.never, "stored": c.stored, "recipient": c.recipient, "retention": c.retention,
                "when": c.when, "revoke": c.revoke, "declining": c.declining,
                "sentLogLink": c.sent_log_link, "providerIp": c.provider_ip,
            })
        });
        let sent_log: Vec<Value> = m
            .sent_log()
            .into_iter()
            .map(|r| json!({"time": r.time, "kind": r.kind, "body": r.body}))
            .collect();
        json!({
            "switchVisible": m.switch_visible(),
            "on": m.is_on(),
            "deletePending": m.delete_pending(),
            "deleteFailed": inner.delete_failed,
            "queued": m.queued(),
            "consentVersion": CONSENT_VERSION,
            "recipientHost": super::transport::ENDPOINT_HOST,
            "retention": retention.map(|r| json!({
                "plan": r.plan, "platformLogDays": r.platform_log_days,
                "checkedOn": r.checked_on, "dashboardInspected": r.dashboard_inspected,
            })),
            "copy": copy,
            "sentLog": sent_log,
        })
    }

    #[cfg(test)]
    pub(crate) fn with_measure<R>(&self, f: impl FnOnce(&mut Measure) -> R) -> R {
        f(&mut self.lock().measure)
    }
}

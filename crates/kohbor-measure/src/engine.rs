//! Consent state, send gate, bounded queue, sent-log, revoke and delete (MEASURE-001 to MEASURE-003).
//!
//! The host drives it: `record` an event, ask `next_send` for a [`Ticket`] when it can send, perform the HTTP
//! request itself, then report the result with `finish`. Revoke bumps the generation before any new work, so a
//! response that arrives for an older generation changes nothing.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::retention::RetentionCheck;
use crate::spec::{
    build_payload, is_installation_id, utc_minute, validate_control_body, validate_payload,
    DropReason, HealthEvent, CONSENT_VERSION, PURPOSE,
};

/// What differs between consented purposes. Everything else (consent state, send gate, queue, sent-log,
/// revoke and delete) is the same engine, one instance and one stored state per purpose.
#[derive(Debug, Clone, Copy)]
pub struct Rules {
    pub purpose: &'static str,
    pub consent_version: u32,
    /// Closed-list check of one event body of this purpose.
    pub validate_event: fn(&str) -> Result<(), DropReason>,
    /// Closed-list check of a consent or delete body of this purpose.
    pub validate_control: fn(&str) -> Result<(), DropReason>,
}

pub const HEALTH_RULES: Rules = Rules {
    purpose: PURPOSE,
    consent_version: CONSENT_VERSION,
    validate_event: validate_payload,
    validate_control: validate_control_body,
};

/// State written before the field existed belongs to P-HEALTH.
fn health_purpose() -> String {
    PURPOSE.to_owned()
}

/// Local queue bound by count. Recorded in `docs/data/measure-health-events.json` (MEASURE-002); the queue values (200 items, 7 days, back-off 30-900 s, sent-log 50) are owner-accepted 2026-12-22 (chat, agent-recorded).
pub const MAX_QUEUE_EVENTS: usize = 200;
/// Local queue bound by age: older events are dropped, not sent late.
pub const MAX_QUEUE_AGE_SECS: u64 = 7 * 86_400;
/// Bounded back-off after a failed send: base, doubling, capped.
pub const BACKOFF_BASE_SECS: u64 = 30;
pub const BACKOFF_CAP_SECS: u64 = 900;
/// Entries kept in the local sent-log.
pub const SENT_LOG_CAP: usize = 50;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_events: usize,
    pub max_age_secs: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_events: MAX_QUEUE_EVENTS,
            max_age_secs: MAX_QUEUE_AGE_SECS,
        }
    }
}

/// The game phase as the host knows it. Only `Idle` and `PostMatch` allow a send; `Unknown` holds (fail closed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePhase {
    Idle,
    PostMatch,
    Draft,
    Pregame,
    Live,
    Unknown,
}

impl GamePhase {
    pub fn allows_send(self) -> bool {
        matches!(self, Self::Idle | Self::PostMatch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlKind {
    ConsentGranted,
    ConsentRevoked,
    Delete,
}

/// A consent change or delete request that still has to reach the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Control {
    pub kind: ControlKind,
    pub time_secs: u64,
    /// The consent_version the player actually answered at (F2). A consent notice is always sent with this
    /// value, never with the current constant. Stored state from before this field loads as 0.
    #[serde(default)]
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Queued {
    key: u64,
    enqueued_secs: u64,
    body: String,
}

/// One entry of the local sent-log: exactly the bytes that were handed to the network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentRecord {
    pub time: String,
    pub kind: String,
    pub body: String,
}

/// Everything the host stores between runs. Missing or corrupt input loads as the safe default: off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Persisted {
    schema: u32,
    /// The purpose this state belongs to; state of another purpose is never taken over.
    #[serde(default = "health_purpose")]
    purpose: String,
    enabled: bool,
    /// Version the player accepted. Stored state without it loads as 0, which switches consent off (N1).
    #[serde(default)]
    consent_version: u32,
    /// The retention record (plan, platform-log days) the consent was given under (F8). Stored state without it
    /// loads as `None`, which switches consent off when a retention record is present.
    #[serde(default)]
    consent_retention: Option<(String, u32)>,
    installation_id: String,
    generation: u64,
    next_key: u64,
    control: Option<Control>,
    queue: VecDeque<Queued>,
    sent_log: VecDeque<SentRecord>,
}

impl Persisted {
    fn fresh(purpose: &str, installation_id: String) -> Self {
        Self {
            schema: 1,
            purpose: purpose.to_owned(),
            enabled: false,
            consent_version: 0,
            consent_retention: None,
            installation_id,
            generation: 0,
            next_key: 1,
            control: None,
            queue: VecDeque::new(),
            sent_log: VecDeque::new(),
        }
    }

    /// Loads stored state. Anything missing, unparsable or inconsistent gives a fresh, switched-off state.
    pub fn load(json: Option<&str>, new_id: impl FnMut() -> String) -> Self {
        Self::load_for(&HEALTH_RULES, json, new_id)
    }

    pub fn load_for(rules: &Rules, json: Option<&str>, mut new_id: impl FnMut() -> String) -> Self {
        let parsed = json.and_then(|j| serde_json::from_str::<Self>(j).ok());
        match parsed {
            Some(mut p)
                if p.schema == 1
                    && p.purpose == rules.purpose
                    && is_installation_id(&p.installation_id) =>
            {
                let id = p.installation_id.clone();
                p.queue.retain(|q| {
                    (rules.validate_event)(&q.body).is_ok()
                        && body_id(&q.body).as_deref() == Some(id.as_str())
                });
                p.sent_log.truncate(SENT_LOG_CAP);
                p
            }
            _ => Self::fresh(rules.purpose, new_id()),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("persisted state serialises")
    }

    pub fn installation_id(&self) -> &str {
        &self.installation_id
    }
}

fn body_id(body: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()?
        .get("installation_id")?
        .as_str()
        .map(str::to_owned)
}

/// 128 random bits as 32 lowercase hex characters.
pub fn random_installation_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).expect("operating system random source");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantError {
    /// No retention check is recorded, so the switch is not shown and cannot be turned on.
    SwitchHidden,
    /// A delete request has not reached the server yet; consent cannot be given on the old id.
    DeletePending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordOutcome {
    Queued,
    Dropped(DroppedBecause),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DroppedBecause {
    NotConsented,
    Invalid(DropReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketKind {
    Event,
    Control(ControlKind),
}

/// One request the host should make. `body` is the exact byte string to POST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub seq: u64,
    pub generation: u64,
    pub kind: TicketKind,
    pub body: String,
    event_key: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendError {
    /// Offline, timeout or a server error: retry later with back-off.
    Network,
    /// The server refused this request (a 4xx): an event is dropped, a control request is retried and shown.
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinishOutcome {
    /// The response belongs to an older generation or ticket and changed nothing.
    Ignored,
    Sent,
    /// A failure; `retry_at_secs` is when the next attempt is allowed.
    Retry {
        retry_at_secs: u64,
    },
    /// An event the server refused was dropped.
    EventDropped,
    /// The delete request was answered: the installation id was rotated.
    DeleteDone,
    /// The delete request failed. The id is not rotated, nothing new is sent, and the player is told.
    DeleteFailed {
        retry_at_secs: u64,
    },
}

pub struct Measure {
    rules: Rules,
    st: Persisted,
    limits: Limits,
    retention: Option<RetentionCheck>,
    new_id: Box<dyn FnMut() -> String + Send>,
    seq: u64,
    in_flight: Option<u64>,
    attempts: u32,
    retry_at: u64,
    dirty: bool,
}

impl Measure {
    pub fn new(
        st: Persisted,
        limits: Limits,
        retention: Option<RetentionCheck>,
        new_id: Box<dyn FnMut() -> String + Send>,
    ) -> Self {
        Self::with_rules(HEALTH_RULES, st, limits, retention, new_id)
    }

    /// `st` must come from [`Persisted::load_for`] with the same rules.
    pub fn with_rules(
        rules: Rules,
        mut st: Persisted,
        limits: Limits,
        retention: Option<RetentionCheck>,
        new_id: Box<dyn FnMut() -> String + Send>,
    ) -> Self {
        // State of another purpose carries no consent here.
        if st.purpose != rules.purpose {
            st = Persisted::fresh(rules.purpose, random_installation_id());
        }
        let mut dirty = false;
        let retention_key = retention
            .as_ref()
            .map(|r| (r.plan.clone(), r.platform_log_days));
        let version_stale = st.consent_version != rules.consent_version;
        let retention_stale = retention_key.is_some() && st.consent_retention != retention_key;
        // A granted notice whose own version is missing or not the current one means the stored consent
        // cannot be trusted either: events must not flow without a matching notice on the server.
        let notice_stale = matches!(&st.control, Some(c) if c.kind == ControlKind::ConsentGranted
            && c.version != rules.consent_version);
        if st.enabled && (version_stale || retention_stale || notice_stale) {
            // A raised consent_version, or a retention record that differs from the one the consent was given
            // under, turns the purpose off until the player answers again (MEASURE-001). Missing stored
            // values count as different.
            st.enabled = false;
            st.generation += 1;
            st.queue.clear();
            // B3: a pending granted notice must not outlive the switch-off that just fired.
            if matches!(&st.control, Some(c) if c.kind == ControlKind::ConsentGranted) {
                st.control = None;
            }
            dirty = true;
        }
        // F2: a granted notice that was never sent must not go out under a newer consent_version than the
        // one the player accepted. Drop it; the player is asked again and a new notice is made on grant.
        if matches!(&st.control, Some(c) if c.kind == ControlKind::ConsentGranted
            && (c.version != rules.consent_version || retention_stale))
        {
            st.control = None;
            dirty = true;
        }
        Self {
            rules,
            st,
            limits,
            retention,
            new_id,
            seq: 0,
            in_flight: None,
            attempts: 0,
            retry_at: 0,
            dirty,
        }
    }

    /// The switch is shown only when a retention check is recorded.
    pub fn switch_visible(&self) -> bool {
        self.retention.is_some()
    }

    pub fn retention(&self) -> Option<&RetentionCheck> {
        self.retention.as_ref()
    }

    /// Whether events are accepted and may be sent: switched on, current consent version, retention recorded.
    pub fn is_on(&self) -> bool {
        self.st.enabled
            && self.st.consent_version == self.rules.consent_version
            && self.retention.is_some()
    }

    pub fn delete_pending(&self) -> bool {
        matches!(
            self.st.control,
            Some(Control {
                kind: ControlKind::Delete,
                ..
            })
        )
    }

    pub fn queued(&self) -> usize {
        self.st.queue.len()
    }

    pub fn installation_id(&self) -> &str {
        &self.st.installation_id
    }

    pub fn persisted(&self) -> &Persisted {
        &self.st
    }

    /// True once after any change the host must store.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// The local sent-log, newest last: exactly the bytes handed to the network.
    pub fn sent_log(&self) -> Vec<SentRecord> {
        self.st.sent_log.iter().cloned().collect()
    }

    pub fn grant(&mut self, now_secs: u64) -> Result<(), GrantError> {
        if self.retention.is_none() {
            return Err(GrantError::SwitchHidden);
        }
        if self.delete_pending() {
            return Err(GrantError::DeletePending);
        }
        self.st.enabled = true;
        self.st.consent_version = self.rules.consent_version;
        self.st.consent_retention = self
            .retention
            .as_ref()
            .map(|r| (r.plan.clone(), r.platform_log_days));
        self.st.generation += 1;
        self.st.control = Some(Control {
            kind: ControlKind::ConsentGranted,
            time_secs: now_secs,
            version: self.rules.consent_version,
        });
        self.reset_send_state();
        self.dirty = true;
        Ok(())
    }

    /// Switches the purpose off. The generation moves before anything else, queued sends are cancelled and
    /// in-flight ones lose their effect. With `delete` the server is asked to delete this id's rows; the id is
    /// rotated only after the server answered.
    pub fn revoke(&mut self, delete: bool, now_secs: u64) {
        let had_state =
            self.st.enabled || self.st.control.is_some() || !self.st.sent_log.is_empty();
        if !had_state && !delete {
            return;
        }
        self.st.generation += 1;
        self.st.enabled = false;
        self.st.queue.clear();
        let keep_delete = self.delete_pending();
        // A revoke notice carries the version the player had accepted (at least 1, so the body stays valid).
        let version = self.st.consent_version.max(1);
        let kind = if delete || keep_delete {
            ControlKind::Delete
        } else {
            ControlKind::ConsentRevoked
        };
        self.st.control = Some(Control {
            kind,
            time_secs: now_secs,
            version,
        });
        self.reset_send_state();
        self.dirty = true;
    }

    fn reset_send_state(&mut self) {
        self.in_flight = None;
        self.attempts = 0;
        self.retry_at = 0;
    }

    pub fn record(&mut self, event: &HealthEvent, now_secs: u64) -> RecordOutcome {
        self.record_with(now_secs, |time, id, version| {
            build_payload(event, time, id, version)
        })
    }

    /// Queues the body `build` makes from (time, installation id, consent version), if the purpose is on and
    /// the body passes this purpose's closed list.
    pub(crate) fn record_with(
        &mut self,
        now_secs: u64,
        build: impl FnOnce(&str, &str, u32) -> Result<String, DropReason>,
    ) -> RecordOutcome {
        if !self.is_on() {
            return RecordOutcome::Dropped(DroppedBecause::NotConsented);
        }
        let built = build(
            &utc_minute(now_secs),
            &self.st.installation_id,
            self.rules.consent_version,
        )
        .and_then(|body| (self.rules.validate_event)(&body).map(|()| body));
        let body = match built {
            Ok(b) => b,
            Err(e) => return RecordOutcome::Dropped(DroppedBecause::Invalid(e)),
        };
        self.expire(now_secs);
        while self.st.queue.len() >= self.limits.max_events {
            self.st.queue.pop_front();
        }
        let key = self.st.next_key;
        self.st.next_key += 1;
        self.st.queue.push_back(Queued {
            key,
            enqueued_secs: now_secs,
            body,
        });
        self.dirty = true;
        RecordOutcome::Queued
    }

    fn expire(&mut self, now_secs: u64) {
        let before = self.st.queue.len();
        let max_age = self.limits.max_age_secs;
        self.st
            .queue
            .retain(|q| now_secs.saturating_sub(q.enqueued_secs) <= max_age);
        if self.st.queue.len() != before {
            self.dirty = true;
        }
    }

    /// The next request that may be made now, or `None`. Sending is allowed only when the game phase allows it,
    /// the network is up, the back-off has passed and no other request is in flight.
    pub fn next_send(
        &mut self,
        phase: GamePhase,
        network_up: bool,
        now_secs: u64,
    ) -> Option<Ticket> {
        if self.in_flight.is_some()
            || !phase.allows_send()
            || !network_up
            || now_secs < self.retry_at
        {
            return None;
        }
        self.expire(now_secs);
        let (kind, body, event_key) = if let Some(c) = self.st.control.clone() {
            // B3: a granted notice is sent only while the purpose is really on; a revoke or delete notice
            // stays sendable. Missing retention record or a switched-off purpose means nothing is sent.
            if c.kind == ControlKind::ConsentGranted && !self.is_on() {
                return None;
            }
            let body = control_body(self.rules.purpose, &self.st.installation_id, &c);
            // The same closed-list check as the server applies; a failure here is a bug, so hold rather than send.
            (self.rules.validate_control)(&body).ok()?;
            (TicketKind::Control(c.kind), body, None)
        } else if self.is_on() {
            let q = self.st.queue.front()?;
            (self.rules.validate_event)(&q.body).ok()?;
            (TicketKind::Event, q.body.clone(), Some(q.key))
        } else {
            return None;
        };
        self.seq += 1;
        self.in_flight = Some(self.seq);
        let label = match kind {
            TicketKind::Event => "event",
            TicketKind::Control(ControlKind::ConsentGranted) => "consent_granted",
            TicketKind::Control(ControlKind::ConsentRevoked) => "consent_revoked",
            TicketKind::Control(ControlKind::Delete) => "delete",
        };
        self.st.sent_log.push_back(SentRecord {
            time: utc_minute(now_secs),
            kind: label.to_owned(),
            body: body.clone(),
        });
        while self.st.sent_log.len() > SENT_LOG_CAP {
            self.st.sent_log.pop_front();
        }
        self.dirty = true;
        Some(Ticket {
            seq: self.seq,
            generation: self.st.generation,
            kind,
            body,
            event_key,
        })
    }

    /// Reports the result of a request made for `ticket`.
    pub fn finish(
        &mut self,
        ticket: &Ticket,
        result: Result<(), SendError>,
        now_secs: u64,
    ) -> FinishOutcome {
        if ticket.generation != self.st.generation || self.in_flight != Some(ticket.seq) {
            return FinishOutcome::Ignored;
        }
        self.in_flight = None;
        match result {
            Ok(()) => {
                self.attempts = 0;
                self.retry_at = 0;
                self.dirty = true;
                match ticket.kind {
                    TicketKind::Event => {
                        self.st.queue.retain(|q| Some(q.key) != ticket.event_key);
                        FinishOutcome::Sent
                    }
                    TicketKind::Control(ControlKind::Delete) => {
                        self.st.control = None;
                        self.st.installation_id = (self.new_id)();
                        FinishOutcome::DeleteDone
                    }
                    TicketKind::Control(_) => {
                        self.st.control = None;
                        FinishOutcome::Sent
                    }
                }
            }
            Err(SendError::Rejected) if ticket.kind == TicketKind::Event => {
                self.st.queue.retain(|q| Some(q.key) != ticket.event_key);
                self.dirty = true;
                FinishOutcome::EventDropped
            }
            Err(_) => {
                self.attempts = self.attempts.saturating_add(1);
                let wait = BACKOFF_BASE_SECS
                    .saturating_mul(1u64 << (self.attempts - 1).min(10))
                    .min(BACKOFF_CAP_SECS);
                self.retry_at = now_secs + wait;
                if ticket.kind == TicketKind::Control(ControlKind::Delete) {
                    FinishOutcome::DeleteFailed {
                        retry_at_secs: self.retry_at,
                    }
                } else {
                    FinishOutcome::Retry {
                        retry_at_secs: self.retry_at,
                    }
                }
            }
        }
    }
}

fn control_body(purpose: &str, id: &str, c: &Control) -> String {
    match c.kind {
        ControlKind::ConsentGranted | ControlKind::ConsentRevoked => serde_json::json!({
            "kind": "consent",
            "installation_id": id,
            "purpose": purpose,
            "state": if c.kind == ControlKind::ConsentGranted { "granted" } else { "revoked" },
            // A saved revoke never carries version 0: the body must stay valid (N2).
            "consent_version": if c.kind == ControlKind::ConsentGranted { c.version } else { c.version.max(1) },
            "time": utc_minute(c.time_secs),
        })
        .to_string(),
        ControlKind::Delete => {
            serde_json::json!({ "kind": "delete", "installation_id": id, "purpose": purpose })
                .to_string()
        }
    }
}

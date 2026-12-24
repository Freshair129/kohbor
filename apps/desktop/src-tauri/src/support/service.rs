//! Sending, the queue and "My tickets" (B1-API.md, ticket design sections 3 and 4).
//!
//! Nothing leaves this PC without the user's "Agree and send" for that ticket, nothing is sent or read during a
//! draft, pre-game or match, and local ticket data goes with the account session.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::{json, Value};

use super::diagnostics::Diagnostics;
use super::payload::{self, Image, Item, CONSENT_VERSION};
use super::report;
use super::store::{Cache, Store, Summary};
use crate::util::lock;

const MAX_QUEUE: usize = 5;
const MAX_TRIES: u32 = 5;
const FETCH_EVERY_SECS: u64 = 60;
const LIMIT_WAIT_SECS: u64 = 3600;
/// The `{error}` codes of B1-API.md. Anything else is treated as "the server did not answer".
const ERROR_CODES: [&str; 7] = [
    "not_invited",
    "bad_request",
    "not_found",
    "conflict",
    "too_late",
    "size",
    "deleted",
];

pub(crate) struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after: Option<u64>,
}

/// The signed-in account, as much as this module needs.
/// Why the account side did not call, or got no answer.
pub(crate) enum CallError {
    /// No session, or the session belongs to another account.
    SignedOut,
    Unavailable,
}

pub(crate) trait Account: Send + Sync {
    fn user_id(&self) -> Option<String>;
    fn has_stored_session(&self) -> bool;
    /// Calls `support-ticket` for `user` and no other account.
    fn call(&self, user: &str, body: &[u8]) -> Result<Reply, CallError>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gate {
    Clear,
    InMatch,
    /// The game phase is not known: only the user's "I am not in a match" allows a request.
    Unknown,
}

enum Failure {
    /// Offline, a server fault or an answer this app does not understand.
    Transient,
    SignIn,
    Limit(u64),
    Refused(&'static str),
}

impl Failure {
    fn code(&self) -> &'static str {
        match self {
            Self::Transient => "offline",
            Self::SignIn => "signin",
            Self::Limit(_) => "limit",
            Self::Refused(code) => code,
        }
    }
}

#[derive(Deserialize)]
struct Created {
    ticket_no: String,
}

#[derive(Deserialize, serde::Serialize)]
struct Message {
    author: String,
    body: String,
    at: Option<String>,
}

#[derive(Deserialize)]
struct Detail {
    ticket: Value,
    messages: Vec<Message>,
}

fn valid_ticket_no(value: &str) -> bool {
    value.strip_prefix("KBT-").is_some_and(|digits| {
        (4..=19).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
    })
}

fn valid_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn error(code: &str) -> Value {
    json!({ "status": "error", "code": code })
}

/// Why a ticket in delivery must not get another request.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// "Cancel sending".
    Cancel,
    /// The user deleted the ticket.
    Delete,
}

pub(crate) struct Tickets {
    store: Store,
    account: Arc<dyn Account>,
    gate: Box<dyn Fn() -> Gate + Send + Sync>,
    clock: Box<dyn Fn() -> u64 + Send + Sync>,
    /// One sender at a time, so the worker and a click never send the same ticket twice.
    sending: Mutex<()>,
    /// Set without waiting for `sending`; read under `files` before every request and write.
    stops: Mutex<HashMap<String, Stop>>,
    /// Guards the files, so a write never lands after a sign-out removed them.
    files: Mutex<()>,
    reviewed: Mutex<Option<Item>>,
    /// Account and time of the last list request, and how it went.
    fetched: Mutex<Option<(String, u64, Option<&'static str>)>>,
    start_fetch_done: std::sync::atomic::AtomicBool,
}

impl Tickets {
    pub(crate) fn new(
        store: Store,
        account: Arc<dyn Account>,
        gate: Box<dyn Fn() -> Gate + Send + Sync>,
        clock: Box<dyn Fn() -> u64 + Send + Sync>,
    ) -> Self {
        Self {
            store,
            account,
            gate,
            clock,
            sending: Mutex::new(()),
            stops: Mutex::new(HashMap::new()),
            files: Mutex::new(()),
            reviewed: Mutex::new(None),
            fetched: Mutex::new(None),
            start_fetch_done: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Sign-out: the queue, its images, the cached list and the reviewed ticket go.
    pub(crate) fn purge(&self) {
        let _files = lock(&self.files);
        self.store.purge();
        *lock(&self.reviewed) = None;
        *lock(&self.fetched) = None;
    }

    /// The current account, after removing what belongs to anyone else. An account id that is merely not
    /// loaded yet (offline at start) removes nothing.
    fn reconcile(&self) -> Option<String> {
        match self.account.user_id() {
            Some(user) => {
                let _files = lock(&self.files);
                self.store.keep_only(&user);
                let mut reviewed = lock(&self.reviewed);
                if reviewed.as_ref().is_some_and(|item| item.account != user) {
                    *reviewed = None;
                }
                Some(user)
            }
            None => {
                if !self.account.has_stored_session() {
                    self.purge();
                }
                None
            }
        }
    }

    fn allowed(&self, confirmed: bool) -> bool {
        match (self.gate)() {
            Gate::Clear => true,
            Gate::Unknown => confirmed,
            Gate::InMatch => false,
        }
    }

    fn call(&self, user: &str, body: &[u8]) -> Result<Value, Failure> {
        let reply = self.account.call(user, body).map_err(|error| match error {
            CallError::SignedOut => Failure::SignIn,
            CallError::Unavailable => Failure::Transient,
        })?;
        let body: Option<Value> = serde_json::from_slice(&reply.body).ok();
        match reply.status {
            200..=299 => body.ok_or(Failure::Transient),
            401 => Err(Failure::SignIn),
            429 => Err(Failure::Limit(reply.retry_after.unwrap_or(LIMIT_WAIT_SECS))),
            413 => Err(Failure::Refused("size")),
            // A function that is not deployed also answers 404, but without one of these codes.
            _ => Err(body
                .as_ref()
                .and_then(|body| body.get("error"))
                .and_then(Value::as_str)
                .and_then(|found| ERROR_CODES.iter().find(|code| **code == found))
                .map_or(Failure::Transient, |code| Failure::Refused(code))),
        }
    }

    /// Builds the ticket for the review screen and keeps it, unsent, in memory.
    pub(crate) fn review(
        &self,
        draft: &report::Draft,
        images: Vec<Image>,
        diagnostics: impl FnOnce() -> Diagnostics,
    ) -> Value {
        let Some(user) = self.reconcile() else {
            return error("signin");
        };
        match payload::prepare(
            draft,
            images,
            env!("CARGO_PKG_VERSION"),
            user,
            (self.clock)(),
            diagnostics,
        ) {
            Ok(item) => {
                let review = item.review();
                *lock(&self.reviewed) = Some(item);
                json!({ "status": "ok", "review": review })
            }
            Err(code) => error(code),
        }
    }

    /// Writes the item unless its account is no longer the signed-in one or it was cancelled or deleted.
    fn save(&self, item: &Item) -> Result<(), &'static str> {
        let _files = lock(&self.files);
        if self.stopped(&item.report_ref).is_some() {
            return Err("not_found");
        }
        if self.account.user_id().as_deref() != Some(item.account.as_str()) {
            return Err("signin");
        }
        self.store.save(item)
    }

    fn stopped(&self, report_ref: &str) -> Option<Stop> {
        lock(&self.stops).get(report_ref).copied()
    }

    /// Stops and removes a queued ticket. The caller holds `files`; `sending` is not needed.
    fn drop_queued(&self, report_ref: &str, why: Stop) {
        lock(&self.stops).insert(report_ref.to_owned(), why);
        self.store.remove(report_ref);
    }

    /// "Agree and send" for the ticket the review screen shows.
    pub(crate) fn send(&self, report_ref: &str, confirmed: bool) -> Value {
        let _sending = lock(&self.sending);
        let Some(user) = self.reconcile() else {
            return error("signin");
        };
        let Some(item) = lock(&self.reviewed)
            .clone()
            .filter(|item| item.report_ref == report_ref && item.account == user)
        else {
            return error("review_again");
        };
        if (self.gate)() == Gate::Unknown && !confirmed {
            return json!({ "status": "confirm_needed" });
        }
        let queue = self.store.queue();
        if queue.len() >= MAX_QUEUE && queue.iter().all(|queued| queued.report_ref != report_ref) {
            return error("queue_full");
        }
        // A new "Agree and send": an earlier cancel of the same reference no longer applies.
        lock(&self.stops).remove(report_ref);
        // Kept on disk before the first request, so a timeout or a closed app loses nothing.
        if let Err(code) = self.save(&item) {
            return error(code);
        }
        *lock(&self.reviewed) = None;
        self.deliver(item, confirmed)
    }

    /// "Send now" on a queued ticket.
    pub(crate) fn queue_send(&self, report_ref: &str, confirmed: bool) -> Value {
        let _sending = lock(&self.sending);
        let Some(user) = self.reconcile() else {
            return error("signin");
        };
        let Some(mut item) = self
            .store
            .item(report_ref)
            .filter(|item| item.account == user)
        else {
            return error("not_found");
        };
        if (self.gate)() == Gate::Unknown && !confirmed {
            return json!({ "status": "confirm_needed" });
        }
        item.tries = 0;
        item.not_before = 0;
        item.hold = None;
        self.deliver(item, confirmed)
    }

    /// Sends what is left of one queued ticket: the ticket, then its images. The caller holds `sending`.
    fn deliver(&self, mut item: Item, confirmed: bool) -> Value {
        if item.consent_version != CONSENT_VERSION {
            return json!({ "status": "refused", "code": "consent_changed", "ticket_no": item.ticket_no });
        }
        loop {
            let done = item.ticket_no.is_some() && item.images_sent >= item.images.len();
            if done {
                break;
            }
            if !self.allowed(confirmed) {
                let _ = self.save(&item);
                return json!({ "status": "queued", "reason": "in_match", "ticket_no": item.ticket_no });
            }
            // Marked and written before the request, so a cancel during it knows the server may have it.
            item.attempted = true;
            if let Err(code) = self.save(&item) {
                return self.stopped_outcome(&item).unwrap_or_else(|| error(code));
            }
            let creating = item.ticket_no.is_none();
            let result = match &item.ticket_no {
                None => self
                    .call(&item.account, item.request.as_bytes())
                    .and_then(|value| {
                        serde_json::from_value::<Created>(value)
                            .ok()
                            .filter(|created| valid_ticket_no(&created.ticket_no))
                            .map(|created| item.ticket_no = Some(created.ticket_no))
                            .ok_or(Failure::Transient)
                    }),
                Some(ticket_no) => item
                    .attach_request(ticket_no, item.images_sent)
                    .ok_or(Failure::Refused("bad_request"))
                    .and_then(|request| self.call(&item.account, request.as_bytes()))
                    .map(|_| item.images_sent += 1),
            };
            // Cancelled or deleted while the request was under way: nothing more is sent.
            if let Some(outcome) = self.stopped_outcome(&item) {
                if creating && self.stopped(&item.report_ref) == Some(Stop::Cancel) {
                    if let Some(ticket_no) = &item.ticket_no {
                        let _files = lock(&self.files);
                        self.remember(&item, ticket_no);
                    }
                }
                return outcome;
            }
            match result {
                Ok(()) => {
                    let _ = self.save(&item);
                }
                // The user deleted this ticket, here or on another PC: the queued copy goes too.
                Err(Failure::Refused("deleted")) => {
                    let _files = lock(&self.files);
                    self.store.remove(&item.report_ref);
                    return json!({ "status": "refused", "code": "deleted", "ticket_no": null });
                }
                Err(failure) => return self.failed(item, &failure),
            }
        }
        let ticket_no = item.ticket_no.clone().unwrap_or_default();
        let _files = lock(&self.files);
        self.store.remove(&item.report_ref);
        self.remember(&item, &ticket_no);
        json!({ "status": "sent", "ticket_no": ticket_no })
    }

    fn stopped_outcome(&self, item: &Item) -> Option<Value> {
        self.stopped(&item.report_ref)
            .map(|_| json!({ "status": "cancelled", "ticket_no": item.ticket_no }))
    }

    fn failed(&self, mut item: Item, failure: &Failure) -> Value {
        let now = (self.clock)();
        let outcome = if let Failure::Refused(code) = failure {
            // These answers say the server stored nothing.
            if item.ticket_no.is_none() && matches!(*code, "not_invited" | "bad_request" | "size") {
                item.attempted = false;
            }
            item.hold = Some((*code).to_owned());
            json!({ "status": "refused", "code": code, "ticket_no": item.ticket_no })
        } else {
            item.tries = item.tries.saturating_add(1);
            let wait = match failure {
                Failure::Limit(seconds) => *seconds,
                _ => 60_u64 << (item.tries - 1).min(5),
            };
            item.not_before = now.saturating_add(wait);
            let reason = if item.tries >= MAX_TRIES {
                "needs_user"
            } else {
                "retry"
            };
            json!({ "status": "queued", "reason": reason, "code": failure.code(), "ticket_no": item.ticket_no })
        };
        match self.save(&item) {
            Ok(()) => outcome,
            Err(code) => error(code),
        }
    }

    /// Adds a ticket just sent to the cached list, so it is known before the list is read again.
    fn remember(&self, item: &Item, ticket_no: &str) {
        if self.account.user_id().as_deref() != Some(item.account.as_str()) {
            return;
        }
        let mut cache = self
            .store
            .cache()
            .filter(|cache| cache.account == item.account)
            .unwrap_or_else(|| Cache {
                account: item.account.clone(),
                fetched_at: None,
                tickets: Vec::new(),
            });
        let ticket = item.ticket();
        let text = |name: &str| {
            ticket
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned()
        };
        cache.tickets.retain(|known| known.ticket_no != ticket_no);
        cache.tickets.insert(
            0,
            Summary {
                ticket_no: ticket_no.to_owned(),
                report_ref: Some(item.report_ref.clone()),
                kind: text("type"),
                area: text("area"),
                title: text("title"),
                status: "new".to_owned(),
                close_reason: None,
                fixed_in: None,
                image_count: u32::try_from(item.images_sent).ok(),
                unread: false,
                created_at: None,
                updated_at: None,
            },
        );
        let _ = self.store.save_cache(&cache);
    }

    pub(crate) fn queue_view(&self) -> Value {
        let Some(user) = self.reconcile() else {
            return json!({ "items": [] });
        };
        let items: Vec<Value> = self
            .store
            .queue()
            .into_iter()
            .filter(|item| item.account == user)
            .map(|item| {
                let state = if item.consent_version != CONSENT_VERSION {
                    "consent_changed"
                } else if item.hold.is_some() {
                    "refused"
                } else if item.tries >= MAX_TRIES {
                    "needs_user"
                } else if item.tries > 0 {
                    "retry"
                } else {
                    "waiting"
                };
                let ticket = item.ticket();
                json!({
                    "report_ref": item.report_ref,
                    "title": ticket.get("title"),
                    "images": item.images.len(),
                    "images_sent": item.images_sent,
                    "ticket_no": item.ticket_no,
                    "state": state,
                    "code": item.hold,
                    "text": item.text,
                })
            })
            .collect();
        json!({ "items": items })
    }

    /// Removes a queued ticket from this PC and stops its delivery before the next request, without waiting
    /// for a request under way. `reached` says whether the server has it: `yes`, `maybe` or `no`.
    pub(crate) fn cancel(&self, report_ref: &str) -> Value {
        let Some(user) = self.reconcile() else {
            return error("signin");
        };
        let _files = lock(&self.files);
        let Some(item) = self
            .store
            .item(report_ref)
            .filter(|item| item.account == user)
        else {
            return error("not_found");
        };
        self.drop_queued(report_ref, Stop::Cancel);
        let reached = match &item.ticket_no {
            Some(ticket_no) => {
                self.remember(&item, ticket_no);
                "yes"
            }
            None if item.attempted => "maybe",
            None => "no",
        };
        json!({ "status": "ok", "reached": reached, "ticket_no": item.ticket_no })
    }

    /// Removes the queued copy of a deleted ticket, matched by its number or its report reference.
    fn forget_queued(&self, user: &str, ticket_no: &str) {
        let _files = lock(&self.files);
        let known_ref = self.cache_for(user).and_then(|cache| {
            cache
                .tickets
                .into_iter()
                .find(|ticket| ticket.ticket_no == ticket_no)
                .and_then(|ticket| ticket.report_ref)
        });
        for item in self.store.queue() {
            if item.account == user
                && (item.ticket_no.as_deref() == Some(ticket_no)
                    || known_ref.as_ref() == Some(&item.report_ref))
            {
                self.drop_queued(&item.report_ref, Stop::Delete);
            }
        }
        let mut reviewed = lock(&self.reviewed);
        if reviewed
            .as_ref()
            .is_some_and(|item| known_ref.as_ref() == Some(&item.report_ref))
        {
            *reviewed = None;
        }
    }

    fn cache_for(&self, user: &str) -> Option<Cache> {
        self.store.cache().filter(|cache| cache.account == user)
    }

    /// Reads the list from the server, at most once a minute.
    fn fetch(&self, user: &str) -> Option<&'static str> {
        let now = (self.clock)();
        // Not held across the request: a sign-out takes this lock while the request waits for the account.
        {
            let mut fetched = lock(&self.fetched);
            if let Some((account, at, code)) = fetched.as_ref() {
                if account == user && now.saturating_sub(*at) < FETCH_EVERY_SECS {
                    return *code;
                }
            }
            *fetched = Some((user.to_owned(), now, None));
        }
        let result = self
            .call(user, br#"{"action":"list"}"#)
            .and_then(|mut value| {
                serde_json::from_value::<Vec<Summary>>(value["tickets"].take())
                    .map_err(|_| Failure::Transient)
            });
        let code = match result {
            Ok(tickets) => {
                let _files = lock(&self.files);
                if self.account.user_id().as_deref() == Some(user) {
                    let _ = self.store.save_cache(&Cache {
                        account: user.to_owned(),
                        fetched_at: Some(now),
                        tickets,
                    });
                }
                None
            }
            Err(failure) => Some(failure.code()),
        };
        if self.account.user_id().as_deref() == Some(user) {
            *lock(&self.fetched) = Some((user.to_owned(), now, code));
        }
        code
    }

    /// "My tickets". `refresh` asks the server; without it only the cached list is read. `tickets` is null
    /// when the list was never read: unknown, not empty.
    pub(crate) fn list(&self, refresh: bool) -> Value {
        let Some(user) = self.reconcile() else {
            return json!({ "signed_in": false, "tickets": null, "unread": false, "code": null });
        };
        let code = match (refresh, (self.gate)()) {
            (false, _) => None,
            (true, Gate::InMatch) => Some("in_match"),
            (true, _) => self.fetch(&user),
        };
        let cache = self.cache_for(&user);
        let unread = cache
            .as_ref()
            .is_some_and(|cache| cache.tickets.iter().any(|ticket| ticket.unread));
        json!({
            "signed_in": true,
            "fetched_at": cache.as_ref().and_then(|cache| cache.fetched_at),
            "tickets": cache.map(|cache| cache.tickets),
            "unread": unread,
            "code": code,
        })
    }

    fn change_cache(&self, user: &str, change: impl FnOnce(&mut Vec<Summary>)) {
        let _files = lock(&self.files);
        if self.account.user_id().as_deref() != Some(user) {
            return;
        }
        if let Some(mut cache) = self.cache_for(user) {
            change(&mut cache.tickets);
            let _ = self.store.save_cache(&cache);
        }
    }

    /// Opens one ticket, which marks its replies as read on the server.
    pub(crate) fn get(&self, ticket_no: &str) -> Value {
        let Some(user) = self.reconcile() else {
            return error("signin");
        };
        if (self.gate)() == Gate::InMatch {
            return error("in_match");
        }
        if !valid_ticket_no(ticket_no) {
            return error("not_found");
        }
        let body = json!({ "action": "get", "ticket_no": ticket_no }).to_string();
        let detail = self.call(&user, body.as_bytes()).and_then(|value| {
            serde_json::from_value::<Detail>(value).map_err(|_| Failure::Transient)
        });
        match detail {
            Ok(detail) => {
                self.change_cache(&user, |tickets| {
                    for ticket in tickets.iter_mut().filter(|t| t.ticket_no == ticket_no) {
                        ticket.unread = false;
                    }
                });
                json!({ "status": "ok", "ticket": detail.ticket, "messages": detail.messages })
            }
            Err(failure) => error(failure.code()),
        }
    }

    /// A request that changes one ticket: nothing is queued, the text stays in the form when it fails.
    fn change(&self, ticket_no: &str, confirmed: bool, body: Value) -> Value {
        let Some(user) = self.reconcile() else {
            return error("signin");
        };
        match (self.gate)() {
            Gate::InMatch => return error("in_match"),
            Gate::Unknown if !confirmed => return json!({ "status": "confirm_needed" }),
            _ => {}
        }
        if !valid_ticket_no(ticket_no) {
            return error("not_found");
        }
        match self.call(&user, body.to_string().as_bytes()) {
            Ok(_) => json!({ "status": "ok" }),
            Err(failure) => error(failure.code()),
        }
    }

    /// `message_ref` stays the same while the same reply is tried again, so it arrives once.
    pub(crate) fn reply(
        &self,
        ticket_no: &str,
        message_ref: &str,
        text: &str,
        reopen: bool,
        confirmed: bool,
    ) -> Value {
        let text = report::clean(text);
        if !valid_uuid(message_ref) || !(1..=4000).contains(&text.chars().count()) {
            return error("form");
        }
        let action = if reopen { "reopen" } else { "reply" };
        let body = json!({ "action": action, "ticket_no": ticket_no, "message_ref": message_ref, "body": text });
        self.change(ticket_no, confirmed, body)
    }

    pub(crate) fn delete(&self, ticket_no: &str, confirmed: bool) -> Value {
        let body = json!({ "action": "delete", "ticket_no": ticket_no });
        let outcome = self.change(ticket_no, confirmed, body);
        if outcome["status"] == "ok" || outcome["code"] == "not_found" {
            if let Some(user) = self.account.user_id() {
                // Before the cached line goes: it carries the report reference.
                self.forget_queued(&user, ticket_no);
                self.change_cache(&user, |tickets| {
                    tickets.retain(|ticket| ticket.ticket_no != ticket_no);
                });
            }
        }
        outcome
    }

    /// One worker round: queued tickets when no match is running, and once per start the list when a ticket
    /// is known to be open. Nothing happens while the game phase is a match or unknown.
    pub(crate) fn tick(&self) {
        let Some(user) = self.reconcile() else {
            return;
        };
        if (self.gate)() != Gate::Clear {
            return;
        }
        // Before the queue is sent: only a ticket already known at start asks for the list.
        if !self
            .start_fetch_done
            .swap(true, std::sync::atomic::Ordering::AcqRel)
            && self
                .cache_for(&user)
                .is_some_and(|cache| cache.tickets.iter().any(|t| t.status != "closed"))
        {
            self.fetch(&user);
        }
        let now = (self.clock)();
        for queued in self.store.queue() {
            let due = queued.account == user
                && queued.consent_version == CONSENT_VERSION
                && queued.hold.is_none()
                && queued.tries < MAX_TRIES
                && queued.not_before <= now;
            if !due {
                continue;
            }
            let _sending = lock(&self.sending);
            // Read again: a click may have sent or cancelled it meanwhile.
            let Some(item) = self.store.item(&queued.report_ref) else {
                continue;
            };
            if self.deliver(item, false)["status"] == "queued" {
                break;
            }
        }
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;

//! Synthetic checks with a fake account: no network, no Windows game.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};

use super::*;

const PNG: &str = "iVBORw0KGgo=";
const MESSAGE_REF: &str = "3f2b0c1e-9a4d-4c7b-8e2a-1b6d5f0a9c33";

#[derive(Default)]
struct Fake {
    user: Mutex<Option<String>>,
    stored: Mutex<bool>,
    calls: Mutex<Vec<(String, String)>>,
    replies: Mutex<VecDeque<(u16, String)>>,
    /// Holds the next request open: it reports that it started, then waits.
    hold: Mutex<Option<(Sender<()>, Receiver<()>)>>,
}

impl Account for Fake {
    fn user_id(&self) -> Option<String> {
        lock(&self.user).clone()
    }
    fn has_stored_session(&self) -> bool {
        *lock(&self.stored)
    }
    fn call(&self, user: &str, body: &[u8]) -> Result<Reply, FunctionError> {
        lock(&self.calls).push((user.to_owned(), String::from_utf8(body.to_vec()).unwrap()));
        let hold = lock(&self.hold).take();
        if let Some((started, release)) = hold {
            started.send(()).unwrap();
            release.recv().unwrap();
        }
        let (status, body) = lock(&self.replies)
            .pop_front()
            .ok_or(FunctionError::Unavailable)?;
        Ok(Reply {
            status,
            body: body.into_bytes(),
            retry_after: None,
        })
    }
}

impl Fake {
    fn answer(&self, status: u16, body: &str) {
        lock(&self.replies).push_back((status, body.to_owned()));
    }
    fn created(&self) {
        self.answer(200, r#"{"ticket_no":"KBT-0042","created":true}"#);
    }
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.calls))
            .into_iter()
            .map(|(_, body)| body)
            .collect()
    }
}

struct Setup {
    tickets: Arc<Tickets>,
    fake: Arc<Fake>,
    gate: Arc<Mutex<Gate>>,
    now: Arc<AtomicU64>,
    dir: std::path::PathBuf,
}

fn setup() -> Setup {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "kohbor-tickets-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let fake = Arc::new(Fake::default());
    *lock(&fake.user) = Some("a".to_owned());
    *lock(&fake.stored) = true;
    let gate = Arc::new(Mutex::new(Gate::Clear));
    let now = Arc::new(AtomicU64::new(1_000));
    let (gate_read, now_read) = (gate.clone(), now.clone());
    let tickets = Arc::new(Tickets::new(
        Store::new(&dir),
        fake.clone(),
        Box::new(move || *lock(&gate_read)),
        Box::new(move || now_read.load(Ordering::Relaxed)),
    ));
    Setup {
        tickets,
        fake,
        gate,
        now,
        dir,
    }
}

fn draft() -> report::Draft {
    report::Draft {
        kind: "bug".into(),
        area: "audio".into(),
        title: "No alert".into(),
        body: "The alert did not play.".into(),
        locale: "en".into(),
        include_diagnostics: false,
        report_ref: None,
    }
}

fn png() -> Image {
    Image {
        mime: "image/png".into(),
        data_base64: PNG.into(),
    }
}

fn reviewed(setup: &Setup, images: Vec<Image>) -> Value {
    let outcome = setup
        .tickets
        .review(&draft(), images, || panic!("not ticked"));
    assert_eq!(outcome["status"], "ok", "{outcome}");
    outcome["review"].clone()
}

fn reference(review: &Value) -> String {
    review["report_ref"].as_str().unwrap().to_owned()
}

fn queued(setup: &Setup) -> usize {
    setup.tickets.queue_view()["items"]
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn nothing_is_sent_by_a_review_and_the_sent_bytes_are_the_reviewed_fields() {
    let s = setup();
    let review = reviewed(&s, vec![png()]);
    s.tickets.tick();
    assert!(s.fake.take().is_empty());
    s.fake.created();
    s.fake.answer(200, r#"{"ok":true}"#);
    let outcome = s.tickets.send(&reference(&review), false);
    assert_eq!(outcome["status"], "sent");
    assert_eq!(outcome["ticket_no"], "KBT-0042");
    let calls = s.fake.take();
    assert_eq!(calls.len(), 2);
    let create: Value = serde_json::from_str(&calls[0]).unwrap();
    assert_eq!(create["ticket"], review["ticket"]);
    assert!(create.get("diagnostics").is_none());
    let keys: Vec<_> = create["ticket"].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "app_version",
            "area",
            "body",
            "consent_version",
            "locale",
            "report_ref",
            "title",
            "type"
        ]
    );
    let attach: Value = serde_json::from_str(&calls[1]).unwrap();
    assert_eq!(attach["position"], 1);
    assert_eq!(attach["data_base64"], PNG);
    assert_eq!(queued(&s), 0);
    assert_eq!(s.tickets.list(false)["tickets"][0]["ticket_no"], "KBT-0042");
    // Consent is per ticket: the same review cannot be sent twice.
    assert_eq!(
        s.tickets.send(&reference(&review), false)["code"],
        "review_again"
    );
}

#[test]
fn a_match_queues_and_the_worker_sends_after_it() {
    let s = setup();
    *lock(&s.gate) = Gate::InMatch;
    let review = reviewed(&s, Vec::new());
    let outcome = s.tickets.send(&reference(&review), true);
    assert_eq!(outcome["reason"], "in_match");
    s.tickets.tick();
    assert_eq!(s.tickets.get("KBT-0001")["code"], "in_match");
    assert_eq!(s.tickets.list(true)["code"], "in_match");
    assert_eq!(s.tickets.delete("KBT-0001", true)["code"], "in_match");
    assert!(s.fake.take().is_empty());
    *lock(&s.gate) = Gate::Clear;
    s.fake.created();
    s.tickets.tick();
    assert_eq!(s.fake.take().len(), 1);
    assert_eq!(queued(&s), 0);
}

#[test]
fn an_unknown_phase_needs_the_users_word_and_is_never_sent_by_the_worker() {
    let s = setup();
    *lock(&s.gate) = Gate::Unknown;
    let report_ref = reference(&reviewed(&s, Vec::new()));
    assert_eq!(
        s.tickets.send(&report_ref, false)["status"],
        "confirm_needed"
    );
    assert_eq!(queued(&s), 0);
    assert_eq!(s.tickets.send(&report_ref, true)["reason"], "retry");
    assert_eq!(s.fake.take().len(), 1);
    s.now.store(100_000, Ordering::Relaxed);
    s.tickets.tick();
    assert!(s.fake.take().is_empty());
    assert_eq!(
        s.tickets.queue_send(&report_ref, false)["status"],
        "confirm_needed"
    );
    s.fake.created();
    assert_eq!(s.tickets.queue_send(&report_ref, true)["status"], "sent");
}

#[test]
fn retries_back_off_stop_after_five_and_keep_the_same_request() {
    let s = setup();
    let report_ref = reference(&reviewed(&s, Vec::new()));
    s.tickets.send(&report_ref, false);
    s.tickets.tick();
    assert_eq!(s.fake.take().len(), 1, "waits before trying again");
    for round in 1..=4 {
        s.now.store(100_000 * round, Ordering::Relaxed);
        s.tickets.tick();
    }
    let calls = s.fake.take();
    assert_eq!(calls.len(), 4);
    assert!(calls.windows(2).all(|pair| pair[0] == pair[1]));
    s.now.store(10_000_000, Ordering::Relaxed);
    s.tickets.tick();
    assert!(s.fake.take().is_empty());
    assert_eq!(s.tickets.queue_view()["items"][0]["state"], "needs_user");
}

#[test]
fn a_refusal_is_held_and_an_unknown_404_is_retried() {
    let s = setup();
    let report_ref = reference(&reviewed(&s, Vec::new()));
    s.fake.answer(403, r#"{"error":"not_invited"}"#);
    assert_eq!(s.tickets.send(&report_ref, false)["code"], "not_invited");
    s.now.store(100_000, Ordering::Relaxed);
    s.tickets.tick();
    assert_eq!(s.fake.take().len(), 1);
    s.fake
        .answer(404, r#"{"code":"NOT_FOUND","message":"no function"}"#);
    assert_eq!(s.tickets.queue_send(&report_ref, false)["reason"], "retry");
}

#[test]
fn a_failed_image_keeps_the_ticket_number_and_only_resends_the_image() {
    let s = setup();
    let report_ref = reference(&reviewed(&s, vec![png()]));
    s.fake.created();
    let outcome = s.tickets.send(&report_ref, false);
    assert_eq!(outcome["status"], "queued");
    assert_eq!(outcome["ticket_no"], "KBT-0042");
    s.fake.take();
    s.fake.answer(200, r#"{"ok":true}"#);
    assert_eq!(s.tickets.queue_send(&report_ref, false)["status"], "sent");
    let calls = s.fake.take();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains("\"attach\""));
}

#[test]
fn the_queue_holds_five_and_cancel_removes_one() {
    let s = setup();
    *lock(&s.gate) = Gate::InMatch;
    let mut first = String::new();
    for index in 0..MAX_QUEUE {
        let report_ref = reference(&reviewed(&s, Vec::new()));
        s.tickets.send(&report_ref, false);
        if index == 0 {
            first = report_ref;
        }
    }
    let extra = reference(&reviewed(&s, Vec::new()));
    assert_eq!(s.tickets.send(&extra, false)["code"], "queue_full");
    s.tickets.cancel(&first);
    assert_eq!(queued(&s), MAX_QUEUE - 1);
}

#[test]
fn sign_out_or_another_account_removes_local_data_but_a_slow_start_does_not() {
    let s = setup();
    *lock(&s.gate) = Gate::InMatch;
    let report_ref = reference(&reviewed(&s, vec![png()]));
    s.tickets.send(&report_ref, false);
    // Offline at start: no account id yet, the sign-in is still stored.
    *lock(&s.fake.user) = None;
    s.tickets.tick();
    *lock(&s.fake.user) = Some("a".to_owned());
    assert_eq!(queued(&s), 1);
    *lock(&s.fake.user) = Some("b".to_owned());
    assert_eq!(queued(&s), 0);
    *lock(&s.fake.user) = Some("a".to_owned());
    assert_eq!(queued(&s), 0, "removed, not hidden");

    let report_ref = reference(&reviewed(&s, Vec::new()));
    s.tickets.send(&report_ref, false);
    s.tickets.purge();
    assert!(!s.dir.join("support").exists());

    let report_ref = reference(&reviewed(&s, Vec::new()));
    s.tickets.send(&report_ref, false);
    *lock(&s.fake.user) = None;
    *lock(&s.fake.stored) = false;
    s.tickets.tick();
    assert!(!s.dir.join("support").exists());
}

#[test]
fn a_consent_version_change_stops_a_queued_send() {
    let s = setup();
    *lock(&s.gate) = Gate::InMatch;
    let report_ref = reference(&reviewed(&s, Vec::new()));
    s.tickets.send(&report_ref, false);
    let mut item = s.tickets.store.item(&report_ref).unwrap();
    item.consent_version += 1;
    s.tickets.store.save(&item).unwrap();
    *lock(&s.gate) = Gate::Clear;
    s.tickets.tick();
    assert_eq!(
        s.tickets.queue_send(&report_ref, true)["code"],
        "consent_changed"
    );
    assert!(s.fake.take().is_empty());
}

#[test]
fn the_list_is_read_once_a_minute_and_once_at_start_only_with_an_open_ticket() {
    let s = setup();
    s.tickets.tick();
    assert!(s.fake.take().is_empty(), "no known ticket, no request");
    assert!(s.tickets.list(false)["tickets"].is_null());
    s.fake.answer(200, r#"{"tickets":[{"ticket_no":"KBT-0007","type":"bug","area":"audio","title":"T","status":"new","close_reason":null,"fixed_in":null,"image_count":0,"unread":true,"created_at":null,"updated_at":null}]}"#);
    assert_eq!(s.tickets.list(true)["unread"], true);
    s.tickets.list(true);
    assert_eq!(s.fake.take().len(), 1);
    s.fake
        .answer(200, r#"{"ticket":{"ticket_no":"KBT-0007"},"messages":[]}"#);
    assert_eq!(s.tickets.get("KBT-0007")["status"], "ok");
    assert_eq!(s.tickets.list(false)["unread"], false);
}

#[test]
fn replies_and_images_are_checked_before_any_request() {
    let s = setup();
    for bad in [
        Image {
            mime: "image/gif".into(),
            data_base64: PNG.into(),
        },
        Image {
            mime: "image/jpeg".into(),
            data_base64: PNG.into(),
        },
    ] {
        let outcome = s
            .tickets
            .review(&draft(), vec![bad], || panic!("not ticked"));
        assert_eq!(outcome["code"], "image");
    }
    let outcome = s
        .tickets
        .review(&draft(), vec![png(); 4], || panic!("not ticked"));
    assert_eq!(outcome["code"], "images");
    assert_eq!(
        s.tickets.reply("KBT-0001", "no", "text", false, true)["code"],
        "form"
    );
    assert_eq!(
        s.tickets.reply("KBT-0001", MESSAGE_REF, " ", false, true)["code"],
        "form"
    );
    assert!(s.fake.take().is_empty());
    s.fake.answer(409, r#"{"error":"too_late"}"#);
    assert_eq!(
        s.tickets
            .reply("KBT-0001", MESSAGE_REF, "again", true, false)["code"],
        "too_late"
    );
    assert!(s.fake.take()[0].contains("\"reopen\""));
}

/// Sends on another thread and cancels while the first request is still open.
fn cancel_during_send(s: &Setup, report_ref: &str) -> (Value, Value) {
    let (started, has_started) = channel();
    let (release, wait) = channel();
    *lock(&s.fake.hold) = Some((started, wait));
    let tickets = s.tickets.clone();
    let sent = report_ref.to_owned();
    let worker = std::thread::spawn(move || tickets.send(&sent, false));
    has_started.recv().unwrap();
    let cancelled = s.tickets.cancel(report_ref);
    release.send(()).unwrap();
    (cancelled, worker.join().unwrap())
}

#[test]
fn cancel_does_not_wait_for_the_request_and_stops_before_the_next_one() {
    let s = setup();
    let report_ref = reference(&reviewed(&s, vec![png()]));
    s.fake.created();
    let (cancelled, outcome) = cancel_during_send(&s, &report_ref);
    assert_eq!(cancelled["reached"], "maybe");
    assert_eq!(outcome["status"], "cancelled");
    assert_eq!(outcome["ticket_no"], "KBT-0042");
    assert_eq!(s.fake.take().len(), 1, "the image is not sent");
    assert_eq!(queued(&s), 0, "not written back");
    assert_eq!(s.tickets.list(false)["tickets"][0]["ticket_no"], "KBT-0042");
}

#[test]
fn cancel_says_what_reached_the_server() {
    let s = setup();
    *lock(&s.gate) = Gate::InMatch;
    let report_ref = reference(&reviewed(&s, Vec::new()));
    s.tickets.send(&report_ref, false);
    assert_eq!(s.tickets.cancel(&report_ref)["reached"], "no");

    *lock(&s.gate) = Gate::Clear;
    let report_ref = reference(&reviewed(&s, vec![png()]));
    s.fake.created();
    s.tickets.send(&report_ref, false);
    let cancelled = s.tickets.cancel(&report_ref);
    assert_eq!(cancelled["reached"], "yes");
    assert_eq!(cancelled["ticket_no"], "KBT-0042");
}

#[test]
fn deleting_a_ticket_removes_its_queued_copy_by_number_or_reference() {
    let s = setup();
    let report_ref = reference(&reviewed(&s, vec![png()]));
    s.fake.created();
    s.tickets.send(&report_ref, false);
    assert_eq!(queued(&s), 1);
    s.fake.answer(200, r#"{"ok":true}"#);
    s.tickets.delete("KBT-0042", false);
    assert_eq!(queued(&s), 0);

    // The create response was lost: only the list tells the number of this reference.
    let report_ref = reference(&reviewed(&s, vec![png()]));
    s.tickets.send(&report_ref, false);
    s.fake.answer(200, &format!(r#"{{"tickets":[{{"ticket_no":"KBT-0043","report_ref":"{report_ref}","type":"bug","area":"audio","title":"T","status":"new","close_reason":null,"fixed_in":null,"image_count":0,"unread":false,"created_at":null,"updated_at":null}}]}}"#));
    s.tickets.list(true);
    assert_eq!(queued(&s), 1);
    s.fake.answer(200, r#"{"ok":true}"#);
    s.tickets.delete("KBT-0043", false);
    assert_eq!(queued(&s), 0);
}

#[test]
fn a_create_answered_deleted_drops_the_queued_ticket() {
    let s = setup();
    let report_ref = reference(&reviewed(&s, vec![png()]));
    s.fake.answer(409, r#"{"error":"deleted"}"#);
    assert_eq!(s.tickets.send(&report_ref, false)["code"], "deleted");
    assert_eq!(queued(&s), 0);
    assert!(std::fs::read_dir(s.dir.join("support"))
        .unwrap()
        .next()
        .is_none());
}

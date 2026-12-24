//! Support reports and tickets (P-SUPPORT). The host builds the report; the user copies it, or agrees to send
//! it to Kohbor as a ticket. Sending, the local queue and "My tickets" are in `service`.
//!
//! The closed field list has one home, `docs/data/support-ticket-fields.json`.

mod diagnostics;
mod payload;
mod report;
mod service;
mod store;

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::Manager;

use crate::account_supabase::{FunctionError, SupabaseAuth};
use crate::intake::{self, IntakeState};
use kohbor_measure::GamePhase;
use service::{Gate, Tickets};

const FIRST_AFTER: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(15);

impl service::Account for SupabaseAuth {
    fn user_id(&self) -> Option<String> {
        SupabaseAuth::user_id(self)
    }
    fn has_stored_session(&self) -> bool {
        SupabaseAuth::has_stored_session(self)
    }
    fn call(&self, user: &str, body: &[u8]) -> Result<service::Reply, FunctionError> {
        self.function("support-ticket", user, body)
            .map(|reply| service::Reply {
                status: reply.status,
                body: reply.body,
                retry_after: reply.retry_after,
            })
    }
}

/// `Idle` only says the intake holds no phase. With no fresh payload, a running Dota 2 (or a process list that
/// cannot be read) may be a match the app does not see, so the phase is unknown then. `dota` is
/// `intake::game_process_id`: `Some(None)` means not running.
fn gate_for(phase: GamePhase, fresh: bool, dota: impl FnOnce() -> Option<Option<u32>>) -> Gate {
    match phase {
        GamePhase::Draft | GamePhase::Pregame | GamePhase::Live => Gate::InMatch,
        GamePhase::Unknown => Gate::Unknown,
        GamePhase::PostMatch => Gate::Clear,
        GamePhase::Idle if fresh || dota() == Some(None) => Gate::Clear,
        GamePhase::Idle => Gate::Unknown,
    }
}

/// Opens the ticket queue and starts its worker (CORE-003: no game, overlay or alert path waits for it).
pub(crate) fn init(
    app: &tauri::App,
    settings_dir: &Path,
    auth: SupabaseAuth,
    runtime: Arc<intake::Runtime>,
) {
    let gate = move || {
        let (phase, fresh) = {
            let shared = intake::lock(&runtime.shared);
            let phase =
                crate::measure::map_phase(&shared.state, shared.phase, shared.uptime_secs());
            let age = shared.last_age_ms_at(std::time::Instant::now());
            (
                phase,
                age.is_some_and(|age| age <= kohbor_gsi::FRESH_MAX_AGE_MS),
            )
        };
        gate_for(phase, fresh, intake::game_process_id)
    };
    let clock = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    };
    let tickets = Arc::new(Tickets::new(
        store::Store::new(settings_dir),
        Arc::new(auth.clone()),
        Box::new(gate),
        Box::new(clock),
    ));
    let on_sign_out = tickets.clone();
    auth.on_sign_out(move || on_sign_out.purge());
    let worker = tickets.clone();
    let spawned = std::thread::Builder::new()
        .name("support-queue".to_owned())
        .spawn(move || {
            std::thread::sleep(FIRST_AFTER);
            loop {
                worker.tick();
                std::thread::sleep(EVERY);
            }
        });
    if spawned.is_err() {
        crate::log_warn!(
            "account",
            "worker_not_started",
            "support queue worker did not start"
        );
    }
    app.manage(tickets);
}

/// Control window only, off the UI thread. `null` for any other window.
async fn on_worker(
    webview: &tauri::Webview,
    tickets: &Arc<Tickets>,
    work: impl FnOnce(&Tickets) -> Value + Send + 'static,
) -> Result<Value, ()> {
    if webview.label() != "control" {
        return Ok(Value::Null);
    }
    let tickets = tickets.clone();
    tauri::async_runtime::spawn_blocking(move || work(&tickets))
        .await
        .map_err(|_| ())
}

#[derive(Deserialize)]
struct Reference {
    prefix: String,
    length: usize,
    alphabet: String,
}

#[derive(Deserialize)]
struct Chars {
    min: usize,
    max: usize,
}

impl Chars {
    fn holds(&self, text: &str) -> bool {
        (self.min..=self.max).contains(&text.chars().count())
    }
}

#[derive(Deserialize)]
struct RecentErrors {
    max_rows: usize,
    modules: Vec<String>,
    events: Vec<String>,
}

#[derive(Deserialize)]
struct Spec {
    reference: Reference,
    types: Vec<String>,
    areas: Vec<String>,
    title_chars: Chars,
    body_chars: Chars,
    locales: Vec<String>,
    #[cfg(test)]
    diagnostics_fields: Vec<String>,
    channel: Vec<String>,
    game_phase: Vec<String>,
    gsi: Vec<String>,
    capture: Vec<String>,
    update: Vec<String>,
    recent_errors: RecentErrors,
}

fn spec() -> &'static Spec {
    static SPEC: OnceLock<Spec> = OnceLock::new();
    SPEC.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../docs/data/support-ticket-fields.json"
        ))
        .expect("the embedded support field list is valid")
    })
}

/// Reads the states the app already keeps; a state that is not there stays unknown.
fn host_diagnostics(app: &tauri::AppHandle) -> diagnostics::Diagnostics {
    let version = crate::version::AppVersion::current();
    let state = app.try_state::<crate::AppState>();
    let (game_phase, gsi) = match state.as_ref() {
        Some(state) => {
            let shared = intake::lock(&state.runtime.shared);
            let phase =
                crate::measure::map_phase(&shared.state, shared.phase, shared.uptime_secs());
            let gsi = match shared.state {
                IntakeState::NotConfigured(_) => "not_configured",
                IntakeState::Unavailable(code) if spec().gsi.iter().any(|c| c == code) => code,
                IntakeState::Unavailable(_) => "unavailable",
                IntakeState::Listening => match shared.last_age_ms_at(std::time::Instant::now()) {
                    None => "listening",
                    Some(age) if age <= kohbor_gsi::FRESH_MAX_AGE_MS => "receiving",
                    Some(_) => "stale",
                },
            };
            (Some(crate::measure::phase_label(phase)), Some(gsi))
        }
        None => (None, None),
    };
    let update = state.as_ref().map(|state| state.updater.state_code());
    let capture = crate::capture_host::capture_status();
    let facts = diagnostics::Facts {
        commit: version.git_commit.as_deref(),
        channel: Some(crate::measure::channel().as_str()),
        windows_build: crate::measure::windows_build(),
        game_phase,
        gsi,
        capture: capture["phase"].as_str(),
        update,
    };
    diagnostics::collect(&facts, &crate::logging::entries())
}

/// The reference and the exact text to copy; `null` when the form is refused.
#[tauri::command]
pub(crate) fn support_report_build(
    webview: tauri::Webview,
    app: tauri::AppHandle,
    draft: report::Draft,
) -> Option<Value> {
    if webview.label() != "control" {
        return None;
    }
    report::build(&draft, env!("CARGO_PKG_VERSION"), || host_diagnostics(&app))
        .map(|(report_ref, text)| json!({ "report_ref": report_ref, "text": text }))
}

type Service<'a> = tauri::State<'a, Arc<Tickets>>;

/// The ticket as it would be sent, for the review screen. Nothing is sent.
#[tauri::command]
pub(crate) async fn support_ticket_review(
    webview: tauri::Webview,
    app: tauri::AppHandle,
    tickets: Service<'_>,
    draft: report::Draft,
    images: Vec<payload::Image>,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| {
        t.review(&draft, images, || host_diagnostics(&app))
    })
    .await
}

/// "Agree and send to Kohbor" for the reviewed ticket.
#[tauri::command]
pub(crate) async fn support_ticket_send(
    webview: tauri::Webview,
    tickets: Service<'_>,
    report_ref: String,
    confirmed: bool,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| {
        t.send(&report_ref, confirmed)
    })
    .await
}

#[tauri::command]
pub(crate) async fn support_queue_list(
    webview: tauri::Webview,
    tickets: Service<'_>,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), Tickets::queue_view).await
}

#[tauri::command]
pub(crate) async fn support_queue_send(
    webview: tauri::Webview,
    tickets: Service<'_>,
    report_ref: String,
    confirmed: bool,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| {
        t.queue_send(&report_ref, confirmed)
    })
    .await
}

#[tauri::command]
pub(crate) async fn support_queue_cancel(
    webview: tauri::Webview,
    tickets: Service<'_>,
    report_ref: String,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| t.cancel(&report_ref)).await
}

#[tauri::command]
pub(crate) async fn support_tickets_list(
    webview: tauri::Webview,
    tickets: Service<'_>,
    refresh: bool,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| t.list(refresh)).await
}

#[tauri::command]
pub(crate) async fn support_ticket_get(
    webview: tauri::Webview,
    tickets: Service<'_>,
    ticket_no: String,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| t.get(&ticket_no)).await
}

#[tauri::command]
pub(crate) async fn support_ticket_reply(
    webview: tauri::Webview,
    tickets: Service<'_>,
    ticket_no: String,
    message_ref: String,
    body: String,
    reopen: bool,
    confirmed: bool,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| {
        t.reply(&ticket_no, &message_ref, &body, reopen, confirmed)
    })
    .await
}

#[tauri::command]
pub(crate) async fn support_ticket_delete(
    webview: tauri::Webview,
    tickets: Service<'_>,
    ticket_no: String,
    confirmed: bool,
) -> Result<Value, ()> {
    on_worker(&webview, tickets.inner(), move |t| {
        t.delete(&ticket_no, confirmed)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_gsi_with_dota_possibly_running_is_not_clear() {
        let gate = |phase, fresh, dota| gate_for(phase, fresh, move || dota);
        assert_eq!(gate(GamePhase::Idle, false, Some(Some(1))), Gate::Unknown);
        assert_eq!(gate(GamePhase::Idle, false, None), Gate::Unknown);
        assert_eq!(gate(GamePhase::Idle, false, Some(None)), Gate::Clear);
        assert_eq!(gate(GamePhase::Idle, true, Some(Some(1))), Gate::Clear);
        assert_eq!(gate(GamePhase::PostMatch, false, None), Gate::Clear);
        assert_eq!(gate(GamePhase::Live, true, Some(None)), Gate::InMatch);
        assert_eq!(gate(GamePhase::Unknown, false, Some(None)), Gate::Unknown);
    }
}

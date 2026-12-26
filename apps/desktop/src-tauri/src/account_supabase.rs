//! Supabase Auth for the desktop account surface.
//!
//! Browser authorization and HTTP responses stay inside the native process. The renderer receives
//! only a status, display name, avatar URL, and the live-match hand-off guard.

use crate::account_gate::{self, GateInput, GateRecord, GateStore, Probe};
use crate::command_error::{CommandError, CommandResult};
use crate::util::hex_value;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SUPABASE_HOST: &str = "wmmvawvfnwdfzxvumlfc.supabase.co";
// Publishable keys are public by design. Never put a service-role key in this application.
const SUPABASE_PUBLISHABLE_KEY: &str = "sb_publishable_ReyVHSfs29Wzq_n49Pq_2A_y_A7qke9";
const REFRESH_TOKEN_FILE: &str = "account-refresh-token.dpapi";
const HANDOFF_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const CALLBACK_POLL: Duration = Duration::from_millis(100);
const WEB_LOGIN_URL: &str = "https://kohbor-site-prototype.vercel.app/login.html";
const REFRESH_SKEW: Duration = Duration::from_secs(120);
const REFRESH_POLL: Duration = Duration::from_secs(15);
/// Waiting time after a failed refresh: doubled from the first to the last value, plus up to a quarter
/// so that installed apps do not all come back together after an outage.
const RETRY_FIRST_SECS: u64 = 15;
const RETRY_LAST_SECS: u64 = 5 * 60;
/// The longest `Retry-After` that is followed.
const RETRY_AFTER_MAX_SECS: u64 = 60 * 60;
/// After this many failed reads of the saved token the player may sign in again. The file stays, and
/// is still read at every poll.
const TOKEN_READ_TRIES: u32 = 4;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// A function request can carry one image (about 2.9 MB) and a conversation can be long.
const FUNCTION_LIMITS: HttpLimits = HttpLimits {
    send_ms: 60_000,
    receive_ms: 30_000,
    max_response: 4 * 1024 * 1024,
    read_error_body: true,
};
const DEFAULT_LIMITS: HttpLimits = HttpLimits {
    send_ms: 15_000,
    receive_ms: 15_000,
    max_response: MAX_RESPONSE_BYTES,
    read_error_body: false,
};
/// The refresh reads the error body for one word: see `is_dead_session`.
const REFRESH_LIMITS: HttpLimits = HttpLimits {
    read_error_body: true,
    ..DEFAULT_LIMITS
};

#[derive(Clone, Copy)]
struct HttpLimits {
    send_ms: i32,
    receive_ms: i32,
    max_response: usize,
    /// Auth error bodies are not read, except by the refresh. A Kohbor function answers
    /// `{"error": code}`, which is.
    read_error_body: bool,
}

/// Why a function was not called or did not answer.
pub(crate) enum FunctionError {
    /// No session, or the session belongs to another account.
    SignedOut,
    Unavailable,
}

/// What a Kohbor Edge Function answered.
pub(crate) struct FunctionReply {
    pub status: u16,
    pub body: Vec<u8>,
    /// Seconds from `Retry-After`, when the answer has it.
    pub retry_after: Option<u64>,
}

const CALLBACK_OK_PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kohbor sign-in</title></head><body>
<main><h1>กลับไปที่ Kohbor ได้เลย</h1><p>You can return to Kohbor.</p></main>
</body></html>"#;
const CALLBACK_ERROR_PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kohbor sign-in</title></head><body>
<main><h1>เข้าสู่ระบบไม่สำเร็จ</h1><p>Sign-in did not complete. You can return to Kohbor.</p></main>
</body></html>"#;
const CALLBACK_NOT_FOUND_PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Kohbor</title></head><body>
<p>เส้นทางนี้ไม่พร้อมใช้งาน · This address is not available.</p></body></html>"#;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountUiStatus {
    state: &'static str,
    display_name: Option<String>,
    avatar_url: Option<String>,
    live_match_blocks_handoff: bool,
    /// Why the state is `service_unavailable`: `network`, `service`, `browser` or `storage`.
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    /// Required-sign-in gate view. Present only in a build with the `required-signin` flag; the
    /// field is absent from the serialized status otherwise, so the shipped shape is unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    gate: Option<GateUi>,
}

/// What the renderer may know about the gate (slice S2). No token, no time of last verification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GateUi {
    /// `open`, `open_offline`, `sign_in_required`, `verify_required` or `session_revoked`.
    state: &'static str,
    /// Outputs may run (an open state, or a lock deferred by a live match).
    open: bool,
    /// A lock is waiting for the live match to end.
    lock_pending: bool,
    /// Whole days left of offline validity, only in `open_offline`.
    days_left: Option<u64>,
    /// The next step needs the network.
    network_needed: bool,
    /// The one native live-match definition (Draft, Pregame, Live, PostGame), for the UI to reuse.
    match_active: bool,
}

impl AccountUiStatus {
    fn new(
        state: &'static str,
        display_name: Option<String>,
        avatar_url: Option<String>,
        live_match_blocks_handoff: bool,
    ) -> Self {
        Self {
            state,
            display_name,
            avatar_url,
            live_match_blocks_handoff,
            reason: None,
            gate: None,
        }
    }

    fn with_reason(mut self, reason: Option<&'static str>) -> Self {
        self.reason = reason;
        self
    }

    fn with_gate(mut self, gate: Option<GateUi>) -> Self {
        self.gate = gate;
        self
    }
}

#[derive(Clone)]
pub(crate) struct SupabaseAuth {
    inner: Arc<AuthInner>,
}

#[cfg(test)]
type TestBrowser = Box<dyn FnMut(&str) + Send>;

struct AuthInner {
    refresh_path: PathBuf,
    match_active: Arc<dyn Fn() -> bool + Send + Sync>,
    operation: Mutex<()>,
    session: Mutex<AuthSession>,
    /// Lock order: `session` before `pace`.
    pace: Mutex<RefreshPace>,
    signing_in: AtomicBool,
    cancel_epoch: AtomicU64,
    refresh_thread_started: AtomicBool,
    shutting_down: AtomicBool,
    /// Required-sign-in gate (slices S1-S2). Inert unless `gate_enabled`.
    gate_enabled: bool,
    gate_store: GateStore,
    gate: Mutex<GateMem>,
    /// Lock-free view of "outputs may run" for the output paths (read by a later slice). True when
    /// the gate is disabled, so nothing is ever gated in a default build.
    gate_open: Arc<AtomicBool>,
    /// Runs after a sign-out, so account-bound local data goes with the session.
    sign_out_hook: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// Stand in for the account host and the browser, so no test reaches either.
    #[cfg(test)]
    test_host: Mutex<Option<TestHost>>,
    #[cfg(test)]
    test_browser: Mutex<Option<TestBrowser>>,
}

/// Path, body and bearer of a request.
#[cfg(test)]
type TestHost =
    Box<dyn FnMut(&str, &[u8], Option<&str>) -> Result<HttpResponse, AuthFailure> + Send>;

/// In-memory gate state. Lock order: `session` before `gate`; `gate` is never held while taking
/// `session`, and no network call is made under either lock.
struct GateMem {
    loaded: bool,
    record: GateRecord,
    probe: Probe,
    persisted_high_water: u64,
}

/// How far the clock high-water mark may advance in memory before it is written again.
const HIGH_WATER_PERSIST_STEP_SECS: u64 = 300;

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// When the next refresh may go out, and what was last logged about it.
#[derive(Default)]
struct RefreshPace {
    failures: u32,
    wait: Option<(Instant, AuthFailure)>,
    logged: Option<&'static str>,
}

fn retry_delay(failures: u32, retry_after: Option<u64>, jitter: u8) -> Duration {
    let doubled = RETRY_FIRST_SECS << failures.saturating_sub(1).min(10);
    let base = doubled.min(RETRY_LAST_SECS);
    let spread = base * u64::from(jitter) / (4 * 255);
    Duration::from_secs((base + spread).max(retry_after.unwrap_or(0).min(RETRY_AFTER_MAX_SECS)))
}

#[derive(Default)]
struct AuthSession {
    loaded: bool,
    /// Failed reads of the saved token in a row, while `loaded` is false.
    read_failures: u32,
    /// `refresh_token` is newer than the one on disk, because writing it failed.
    unsaved: bool,
    access_token: Option<SecretString>,
    refresh_token: Option<SecretString>,
    expires_at: Option<SystemTime>,
    display_name: Option<String>,
    avatar_url: Option<String>,
}

impl fmt::Debug for AuthSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthSession")
            .field(
                "access_token",
                &self.access_token.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "[REDACTED]"),
            )
            .field("expires_at", &self.expires_at)
            .field("display_name", &self.display_name)
            .field("avatar_url", &self.avatar_url)
            .finish()
    }
}

struct SecretString(String);

impl SecretString {
    fn new(value: String) -> Self {
        Self(value)
    }

    fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[derive(Clone, Copy, Debug)]
enum AuthFailure {
    /// No answer from the account host. Holds the log-safe class, such as `dns`.
    Unreachable(&'static str),
    /// The host answered, but not with a session and not with a known "this session is dead".
    Service,
    Callback,
    Cancelled,
    InvalidResponse,
    RefreshRejected,
    Storage,
    Transport,
}

struct CallbackGate {
    expected_state: SecretString,
    consumed: bool,
    last_failure: Option<CallbackFailure>,
}

enum CallbackDecision {
    Rejected,
    Accepted(SecretString),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallbackFailure {
    AlreadyConsumed,
    Fragment,
    Malformed,
    MissingCode,
    MissingState,
    Path,
    ProviderRejected,
    StateMismatch,
}

struct HttpResponse {
    status: u16,
    body: Vec<u8>,
    retry_after: Option<u64>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
    user: Option<TokenUser>,
}

#[derive(Deserialize)]
struct TokenUser {
    user_metadata: Option<UserMetadata>,
}

#[derive(Deserialize)]
struct UserMetadata {
    full_name: Option<String>,
    name: Option<String>,
    avatar_url: Option<String>,
    picture: Option<String>,
}

#[derive(Serialize)]
struct CodeExchange<'a> {
    code: &'a str,
    verifier: &'a str,
}

#[derive(Serialize)]
struct RefreshGrant<'a> {
    refresh_token: &'a str,
}

fn account_log(
    level: crate::logging::Level,
    event: &'static str,
    message: &'static str,
    fields: Map<String, Value>,
) {
    crate::logging::emit(level, "account", event, message, fields);
}

fn one_log_field(key: &'static str, value: Value) -> Map<String, Value> {
    Map::from_iter([(key.to_owned(), value)])
}

fn auth_failure_category(failure: AuthFailure) -> &'static str {
    match failure {
        AuthFailure::Unreachable(class) => class,
        AuthFailure::Service => "service",
        AuthFailure::Callback => "callback",
        AuthFailure::Cancelled => "cancelled",
        AuthFailure::InvalidResponse => "invalid_response",
        AuthFailure::RefreshRejected => "refresh_rejected",
        AuthFailure::Storage => "storage",
        AuthFailure::Transport => "transport",
    }
}

/// The word the renderer gets. It picks the text; no code or answer of the server goes there.
fn failure_reason(failure: AuthFailure) -> Option<&'static str> {
    match failure {
        AuthFailure::Unreachable(_) => Some("network"),
        AuthFailure::Service | AuthFailure::InvalidResponse => Some("service"),
        AuthFailure::Callback => Some("browser"),
        AuthFailure::Storage => Some("storage"),
        AuthFailure::Cancelled | AuthFailure::RefreshRejected | AuthFailure::Transport => None,
    }
}

/// The error codes with which Supabase Auth says that a refresh token or its session is gone for good:
/// https://supabase.com/docs/guides/auth/debugging/error-codes. In answer to a refresh,
/// `validation_failed` means a token that is malformed or not issued by this server.
/// A 400 or 401 without one of these, such as a gateway refusing the app key, says nothing about the
/// player's session. The answer itself is never logged or passed on.
fn is_dead_session(response: &HttpResponse) -> bool {
    if !(400..500).contains(&response.status) {
        return false;
    }
    let Ok(body) = serde_json::from_slice::<Value>(&response.body) else {
        return false;
    };
    // `code` holds the word in the newer answer format and the HTTP status in the older one.
    let code = body.get("error_code").or_else(|| body.get("code"));
    matches!(
        code.and_then(Value::as_str),
        Some(
            "refresh_token_not_found"
                | "refresh_token_already_used"
                | "session_not_found"
                | "session_expired"
                | "user_banned"
                | "user_not_found"
                | "validation_failed"
        )
    )
}

fn callback_failure_category(
    auth_failure: AuthFailure,
    callback_failure: Option<CallbackFailure>,
) -> &'static str {
    match (auth_failure, callback_failure) {
        (AuthFailure::Cancelled, _) => "cancelled",
        (_, Some(CallbackFailure::StateMismatch)) => "state_mismatch",
        (AuthFailure::Callback, _) => "timeout",
        _ => "other",
    }
}

impl SupabaseAuth {
    pub(crate) fn new(
        app_data_dir: PathBuf,
        match_active: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Self {
        Self::with_gate_enabled(app_data_dir, match_active, account_gate::gate_enabled())
    }

    /// The gate flag is a compile-time constant in production (`new`); tests pass it so the flag-on
    /// behaviour is covered by the default test run.
    fn with_gate_enabled(
        app_data_dir: PathBuf,
        match_active: Arc<dyn Fn() -> bool + Send + Sync>,
        gate_enabled: bool,
    ) -> Self {
        Self {
            inner: Arc::new(AuthInner {
                gate_enabled,
                gate_store: GateStore::new(&app_data_dir),
                gate: Mutex::new(GateMem {
                    loaded: false,
                    record: GateRecord::default(),
                    probe: Probe::NotAttempted,
                    persisted_high_water: 0,
                }),
                gate_open: Arc::new(AtomicBool::new(!gate_enabled)),
                refresh_path: app_data_dir.join(REFRESH_TOKEN_FILE),
                match_active,
                operation: Mutex::new(()),
                session: Mutex::new(AuthSession::default()),
                pace: Mutex::new(RefreshPace::default()),
                signing_in: AtomicBool::new(false),
                cancel_epoch: AtomicU64::new(0),
                refresh_thread_started: AtomicBool::new(false),
                shutting_down: AtomicBool::new(false),
                sign_out_hook: std::sync::OnceLock::new(),
                #[cfg(test)]
                test_host: Mutex::new(None),
                #[cfg(test)]
                test_browser: Mutex::new(None),
            }),
        }
    }

    pub(crate) fn start_refresh_loop(&self) {
        // Required sign-in (S4): publish the lock-free flag that every output path reads. Production
        // only (tests never start the loop), so tests never share the process-wide flag. The flag is
        // always true when the gate is disabled.
        crate::output_gate::install(self.inner.gate_open.clone());
        if self
            .inner
            .refresh_thread_started
            .swap(true, Ordering::AcqRel)
        {
            return;
        }
        let weak = Arc::downgrade(&self.inner);
        let spawned = thread::Builder::new()
            .name("supabase-auth-refresh".to_owned())
            .spawn(move || loop {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                if inner.shutting_down.load(Ordering::Acquire) {
                    return;
                }
                let auth = Self { inner };
                let _ = auth.status();
                auth.gate_tick();
                for _ in 0..REFRESH_POLL.as_secs() {
                    if auth.inner.shutting_down.load(Ordering::Acquire) {
                        return;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            });
        if spawned.is_err() {
            self.inner
                .refresh_thread_started
                .store(false, Ordering::Release);
        }
    }

    pub(crate) fn shutdown(&self) {
        self.inner.shutting_down.store(true, Ordering::Release);
        self.cancel_sign_in();
    }

    pub(crate) fn cancel_sign_in(&self) {
        self.inner.cancel_epoch.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn status(&self) -> AccountUiStatus {
        if self.inner.signing_in.load(Ordering::Acquire) {
            return self.snapshot(Some("signing_in"));
        }
        let _operation = match self.inner.operation.try_lock() {
            Ok(operation) => operation,
            Err(std::sync::TryLockError::WouldBlock) => return self.snapshot(None),
            Err(std::sync::TryLockError::Poisoned(_)) => {
                return self.snapshot(Some("service_unavailable"));
            }
        };
        match self.ensure_session_current() {
            Ok(()) => self.snapshot(None),
            Err(AuthFailure::RefreshRejected) => self.snapshot(Some("signed_out")),
            Err(failure) => self.unavailable(failure),
        }
    }

    fn unavailable(&self, failure: AuthFailure) -> AccountUiStatus {
        self.snapshot(Some("service_unavailable"))
            .with_reason(failure_reason(failure))
    }

    fn pace(&self) -> std::sync::MutexGuard<'_, RefreshPace> {
        match self.inner.pace.lock() {
            Ok(pace) => pace,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// The player asked, or the network came back: the next check does not wait.
    pub(crate) fn retry_now(&self) {
        let mut pace = self.pace();
        pace.failures = 0;
        pace.wait = None;
    }

    /// The account id of the current access token, or `None` when signed out. Reads memory only.
    pub(crate) fn user_id(&self) -> Option<String> {
        let session = self.inner.session.lock().ok()?;
        token_subject(session.access_token.as_ref()?.expose())
    }

    /// A current access token, refreshed when needed. It never leaves this module.
    fn access_token(&self) -> Result<String, &'static str> {
        let _operation = self
            .inner
            .operation
            .lock()
            .map_err(|_| "ACCOUNT_UNAVAILABLE")?;
        self.ensure_session_current()
            .map_err(|_| "ACCOUNT_UNAVAILABLE")?;
        let session = self
            .inner
            .session
            .lock()
            .map_err(|_| "ACCOUNT_UNAVAILABLE")?;
        let token = session.access_token.as_ref().ok_or("ACCOUNT_SIGNED_OUT")?;
        Ok(token.expose().to_owned())
    }

    /// Whether a sign-in is stored on this PC. False after a sign-out or a refused refresh.
    pub(crate) fn has_stored_session(&self) -> bool {
        self.inner.refresh_path.exists()
    }

    /// One listener, set at start-up.
    pub(crate) fn on_sign_out(&self, hook: impl Fn() + Send + Sync + 'static) {
        let _ = self.inner.sign_out_hook.set(Box::new(hook));
    }

    /// Calls one of Kohbor's Edge Functions for the account `user`, and for no other. `name` is always a
    /// literal of this app, and the access token stays inside this module.
    pub(crate) fn function(
        &self,
        name: &str,
        user: &str,
        body: &[u8],
    ) -> Result<FunctionReply, FunctionError> {
        let token = self.access_token().map_err(|code| {
            if code == "ACCOUNT_SIGNED_OUT" {
                FunctionError::SignedOut
            } else {
                FunctionError::Unavailable
            }
        })?;
        if token_subject(&token).as_deref() != Some(user) {
            return Err(FunctionError::SignedOut);
        }
        let response = post(
            &format!("/functions/v1/{name}"),
            body,
            Some(&token),
            FUNCTION_LIMITS,
        )
        .map_err(|_| FunctionError::Unavailable)?;
        Ok(FunctionReply {
            status: response.status,
            body: response.body,
            retry_after: response.retry_after,
        })
    }

    /// Calls one of Kohbor's database functions as the signed-in account. `name` is always a literal of this
    /// app, and the access token stays inside this module.
    pub(crate) fn rpc(&self, name: &str, body: &[u8]) -> Result<Vec<u8>, &'static str> {
        let token = self.access_token()?;
        let response = post_json(&format!("/rest/v1/rpc/{name}"), body, Some(&token))
            .map_err(|_| "ACCOUNT_UNAVAILABLE")?;
        if (200..300).contains(&response.status) {
            Ok(response.body)
        } else {
            Err("ACCOUNT_REQUEST_REFUSED")
        }
    }

    pub(crate) fn sign_in(&self) -> AccountUiStatus {
        account_log(
            crate::logging::Level::Info,
            "sign_in_started",
            "Account sign-in started",
            Map::new(),
        );
        let cancel_epoch = self.inner.cancel_epoch.load(Ordering::Acquire);
        if self
            .inner
            .signing_in
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return self.snapshot(Some("signing_in"));
        }
        let _busy = SigningInGuard(&self.inner.signing_in);
        let Ok(_operation) = self.inner.operation.lock() else {
            return self.snapshot(Some("service_unavailable"));
        };
        if self.cancelled_since(cancel_epoch) {
            return self.snapshot(Some("signed_out"));
        }

        self.retry_now();
        match self.ensure_session_current() {
            Ok(()) => {
                if self.has_usable_access_token() {
                    account_log(
                        crate::logging::Level::Info,
                        "sign_in_already_signed_in",
                        "Account session is ready; browser sign-in is not needed",
                        one_log_field("browser_needed", Value::Bool(false)),
                    );
                    return self.snapshot(Some("signed_in"));
                }
            }
            Err(AuthFailure::RefreshRejected) => {}
            // The service answers but does not take the saved sign-in, for a reason this version does
            // not know. A new sign-in is the way out; the saved token stays until it is replaced.
            Err(AuthFailure::Service | AuthFailure::InvalidResponse) => {}
            Err(failure) => return self.unavailable(failure),
        }

        if (self.inner.match_active)() {
            account_log(
                crate::logging::Level::Warn,
                "sign_in_blocked_live_match",
                "Account sign-in blocked because a match is live",
                one_log_field("check", Value::String("before_auth_setup".to_owned())),
            );
            return self.snapshot(Some("signed_out"));
        }
        if self.cancelled_since(cancel_epoch) {
            return self.snapshot(Some("signed_out"));
        }

        let verifier = match new_pkce_verifier() {
            Some(verifier) => verifier,
            None => {
                account_log(
                    crate::logging::Level::Warn,
                    "sign_in_rng_failed",
                    "Account sign-in random generation failed",
                    one_log_field("reason", Value::String("system_rng_unavailable".to_owned())),
                );
                return self.snapshot(Some("service_unavailable"));
            }
        };
        let state = match new_state() {
            Some(state) => state,
            None => {
                account_log(
                    crate::logging::Level::Warn,
                    "sign_in_rng_failed",
                    "Account sign-in random generation failed",
                    one_log_field("reason", Value::String("system_rng_unavailable".to_owned())),
                );
                return self.snapshot(Some("service_unavailable"));
            }
        };
        let challenge = pkce_challenge(verifier.expose());
        let server = match bind_loopback() {
            Ok(server) => server,
            Err(_) => {
                account_log(
                    crate::logging::Level::Warn,
                    "sign_in_loopback_bind_failed",
                    "Account sign-in loopback bind failed",
                    one_log_field("reason", Value::String("bind_failed".to_owned())),
                );
                return self.snapshot(Some("service_unavailable"));
            }
        };
        let Some(address) = server.server_addr().to_ip() else {
            account_log(
                crate::logging::Level::Warn,
                "sign_in_loopback_bind_failed",
                "Account sign-in loopback address is unavailable",
                one_log_field("reason", Value::String("address_unavailable".to_owned())),
            );
            return self.snapshot(Some("service_unavailable"));
        };
        let handoff_deadline = Instant::now() + HANDOFF_TIMEOUT;
        let lang = app_language(&self.inner.refresh_path.with_file_name(""));
        let url = authorization_url(address.port(), &challenge, state.expose(), lang);
        if (self.inner.match_active)() {
            account_log(
                crate::logging::Level::Warn,
                "sign_in_blocked_live_match",
                "Account sign-in blocked because a match is live",
                one_log_field("check", Value::String("before_browser_open".to_owned())),
            );
            return self.snapshot(Some("signed_out"));
        }
        if self.cancelled_since(cancel_epoch) {
            return self.snapshot(Some("signed_out"));
        }
        let mut shell_execute_code = None;
        let browser_opened = self.open_browser(&url, &mut shell_execute_code);
        account_log(
            if browser_opened {
                crate::logging::Level::Info
            } else {
                crate::logging::Level::Warn
            },
            "browser_open_result",
            "System browser open result",
            browser_open_fields(browser_opened, shell_execute_code),
        );
        if !browser_opened {
            return self.unavailable(AuthFailure::Callback);
        }

        let code = match wait_for_callback(
            server,
            state,
            handoff_deadline,
            cancel_epoch,
            &self.inner.cancel_epoch,
        ) {
            Ok(code) => {
                account_log(
                    crate::logging::Level::Info,
                    "callback_received_ok",
                    "Account sign-in callback received",
                    Map::new(),
                );
                code
            }
            Err(AuthFailure::Cancelled) => return self.snapshot(Some("signed_out")),
            Err(failure) => {
                // The web page may have been stuck on a network that does not reach the account
                // service. An empty request to the same host tells; any answer means it is reached.
                let failure = match self.send("/auth/v1/health", &[], None, DEFAULT_LIMITS) {
                    Err(unreachable @ AuthFailure::Unreachable(_)) => unreachable,
                    _ => failure,
                };
                if self.cancelled_since(cancel_epoch) {
                    return self.snapshot(Some("signed_out"));
                }
                return self.unavailable(failure);
            }
        };
        if self.cancelled_since(cancel_epoch) {
            return self.snapshot(Some("signed_out"));
        }

        let body = match serde_json::to_vec(&CodeExchange {
            code: code.expose(),
            verifier: verifier.expose(),
        }) {
            Ok(body) => body,
            Err(_) => return self.snapshot(Some("service_unavailable")),
        };
        let response = match self.send("/functions/v1/kohbor-login", &body, None, DEFAULT_LIMITS) {
            Ok(response) if (200..300).contains(&response.status) => response,
            Ok(response) => {
                account_log(
                    crate::logging::Level::Warn,
                    "token_exchange_failed",
                    "Account sign-in token exchange failed",
                    token_exchange_fields(response.status),
                );
                return self.unavailable(AuthFailure::Service);
            }
            Err(failure) => {
                account_log(
                    crate::logging::Level::Warn,
                    "token_exchange_failed",
                    "Account sign-in token exchange failed",
                    one_log_field("category", Value::from(auth_failure_category(failure))),
                );
                return self.unavailable(failure);
            }
        };
        let tokens = match parse_token_response(&response.body) {
            Ok(tokens) => tokens,
            Err(_) => {
                account_log(
                    crate::logging::Level::Warn,
                    "token_exchange_failed",
                    "Account sign-in token exchange failed",
                    token_exchange_fields(response.status),
                );
                return self.unavailable(AuthFailure::Service);
            }
        };
        account_log(
            crate::logging::Level::Info,
            "token_exchange_ok",
            "Account sign-in token exchange succeeded",
            token_exchange_fields(response.status),
        );
        if self.cancelled_since(cancel_epoch) {
            revoke_local_session(&tokens.access_token);
            return self.snapshot(Some("signed_out"));
        }
        if self
            .persist_refresh_token(tokens.refresh_token.as_str())
            .is_err()
        {
            if self.cancelled_since(cancel_epoch) {
                if self.remove_refresh_token().is_err() {
                    crate::log_warn!(
                        "account",
                        "refresh_token_remove_failed",
                        "account refresh token removal failed",
                        code = "ACCOUNT_TOKEN_REMOVE_FAILED"
                    );
                }
                revoke_local_session(&tokens.access_token);
                return self.snapshot(Some("signed_out"));
            }
            return self.unavailable(AuthFailure::Storage);
        }
        if self.cancelled_since(cancel_epoch) {
            if self.remove_refresh_token().is_err() {
                crate::log_warn!(
                    "account",
                    "refresh_token_remove_failed",
                    "account refresh token removal failed",
                    code = "ACCOUNT_TOKEN_REMOVE_FAILED"
                );
            }
            revoke_local_session(&tokens.access_token);
            return self.snapshot(Some("signed_out"));
        }
        let Ok(mut session) = self.inner.session.lock() else {
            if self.cancelled_since(cancel_epoch) {
                if self.remove_refresh_token().is_err() {
                    crate::log_warn!(
                        "account",
                        "refresh_token_remove_failed",
                        "account refresh token removal failed",
                        code = "ACCOUNT_TOKEN_REMOVE_FAILED"
                    );
                }
                revoke_local_session(&tokens.access_token);
                return self.snapshot(Some("signed_out"));
            }
            return self.snapshot(Some("service_unavailable"));
        };
        if self.cancelled_since(cancel_epoch) {
            drop(session);
            if self.remove_refresh_token().is_err() {
                crate::log_warn!(
                    "account",
                    "refresh_token_remove_failed",
                    "account refresh token removal failed",
                    code = "ACCOUNT_TOKEN_REMOVE_FAILED"
                );
            }
            revoke_local_session(&tokens.access_token);
            return self.snapshot(Some("signed_out"));
        }
        *session = tokens.into_session();
        if self.cancelled_since(cancel_epoch) {
            let access = session
                .access_token
                .as_ref()
                .map(|token| token.expose().to_owned());
            *session = AuthSession {
                loaded: true,
                ..AuthSession::default()
            };
            drop(session);
            if self.remove_refresh_token().is_err() {
                crate::log_warn!(
                    "account",
                    "refresh_token_remove_failed",
                    "account refresh token removal failed",
                    code = "ACCOUNT_TOKEN_REMOVE_FAILED"
                );
            }
            if let Some(access) = access {
                revoke_local_session(&access);
            }
            return self.snapshot(Some("signed_out"));
        }
        drop(session);
        *self.pace() = RefreshPace::default();
        self.note_probe(Probe::Verified);
        self.snapshot(Some("signed_in"))
    }

    pub(crate) fn sign_out(&self) -> Result<(), &'static str> {
        account_log(
            crate::logging::Level::Info,
            "sign_out",
            "Account sign-out started",
            Map::new(),
        );
        // Required sign-in: signing out during a live match would lock the outputs mid-match, so it
        // is refused until the match is over. Not applied when the gate is disabled.
        if self.inner.gate_enabled && (self.inner.match_active)() {
            return Err("ACCOUNT_SIGN_OUT_BLOCKED_LIVE_MATCH");
        }
        self.cancel_sign_in();
        let Ok(_operation) = self.inner.operation.try_lock() else {
            return Err("ACCOUNT_SIGN_OUT_FAILED");
        };
        // Refresh first when there is no usable access token. Failure does not prevent local
        // token deletion below. A waiting time after an earlier failure does not apply: without an
        // access token the server would keep the session alive.
        self.retry_now();
        let _ = self.ensure_session_current();
        let access = match self.inner.session.lock() {
            Ok(session) => session
                .access_token
                .as_ref()
                .map(|token| token.expose().to_owned()),
            Err(_) => None,
        };
        // The server request is best effort when offline. Local sign-out always removes the
        // protected refresh token, so the app cannot silently restore this session next launch.
        let path = "/auth/v1/logout?scope=local";
        if self
            .send(path, &[], access.as_deref(), DEFAULT_LIMITS)
            .is_err()
        {
            crate::log_warn!(
                "account",
                "server_logout_failed",
                "server logout request failed",
                code = "ACCOUNT_LOGOUT_REQUEST_FAILED"
            );
        }
        let remove_result = match fs::remove_file(&self.inner.refresh_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("ACCOUNT_SIGN_OUT_FAILED"),
        };
        if let Ok(mut session) = self.inner.session.lock() {
            *session = AuthSession {
                loaded: true,
                ..AuthSession::default()
            };
        }
        self.gate_forget();
        if let Some(hook) = self.inner.sign_out_hook.get() {
            hook();
        }
        remove_result
    }

    fn cancelled_since(&self, epoch: u64) -> bool {
        self.inner.cancel_epoch.load(Ordering::Acquire) != epoch
            || self.inner.shutting_down.load(Ordering::Acquire)
    }

    fn has_usable_access_token(&self) -> bool {
        self.inner.session.lock().is_ok_and(|session| {
            session.access_token.is_some()
                && session
                    .expires_at
                    .is_some_and(|expiry| expiry > SystemTime::now())
        })
    }

    /// Load the protected refresh token once, and refresh when the access token is absent or
    /// within the two-minute expiry window. The caller holds `operation` across this method.
    fn ensure_session_current(&self) -> Result<(), AuthFailure> {
        let result = self.ensure_session_current_inner();
        if let Err(failure) = &result {
            self.log_refresh_failure(*failure);
        }
        result
    }

    /// Only the first failure and each change of its category: a long outage must not push other
    /// evidence out of the log.
    fn log_refresh_failure(&self, failure: AuthFailure) {
        let category = auth_failure_category(failure);
        if self.pace().logged.replace(category) == Some(category) {
            return;
        }
        account_log(
            crate::logging::Level::Warn,
            "refresh_failed",
            "Account session refresh failed",
            one_log_field("category", Value::from(category)),
        );
    }

    /// A refresh without a verdict on the session: keep the session and wait before the next try.
    fn refresh_undecided(
        &self,
        failure: AuthFailure,
        retry_after: Option<u64>,
    ) -> Result<(), AuthFailure> {
        self.note_probe(Probe::Unreachable);
        let jitter = crate::secrets::random::<1>().map_or(0, |bytes| bytes[0]);
        let mut pace = self.pace();
        pace.failures = pace.failures.saturating_add(1);
        let delay = retry_delay(pace.failures, retry_after, jitter);
        pace.wait = Some((Instant::now() + delay, failure));
        Err(failure)
    }

    fn ensure_session_current_inner(&self) -> Result<(), AuthFailure> {
        let refresh_token = {
            let mut session = self
                .inner
                .session
                .lock()
                .map_err(|_| AuthFailure::Storage)?;
            if !session.loaded {
                // A file that cannot be read now may be fine in a moment, so it is never deleted
                // here. A new sign-in replaces it.
                let refresh = match crate::secrets::load(&self.inner.refresh_path) {
                    Ok(None) => Some(None),
                    Ok(Some(bytes)) => String::from_utf8(bytes)
                        .ok()
                        .filter(|refresh| !refresh.trim().is_empty())
                        .map(Some),
                    Err(_) => None,
                };
                let Some(refresh) = refresh else {
                    session.read_failures = session.read_failures.saturating_add(1);
                    return if session.read_failures < TOKEN_READ_TRIES {
                        Err(AuthFailure::Storage)
                    } else {
                        Ok(())
                    };
                };
                session.refresh_token = refresh.map(SecretString::new);
                session.read_failures = 0;
                session.loaded = true;
            }
            if session.unsaved {
                let saved = session
                    .refresh_token
                    .as_ref()
                    .is_some_and(|token| self.persist_refresh_token(token.expose()).is_ok());
                session.unsaved = !saved;
            }

            let needs_refresh = session.refresh_token.is_some()
                && (session.access_token.is_none()
                    || session
                        .expires_at
                        .is_none_or(|expiry| expiry <= SystemTime::now() + REFRESH_SKEW));
            if needs_refresh {
                session
                    .refresh_token
                    .as_ref()
                    .map(|token| token.expose().to_owned())
            } else {
                None
            }
        };

        let Some(refresh_token) = refresh_token else {
            return Ok(());
        };
        if let Some((until, failure)) = self.pace().wait {
            if Instant::now() < until {
                return Err(failure);
            }
        }
        let body = serde_json::to_vec(&RefreshGrant {
            refresh_token: &refresh_token,
        })
        .map_err(|_| AuthFailure::InvalidResponse)?;
        let response = match self.send(
            "/auth/v1/token?grant_type=refresh_token",
            &body,
            None,
            REFRESH_LIMITS,
        ) {
            Ok(response) => response,
            Err(failure) => return self.refresh_undecided(failure, None),
        };
        if is_dead_session(&response) {
            self.note_probe(Probe::Rejected);
            // Before the file: if that cannot be deleted, the dead token must not open the gate
            // offline at the next start.
            self.gate_forget_verification();
            if self.remove_refresh_token().is_err() {
                crate::log_warn!(
                    "account",
                    "refresh_token_remove_failed",
                    "account refresh token removal failed",
                    code = "ACCOUNT_TOKEN_REMOVE_FAILED"
                );
            }
            if let Ok(mut session) = self.inner.session.lock() {
                *session = AuthSession {
                    loaded: true,
                    ..AuthSession::default()
                };
            }
            return Err(AuthFailure::RefreshRejected);
        }
        if !(200..300).contains(&response.status) {
            return self.refresh_undecided(AuthFailure::Service, response.retry_after);
        }
        let tokens = match parse_token_response(&response.body) {
            Ok(tokens) => tokens,
            Err(failure) => return self.refresh_undecided(failure, None),
        };
        if self.inner.gate_enabled
            && !(self.inner.match_active)()
            && signed_in_without_password(&tokens.access_token)
        {
            account_log(
                crate::logging::Level::Info,
                "session_without_password_dropped",
                "A session from before Kohbor account sign-in was dropped",
                Map::new(),
            );
            self.remove_refresh_token()?;
            if let Ok(mut session) = self.inner.session.lock() {
                *session = AuthSession {
                    loaded: true,
                    ..AuthSession::default()
                };
            }
            self.gate_forget();
            revoke_local_session(&tokens.access_token);
            return Ok(());
        }
        let rotated_session = tokens.into_session();
        let rotated_refresh = rotated_session
            .refresh_token
            .as_ref()
            .map(|token| token.expose().to_owned())
            .ok_or(AuthFailure::InvalidResponse)?;
        let mut session = match self.inner.session.lock() {
            Ok(session) => session,
            Err(poisoned) => poisoned.into_inner(),
        };
        let file_was_behind = session.unsaved;
        *session = rotated_session;
        drop(session);
        *self.pace() = RefreshPace::default();
        self.note_probe(Probe::Verified);
        if !self.persist_rotated_refresh_token(&rotated_refresh, file_was_behind) {
            // Written again at the next poll. The caller holds `operation`, so the token is the same.
            if let Ok(mut session) = self.inner.session.lock() {
                session.unsaved = true;
            }
        }
        Ok(())
    }

    /// The requests of a sign-in, a refresh and a sign-out.
    fn send(
        &self,
        path: &str,
        body: &[u8],
        bearer: Option<&str>,
        limits: HttpLimits,
    ) -> Result<HttpResponse, AuthFailure> {
        #[cfg(test)]
        {
            let _ = limits;
            match self.inner.test_host.lock().expect("host").as_mut() {
                Some(host) => host(path, body, bearer),
                None => Err(AuthFailure::Transport),
            }
        }
        #[cfg(not(test))]
        post(path, body, bearer, limits)
    }

    fn open_browser(&self, url: &str, shell_execute_code: &mut Option<i32>) -> bool {
        #[cfg(test)]
        {
            let _ = shell_execute_code;
            let mut browser = self.inner.test_browser.lock().expect("browser");
            browser.as_mut().map(|open| open(url)).is_some()
        }
        #[cfg(not(test))]
        open_system_browser(url, shell_execute_code)
    }

    fn persist_refresh_token(&self, refresh_token: &str) -> Result<(), AuthFailure> {
        let parent = self
            .inner
            .refresh_path
            .parent()
            .ok_or(AuthFailure::Storage)?;
        fs::create_dir_all(parent).map_err(|_| AuthFailure::Storage)?;
        crate::secrets::store(&self.inner.refresh_path, refresh_token.as_bytes())
            .ok_or(AuthFailure::Storage)
    }

    fn remove_refresh_token(&self) -> Result<(), AuthFailure> {
        match fs::remove_file(&self.inner.refresh_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(AuthFailure::Storage),
        }
    }

    /// Saves the token of a refresh. False when the disk did not take it.
    ///
    /// The atomic write puts the new token in place of the old one in a single rename, so a crash
    /// leaves one of the two and never none. If it is the old one, the server still takes it: Supabase
    /// accepts the direct parent of the active token, for exactly this case. An older token counts as
    /// stolen and ends the session, so a file that was already behind is removed instead.
    /// https://supabase.com/docs/guides/auth/sessions (refresh token reuse detection)
    fn persist_rotated_refresh_token(&self, refresh_token: &str, file_was_behind: bool) -> bool {
        if self.persist_refresh_token(refresh_token).is_ok()
            || self.persist_refresh_token(refresh_token).is_ok()
        {
            return true;
        }
        crate::log_warn!(
            "account",
            "refresh_token_not_saved",
            "account refresh token could not be saved; it is kept in memory",
            code = "ACCOUNT_TOKEN_SAVE_FAILED"
        );
        if file_was_behind && self.remove_refresh_token().is_err() {
            crate::log_warn!(
                "account",
                "refresh_token_remove_failed",
                "account refresh token removal failed",
                code = "ACCOUNT_TOKEN_REMOVE_FAILED"
            );
        }
        false
    }

    fn snapshot(&self, state_override: Option<&'static str>) -> AccountUiStatus {
        match self.inner.session.lock() {
            Ok(session) => self.snapshot_from_session(&session, state_override),
            Err(_) => AccountUiStatus::new(
                "service_unavailable",
                None,
                None,
                (self.inner.match_active)(),
            ),
        }
    }

    fn snapshot_from_session(
        &self,
        session: &AuthSession,
        state_override: Option<&'static str>,
    ) -> AccountUiStatus {
        let state = state_override.unwrap_or_else(|| {
            if self.inner.signing_in.load(Ordering::Acquire) {
                "signing_in"
            } else if session.access_token.is_some() {
                "signed_in"
            } else {
                "signed_out"
            }
        });
        AccountUiStatus::new(
            state,
            session.display_name.clone(),
            session.avatar_url.clone(),
            (self.inner.match_active)(),
        )
        // A saved token that cannot be read yet is still a saved token, for a few tries.
        .with_gate(self.gate_ui(
            session.refresh_token.is_some()
                || (1..TOKEN_READ_TRIES).contains(&session.read_failures),
        ))
    }

    /// The lock-free "outputs may run" flag. Always true when the gate is disabled.
    #[cfg(test)]
    pub(crate) fn gate_open_flag(&self) -> Arc<AtomicBool> {
        self.inner.gate_open.clone()
    }

    fn gate_mem(&self) -> std::sync::MutexGuard<'_, GateMem> {
        let mut mem = match self.inner.gate.lock() {
            Ok(mem) => mem,
            Err(poisoned) => poisoned.into_inner(),
        };
        // A record that cannot be read now is read again at the next call: "never verified" would
        // close the gate for a player who is offline.
        let path = self
            .inner
            .refresh_path
            .with_file_name(account_gate::GATE_RECORD_FILE);
        if !mem.loaded && crate::secrets::load(&path).is_ok() {
            mem.record = self.inner.gate_store.load();
            mem.persisted_high_water = mem.record.high_water_at;
            mem.loaded = true;
        }
        mem
    }

    /// Evaluate the gate for the status view and publish `gate_open`. `None` when disabled.
    fn gate_ui(&self, has_token: bool) -> Option<GateUi> {
        if !self.inner.gate_enabled {
            return None;
        }
        let match_active = (self.inner.match_active)();
        let now = unix_now();
        let mut mem = self.gate_mem();
        let outcome = account_gate::evaluate_gate(&GateInput {
            has_token,
            last_verified_at: mem.record.last_verified_at,
            high_water_at: mem.record.high_water_at,
            now,
            probe: mem.probe,
            match_active,
            validity_secs: account_gate::OFFLINE_VALIDITY_SECS,
        });
        mem.record.observe(now);
        drop(mem);
        self.inner.gate_open.store(outcome.open, Ordering::Release);
        Some(GateUi {
            state: outcome.state.as_str(),
            open: outcome.open,
            lock_pending: outcome.lock_pending,
            days_left: outcome.days_left,
            network_needed: outcome.network_needed,
            match_active,
        })
    }

    /// Record what the last online check said. A successful check also stamps the validity record
    /// (written only on success, never on a failed or offline attempt).
    fn note_probe(&self, probe: Probe) {
        if !self.inner.gate_enabled {
            return;
        }
        let now = unix_now();
        let mut mem = self.gate_mem();
        mem.probe = probe;
        if probe == Probe::Verified {
            mem.record.verified(now);
            mem.loaded = true;
            let record = mem.record;
            mem.persisted_high_water = record.high_water_at;
            drop(mem);
            if !self.inner.gate_store.save(record) {
                crate::log_warn!(
                    "account",
                    "gate_record_not_saved",
                    "Account validity record could not be saved"
                );
            }
        }
    }

    /// Periodic call from the refresh loop: keeps the clock high-water mark moving so a wound-back
    /// system clock cannot extend validity across a restart. No-op when disabled.
    fn gate_tick(&self) {
        if !self.inner.gate_enabled {
            return;
        }
        let now = unix_now();
        let mut mem = self.gate_mem();
        mem.record.observe(now);
        if mem.record.high_water_at >= mem.persisted_high_water + HIGH_WATER_PERSIST_STEP_SECS
            && mem.record.last_verified_at.is_some()
        {
            let record = mem.record;
            mem.persisted_high_water = record.high_water_at;
            drop(mem);
            let _ = self.inner.gate_store.save(record);
        }
    }

    /// The server ended the session, so its offline validity ends too. The probe keeps the reason.
    fn gate_forget_verification(&self) {
        if !self.inner.gate_enabled {
            return;
        }
        let mut mem = self.gate_mem();
        mem.record.last_verified_at = None;
        mem.loaded = true;
        drop(mem);
        self.inner.gate_store.remove();
    }

    /// Sign-out: forget the validity record, in memory and on disk.
    fn gate_forget(&self) {
        if !self.inner.gate_enabled {
            return;
        }
        let mut mem = self.gate_mem();
        mem.record = GateRecord::default();
        mem.loaded = true;
        mem.persisted_high_water = 0;
        mem.probe = Probe::NotAttempted;
        drop(mem);
        self.inner.gate_store.remove();
    }
}

struct SigningInGuard<'a>(&'a AtomicBool);

impl Drop for SigningInGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl TokenResponse {
    fn into_session(self) -> AuthSession {
        let metadata = self.user.and_then(|user| user.user_metadata);
        let display_name = metadata.as_ref().and_then(|metadata| {
            metadata
                .full_name
                .as_ref()
                .filter(|name| !name.trim().is_empty())
                .or_else(|| {
                    metadata
                        .name
                        .as_ref()
                        .filter(|name| !name.trim().is_empty())
                })
                .cloned()
        });
        let avatar_url = metadata.as_ref().and_then(|metadata| {
            metadata
                .avatar_url
                .as_ref()
                .or(metadata.picture.as_ref())
                .filter(|url| url.starts_with("https://"))
                .cloned()
        });
        let expires_at = SystemTime::now().checked_add(Duration::from_secs(self.expires_in));
        AuthSession {
            loaded: true,
            read_failures: 0,
            unsaved: false,
            access_token: Some(SecretString::new(self.access_token)),
            refresh_token: Some(SecretString::new(self.refresh_token)),
            expires_at,
            display_name,
            avatar_url,
        }
    }
}

fn parse_token_response(body: &[u8]) -> Result<TokenResponse, AuthFailure> {
    let tokens: TokenResponse =
        serde_json::from_slice(body).map_err(|_| AuthFailure::InvalidResponse)?;
    if tokens.access_token.is_empty() || tokens.refresh_token.is_empty() || tokens.expires_in == 0 {
        return Err(AuthFailure::InvalidResponse);
    }
    if SystemTime::now()
        .checked_add(Duration::from_secs(tokens.expires_in))
        .is_none()
    {
        return Err(AuthFailure::InvalidResponse);
    }
    Ok(tokens)
}

fn new_pkce_verifier() -> Option<SecretString> {
    let mut random = [0u8; 32];
    getrandom::getrandom(&mut random).ok()?;
    Some(SecretString::new(URL_SAFE_NO_PAD.encode(random)))
}

fn new_state() -> Option<SecretString> {
    let mut random = [0u8; 32];
    getrandom::getrandom(&mut random).ok()?;
    Some(SecretString::new(URL_SAFE_NO_PAD.encode(random)))
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// The saved app language, so the web sign-in page opens in it. English when nothing readable is saved.
fn app_language(data_dir: &std::path::Path) -> &'static str {
    match crate::intake::load_settings(data_dir)["locale"].as_str() {
        Some("th") => "th",
        _ => "en",
    }
}

fn authorization_url(port: u16, challenge: &str, state: &str, lang: &str) -> String {
    // All four values are URL-safe: a number, a two-letter code and two base64url strings.
    format!("{WEB_LOGIN_URL}?port={port}&lang={lang}&state={state}&challenge={challenge}")
}

fn bind_loopback() -> Result<tiny_http::Server, AuthFailure> {
    tiny_http::Server::http("127.0.0.1:0").map_err(|_| AuthFailure::Callback)
}

fn callback_path(url: &str) -> bool {
    url.split(['?', '#']).next() == Some("/callback")
}

fn wait_for_callback(
    server: tiny_http::Server,
    state: SecretString,
    deadline: Instant,
    cancel_epoch: u64,
    cancel_signal: &AtomicU64,
) -> Result<SecretString, AuthFailure> {
    let mut gate = CallbackGate::new(state);
    loop {
        if cancel_signal.load(Ordering::Acquire) != cancel_epoch {
            log_callback_failure(AuthFailure::Cancelled, gate.last_failure);
            return Err(AuthFailure::Cancelled);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            log_callback_failure(AuthFailure::Callback, gate.last_failure);
            return Err(AuthFailure::Callback);
        }
        let request = match server.recv_timeout(remaining.min(CALLBACK_POLL)) {
            Ok(request) => request,
            Err(_) => {
                log_callback_failure(AuthFailure::Transport, gate.last_failure);
                return Err(AuthFailure::Transport);
            }
        };
        let Some(request) = request else {
            continue;
        };
        if !request
            .remote_addr()
            .is_some_and(|address| address.ip().is_loopback())
        {
            let _ = request.respond(response(403, CALLBACK_ERROR_PAGE));
            continue;
        }
        if !callback_path(request.url()) {
            let _ = request.respond(response(400, CALLBACK_NOT_FOUND_PAGE));
            continue;
        }
        if request.method() != &tiny_http::Method::Get {
            let _ = request.respond(response(405, CALLBACK_ERROR_PAGE));
            continue;
        }
        match callback_decision(&mut gate, request.url()) {
            CallbackDecision::Accepted(code) => {
                let _ = request.respond(response(200, CALLBACK_OK_PAGE));
                return Ok(code);
            }
            CallbackDecision::Rejected => {
                let _ = request.respond(response(400, CALLBACK_ERROR_PAGE));
                continue;
            }
        }
    }
}

fn log_callback_failure(auth_failure: AuthFailure, callback_failure: Option<CallbackFailure>) {
    account_log(
        crate::logging::Level::Warn,
        "callback_failed",
        "Account sign-in callback failed",
        one_log_field(
            "reason",
            Value::String(callback_failure_category(auth_failure, callback_failure).to_owned()),
        ),
    );
}

fn response(status: u16, body: &'static str) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let content_type = tiny_http::Header::from_bytes(
        b"Content-Type" as &[u8],
        b"text/html; charset=utf-8" as &[u8],
    )
    .expect("static response header");
    let cache_control = tiny_http::Header::from_bytes(b"Cache-Control", b"no-store")
        .expect("static response header");
    let referrer_policy = tiny_http::Header::from_bytes(b"Referrer-Policy", b"no-referrer")
        .expect("static response header");
    tiny_http::Response::from_string(body)
        .with_status_code(tiny_http::StatusCode(status))
        .with_header(content_type)
        .with_header(cache_control)
        .with_header(referrer_policy)
}

impl CallbackGate {
    fn new(expected_state: SecretString) -> Self {
        Self {
            expected_state,
            consumed: false,
            last_failure: None,
        }
    }

    fn accept(&mut self, url: &str) -> Result<SecretString, CallbackFailure> {
        if self.consumed {
            return Err(CallbackFailure::AlreadyConsumed);
        }
        let code = match parse_callback(url, self.expected_state.expose()) {
            Ok(code) => code,
            Err(failure) => {
                if self.last_failure.is_none() {
                    self.last_failure = Some(failure);
                }
                return Err(failure);
            }
        };
        self.consumed = true;
        Ok(code)
    }
}

fn callback_decision(gate: &mut CallbackGate, url: &str) -> CallbackDecision {
    if !callback_path(url) {
        return CallbackDecision::Rejected;
    }
    match gate.accept(url) {
        Ok(code) => CallbackDecision::Accepted(code),
        Err(_) => CallbackDecision::Rejected,
    }
}

fn parse_callback(url: &str, expected_state: &str) -> Result<SecretString, CallbackFailure> {
    if url.contains('#') {
        return Err(CallbackFailure::Fragment);
    }
    let (path, query) = url.split_once('?').ok_or(CallbackFailure::Path)?;
    if path != "/callback" {
        return Err(CallbackFailure::Path);
    }
    let mut code: Option<String> = None;
    let mut redirect_state: Option<String> = None;
    let mut provider_rejected = false;
    for pair in query.split('&') {
        let (raw_name, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let name = percent_decode(raw_name).ok_or(CallbackFailure::Malformed)?;
        match name.as_str() {
            "code" => {
                if code.is_some() {
                    return Err(CallbackFailure::Malformed);
                }
                code = Some(percent_decode(raw_value).ok_or(CallbackFailure::Malformed)?);
            }
            "s" => {
                if redirect_state.is_some() {
                    return Err(CallbackFailure::Malformed);
                }
                redirect_state = Some(percent_decode(raw_value).ok_or(CallbackFailure::Malformed)?);
            }
            "error" => provider_rejected = true,
            _ => return Err(CallbackFailure::Malformed),
        }
    }
    if provider_rejected {
        return Err(CallbackFailure::ProviderRejected);
    }
    let code = code
        .filter(|code| !code.is_empty() && code.len() <= 4096)
        .ok_or(CallbackFailure::MissingCode)?;
    let redirect_state = redirect_state.ok_or(CallbackFailure::MissingState)?;
    if !constant_time_eq(redirect_state.as_bytes(), expected_state.as_bytes()) {
        return Err(CallbackFailure::StateMismatch);
    }
    Ok(SecretString::new(code))
}

fn percent_decode(value: &str) -> Option<String> {
    let input = value.as_bytes();
    let mut output = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        match input[index] {
            b'+' => output.push(b' '),
            b'%' => {
                let high = *input.get(index + 1)?;
                let low = *input.get(index + 2)?;
                output.push((hex_value(high)? << 4) | hex_value(low)?);
                index += 2;
            }
            byte => output.push(byte),
        }
        index += 1;
    }
    String::from_utf8(output).ok()
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let mut difference = left.len() ^ right.len();
    let max = left.len().max(right.len());
    for index in 0..max {
        difference |= usize::from(
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0),
        );
    }
    difference == 0
}

/// True only when the access token is readable and lists its sign-in methods without `password`.
/// Anything unreadable keeps the session: a parsing surprise must not sign every player out.
fn token_subject(access_token: &str) -> Option<String> {
    let part = access_token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(part).ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    claims.get("sub")?.as_str().map(str::to_owned)
}

fn signed_in_without_password(access_token: &str) -> bool {
    let claims = access_token
        .split('.')
        .nth(1)
        .and_then(|part| URL_SAFE_NO_PAD.decode(part).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    claims
        .as_ref()
        .and_then(|claims| claims.get("amr"))
        .and_then(Value::as_array)
        .is_some_and(|methods| {
            !methods.is_empty()
                && methods
                    .iter()
                    .all(|entry| entry.get("method").and_then(Value::as_str) != Some("password"))
        })
}

#[cfg(any(windows, test))]
fn utf16_nul_terminated(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn browser_open_fields(opened: bool, shell_execute_code: Option<i32>) -> Map<String, Value> {
    let mut fields = one_log_field(
        "result",
        Value::String(if opened { "ok" } else { "failed" }.to_owned()),
    );
    if !opened {
        if let Some(code) = shell_execute_code {
            fields.insert("shell_execute_return_code".to_owned(), Value::from(code));
        }
    }
    fields
}

fn token_exchange_fields(http_status: u16) -> Map<String, Value> {
    one_log_field("http_status", Value::from(http_status))
}

#[cfg(windows)]
#[cfg_attr(test, allow(dead_code))]
fn open_system_browser(url: &str, shell_execute_code: &mut Option<i32>) -> bool {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide_url = utf16_nul_terminated(url);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide_url.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    }
    .0 as isize;
    if result > 32 {
        true
    } else {
        *shell_execute_code = Some(result as i32);
        false
    }
}

#[cfg(not(windows))]
fn open_system_browser(_url: &str, _shell_execute_code: &mut Option<i32>) -> bool {
    false
}

fn post_json(path: &str, body: &[u8], bearer: Option<&str>) -> Result<HttpResponse, AuthFailure> {
    post(path, body, bearer, DEFAULT_LIMITS)
}

/// The proxy of the signed-in Windows user, like the browser half of the sign-in. The proxy only
/// carries the connection: every request is HTTPS to the one account host, with the normal certificate
/// checks, so a proxy cannot read or change it.
#[cfg(windows)]
const ACCOUNT_PROXY_MODE: windows::Win32::Networking::WinHttp::WINHTTP_ACCESS_TYPE =
    windows::Win32::Networking::WinHttp::WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;

/// The WinHTTP session of every account call. Null on failure.
#[cfg(windows)]
fn open_http_session() -> *mut std::ffi::c_void {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Networking::WinHttp::WinHttpOpen;
    unsafe {
        WinHttpOpen(
            w!("Kohbor"),
            ACCOUNT_PROXY_MODE,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    }
}

#[cfg(windows)]
fn post(
    path: &str,
    body: &[u8],
    bearer: Option<&str>,
    limits: HttpLimits,
) -> Result<HttpResponse, AuthFailure> {
    use std::ffi::c_void;
    use std::ptr;
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpenRequest, WinHttpQueryDataAvailable,
        WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_RETRY_AFTER,
        WINHTTP_QUERY_STATUS_CODE,
    };

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // Log-safe class of a failure on the way: never the address, the headers or the body.
    let unreachable = |error: windows::core::Error| {
        AuthFailure::Unreachable(crate::hero_stats::transport::failure_class(
            error.code().0 as u32 & 0xFFFF,
        ))
    };
    let session = open_http_session();
    if session.is_null() {
        return Err(AuthFailure::Transport);
    }
    let session = Handle(session);
    unsafe {
        WinHttpSetTimeouts(session.0, 10_000, 10_000, limits.send_ms, limits.receive_ms)
            .map_err(|_| AuthFailure::Transport)?;
    }
    let host = wide(SUPABASE_HOST);
    let connection = unsafe { WinHttpConnect(session.0, PCWSTR(host.as_ptr()), 443, 0) };
    if connection.is_null() {
        return Err(AuthFailure::Transport);
    }
    let connection = Handle(connection);
    let method = wide("POST");
    let path = wide(path);
    let request = unsafe {
        WinHttpOpenRequest(
            connection.0,
            PCWSTR(method.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if request.is_null() {
        return Err(AuthFailure::Transport);
    }
    let request = Handle(request);
    let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_le_bytes();
    unsafe {
        WinHttpSetOption(
            Some(request.0 as *const c_void),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(redirect_policy.as_slice()),
        )
        .map_err(|_| AuthFailure::Transport)?;
    }
    let mut headers =
        format!("Content-Type: application/json\r\napikey: {SUPABASE_PUBLISHABLE_KEY}\r\n");
    if let Some(bearer) = bearer {
        headers.push_str("Authorization: Bearer ");
        headers.push_str(bearer);
        headers.push_str("\r\n");
    }
    let headers: Vec<u16> = headers.encode_utf16().collect();
    let body_length = u32::try_from(body.len()).map_err(|_| AuthFailure::InvalidResponse)?;
    let body_pointer = if body.is_empty() {
        None
    } else {
        Some(body.as_ptr().cast::<c_void>())
    };
    unsafe {
        WinHttpSendRequest(
            request.0,
            Some(&headers),
            body_pointer,
            body_length,
            body_length,
            0,
        )
        .map_err(unreachable)?;
        WinHttpReceiveResponse(request.0, ptr::null_mut()).map_err(unreachable)?;
    }
    let mut status = 0u32;
    let mut status_bytes = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast::<c_void>()),
            &mut status_bytes,
            ptr::null_mut(),
        )
        .map_err(unreachable)?;
    }
    let status = u16::try_from(status).map_err(|_| AuthFailure::InvalidResponse)?;
    let mut retry = 0u32;
    let mut retry_bytes = std::mem::size_of::<u32>() as u32;
    // Absent or written as a date: unknown.
    let retry_after = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_RETRY_AFTER | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut retry as *mut u32).cast::<c_void>()),
            &mut retry_bytes,
            ptr::null_mut(),
        )
    }
    .is_ok()
    .then(|| u64::from(retry));
    if !(200..300).contains(&status) && !limits.read_error_body {
        // In particular, never expose an Auth error response body.
        return Ok(HttpResponse {
            status,
            body: Vec::new(),
            retry_after,
        });
    }
    let mut response_body = Vec::new();
    loop {
        let mut available = 0u32;
        unsafe {
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(unreachable)?;
        }
        if available == 0 {
            break;
        }
        if response_body.len().saturating_add(available as usize) > limits.max_response {
            return Err(AuthFailure::InvalidResponse);
        }
        let mut chunk = vec![0u8; available as usize];
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                available,
                &mut read,
            )
            .map_err(unreachable)?;
        }
        chunk.truncate(read as usize);
        response_body.extend_from_slice(&chunk);
    }
    Ok(HttpResponse {
        status,
        body: response_body,
        retry_after,
    })
}

#[cfg(not(windows))]
fn post(
    _path: &str,
    _body: &[u8],
    _bearer: Option<&str>,
    _limits: HttpLimits,
) -> Result<HttpResponse, AuthFailure> {
    Err(AuthFailure::Transport)
}

fn revoke_local_session(access_token: &str) {
    if post_json("/auth/v1/logout?scope=local", &[], Some(access_token)).is_err() {
        crate::log_warn!(
            "account",
            "server_logout_failed",
            "server logout request failed",
            code = "ACCOUNT_LOGOUT_REQUEST_FAILED"
        );
    }
}

#[tauri::command]
pub(crate) async fn account_status(
    auth: tauri::State<'_, SupabaseAuth>,
    retry: Option<bool>,
) -> CommandResult<AccountUiStatus> {
    let service = auth.inner().clone();
    let fallback = service.clone();
    if retry == Some(true) {
        service.retry_now();
    }
    let status = tauri::async_runtime::spawn_blocking(move || service.status())
        .await
        .unwrap_or_else(|_| fallback.snapshot(Some("service_unavailable")));
    Ok(status)
}

#[tauri::command]
pub(crate) async fn account_sign_in(
    auth: tauri::State<'_, SupabaseAuth>,
) -> CommandResult<AccountUiStatus> {
    let service = auth.inner().clone();
    let fallback = service.clone();
    let status = tauri::async_runtime::spawn_blocking(move || service.sign_in())
        .await
        .unwrap_or_else(|_| fallback.snapshot(Some("service_unavailable")));
    Ok(status)
}

/// Signed out behind the gate, the control window becomes a small frameless sign-in window; once the
/// gate opens it gets its frame and size back. `compact` comes from the gate screen being shown.
#[tauri::command]
pub(crate) fn account_window(window: tauri::WebviewWindow, compact: bool) -> CommandResult<()> {
    if window.label() == "control" && set_login_window(&window, compact).is_none() {
        return Err("ACCOUNT_WINDOW_FAILED".to_owned().into());
    }
    Ok(())
}

pub(crate) fn set_login_window(window: &tauri::WebviewWindow, compact: bool) -> Option<()> {
    static COMPACT: AtomicBool = AtomicBool::new(false);
    if COMPACT.swap(compact, Ordering::AcqRel) == compact {
        return Some(());
    }
    if compact {
        window.unmaximize().ok()?;
        window.set_min_size(None::<tauri::LogicalSize<f64>>).ok()?;
        window.set_decorations(false).ok()?;
        window.set_resizable(false).ok()?;
        window
            .set_size(tauri::LogicalSize::new(500.0, 630.0))
            .ok()?;
    } else {
        window.set_decorations(true).ok()?;
        window.set_resizable(true).ok()?;
        window
            .set_size(tauri::LogicalSize::new(1420.0, 760.0))
            .ok()?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(1280.0, 720.0)))
            .ok()?;
    }
    window.center().ok()
}

/// The close button of the frameless sign-in window: the same request as the normal title bar.
#[tauri::command]
pub(crate) fn account_window_close(window: tauri::WebviewWindow) -> CommandResult<()> {
    window
        .close()
        .map_err(|_| "ACCOUNT_WINDOW_FAILED".to_owned().into())
}

/// The frameless window has no title bar: dragging its background moves it. A command of our own, so
/// the page gets no window permission.
#[tauri::command]
pub(crate) fn account_window_drag(window: tauri::WebviewWindow) -> CommandResult<()> {
    window
        .start_dragging()
        .map_err(|_| "ACCOUNT_WINDOW_FAILED".to_owned().into())
}

/// Before the first paint: a gate build with no stored session starts as the small window.
pub(crate) fn start_as_login_window(app: &tauri::App, auth: &SupabaseAuth) {
    if auth.inner.gate_enabled && !auth.inner.refresh_path.exists() {
        if let Some(window) = tauri::Manager::get_webview_window(app, "control") {
            let _ = set_login_window(&window, true);
        }
    }
}

#[tauri::command]
pub(crate) fn account_cancel_sign_in(auth: tauri::State<'_, SupabaseAuth>) {
    auth.cancel_sign_in();
}

#[tauri::command]
pub(crate) async fn account_sign_out(auth: tauri::State<'_, SupabaseAuth>) -> CommandResult<()> {
    let service = auth.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.sign_out())
        .await
        .map_err(|_| "ACCOUNT_SIGN_OUT_FAILED".to_owned())?
        .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    #[test]
    fn account_commands_have_no_string_error() {
        crate::command_error::assert_no_string_error_commands(
            "account_supabase.rs",
            include_str!("account_supabase.rs"),
        );
    }

    use super::{
        bind_loopback, browser_open_fields, callback_decision, callback_failure_category,
        new_pkce_verifier, parse_callback, pkce_challenge, utf16_nul_terminated, AuthFailure,
        AuthSession, CallbackDecision, CallbackFailure, CallbackGate, SecretString, SupabaseAuth,
    };
    use crate::account_gate::{self, GateRecord, Probe};

    #[test]
    fn pkce_verifier_has_rfc_length_and_unreserved_charset() {
        let verifier = new_pkce_verifier().expect("system RNG");
        let value = verifier.expose();
        assert!((43..=128).contains(&value.len()));
        assert!(value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')));
    }

    #[test]
    fn pkce_challenge_matches_the_rfc_7636_s256_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn callback_rejects_a_mismatched_state() {
        assert!(matches!(
            parse_callback("/callback?code=one&s=wrong", "expected"),
            Err(CallbackFailure::StateMismatch)
        ));
    }

    #[test]
    fn callback_without_a_pkce_code_is_rejected_and_fragments_are_not_parsed() {
        assert!(matches!(
            parse_callback("/callback?s=expected#access_token=implicit", "expected"),
            Err(CallbackFailure::Fragment)
        ));
        assert!(matches!(
            parse_callback("/callback?s=expected", "expected"),
            Err(CallbackFailure::MissingCode)
        ));
        assert!(matches!(
            parse_callback("/callback?code=one&state=expected", "expected"),
            Err(CallbackFailure::Malformed)
        ));
    }

    #[test]
    fn the_browser_goes_to_the_kohbor_page_and_its_callback_matches() {
        let challenge = pkce_challenge("verifier");
        let url = super::authorization_url(49152, &challenge, "state-value", "th");
        assert!(url.starts_with("https://kohbor-site-prototype.vercel.app/login.html?port=49152&"));
        assert!(url.ends_with(&format!("&state=state-value&challenge={challenge}")));
        assert!(!url.contains("google"));
        assert!(url.contains("&lang=th&"));
    }

    #[test]
    fn the_web_page_language_follows_the_saved_app_language() {
        let dir = std::env::temp_dir().join(format!("kohbor-login-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = crate::intake::settings_path(&dir);
        let _ = std::fs::remove_file(&path);
        assert_eq!(super::app_language(&dir), "en");
        std::fs::write(&path, br#"{"locale":"th"}"#).unwrap();
        assert_eq!(super::app_language(&dir), "th");
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(super::app_language(&dir), "en");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_session_is_dropped_only_when_its_token_clearly_has_no_password_sign_in() {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let token = |claims: &str| format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims));
        assert!(super::signed_in_without_password(&token(
            r#"{"amr":[{"method":"oauth"}]}"#
        )));
        assert!(!super::signed_in_without_password(&token(
            r#"{"amr":[{"method":"password"}]}"#
        )));
        assert!(!super::signed_in_without_password(&token(r#"{"amr":[]}"#)));
        assert!(!super::signed_in_without_password(&token("{}")));
        assert!(!super::signed_in_without_password("not-a-token"));
    }

    #[test]
    fn bad_state_missing_state_and_other_paths_do_not_end_callback_wait() {
        let mut gate = CallbackGate::new(SecretString::new("expected".to_owned()));
        for invalid in [
            "/elsewhere?s=expected&code=wrong-path",
            "/callback?code=missing-s",
            "/callback?code=wrong-s&s=other",
            "/callback?s=expected",
        ] {
            assert!(matches!(
                callback_decision(&mut gate, invalid),
                CallbackDecision::Rejected
            ));
            assert!(
                !gate.consumed,
                "invalid callback must leave the listener armed"
            );
        }
        let CallbackDecision::Accepted(code) =
            callback_decision(&mut gate, "/callback?code=valid&s=expected")
        else {
            panic!("matching s and code should complete the hand-off");
        };
        assert_eq!(code.expose(), "valid");
    }

    #[test]
    fn status_and_sign_out_do_not_wait_for_the_operation_lock() {
        use std::path::PathBuf;
        use std::sync::atomic::Ordering;
        use std::sync::Arc;

        let auth = SupabaseAuth::new(PathBuf::from("unused-account-test-dir"), Arc::new(|| false));
        let _operation = auth.inner.operation.lock().expect("operation mutex");
        let cancelled_before = auth.inner.cancel_epoch.load(Ordering::Acquire);

        assert_eq!(auth.status().state, "signed_out");
        assert_eq!(auth.sign_out(), Err("ACCOUNT_SIGN_OUT_FAILED"));
        assert_eq!(
            auth.inner.cancel_epoch.load(Ordering::Acquire),
            cancelled_before + 1,
            "sign-out cancels sign-in before returning from a busy operation"
        );
    }

    #[test]
    fn callback_gate_rejects_a_second_callback() {
        let mut gate = CallbackGate::new(SecretString::new("expected".to_owned()));
        // Percent-encoded redirect state follows the same parser path as a browser redirect.
        let url = "/callback?code=first&s=ex%70ected";
        assert!(gate.accept(url).is_ok());
        assert!(matches!(
            gate.accept(url),
            Err(CallbackFailure::AlreadyConsumed)
        ));
    }

    #[test]
    fn callback_listener_binds_only_to_ipv4_loopback() {
        let server = bind_loopback().expect("loopback listener");
        let address = server.server_addr().to_ip().expect("TCP address");
        assert_eq!(address.ip(), std::net::Ipv4Addr::LOCALHOST);
    }

    #[test]
    fn system_browser_argument_is_nul_terminated_utf16_and_round_trips() {
        let url = "https://example.test/authorize?provider=google&redirect_to=http%3A%2F%2F127.0.0.1%3A43210%2Fcallback%3Fs%3Dsample&code_challenge=abc%2Bdef";
        let wide = utf16_nul_terminated(url);

        assert_eq!(wide.last(), Some(&0));
        assert!(!wide[..wide.len() - 1].contains(&0));
        assert_eq!(String::from_utf16(&wide[..wide.len() - 1]).unwrap(), url);
    }

    #[test]
    fn browser_open_log_fields_contain_only_result_and_numeric_shell_code() {
        let url = "https://example.test/authorize?provider=google&redirect_to=http%3A%2F%2F127.0.0.1%2Fcallback%3Fs%3Dprivate";
        let fields = browser_open_fields(false, Some(31));
        let serialized = serde_json::to_string(&fields).unwrap();

        assert_eq!(fields.len(), 2);
        assert_eq!(
            fields.get("result").and_then(serde_json::Value::as_str),
            Some("failed")
        );
        assert_eq!(
            fields
                .get("shell_execute_return_code")
                .and_then(serde_json::Value::as_i64),
            Some(31)
        );
        assert!(!serialized.contains(url));
        assert!(!fields.contains_key("url"));
    }

    #[test]
    fn callback_failure_categories_use_only_auth_and_callback_variants() {
        assert_eq!(
            callback_failure_category(AuthFailure::Callback, None),
            "timeout"
        );
        assert_eq!(
            callback_failure_category(AuthFailure::Cancelled, None),
            "cancelled"
        );
        assert_eq!(
            callback_failure_category(AuthFailure::Callback, Some(CallbackFailure::StateMismatch)),
            "state_mismatch"
        );
        assert_eq!(
            callback_failure_category(AuthFailure::Transport, Some(CallbackFailure::Malformed)),
            "other"
        );
    }

    // ---- Required-sign-in gate wiring (S2). Synthetic: no network, no real account. ----

    fn gate_test_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kohbor-gate-wire-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn gate_auth(
        name: &str,
        enabled: bool,
    ) -> (SupabaseAuth, std::sync::Arc<std::sync::atomic::AtomicBool>) {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let live = Arc::new(AtomicBool::new(false));
        let probe = live.clone();
        let auth = SupabaseAuth::with_gate_enabled(
            gate_test_dir(name),
            Arc::new(move || probe.load(Ordering::Acquire)),
            enabled,
        );
        (auth, live)
    }

    fn set_stored_session(auth: &SupabaseAuth, verified_days_ago: u64) {
        let mut session = auth.inner.session.lock().expect("session");
        session.loaded = true;
        session.refresh_token = Some(SecretString::new("synthetic".to_owned()));
        drop(session);
        let mut mem = auth.inner.gate.lock().expect("gate");
        mem.loaded = true;
        let mut record = GateRecord::default();
        record.verified(super::unix_now() - verified_days_ago * 86_400);
        mem.record = record;
    }

    #[test]
    fn with_the_flag_off_the_status_has_no_gate_field_and_the_gate_flag_stays_open() {
        use std::sync::atomic::Ordering;
        let (auth, _live) = gate_auth("off", false);
        let status = auth.status();
        let json = serde_json::to_value(&status).expect("serialize");
        assert!(json.get("gate").is_none(), "{json}");
        assert_eq!(status.state, "signed_out");
        assert!(auth.gate_open_flag().load(Ordering::Acquire));
        // No gate file is read or written while the flag is off.
        auth.note_probe(Probe::Verified);
        auth.gate_tick();
        let dir = std::env::temp_dir().join(format!("kohbor-gate-wire-{}-off", std::process::id()));
        assert!(!dir.join(account_gate::GATE_RECORD_FILE).exists());
    }

    #[test]
    fn with_the_flag_on_a_fresh_install_is_locked_until_sign_in() {
        use std::sync::atomic::Ordering;
        let (auth, _live) = gate_auth("fresh", true);
        let status = auth.status();
        let gate = status.gate.as_ref().expect("gate present");
        assert_eq!(gate.state, "sign_in_required");
        assert!(!gate.open && !gate.lock_pending && gate.network_needed);
        assert!(!auth.gate_open_flag().load(Ordering::Acquire));
        let json = serde_json::to_value(&status).expect("serialize");
        assert_eq!(json["gate"]["state"], "sign_in_required");
        assert!(json["gate"].get("lastVerifiedAt").is_none());
    }

    #[test]
    fn a_stored_session_inside_the_period_is_open_offline_and_outside_it_is_locked() {
        use std::sync::atomic::Ordering;
        let (auth, _live) = gate_auth("period", true);
        set_stored_session(&auth, 10);
        auth.note_probe(Probe::Unreachable);
        let gate = auth.gate_ui(true).expect("gate");
        assert_eq!(gate.state, "open_offline");
        assert_eq!(gate.days_left, Some(20));
        assert!(auth.gate_open_flag().load(Ordering::Acquire));

        set_stored_session(&auth, 31);
        let gate = auth.gate_ui(true).expect("gate");
        assert_eq!(gate.state, "verify_required");
        assert!(!gate.open);
        assert!(!auth.gate_open_flag().load(Ordering::Acquire));
    }

    #[test]
    fn a_live_match_defers_the_lock_and_blocks_sign_out_but_not_the_open_state() {
        use std::sync::atomic::Ordering;
        let (auth, live) = gate_auth("match", true);
        set_stored_session(&auth, 40);
        auth.note_probe(Probe::Unreachable);
        live.store(true, Ordering::Release);
        let gate = auth.gate_ui(true).expect("gate");
        assert_eq!(gate.state, "verify_required");
        assert!(gate.open && gate.lock_pending && gate.match_active);
        assert!(auth.gate_open_flag().load(Ordering::Acquire));
        assert_eq!(
            auth.sign_out(),
            Err("ACCOUNT_SIGN_OUT_BLOCKED_LIVE_MATCH"),
            "sign-out is refused during a match when the gate is on"
        );
        live.store(false, Ordering::Release);
        let gate = auth.gate_ui(true).expect("gate");
        assert!(!gate.open && !gate.lock_pending);
        assert!(!auth.gate_open_flag().load(Ordering::Acquire));
    }

    #[test]
    fn a_rejected_refresh_locks_the_gate_as_revoked() {
        let (auth, _live) = gate_auth("revoked", true);
        set_stored_session(&auth, 1);
        auth.note_probe(Probe::Rejected);
        let gate = auth.gate_ui(true).expect("gate");
        assert_eq!(gate.state, "session_revoked");
        assert!(!gate.open);
    }

    #[test]
    fn an_online_verification_stamps_the_record_only_on_success() {
        let (auth, _live) = gate_auth("stamp", true);
        set_stored_session(&auth, 29);
        let before = auth
            .inner
            .gate
            .lock()
            .expect("gate")
            .record
            .last_verified_at;
        auth.note_probe(Probe::Unreachable);
        auth.note_probe(Probe::Rejected);
        assert_eq!(
            auth.inner
                .gate
                .lock()
                .expect("gate")
                .record
                .last_verified_at,
            before,
            "a failed or offline attempt never moves the last-verified time"
        );
        auth.note_probe(Probe::Verified);
        let after = auth
            .inner
            .gate
            .lock()
            .expect("gate")
            .record
            .last_verified_at;
        assert!(after > before);
        let gate = auth.gate_ui(true).expect("gate");
        assert_eq!(gate.state, "open");
    }

    #[cfg(windows)]
    #[test]
    fn the_verification_survives_a_restart_and_sign_out_forgets_it() {
        let (auth, _live) = gate_auth("restart", true);
        set_stored_session(&auth, 3);
        auth.note_probe(Probe::Verified);
        let dir =
            std::env::temp_dir().join(format!("kohbor-gate-wire-{}-restart", std::process::id()));
        // A new process-like instance on the same directory reads the saved record.
        let again =
            SupabaseAuth::with_gate_enabled(dir.clone(), std::sync::Arc::new(|| false), true);
        let mem = again.gate_mem();
        assert!(mem.record.last_verified_at.is_some());
        drop(mem);
        auth.gate_forget();
        assert!(!dir.join(account_gate::GATE_RECORD_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reading_the_gate_flag_never_waits_on_a_busy_or_hung_account_operation() {
        use std::sync::atomic::Ordering;
        let (auth, _live) = gate_auth("hung", true);
        // A hung sign-in or refresh holds the operation lock for as long as it likes.
        let _operation = auth.inner.operation.lock().expect("operation");
        let flag = auth.gate_open_flag();
        let reader = std::thread::spawn(move || flag.load(Ordering::Acquire));
        let value = reader.join().expect("an atomic read cannot block or panic");
        assert!(
            !value,
            "gate on and nobody signed in: closed, read without waiting"
        );
        // The status call also returns while the operation lock is held (existing contract).
        assert!(auth.status().gate.is_some());
    }

    // ---- Keeping the saved sign-in (issue 428). Synthetic replies: no network, no real account. ----

    const OLD: &str = "synthetic-old-token";

    type Seen = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    fn reply(status: u16, body: &str) -> Result<super::HttpResponse, AuthFailure> {
        Ok(super::HttpResponse {
            status,
            body: body.as_bytes().to_vec(),
            retry_after: None,
        })
    }

    fn rotated(token: &str) -> Result<super::HttpResponse, AuthFailure> {
        reply(
            200,
            &format!(r#"{{"access_token":"a","refresh_token":"{token}","expires_in":3600}}"#),
        )
    }

    /// Answers every refresh with `answer(call number)` and records the token each one carried.
    fn answer_with(
        auth: &SupabaseAuth,
        answer: impl Fn(usize) -> Result<super::HttpResponse, AuthFailure> + Send + 'static,
    ) -> Seen {
        let seen = Seen::default();
        let log = seen.clone();
        *auth.inner.test_host.lock().unwrap() = Some(Box::new(move |path, body, _| {
            if !path.contains("grant_type=refresh_token") {
                return reply(204, "");
            }
            let body: serde_json::Value = serde_json::from_slice(body).unwrap();
            let mut log = log.lock().unwrap();
            log.push(body["refresh_token"].as_str().unwrap().to_owned());
            answer(log.len())
        }));
        seen
    }

    /// A gate build with a token saved on disk, verified `days` days ago and not loaded yet.
    #[cfg(windows)]
    fn saved_sign_in(name: &str, days: u64) -> SupabaseAuth {
        let (auth, _live) = gate_auth(name, true);
        auth.persist_refresh_token(OLD).expect("save");
        let mut record = GateRecord::default();
        record.verified(super::unix_now() - days * 86_400);
        assert!(auth.inner.gate_store.save(record));
        auth
    }

    #[cfg(windows)]
    fn token_on_disk(auth: &SupabaseAuth) -> Option<String> {
        crate::secrets::load_or_create(&auth.inner.refresh_path, || None)
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    /// Holds a file the way a virus scanner or a backup does: nobody else can open it.
    #[cfg(windows)]
    fn hold(path: &std::path::Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .expect("exclusive handle")
    }

    fn expire(auth: &SupabaseAuth) {
        auth.inner.session.lock().unwrap().expires_at = None;
    }

    fn json(auth: &SupabaseAuth) -> serde_json::Value {
        serde_json::to_value(auth.status()).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn read_error_keeps_saved_token() {
        let auth = saved_sign_in("read-error", 1);
        let seen = answer_with(&auth, |_| rotated("synthetic-new-token"));
        let held = hold(&auth.inner.refresh_path);
        let status = json(&auth);
        drop(held);
        assert!(seen.lock().unwrap().is_empty());
        assert_eq!(token_on_disk(&auth).as_deref(), Some(OLD));
        assert_eq!(
            status["gate"]["state"], "open_offline",
            "a busy file is not a sign-out"
        );
        assert_eq!(json(&auth)["state"], "signed_in", "the next poll recovers");
    }

    #[cfg(windows)]
    #[test]
    fn a_busy_validity_record_is_read_again_and_not_taken_as_never_verified() {
        let auth = saved_sign_in("busy-record", 1);
        answer_with(&auth, |_| Err(AuthFailure::Transport));
        let held = hold(
            &auth
                .inner
                .refresh_path
                .with_file_name(account_gate::GATE_RECORD_FILE),
        );
        auth.status();
        drop(held);
        assert_eq!(json(&auth)["gate"]["state"], "open_offline");
    }

    #[cfg(windows)]
    #[test]
    fn rotated_token_is_written_before_old_is_removed() {
        let auth = saved_sign_in("rotate", 1);
        let seen = answer_with(&auth, |call| rotated(&format!("synthetic-token-{call}")));
        // A folder where the temporary file goes makes every write fail, like a full disk.
        let blocker = auth.inner.refresh_path.with_extension("dpapi.tmp");
        std::fs::create_dir_all(&blocker).unwrap();
        auth.status();
        assert_eq!(
            token_on_disk(&auth).as_deref(),
            Some(OLD),
            "the direct parent of the active token is still accepted by the server"
        );
        // One more rotation: the file is now two behind, which the server treats as a stolen token.
        expire(&auth);
        auth.status();
        assert_eq!(token_on_disk(&auth), None);
        // As soon as the disk takes it, the token in memory is saved without a new request.
        std::fs::remove_dir(&blocker).unwrap();
        auth.status();
        assert_eq!(token_on_disk(&auth).as_deref(), Some("synthetic-token-2"));
        assert_eq!(*seen.lock().unwrap(), [OLD, "synthetic-token-1"]);
    }

    #[cfg(windows)]
    #[test]
    fn unknown_401_does_not_sign_out() {
        for (index, (status, body)) in [
            (401, r#"{"message":"Invalid API key"}"#),
            (401, ""),
            (400, "<html>refresh_token_not_found</html>"),
            (
                400,
                r#"{"code":400,"error_code":"bad_json","msg":"refresh_token_not_found"}"#,
            ),
            (403, r#"{"error_code":"unexpected_new_code"}"#),
            (500, r#"{"error_code":"refresh_token_not_found"}"#),
        ]
        .into_iter()
        .enumerate()
        {
            let auth = saved_sign_in(&format!("unknown-{index}"), 1);
            answer_with(&auth, move |_| reply(status, body));
            assert_eq!(
                json(&auth)["gate"]["state"],
                "open_offline",
                "{status} {body}"
            );
            assert_eq!(
                token_on_disk(&auth).as_deref(),
                Some(OLD),
                "{status} {body}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_session_the_server_calls_dead_signs_out() {
        for code in [
            "refresh_token_not_found",
            "refresh_token_already_used",
            "session_not_found",
            "session_expired",
            "user_banned",
            "user_not_found",
            "validation_failed",
        ] {
            let auth = saved_sign_in(&format!("dead-{code}"), 1);
            answer_with(&auth, move |_| {
                reply(
                    400,
                    &format!(r#"{{"code":400,"error_code":"{code}","msg":"m"}}"#),
                )
            });
            let status = json(&auth);
            assert_eq!(status["state"], "signed_out", "{code}");
            assert_eq!(status["gate"]["state"], "session_revoked", "{code}");
            assert_eq!(token_on_disk(&auth), None, "{code}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_dead_session_whose_file_cannot_be_deleted_does_not_reopen_offline() {
        let auth = saved_sign_in("dead-held", 1);
        answer_with(&auth, |_| {
            reply(400, r#"{"error_code":"session_not_found"}"#)
        });
        // Load the token first, then hold the file so that the deletion fails.
        {
            let mut session = auth.inner.session.lock().unwrap();
            session.loaded = true;
            session.refresh_token = Some(SecretString::new(OLD.to_owned()));
        }
        let held = hold(&auth.inner.refresh_path);
        assert_eq!(json(&auth)["gate"]["state"], "session_revoked");
        drop(held);
        let dir = auth.inner.refresh_path.with_file_name("");
        let again = SupabaseAuth::with_gate_enabled(dir, std::sync::Arc::new(|| false), true);
        answer_with(&again, |_| Err(AuthFailure::Transport));
        assert_eq!(json(&again)["gate"]["open"], false);
    }

    #[cfg(windows)]
    #[test]
    fn an_unreachable_service_is_not_asked_at_every_poll() {
        let auth = saved_sign_in("backoff", 1);
        let seen = answer_with(&auth, |_| Err(AuthFailure::Transport));
        for _ in 0..5 {
            assert_eq!(json(&auth)["state"], "service_unavailable");
        }
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_retry_by_the_player_does_not_wait_and_retry_after_is_kept() {
        let auth = saved_sign_in("retry", 1);
        let seen = answer_with(&auth, |_| {
            Ok(super::HttpResponse {
                status: 429,
                body: Vec::new(),
                retry_after: Some(600),
            })
        });
        auth.status();
        let (until, _) = auth.pace().wait.expect("waiting");
        assert!(until > std::time::Instant::now() + std::time::Duration::from_secs(590));
        auth.retry_now();
        auth.status();
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn the_waiting_time_grows_to_a_limit() {
        let secs = |failures, after, jitter| super::retry_delay(failures, after, jitter).as_secs();
        assert_eq!(
            [1, 2, 3, 4, 5, 6, u32::MAX].map(|failures| secs(failures, None, 0)),
            [15, 30, 60, 120, 240, 300, 300]
        );
        assert_eq!(secs(6, None, 255), 375);
        assert_eq!(secs(1, Some(90), 0), 90);
        assert_eq!(secs(1, Some(u64::MAX), 0), 3600);
    }

    #[cfg(windows)]
    #[test]
    fn a_token_that_stays_unreadable_lets_the_player_sign_in_again() {
        let auth = saved_sign_in("unreadable", 1);
        std::fs::write(&auth.inner.refresh_path, b"not a protected blob").unwrap();
        for _ in 1..super::TOKEN_READ_TRIES {
            let status = json(&auth);
            assert_eq!(status["reason"], "storage");
            assert_eq!(status["gate"]["state"], "open_offline");
        }
        let status = json(&auth);
        assert_eq!(status["state"], "signed_out");
        assert_eq!(status["gate"]["state"], "sign_in_required");
        assert!(auth.inner.refresh_path.exists(), "the file is kept");
    }

    /// A refusal without a known code must not lock the player out: neither within the 30 days nor
    /// after them can a retry help.
    #[cfg(windows)]
    #[test]
    fn an_undecided_refusal_lets_the_player_sign_in_again_and_keeps_the_old_token_until_then() {
        use std::io::{Read, Write};
        for (index, body) in [
            r#"{"error_code":"unexpected_new_code"}"#,
            r#"{"error":"invalid_grant","error_description":"m"}"#,
        ]
        .into_iter()
        .enumerate()
        {
            let auth = saved_sign_in(&format!("sign-in-again-{index}"), 40);
            let path = auth.inner.refresh_path.clone();
            *auth.inner.test_host.lock().unwrap() = Some(Box::new(move |url, _, _| {
                if url.contains("kohbor-login") {
                    rotated("synthetic-new-sign-in")
                } else {
                    reply(400, body)
                }
            }));
            assert_eq!(json(&auth)["gate"]["state"], "verify_required");
            let opened = std::sync::Arc::new(std::sync::Mutex::new(None));
            let kept = opened.clone();
            *auth.inner.test_browser.lock().unwrap() = Some(Box::new(move |url| {
                *kept.lock().unwrap() = crate::secrets::load(&path).unwrap();
                let value = |name: &str| {
                    let start = url.find(&format!("{name}=")).unwrap() + name.len() + 1;
                    url[start..].split('&').next().unwrap().to_owned()
                };
                let (port, state) = (value("port"), value("state"));
                std::thread::spawn(move || {
                    let mut page =
                        std::net::TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
                    write!(
                        page,
                        "GET /callback?s={state}&code=synthetic HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                    let _ = page.read_to_end(&mut Vec::new());
                });
            }));
            let status = serde_json::to_value(auth.sign_in()).unwrap();
            assert_eq!(
                opened.lock().unwrap().as_deref(),
                Some(OLD.as_bytes()),
                "the browser opens while the old token is still saved: {body}"
            );
            assert_eq!(status["state"], "signed_in");
            assert_eq!(status["gate"]["state"], "open");
            assert_eq!(
                token_on_disk(&auth).as_deref(),
                Some("synthetic-new-sign-in")
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn sign_out_during_a_back_off_still_ends_the_session_on_the_server() {
        let auth = saved_sign_in("sign-out-back-off", 1);
        let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = calls.clone();
        *auth.inner.test_host.lock().unwrap() = Some(Box::new(move |path, _, bearer| {
            let mut log = log.lock().unwrap();
            log.push((path.to_owned(), bearer.map(str::to_owned)));
            if log.len() == 1 {
                reply(503, "")
            } else {
                rotated("synthetic-new-token")
            }
        }));
        auth.status();
        assert!(auth.pace().wait.is_some());
        assert_eq!(auth.sign_out(), Ok(()));
        let calls = calls.lock().unwrap();
        let (path, bearer) = calls.last().unwrap();
        assert!(path.contains("/logout"));
        assert_eq!(bearer.as_deref(), Some("a"));
        assert_eq!(token_on_disk(&auth), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_failed_check_names_its_reason_and_never_the_answer() {
        let auth = saved_sign_in("reason", 40);
        answer_with(&auth, |_| reply(503, "synthetic-secret-body"));
        let status = json(&auth);
        assert_eq!(status["reason"], "service");
        assert!(!status.to_string().contains("synthetic"));
    }

    #[cfg(windows)]
    #[test]
    fn account_client_uses_user_proxy() {
        // Windows reports only the resolved proxy of a session, which is "none" on a PC without one.
        // So this pins the mode that every account call opens with; the rest is a native check.
        use windows::Win32::Networking::WinHttp::WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        assert_eq!(
            super::ACCOUNT_PROXY_MODE,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
        );
        let session = super::open_http_session();
        assert!(!session.is_null(), "this Windows accepts the mode");
        let _ = unsafe { windows::Win32::Networking::WinHttp::WinHttpCloseHandle(session) };
    }

    #[test]
    fn access_and_refresh_tokens_are_redacted_from_debug_output() {
        const ACCESS: &str = "access-token-secret-value";
        const REFRESH: &str = "refresh-token-secret-value";
        let session = AuthSession {
            access_token: Some(SecretString::new(ACCESS.to_owned())),
            refresh_token: Some(SecretString::new(REFRESH.to_owned())),
            ..AuthSession::default()
        };
        let output = format!("{session:?}");
        assert!(!output.contains(ACCESS));
        assert!(!output.contains(REFRESH));
        assert!(output.contains("[REDACTED]"));
    }
}

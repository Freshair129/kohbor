//! Opt-in own-match history from OpenDota (DEC-OVERVIEW revision 4).
//!
//! The renderer can enable or revoke consent, but cannot supply an account ID, URL, host, path,
//! or request fields. The host persists only the 32-bit account ID while consent is enabled. Match
//! IDs are reduced in memory to the same per-install HMAC used by GSI before cache serialization.

#[cfg(windows)]
use crate::hero_stats::transport::WinHttpTransport;
use crate::hero_stats::transport::{Cancellation, Endpoint, HttpResponse, TransportError};
use crate::match_history::{MatchEnd, MatchEntry, MatchResult, MatchType, MAX_ENTRIES};
use crate::util::lock;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(crate) const SETTINGS_FILE: &str = "opendota-settings.json";
pub(crate) const CACHE_FILE: &str = "opendota-history-cache.json";
pub(crate) const LEDGER_FILE: &str = "opendota-request-ledger.json";
pub(crate) const HISTORY_LIMIT: usize = 150;
pub(crate) const REQUEST_BUDGET: usize = 4;
pub(crate) const BUDGET_WINDOW_MS: u64 = 24 * 60 * 60 * 1000;
pub(crate) const BODY_LIMIT_BYTES: usize = 512 * 1024;
const SCHEMA_VERSION: u8 = 1;
const CACHE_FILE_LIMIT_BYTES: usize = 1_048_576;
// Match the OpenDota transport's 10-second overall deadline, then allow a short handoff margin.
const REPLAY_TRANSPORT_WAIT: Duration = Duration::from_secs(11);
const TRANSPORT_SLOT_POLL: Duration = Duration::from_millis(25);
// Offline assumption: OpenDota's `project` query accepts this comma-delimited field list.
const PROJECT_FIELDS: &str = "match_id,hero_id,player_slot,radiant_win,kills,deaths,assists,duration,start_time,lobby_type,game_mode";

const HISTORY_ENDPOINT: Endpoint = Endpoint {
    host: "api.opendota.com",
    body_limit: BODY_LIMIT_BYTES,
    log_module: "opendota",
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Disabled,
    Idle,
    WaitingForAccount,
    Loading,
    Merged,
    Empty,
    PrivateProfile,
    NotFound,
    RateLimited,
    BudgetExhausted,
    Offline,
    Unavailable,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    schema_version: u8,
    enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account_id: Option<u32>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: false,
            account_id: None,
        }
    }
}

impl Preferences {
    fn valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.account_id.is_none_or(|id| self.enabled && id > 0)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CachedHistory {
    schema_version: u8,
    fetched_at: u64,
    entries: Vec<MatchEntry>,
}

impl CachedHistory {
    fn valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.entries.len() <= MAX_ENTRIES
            && self.entries.iter().all(|entry| {
                entry.source == "opendota"
                    && entry.match_key.len() == 64
                    && entry
                        .match_key
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    && entry.started_at.is_some()
                    && entry.hero_id.is_some_and(|id| id > 0)
                    && entry.hero.as_deref().is_some_and(|hero| {
                        entry
                            .hero_id
                            .is_some_and(|id| hero == format!("opendota_hero_id_{id}"))
                    })
            })
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredLedger {
    schema_version: u8,
    requests_ms: Vec<u64>,
}

impl StoredLedger {
    fn load(path: &Path, now_ms: u64) -> Self {
        let parsed = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok());
        let mut ledger = match parsed {
            Some(value)
                if value.schema_version == SCHEMA_VERSION && value.requests_ms.len() <= 64 =>
            {
                value
            }
            Some(_) => Self {
                schema_version: SCHEMA_VERSION,
                requests_ms: vec![now_ms; REQUEST_BUDGET],
            },
            None if !path.exists() => Self {
                schema_version: SCHEMA_VERSION,
                requests_ms: Vec::new(),
            },
            None => Self {
                schema_version: SCHEMA_VERSION,
                requests_ms: vec![now_ms; REQUEST_BUDGET],
            },
        };
        ledger.prune(now_ms);
        ledger
    }

    fn prune(&mut self, now_ms: u64) {
        self.requests_ms
            .retain(|at| *at > now_ms || now_ms - *at < BUDGET_WINDOW_MS);
    }

    fn can_request(&self, now_ms: u64) -> bool {
        self.requests_ms
            .iter()
            .filter(|at| **at > now_ms || now_ms - **at < BUDGET_WINDOW_MS)
            .count()
            < REQUEST_BUDGET
    }
}

pub(crate) trait HistoryTransport: Send + Sync {
    fn get(&self, path: &str, cancellation: &Cancellation) -> Result<HttpResponse, TransportError>;
    fn post(
        &self,
        _path: &str,
        cancellation: &Cancellation,
    ) -> Result<HttpResponse, TransportError> {
        if cancellation.is_cancelled() {
            Err(TransportError::CancelledBeforeSend)
        } else {
            Err(TransportError::NotSent)
        }
    }
    fn cancel_request(&self, cancellation: &Cancellation) {
        cancellation.cancel();
    }
}

#[cfg(windows)]
struct NativeTransport(WinHttpTransport);

#[cfg(windows)]
impl HistoryTransport for NativeTransport {
    fn get(&self, path: &str, cancellation: &Cancellation) -> Result<HttpResponse, TransportError> {
        self.0.get_from(HISTORY_ENDPOINT, path, cancellation)
    }

    fn post(
        &self,
        path: &str,
        cancellation: &Cancellation,
    ) -> Result<HttpResponse, TransportError> {
        self.0.post_from(HISTORY_ENDPOINT, path, cancellation)
    }

    fn cancel_request(&self, cancellation: &Cancellation) {
        crate::hero_stats::transport::Transport::cancel_request(&self.0, cancellation);
    }
}

#[cfg(not(windows))]
struct NativeTransport;

#[cfg(not(windows))]
impl HistoryTransport for NativeTransport {
    fn get(
        &self,
        _path: &str,
        _cancellation: &Cancellation,
    ) -> Result<HttpResponse, TransportError> {
        Err(TransportError::NotSent)
    }
}

struct Inner {
    prefs: Preferences,
    entries: Vec<MatchEntry>,
    fetched_at: Option<u64>,
    last_attempt_at: Option<u64>,
    state: State,
    ledger: StoredLedger,
    busy: bool,
    cancellation: Option<Cancellation>,
    replay_busy: bool,
    replay_cancellation: Option<Cancellation>,
    startup_attempted: bool,
    generation: u64,
    minute_limited_until_ms: Option<u64>,
    day_limited_until_ms: Option<u64>,
}

pub(crate) struct OpenDotaService {
    dir: PathBuf,
    install_key: Option<[u8; 32]>,
    transport: Arc<dyn HistoryTransport>,
    // Writers take this before inner and release inner during file I/O.
    io: Mutex<()>,
    inner: Mutex<Inner>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReplayApiFailure {
    RateLimited,
    Offline,
    BudgetExhausted,
    Busy,
    Cancelled,
    Failed,
}

impl OpenDotaService {
    pub(crate) fn open(dir: &Path, install_key: Option<[u8; 32]>) -> Self {
        #[cfg(windows)]
        let transport: Arc<dyn HistoryTransport> =
            Arc::new(NativeTransport(WinHttpTransport::default()));
        #[cfg(not(windows))]
        let transport: Arc<dyn HistoryTransport> = Arc::new(NativeTransport);
        Self::open_with_transport(dir, install_key, transport)
    }

    fn open_with_transport(
        dir: &Path,
        install_key: Option<[u8; 32]>,
        transport: Arc<dyn HistoryTransport>,
    ) -> Self {
        let io = Mutex::new(());
        let io_guard = lock(&io);
        let prefs_path = dir.join(SETTINGS_FILE);
        let prefs_bytes = fs::read(&prefs_path).ok();
        let parsed_prefs = prefs_bytes
            .as_deref()
            .and_then(|bytes| serde_json::from_slice::<Preferences>(bytes).ok());
        let prefs = parsed_prefs.filter(Preferences::valid).unwrap_or_else(|| {
            if prefs_bytes.is_some()
                && fs::remove_file(&prefs_path)
                    .is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound)
            {
                crate::log_warn!(
                    "opendota",
                    "prefs_reset_failed",
                    "OpenDota preferences removal failed",
                    code = "OPENDOTA_PREFS_RESET_FAILED"
                );
            }
            Preferences::default()
        });
        let cache_path = dir.join(CACHE_FILE);
        let cache = fs::read(&cache_path)
            .ok()
            .filter(|bytes| bytes.len() <= CACHE_FILE_LIMIT_BYTES)
            .and_then(|bytes| serde_json::from_slice::<CachedHistory>(&bytes).ok())
            .filter(CachedHistory::valid);
        let enabled = prefs.enabled;
        let account_available = prefs.account_id.is_some();
        let (entries, fetched_at) = if enabled && account_available {
            cache
                .map(|cache| (cache.entries, Some(cache.fetched_at)))
                .unwrap_or_default()
        } else {
            if fs::remove_file(&cache_path)
                .is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound)
            {
                crate::log_warn!(
                    "opendota",
                    "cache_remove_failed",
                    "OpenDota cache removal failed",
                    code = "OPENDOTA_CACHE_REMOVE_FAILED"
                );
            }
            (Vec::new(), None)
        };
        let state = if !enabled {
            State::Disabled
        } else if !account_available {
            State::WaitingForAccount
        } else if fetched_at.is_some() {
            if entries.is_empty() {
                State::Empty
            } else {
                State::Merged
            }
        } else {
            State::Idle
        };
        let now_ms = unix_millis();
        let ledger_path = dir.join(LEDGER_FILE);
        let ledger = StoredLedger::load(&ledger_path, now_ms);
        if save_json(&ledger_path, &ledger).is_err() {
            crate::log_warn!(
                "opendota",
                "quota_ledger_save_failed",
                "OpenDota quota ledger save failed",
                code = "OPENDOTA_LEDGER_SAVE_FAILED"
            );
        }
        drop(io_guard);
        Self {
            dir: dir.to_path_buf(),
            install_key,
            transport,
            io,
            inner: Mutex::new(Inner {
                prefs,
                entries,
                fetched_at,
                last_attempt_at: None,
                state,
                ledger,
                busy: false,
                cancellation: None,
                replay_busy: false,
                replay_cancellation: None,
                startup_attempted: false,
                generation: 0,
                minute_limited_until_ms: None,
                day_limited_until_ms: None,
            }),
        }
    }

    // Test builds fail if `inner` is held while a file is written or deleted. This uses `cfg!`
    // because the startup network-surface guard scans this file up to its first test attribute.
    fn probe_inner_unlocked(&self) {
        if cfg!(test) {
            assert!(
                self.inner.try_lock().is_ok(),
                "inner must be available during persisted file I/O"
            );
        }
    }

    fn save_ledger(&self, ledger: &StoredLedger) -> std::io::Result<()> {
        self.probe_inner_unlocked();
        save_json(&self.dir.join(LEDGER_FILE), ledger)
    }

    fn save_settings(&self, prefs: &Preferences) -> std::io::Result<()> {
        self.probe_inner_unlocked();
        save_json(&self.dir.join(SETTINGS_FILE), prefs)
    }

    fn delete_settings(&self) -> std::io::Result<()> {
        self.probe_inner_unlocked();
        delete_file(&self.dir.join(SETTINGS_FILE))
    }

    fn save_cache(&self, cache: &CachedHistory) -> std::io::Result<()> {
        self.probe_inner_unlocked();
        save_json(&self.dir.join(CACHE_FILE), cache)
    }

    fn delete_cache(&self) -> std::io::Result<()> {
        self.probe_inner_unlocked();
        delete_file(&self.dir.join(CACHE_FILE))
    }

    /// A replay lookup shares the existing OpenDota request transport and persisted daily ledger,
    /// while remaining independent of the history/benchmark consent switches.
    pub(crate) fn replay_lookup(
        &self,
        match_id: &str,
        cancellation: &Cancellation,
        enabled: &std::sync::atomic::AtomicBool,
    ) -> Result<HttpResponse, ReplayApiFailure> {
        self.replay_request(match_id, false, cancellation, enabled)
    }

    pub(crate) fn replay_request(
        &self,
        match_id: &str,
        request_replay: bool,
        cancellation: &Cancellation,
        enabled: &std::sync::atomic::AtomicBool,
    ) -> Result<HttpResponse, ReplayApiFailure> {
        if !match_id.bytes().all(|byte| byte.is_ascii_digit()) || match_id.is_empty() {
            return Err(ReplayApiFailure::Failed);
        }
        let wait_started = Instant::now();
        let reserved_at = loop {
            if cancellation.is_cancelled() || !enabled.load(std::sync::atomic::Ordering::Acquire) {
                return Err(ReplayApiFailure::Cancelled);
            }
            let io = lock(&self.io);
            let mut inner = lock(&self.inner);
            if cancellation.is_cancelled() || !enabled.load(std::sync::atomic::Ordering::Acquire) {
                return Err(ReplayApiFailure::Cancelled);
            }
            if inner.busy || inner.replay_busy {
                drop(inner);
                drop(io);
                if wait_started.elapsed() >= REPLAY_TRANSPORT_WAIT {
                    return Err(ReplayApiFailure::Busy);
                }
                thread::sleep(TRANSPORT_SLOT_POLL);
                continue;
            }
            let now_ms = unix_millis();
            if inner
                .minute_limited_until_ms
                .is_some_and(|until| now_ms < until)
                || inner
                    .day_limited_until_ms
                    .is_some_and(|until| now_ms < until)
            {
                return Err(ReplayApiFailure::RateLimited);
            }
            let generation = inner.generation;
            let mut ledger = inner.ledger.clone();
            ledger.prune(now_ms);
            if !ledger.can_request(now_ms) {
                inner.ledger = ledger;
                return Err(ReplayApiFailure::BudgetExhausted);
            }
            ledger.requests_ms.push(now_ms);
            drop(inner);
            if self.save_ledger(&ledger).is_err() {
                ledger.requests_ms.retain(|at| *at != now_ms);
                let mut inner = lock(&self.inner);
                inner.ledger = ledger;
                return Err(ReplayApiFailure::Failed);
            }

            let mut inner = lock(&self.inner);
            if inner.generation != generation
                || cancellation.is_cancelled()
                || !enabled.load(std::sync::atomic::Ordering::Acquire)
            {
                ledger.requests_ms.retain(|at| *at != now_ms);
                drop(inner);
                let rollback_result = self.save_ledger(&ledger);
                let mut inner = lock(&self.inner);
                inner.ledger = ledger;
                inner.replay_busy = false;
                inner.replay_cancellation = None;
                drop(inner);
                drop(io);
                if rollback_result.is_err() {
                    crate::log_warn!(
                        "opendota",
                        "quota_ledger_save_failed",
                        "OpenDota quota ledger save failed",
                        code = "OPENDOTA_LEDGER_SAVE_FAILED"
                    );
                }
                return Err(ReplayApiFailure::Cancelled);
            }
            inner.ledger = ledger;
            inner.replay_busy = true;
            inner.replay_cancellation = Some(cancellation.clone());
            drop(inner);
            drop(io);
            break now_ms;
        };

        let path = if request_replay {
            format!("/api/request/{match_id}")
        } else {
            format!("/api/matches/{match_id}")
        };
        // Consent is checked again after reserving the ledger entry, immediately before send.
        if cancellation.is_cancelled() || !enabled.load(std::sync::atomic::Ordering::Acquire) {
            let io = lock(&self.io);
            let inner = lock(&self.inner);
            let mut ledger = inner.ledger.clone();
            ledger.requests_ms.retain(|at| *at != reserved_at);
            drop(inner);
            let save_result = self.save_ledger(&ledger);
            let mut inner = lock(&self.inner);
            inner.ledger = ledger;
            inner.replay_busy = false;
            inner.replay_cancellation = None;
            drop(inner);
            drop(io);
            if save_result.is_err() {
                crate::log_warn!(
                    "opendota",
                    "quota_ledger_save_failed",
                    "OpenDota quota ledger save failed",
                    code = "OPENDOTA_LEDGER_SAVE_FAILED"
                );
            }
            return Err(ReplayApiFailure::Cancelled);
        }
        let result = if request_replay {
            self.transport.post(&path, cancellation)
        } else {
            self.transport.get(&path, cancellation)
        };
        match result {
            Ok(response) => {
                let mut inner = lock(&self.inner);
                inner.replay_busy = false;
                inner.replay_cancellation = None;
                if response.rate_limit_remaining_minute == Some(0) {
                    inner.minute_limited_until_ms = Some(reserved_at.saturating_add(60_000));
                }
                if response.rate_limit_remaining_day == Some(0) {
                    inner.day_limited_until_ms = Some(reserved_at.saturating_add(BUDGET_WINDOW_MS));
                }
                if response.status == 429 {
                    let seconds = response
                        .retry_after
                        .as_deref()
                        .and_then(|value| value.trim().parse::<u64>().ok())
                        .unwrap_or(60)
                        .clamp(1, 86_400);
                    inner.minute_limited_until_ms =
                        Some(reserved_at.saturating_add(seconds.saturating_mul(1_000)));
                }
                Ok(response)
            }
            Err(error) => {
                if !error.reached_network() {
                    let io = lock(&self.io);
                    let inner = lock(&self.inner);
                    let mut ledger = inner.ledger.clone();
                    ledger.requests_ms.retain(|at| *at != reserved_at);
                    drop(inner);
                    let save_result = self.save_ledger(&ledger);
                    let mut inner = lock(&self.inner);
                    inner.ledger = ledger;
                    inner.replay_busy = false;
                    inner.replay_cancellation = None;
                    drop(inner);
                    drop(io);
                    if save_result.is_err() {
                        crate::log_warn!(
                            "opendota",
                            "quota_ledger_save_failed",
                            "OpenDota quota ledger save failed",
                            code = "OPENDOTA_LEDGER_SAVE_FAILED"
                        );
                    }
                } else {
                    let mut inner = lock(&self.inner);
                    inner.replay_busy = false;
                    inner.replay_cancellation = None;
                }
                Err(match error {
                    TransportError::Cancelled | TransportError::CancelledBeforeSend => {
                        ReplayApiFailure::Offline
                    }
                    TransportError::NotSent | TransportError::LocalFailure => {
                        ReplayApiFailure::Failed
                    }
                    TransportError::Network
                    | TransportError::Timeout
                    | TransportError::TooLarge => ReplayApiFailure::Offline,
                })
            }
        }
    }

    pub(crate) fn cancel_replay_request(&self, cancellation: &Cancellation) {
        cancellation.cancel();
        self.transport.cancel_request(cancellation);
    }

    pub(crate) fn prefs(&self) -> Value {
        let inner = lock(&self.inner);
        json!({"enabled": inner.prefs.enabled})
    }

    pub(crate) fn set_enabled(
        &self,
        enabled: bool,
        account_id: Option<u32>,
    ) -> Result<Value, String> {
        if enabled {
            let account_id = account_id.filter(|id| *id > 0);
            self.enable_with_account(account_id, false)?;
            return Ok(json!({"enabled": true}));
        }

        let io = lock(&self.io);
        let cancellation = {
            let mut inner = lock(&self.inner);
            inner.prefs = Preferences::default();
            inner.entries.clear();
            inner.fetched_at = None;
            inner.state = State::Disabled;
            inner.startup_attempted = true;
            inner.generation = inner.generation.wrapping_add(1);
            let cancellation = inner.cancellation.take();
            if let Some(current) = &cancellation {
                current.cancel();
            }
            cancellation
        };
        if let Some(cancellation) = cancellation {
            self.transport.cancel_request(&cancellation);
        }
        let prefs_result = self.save_settings(&Preferences::default());
        let prefs_result = if prefs_result.is_err() {
            self.delete_settings()
        } else {
            Ok(())
        };
        let cache_result = self.delete_cache();
        drop(io);
        prefs_result.map_err(|_| "OPENDOTA_SETTINGS_WRITE_FAILED")?;
        cache_result.map_err(|_| "OPENDOTA_CACHE_DELETE_FAILED")?;
        Ok(json!({"enabled": false}))
    }

    /// Attach a fresh verified account only while consent is still enabled.
    pub(crate) fn update_account_if_enabled(&self, account_id: u32) -> Result<(), String> {
        if account_id == 0 {
            return Err("OWN_ACCOUNT_UNAVAILABLE".to_owned());
        }
        self.enable_with_account(Some(account_id), true)
    }

    fn enable_with_account(
        &self,
        account_id: Option<u32>,
        only_if_enabled: bool,
    ) -> Result<(), String> {
        let io = lock(&self.io);
        let (was_enabled, previous_account_id) = {
            let inner = lock(&self.inner);
            (inner.prefs.enabled, inner.prefs.account_id)
        };
        if only_if_enabled && !was_enabled {
            return Ok(());
        }
        if was_enabled && previous_account_id == account_id {
            return Ok(());
        }
        self.delete_cache()
            .map_err(|_| "OPENDOTA_CACHE_DELETE_FAILED")?;

        let cancellation = if previous_account_id != account_id {
            let mut inner = lock(&self.inner);
            let cancellation = inner.cancellation.take();
            if let Some(cancellation) = &cancellation {
                cancellation.cancel();
            }
            inner.generation = inner.generation.wrapping_add(1);
            inner.entries.clear();
            inner.fetched_at = None;
            cancellation
        } else {
            None
        };
        if let Some(cancellation) = cancellation {
            self.transport.cancel_request(&cancellation);
        }
        let prefs = Preferences {
            schema_version: SCHEMA_VERSION,
            enabled: true,
            account_id,
        };
        let settings_result = self.save_settings(&prefs);
        if settings_result.is_ok() {
            let mut inner = lock(&self.inner);
            inner.prefs = prefs;
            inner.entries.clear();
            inner.fetched_at = None;
            inner.state = if account_id.is_some() {
                State::Idle
            } else {
                State::WaitingForAccount
            };
            inner.startup_attempted = false;
        }
        drop(io);
        settings_result.map_err(|_| "OPENDOTA_SETTINGS_WRITE_FAILED".to_owned())
    }

    pub(crate) fn entries(&self) -> Vec<MatchEntry> {
        let inner = lock(&self.inner);
        if inner.prefs.enabled {
            inner.entries.clone()
        } else {
            Vec::new()
        }
    }

    pub(crate) fn view(&self) -> Value {
        let inner = lock(&self.inner);
        self.view_locked(&inner)
    }

    pub(crate) fn refresh(&self, retry: bool) -> Value {
        let now_ms = unix_millis();
        let io = lock(&self.io);
        let (account_id, cancellation, reserved_at, generation) = {
            let mut inner = lock(&self.inner);
            if !inner.prefs.enabled {
                inner.state = State::Disabled;
                return self.view_locked(&inner);
            }
            if !retry && inner.startup_attempted {
                return self.view_locked(&inner);
            }
            if inner.busy || inner.replay_busy {
                return self.view_locked(&inner);
            }
            let Some(account_id) = inner.prefs.account_id else {
                inner.state = State::WaitingForAccount;
                return self.view_locked(&inner);
            };
            if self.install_key.is_none() {
                if !retry {
                    inner.startup_attempted = true;
                }
                inner.state = State::Unavailable;
                return self.view_locked(&inner);
            }
            let generation = inner.generation;
            let mut pruned_ledger = inner.ledger.clone();
            pruned_ledger.prune(now_ms);
            if !pruned_ledger.can_request(now_ms) {
                inner.ledger = pruned_ledger;
                if !retry {
                    inner.startup_attempted = true;
                }
                inner.state = State::BudgetExhausted;
                return self.view_locked(&inner);
            }
            let reserved_at = now_ms;
            let mut reserved_ledger = pruned_ledger.clone();
            reserved_ledger.requests_ms.push(reserved_at);
            drop(inner);
            if self.save_ledger(&reserved_ledger).is_err() {
                pruned_ledger.requests_ms.retain(|at| *at != reserved_at);
                let mut inner = lock(&self.inner);
                inner.ledger = pruned_ledger;
                if !retry {
                    inner.startup_attempted = true;
                }
                inner.state = State::Unavailable;
                return self.view_locked(&inner);
            }

            let mut inner = lock(&self.inner);
            if inner.generation != generation || !inner.prefs.enabled {
                if !inner.prefs.enabled {
                    inner.state = State::Disabled;
                }
                pruned_ledger.requests_ms.retain(|at| *at != reserved_at);
                drop(inner);
                let rollback_result = self.save_ledger(&pruned_ledger);
                let mut inner = lock(&self.inner);
                inner.ledger = pruned_ledger;
                if !inner.prefs.enabled {
                    inner.state = State::Disabled;
                }
                if !retry {
                    inner.startup_attempted = true;
                }
                let view = self.view_locked(&inner);
                drop(inner);
                drop(io);
                if rollback_result.is_err() {
                    crate::log_warn!(
                        "opendota",
                        "quota_ledger_save_failed",
                        "OpenDota quota ledger save failed",
                        code = "OPENDOTA_LEDGER_SAVE_FAILED"
                    );
                }
                return view;
            }
            inner.ledger = reserved_ledger;
            let cancellation = Cancellation::default();
            if !retry {
                inner.startup_attempted = true;
            }
            inner.last_attempt_at = Some(now_ms / 1000);
            inner.busy = true;
            inner.cancellation = Some(cancellation.clone());
            inner.state = State::Loading;
            (account_id, cancellation, reserved_at, inner.generation)
        };
        drop(io);

        let result = self.transport.get(&request_path(account_id), &cancellation);
        match result {
            Err(error) if !error.reached_network() => {
                let io = lock(&self.io);
                let mut inner = lock(&self.inner);
                if inner.generation != generation || !inner.prefs.enabled {
                    inner.busy = false;
                    inner.cancellation = None;
                    if !inner.prefs.enabled {
                        inner.state = State::Disabled;
                    }
                    return self.view_locked(&inner);
                }
                let mut ledger = inner.ledger.clone();
                ledger.requests_ms.retain(|at| *at != reserved_at);
                drop(inner);
                let save_result = self.save_ledger(&ledger);
                let mut inner = lock(&self.inner);
                inner.ledger = ledger;
                inner.busy = false;
                inner.cancellation = None;
                if inner.generation == generation && inner.prefs.enabled {
                    inner.state = State::Unavailable;
                } else if !inner.prefs.enabled {
                    inner.state = State::Disabled;
                }
                let view = self.view_locked(&inner);
                drop(inner);
                drop(io);
                if save_result.is_err() {
                    crate::log_warn!(
                        "opendota",
                        "quota_ledger_save_failed",
                        "OpenDota quota ledger save failed",
                        code = "OPENDOTA_LEDGER_SAVE_FAILED"
                    );
                }
                view
            }
            Err(_) => {
                let mut inner = lock(&self.inner);
                let current = inner.generation == generation && inner.prefs.enabled;
                inner.busy = false;
                inner.cancellation = None;
                if !current {
                    if !inner.prefs.enabled {
                        inner.state = State::Disabled;
                    }
                    return self.view_locked(&inner);
                }
                inner.state = State::Offline;
                self.view_locked(&inner)
            }
            Ok(response) => match classify_response(response, self.install_key.as_ref()) {
                Classified::Rows(entries) => {
                    let _io = lock(&self.io);
                    {
                        let mut inner = lock(&self.inner);
                        let current = inner.generation == generation && inner.prefs.enabled;
                        if !current {
                            inner.busy = false;
                            inner.cancellation = None;
                            if !inner.prefs.enabled {
                                inner.state = State::Disabled;
                            }
                            return self.view_locked(&inner);
                        }
                    }
                    let now = unix_seconds();
                    let cache = CachedHistory {
                        schema_version: SCHEMA_VERSION,
                        fetched_at: now,
                        entries: entries.clone(),
                    };
                    let save_result = self.save_cache(&cache);
                    let mut inner = lock(&self.inner);
                    let current = inner.generation == generation && inner.prefs.enabled;
                    inner.busy = false;
                    inner.cancellation = None;
                    if !current {
                        if !inner.prefs.enabled {
                            inner.state = State::Disabled;
                        }
                        return self.view_locked(&inner);
                    }
                    if save_result.is_ok() {
                        inner.entries = entries;
                        inner.fetched_at = Some(now);
                        inner.state = if inner.entries.is_empty() {
                            State::Empty
                        } else {
                            State::Merged
                        };
                    } else {
                        inner.state = State::Unavailable;
                    }
                    self.view_locked(&inner)
                }
                Classified::State(state) => {
                    let mut inner = lock(&self.inner);
                    let current = inner.generation == generation && inner.prefs.enabled;
                    inner.busy = false;
                    inner.cancellation = None;
                    if !current {
                        if !inner.prefs.enabled {
                            inner.state = State::Disabled;
                        }
                        return self.view_locked(&inner);
                    }
                    inner.state = state;
                    self.view_locked(&inner)
                }
            },
        }
    }

    pub(crate) fn clear_cache(&self) -> Result<(), String> {
        let io = lock(&self.io);
        let cancellation = {
            let mut inner = lock(&self.inner);
            inner.generation = inner.generation.wrapping_add(1);
            let cancellation = inner.cancellation.take();
            if let Some(cancellation) = &cancellation {
                cancellation.cancel();
            }
            inner.entries.clear();
            inner.fetched_at = None;
            if inner.prefs.enabled {
                inner.state = if inner.prefs.account_id.is_some() {
                    State::Idle
                } else {
                    State::WaitingForAccount
                };
            }
            cancellation
        };
        if let Some(cancellation) = cancellation {
            self.transport.cancel_request(&cancellation);
        }
        let delete_result = self.delete_cache();
        drop(io);
        delete_result.map_err(|_| "OPENDOTA_CACHE_DELETE_FAILED".to_owned())
    }

    pub(crate) fn stop_for_exit(&self) {
        let (history, replay) = {
            let mut inner = lock(&self.inner);
            inner.generation = inner.generation.wrapping_add(1);
            let history = inner.cancellation.take();
            let replay = inner.replay_cancellation.take();
            if let Some(cancellation) = &history {
                cancellation.cancel();
            }
            if let Some(cancellation) = &replay {
                cancellation.cancel();
            }
            (history, replay)
        };
        if let Some(cancellation) = history {
            self.transport.cancel_request(&cancellation);
        }
        if let Some(cancellation) = replay {
            self.transport.cancel_request(&cancellation);
        }
    }

    fn view_locked(&self, inner: &Inner) -> Value {
        let cached_entries = if inner.prefs.enabled {
            inner.entries.len()
        } else {
            0
        };
        let retry_available = inner.prefs.enabled
            && inner.prefs.account_id.is_some()
            && !inner.busy
            && !inner.replay_busy
            && inner.ledger.can_request(unix_millis());
        json!({
            "state": inner.state,
            "enabled": inner.prefs.enabled,
            "cached_entries": cached_entries,
            "fetched_at": if inner.prefs.enabled { inner.fetched_at } else { None },
            "last_attempt_at": inner.last_attempt_at,
            "retry_available": retry_available,
        })
    }
}

#[derive(Debug)]
enum Classified {
    Rows(Vec<MatchEntry>),
    State(State),
}

fn classify_response(response: HttpResponse, install_key: Option<&[u8; 32]>) -> Classified {
    if response.body.len() > BODY_LIMIT_BYTES {
        return Classified::State(State::Unavailable);
    }
    // Offline assumption: HTTP 403 or a 200 error mentioning a private profile means private;
    // HTTP 404 means no OpenDota profile. These status/body conventions were not live-verified.
    match response.status {
        403 => Classified::State(State::PrivateProfile),
        404 => Classified::State(State::NotFound),
        429 => Classified::State(State::RateLimited),
        200 if is_private_error(&response.body) => Classified::State(State::PrivateProfile),
        200 => match parse_matches(&response.body, install_key) {
            Ok(entries) => Classified::Rows(entries),
            Err(()) => Classified::State(State::Unavailable),
        },
        _ => Classified::State(State::Offline),
    }
}

fn is_private_error(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .as_object()
                .and_then(|object| object.get("error").or_else(|| object.get("message")))
                .and_then(Value::as_str)
                .map(str::to_ascii_lowercase)
        })
        .is_some_and(|message| message.contains("private") && message.contains("profile"))
}

fn parse_matches(bytes: &[u8], install_key: Option<&[u8; 32]>) -> Result<Vec<MatchEntry>, ()> {
    let rows: Vec<Value> = serde_json::from_slice(bytes).map_err(|_| ())?;
    rows.into_iter()
        .map(|row| parse_match(row, install_key.ok_or(())?))
        .collect()
}

fn parse_match(row: Value, install_key: &[u8; 32]) -> Result<MatchEntry, ()> {
    // Offline field assumptions: player_slot < 128 is Radiant, radiant_win is the match result,
    // and duration/start_time are seconds. hero_id remains numeric because no name map is pinned.
    let object = row.as_object().ok_or(())?;
    let match_id = object.get("match_id").and_then(Value::as_u64).ok_or(())?;
    let hero_id = object
        .get("hero_id")
        .and_then(Value::as_u64)
        .and_then(|id| u32::try_from(id).ok())
        .filter(|id| *id > 0)
        .ok_or(())?;
    let player_slot = object
        .get("player_slot")
        .and_then(Value::as_u64)
        .and_then(|slot| u8::try_from(slot).ok())
        .ok_or(())?;
    let radiant_win = object
        .get("radiant_win")
        .and_then(Value::as_bool)
        .ok_or(())?;
    let duration = object
        .get("duration")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(())?;
    let started_at = object.get("start_time").and_then(Value::as_u64).ok_or(())?;
    let lobby_type = object
        .get("lobby_type")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(())?;
    let game_mode = object
        .get("game_mode")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(())?;
    let radiant_player = player_slot < 128;
    let own_won = radiant_player == radiant_win;
    let end = started_at.saturating_add(u64::from(duration));
    let match_key = install_match_key_from_id(match_id, install_key);
    Ok(MatchEntry {
        match_key,
        hero: Some(format!("opendota_hero_id_{hero_id}")),
        result: Some(if own_won {
            MatchResult::Win
        } else {
            MatchResult::Loss
        }),
        end: MatchEnd::Completed,
        kills: optional_u32(object.get("kills"))?,
        deaths: optional_u32(object.get("deaths"))?,
        assists: optional_u32(object.get("assists"))?,
        duration_s: Some(duration),
        ended_at: end,
        started_at: Some(started_at),
        hero_id: Some(hero_id),
        match_type: classify_type(lobby_type, game_mode),
        source: "opendota".to_owned(),
    })
}

fn optional_u32(value: Option<&Value>) -> Result<Option<u32>, ()> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or(()),
    }
}

/// Offline assumptions: 0=normal/unranked, 5/6/7=ranked, 4/10=bot, 15=custom; the remaining
/// listed lobby values are treated as lobby or tournament-only. Unknown enum values remain unknown.
fn classify_type(lobby_type: u32, game_mode: u32) -> MatchType {
    if matches!(lobby_type, 4 | 10) {
        return MatchType::Bot;
    }
    if game_mode == 15 {
        return MatchType::Custom;
    }
    match lobby_type {
        0 => MatchType::Unranked,
        5..=7 => MatchType::Ranked,
        1 | 2 | 3 | 8 | 11 | 12 | 13 => MatchType::Lobby,
        _ => MatchType::Unknown,
    }
}

fn request_path(account_id: u32) -> String {
    let project = PROJECT_FIELDS.replace(',', "%2C");
    format!("/api/players/{account_id}/matches?limit={HISTORY_LIMIT}&project={project}")
}

/// Same HMAC-SHA-256 as `kohbor_gsi::session::keyed(key, "match", value)`. `None` is used only
/// by the standalone parser tests, whose fixture helper supplies an explicit key via the wrapper.
fn install_match_key_from_id(match_id: u64, key: &[u8; 32]) -> String {
    let mut ipad = [0x36_u8; 64];
    let mut opad = [0x5c_u8; 64];
    for (index, byte) in key.iter().enumerate() {
        ipad[index] ^= *byte;
        opad[index] ^= *byte;
    }
    let id = match_id.to_string();
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(b"match\0");
    inner.update(id.as_bytes());
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn save_json(path: &Path, value: &impl Serialize) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value).expect("serializable OpenDota file");
    if path.file_name().and_then(|name| name.to_str()) == Some(CACHE_FILE)
        && bytes.len() > CACHE_FILE_LIMIT_BYTES
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "OpenDota cache exceeds its file limit",
        ));
    }
    crate::atomic::write(path, &bytes)
}

fn delete_file(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread;

    struct FixtureTransport {
        responses: Mutex<VecDeque<Result<HttpResponse, TransportError>>>,
        paths: Mutex<Vec<String>>,
        cancels: AtomicUsize,
        tokens: Mutex<Vec<Cancellation>>,
    }

    impl FixtureTransport {
        fn new(responses: impl IntoIterator<Item = Result<HttpResponse, TransportError>>) -> Self {
            Self {
                responses: Mutex::new(responses.into_iter().collect()),
                paths: Mutex::new(Vec::new()),
                cancels: AtomicUsize::new(0),
                tokens: Mutex::new(Vec::new()),
            }
        }
    }

    impl HistoryTransport for FixtureTransport {
        fn get(
            &self,
            path: &str,
            cancellation: &Cancellation,
        ) -> Result<HttpResponse, TransportError> {
            lock(&self.paths).push(path.to_owned());
            lock(&self.tokens).push(cancellation.clone());
            lock(&self.responses)
                .pop_front()
                .unwrap_or(Err(TransportError::NotSent))
        }
        fn post(
            &self,
            path: &str,
            cancellation: &Cancellation,
        ) -> Result<HttpResponse, TransportError> {
            lock(&self.paths).push(path.to_owned());
            lock(&self.tokens).push(cancellation.clone());
            lock(&self.responses)
                .pop_front()
                .unwrap_or(Err(TransportError::NotSent))
        }
        fn cancel_request(&self, cancellation: &Cancellation) {
            cancellation.cancel();
            self.cancels.fetch_add(1, Ordering::Relaxed);
        }
    }

    struct LedgerCleanupFailureTransport {
        ledger_path: PathBuf,
    }

    impl HistoryTransport for LedgerCleanupFailureTransport {
        fn get(
            &self,
            _path: &str,
            _cancellation: &Cancellation,
        ) -> Result<HttpResponse, TransportError> {
            assert!(fs::remove_file(&self.ledger_path).is_ok());
            assert!(fs::create_dir(&self.ledger_path).is_ok());
            Err(TransportError::NotSent)
        }
    }

    struct BlockingTransport {
        started: Mutex<Option<Sender<()>>>,
        release: Mutex<Receiver<()>>,
        cancels: AtomicUsize,
        tokens: Mutex<Vec<Cancellation>>,
    }

    impl HistoryTransport for BlockingTransport {
        fn get(
            &self,
            path: &str,
            cancellation: &Cancellation,
        ) -> Result<HttpResponse, TransportError> {
            lock(&self.tokens).push(cancellation.clone());
            if path.starts_with("/api/players/") || path.starts_with("/api/matches/") {
                if let Some(started) = lock(&self.started).take() {
                    let _ = started.send(());
                }
                let _ = lock(&self.release).recv();
            }
            response(200, fixture())
        }
        fn cancel_request(&self, cancellation: &Cancellation) {
            cancellation.cancel();
            self.cancels.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("kohbor-opendota-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn response(status: u16, body: &str) -> Result<HttpResponse, TransportError> {
        Ok(HttpResponse {
            status,
            retry_after: None,
            rate_limit_remaining_minute: None,
            rate_limit_remaining_day: None,
            body: body.as_bytes().to_vec(),
        })
    }

    fn fixture() -> &'static str {
        r#"[{"match_id":8000000001,"hero_id":2,"player_slot":0,"radiant_win":true,"kills":8,"deaths":2,"assists":12,"duration":1820,"start_time":1795000000,"lobby_type":7,"game_mode":1}]"#
    }

    fn enabled_service(
        tag: &str,
        responses: impl IntoIterator<Item = Result<HttpResponse, TransportError>>,
    ) -> (OpenDotaService, Arc<FixtureTransport>, PathBuf) {
        let dir = temp_dir(tag);
        let transport = Arc::new(FixtureTransport::new(responses));
        let service = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport.clone());
        service.set_enabled(true, Some(12_345)).unwrap();
        (service, transport, dir)
    }

    #[test]
    fn enabling_without_account_waits_without_network_request() {
        let dir = temp_dir("pending-consent");
        let transport = Arc::new(FixtureTransport::new(std::iter::empty::<
            Result<HttpResponse, TransportError>,
        >()));
        let service = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport.clone());

        service.set_enabled(true, None).unwrap();
        let view = service.refresh(false);

        assert_eq!(view["state"], "waiting_for_account");
        assert_eq!(view["enabled"], true);
        assert_eq!(view["retry_available"], false);
        assert!(transport.paths.lock().unwrap().is_empty());
        let prefs: Value =
            serde_json::from_slice(&fs::read(dir.join(SETTINGS_FILE)).unwrap()).unwrap();
        assert_eq!(prefs["enabled"], true);
        assert!(prefs.get("account_id").is_none());

        let restored = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport.clone());
        assert_eq!(restored.prefs()["enabled"], true);
        assert_eq!(restored.view()["state"], "waiting_for_account");
        assert!(transport.paths.lock().unwrap().is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replay_lookup_and_request_use_the_shared_transport_ledger_without_persisting_ids() {
        let dir = temp_dir("replay-ledger");
        let transport = Arc::new(FixtureTransport::new([
            response(200, r#"{"replay_url":null}"#),
            response(202, "{}"),
        ]));
        let service = OpenDotaService::open_with_transport(&dir, None, transport.clone());
        let cancellation = Cancellation::default();
        let enabled = AtomicBool::new(true);
        assert_eq!(
            service
                .replay_lookup("9001", &cancellation, &enabled)
                .unwrap()
                .status,
            200
        );
        assert_eq!(
            service
                .replay_request("9001", true, &cancellation, &enabled)
                .unwrap()
                .status,
            202
        );
        assert_eq!(
            *lock(&transport.paths),
            vec![
                "/api/matches/9001".to_owned(),
                "/api/request/9001".to_owned()
            ]
        );
        let ledger = fs::read_to_string(dir.join(LEDGER_FILE)).unwrap();
        let stored: StoredLedger = serde_json::from_str(&ledger).unwrap();
        assert_eq!(stored.requests_ms.len(), 2);
        // A clock value in milliseconds can contain the id's digits by chance. Check that every
        // entry is a clock value (far above any match id), then look for the id in the rest.
        assert!(
            stored.requests_ms.iter().all(|at| *at >= 1_000_000_000_000),
            "{ledger}"
        );
        let mut rest: serde_json::Value = serde_json::from_str(&ledger).unwrap();
        rest.as_object_mut().unwrap().remove("requests_ms");
        assert!(!rest.to_string().contains("9001"), "{ledger}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replay_ledger_rechecks_disabled_consent_before_sending() {
        let dir = temp_dir("replay-consent-gate");
        let transport = Arc::new(FixtureTransport::new(std::iter::empty::<
            Result<HttpResponse, TransportError>,
        >()));
        let service = OpenDotaService::open_with_transport(&dir, None, transport.clone());
        let cancellation = Cancellation::default();
        let enabled = AtomicBool::new(false);
        assert_eq!(
            service.replay_lookup("9001", &cancellation, &enabled),
            Err(ReplayApiFailure::Cancelled)
        );
        assert!(transport.paths.lock().unwrap().is_empty());
        let ledger: StoredLedger =
            serde_json::from_slice(&fs::read(dir.join(LEDGER_FILE)).unwrap()).unwrap();
        assert!(ledger.requests_ms.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replay_lookup_rate_limit_headers_prevent_the_next_open_dota_call() {
        let dir = temp_dir("replay-rate-headers");
        let mut limited = response(200, r#"{"replay_url":null}"#).unwrap();
        limited.rate_limit_remaining_minute = Some(0);
        limited.rate_limit_remaining_day = Some(1);
        let transport = Arc::new(FixtureTransport::new([Ok(limited), response(202, "{}")]));
        let service = OpenDotaService::open_with_transport(&dir, None, transport.clone());
        let cancellation = Cancellation::default();
        let enabled = AtomicBool::new(true);
        assert_eq!(
            service
                .replay_lookup("9001", &cancellation, &enabled)
                .unwrap()
                .status,
            200
        );
        assert_eq!(
            service.replay_request("9001", true, &cancellation, &enabled),
            Err(ReplayApiFailure::RateLimited)
        );
        assert_eq!(lock(&transport.paths).len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn account_available_after_opt_in_is_saved_and_fetched_once() {
        let dir = temp_dir("pending-account-arrives");
        let transport = Arc::new(FixtureTransport::new([response(200, fixture())]));
        let service = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport.clone());

        service.set_enabled(true, None).unwrap();
        assert_eq!(service.refresh(false)["state"], "waiting_for_account");
        service.update_account_if_enabled(12_345).unwrap();
        assert_eq!(service.refresh(false)["state"], "merged");
        assert_eq!(service.refresh(false)["state"], "merged");

        let settings = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(settings.contains("12345"));
        assert!(!settings.contains("7656119"));
        assert_eq!(transport.paths.lock().unwrap().len(), 1);
        assert!(transport.paths.lock().unwrap()[0].starts_with("/api/players/12345/matches?"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn changed_verified_account_clears_and_refetches_without_cancelling_completed_transport() {
        let dir = temp_dir("account-change");
        let transport = Arc::new(FixtureTransport::new([
            response(200, fixture()),
            response(200, fixture()),
        ]));
        let service = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport.clone());

        service.set_enabled(true, Some(12_345)).unwrap();
        assert_eq!(service.refresh(false)["state"], "merged");
        assert!(dir.join(CACHE_FILE).exists());
        service.update_account_if_enabled(23_456).unwrap();

        assert!(service.entries().is_empty());
        assert!(!dir.join(CACHE_FILE).exists());
        assert_eq!(service.refresh(false)["state"], "merged");
        let paths = transport.paths.lock().unwrap();
        assert_eq!(paths.len(), 2);
        assert!(paths[0].starts_with("/api/players/12345/matches?"));
        assert!(paths[1].starts_with("/api/players/23456/matches?"));
        assert_eq!(transport.cancels.load(Ordering::Relaxed), 0);
        let settings = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(settings.contains("23456"));
        assert!(!settings.contains("12345"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn revoke_from_pending_clears_consent_account_and_cache() {
        let dir = temp_dir("pending-revoke");
        let transport = Arc::new(FixtureTransport::new(std::iter::empty::<
            Result<HttpResponse, TransportError>,
        >()));
        let service = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport.clone());

        service.set_enabled(true, None).unwrap();
        assert_eq!(service.refresh(false)["state"], "waiting_for_account");
        fs::write(dir.join(CACHE_FILE), b"pending cache").unwrap();
        service.set_enabled(false, None).unwrap();

        assert_eq!(service.prefs()["enabled"], false);
        assert_eq!(service.view()["state"], "disabled");
        assert!(!dir.join(CACHE_FILE).exists());
        let settings = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(!settings.contains("account_id"));
        assert!(transport.paths.lock().unwrap().is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn account_poll_after_revoke_does_not_restore_consent() {
        let dir = temp_dir("pending-revoke-account-poll");
        let transport = Arc::new(FixtureTransport::new(std::iter::empty::<
            Result<HttpResponse, TransportError>,
        >()));
        let service = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport.clone());

        service.set_enabled(true, None).unwrap();
        service.set_enabled(false, None).unwrap();
        service.update_account_if_enabled(12_345).unwrap();

        assert_eq!(service.prefs()["enabled"], false);
        assert_eq!(service.view()["state"], "disabled");
        let settings = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(!settings.contains("account_id"));
        assert!(transport.paths.lock().unwrap().is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn parses_only_projected_fields_and_hashes_match_id_before_cache_storage() {
        let entries = parse_matches(fixture().as_bytes(), Some(&[7; 32])).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].hero_id, Some(2));
        assert_eq!(entries[0].match_type, MatchType::Ranked);
        assert_eq!(entries[0].result, Some(MatchResult::Win));
        assert!(!serde_json::to_string(&entries)
            .unwrap()
            .contains("8000000001"));
        assert_eq!(
            request_path(12_345),
            format!(
                "/api/players/12345/matches?limit=150&project={}",
                PROJECT_FIELDS.replace(',', "%2C")
            )
        );
        assert_eq!(HISTORY_ENDPOINT.host, "api.opendota.com");
    }

    #[test]
    fn private_profile_empty_and_missing_profile_are_distinct_states() {
        assert!(matches!(
            classify_response(
                HttpResponse {
                    status: 403,
                    retry_after: None,
                    rate_limit_remaining_minute: None,
                    rate_limit_remaining_day: None,
                    body: vec![]
                },
                Some(&[7; 32])
            ),
            Classified::State(State::PrivateProfile)
        ));
        assert!(matches!(
            classify_response(
                HttpResponse {
                    status: 404,
                    retry_after: None,
                    rate_limit_remaining_minute: None,
                    rate_limit_remaining_day: None,
                    body: vec![]
                },
                Some(&[7; 32])
            ),
            Classified::State(State::NotFound)
        ));
        assert!(
            matches!(classify_response(HttpResponse { status: 200, retry_after: None, rate_limit_remaining_minute: None, rate_limit_remaining_day: None, body: b"[]".to_vec() }, Some(&[7; 32])), Classified::Rows(rows) if rows.is_empty())
        );
        assert!(matches!(
            classify_response(
                HttpResponse {
                    status: 200,
                    retry_after: None,
                    rate_limit_remaining_minute: None,
                    rate_limit_remaining_day: None,
                    body: br#"{"error":"Private profile"}"#.to_vec()
                },
                Some(&[7; 32])
            ),
            Classified::State(State::PrivateProfile)
        ));
    }

    #[test]
    fn startup_fetch_is_once_and_manual_retries_use_a_persistent_four_request_budget() {
        let responses = (0..5).map(|_| response(200, fixture()));
        let (service, transport, _dir) = enabled_service("budget", responses);
        assert_eq!(service.refresh(false)["state"], "merged");
        assert_eq!(service.refresh(false)["state"], "merged");
        for _ in 0..3 {
            assert_eq!(service.refresh(true)["state"], "merged");
        }
        assert_eq!(transport.paths.lock().unwrap().len(), REQUEST_BUDGET);
        assert_eq!(service.refresh(true)["state"], "budget_exhausted");
        assert_eq!(transport.paths.lock().unwrap().len(), REQUEST_BUDGET);
        assert!(transport.paths.lock().unwrap()[0].starts_with("/api/players/12345/matches?"));
    }

    #[test]
    fn a_setup_failure_before_network_io_does_not_consume_the_budget() {
        let mut responses = vec![Err(TransportError::NotSent)];
        responses.extend((0..REQUEST_BUDGET).map(|_| response(200, fixture())));
        let (service, transport, _dir) = enabled_service("pre-send", responses);
        assert_eq!(service.refresh(false)["state"], "unavailable");
        for _ in 0..REQUEST_BUDGET {
            assert_eq!(service.refresh(true)["state"], "merged");
        }
        assert_eq!(transport.paths.lock().unwrap().len(), REQUEST_BUDGET + 1);
        assert_eq!(service.refresh(true)["state"], "budget_exhausted");
    }

    #[test]
    fn revoke_removes_account_id_and_cache_without_cancelling_completed_transport() {
        let (service, transport, dir) = enabled_service("revoke", [response(200, fixture())]);
        service.refresh(false);
        assert!(dir.join(CACHE_FILE).exists());
        let settings = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(settings.contains("12345"));
        assert!(!settings.contains("7656119"));
        service.set_enabled(false, None).unwrap();
        assert!(!dir.join(CACHE_FILE).exists());
        let settings = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(!settings.contains("account_id"));
        assert_eq!(service.view()["state"], "disabled");
        assert_eq!(transport.cancels.load(Ordering::Relaxed), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn revoke_invalidates_a_late_in_flight_response() {
        let dir = temp_dir("late-revoke");
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let transport = Arc::new(BlockingTransport {
            started: Mutex::new(Some(started_tx)),
            release: Mutex::new(release_rx),
            cancels: AtomicUsize::new(0),
            tokens: Mutex::new(Vec::new()),
        });
        let service = Arc::new(OpenDotaService::open_with_transport(
            &dir,
            Some([7; 32]),
            transport.clone(),
        ));
        service.set_enabled(true, Some(12_345)).unwrap();
        let worker_service = service.clone();
        let worker = thread::spawn(move || worker_service.refresh(false));
        started_rx.recv().unwrap();
        service.set_enabled(false, None).unwrap();
        release_tx.send(()).unwrap();
        assert_eq!(worker.join().unwrap()["state"], "disabled");
        assert!(!dir.join(CACHE_FILE).exists());
        assert!(service.entries().is_empty());
        assert!(transport.cancels.load(Ordering::Relaxed) > 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn history_revoke_does_not_cancel_an_in_flight_replay_request() {
        let dir = temp_dir("history-revoke-replay-independent");
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let transport = Arc::new(BlockingTransport {
            started: Mutex::new(Some(started_tx)),
            release: Mutex::new(release_rx),
            cancels: AtomicUsize::new(0),
            tokens: Mutex::new(Vec::new()),
        });
        let service = Arc::new(OpenDotaService::open_with_transport(
            &dir,
            Some([7; 32]),
            transport.clone(),
        ));
        service.set_enabled(true, None).unwrap();
        let cancellation = Cancellation::default();
        let enabled = Arc::new(AtomicBool::new(true));
        let replay_service = service.clone();
        let replay_cancellation = cancellation.clone();
        let replay_enabled = enabled.clone();
        let replay = thread::spawn(move || {
            replay_service.replay_lookup("9001", &replay_cancellation, &replay_enabled)
        });
        started_rx.recv().unwrap();
        let in_flight = lock(&transport.tokens)[0].clone();
        service.set_enabled(false, None).unwrap();
        assert!(!in_flight.is_cancelled());
        release_tx.send(()).unwrap();
        assert_eq!(replay.join().unwrap().unwrap().status, 200);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replay_cancel_does_not_cancel_an_in_flight_history_refresh() {
        let dir = temp_dir("replay-cancel-history-independent");
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let transport = Arc::new(BlockingTransport {
            started: Mutex::new(Some(started_tx)),
            release: Mutex::new(release_rx),
            cancels: AtomicUsize::new(0),
            tokens: Mutex::new(Vec::new()),
        });
        let service = Arc::new(OpenDotaService::open_with_transport(
            &dir,
            Some([7; 32]),
            transport.clone(),
        ));
        service.set_enabled(true, Some(12_345)).unwrap();
        let history_service = service.clone();
        let history = thread::spawn(move || history_service.refresh(false));
        started_rx.recv().unwrap();
        let history_token = lock(&transport.tokens)[0].clone();
        let replay_token = Cancellation::default();
        service.cancel_replay_request(&replay_token);
        assert!(replay_token.is_cancelled());
        assert!(!history_token.is_cancelled());
        release_tx.send(()).unwrap();
        assert_eq!(history.join().unwrap()["state"], "merged");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replay_waits_briefly_for_an_in_flight_history_refresh() {
        let dir = temp_dir("replay-waits-for-history");
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let transport = Arc::new(BlockingTransport {
            started: Mutex::new(Some(started_tx)),
            release: Mutex::new(release_rx),
            cancels: AtomicUsize::new(0),
            tokens: Mutex::new(Vec::new()),
        });
        let service = Arc::new(OpenDotaService::open_with_transport(
            &dir,
            Some([7; 32]),
            transport.clone(),
        ));
        service.set_enabled(true, Some(12_345)).unwrap();
        let history_service = service.clone();
        let history = thread::spawn(move || history_service.refresh(false));
        started_rx.recv().unwrap();
        let enabled = Arc::new(AtomicBool::new(true));
        let cancellation = Cancellation::default();
        let replay_service = service.clone();
        let replay_enabled = enabled.clone();
        let replay_cancellation = cancellation.clone();
        let replay = thread::spawn(move || {
            replay_service.replay_lookup("9001", &replay_cancellation, &replay_enabled)
        });
        thread::sleep(Duration::from_millis(50));
        release_tx.send(()).unwrap();
        assert_eq!(history.join().unwrap()["state"], "merged");
        let deadline = Instant::now() + Duration::from_secs(2);
        while lock(&transport.tokens).len() < 2 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(lock(&transport.tokens).len(), 2);
        release_tx.send(()).unwrap();
        assert_eq!(replay.join().unwrap().unwrap().status, 200);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn persisted_file_io_releases_inner_for_each_operation_kind() {
        let dir = temp_dir("io-unlocked");
        let transport = Arc::new(FixtureTransport::new([response(200, fixture())]));
        let service = OpenDotaService::open_with_transport(&dir, Some([7; 32]), transport);

        assert!(service.set_enabled(true, Some(12_345)).is_ok());
        assert_eq!(service.refresh(false)["state"], "merged");
        assert!(service.clear_cache().is_ok());

        let settings_path = dir.join(SETTINGS_FILE);
        assert!(fs::remove_file(&settings_path).is_ok());
        assert!(fs::create_dir(&settings_path).is_ok());
        assert!(matches!(
            service.set_enabled(false, None),
            Err(code) if code == "OPENDOTA_SETTINGS_WRITE_FAILED"
        ));
        assert_eq!(service.prefs()["enabled"], false);
        assert_eq!(service.view()["state"], "disabled");
        assert!(service.entries().is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_history_and_replay_ledger_writes_do_not_consume_budget() {
        let (history, history_transport, history_dir) =
            enabled_service("history-ledger-write-failure", [response(200, fixture())]);
        let history_ledger_path = history_dir.join(LEDGER_FILE);
        assert!(fs::remove_file(&history_ledger_path).is_ok());
        assert!(fs::create_dir(&history_ledger_path).is_ok());

        assert_eq!(history.refresh(true)["state"], "unavailable");
        assert!(history_transport.paths.lock().unwrap().is_empty());
        assert!(lock(&history.inner).ledger.requests_ms.is_empty());
        assert!(fs::remove_dir(&history_ledger_path).is_ok());
        assert_eq!(history.refresh(true)["state"], "merged");
        assert_eq!(history_transport.paths.lock().unwrap().len(), 1);
        assert_eq!(lock(&history.inner).ledger.requests_ms.len(), 1);

        let replay_dir = temp_dir("replay-ledger-write-failure");
        let replay_transport = Arc::new(FixtureTransport::new([response(200, "{}")]));
        let replay =
            OpenDotaService::open_with_transport(&replay_dir, None, replay_transport.clone());
        let replay_ledger_path = replay_dir.join(LEDGER_FILE);
        assert!(fs::remove_file(&replay_ledger_path).is_ok());
        assert!(fs::create_dir(&replay_ledger_path).is_ok());
        let cancellation = Cancellation::default();
        let enabled = AtomicBool::new(true);

        assert_eq!(
            replay.replay_lookup("9001", &cancellation, &enabled),
            Err(ReplayApiFailure::Failed)
        );
        assert!(replay_transport.paths.lock().unwrap().is_empty());
        assert!(lock(&replay.inner).ledger.requests_ms.is_empty());
        assert!(fs::remove_dir(&replay_ledger_path).is_ok());
        let replay_result = replay.replay_lookup("9001", &cancellation, &enabled);
        assert!(replay_result.is_ok());
        assert_eq!(
            replay_result.ok().map(|response| response.status),
            Some(200)
        );
        assert_eq!(replay_transport.paths.lock().unwrap().len(), 1);
        assert_eq!(lock(&replay.inner).ledger.requests_ms.len(), 1);

        let _ = fs::remove_dir_all(history_dir);
        let _ = fs::remove_dir_all(replay_dir);
    }

    #[test]
    fn failed_ledger_cleanup_writes_still_remove_reservations_from_memory() {
        let history_dir = temp_dir("history-ledger-cleanup-failure");
        let history_transport = Arc::new(LedgerCleanupFailureTransport {
            ledger_path: history_dir.join(LEDGER_FILE),
        });
        let history =
            OpenDotaService::open_with_transport(&history_dir, Some([7; 32]), history_transport);
        assert!(history.set_enabled(true, Some(12_345)).is_ok());

        assert_eq!(history.refresh(false)["state"], "unavailable");
        let history_inner = lock(&history.inner);
        assert!(history_inner.ledger.requests_ms.is_empty());
        assert!(!history_inner.busy);
        drop(history_inner);

        let replay_dir = temp_dir("replay-ledger-cleanup-failure");
        let replay_transport = Arc::new(LedgerCleanupFailureTransport {
            ledger_path: replay_dir.join(LEDGER_FILE),
        });
        let replay = OpenDotaService::open_with_transport(&replay_dir, None, replay_transport);
        let cancellation = Cancellation::default();
        let enabled = AtomicBool::new(true);
        assert_eq!(
            replay.replay_lookup("9001", &cancellation, &enabled),
            Err(ReplayApiFailure::Failed)
        );
        let replay_inner = lock(&replay.inner);
        assert!(replay_inner.ledger.requests_ms.is_empty());
        assert!(!replay_inner.replay_busy);
        drop(replay_inner);

        let _ = fs::remove_dir_all(history_dir);
        let _ = fs::remove_dir_all(replay_dir);
    }

    #[test]
    fn account_settings_write_failure_keeps_prior_consent_but_clears_changed_account_cache() {
        let (service, _transport, dir) =
            enabled_service("account-settings-write-failure", [response(200, fixture())]);
        assert_eq!(service.refresh(false)["state"], "merged");
        let generation = lock(&service.inner).generation;
        let previous_account = lock(&service.inner).prefs.account_id;
        let settings_path = dir.join(SETTINGS_FILE);
        assert!(fs::remove_file(&settings_path).is_ok());
        assert!(fs::create_dir(&settings_path).is_ok());

        assert!(matches!(
            service.update_account_if_enabled(23_456),
            Err(code) if code == "OPENDOTA_SETTINGS_WRITE_FAILED"
        ));
        let inner = lock(&service.inner);
        assert!(inner.prefs.enabled);
        assert!(inner.prefs.account_id == previous_account);
        assert!(inner.entries.is_empty());
        assert_eq!(inner.fetched_at, None);
        assert_eq!(inner.state, State::Merged);
        assert_eq!(inner.generation, generation.wrapping_add(1));
        assert!(!dir.join(CACHE_FILE).exists());
        drop(inner);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn account_cache_delete_failure_preserves_prior_account_and_entries() {
        let (service, _transport, dir) =
            enabled_service("account-cache-delete-failure", [response(200, fixture())]);
        assert_eq!(service.refresh(false)["state"], "merged");
        let generation = lock(&service.inner).generation;
        let previous_account = lock(&service.inner).prefs.account_id;
        let cache_path = dir.join(CACHE_FILE);
        assert!(fs::remove_file(&cache_path).is_ok());
        assert!(fs::create_dir(&cache_path).is_ok());

        assert!(matches!(
            service.update_account_if_enabled(23_456),
            Err(code) if code == "OPENDOTA_CACHE_DELETE_FAILED"
        ));
        let inner = lock(&service.inner);
        assert!(inner.prefs.enabled);
        assert!(inner.prefs.account_id == previous_account);
        assert_eq!(inner.entries.len(), 1);
        assert_eq!(inner.state, State::Merged);
        assert_eq!(inner.generation, generation);
        drop(inner);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_write_failure_keeps_rows_uncommitted_and_reports_unavailable() {
        let (service, transport, dir) =
            enabled_service("cache-write-failure", [response(200, fixture())]);
        let cache_path = dir.join(CACHE_FILE);
        assert!(fs::create_dir(&cache_path).is_ok());

        assert_eq!(service.refresh(false)["state"], "unavailable");
        assert!(service.entries().is_empty());
        assert_eq!(service.view()["fetched_at"], Value::Null);
        assert_eq!(transport.paths.lock().unwrap().len(), 1);
        assert_eq!(lock(&service.inner).ledger.requests_ms.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn clear_cache_delete_failure_keeps_memory_cleared() {
        let (service, _transport, dir) =
            enabled_service("clear-cache-delete-failure", [response(200, fixture())]);
        assert_eq!(service.refresh(false)["state"], "merged");
        let generation = lock(&service.inner).generation;
        let cache_path = dir.join(CACHE_FILE);
        assert!(fs::remove_file(&cache_path).is_ok());
        assert!(fs::create_dir(&cache_path).is_ok());

        assert!(matches!(
            service.clear_cache(),
            Err(code) if code == "OPENDOTA_CACHE_DELETE_FAILED"
        ));
        let inner = lock(&service.inner);
        assert!(inner.entries.is_empty());
        assert_eq!(inner.fetched_at, None);
        assert_eq!(inner.state, State::Idle);
        assert_eq!(inner.generation, generation.wrapping_add(1));
        drop(inner);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn disable_cache_delete_failure_keeps_consent_revoked_on_disk_and_in_memory() {
        let (service, _transport, dir) =
            enabled_service("disable-cache-delete-failure", [response(200, fixture())]);
        assert_eq!(service.refresh(false)["state"], "merged");
        let cache_path = dir.join(CACHE_FILE);
        assert!(fs::remove_file(&cache_path).is_ok());
        assert!(fs::create_dir(&cache_path).is_ok());

        assert!(matches!(
            service.set_enabled(false, None),
            Err(code) if code == "OPENDOTA_CACHE_DELETE_FAILED"
        ));
        assert_eq!(service.prefs()["enabled"], false);
        assert_eq!(service.view()["state"], "disabled");
        assert!(service.entries().is_empty());
        let settings = fs::read(dir.join(SETTINGS_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Preferences>(&bytes).ok());
        assert!(settings.is_some_and(|prefs| !prefs.enabled && prefs.account_id.is_none()));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn hmac_matches_the_installation_session_key_scheme() {
        let key = [7; 32];
        let mut session = kohbor_gsi::session::SessionTracker::new(key);
        session.observe(Some("8000000001"), 1, || "test-session".to_owned());
        let expected = &session
            .current()
            .expect("a match starts a session")
            .match_key;
        assert_eq!(
            install_match_key_from_id(8_000_000_001, &key),
            expected.as_str()
        );
    }
}

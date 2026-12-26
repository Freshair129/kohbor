use super::budget::{LedgerStore, RequestLedger};
use super::cache::{freshness, CacheEntry, CacheStore, DurationEntry, Freshness, StatsCache};
use super::groups::{build_position_groups, PositionGroups};
use super::parse::{parse_durations, parse_hero_stats, parse_lane_roles, ParseError};
use super::prefs::{patch_prefs, DraftStatsPrefs, PrefsStore};
use super::request::{HeroId, LaneRole, OutgoingRequest};
use super::transport::{Cancellation, HttpResponse, Transport, TransportError, WinHttpTransport};
use super::view::{
    build_view, DataState, DraftBarInput, DraftColumnView, DraftPhase, Failure, ViewInput,
};
use super::{draft_column_rect, supported_output, Monitor};
use crate::util::lock;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::Emitter;

type HeroIdLookup = Arc<dyn Fn(&str) -> Option<u32> + Send + Sync>;

const STATE_EVENT: &str = "draft://view";
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const KEEPALIVE: Duration = Duration::from_secs(2);
const CONSENT_CHIP_DURATION: Duration = Duration::from_secs(8);
const DEFAULT_RETRY_AFTER_MS: u64 = 60 * 60 * 1000;

trait StatsStore: Send + Sync {
    fn load_prefs(&self) -> DraftStatsPrefs;
    fn save_prefs(&self, prefs: &DraftStatsPrefs) -> Result<(), String>;
    fn load_cache(&self, now_ms: u64) -> StatsCache;
    fn save_cache(&self, cache: &StatsCache) -> Result<(), String>;
    fn delete_cache(&self) -> Result<(), String>;
    fn load_ledger(&self, now_ms: u64) -> RequestLedger;
    fn save_ledger(&self, ledger: &RequestLedger) -> Result<(), String>;
}

struct FileStatsStore {
    prefs: PrefsStore,
    cache: CacheStore,
    ledger: LedgerStore,
}

impl FileStatsStore {
    fn in_data_dir(dir: &Path) -> Self {
        Self {
            prefs: PrefsStore::in_data_dir(dir),
            cache: CacheStore::in_data_dir(dir),
            ledger: LedgerStore::in_data_dir(dir),
        }
    }
}

impl StatsStore for FileStatsStore {
    fn load_prefs(&self) -> DraftStatsPrefs {
        self.prefs.load()
    }

    fn save_prefs(&self, prefs: &DraftStatsPrefs) -> Result<(), String> {
        self.prefs.save(prefs)
    }

    fn load_cache(&self, now_ms: u64) -> StatsCache {
        self.cache.load(now_ms)
    }

    fn save_cache(&self, cache: &StatsCache) -> Result<(), String> {
        self.cache.save(cache)
    }

    fn delete_cache(&self) -> Result<(), String> {
        self.cache.delete()
    }

    fn load_ledger(&self, now_ms: u64) -> RequestLedger {
        self.ledger.load(now_ms)
    }

    fn save_ledger(&self, ledger: &RequestLedger) -> Result<(), String> {
        self.ledger.save(ledger)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DraftObservation {
    pub(crate) phase: Option<DraftPhase>,
    pub(crate) admitted_session: bool,
    pub(crate) ownership_verified: bool,
    pub(crate) session_epoch: Option<u64>,
    pub(crate) age_ms: Option<u64>,
    pub(crate) own_hero_key: Option<String>,
    /// The own team from admitted GSI; `None` when unknown or ownership is not verified.
    pub(crate) own_side: Option<super::counters::Side>,
}

/// Session-local 5b data. Hero keys are consumed to build the in-memory view and never persisted,
/// logged or passed to the transport.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DraftBarObservation {
    pub(crate) available: bool,
    pub(crate) hero_keys: Vec<String>,
    /// The same identified slots with the slot side reported by 5b (memory only).
    pub(crate) slots: Vec<super::counters::IdentifiedSlot>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct MonitorState {
    monitor: Option<Monitor>,
    scale_factor: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestPurpose {
    PublicTable,
    OwnDuration { hero_id: u32, pick_generation: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RequestTicket {
    id: u64,
    consent_generation: u64,
    request: OutgoingRequest,
    purpose: RequestPurpose,
    /// Ledger timestamp written at dispatch for a table request. Removed again if the request
    /// never reached the network (STATS-002, owner decision 2026-11-22).
    ledger_at_ms: Option<u64>,
}

/// Fixed, public request kind for logs. The own hero ID and the URL query never reach the log.
fn request_kind(request: OutgoingRequest) -> &'static str {
    match request {
        OutgoingRequest::HeroStats => "hero_stats",
        OutgoingRequest::LaneRoles(LaneRole::Safe) => "lane_roles_1",
        OutgoingRequest::LaneRoles(LaneRole::Mid) => "lane_roles_2",
        OutgoingRequest::LaneRoles(LaneRole::Off) => "lane_roles_3",
        OutgoingRequest::OwnHeroDurations(_) => "own_durations",
        OutgoingRequest::BenchmarksHeroes => "benchmarks_heroes",
        OutgoingRequest::Benchmarks(..) => "benchmarks",
    }
}

fn log_fetch_failed(request: OutgoingRequest, class: &'static str, status: Option<u16>) {
    crate::log_info!(
        "draft",
        "fetch_failed",
        "draft statistics request failed",
        kind = request_kind(request),
        class = class,
        http_status = status,
        counted = !matches!(class, "setup" | "cancelled_before_send")
    );
}

struct Core {
    prefs: DraftStatsPrefs,
    store: Arc<dyn StatsStore>,
    cache: StatsCache,
    ledger: RequestLedger,
    failure: Option<Failure>,
    failed_at_ms: Option<u64>,
    http_status: Option<u16>,
    retry_after_ms: Option<u64>,
    retry_not_before_ms: Option<u64>,
    consent_generation: u64,
    cache_blocked: bool,
    refresh_pending: bool,
    table_failure_latched: bool,
    duration_failure_latched_hero: Option<String>,
    ticket_sequence: u64,
    active: Option<RequestTicket>,
    active_cancel: Option<Cancellation>,
    pick_generation: u64,
    current_pick: Option<(Option<u64>, String)>,
    last_touched_duration: Option<u32>,
    observation: DraftObservation,
    draft_bar: DraftBarObservation,
    monitor: MonitorState,
    consent_chip_until: Option<Instant>,
    view: DraftColumnView,
    /// Last logged column state, so the info log fires on change only.
    column_log: Option<ColumnLog>,
}

#[derive(Default)]
struct WriterGates {
    prefs: Mutex<()>,
    cache: Mutex<()>,
    ledger: Mutex<()>,
}

enum RequestCandidate {
    PublicTable {
        request: OutgoingRequest,
        at_ms: u64,
    },
    OwnDuration {
        hero_id: u32,
        hero_key: String,
        pick_generation: u64,
    },
}

struct CacheWrite {
    ticket: RequestTicket,
    cache: StatsCache,
    status: u16,
    bytes: usize,
}

struct ObservationCacheUpdate {
    hero_id: u32,
    cache: StatsCache,
    should_save: bool,
}

#[derive(Default)]
struct FinishWrites {
    cache: Option<CacheWrite>,
}

/// Log-safe column state: enum codes and counts only, never hero names or match data.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ColumnLog {
    shown: bool,
    reason: &'static str,
    mode: String,
    data_state: String,
    consent: bool,
    draft_bar_available: bool,
    identified: usize,
}

fn snake_code<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(code)) => code,
        _ => "unknown".to_owned(),
    }
}

/// The first reason the overlay column is hidden, or "shown".
fn column_reason(view: &DraftColumnView, consent: bool) -> &'static str {
    use super::view::{HiddenReason, Mode};
    if view.overlay.visible {
        return "shown";
    }
    match view.overlay.hidden_reason {
        Some(HiddenReason::UnsupportedOutput) => "unsupported_output",
        Some(HiddenReason::BarOff) => "bar_off",
        Some(HiddenReason::ListBuildDisabled) => "list_build_disabled",
        Some(HiddenReason::NoDraft) => "no_draft",
        None if view.phase.is_none() => "no_draft",
        None if view.mode == Mode::Hidden && !consent => "consent_off",
        None => "hidden",
    }
}

impl Core {
    fn open(dir: &Path, now_ms: u64) -> Self {
        Self::open_with_store(Arc::new(FileStatsStore::in_data_dir(dir)), now_ms)
    }

    // Startup runs before the state is shared, so it needs no writer gate.
    fn open_with_store(store: Arc<dyn StatsStore>, now_ms: u64) -> Self {
        let persisted_prefs = store.load_prefs();
        let persisted_consent = persisted_prefs.hero_stats_consent;
        // With consent off, deletion precedes the ledger read and cache is never read. The ledger
        // is loaded only to preserve request budgets and report a deletion failure.
        let mut startup_delete = if persisted_consent {
            None
        } else {
            Some(store.delete_cache())
        };
        let mut prefs = persisted_prefs;
        let mut ledger = store.load_ledger(now_ms);
        let mut ledger_changed = false;
        if persisted_consent && (ledger.revocation_pending || ledger.cache_delete_failed) {
            // A durable revocation marker covers a failed prefs write. Keep the effective in-memory
            // consent off and remove any cache before considering a load.
            prefs.hero_stats_consent = false;
            if !ledger.revocation_pending {
                ledger.set_revocation_pending(true);
                ledger_changed = true;
            }
            startup_delete = Some(store.delete_cache());
        }
        if let Some(result) = &startup_delete {
            let failed = result.is_err();
            if ledger.cache_delete_failed != failed {
                ledger.set_cache_delete_failed(failed);
                ledger_changed = true;
            }
        }
        let mut ledger_persist_failed = false;
        if ledger_changed && store.save_ledger(&ledger).is_err() {
            ledger_persist_failed = true;
        }
        let failed_delete = startup_delete.as_ref().is_some_and(Result::is_err)
            || ledger.cache_delete_failed
            || ledger_persist_failed;
        // Statistics are loaded only if persisted consent and effective in-memory consent both
        // remain true, and no revocation/deletion barrier is active.
        let cache = if persisted_consent
            && prefs.hero_stats_consent
            && !ledger.revocation_pending
            && !failed_delete
        {
            store.load_cache(now_ms)
        } else {
            StatsCache::default()
        };
        let refresh_pending = prefs.hero_stats_consent && !cache.public_tables_fresh(now_ms);
        let cache_blocked = !persisted_consent
            || ledger.revocation_pending
            || ledger.cache_delete_failed
            || failed_delete;
        let mut core = Self {
            prefs,
            store,
            cache,
            ledger,
            failure: failed_delete.then_some(Failure::CacheDeleteFailed),
            failed_at_ms: None,
            http_status: None,
            retry_after_ms: None,
            retry_not_before_ms: None,
            consent_generation: 1,
            cache_blocked,
            refresh_pending,
            table_failure_latched: false,
            duration_failure_latched_hero: None,
            ticket_sequence: 0,
            active: None,
            active_cancel: None,
            pick_generation: 0,
            current_pick: None,
            last_touched_duration: None,
            observation: DraftObservation::default(),
            draft_bar: DraftBarObservation::default(),
            monitor: MonitorState::default(),
            consent_chip_until: None,
            view: empty_view(),
            column_log: None,
        };
        core.rebuild_view(now_ms, Instant::now());
        core
    }

    fn begin_revoke(&mut self) {
        self.consent_generation = self.consent_generation.saturating_add(1);
        if let Some(cancel) = &self.active_cancel {
            cancel.cancel();
        }
        self.cache = StatsCache::default();
        self.cache_blocked = true;
        self.refresh_pending = false;
        self.table_failure_latched = false;
        self.duration_failure_latched_hero = None;
        self.last_touched_duration = None;
        self.clear_error();
    }

    fn retry(&mut self, now_ms: u64) -> Result<(), String> {
        if !self.prefs.hero_stats_consent {
            return Err("DRAFT_STATS_CONSENT_REQUIRED".to_owned());
        }
        if self.retry_not_before_ms.is_some_and(|until| now_ms < until) {
            return Err("DRAFT_STATS_RETRY_AFTER".to_owned());
        }
        self.clear_error();
        self.table_failure_latched = false;
        self.duration_failure_latched_hero = None;
        self.refresh_pending = !self.cache.public_tables_fresh(now_ms);
        Ok(())
    }

    fn clear_error(&mut self) {
        self.failure = None;
        self.failed_at_ms = None;
        self.http_status = None;
        self.retry_after_ms = None;
        self.retry_not_before_ms = None;
    }

    fn observe(
        &mut self,
        observation: DraftObservation,
        draft_bar: DraftBarObservation,
        monitor: MonitorState,
        now_ms: u64,
        now: Instant,
    ) -> Option<ObservationCacheUpdate> {
        let valid_draft_screen = observation.phase.is_some()
            && observation.admitted_session
            && observation.ownership_verified
            && observation
                .age_ms
                .is_some_and(|age| age <= super::view::GSI_STALE_HIDE_MS);
        if valid_draft_screen && self.consent_chip_until.is_none() {
            self.consent_chip_until = Some(now + CONSENT_CHIP_DURATION);
        }
        let pick = observation
            .phase
            .filter(|_| {
                observation.admitted_session
                    && observation.ownership_verified
                    && observation.session_epoch.is_some()
                    && observation
                        .age_ms
                        .is_some_and(|age| age <= super::view::GSI_STALE_HIDE_MS)
            })
            .and_then(|_| {
                observation
                    .own_hero_key
                    .as_ref()
                    .filter(|key| !key.is_empty())
            })
            .map(|key| (observation.session_epoch, key.clone()));
        if pick != self.current_pick {
            self.pick_generation = self.pick_generation.saturating_add(1);
            if self
                .duration_failure_latched_hero
                .as_ref()
                .is_some_and(|failed| pick.as_ref().is_some_and(|(_, current)| current != failed))
            {
                self.duration_failure_latched_hero = None;
            }
            self.current_pick = pick;
            self.last_touched_duration = None;
        }
        self.observation = observation;
        self.draft_bar = draft_bar;
        self.monitor = monitor;
        let cache_update = if let Some((_, key)) = &self.current_pick {
            if let Some(hero_id) = self.hero_id_for_key(key) {
                if self.last_touched_duration != Some(hero_id) {
                    let mut cache = self.cache.clone();
                    cache.touch_duration(hero_id, now_ms);
                    Some(ObservationCacheUpdate {
                        hero_id,
                        cache,
                        should_save: self.prefs.hero_stats_consent && !self.cache_blocked,
                    })
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        self.rebuild_view(now_ms, now);
        cache_update
    }

    fn prepare_request(
        &mut self,
        now_ms: u64,
        ledger: &mut RequestLedger,
    ) -> Option<RequestCandidate> {
        if !self.prefs.hero_stats_consent || self.active.is_some() {
            return None;
        }
        if self.retry_not_before_ms.is_some_and(|until| now_ms < until) {
            return None;
        }
        let pending_table = if self.refresh_pending && !self.table_failure_latched {
            self.cache.prune_expired(now_ms);
            let mut requests = Vec::new();
            if self
                .cache
                .hero_stats
                .as_ref()
                .is_none_or(|entry| freshness(entry.fetched_at_ms, now_ms) != Freshness::Fresh)
            {
                requests.push(OutgoingRequest::HeroStats);
            }
            for lane in LaneRole::ALL {
                if self.cache.lane_roles[lane.index()]
                    .as_ref()
                    .is_none_or(|entry| freshness(entry.fetched_at_ms, now_ms) != Freshness::Fresh)
                {
                    requests.push(OutgoingRequest::LaneRoles(lane));
                }
            }
            requests.into_iter().next()
        } else {
            None
        };
        if let Some(request) = pending_table {
            if let Err(wait) = ledger.can_send_table(now_ms) {
                crate::log_info!(
                    "draft",
                    "fetch_skipped",
                    "draft statistics request skipped",
                    kind = request_kind(request),
                    reason = "budget",
                    table_requests_24h = ledger.table_count_24h(now_ms),
                    wait_ms = wait
                );
                self.set_rate_limited(now_ms, wait, None);
                self.refresh_pending = false;
                return None;
            }
            ledger.record_table(now_ms);
            Some(RequestCandidate::PublicTable {
                request,
                at_ms: now_ms,
            })
        } else {
            if self.refresh_pending && self.cache.public_tables_fresh(now_ms) {
                self.refresh_pending = false;
            }
            let (_, key) = self.current_pick.clone()?;
            if self.duration_failure_latched_hero.as_deref() == Some(key.as_str()) {
                return None;
            }
            let hero_id = self.hero_id_for_key(&key)?;
            if self
                .cache
                .duration_for(hero_id)
                .is_some_and(|entry| freshness(entry.fetched_at_ms, now_ms) == Freshness::Fresh)
            {
                return None;
            }
            if let Err(wait) = ledger.can_send_own_duration(now_ms) {
                crate::log_info!(
                    "draft",
                    "fetch_skipped",
                    "draft statistics request skipped",
                    kind = "own_durations",
                    reason = "budget",
                    wait_ms = wait
                );
                self.set_rate_limited(now_ms, wait, None);
                return None;
            }
            ledger.record_own_duration(now_ms);
            Some(RequestCandidate::OwnDuration {
                hero_id,
                hero_key: key,
                pick_generation: self.pick_generation,
            })
        }
    }

    fn request_ledger_save_failed(&mut self, candidate: &RequestCandidate, now_ms: u64) {
        match candidate {
            RequestCandidate::PublicTable { request, .. } => {
                crate::log_info!(
                    "draft",
                    "fetch_skipped",
                    "draft statistics request skipped",
                    kind = request_kind(*request),
                    reason = "ledger_write_failed"
                );
                self.table_failure_latched = true;
                self.failure = Some(Failure::Network);
                self.failed_at_ms = Some(now_ms);
                self.refresh_pending = false;
            }
            RequestCandidate::OwnDuration { hero_key, .. } => {
                self.duration_failure_latched_hero = Some(hero_key.clone());
                self.failure = Some(Failure::Network);
                self.failed_at_ms = Some(now_ms);
            }
        }
    }

    fn start_request(
        &mut self,
        candidate: RequestCandidate,
        now_ms: u64,
    ) -> Option<(RequestTicket, Cancellation)> {
        let (request, purpose, ledger_at_ms) = match candidate {
            RequestCandidate::PublicTable { request, at_ms } => {
                (request, RequestPurpose::PublicTable, Some(at_ms))
            }
            RequestCandidate::OwnDuration {
                hero_id,
                pick_generation,
                ..
            } => (
                OutgoingRequest::OwnHeroDurations(HeroId::new(hero_id)?),
                RequestPurpose::OwnDuration {
                    hero_id,
                    pick_generation,
                },
                None,
            ),
        };
        self.ticket_sequence = self.ticket_sequence.saturating_add(1);
        let ticket = RequestTicket {
            id: self.ticket_sequence,
            consent_generation: self.consent_generation,
            request,
            purpose,
            ledger_at_ms,
        };
        crate::log_info!(
            "draft",
            "fetch_started",
            "draft statistics request started",
            kind = request_kind(request),
            table_requests_24h = self.ledger.table_count_24h(now_ms)
        );
        let cancellation = Cancellation::default();
        self.active = Some(ticket);
        self.active_cancel = Some(cancellation.clone());
        self.rebuild_view(now_ms, Instant::now());
        Some((ticket, cancellation))
    }

    fn begin_finish(
        &self,
        ticket: RequestTicket,
        result: &Result<HttpResponse, TransportError>,
    ) -> Option<RequestLedger> {
        // A request that failed before any connect or send does not count (STATS-002, owner
        // decision 2026-11-22): remove the entry written at dispatch. The cap is unchanged.
        if let (Err(error), Some(at_ms)) = (result, ticket.ledger_at_ms) {
            let mut ledger = self.ledger.clone();
            if !error.reached_network() && ledger.unrecord_table(at_ms) {
                return Some(ledger);
            }
        }
        None
    }

    fn finish_after_ledger(
        &mut self,
        ticket: RequestTicket,
        result: Result<HttpResponse, TransportError>,
        ledger_update: Option<(RequestLedger, bool)>,
        now_ms: u64,
    ) -> FinishWrites {
        let mut writes = FinishWrites::default();
        if self.active.is_some_and(|active| active.id == ticket.id) {
            self.active = None;
            self.active_cancel = None;
        }
        if let Some((ledger, saved)) = ledger_update {
            self.ledger = ledger;
            crate::log_info!(
                "draft",
                "fetch_not_counted",
                "draft statistics request did not reach the network and was not counted",
                kind = request_kind(ticket.request),
                ledger_saved = saved,
                table_requests_24h = self.ledger.table_count_24h(now_ms)
            );
        }
        // Consent and pick generations fence late network results. They do not reach memory,
        // disk or the view after revocation or a new own-hero selection.
        if ticket.consent_generation != self.consent_generation
            || !self.prefs.hero_stats_consent
            || self.cache_blocked
        {
            self.rebuild_view(now_ms, Instant::now());
            return writes;
        }
        if let RequestPurpose::OwnDuration {
            pick_generation, ..
        } = ticket.purpose
        {
            if pick_generation != self.pick_generation {
                self.rebuild_view(now_ms, Instant::now());
                return writes;
            }
        }
        self.clear_error();
        match result {
            Err(TransportError::Cancelled) => {
                log_fetch_failed(ticket.request, "cancelled", None);
                self.latch_failed_ticket(ticket);
                self.set_failure(Failure::Network, now_ms, None, None);
            }
            Err(TransportError::TooLarge) => {
                log_fetch_failed(ticket.request, "oversize", None);
                self.latch_failed_ticket(ticket);
                self.set_failure(Failure::TooLarge, now_ms, None, None)
            }
            Err(TransportError::Timeout) => {
                log_fetch_failed(ticket.request, "timeout", None);
                self.latch_failed_ticket(ticket);
                self.set_failure(Failure::Timeout, now_ms, None, None)
            }
            Err(TransportError::NotSent | TransportError::LocalFailure) => {
                log_fetch_failed(ticket.request, "setup", None);
                self.latch_failed_ticket(ticket);
                self.set_failure(Failure::Network, now_ms, None, None);
            }
            Err(TransportError::CancelledBeforeSend) => {
                log_fetch_failed(ticket.request, "cancelled_before_send", None);
                self.latch_failed_ticket(ticket);
                self.set_failure(Failure::Network, now_ms, None, None);
            }
            Err(TransportError::Network) => {
                // The transport logs the WinHTTP stage and code as `fetch_transport_error`.
                log_fetch_failed(ticket.request, "network", None);
                self.latch_failed_ticket(ticket);
                self.set_failure(Failure::Network, now_ms, None, None)
            }
            Ok(response) => writes.cache = self.consume_response(ticket, response, now_ms),
        }
        self.rebuild_view(now_ms, Instant::now());
        writes
    }

    fn consume_response(
        &mut self,
        ticket: RequestTicket,
        response: HttpResponse,
        now_ms: u64,
    ) -> Option<CacheWrite> {
        if response.status == 429 {
            log_fetch_failed(ticket.request, "rate_limited", Some(response.status));
            self.latch_failed_ticket(ticket);
            let wait = response
                .retry_after
                .as_deref()
                .map_or(DEFAULT_RETRY_AFTER_MS, |value| {
                    parse_retry_after(value, now_ms)
                });
            self.set_rate_limited(now_ms, wait, Some(response.status));
            self.refresh_pending = false;
            return None;
        }
        if !(200..300).contains(&response.status) {
            log_fetch_failed(ticket.request, "http_status", Some(response.status));
            self.latch_failed_ticket(ticket);
            self.set_failure(Failure::HttpStatus, now_ms, Some(response.status), None);
            self.refresh_pending = false;
            return None;
        }
        let mut cache = self.cache.clone();
        let cache_result = match ticket.request {
            OutgoingRequest::HeroStats => parse_hero_stats(&response.body).map(|value| {
                cache.hero_stats = Some(CacheEntry {
                    fetched_at_ms: now_ms,
                    value,
                });
            }),
            OutgoingRequest::LaneRoles(role) => {
                parse_lane_roles(&response.body, role).map(|value| {
                    cache.lane_roles[role.index()] = Some(CacheEntry {
                        fetched_at_ms: now_ms,
                        value,
                    });
                })
            }
            OutgoingRequest::OwnHeroDurations(hero_id) => {
                parse_durations(&response.body).map(|value| {
                    cache.insert_duration(DurationEntry {
                        hero_id: hero_id.get(),
                        fetched_at_ms: now_ms,
                        last_used_at_ms: now_ms,
                        value,
                    });
                })
            }
            OutgoingRequest::BenchmarksHeroes | OutgoingRequest::Benchmarks(..) => {
                Err(ParseError::InvalidBody)
            }
        };
        if let Err(error) = cache_result {
            log_fetch_failed(
                ticket.request,
                match error {
                    ParseError::InvalidBody => "parse",
                    ParseError::TooLarge => "oversize",
                },
                Some(response.status),
            );
            self.latch_failed_ticket(ticket);
            let failure = match error {
                ParseError::InvalidBody => Failure::InvalidBody,
                ParseError::TooLarge => Failure::TooLarge,
            };
            self.set_failure(failure, now_ms, Some(response.status), None);
            self.refresh_pending = false;
            return None;
        }
        Some(CacheWrite {
            ticket,
            cache,
            status: response.status,
            bytes: response.body.len(),
        })
    }

    fn cache_write_finished(&mut self, write: CacheWrite, saved: bool, now_ms: u64) {
        self.cache = write.cache.clone();
        if !saved {
            log_fetch_failed(write.ticket.request, "cache_write", Some(write.status));
            self.latch_failed_ticket(write.ticket);
            self.set_failure(Failure::Network, now_ms, Some(write.status), None);
            self.refresh_pending = false;
            return;
        }
        crate::log_info!(
            "draft",
            "fetch_ok",
            "draft statistics request stored",
            kind = request_kind(write.ticket.request),
            http_status = write.status,
            bytes = write.bytes
        );
        self.http_status = Some(write.status);
        if write.ticket.purpose == RequestPurpose::PublicTable {
            self.refresh_pending = true;
        }
    }

    fn latch_failed_ticket(&mut self, ticket: RequestTicket) {
        match ticket.purpose {
            RequestPurpose::PublicTable => {
                self.table_failure_latched = true;
                self.refresh_pending = false;
            }
            RequestPurpose::OwnDuration {
                pick_generation, ..
            } if pick_generation == self.pick_generation => {
                self.duration_failure_latched_hero = self
                    .current_pick
                    .as_ref()
                    .map(|(_, hero_key)| hero_key.clone());
            }
            RequestPurpose::OwnDuration { .. } => {}
        }
    }

    fn set_failure(
        &mut self,
        failure: Failure,
        now_ms: u64,
        status: Option<u16>,
        retry: Option<u64>,
    ) {
        self.failure = Some(failure);
        self.failed_at_ms = Some(now_ms);
        self.http_status = status;
        self.retry_after_ms = retry;
        self.retry_not_before_ms = retry.map(|wait| now_ms.saturating_add(wait));
    }

    fn set_rate_limited(&mut self, now_ms: u64, wait: u64, status: Option<u16>) {
        self.set_failure(Failure::RateLimited, now_ms, status, Some(wait));
    }

    fn hero_id_for_key(&self, key: &str) -> Option<u32> {
        self.cache
            .hero_stats
            .as_ref()?
            .value
            .values()
            .find(|hero| hero.name == key)
            .map(|hero| hero.id)
    }

    fn build_groups(&self, now_ms: u64) -> Option<PositionGroups> {
        if !self.cache.public_tables_usable(now_ms) {
            return None;
        }
        let heroes = &self.cache.hero_stats.as_ref()?.value;
        let lanes = [
            &self.cache.lane_roles[0].as_ref()?.value,
            &self.cache.lane_roles[1].as_ref()?.value,
            &self.cache.lane_roles[2].as_ref()?.value,
        ];
        build_position_groups(heroes, lanes).ok()
    }

    fn taken_hero_ids(&self) -> HashSet<u32> {
        let Some(hero_table) = self.cache.hero_stats.as_ref().map(|entry| &entry.value) else {
            return HashSet::new();
        };
        hero_table
            .values()
            .filter(|hero| self.draft_bar.hero_keys.iter().any(|key| key == &hero.name))
            .map(|hero| hero.id)
            .collect()
    }

    fn rebuild_view(&mut self, now_ms: u64, now: Instant) {
        self.cache.prune_expired(now_ms);
        let output_supported = self
            .monitor
            .monitor
            .is_some_and(|monitor| supported_output(monitor, self.monitor.scale_factor));
        let cache_is_fresh = self.cache.public_tables_fresh(now_ms);
        let data_state = if !self.prefs.hero_stats_consent {
            DataState::ConsentOff
        } else if self.active.is_some() || (self.refresh_pending && !cache_is_fresh) {
            DataState::Loading
        } else if self.failure == Some(Failure::RateLimited) {
            DataState::RateLimited
        } else if self.failure == Some(Failure::InvalidBody)
            || self.failure == Some(Failure::TooLarge)
        {
            DataState::ProviderError
        } else if self.failure.is_some() {
            DataState::FetchFailed
        } else if self.cache.public_tables_usable(now_ms) {
            if cache_is_fresh {
                DataState::Live
            } else {
                DataState::Stale
            }
        } else {
            DataState::Loading
        };
        let groups = self.build_groups(now_ms);
        let mut observation = self.observation.clone();
        if let Some((_, key)) = &self.current_pick {
            observation.own_hero_key = Some(key.clone());
        } else {
            observation.own_hero_key = None;
        }
        self.view = build_view(ViewInput {
            now_ms,
            prefs: &self.prefs,
            phase: observation.phase,
            admitted_session: observation.admitted_session,
            ownership_verified: observation.ownership_verified,
            gsi_age_ms: observation.age_ms,
            own_hero_key: observation.own_hero_key.as_deref(),
            output_supported,
            consent_chip_visible: self.consent_chip_until.is_some_and(|until| now < until),
            data_state,
            failed_at_ms: self.failed_at_ms,
            failure: self.failure,
            http_status: self.http_status,
            retry_after_ms: self.retry_after_ms,
            table_requests_24h: self.ledger.table_count_24h(now_ms).min(u32::MAX as usize) as u32,
            cache: &self.cache,
            groups: groups.as_ref(),
            draft_bar: DraftBarInput {
                available: self.draft_bar.available,
                identified: self.draft_bar.hero_keys.len().min(u8::MAX as usize) as u8,
            },
            taken_hero_ids: &self.taken_hero_ids(),
            own_side: observation.own_side,
            counter_slots: &self.draft_bar.slots,
        });
        self.log_column_change();
    }

    /// Info log on change: column shown or hidden with the reason, consent and data state,
    /// and the 5b input the column saw. Quiet outside the draft once "no_draft" is logged.
    fn log_column_change(&mut self) {
        let consent = self.prefs.hero_stats_consent;
        let state = ColumnLog {
            shown: self.view.overlay.visible,
            reason: column_reason(&self.view, consent),
            mode: snake_code(&self.view.mode),
            data_state: snake_code(&self.view.data_state),
            consent,
            draft_bar_available: self.draft_bar.available,
            identified: self.draft_bar.hero_keys.len(),
        };
        if self.column_log.as_ref() == Some(&state) {
            return;
        }
        crate::log_info!(
            "draft",
            if state.shown {
                "column_shown"
            } else {
                "column_hidden"
            },
            "draft column state changed",
            reason = state.reason,
            mode = state.mode.clone(),
            data_state = state.data_state.clone(),
            consent = if state.consent { "on" } else { "off" },
            draft_bar_available = state.draft_bar_available,
            identified = state.identified
        );
        self.column_log = Some(state);
    }
}

fn assert_core_unlocked(core: &Mutex<Core>, operation: &'static str) {
    if cfg!(test) {
        assert!(
            core.try_lock().is_ok(),
            "{operation} ran while the hero stats state mutex was locked"
        );
    }
}

fn save_prefs_unlocked(
    core: &Mutex<Core>,
    store: &dyn StatsStore,
    prefs: &DraftStatsPrefs,
) -> Result<(), String> {
    assert_core_unlocked(core, "prefs save");
    store.save_prefs(prefs)
}

fn save_cache_unlocked(
    core: &Mutex<Core>,
    store: &dyn StatsStore,
    cache: &StatsCache,
) -> Result<(), String> {
    assert_core_unlocked(core, "cache save");
    store.save_cache(cache)
}

fn delete_cache_unlocked(core: &Mutex<Core>, store: &dyn StatsStore) -> Result<(), String> {
    assert_core_unlocked(core, "cache delete");
    store.delete_cache()
}

fn load_cache_unlocked(core: &Mutex<Core>, store: &dyn StatsStore, now_ms: u64) -> StatsCache {
    assert_core_unlocked(core, "cache load");
    store.load_cache(now_ms)
}

fn save_ledger_unlocked(
    core: &Mutex<Core>,
    store: &dyn StatsStore,
    ledger: &RequestLedger,
) -> Result<(), String> {
    assert_core_unlocked(core, "ledger save");
    store.save_ledger(ledger)
}

fn set_prefs_with_gates(
    core: &Mutex<Core>,
    gates: &WriterGates,
    patch: &Value,
    now_ms: u64,
    cancel_native: impl FnOnce(Option<&Cancellation>),
) -> Result<(DraftStatsPrefs, bool), String> {
    // Fixed order for multi-store transactions: prefs, cache, ledger, then state.
    let _prefs_writer = lock(&gates.prefs);
    let _cache_writer = lock(&gates.cache);
    let _ledger_writer = lock(&gates.ledger);
    let (next, revoked, granted, delete_before_grant, active_cancel, store) = {
        let mut state = lock(core);
        let next = patch_prefs(&state.prefs, patch)?;
        let revoked = state.prefs.hero_stats_consent && !next.hero_stats_consent;
        let granted = !state.prefs.hero_stats_consent && next.hero_stats_consent;
        let delete_before_grant = state.cache_blocked
            || state.ledger.revocation_pending
            || state.ledger.cache_delete_failed;
        if revoked {
            state.prefs = next.clone();
            state.begin_revoke();
            // Publish the withdrawn view before any disk write: readers no longer wait on I/O.
            state.rebuild_view(now_ms, Instant::now());
        }
        (
            next,
            revoked,
            granted,
            delete_before_grant,
            state.active_cancel.clone(),
            state.store.clone(),
        )
    };

    if revoked {
        cancel_native(active_cancel.as_ref());
        let mut errors = Vec::new();
        if let Err(error) = save_prefs_unlocked(core, store.as_ref(), &next) {
            errors.push(error);
        }
        {
            let mut state = lock(core);
            state.ledger.set_revocation_pending(true);
        }
        let delete_result = delete_cache_unlocked(core, store.as_ref());
        let ledger = {
            let mut state = lock(core);
            if delete_result.is_err() {
                state.ledger.set_cache_delete_failed(true);
                state.failure = Some(Failure::CacheDeleteFailed);
                state.failed_at_ms = Some(now_ms);
            } else {
                state.ledger.set_cache_delete_failed(false);
            }
            state.ledger.clone()
        };
        if let Err(error) = delete_result {
            errors.push(error);
        }
        if let Err(error) = save_ledger_unlocked(core, store.as_ref(), &ledger) {
            errors.push(error);
        }
        return if errors.is_empty() {
            Ok((next, true))
        } else {
            Err(errors.join("; "))
        };
    }

    if granted {
        if delete_before_grant && delete_cache_unlocked(core, store.as_ref()).is_err() {
            let mut ledger = lock(core).ledger.clone();
            ledger.set_cache_delete_failed(true);
            ledger.set_revocation_pending(true);
            let saved = save_ledger_unlocked(core, store.as_ref(), &ledger).is_ok();
            {
                let mut state = lock(core);
                state.ledger = ledger;
                state.failure = Some(Failure::CacheDeleteFailed);
                state.failed_at_ms = Some(now_ms);
            }
            if !saved {
                crate::log_warn!(
                    "draft",
                    "ledger_save_failed",
                    "draft statistics ledger save failed",
                    code = "HERO_STATS_LEDGER_SAVE_FAILED"
                );
            }
            return Err("DRAFT_STATS_CACHE_DELETE_FAILED".to_owned());
        }
        save_prefs_unlocked(core, store.as_ref(), &next)?;
        let ledger_to_save = {
            let state = lock(core);
            if state.ledger.revocation_pending || state.ledger.cache_delete_failed {
                let mut ledger = state.ledger.clone();
                ledger.set_revocation_pending(false);
                ledger.set_cache_delete_failed(false);
                Some(ledger)
            } else {
                None
            }
        };
        if let Some(ledger) = ledger_to_save {
            let result = save_ledger_unlocked(core, store.as_ref(), &ledger);
            lock(core).ledger = ledger;
            result?;
        }
        let cache = load_cache_unlocked(core, store.as_ref(), now_ms);
        let mut state = lock(core);
        state.prefs = next.clone();
        state.table_failure_latched = false;
        state.duration_failure_latched_hero = None;
        state.cache = cache;
        state.cache_blocked = false;
        state.clear_error();
        state.refresh_pending = !state.cache.public_tables_fresh(now_ms);
        return Ok((next, false));
    }

    save_prefs_unlocked(core, store.as_ref(), &next)?;
    lock(core).prefs = next.clone();
    Ok((next, false))
}

fn observe_with_cache_gate(
    core: &Mutex<Core>,
    gates: &WriterGates,
    observation: DraftObservation,
    draft_bar: DraftBarObservation,
    monitor: MonitorState,
    now_ms: u64,
    now: Instant,
) {
    let _cache_writer = lock(&gates.cache);
    let update = {
        let mut state = lock(core);
        state
            .observe(observation, draft_bar, monitor, now_ms, now)
            .map(|update| (state.store.clone(), update))
    };
    if let Some((store, update)) = update {
        let saved =
            !update.should_save || save_cache_unlocked(core, store.as_ref(), &update.cache).is_ok();
        {
            let mut state = lock(core);
            state.cache = update.cache;
            state.last_touched_duration = Some(update.hero_id);
        }
        if !saved {
            crate::log_warn!(
                "draft",
                "cache_save_failed",
                "hero stats cache save failed",
                code = "HERO_STATS_CACHE_SAVE_FAILED"
            );
        }
    }
}

fn prepare_next_request(
    core: &Mutex<Core>,
    gates: &WriterGates,
    now_ms: u64,
) -> Option<(RequestTicket, Cancellation)> {
    let _cache_writer = lock(&gates.cache);
    let _ledger_writer = lock(&gates.ledger);
    let prepared = {
        let mut state = lock(core);
        let mut ledger = state.ledger.clone();
        let candidate = state.prepare_request(now_ms, &mut ledger);
        candidate.map(|candidate| (candidate, state.store.clone(), ledger))
    };
    let (candidate, store, ledger) = prepared?;
    let saved = save_ledger_unlocked(core, store.as_ref(), &ledger).is_ok();
    let mut state = lock(core);
    state.ledger = ledger;
    if !saved {
        state.request_ledger_save_failed(&candidate, now_ms);
        return None;
    }
    state.start_request(candidate, now_ms)
}

fn finish_with_gates(
    core: &Mutex<Core>,
    gates: &WriterGates,
    ticket: RequestTicket,
    result: Result<HttpResponse, TransportError>,
    now_ms: u64,
) {
    let _cache_writer = lock(&gates.cache);
    let _ledger_writer = lock(&gates.ledger);
    let (ledger, store) = {
        let state = lock(core);
        (state.begin_finish(ticket, &result), state.store.clone())
    };
    let ledger_update = ledger.map(|ledger| {
        let saved = save_ledger_unlocked(core, store.as_ref(), &ledger).is_ok();
        (ledger, saved)
    });
    let writes = lock(core).finish_after_ledger(ticket, result, ledger_update, now_ms);
    if let Some(write) = writes.cache {
        let saved = save_cache_unlocked(core, store.as_ref(), &write.cache).is_ok();
        lock(core).cache_write_finished(write, saved, now_ms);
    }
    lock(core).rebuild_view(now_ms, Instant::now());
}

fn empty_view() -> DraftColumnView {
    DraftColumnView {
        schema: 1,
        mode: super::view::Mode::Hidden,
        overlay: super::view::OverlayView {
            visible: false,
            hidden_reason: Some(super::view::HiddenReason::NoDraft),
        },
        phase: None,
        placement_verified: false,
        data_state: DataState::ConsentOff,
        context: super::view::ViewContext {
            position: None,
            bracket: None,
        },
        source: super::view::ViewSource {
            provider: "OpenDota",
            window: None,
            fetched_at_ms: None,
            failed_at_ms: None,
            failure: None,
            http_status: None,
            retry_after_ms: None,
            table_requests_24h: 0,
            table_request_budget: super::budget::TABLE_REQUEST_LIMIT as u32,
        },
        suggestions: None,
        pick_card: None,
    }
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

fn parse_retry_after(value: &str, now_ms: u64) -> u64 {
    if let Ok(seconds) = value.trim().parse::<u64>() {
        return seconds.saturating_mul(1000);
    }
    parse_http_date_ms(value.trim()).map_or(DEFAULT_RETRY_AFTER_MS, |deadline| {
        deadline.saturating_sub(now_ms)
    })
}

/// Parse the IMF-fixdate form required for HTTP-date Retry-After values without introducing a
/// second date/time dependency. Invalid dates fall back to the specified one-hour delay.
fn parse_http_date_ms(value: &str) -> Option<u64> {
    let (_, rest) = value.split_once(", ")?;
    let fields = rest.split_ascii_whitespace().collect::<Vec<_>>();
    if fields.len() != 5 || fields[4] != "GMT" {
        return None;
    }
    let day = fields[0].parse::<u32>().ok()?;
    let month = match fields[1] {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year = fields[2].parse::<i64>().ok()?;
    let mut time = fields[3].split(':');
    let hour = time.next()?.parse::<u32>().ok()?;
    let minute = time.next()?.parse::<u32>().ok()?;
    let second = time.next()?.parse::<u32>().ok()?;
    if time.next().is_some() || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60
    {
        return None;
    }
    let adjusted_year = year - if month <= 2 { 1 } else { 0 };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let month_prime = i64::from(month) + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    if days < 0 {
        return None;
    }
    let seconds = u64::try_from(days)
        .ok()?
        .checked_mul(86_400)?
        .checked_add(u64::from(hour) * 3600 + u64::from(minute) * 60 + u64::from(second))?;
    seconds.checked_mul(1000)
}

fn control_window_allowed(label: &str) -> bool {
    label == "control"
}

pub(crate) struct HeroStatsHost {
    core: Arc<Mutex<Core>>,
    gates: Arc<WriterGates>,
    stop: Arc<AtomicBool>,
    join: Mutex<Option<std::thread::JoinHandle<()>>>,
    transport: Arc<dyn Transport>,
}

impl HeroStatsHost {
    pub(crate) fn start(
        app: tauri::AppHandle<tauri::Wry>,
        window: DraftWindowSlot,
        data_dir: &Path,
        read_draft: Arc<dyn Fn() -> DraftObservation + Send + Sync>,
        read_draft_bar: Arc<dyn Fn() -> DraftBarObservation + Send + Sync>,
    ) -> Self {
        Self::start_with_transport(
            app,
            window,
            data_dir,
            read_draft,
            read_draft_bar,
            Arc::new(WinHttpTransport::default()),
        )
    }

    fn start_with_transport(
        app: tauri::AppHandle<tauri::Wry>,
        window: DraftWindowSlot,
        data_dir: &Path,
        read_draft: Arc<dyn Fn() -> DraftObservation + Send + Sync>,
        read_draft_bar: Arc<dyn Fn() -> DraftBarObservation + Send + Sync>,
        transport: Arc<dyn Transport>,
    ) -> Self {
        let gates = Arc::new(WriterGates::default());
        let core = Arc::new(Mutex::new(Core::open(data_dir, epoch_ms())));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_core = core.clone();
        let thread_gates = gates.clone();
        let thread_stop = stop.clone();
        let thread_transport = transport.clone();
        let thread = std::thread::Builder::new()
            .name("draft-stats-host".to_owned())
            .spawn(move || {
                run_loop(
                    app,
                    window,
                    (thread_core, thread_gates),
                    thread_stop,
                    thread_transport,
                    read_draft,
                    read_draft_bar,
                )
            });
        let join = match thread {
            Ok(join) => Some(join),
            Err(_) => {
                crate::log_warn!(
                    "draft",
                    "host_thread_unavailable",
                    "draft statistics host did not start"
                );
                None
            }
        };
        Self {
            core,
            gates,
            stop,
            join: Mutex::new(join),
            transport,
        }
    }

    pub(crate) fn prefs_get(&self, window_label: &str) -> Result<DraftStatsPrefs, String> {
        if !control_window_allowed(window_label) {
            return Err("DRAFT_STATS_CONTROL_WINDOW_ONLY".to_owned());
        }
        Ok(lock(&self.core).prefs.clone())
    }

    /// Share the existing OpenDota WinHTTP transport and only expose the consented public hero
    /// table as a local canonical-key-to-ID lookup. The key itself never reaches transport.
    pub(crate) fn benchmarks_transport(&self) -> Arc<dyn Transport> {
        self.transport.clone()
    }

    pub(crate) fn benchmarks_hero_id_lookup(&self) -> HeroIdLookup {
        let core = self.core.clone();
        Arc::new(move |key| {
            let core = lock(&core);
            if core.prefs.hero_stats_consent && !core.cache_blocked {
                core.hero_id_for_key(key)
            } else {
                None
            }
        })
    }

    pub(crate) fn prefs_set(
        &self,
        window_label: &str,
        patch: Value,
    ) -> Result<DraftStatsPrefs, String> {
        if !control_window_allowed(window_label) {
            return Err("DRAFT_STATS_CONTROL_WINDOW_ONLY".to_owned());
        }
        let result = set_prefs_with_gates(
            &self.core,
            &self.gates,
            &patch,
            epoch_ms(),
            |cancellation| {
                if let Some(cancellation) = cancellation {
                    self.transport.cancel_request(cancellation);
                }
            },
        );
        lock(&self.core).rebuild_view(epoch_ms(), Instant::now());
        result.map(|(prefs, _)| prefs)
    }

    pub(crate) fn retry(&self, window_label: &str) -> Result<(), String> {
        if !control_window_allowed(window_label) {
            return Err("DRAFT_STATS_CONTROL_WINDOW_ONLY".to_owned());
        }
        let _cache_writer = lock(&self.gates.cache);
        let _ledger_writer = lock(&self.gates.ledger);
        lock(&self.core).retry(epoch_ms())
    }

    pub(crate) fn view(&self, window_label: &str) -> Result<DraftColumnView, String> {
        if !control_window_allowed(window_label) {
            return Err("DRAFT_STATS_CONTROL_WINDOW_ONLY".to_owned());
        }
        Ok(lock(&self.core).view.clone())
    }

    pub(crate) fn stop_for_exit(&self) {
        self.stop.store(true, Ordering::Release);
        {
            let _prefs_writer = lock(&self.gates.prefs);
            let _cache_writer = lock(&self.gates.cache);
            let _ledger_writer = lock(&self.gates.ledger);
            if let Some(cancel) = lock(&self.core).active_cancel.as_ref() {
                cancel.cancel();
            }
        }
        self.transport.cancel_current();
        // Detach rather than join while the Tauri event loop is exiting; the worker owns no data
        // outside its Arc state and observes `stop` before its next poll.
        drop(lock(&self.join).take());
    }
}

fn run_loop(
    app: tauri::AppHandle<tauri::Wry>,
    window: DraftWindowSlot,
    (core, gates): (Arc<Mutex<Core>>, Arc<WriterGates>),
    stop: Arc<AtomicBool>,
    transport: Arc<dyn Transport>,
    read_draft: Arc<dyn Fn() -> DraftObservation + Send + Sync>,
    read_draft_bar: Arc<dyn Fn() -> DraftBarObservation + Send + Sync>,
) {
    let (completion_tx, completion_rx) =
        mpsc::channel::<(RequestTicket, Result<HttpResponse, TransportError>)>();
    let mut last_payload: Option<Value> = None;
    let mut last_emit = Instant::now() - KEEPALIVE;
    let mut last_window_log: Option<WindowLog> = None;
    while !stop.load(Ordering::Acquire) {
        let now = Instant::now();
        let monitor = window.get().map_or(MonitorState::default(), monitor_state);
        let observation = read_draft();
        let draft_bar = read_draft_bar();
        let now_ms = epoch_ms();
        match completion_rx.try_recv() {
            Ok((ticket, result)) => finish_with_gates(&core, &gates, ticket, result, now_ms),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
        }
        observe_with_cache_gate(&core, &gates, observation, draft_bar, monitor, now_ms, now);
        if let Some((ticket, cancellation)) = prepare_next_request(&core, &gates, now_ms) {
            let transport = transport.clone();
            let sender = completion_tx.clone();
            let spawn = std::thread::Builder::new()
                .name("draft-stats-http".to_owned())
                .spawn(move || {
                    let result = transport.get(ticket.request, &cancellation);
                    let _ = sender.send((ticket, result));
                });
            if spawn.is_err() {
                finish_with_gates(&core, &gates, ticket, Err(TransportError::Network), now_ms);
            }
        }
        let view = {
            let mut state = lock(&core);
            state.rebuild_view(now_ms, now);
            state.view.clone()
        };
        if let Some(window) = window.get() {
            let placed = apply_window_state(window, &view);
            log_window_change(
                &mut last_window_log,
                placed.then(|| window_log(window)).flatten(),
            );
        }
        if let Ok(payload) = serde_json::to_value(&view) {
            if last_payload.as_ref() != Some(&payload)
                || now.saturating_duration_since(last_emit) >= KEEPALIVE
            {
                let _ = app.emit_to("draft", STATE_EVENT, payload.clone());
                last_payload = Some(payload);
                last_emit = now;
            }
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn monitor_state(window: &tauri::WebviewWindow<tauri::Wry>) -> MonitorState {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return MonitorState::default();
    };
    let position = monitor.position();
    let size = monitor.size();
    MonitorState {
        monitor: Some(Monitor {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        }),
        scale_factor: monitor.scale_factor(),
    }
}

/// Actual native placement of the shown column, read back from the window after placement.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WindowLog {
    x: i32,
    y: i32,
    outer_width: u32,
    outer_height: u32,
    inner_width: u32,
    inner_height: u32,
    scale_factor: f64,
}

fn window_log(window: &tauri::WebviewWindow<tauri::Wry>) -> Option<WindowLog> {
    let position = window.outer_position().ok()?;
    let outer = window.outer_size().ok()?;
    let inner = window.inner_size().ok()?;
    Some(WindowLog {
        x: position.x,
        y: position.y,
        outer_width: outer.width,
        outer_height: outer.height,
        inner_width: inner.width,
        inner_height: inner.height,
        scale_factor: window.scale_factor().ok()?,
    })
}

/// Info log when the shown column's window rect or scale changes; quiet while it is unchanged.
fn log_window_change(last: &mut Option<WindowLog>, current: Option<WindowLog>) {
    let Some(current) = current else {
        *last = None;
        return;
    };
    if *last == Some(current) {
        return;
    }
    crate::log_info!(
        "draft",
        "column_window_placed",
        "draft column window placed",
        x = current.x,
        y = current.y,
        outer_width = current.outer_width,
        outer_height = current.outer_height,
        inner_width = current.inner_width,
        inner_height = current.inner_height,
        scale_factor = current.scale_factor
    );
    *last = Some(current);
}

fn apply_window_state(window: &tauri::WebviewWindow<tauri::Wry>, view: &DraftColumnView) -> bool {
    // Required sign-in (S4): a closed output gate keeps the draft column hidden. One atomic read.
    let visible = view.overlay.visible && crate::output_gate::outputs_open();
    if !visible {
        let _ = window.hide();
        return false;
    }
    let Some(monitor) = window.primary_monitor().ok().flatten() else {
        let _ = window.hide();
        return false;
    };
    let position = monitor.position();
    let size = monitor.size();
    let monitor_rect = Monitor {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    // Option A: the window is exactly as tall as the column content of this state (both phases
    // share x 1728, y 132; the content height never ends below y 860).
    let Some(rect) = draft_column_rect(monitor_rect, super::layout::overlay_column_height(view))
    else {
        let _ = window.hide();
        return false;
    };
    if !supported_output(monitor_rect, monitor.scale_factor()) {
        let _ = window.hide();
        return false;
    }
    if window
        .set_position(tauri::PhysicalPosition::new(rect.x, rect.y))
        .is_err()
        || window
            .set_size(tauri::PhysicalSize::new(rect.width, rect.height))
            .is_err()
        || window.set_ignore_cursor_events(true).is_err()
    {
        let _ = window.hide();
        return false;
    }
    if !crate::show_without_activation(window) {
        let _ = window.hide();
        return false;
    }
    true
}

/// The draft window, handed to the worker once `setup` has built it. The worker starts first
/// because `AppState` holds the host, and no window may be built before `AppState` is managed.
pub(crate) type DraftWindowSlot = Arc<std::sync::OnceLock<tauri::WebviewWindow<tauri::Wry>>>;

pub(crate) fn create_window(
    app: &mut tauri::App<tauri::Wry>,
) -> Option<tauri::WebviewWindow<tauri::Wry>> {
    #[cfg(windows)]
    {
        crate::log_info!("draft", "window_build_started", "building the draft window");
        let window = tauri::WebviewWindowBuilder::new(
            app,
            "draft",
            tauri::WebviewUrl::App("index.html?view=draft".into()),
        )
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .shadow(false)
        .resizable(false)
        .visible(false)
        .additional_browser_args(crate::WEBVIEW2_BROWSER_ARGS)
        .inner_size(180.0, 488.0)
        .build()
        .ok()?;
        crate::log_info!("draft", "window_built", "draft window built");
        if let Err(error) = crate::overlay_capture_exclusion::apply(&window) {
            crate::log_warn!("draft", "capture_exclusion_failed", error);
        }
        let configured = window.set_ignore_cursor_events(true).is_ok()
            && crate::overlay_hwnd(&window).is_some_and(apply_no_activate_styles);
        if !configured {
            let _ = window.destroy();
            return None;
        }
        Some(window)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        None
    }
}

#[cfg(windows)]
fn apply_no_activate_styles(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    let required = WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (current | required) as isize);
        GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & required == required
    }
}

#[cfg(test)]
mod startup_log_tests {
    /// The other hidden windows log each build step; without these two lines a start that stops
    /// inside the draft window cannot be told from one that stops after it (issue 426).
    #[test]
    fn draft_window_build_is_bracketed_by_log_lines() {
        let source = include_str!("host.rs");
        let from = source
            .find("pub(crate) fn create_window(")
            .expect("draft window builder");
        let body = &source[from..];
        let started = body
            .find("\"window_build_started\"")
            .expect("no line before the build");
        let build = body
            .find("WebviewWindowBuilder::new")
            .expect("window build");
        let built = body
            .find("\"window_built\"")
            .expect("no line after the build");
        assert!(started < build && build < built);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        control_window_allowed, finish_with_gates, observe_with_cache_gate, parse_http_date_ms,
        parse_retry_after, prepare_next_request, set_prefs_with_gates, Core, DraftBarObservation,
        DraftObservation, FileStatsStore, MonitorState, RequestPurpose, RequestTicket, StatsStore,
        WriterGates,
    };
    use crate::hero_stats::budget::RequestLedger;
    use crate::hero_stats::cache::{CacheEntry, StatsCache};
    use crate::hero_stats::prefs::DraftStatsPrefs;
    use crate::hero_stats::request::{LaneRole, OutgoingRequest};
    use crate::hero_stats::transport::{Cancellation, HttpResponse, Transport, TransportError};
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    struct InjectedStore {
        inner: FileStatsStore,
        fail_prefs_save: AtomicBool,
        fail_cache_save: AtomicBool,
        fail_cache_delete: AtomicBool,
        fail_ledger_save: AtomicBool,
        events: Mutex<Vec<&'static str>>,
    }

    impl InjectedStore {
        fn in_data_dir(dir: &Path) -> Self {
            std::fs::create_dir_all(dir).unwrap();
            Self {
                inner: FileStatsStore::in_data_dir(dir),
                fail_prefs_save: AtomicBool::new(false),
                fail_cache_save: AtomicBool::new(false),
                fail_cache_delete: AtomicBool::new(false),
                fail_ledger_save: AtomicBool::new(false),
                events: Mutex::new(Vec::new()),
            }
        }

        fn event(&self, name: &'static str) {
            self.events.lock().unwrap().push(name);
        }
    }

    impl StatsStore for InjectedStore {
        fn load_prefs(&self) -> DraftStatsPrefs {
            self.event("load_prefs");
            self.inner.load_prefs()
        }

        fn save_prefs(&self, prefs: &DraftStatsPrefs) -> Result<(), String> {
            self.event("save_prefs");
            if self.fail_prefs_save.load(Ordering::SeqCst) {
                return Err("DRAFT_STATS_PREFS_WRITE_FAILED".to_owned());
            }
            self.inner.save_prefs(prefs)
        }

        fn load_cache(&self, now_ms: u64) -> StatsCache {
            self.event("load_cache");
            self.inner.load_cache(now_ms)
        }

        fn save_cache(&self, cache: &StatsCache) -> Result<(), String> {
            self.event("save_cache");
            if self.fail_cache_save.load(Ordering::SeqCst) {
                return Err("DRAFT_STATS_CACHE_WRITE_FAILED".to_owned());
            }
            self.inner.save_cache(cache)
        }

        fn delete_cache(&self) -> Result<(), String> {
            self.event("delete_cache");
            if self.fail_cache_delete.load(Ordering::SeqCst) {
                return Err("DRAFT_STATS_CACHE_DELETE_FAILED".to_owned());
            }
            self.inner.delete_cache()
        }

        fn load_ledger(&self, now_ms: u64) -> RequestLedger {
            self.event("load_ledger");
            self.inner.load_ledger(now_ms)
        }

        fn save_ledger(&self, ledger: &RequestLedger) -> Result<(), String> {
            self.event("save_ledger");
            if self.fail_ledger_save.load(Ordering::SeqCst) {
                return Err("DRAFT_STATS_LEDGER_WRITE_FAILED".to_owned());
            }
            self.inner.save_ledger(ledger)
        }
    }

    #[derive(Default)]
    struct MockTransport {
        requests: Mutex<Vec<OutgoingRequest>>,
    }
    impl Transport for MockTransport {
        fn get(
            &self,
            request: OutgoingRequest,
            cancellation: &Cancellation,
        ) -> Result<HttpResponse, TransportError> {
            self.requests.lock().unwrap().push(request);
            if cancellation.is_cancelled() {
                return Err(TransportError::Cancelled);
            }
            Ok(HttpResponse {
                status: 200,
                retry_after: None,
                rate_limit_remaining_minute: None,
                rate_limit_remaining_day: None,
                body: b"[]".to_vec(),
            })
        }
    }

    fn core(dir: &Path, now_ms: u64) -> Core {
        let mut core = Core::open(dir, now_ms);
        // Most host unit tests set in-memory consent directly to keep fixtures concise; the
        // restart-specific tests exercise the persisted-consent barrier through open_with_store.
        core.cache_blocked = false;
        core
    }

    fn valid_hero_stats() -> Vec<u8> {
        let mut row = serde_json::json!({
            "id": 1,
            "name": "npc_dota_hero_test",
            "localized_name": "Test Hero",
            "roles": ["Carry"],
            "pub_pick": 1000,
            "pub_win": 500
        });
        for bracket in 1..=8 {
            row[format!("{bracket}_pick")] = serde_json::json!(1000);
            row[format!("{bracket}_win")] = serde_json::json!(500);
        }
        serde_json::to_vec(&serde_json::json!([row])).unwrap()
    }

    fn valid_two_hero_stats() -> Vec<u8> {
        let first: serde_json::Value = serde_json::from_slice(&valid_hero_stats()).unwrap();
        let mut second = first[0].clone();
        second["id"] = serde_json::json!(2);
        second["name"] = serde_json::json!("npc_dota_hero_test_two");
        let mut rows = first.as_array().unwrap().clone();
        rows.push(second);
        serde_json::to_vec(&rows).unwrap()
    }

    fn seed_consent_and_cache(store: &InjectedStore, now_ms: u64) {
        store
            .inner
            .save_prefs(&DraftStatsPrefs {
                hero_stats_consent: true,
                ..Default::default()
            })
            .unwrap();
        store
            .inner
            .save_cache(&StatsCache {
                hero_stats: Some(CacheEntry {
                    fetched_at_ms: now_ms,
                    value: crate::hero_stats::parse::parse_hero_stats(&valid_hero_stats()).unwrap(),
                }),
                ..Default::default()
            })
            .unwrap();
        store.events.lock().unwrap().clear();
    }

    fn public_cache(now_ms: u64) -> StatsCache {
        StatsCache {
            hero_stats: Some(CacheEntry {
                fetched_at_ms: now_ms,
                value: crate::hero_stats::parse::parse_hero_stats(&valid_hero_stats()).unwrap(),
            }),
            lane_roles: std::array::from_fn(|_| {
                Some(CacheEntry {
                    fetched_at_ms: now_ms,
                    value: BTreeMap::new(),
                })
            }),
            ..Default::default()
        }
    }

    #[test]
    fn state_mutex_is_unlocked_during_prefs_delete_cache_and_ledger_writes() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-gated-revoke-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(InjectedStore::in_data_dir(&dir));
        let now = 5_000_000;
        seed_consent_and_cache(&store, now);
        let core = Arc::new(Mutex::new(Core::open_with_store(store.clone(), now)));
        store.events.lock().unwrap().clear();
        let gates = WriterGates::default();

        let result = set_prefs_with_gates(
            &core,
            &gates,
            &serde_json::json!({"hero_stats_consent": false}),
            now + 1,
            |_| {},
        );

        assert!(result.is_ok());
        assert_eq!(
            *store.events.lock().unwrap(),
            ["save_prefs", "delete_cache", "save_ledger"]
        );
        store.events.lock().unwrap().clear();
        let granted = set_prefs_with_gates(
            &core,
            &gates,
            &serde_json::json!({"hero_stats_consent": true}),
            now + 2,
            |_| {},
        );
        assert!(granted.is_ok());
        assert_eq!(
            *store.events.lock().unwrap(),
            ["delete_cache", "save_prefs", "save_ledger", "load_cache"]
        );
        let state = core.lock().unwrap();
        assert!(state.prefs.hero_stats_consent);
        assert!(!state.ledger.revocation_pending);
        drop(state);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_normal_prefs_save_keeps_the_previous_preferences() {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-draft-gated-prefs-failure-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(InjectedStore::in_data_dir(&dir));
        let core = Arc::new(Mutex::new(Core::open_with_store(store.clone(), 5_100_000)));
        store.events.lock().unwrap().clear();
        let gates = WriterGates::default();
        store.fail_prefs_save.store(true, Ordering::SeqCst);

        let result = set_prefs_with_gates(
            &core,
            &gates,
            &serde_json::json!({"draft_bar_enabled": false}),
            5_100_001,
            |_| {},
        );

        assert!(result.is_err());
        assert!(core.lock().unwrap().prefs.draft_bar_enabled);
        assert_eq!(*store.events.lock().unwrap(), ["save_prefs"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_grant_ledger_write_does_not_commit_consent_or_load_cache() {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-draft-gated-grant-failure-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(InjectedStore::in_data_dir(&dir));
        let core = Arc::new(Mutex::new(Core::open_with_store(store.clone(), 5_200_000)));
        {
            let mut state = core.lock().unwrap();
            state.cache_blocked = true;
            state.ledger.set_revocation_pending(true);
        }
        store.events.lock().unwrap().clear();
        store.fail_ledger_save.store(true, Ordering::SeqCst);
        let gates = WriterGates::default();

        let result = set_prefs_with_gates(
            &core,
            &gates,
            &serde_json::json!({"hero_stats_consent": true}),
            5_200_001,
            |_| {},
        );

        assert!(result.is_err());
        let state = core.lock().unwrap();
        assert!(!state.prefs.hero_stats_consent);
        assert!(state.cache_blocked);
        assert!(!state.ledger.revocation_pending);
        drop(state);
        assert_eq!(
            *store.events.lock().unwrap(),
            ["delete_cache", "save_prefs", "save_ledger"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn polling_cache_and_request_ledger_io_run_without_the_state_mutex() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-gated-poll-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(InjectedStore::in_data_dir(&dir));
        let now = 5_300_000;
        seed_consent_and_cache(&store, now);
        let core = Arc::new(Mutex::new(Core::open_with_store(store.clone(), now)));
        store.events.lock().unwrap().clear();
        let gates = WriterGates::default();
        observe_with_cache_gate(
            &core,
            &gates,
            DraftObservation {
                phase: Some(crate::hero_stats::DraftPhase::HeroSelection),
                admitted_session: true,
                ownership_verified: true,
                session_epoch: Some(1),
                age_ms: Some(0),
                own_hero_key: Some("npc_dota_hero_test".to_owned()),
                own_side: None,
            },
            DraftBarObservation::default(),
            MonitorState::default(),
            now + 1,
            Instant::now(),
        );
        let (ticket, _) = prepare_next_request(&core, &gates, now + 2).unwrap();
        finish_with_gates(&core, &gates, ticket, Err(TransportError::NotSent), now + 3);
        let cache_ticket = RequestTicket {
            id: 90,
            consent_generation: 1,
            request: OutgoingRequest::HeroStats,
            purpose: RequestPurpose::PublicTable,
            ledger_at_ms: None,
        };
        finish_with_gates(
            &core,
            &gates,
            cache_ticket,
            Ok(HttpResponse {
                status: 200,
                retry_after: None,
                rate_limit_remaining_minute: None,
                rate_limit_remaining_day: None,
                body: valid_hero_stats(),
            }),
            now + 4,
        );

        assert_eq!(
            *store.events.lock().unwrap(),
            ["save_cache", "save_ledger", "save_ledger", "save_cache"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_response_cache_save_keeps_the_cache_changed_in_memory() {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-draft-gated-cache-failure-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(InjectedStore::in_data_dir(&dir));
        let now = 5_400_000;
        seed_consent_and_cache(&store, now);
        let core = Arc::new(Mutex::new(Core::open_with_store(store.clone(), now)));
        store.events.lock().unwrap().clear();
        store.fail_cache_save.store(true, Ordering::SeqCst);
        let ticket = RequestTicket {
            id: 92,
            consent_generation: 1,
            request: OutgoingRequest::HeroStats,
            purpose: RequestPurpose::PublicTable,
            ledger_at_ms: None,
        };
        core.lock().unwrap().active = Some(ticket);

        finish_with_gates(
            &core,
            &WriterGates::default(),
            ticket,
            Ok(HttpResponse {
                status: 200,
                retry_after: None,
                rate_limit_remaining_minute: None,
                rate_limit_remaining_day: None,
                body: valid_two_hero_stats(),
            }),
            now + 1,
        );

        let state = core.lock().unwrap();
        assert_eq!(state.cache.hero_stats.as_ref().unwrap().value.len(), 2);
        assert_eq!(state.failure, Some(crate::hero_stats::Failure::Network));
        drop(state);
        assert_eq!(*store.events.lock().unwrap(), ["save_cache"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_and_view_commands_reject_every_non_control_label() {
        assert!(control_window_allowed("control"));
        for label in ["draft", "main", "overlay", "hud", ""] {
            assert!(!control_window_allowed(label));
        }
    }

    #[test]
    fn retry_after_accepts_seconds_and_http_date_with_one_hour_fallback() {
        assert_eq!(parse_retry_after("12", 10_000), 12_000);
        let date = parse_http_date_ms("Sun, 06 Nov 1994 08:49:37 GMT").unwrap();
        assert_eq!(date, 784_111_777_000);
        assert_eq!(
            parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", date - 10_000),
            10_000
        );
        assert_eq!(parse_retry_after("not a date", 10_000), 3_600_000);
    }

    #[test]
    fn consent_chip_clock_starts_at_first_verified_draft_and_does_not_restart() {
        let dir = std::env::temp_dir().join(format!("kohbor-draft-chip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let core = Mutex::new(core(&dir, 1_000_000));
        let gates = WriterGates::default();
        let first_draft = std::time::Instant::now();
        observe_with_cache_gate(
            &core,
            &gates,
            DraftObservation::default(),
            Default::default(),
            MonitorState::default(),
            1_000_000,
            first_draft,
        );
        assert_eq!(core.lock().unwrap().consent_chip_until, None);

        let valid = DraftObservation {
            phase: Some(crate::hero_stats::DraftPhase::HeroSelection),
            admitted_session: true,
            ownership_verified: true,
            session_epoch: Some(1),
            age_ms: Some(0),
            own_hero_key: None,
            own_side: None,
        };
        observe_with_cache_gate(
            &core,
            &gates,
            valid.clone(),
            Default::default(),
            MonitorState::default(),
            1_000_001,
            first_draft + std::time::Duration::from_secs(2),
        );
        let deadline =
            first_draft + std::time::Duration::from_secs(2) + super::CONSENT_CHIP_DURATION;
        assert_eq!(core.lock().unwrap().consent_chip_until, Some(deadline));

        observe_with_cache_gate(
            &core,
            &gates,
            valid,
            Default::default(),
            MonitorState::default(),
            1_000_002,
            first_draft + std::time::Duration::from_secs(12),
        );
        assert_eq!(core.lock().unwrap().consent_chip_until, Some(deadline));
        assert!(!core
            .lock()
            .unwrap()
            .consent_chip_until
            .is_some_and(|until| { first_draft + std::time::Duration::from_secs(12) < until }));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn consent_revocation_drops_late_response_and_deletes_public_cache() {
        let dir = std::env::temp_dir().join(format!("kohbor-draft-revoke-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let core = Arc::new(Mutex::new(core(&dir, 1_000_000)));
        let (store, cache, ticket) = {
            let mut state = core.lock().unwrap();
            state.prefs = crate::hero_stats::DraftStatsPrefs {
                hero_stats_consent: true,
                ..Default::default()
            };
            state.cache.hero_stats = Some(crate::hero_stats::CacheEntry {
                fetched_at_ms: 1_000_000,
                value: BTreeMap::new(),
            });
            let ticket = super::RequestTicket {
                id: 1,
                consent_generation: state.consent_generation,
                request: OutgoingRequest::HeroStats,
                purpose: RequestPurpose::PublicTable,
                ledger_at_ms: None,
            };
            state.active = Some(ticket);
            state.active_cancel = Some(Cancellation::default());
            (state.store.clone(), state.cache.clone(), ticket)
        };
        store.save_cache(&cache).unwrap();
        let (_, revoked) = set_prefs_with_gates(
            &core,
            &WriterGates::default(),
            &serde_json::json!({"hero_stats_consent": false}),
            1_000_001,
            |_| {},
        )
        .unwrap();
        assert!(revoked);
        finish_with_gates(
            &core,
            &WriterGates::default(),
            ticket,
            Ok(HttpResponse {
                status: 200,
                retry_after: None,
                rate_limit_remaining_minute: None,
                rate_limit_remaining_day: None,
                body: b"[]".to_vec(),
            }),
            1_000_002,
        );
        assert!(core.lock().unwrap().cache.hero_stats.is_none());
        assert!(!dir.join(crate::hero_stats::CACHE_FILE).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn prefs_write_failure_is_reported_and_restart_stays_revoked_without_reading_cache() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-prefs-failure-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = 30_000_000;
        let store = std::sync::Arc::new(InjectedStore::in_data_dir(&dir));
        seed_consent_and_cache(&store, now);
        let core = Arc::new(Mutex::new(Core::open_with_store(store.clone(), now)));
        store.events.lock().unwrap().clear();
        store.fail_prefs_save.store(true, Ordering::SeqCst);
        let in_flight = Cancellation::default();
        core.lock().unwrap().active_cancel = Some(in_flight.clone());

        let error = set_prefs_with_gates(
            &core,
            &WriterGates::default(),
            &serde_json::json!({"hero_stats_consent": false}),
            now + 1,
            |_| store.event("cancel_in_flight"),
        )
        .unwrap_err();
        assert!(error.contains("DRAFT_STATS_PREFS_WRITE_FAILED"));
        assert!(in_flight.is_cancelled());
        let state = core.lock().unwrap();
        assert!(!state.prefs.hero_stats_consent);
        assert!(state.cache.hero_stats.is_none());
        assert_eq!(
            *store.events.lock().unwrap(),
            [
                "cancel_in_flight",
                "save_prefs",
                "delete_cache",
                "save_ledger"
            ]
        );
        assert!(!dir.join(crate::hero_stats::CACHE_FILE).exists());
        assert!(state.ledger.revocation_pending);
        drop(state);

        store.fail_prefs_save.store(false, Ordering::SeqCst);
        store.events.lock().unwrap().clear();
        let restarted = Core::open_with_store(store.clone(), now + 2);
        assert!(!restarted.prefs.hero_stats_consent);
        assert!(restarted.cache.hero_stats.is_none());
        assert_eq!(
            *store.events.lock().unwrap(),
            ["load_prefs", "load_ledger", "delete_cache"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_delete_failure_is_reported_and_restart_deletes_before_any_cache_read() {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-draft-delete-failure-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = 40_000_000;
        let store = std::sync::Arc::new(InjectedStore::in_data_dir(&dir));
        seed_consent_and_cache(&store, now);
        let core = Arc::new(Mutex::new(Core::open_with_store(store.clone(), now)));
        store.events.lock().unwrap().clear();
        store.fail_cache_delete.store(true, Ordering::SeqCst);

        let result = set_prefs_with_gates(
            &core,
            &WriterGates::default(),
            &serde_json::json!({"hero_stats_consent": false}),
            now + 1,
            |_| {},
        );
        assert!(result.is_err());
        let state = core.lock().unwrap();
        assert!(!state.prefs.hero_stats_consent);
        assert!(state.cache.hero_stats.is_none());
        assert_eq!(
            state.failure,
            Some(crate::hero_stats::Failure::CacheDeleteFailed)
        );
        drop(state);
        assert_eq!(
            *store.events.lock().unwrap(),
            ["save_prefs", "delete_cache", "save_ledger"]
        );
        assert!(dir.join(crate::hero_stats::CACHE_FILE).exists());

        store.fail_cache_delete.store(false, Ordering::SeqCst);
        store.events.lock().unwrap().clear();
        let restarted = Core::open_with_store(store.clone(), now + 2);
        assert!(!restarted.prefs.hero_stats_consent);
        assert!(restarted.cache.hero_stats.is_none());
        assert!(!dir.join(crate::hero_stats::CACHE_FILE).exists());
        assert_eq!(
            *store.events.lock().unwrap(),
            ["load_prefs", "delete_cache", "load_ledger", "save_ledger"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_deletion_failure_is_reported_and_old_cache_stays_inaccessible() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-revoke-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(crate::hero_stats::CACHE_FILE)).unwrap();
        let core = Arc::new(Mutex::new(core(&dir, 2_000_000)));
        {
            let mut state = core.lock().unwrap();
            state.prefs = crate::hero_stats::DraftStatsPrefs {
                hero_stats_consent: true,
                ..Default::default()
            };
            state.cache.hero_stats = Some(crate::hero_stats::CacheEntry {
                fetched_at_ms: 2_000_000,
                value: BTreeMap::new(),
            });
        }
        let error = set_prefs_with_gates(
            &core,
            &WriterGates::default(),
            &serde_json::json!({"hero_stats_consent": false}),
            2_000_001,
            |_| {},
        )
        .unwrap_err();
        core.lock().unwrap().rebuild_view(2_000_001, Instant::now());
        assert!(error.contains("DRAFT_STATS_CACHE_DELETE_FAILED"));
        let state = core.lock().unwrap();
        assert!(state.cache.hero_stats.is_none());
        assert!(state.ledger.cache_delete_failed);
        assert_eq!(
            state.failure,
            Some(crate::hero_stats::Failure::CacheDeleteFailed)
        );
        assert_eq!(
            state.view.source.failure,
            Some(crate::hero_stats::Failure::CacheDeleteFailed)
        );
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn expired_public_and_duration_entries_are_removed_before_the_pick_card_is_built() {
        let dir = std::env::temp_dir().join(format!("kohbor-draft-expired-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = 1_000_000_000;
        let expired_at = now - (7 * 24 * 60 * 60 * 1000) - 1;
        let mut core = core(&dir, now);
        core.prefs.hero_stats_consent = true;
        core.cache = public_cache(expired_at);
        core.cache
            .own_durations
            .push(crate::hero_stats::cache::DurationEntry {
                hero_id: 1,
                fetched_at_ms: expired_at,
                last_used_at_ms: expired_at,
                value: BTreeMap::from([(
                    2_400,
                    crate::hero_stats::parse::Counts {
                        games: 300,
                        wins: 150,
                    },
                )]),
            });
        core.observation = DraftObservation {
            phase: Some(crate::hero_stats::DraftPhase::HeroSelection),
            admitted_session: true,
            ownership_verified: true,
            session_epoch: Some(1),
            age_ms: Some(0),
            own_hero_key: Some("npc_dota_hero_test".to_owned()),
            own_side: None,
        };
        core.current_pick = Some((Some(1), "npc_dota_hero_test".to_owned()));
        core.monitor = MonitorState {
            monitor: Some(super::super::Monitor {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }),
            scale_factor: 1.0,
        };

        core.rebuild_view(now, std::time::Instant::now());

        assert!(core.cache.hero_stats.is_none());
        assert!(core.cache.lane_roles.iter().all(Option::is_none));
        assert!(core.cache.own_durations.is_empty());
        let card = core.view.pick_card.as_ref().unwrap();
        assert_eq!(card.hero_id, None);
        assert_eq!(card.name, None);
        assert_eq!(card.games, None);
        assert_eq!(card.win_rate_tenths, None);
        assert!(card.durations.cells.iter().all(|cell| cell.games.is_none()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn column_logs_consent_off_as_the_hidden_reason_after_the_chip_expires() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-column-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = 60_000_000;
        let core = Mutex::new(core(&dir, now));
        let gates = WriterGates::default();
        assert!(!core.lock().unwrap().prefs.hero_stats_consent);
        let monitor = MonitorState {
            monitor: Some(super::super::Monitor {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }),
            scale_factor: 1.0,
        };
        let draft = DraftObservation {
            phase: Some(crate::hero_stats::DraftPhase::HeroSelection),
            admitted_session: true,
            ownership_verified: true,
            session_epoch: Some(2),
            age_ms: Some(0),
            own_hero_key: None,
            own_side: None,
        };
        let start = std::time::Instant::now();
        let logs = crate::logging::collect_test_logs(|| {
            observe_with_cache_gate(
                &core,
                &gates,
                draft.clone(),
                Default::default(),
                monitor,
                now,
                start,
            );
            observe_with_cache_gate(
                &core,
                &gates,
                draft.clone(),
                Default::default(),
                monitor,
                now,
                start,
            );
            observe_with_cache_gate(
                &core,
                &gates,
                draft,
                Default::default(),
                monitor,
                now + 9_000,
                start + super::CONSENT_CHIP_DURATION + std::time::Duration::from_secs(1),
            );
        });
        let column: Vec<_> = logs.iter().filter(|e| e.module == "draft").collect();
        assert_eq!(column.len(), 2, "logged on change only: {column:?}");
        assert_eq!(column[0].event, "column_shown");
        assert_eq!(column[0].fields["mode"], "consent_chip");
        assert_eq!(column[0].fields["consent"], "off");
        assert_eq!(column[1].event, "column_hidden");
        assert_eq!(column[1].fields["reason"], "consent_off");
        assert_eq!(column[1].fields["data_state"], "consent_off");
        assert_eq!(column[1].fields["identified"], 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ownership_mismatch_hides_the_pick_card_and_drops_old_values_in_one_update() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-mismatch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = 60_000_000;
        let core = Mutex::new(core(&dir, now));
        let gates = WriterGates::default();
        {
            let mut state = core.lock().unwrap();
            state.prefs.hero_stats_consent = true;
            state.cache_blocked = false;
            state.cache = public_cache(now);
        }
        let monitor = MonitorState {
            monitor: Some(super::super::Monitor {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }),
            scale_factor: 1.0,
        };
        let first = DraftObservation {
            phase: Some(crate::hero_stats::DraftPhase::HeroSelection),
            admitted_session: true,
            ownership_verified: true,
            session_epoch: Some(2),
            age_ms: Some(0),
            own_hero_key: Some("npc_dota_hero_test".to_owned()),
            own_side: None,
        };
        let now_instant = std::time::Instant::now();
        observe_with_cache_gate(
            &core,
            &gates,
            first,
            Default::default(),
            monitor,
            now,
            now_instant,
        );
        let state = core.lock().unwrap();
        let shown = state.view.pick_card.as_ref().unwrap();
        assert_eq!(state.view.mode, crate::hero_stats::view::Mode::PickCard);
        assert_eq!(shown.hero_id, Some(1));
        assert_eq!(shown.win_rate_tenths, Some(500));
        drop(state);

        let mismatch = DraftObservation {
            phase: Some(crate::hero_stats::DraftPhase::HeroSelection),
            admitted_session: true,
            ownership_verified: false,
            session_epoch: Some(2),
            age_ms: Some(1),
            own_hero_key: None,
            own_side: None,
        };
        observe_with_cache_gate(
            &core,
            &gates,
            mismatch,
            Default::default(),
            monitor,
            now + 1,
            now_instant,
        );
        let state = core.lock().unwrap();
        assert_eq!(state.current_pick, None);
        assert_eq!(state.view.mode, crate::hero_stats::view::Mode::Hidden);
        assert!(!state.view.overlay.visible);
        assert!(state.view.pick_card.is_none());
        assert!(state.view.suggestions.is_none());
        let serialized = serde_json::to_string(&state.view).unwrap();
        assert!(!serialized.contains("Test Hero"));
        assert!(!serialized.contains(r#""win_rate_tenths":500"#));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mock_transport_never_contacts_the_network_and_429_sets_retry_state() {
        let dir = std::env::temp_dir().join(format!("kohbor-draft-429-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mock = MockTransport::default();
        let request = OutgoingRequest::LaneRoles(LaneRole::Safe);
        let result = mock.get(request, &Cancellation::default()).unwrap();
        assert_eq!(result.status, 200);
        assert_eq!(*mock.requests.lock().unwrap(), [request]);
        let core = Mutex::new(core(&dir, 5_000_000));
        let ticket = {
            let mut state = core.lock().unwrap();
            state.prefs.hero_stats_consent = true;
            let ticket = super::RequestTicket {
                id: 1,
                consent_generation: state.consent_generation,
                request,
                purpose: RequestPurpose::PublicTable,
                ledger_at_ms: None,
            };
            state.active = Some(ticket);
            ticket
        };
        finish_with_gates(
            &core,
            &WriterGates::default(),
            ticket,
            Ok(HttpResponse {
                status: 429,
                retry_after: Some("60".to_owned()),
                rate_limit_remaining_minute: None,
                rate_limit_remaining_day: None,
                body: Vec::new(),
            }),
            5_000_000,
        );
        let state = core.lock().unwrap();
        assert_eq!(state.failure, Some(crate::hero_stats::Failure::RateLimited));
        assert_eq!(state.retry_after_ms, Some(60_000));
        assert_eq!(state.retry_not_before_ms, Some(5_060_000));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fetch_outcomes_are_logged_with_a_class_and_no_url_or_body() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-fetch-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let core = Mutex::new(core(&dir, 5_000_000));
        let consent_generation = {
            let mut state = core.lock().unwrap();
            state.prefs.hero_stats_consent = true;
            state.consent_generation
        };
        let network = super::RequestTicket {
            id: 1,
            consent_generation,
            request: OutgoingRequest::HeroStats,
            purpose: RequestPurpose::PublicTable,
            ledger_at_ms: None,
        };
        let status = super::RequestTicket {
            id: 2,
            request: OutgoingRequest::LaneRoles(LaneRole::Mid),
            ..network
        };
        let gates = WriterGates::default();
        let logs = crate::logging::collect_test_logs(|| {
            finish_with_gates(
                &core,
                &gates,
                network,
                Err(TransportError::Network),
                5_000_000,
            );
            finish_with_gates(
                &core,
                &gates,
                status,
                Ok(HttpResponse {
                    status: 503,
                    retry_after: None,
                    rate_limit_remaining_minute: None,
                    rate_limit_remaining_day: None,
                    body: b"secret body".to_vec(),
                }),
                5_000_001,
            );
        });
        let failed: Vec<_> = logs.iter().filter(|e| e.event == "fetch_failed").collect();
        assert_eq!(failed.len(), 2);
        assert_eq!(failed[0].fields["kind"], "hero_stats");
        assert_eq!(failed[0].fields["class"], "network");
        assert_eq!(failed[1].fields["kind"], "lane_roles_2");
        assert_eq!(failed[1].fields["class"], "http_status");
        assert_eq!(failed[1].fields["http_status"], 503);
        for entry in &logs {
            let text = serde_json::to_string(entry).unwrap();
            assert!(!text.contains("secret body") && !text.contains("opendota.com"));
            assert!(!text.contains("lane_role="));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn transport_failure_sends_one_table_request_across_repeated_ticks() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-no-retry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let core = Mutex::new(core(&dir, 10_000_000));
        let gates = WriterGates::default();
        {
            let mut state = core.lock().unwrap();
            state.prefs.hero_stats_consent = true;
            state.refresh_pending = true;
        }

        let mut sends = Vec::new();
        let (ticket, _) = prepare_next_request(&core, &gates, 10_000_000).unwrap();
        sends.push(ticket.request);
        finish_with_gates(
            &core,
            &gates,
            ticket,
            Err(TransportError::Network),
            10_000_001,
        );
        for tick in 1..=20 {
            if let Some((ticket, _)) =
                prepare_next_request(&core, &gates, 10_000_001 + tick * 1_000)
            {
                sends.push(ticket.request);
            }
        }
        assert_eq!(sends, [OutgoingRequest::HeroStats]);
        core.lock().unwrap().retry(10_030_000).unwrap();
        let (retried, _) = prepare_next_request(&core, &gates, 10_030_001).unwrap();
        assert_eq!(retried.request, OutgoingRequest::HeroStats);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// STATS-002 (owner decision 2026-11-22): a table request counts once a connect or send was
    /// attempted, success or failure; a failure before any network I/O does not count.
    #[test]
    fn only_requests_that_reached_the_network_count_toward_the_table_budget() {
        let cases: [(&str, Result<HttpResponse, TransportError>, usize); 6] = [
            ("setup failure before I/O", Err(TransportError::NotSent), 0),
            (
                "cancelled before send",
                Err(TransportError::CancelledBeforeSend),
                0,
            ),
            ("connect failure", Err(TransportError::Network), 1),
            ("timeout", Err(TransportError::Timeout), 1),
            (
                "HTTP error",
                Ok(HttpResponse {
                    status: 503,
                    retry_after: None,
                    rate_limit_remaining_minute: None,
                    rate_limit_remaining_day: None,
                    body: Vec::new(),
                }),
                1,
            ),
            ("oversize body", Err(TransportError::TooLarge), 1),
        ];
        for (index, (name, result, expected)) in cases.into_iter().enumerate() {
            let dir = std::env::temp_dir().join(format!(
                "kohbor-draft-budget-{}-{index}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let now = 30_000_000;
            let core = Mutex::new(core(&dir, now));
            let gates = WriterGates::default();
            {
                let mut state = core.lock().unwrap();
                state.prefs.hero_stats_consent = true;
                state.refresh_pending = true;
            }
            let (ticket, _) = prepare_next_request(&core, &gates, now).unwrap();
            assert_eq!(ticket.request, OutgoingRequest::HeroStats);
            assert_eq!(ticket.ledger_at_ms, Some(now));
            assert_eq!(
                core.lock().unwrap().ledger.table_count_24h(now),
                1,
                "{name}: counted at dispatch"
            );
            let logs = crate::logging::collect_test_logs(|| {
                finish_with_gates(&core, &gates, ticket, result, now + 1)
            });
            assert_eq!(
                core.lock().unwrap().ledger.table_count_24h(now + 1),
                expected,
                "{name}"
            );
            // The saved ledger agrees, so a restart keeps the same count.
            let reloaded = crate::hero_stats::budget::LedgerStore::in_data_dir(&dir).load(now + 2);
            assert_eq!(
                reloaded.table_count_24h(now + 2),
                expected,
                "{name}: persisted"
            );
            let failed = logs
                .iter()
                .find(|entry| entry.event == "fetch_failed")
                .unwrap_or_else(|| panic!("{name}: fetch_failed logged"));
            assert_eq!(failed.fields["counted"], expected == 1, "{name}");
            assert_eq!(
                logs.iter().any(|entry| entry.event == "fetch_not_counted"),
                expected == 0,
                "{name}"
            );
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn duration_429_does_not_send_again_after_retry_after_expires() {
        let dir =
            std::env::temp_dir().join(format!("kohbor-draft-duration-429-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = 20_000_000;
        let core = Mutex::new(core(&dir, now));
        let gates = WriterGates::default();
        {
            let mut state = core.lock().unwrap();
            state.prefs.hero_stats_consent = true;
            state.refresh_pending = false;
            state.cache.hero_stats = Some(crate::hero_stats::CacheEntry {
                fetched_at_ms: now,
                value: crate::hero_stats::parse::parse_hero_stats(&valid_hero_stats()).unwrap(),
            });
            state.current_pick = Some((Some(1), "npc_dota_hero_test".to_owned()));
            state.pick_generation = 1;
        }

        let (ticket, _) = prepare_next_request(&core, &gates, now).unwrap();
        let mut sends = vec![ticket.request];
        finish_with_gates(
            &core,
            &gates,
            ticket,
            Ok(HttpResponse {
                status: 429,
                retry_after: Some("1".to_owned()),
                rate_limit_remaining_minute: None,
                rate_limit_remaining_day: None,
                body: Vec::new(),
            }),
            now,
        );
        if let Some((ticket, _)) = prepare_next_request(&core, &gates, now + 1_001) {
            sends.push(ticket.request);
        }
        assert_eq!(
            sends,
            [OutgoingRequest::OwnHeroDurations(
                crate::hero_stats::request::HeroId::new(1).unwrap()
            )]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_duration_stays_latched_across_ticks_and_a_different_hero_can_send() {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-draft-duration-latch-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = 70_000_000;
        let core = Mutex::new(core(&dir, now));
        let gates = WriterGates::default();
        {
            let mut state = core.lock().unwrap();
            state.prefs.hero_stats_consent = true;
            state.refresh_pending = false;
            state.cache.hero_stats = Some(crate::hero_stats::CacheEntry {
                fetched_at_ms: now,
                value: crate::hero_stats::parse::parse_hero_stats(&valid_two_hero_stats()).unwrap(),
            });
            state.current_pick = Some((Some(1), "npc_dota_hero_test".to_owned()));
            state.pick_generation = 1;
        }

        let (ticket, _) = prepare_next_request(&core, &gates, now).unwrap();
        let mut sends = vec![ticket.request];
        finish_with_gates(&core, &gates, ticket, Err(TransportError::Network), now + 1);
        for tick in 1..=10 {
            if let Some((ticket, _)) = prepare_next_request(&core, &gates, now + 1 + tick * 1_000) {
                sends.push(ticket.request);
            }
        }
        assert_eq!(sends.len(), 1);

        observe_with_cache_gate(
            &core,
            &gates,
            DraftObservation {
                phase: Some(crate::hero_stats::DraftPhase::HeroSelection),
                admitted_session: true,
                ownership_verified: true,
                session_epoch: Some(1),
                age_ms: Some(0),
                own_hero_key: Some("npc_dota_hero_test_two".to_owned()),
                own_side: None,
            },
            Default::default(),
            MonitorState::default(),
            now + 20_000,
            std::time::Instant::now(),
        );
        let (next_ticket, _) = prepare_next_request(&core, &gates, now + 20_001).unwrap();
        assert_eq!(
            next_ticket.request,
            OutgoingRequest::OwnHeroDurations(crate::hero_stats::request::HeroId::new(2).unwrap())
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn table_fetch_plan_is_closed_to_hero_stats_and_three_fixed_lanes() {
        let dir = std::env::temp_dir().join(format!("kohbor-draft-routes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let core = Mutex::new(core(&dir, 8_000_000));
        let gates = WriterGates::default();
        {
            let mut state = core.lock().unwrap();
            state.prefs.hero_stats_consent = true;
            state.refresh_pending = true;
        }
        let mut requests = Vec::new();
        for i in 0..4 {
            let Some((ticket, _)) = prepare_next_request(&core, &gates, 8_000_000 + i) else {
                break;
            };
            requests.push(ticket.request);
            let body = match ticket.request {
                OutgoingRequest::HeroStats => valid_hero_stats(),
                OutgoingRequest::LaneRoles(_) => b"[]".to_vec(),
                OutgoingRequest::OwnHeroDurations(_) => unreachable!(),
                OutgoingRequest::BenchmarksHeroes | OutgoingRequest::Benchmarks(..) => {
                    unreachable!()
                }
            };
            finish_with_gates(
                &core,
                &gates,
                ticket,
                Ok(HttpResponse {
                    status: 200,
                    retry_after: None,
                    rate_limit_remaining_minute: None,
                    rate_limit_remaining_day: None,
                    body,
                }),
                8_000_000 + i,
            );
        }
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[0], OutgoingRequest::HeroStats);
        assert_eq!(requests[1], OutgoingRequest::LaneRoles(LaneRole::Safe));
        assert_eq!(requests[2], OutgoingRequest::LaneRoles(LaneRole::Mid));
        assert_eq!(requests[3], OutgoingRequest::LaneRoles(LaneRole::Off));
        let _ = DraftObservation::default();
        let _ = std::fs::remove_dir_all(dir);
    }
}

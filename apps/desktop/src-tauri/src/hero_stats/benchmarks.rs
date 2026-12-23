//! Optional OpenDota hero benchmarks for the Analytics compare view (all ranks, or the player's
//! own selected bracket under a separate opt-in).
//!
//! Requests are represented by the closed `OutgoingRequest` enum, use the existing WinHTTP
//! transport, and contain no account, match, player, or canonical hero-key data. A rank filter
//! (`bracket`) is added only under the separate `benchmarks_bracket_on` opt-in and only from the
//! player's own saved selection.

use super::budget::DAY_MS;
use super::request::{BenchmarkBracket, HeroId, OutgoingRequest};
use super::transport::{Cancellation, HttpResponse, Transport, TransportError};
use crate::util::lock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const CACHE_FILE: &str = "hero-benchmarks-cache.json";
pub(crate) const LEDGER_FILE: &str = "hero-benchmarks-request-ledger.json";
const SCHEMA_VERSION: u8 = 1;
const REQUEST_BUDGET: usize = 4;
const MAX_CACHE_BYTES: usize = 4 * 1024 * 1024;
const MAX_CACHED_HEROES: usize = 512;

type HeroIdLookup = dyn Fn(&str) -> Option<u32> + Send + Sync;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PercentilePoint {
    pub(crate) percentile: f64,
    pub(crate) value: f64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct HeroBenchmarks {
    pub(crate) hero_id: u32,
    #[serde(default)]
    pub(crate) gold_per_min: Option<Vec<PercentilePoint>>,
    #[serde(default)]
    pub(crate) xp_per_min: Option<Vec<PercentilePoint>>,
    #[serde(default)]
    pub(crate) kills_per_min: Option<Vec<PercentilePoint>>,
    #[serde(default)]
    pub(crate) last_hits_per_min: Option<Vec<PercentilePoint>>,
    #[serde(default)]
    pub(crate) hero_damage_per_min: Option<Vec<PercentilePoint>>,
    #[serde(default)]
    pub(crate) hero_healing_per_min: Option<Vec<PercentilePoint>>,
    #[serde(default)]
    pub(crate) tower_damage: Option<Vec<PercentilePoint>>,
}

impl HeroBenchmarks {
    fn valid(&self, expected_id: u32) -> bool {
        self.hero_id == expected_id
            && [
                &self.gold_per_min,
                &self.xp_per_min,
                &self.kills_per_min,
                &self.last_hits_per_min,
                &self.hero_damage_per_min,
                &self.hero_healing_per_min,
                &self.tower_damage,
            ]
            .into_iter()
            .flatten()
            .all(|curve| valid_curve(curve))
    }
}

fn valid_curve(curve: &[PercentilePoint]) -> bool {
    if curve.is_empty()
        || curve.iter().any(|point| {
            !point.percentile.is_finite()
                || !(0.0..=100.0).contains(&point.percentile)
                || !point.value.is_finite()
                || point.value < 0.0
        })
    {
        return false;
    }
    let mut points = curve.to_vec();
    points.sort_by(|left, right| left.percentile.total_cmp(&right.percentile));
    points
        .windows(2)
        .all(|pair| pair[0].percentile < pair[1].percentile && pair[0].value <= pair[1].value)
}

fn parse_curve(value: Option<&Value>) -> Option<Vec<PercentilePoint>> {
    let points = value?.as_array()?;
    if points.is_empty() {
        return None;
    }
    let curve: Vec<PercentilePoint> = points
        .iter()
        .map(|point| {
            Some(PercentilePoint {
                percentile: point.get("percentile")?.as_f64()?,
                value: point.get("value")?.as_f64()?,
            })
        })
        .collect::<Option<_>>()?;
    valid_curve(&curve).then_some(curve)
}

/// Parse each known metric independently. A missing or malformed field stays unknown while valid
/// partial fields survive. The top-level hero ID must match the request.
pub(crate) fn parse_benchmarks(body: &[u8], expected_id: u32) -> Option<HeroBenchmarks> {
    if body.len() > MAX_CACHE_BYTES || expected_id == 0 {
        return None;
    }
    let root: Value = serde_json::from_slice(body).ok()?;
    let hero_id = u32::try_from(root.get("hero_id")?.as_u64()?).ok()?;
    if hero_id != expected_id {
        return None;
    }
    let result = root.get("result")?.as_object()?;
    let parsed = HeroBenchmarks {
        hero_id,
        gold_per_min: parse_curve(result.get("gold_per_min")),
        xp_per_min: parse_curve(result.get("xp_per_min")),
        kills_per_min: parse_curve(result.get("kills_per_min")),
        last_hits_per_min: parse_curve(result.get("last_hits_per_min")),
        hero_damage_per_min: parse_curve(result.get("hero_damage_per_min")),
        hero_healing_per_min: parse_curve(result.get("hero_healing_per_min")),
        tower_damage: parse_curve(result.get("tower_damage")),
    };
    parsed.valid(expected_id).then_some(parsed)
}

fn canonical_hero_key(value: &str) -> bool {
    value.strip_prefix("npc_dota_hero_").is_some_and(|tail| {
        !tail.is_empty()
            && tail
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

/// OpenDota's static hero list is used only when the consented hero-stats cache lacks an ID.
/// Invalid and ambiguous rows are omitted instead of receiving a fabricated ID.
fn parse_hero_ids(body: &[u8]) -> Option<BTreeMap<String, u32>> {
    if body.len() > MAX_CACHE_BYTES {
        return None;
    }
    let root: Value = serde_json::from_slice(body).ok()?;
    let rows = root.as_array()?;
    let mut result = BTreeMap::new();
    let mut duplicate_keys = HashSet::new();
    for row in rows {
        let Some(id) = row
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .filter(|id| *id > 0)
        else {
            continue;
        };
        let Some(key) = row.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !canonical_hero_key(key) {
            continue;
        }
        if result.contains_key(key) {
            result.remove(key);
            duplicate_keys.insert(key.to_owned());
            continue;
        }
        if !duplicate_keys.contains(key) {
            result.insert(key.to_owned(), id);
        }
    }
    Some(result)
}

/// Cache key for one benchmark table: `"86"` for all ranks (the key format used before the bracket
/// opt-in existed, so older cache files stay valid) and `"86:3"` for hero 86 filtered to bracket 3.
fn cache_key(hero_id: u32, bracket: Option<BenchmarkBracket>) -> String {
    match bracket {
        Some(bracket) => format!("{hero_id}:{}", bracket.get()),
        None => hero_id.to_string(),
    }
}

fn parse_cache_key(key: &str) -> Option<(u32, Option<u8>)> {
    let (id, bracket) = match key.split_once(':') {
        Some((id, bracket)) => (id, Some(bracket)),
        None => (key, None),
    };
    let id = id.parse::<u32>().ok().filter(|id| *id > 0)?;
    let bracket = match bracket {
        Some(text) => Some(
            text.parse::<u8>()
                .ok()
                .and_then(BenchmarkBracket::new)?
                .get(),
        ),
        None => None,
    };
    (cache_key(id, bracket.and_then(BenchmarkBracket::new)) == key).then_some((id, bracket))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CachedHeroBenchmarks {
    fetched_at_ms: u64,
    value: HeroBenchmarks,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct BenchmarksCache {
    schema_version: u8,
    heroes_fetched_at_ms: Option<u64>,
    hero_ids: BTreeMap<String, u32>,
    /// Keyed by [`cache_key`]; all-rank entries keep the plain numeric key.
    benchmarks: BTreeMap<String, CachedHeroBenchmarks>,
}

impl BenchmarksCache {
    fn valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.hero_ids.len() <= MAX_CACHED_HEROES
            && self
                .hero_ids
                .iter()
                .all(|(key, id)| canonical_hero_key(key) && *id > 0)
            && self.benchmarks.len() <= MAX_CACHED_HEROES
            && self.benchmarks.iter().all(|(key, cached)| {
                parse_cache_key(key).is_some_and(|(id, _)| cached.value.valid(id))
            })
    }
}

struct CacheStore {
    path: PathBuf,
}

impl CacheStore {
    fn in_data_dir(dir: &Path) -> Self {
        Self {
            path: dir.join(CACHE_FILE),
        }
    }

    fn load(&self) -> BenchmarksCache {
        std::fs::read(&self.path)
            .ok()
            .filter(|bytes| bytes.len() <= MAX_CACHE_BYTES)
            .and_then(|bytes| serde_json::from_slice::<BenchmarksCache>(&bytes).ok())
            .filter(BenchmarksCache::valid)
            .unwrap_or_default()
    }

    fn save(&self, cache: &BenchmarksCache) -> Result<(), String> {
        let mut stored = cache.clone();
        stored.schema_version = SCHEMA_VERSION;
        let bytes =
            serde_json::to_vec(&stored).map_err(|_| "BENCHMARKS_CACHE_WRITE_FAILED".to_owned())?;
        crate::atomic::write(&self.path, &bytes)
            .map_err(|_| "BENCHMARKS_CACHE_WRITE_FAILED".to_owned())
    }

    fn delete(&self) -> Result<(), String> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("BENCHMARKS_CACHE_DELETE_FAILED".to_owned()),
        }
    }
}

trait CachePersistence: Send + Sync {
    fn load(&self) -> BenchmarksCache;
    fn save(&self, cache: &BenchmarksCache) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

impl CachePersistence for CacheStore {
    fn load(&self) -> BenchmarksCache {
        CacheStore::load(self)
    }

    fn save(&self, cache: &BenchmarksCache) -> Result<(), String> {
        CacheStore::save(self, cache)
    }

    fn delete(&self) -> Result<(), String> {
        CacheStore::delete(self)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RequestLedger {
    schema_version: u8,
    requests_ms: Vec<u64>,
}

impl RequestLedger {
    fn in_window(timestamp_ms: u64, now_ms: u64) -> bool {
        timestamp_ms > now_ms || now_ms.saturating_sub(timestamp_ms) < DAY_MS
    }

    fn load(path: &Path, now_ms: u64) -> Self {
        let parsed = std::fs::read(path)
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
            .retain(|timestamp| Self::in_window(*timestamp, now_ms));
    }

    fn count_24h(&self, now_ms: u64) -> usize {
        self.requests_ms
            .iter()
            .filter(|timestamp| Self::in_window(**timestamp, now_ms))
            .count()
    }

    fn reserve(&mut self, now_ms: u64) -> Result<u64, ()> {
        self.prune(now_ms);
        if self.count_24h(now_ms) >= REQUEST_BUDGET {
            return Err(());
        }
        self.requests_ms.push(now_ms);
        Ok(now_ms)
    }

    fn unrecord(&mut self, timestamp_ms: u64) -> bool {
        match self
            .requests_ms
            .iter()
            .rposition(|timestamp| *timestamp == timestamp_ms)
        {
            Some(index) => {
                self.requests_ms.remove(index);
                true
            }
            None => false,
        }
    }
}

struct LedgerStore {
    path: PathBuf,
}

impl LedgerStore {
    fn in_data_dir(dir: &Path) -> Self {
        Self {
            path: dir.join(LEDGER_FILE),
        }
    }

    fn load(&self, now_ms: u64) -> RequestLedger {
        let ledger = RequestLedger::load(&self.path, now_ms);
        if self.save(&ledger).is_err() {
            crate::log_warn!(
                "draft",
                "ledger_save_failed",
                "hero stats ledger save failed",
                code = "HERO_STATS_LEDGER_SAVE_FAILED"
            );
        }
        ledger
    }

    fn save(&self, ledger: &RequestLedger) -> Result<(), String> {
        let mut stored = ledger.clone();
        stored.schema_version = SCHEMA_VERSION;
        let bytes =
            serde_json::to_vec(&stored).map_err(|_| "BENCHMARKS_LEDGER_WRITE_FAILED".to_owned())?;
        crate::atomic::write(&self.path, &bytes)
            .map_err(|_| "BENCHMARKS_LEDGER_WRITE_FAILED".to_owned())
    }
}

trait LedgerPersistence: Send + Sync {
    fn load(&self, now_ms: u64) -> RequestLedger;
    fn save(&self, ledger: &RequestLedger) -> Result<(), String>;
}

impl LedgerPersistence for LedgerStore {
    fn load(&self, now_ms: u64) -> RequestLedger {
        LedgerStore::load(self, now_ms)
    }

    fn save(&self, ledger: &RequestLedger) -> Result<(), String> {
        LedgerStore::save(self, ledger)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BenchmarksState {
    Disabled,
    Unknown,
    Loading,
    Ready,
    Offline,
    BudgetExhausted,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct BenchmarksView {
    pub(crate) enabled: bool,
    /// The separate opt-in that lets the host add the player's selected bracket to the request.
    pub(crate) bracket_enabled: bool,
    /// The bracket the shown data was requested for; `None` means all ranks.
    pub(crate) bracket: Option<u8>,
    pub(crate) state: BenchmarksState,
    pub(crate) budget_used: usize,
    pub(crate) hero_id: Option<u32>,
    pub(crate) fetched_at_ms: Option<u64>,
    pub(crate) benchmarks: Option<HeroBenchmarks>,
}

struct Inner {
    enabled: bool,
    bracket_on: bool,
    generation: u64,
    cache: BenchmarksCache,
    ledger: RequestLedger,
    state: BenchmarksState,
    current_hero_id: Option<u32>,
    current_bracket: Option<u8>,
    active_cancel: Option<Cancellation>,
}

enum RequestFailure {
    Disabled,
    BudgetExhausted,
    Offline,
    Unknown,
    Cancelled,
}

pub(crate) struct BenchmarksHost {
    cache_store: Arc<dyn CachePersistence>,
    ledger_store: Arc<dyn LedgerPersistence>,
    transport: Arc<dyn Transport>,
    hero_id_lookup: Arc<HeroIdLookup>,
    inner: Mutex<Inner>,
    pipeline: Mutex<()>,
    cache_writer: Mutex<()>,
    ledger_writer: Mutex<()>,
    assert_unlocked_io: AtomicBool,
}

impl BenchmarksHost {
    pub(crate) fn open(
        dir: &Path,
        enabled: bool,
        bracket_on: bool,
        transport: Arc<dyn Transport>,
        hero_id_lookup: Arc<HeroIdLookup>,
    ) -> Self {
        Self::open_with_stores(
            Arc::new(CacheStore::in_data_dir(dir)),
            Arc::new(LedgerStore::in_data_dir(dir)),
            enabled,
            bracket_on,
            transport,
            hero_id_lookup,
        )
    }

    fn open_with_stores(
        cache_store: Arc<dyn CachePersistence>,
        ledger_store: Arc<dyn LedgerPersistence>,
        enabled: bool,
        bracket_on: bool,
        transport: Arc<dyn Transport>,
        hero_id_lookup: Arc<HeroIdLookup>,
    ) -> Self {
        let cache_writer = Mutex::new(());
        let ledger_writer = Mutex::new(());
        let cache = {
            let _cache_writer = lock(&cache_writer);
            if enabled {
                cache_store.load()
            } else {
                if cache_store.delete().is_err() {
                    crate::log_warn!(
                        "draft",
                        "cache_delete_failed",
                        "draft statistics benchmark cache delete failed",
                        code = "HERO_STATS_CACHE_DELETE_FAILED"
                    );
                }
                BenchmarksCache::default()
            }
        };
        let now_ms = unix_millis();
        let ledger = {
            let _ledger_writer = lock(&ledger_writer);
            ledger_store.load(now_ms)
        };
        Self {
            cache_store,
            ledger_store,
            transport,
            hero_id_lookup,
            inner: Mutex::new(Inner {
                enabled,
                bracket_on,
                generation: 0,
                cache,
                ledger,
                state: if enabled {
                    BenchmarksState::Unknown
                } else {
                    BenchmarksState::Disabled
                },
                current_hero_id: None,
                current_bracket: None,
                active_cancel: None,
            }),
            pipeline: Mutex::new(()),
            cache_writer,
            ledger_writer,
            assert_unlocked_io: AtomicBool::new(false),
        }
    }

    fn cache_save(&self, cache: &BenchmarksCache) -> Result<(), String> {
        if cfg!(test) && self.assert_unlocked_io.load(Ordering::Relaxed) {
            assert!(
                self.inner.try_lock().is_ok(),
                "benchmark cache write held the state mutex"
            );
        }
        self.cache_store.save(cache)
    }

    fn cache_delete(&self) -> Result<(), String> {
        if cfg!(test) && self.assert_unlocked_io.load(Ordering::Relaxed) {
            assert!(
                self.inner.try_lock().is_ok(),
                "benchmark cache delete held the state mutex"
            );
        }
        self.cache_store.delete()
    }

    fn ledger_save(&self, ledger: &RequestLedger) -> Result<(), String> {
        if cfg!(test) && self.assert_unlocked_io.load(Ordering::Relaxed) {
            assert!(
                self.inner.try_lock().is_ok(),
                "benchmark ledger write held the state mutex"
            );
        }
        self.ledger_store.save(ledger)
    }

    pub(crate) fn view(&self) -> BenchmarksView {
        view_locked(&lock(&self.inner), unix_millis())
    }

    /// Read a hero's already cached benchmark values without changing the selected Analytics hero,
    /// request ledger, cache or transport state. Post-game display must never trigger a fetch.
    pub(crate) fn cached_for_hero_key(
        &self,
        hero_key: &str,
        selected_bracket: Option<u8>,
    ) -> BenchmarksView {
        let inner = lock(&self.inner);
        let now_ms = unix_millis();
        let budget_used = inner.ledger.count_24h(now_ms);
        let bracket = effective_bracket(&inner, selected_bracket);
        if !inner.enabled {
            return BenchmarksView {
                enabled: false,
                bracket_enabled: inner.bracket_on,
                bracket: None,
                state: BenchmarksState::Disabled,
                budget_used,
                hero_id: None,
                fetched_at_ms: None,
                benchmarks: None,
            };
        }
        if !canonical_hero_key(hero_key) {
            return BenchmarksView {
                enabled: true,
                bracket_enabled: inner.bracket_on,
                bracket: bracket.map(BenchmarkBracket::get),
                state: BenchmarksState::Unknown,
                budget_used,
                hero_id: None,
                fetched_at_ms: None,
                benchmarks: None,
            };
        }
        let hero_id = inner
            .cache
            .hero_ids
            .get(hero_key)
            .copied()
            .or_else(|| (self.hero_id_lookup)(hero_key))
            .filter(|id| *id > 0);
        let cached = hero_id.and_then(|id| inner.cache.benchmarks.get(&cache_key(id, bracket)));
        BenchmarksView {
            enabled: true,
            bracket_enabled: inner.bracket_on,
            bracket: bracket.map(BenchmarkBracket::get),
            state: if cached.is_some() {
                BenchmarksState::Ready
            } else {
                BenchmarksState::Unknown
            },
            budget_used,
            hero_id,
            fetched_at_ms: cached.map(|entry| entry.fetched_at_ms),
            benchmarks: cached.map(|entry| entry.value.clone()),
        }
    }

    pub(crate) fn set_enabled(&self, enabled: bool) -> Result<BenchmarksView, String> {
        let _cache_writer = lock(&self.cache_writer);
        let _ledger_writer = lock(&self.ledger_writer);
        let cancellation = {
            let mut inner = lock(&self.inner);
            if inner.enabled != enabled {
                inner.generation = inner.generation.wrapping_add(1);
            }
            inner.enabled = enabled;
            inner.current_hero_id = None;
            inner.current_bracket = None;
            inner.state = if enabled {
                BenchmarksState::Unknown
            } else {
                BenchmarksState::Disabled
            };
            if !enabled {
                inner.cache = BenchmarksCache::default();
            }
            inner.active_cancel.take().inspect(|token| token.cancel())
        };
        if let Some(cancellation) = cancellation {
            self.transport.cancel_request(&cancellation);
        }
        if !enabled {
            self.cache_delete()?;
        }
        Ok(self.view())
    }

    /// The separate opt-in that lets the host add the player's own selected bracket to the
    /// benchmarks request. Turning it off cancels in-flight work, rejects late results and deletes
    /// every bracket-specific cache entry; all-rank entries and the main consent are unchanged.
    pub(crate) fn set_bracket_enabled(&self, bracket_on: bool) -> Result<BenchmarksView, String> {
        let _cache_writer = lock(&self.cache_writer);
        let _ledger_writer = lock(&self.ledger_writer);
        let cancellation = {
            let mut inner = lock(&self.inner);
            if inner.bracket_on != bracket_on {
                inner.generation = inner.generation.wrapping_add(1);
            }
            inner.bracket_on = bracket_on;
            inner.active_cancel.take().inspect(|token| token.cancel())
        };
        if let Some(cancellation) = cancellation {
            self.transport.cancel_request(&cancellation);
        }
        let cache_to_save = {
            let mut inner = lock(&self.inner);
            inner.current_hero_id = None;
            inner.current_bracket = None;
            if inner.enabled {
                inner.state = BenchmarksState::Unknown;
            }
            if bracket_on {
                None
            } else {
                // Drop bracket entries from memory first; only the disk write runs unlocked.
                inner.cache.benchmarks.retain(|key, _| {
                    parse_cache_key(key).is_some_and(|(_, bracket)| bracket.is_none())
                });
                inner.enabled.then(|| inner.cache.clone())
            }
        };
        if let Some(cache) = cache_to_save {
            self.cache_save(&cache)?;
        }
        Ok(self.view())
    }

    pub(crate) fn get_for_hero(
        &self,
        hero_key: &str,
        selected_bracket: Option<u8>,
    ) -> BenchmarksView {
        let _pipeline = lock(&self.pipeline);
        if !canonical_hero_key(hero_key) {
            let mut inner = lock(&self.inner);
            inner.current_hero_id = None;
            inner.current_bracket = None;
            if inner.enabled {
                inner.state = BenchmarksState::Unknown;
            }
            return view_locked(&inner, unix_millis());
        }

        let (generation, cancellation, bracket) = {
            let mut inner = lock(&self.inner);
            if !inner.enabled {
                return view_locked(&inner, unix_millis());
            }
            let bracket = effective_bracket(&inner, selected_bracket);
            inner.current_bracket = bracket.map(BenchmarkBracket::get);
            if let Some(id) = inner.cache.hero_ids.get(hero_key).copied() {
                inner.current_hero_id = Some(id);
                if inner.cache.benchmarks.contains_key(&cache_key(id, bracket)) {
                    inner.state = BenchmarksState::Ready;
                    return view_locked(&inner, unix_millis());
                }
            }
            let cancellation = Cancellation::default();
            let generation = inner.generation;
            inner.active_cancel = Some(cancellation.clone());
            inner.current_hero_id = None;
            inner.state = BenchmarksState::Loading;
            (generation, cancellation, bracket)
        };

        let outcome = self.fetch_for_hero(hero_key, bracket, generation, &cancellation);
        let mut inner = lock(&self.inner);
        if inner.generation == generation {
            inner.active_cancel = None;
            if let Err(failure) = outcome {
                inner.state = match failure {
                    RequestFailure::Disabled | RequestFailure::Cancelled => {
                        BenchmarksState::Disabled
                    }
                    RequestFailure::BudgetExhausted => BenchmarksState::BudgetExhausted,
                    RequestFailure::Offline => BenchmarksState::Offline,
                    RequestFailure::Unknown => BenchmarksState::Unknown,
                };
            }
        }
        view_locked(&inner, unix_millis())
    }

    fn fetch_for_hero(
        &self,
        hero_key: &str,
        bracket: Option<BenchmarkBracket>,
        generation: u64,
        cancellation: &Cancellation,
    ) -> Result<(), RequestFailure> {
        let mapped = (self.hero_id_lookup)(hero_key).filter(|id| *id > 0);
        let from_public_cache = {
            let inner = lock(&self.inner);
            inner.cache.hero_ids.get(hero_key).copied()
        };
        let hero_id = if let Some(id) = mapped.or(from_public_cache) {
            Some(id)
        } else {
            let have_hero_list = lock(&self.inner).cache.heroes_fetched_at_ms.is_some();
            if !have_hero_list {
                let response =
                    self.send(generation, cancellation, OutgoingRequest::BenchmarksHeroes)?;
                if !(200..300).contains(&response.status) {
                    return Err(RequestFailure::Offline);
                }
                let Some(hero_ids) = parse_hero_ids(&response.body) else {
                    return Err(RequestFailure::Unknown);
                };
                let _cache_writer = lock(&self.cache_writer);
                let cache = {
                    let inner = lock(&self.inner);
                    ensure_current(&inner, generation, cancellation)?;
                    let mut cache = inner.cache.clone();
                    cache.hero_ids = hero_ids;
                    cache.heroes_fetched_at_ms = Some(unix_millis());
                    cache
                };
                let saved = self.cache_save(&cache).is_ok();
                lock(&self.inner).cache = cache;
                if !saved {
                    return Err(RequestFailure::Unknown);
                }
            }
            lock(&self.inner).cache.hero_ids.get(hero_key).copied()
        };
        let Some(hero_id) = hero_id.filter(|id| *id > 0) else {
            let mut inner = lock(&self.inner);
            if inner.generation == generation {
                inner.current_hero_id = None;
                inner.state = BenchmarksState::Unknown;
            }
            return Err(RequestFailure::Unknown);
        };
        {
            let mut inner = lock(&self.inner);
            ensure_current(&inner, generation, cancellation)?;
            inner.current_hero_id = Some(hero_id);
            if inner
                .cache
                .benchmarks
                .contains_key(&cache_key(hero_id, bracket))
            {
                inner.state = BenchmarksState::Ready;
                return Ok(());
            }
        }

        let response = self.send(
            generation,
            cancellation,
            OutgoingRequest::Benchmarks(
                HeroId::new(hero_id).ok_or(RequestFailure::Unknown)?,
                bracket,
            ),
        )?;
        if !(200..300).contains(&response.status) {
            return Err(RequestFailure::Offline);
        }
        let Some(benchmarks) = parse_benchmarks(&response.body, hero_id) else {
            return Err(RequestFailure::Unknown);
        };
        let _cache_writer = lock(&self.cache_writer);
        let cache = {
            let inner = lock(&self.inner);
            ensure_current(&inner, generation, cancellation)?;
            let mut cache = inner.cache.clone();
            cache.benchmarks.insert(
                cache_key(hero_id, bracket),
                CachedHeroBenchmarks {
                    fetched_at_ms: unix_millis(),
                    value: benchmarks,
                },
            );
            evict_oldest_over_limit(&mut cache);
            cache
        };
        let saved = self.cache_save(&cache).is_ok();
        lock(&self.inner).cache = cache;
        if !saved {
            return Err(RequestFailure::Unknown);
        }
        lock(&self.inner).state = BenchmarksState::Ready;
        Ok(())
    }

    fn send(
        &self,
        generation: u64,
        cancellation: &Cancellation,
        request: OutgoingRequest,
    ) -> Result<HttpResponse, RequestFailure> {
        let _ledger_writer = lock(&self.ledger_writer);
        let (at_ms, ledger) = {
            let inner = lock(&self.inner);
            ensure_current(&inner, generation, cancellation)?;
            let now_ms = unix_millis();
            let mut ledger = inner.ledger.clone();
            let at_ms = ledger
                .reserve(now_ms)
                .map_err(|_| RequestFailure::BudgetExhausted)?;
            (at_ms, ledger)
        };
        if self.ledger_save(&ledger).is_err() {
            let mut rolled_back = ledger;
            rolled_back.unrecord(at_ms);
            lock(&self.inner).ledger = rolled_back;
            return Err(RequestFailure::Unknown);
        }
        lock(&self.inner).ledger = ledger;
        drop(_ledger_writer);
        let result = self.transport.get(request, cancellation);
        let reached_network = match &result {
            Ok(_) => true,
            Err(error) => error.reached_network(),
        };
        if !reached_network {
            let _ledger_writer = lock(&self.ledger_writer);
            let mut ledger = { lock(&self.inner).ledger.clone() };
            ledger.unrecord(at_ms);
            let saved = self.ledger_save(&ledger).is_ok();
            lock(&self.inner).ledger = ledger;
            if !saved {
                crate::log_warn!(
                    "draft",
                    "ledger_save_failed",
                    "hero stats ledger save failed",
                    code = "HERO_STATS_LEDGER_SAVE_FAILED"
                );
            }
        }
        match result {
            Ok(response) => Ok(response),
            Err(
                TransportError::NotSent
                | TransportError::LocalFailure
                | TransportError::CancelledBeforeSend,
            ) => Err(RequestFailure::Unknown),
            Err(TransportError::Cancelled) if cancellation.is_cancelled() => {
                Err(RequestFailure::Cancelled)
            }
            Err(TransportError::Network | TransportError::Timeout | TransportError::TooLarge) => {
                Err(RequestFailure::Offline)
            }
            Err(TransportError::Cancelled) => Err(RequestFailure::Offline),
        }
    }
}

fn ensure_current(
    inner: &Inner,
    generation: u64,
    cancellation: &Cancellation,
) -> Result<(), RequestFailure> {
    if !inner.enabled {
        Err(RequestFailure::Disabled)
    } else if inner.generation != generation || cancellation.is_cancelled() {
        Err(RequestFailure::Cancelled)
    } else {
        Ok(())
    }
}

/// The bracket that may be added to a request: only with both consents on and a valid saved
/// selection. Anything else means all ranks and no rank data on the wire.
fn effective_bracket(inner: &Inner, selected: Option<u8>) -> Option<BenchmarkBracket> {
    if inner.enabled && inner.bracket_on {
        selected.and_then(BenchmarkBracket::new)
    } else {
        None
    }
}

/// Keep the cache inside `MAX_CACHED_HEROES` entries by dropping the oldest fetches first, so a
/// large cache is trimmed instead of being discarded whole on the next load.
fn evict_oldest_over_limit(cache: &mut BenchmarksCache) {
    while cache.benchmarks.len() > MAX_CACHED_HEROES {
        let Some(oldest) = cache
            .benchmarks
            .iter()
            .min_by_key(|(_, entry)| entry.fetched_at_ms)
            .map(|(key, _)| key.clone())
        else {
            break;
        };
        cache.benchmarks.remove(&oldest);
    }
}

fn view_locked(inner: &Inner, now_ms: u64) -> BenchmarksView {
    let bracket = inner.current_bracket.and_then(BenchmarkBracket::new);
    let cached = inner
        .current_hero_id
        .and_then(|id| inner.cache.benchmarks.get(&cache_key(id, bracket)));
    BenchmarksView {
        enabled: inner.enabled,
        bracket_enabled: inner.bracket_on,
        bracket: inner.current_bracket,
        state: if inner.enabled {
            inner.state
        } else {
            BenchmarksState::Disabled
        },
        budget_used: inner.ledger.count_24h(now_ms),
        hero_id: inner.current_hero_id,
        fetched_at_ms: cached.map(|entry| entry.fetched_at_ms),
        benchmarks: cached.map(|entry| entry.value.clone()),
    }
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{
        cache_key, parse_benchmarks, parse_cache_key, parse_hero_ids, BenchmarkBracket,
        BenchmarksCache, BenchmarksHost, BenchmarksState, CachePersistence, CacheStore,
        CachedHeroBenchmarks, HeroBenchmarks, LedgerPersistence, PercentilePoint, RequestLedger,
        CACHE_FILE, LEDGER_FILE,
    };
    use crate::hero_stats::request::OutgoingRequest;
    use crate::hero_stats::transport::{Cancellation, HttpResponse, Transport, TransportError};
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread;

    // These fixture bytes are synthetic and follow only the documented OpenDota response shape.
    const PARTIAL_BENCHMARK_FIXTURE: &[u8] = br#"{"hero_id":2,"result":{"gold_per_min":[{"percentile":10,"value":300},{"percentile":50,"value":450}],"xp_per_min":"malformed","tower_damage":[{"percentile":25,"value":0}]}}"#;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-hero-benchmarks-{tag}-{}-{}",
            std::process::id(),
            super::unix_millis()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct FixtureTransport {
        responses: Mutex<VecDeque<Result<HttpResponse, TransportError>>>,
        requests: Mutex<Vec<OutgoingRequest>>,
        cancelled: AtomicUsize,
    }

    impl FixtureTransport {
        fn new(responses: impl IntoIterator<Item = Result<HttpResponse, TransportError>>) -> Self {
            Self {
                responses: Mutex::new(responses.into_iter().collect()),
                requests: Mutex::new(Vec::new()),
                cancelled: AtomicUsize::new(0),
            }
        }
    }

    impl Transport for FixtureTransport {
        fn get(
            &self,
            request: OutgoingRequest,
            _cancellation: &Cancellation,
        ) -> Result<HttpResponse, TransportError> {
            self.requests.lock().unwrap().push(request);
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(TransportError::NotSent))
        }

        fn cancel_request(&self, cancellation: &Cancellation) {
            cancellation.cancel();
            self.cancelled.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[derive(Default)]
    struct MemoryCacheStore {
        cache: Mutex<BenchmarksCache>,
        fail_save: AtomicBool,
        fail_delete: AtomicBool,
    }

    impl CachePersistence for MemoryCacheStore {
        fn load(&self) -> BenchmarksCache {
            self.cache.lock().unwrap().clone()
        }

        fn save(&self, cache: &BenchmarksCache) -> Result<(), String> {
            if self.fail_save.load(Ordering::SeqCst) {
                return Err("CACHE_SAVE_FAILED".to_owned());
            }
            *self.cache.lock().unwrap() = cache.clone();
            Ok(())
        }

        fn delete(&self) -> Result<(), String> {
            if self.fail_delete.load(Ordering::SeqCst) {
                return Err("CACHE_DELETE_FAILED".to_owned());
            }
            *self.cache.lock().unwrap() = BenchmarksCache::default();
            Ok(())
        }
    }

    #[derive(Default)]
    struct MemoryLedgerStore {
        ledger: Mutex<RequestLedger>,
        fail_on_save: Mutex<Vec<usize>>,
        save_count: AtomicUsize,
    }

    impl MemoryLedgerStore {
        fn fail_on(&self, save_number: usize) {
            self.fail_on_save.lock().unwrap().push(save_number);
        }
    }

    impl LedgerPersistence for MemoryLedgerStore {
        fn load(&self, _now_ms: u64) -> RequestLedger {
            self.ledger.lock().unwrap().clone()
        }

        fn save(&self, ledger: &RequestLedger) -> Result<(), String> {
            let save_number = self.save_count.fetch_add(1, Ordering::SeqCst) + 1;
            if self.fail_on_save.lock().unwrap().contains(&save_number) {
                return Err("LEDGER_SAVE_FAILED".to_owned());
            }
            *self.ledger.lock().unwrap() = ledger.clone();
            Ok(())
        }
    }

    fn host_with_stores(
        cache_store: Arc<dyn CachePersistence>,
        ledger_store: Arc<dyn LedgerPersistence>,
        transport: Arc<dyn Transport>,
        enabled: bool,
        bracket_on: bool,
        hero_id: Option<u32>,
    ) -> BenchmarksHost {
        let service = BenchmarksHost::open_with_stores(
            cache_store,
            ledger_store,
            enabled,
            bracket_on,
            transport,
            Arc::new(move |key| (key == "npc_dota_hero_axe").then_some(hero_id).flatten()),
        );
        service.assert_unlocked_io.store(true, Ordering::SeqCst);
        service
    }

    struct BlockingTransport {
        started: Mutex<Option<mpsc::Sender<()>>>,
        release: Mutex<mpsc::Receiver<()>>,
        request_seen_cancelled: Arc<AtomicBool>,
    }

    impl Transport for BlockingTransport {
        fn get(
            &self,
            _request: OutgoingRequest,
            cancellation: &Cancellation,
        ) -> Result<HttpResponse, TransportError> {
            if let Some(started) = self.started.lock().unwrap().take() {
                started.send(()).unwrap();
            }
            self.release.lock().unwrap().recv().unwrap();
            self.request_seen_cancelled
                .store(cancellation.is_cancelled(), Ordering::SeqCst);
            Ok(HttpResponse {
                status: 200,
                retry_after: None,
                rate_limit_remaining_minute: None,
                rate_limit_remaining_day: None,
                body: PARTIAL_BENCHMARK_FIXTURE.to_vec(),
            })
        }
    }

    fn host(
        dir: &Path,
        transport: Arc<dyn Transport>,
        enabled: bool,
        hero_id: Option<u32>,
    ) -> BenchmarksHost {
        host_with_bracket(dir, transport, enabled, false, hero_id)
    }

    fn host_with_bracket(
        dir: &Path,
        transport: Arc<dyn Transport>,
        enabled: bool,
        bracket_on: bool,
        hero_id: Option<u32>,
    ) -> BenchmarksHost {
        let service = BenchmarksHost::open(
            dir,
            enabled,
            bracket_on,
            transport,
            Arc::new(move |key| (key == "npc_dota_hero_axe").then_some(hero_id).flatten()),
        );
        service.assert_unlocked_io.store(true, Ordering::SeqCst);
        service
    }

    fn response(body: &[u8]) -> Result<HttpResponse, TransportError> {
        Ok(HttpResponse {
            status: 200,
            retry_after: None,
            rate_limit_remaining_minute: None,
            rate_limit_remaining_day: None,
            body: body.to_vec(),
        })
    }

    #[test]
    fn post_game_cache_peek_is_hero_keyed_and_never_requests() {
        let dir = temp_dir("post-game-cache-peek");
        let mut cache = BenchmarksCache {
            schema_version: 1,
            heroes_fetched_at_ms: None,
            hero_ids: Default::default(),
            benchmarks: Default::default(),
        };
        cache.benchmarks.insert(
            "2".to_owned(),
            CachedHeroBenchmarks {
                fetched_at_ms: 123,
                value: HeroBenchmarks {
                    hero_id: 2,
                    gold_per_min: Some(vec![
                        PercentilePoint {
                            percentile: 50.0,
                            value: 400.0,
                        },
                        PercentilePoint {
                            percentile: 75.0,
                            value: 500.0,
                        },
                    ]),
                    ..HeroBenchmarks::default()
                },
            },
        );
        CacheStore::in_data_dir(&dir).save(&cache).unwrap();
        let transport = Arc::new(FixtureTransport::new([]));
        let service = host(&dir, transport.clone(), true, Some(2));

        let cached = service.cached_for_hero_key("npc_dota_hero_axe", None);
        assert!(cached.enabled);
        assert_eq!(cached.state, BenchmarksState::Ready);
        assert_eq!(cached.hero_id, Some(2));
        assert_eq!(cached.fetched_at_ms, Some(123));
        assert_eq!(
            cached.benchmarks.unwrap().gold_per_min.unwrap()[1].value,
            500.0
        );
        assert_eq!(transport.requests.lock().unwrap().len(), 0);
        assert_eq!(
            service.view().hero_id,
            None,
            "the peek does not change Analytics selection"
        );

        let other = service.cached_for_hero_key("npc_dota_hero_lion", None);
        assert_eq!(other.state, BenchmarksState::Unknown);
        assert_eq!(other.benchmarks, None);
        assert_eq!(transport.requests.lock().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn post_game_cache_peek_is_disabled_without_network_when_opt_in_is_off() {
        let dir = temp_dir("post-game-cache-peek-off");
        let transport = Arc::new(FixtureTransport::new([]));
        let service = host(&dir, transport.clone(), false, Some(2));
        let view = service.cached_for_hero_key("npc_dota_hero_axe", None);
        assert!(!view.enabled);
        assert_eq!(view.state, BenchmarksState::Disabled);
        assert_eq!(view.benchmarks, None);
        assert_eq!(transport.requests.lock().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn synthetic_partial_and_malformed_benchmark_fields_remain_unknown() {
        let parsed = parse_benchmarks(PARTIAL_BENCHMARK_FIXTURE, 2).unwrap();
        assert!(parsed.gold_per_min.is_some());
        assert!(parsed.tower_damage.is_some());
        assert!(parsed.xp_per_min.is_none());
        assert!(parsed.kills_per_min.is_none());
        assert!(parse_benchmarks(PARTIAL_BENCHMARK_FIXTURE, 3).is_none());
        assert!(parse_benchmarks(b"not json", 2).is_none());
        assert!(
            parse_hero_ids(br#"[{"id":0,"name":"npc_dota_hero_axe"},{"id":3,"name":false}]"#)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn benchmark_ledger_caps_all_request_types_and_uses_revision_four_counting() {
        let mut ledger = RequestLedger::default();
        let now = 3_000_000;
        for offset in 0..4 {
            ledger.reserve(now + offset).unwrap();
        }
        assert!(ledger.reserve(now + 5).is_err());
        assert_eq!(ledger.count_24h(now + 5), 4);

        // A response or an error after connect/send counts. Local setup and pre-send cancel do not.
        let mut requests = ledger.requests_ms.clone();
        let reserved = requests.pop().unwrap();
        assert!(response(PARTIAL_BENCHMARK_FIXTURE).is_ok());
        assert!(TransportError::Network.reached_network());
        assert!(!TransportError::NotSent.reached_network());
        assert!(!TransportError::CancelledBeforeSend.reached_network());
        assert!(ledger.unrecord(reserved));
        assert_eq!(ledger.count_24h(now + 5), 3);
    }

    #[test]
    fn live_attempt_ledger_rolls_back_local_setup_but_counts_reached_network_errors() {
        let dir = temp_dir("counting-rule");
        let transport = Arc::new(FixtureTransport::new([
            Err(TransportError::NotSent),
            Err(TransportError::Network),
            response(PARTIAL_BENCHMARK_FIXTURE),
        ]));
        let service = host(&dir, transport.clone(), true, Some(2));

        assert_eq!(
            service.get_for_hero("npc_dota_hero_axe", None).budget_used,
            0
        );
        assert_eq!(
            service.get_for_hero("npc_dota_hero_axe", None).budget_used,
            1
        );
        let ready = service.get_for_hero("npc_dota_hero_axe", None);
        assert_eq!(ready.state, BenchmarksState::Ready);
        assert_eq!(ready.budget_used, 2);
        assert_eq!(transport.requests.lock().unwrap().len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn service_stops_after_four_network_reaching_attempts_in_rolling_day() {
        let dir = temp_dir("service-budget-cap");
        let transport = Arc::new(FixtureTransport::new(
            (0..4).map(|_| Err(TransportError::Network)),
        ));
        let service = host(&dir, transport.clone(), true, Some(2));
        for used in 1..=4 {
            let view = service.get_for_hero("npc_dota_hero_axe", None);
            assert_eq!(view.budget_used, used);
        }
        let exhausted = service.get_for_hero("npc_dota_hero_axe", None);
        assert_eq!(exhausted.state, BenchmarksState::BudgetExhausted);
        assert_eq!(exhausted.budget_used, 4);
        assert_eq!(transport.requests.lock().unwrap().len(), 4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_local_mapping_requests_parameterless_hero_list_then_only_the_numeric_id() {
        let dir = temp_dir("hero-map");
        let transport = Arc::new(FixtureTransport::new([
            response(br#"[{"id":2,"name":"npc_dota_hero_axe","localized_name":"Axe"}]"#),
            response(PARTIAL_BENCHMARK_FIXTURE),
        ]));
        let service = host(&dir, transport.clone(), true, None);
        let view = service.get_for_hero("npc_dota_hero_axe", None);
        assert_eq!(view.state, BenchmarksState::Ready);
        assert_eq!(view.hero_id, Some(2));
        assert_eq!(view.budget_used, 2);
        assert!(view.fetched_at_ms.is_some());
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests[0].path(), "/api/heroes");
        assert_eq!(requests[1].path(), "/api/benchmarks?hero_id=2");
        drop(requests);
        let cached = service.get_for_hero("npc_dota_hero_axe", None);
        assert_eq!(cached.fetched_at_ms, view.fetched_at_ms);
        assert_eq!(transport.requests.lock().unwrap().len(), 2);
        assert!(dir.join(CACHE_FILE).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn consented_hero_stats_mapping_skips_the_public_hero_list_request() {
        let dir = temp_dir("consented-map");
        let transport = Arc::new(FixtureTransport::new([response(PARTIAL_BENCHMARK_FIXTURE)]));
        let service = host(&dir, transport.clone(), true, Some(2));
        let view = service.get_for_hero("npc_dota_hero_axe", None);
        assert_eq!(view.state, BenchmarksState::Ready);
        assert_eq!(view.budget_used, 1);
        assert_eq!(
            transport.requests.lock().unwrap().as_slice(),
            &[OutgoingRequest::Benchmarks(
                crate::hero_stats::request::HeroId::new(2).unwrap(),
                None
            )]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_hero_after_public_list_does_not_send_a_benchmark_request() {
        let dir = temp_dir("unknown-map");
        let transport = Arc::new(FixtureTransport::new([response(
            br#"[{"id":2,"name":"npc_dota_hero_axe"}]"#,
        )]));
        let service = host(&dir, transport.clone(), true, None);
        let view = service.get_for_hero("npc_dota_hero_lina", None);
        assert_eq!(view.state, BenchmarksState::Unknown);
        assert_eq!(view.budget_used, 1);
        assert_eq!(transport.requests.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn withdrawal_cancels_discards_a_late_response_deletes_cache_and_keeps_budget() {
        let dir = temp_dir("late-withdrawal");
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let observed_cancel = Arc::new(AtomicBool::new(false));
        let transport = Arc::new(BlockingTransport {
            started: Mutex::new(Some(started_tx)),
            release: Mutex::new(release_rx),
            request_seen_cancelled: observed_cancel.clone(),
        });
        let service = Arc::new(host(&dir, transport, true, Some(2)));
        let worker_service = service.clone();
        let worker = thread::spawn(move || worker_service.get_for_hero("npc_dota_hero_axe", None));
        started_rx.recv().unwrap();
        service.set_enabled(false).unwrap();
        release_tx.send(()).unwrap();
        let result = worker.join().unwrap();
        assert_eq!(result.state, BenchmarksState::Disabled);
        assert!(observed_cancel.load(Ordering::SeqCst));
        assert!(!dir.join(CACHE_FILE).exists());
        assert!(dir.join(LEDGER_FILE).exists());
        assert!(service.view().benchmarks.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn withdrawn_switch_is_off_and_cache_deletion_is_idempotent() {
        let dir = temp_dir("off-default");
        let cache = CacheStore::in_data_dir(&dir);
        cache.save(&super::BenchmarksCache::default()).unwrap();
        let transport = Arc::new(FixtureTransport::new([]));
        let service = host(&dir, transport, false, None);
        assert_eq!(service.view().state, BenchmarksState::Disabled);
        assert!(!dir.join(CACHE_FILE).exists());
        service.set_enabled(false).unwrap();
        assert!(!dir.join(CACHE_FILE).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn bracket(value: u8) -> Option<BenchmarkBracket> {
        BenchmarkBracket::new(value)
    }

    #[test]
    fn cache_keys_keep_the_all_rank_format_and_reject_malformed_keys() {
        assert_eq!(cache_key(86, None), "86");
        assert_eq!(cache_key(86, bracket(3)), "86:3");
        assert_eq!(parse_cache_key("86"), Some((86, None)));
        assert_eq!(parse_cache_key("86:3"), Some((86, Some(3))));
        for bad in [
            "", "0", "86:", "86:0", "86:9", "86:03", "086", "86:3:1", "x", "86 ",
        ] {
            assert_eq!(parse_cache_key(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn bracket_is_sent_only_with_both_opt_ins_and_a_selected_bracket() {
        let cases: [(bool, bool, Option<u8>, Option<u8>); 6] = [
            (true, true, Some(3), Some(3)),
            (true, true, None, None),
            (true, false, Some(3), None),
            (false, true, Some(3), None),
            (false, false, Some(3), None),
            (true, true, Some(9), None),
        ];
        for (index, (enabled, bracket_on, selected, expected)) in cases.into_iter().enumerate() {
            let dir = temp_dir(&format!("bracket-gate-{index}"));
            let transport = Arc::new(FixtureTransport::new([response(PARTIAL_BENCHMARK_FIXTURE)]));
            let service = host_with_bracket(&dir, transport.clone(), enabled, bracket_on, Some(2));
            let view = service.get_for_hero("npc_dota_hero_axe", selected);
            let requests = transport.requests.lock().unwrap().clone();
            if enabled {
                assert_eq!(
                    requests,
                    vec![OutgoingRequest::Benchmarks(
                        crate::hero_stats::request::HeroId::new(2).unwrap(),
                        expected.and_then(BenchmarkBracket::new)
                    )],
                    "case {index}"
                );
                assert_eq!(view.bracket, expected, "case {index}");
            } else {
                assert!(requests.is_empty(), "case {index}");
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn all_rank_and_bracket_values_are_cached_separately_and_reused() {
        let dir = temp_dir("bracket-cache-split");
        let transport = Arc::new(FixtureTransport::new([
            response(PARTIAL_BENCHMARK_FIXTURE),
            response(PARTIAL_BENCHMARK_FIXTURE),
        ]));
        let service = host_with_bracket(&dir, transport.clone(), true, true, Some(2));
        assert_eq!(
            service.get_for_hero("npc_dota_hero_axe", None).budget_used,
            1
        );
        let third = service.get_for_hero("npc_dota_hero_axe", Some(3));
        assert_eq!(third.budget_used, 2);
        assert_eq!(third.bracket, Some(3));
        // Both entries are now cached: switching back and forth sends nothing.
        assert_eq!(
            service.get_for_hero("npc_dota_hero_axe", None).budget_used,
            2
        );
        let again = service.get_for_hero("npc_dota_hero_axe", Some(3));
        assert_eq!(again.budget_used, 2);
        assert_eq!(again.state, BenchmarksState::Ready);
        assert_eq!(transport.requests.lock().unwrap().len(), 2);
        let peek = service.cached_for_hero_key("npc_dota_hero_axe", Some(3));
        assert_eq!(peek.bracket, Some(3));
        assert!(peek.benchmarks.is_some());
        let other = service.cached_for_hero_key("npc_dota_hero_axe", Some(5));
        assert_eq!(other.bracket, Some(5));
        assert!(
            other.benchmarks.is_none(),
            "an uncached bracket must stay unknown"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn withdrawing_the_bracket_opt_in_deletes_only_bracket_entries() {
        let dir = temp_dir("bracket-withdraw");
        let transport = Arc::new(FixtureTransport::new([
            response(PARTIAL_BENCHMARK_FIXTURE),
            response(PARTIAL_BENCHMARK_FIXTURE),
        ]));
        let service = host_with_bracket(&dir, transport.clone(), true, true, Some(2));
        service.get_for_hero("npc_dota_hero_axe", None);
        service.get_for_hero("npc_dota_hero_axe", Some(3));
        let view = service.set_bracket_enabled(false).unwrap();
        assert!(!view.bracket_enabled);
        assert!(view.enabled);
        let saved = CacheStore::in_data_dir(&dir).load();
        let keys: Vec<_> = saved.benchmarks.keys().cloned().collect();
        assert_eq!(keys, vec!["2".to_owned()]);
        // With the opt-in off a selected bracket is ignored and the all-rank entry is reused.
        let reused = service.get_for_hero("npc_dota_hero_axe", Some(3));
        assert_eq!(reused.bracket, None);
        assert_eq!(reused.state, BenchmarksState::Ready);
        assert_eq!(transport.requests.lock().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn older_cache_files_with_plain_numeric_keys_still_load() {
        let dir = temp_dir("bracket-old-cache");
        let transport = Arc::new(FixtureTransport::new([]));
        let mut cache = BenchmarksCache {
            schema_version: 1,
            heroes_fetched_at_ms: None,
            hero_ids: Default::default(),
            benchmarks: Default::default(),
        };
        cache.benchmarks.insert(
            "2".to_owned(),
            CachedHeroBenchmarks {
                fetched_at_ms: 5,
                value: HeroBenchmarks {
                    hero_id: 2,
                    ..HeroBenchmarks::default()
                },
            },
        );
        assert!(cache.valid());
        cache.benchmarks.insert(
            "3:9".to_owned(),
            CachedHeroBenchmarks {
                fetched_at_ms: 5,
                value: HeroBenchmarks {
                    hero_id: 3,
                    ..HeroBenchmarks::default()
                },
            },
        );
        assert!(
            !cache.valid(),
            "an out-of-range bracket key invalidates the file"
        );
        drop(transport);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_save_failure_keeps_the_benchmark_cache_changed_in_memory() {
        let cache_store = Arc::new(MemoryCacheStore::default());
        cache_store.fail_save.store(true, Ordering::SeqCst);
        let ledger_store = Arc::new(MemoryLedgerStore::default());
        let transport = Arc::new(FixtureTransport::new([response(PARTIAL_BENCHMARK_FIXTURE)]));
        let service = host_with_stores(
            cache_store.clone(),
            ledger_store,
            transport,
            true,
            false,
            Some(2),
        );

        let view = service.get_for_hero("npc_dota_hero_axe", None);

        assert_eq!(view.state, BenchmarksState::Unknown);
        assert!(service
            .inner
            .lock()
            .unwrap()
            .cache
            .benchmarks
            .contains_key("2"));
        assert!(cache_store.cache.lock().unwrap().benchmarks.is_empty());
    }

    #[test]
    fn first_ledger_save_failure_rolls_back_the_reservation_before_network() {
        let cache_store = Arc::new(MemoryCacheStore::default());
        let ledger_store = Arc::new(MemoryLedgerStore::default());
        ledger_store
            .ledger
            .lock()
            .unwrap()
            .requests_ms
            .push(super::unix_millis().saturating_sub(super::DAY_MS + 1_000));
        ledger_store.fail_on(1);
        let transport = Arc::new(FixtureTransport::new([response(PARTIAL_BENCHMARK_FIXTURE)]));
        let service = host_with_stores(
            cache_store,
            ledger_store.clone(),
            transport.clone(),
            true,
            false,
            Some(2),
        );

        let view = service.get_for_hero("npc_dota_hero_axe", None);

        assert_eq!(view.state, BenchmarksState::Unknown);
        assert_eq!(view.budget_used, 0);
        assert!(transport.requests.lock().unwrap().is_empty());
        assert!(service.inner.lock().unwrap().ledger.requests_ms.is_empty());
        assert_eq!(
            ledger_store
                .ledger
                .lock()
                .unwrap()
                .count_24h(super::unix_millis()),
            0
        );
    }

    #[test]
    fn failed_unrecord_save_keeps_the_network_reservation_removed_in_memory() {
        let cache_store = Arc::new(MemoryCacheStore::default());
        let ledger_store = Arc::new(MemoryLedgerStore::default());
        ledger_store.fail_on(2);
        let transport = Arc::new(FixtureTransport::new([Err(TransportError::NotSent)]));
        let service = host_with_stores(
            cache_store,
            ledger_store.clone(),
            transport,
            true,
            false,
            Some(2),
        );

        let view = service.get_for_hero("npc_dota_hero_axe", None);

        assert_eq!(view.state, BenchmarksState::Unknown);
        assert_eq!(view.budget_used, 0);
        assert_eq!(
            ledger_store
                .ledger
                .lock()
                .unwrap()
                .count_24h(super::unix_millis()),
            1
        );
        assert_eq!(
            service
                .inner
                .lock()
                .unwrap()
                .ledger
                .count_24h(super::unix_millis()),
            0
        );
    }

    #[test]
    fn cache_delete_and_bracket_save_failure_leave_memory_updates_in_place() {
        let cache_store = Arc::new(MemoryCacheStore::default());
        let ledger_store = Arc::new(MemoryLedgerStore::default());
        let transport = Arc::new(FixtureTransport::new([
            response(PARTIAL_BENCHMARK_FIXTURE),
            response(PARTIAL_BENCHMARK_FIXTURE),
        ]));
        let service = host_with_stores(
            cache_store.clone(),
            ledger_store,
            transport,
            true,
            true,
            Some(2),
        );
        service.get_for_hero("npc_dota_hero_axe", None);
        service.get_for_hero("npc_dota_hero_axe", Some(3));
        cache_store.fail_save.store(true, Ordering::SeqCst);

        assert!(service.set_bracket_enabled(false).is_err());
        assert!(service
            .inner
            .lock()
            .unwrap()
            .cache
            .benchmarks
            .contains_key("2"));
        assert!(!service
            .inner
            .lock()
            .unwrap()
            .cache
            .benchmarks
            .contains_key("2:3"));

        cache_store.fail_delete.store(true, Ordering::SeqCst);
        assert!(service.set_enabled(false).is_err());
        let inner = service.inner.lock().unwrap();
        assert!(!inner.enabled);
        assert!(inner.cache.benchmarks.is_empty());
    }
}

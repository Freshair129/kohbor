//! Owned game configuration, loopback intake server and own read model
//! (CORE-004, DATA-001..004; GSI-INTAKE-SPEC §2–§7).

use crate::audio::lanes::{Control, EngineTx, TickMsg};
use crate::clock::MonoClock;
use crate::match_history::{
    match_type_from_gsi, MatchEntry, MatchHistoryStore, MatchResult, MatchTracker,
};
use crate::objectives::{MapDiagnostic, ObjectiveIntakeWiring, ObjectiveRuntimeFlags};
pub use crate::util::lock;
use crate::util::sha256_hex;
use crate::{atomic, secrets};
use base64::Engine;
use kohbor_events::{
    adapter::{tick_from_admitted, ultimate_context_from_admitted},
    Detector, Event, EventId, ObjectiveAlertBatch, ObjectiveScheduler,
};
use kohbor_gsi::admission::{
    parse_objective_map_fields, parse_own_loadout, token_matches, Admitted, DraftScreen, Field,
    ObjectiveMapFields, OwnLoadout, Ownership, Phase, Team, STEAMID64_BASE,
};
use kohbor_gsi::config::{
    choose_port, claimed_ports, GsiConfig, BODY_LIMIT_BYTES, DATA_BLOCKS, MAX_REQUESTS_PER_SECOND,
    PORT_FIRST, PORT_LAST,
};
use kohbor_gsi::observed::{parse_observed_extras, ObservedExtras};
use kohbor_gsi::session::{PersistedSessions, SessionChange, SessionTracker};
use kohbor_gsi::{
    admit, build_snapshot, build_snapshot_with_observed, strict_json, Outcome, SourceState,
    FRESH_MAX_AGE_MS,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use socket2::SockRef;
use std::collections::VecDeque;
use std::fs;
use std::io::{self, Read};
use std::net::{TcpListener, ToSocketAddrs};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SLUG: &str = "kohbor";
/// Other applications' configuration files larger than this are not read for port claims.
const OTHER_CONFIG_MAX_BYTES: u64 = 65_536;
const INTAKE_READ_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_STORED_EVENTS: usize = 64;
const MAX_SAFE_INTEGER_MS: u64 = 9_007_199_254_740_991;
const AUTH_REJECT_LOG_WINDOW: Duration = Duration::from_secs(60);

/// EVENT-AUDIO-SPEC E-1: the positive first-blood-by-self case is not captured yet.
/// Remove this entry when that assumption closes.
pub(crate) const EVENT_UNAVAILABLE: &[EventId] = &[EventId::FirstBlood];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoredEvent {
    pub(crate) id: EventId,
    pub(crate) tier: Option<u8>,
    pub(crate) at_ms: u64,
    pub(crate) arrival: Instant,
}

/// Persistent, host-owned view of the most recently observed finished match.
/// The key is the install-keyed match hash; raw Dota identifiers are never retained here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LastFinishedMatchRecord {
    pub(crate) epoch: u64,
    pub(crate) match_key: String,
    pub(crate) end_values: LastFinishedMatchValues,
    pub(crate) ended_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LastFinishedMatchValues {
    pub(crate) hero_id: Option<String>,
    pub(crate) result: Option<MatchResult>,
    pub(crate) kills: Option<u32>,
    pub(crate) deaths: Option<u32>,
    pub(crate) assists: Option<u32>,
    pub(crate) last_hits: Option<u32>,
    pub(crate) denies: Option<u32>,
    pub(crate) gpm: Option<u32>,
    pub(crate) xpm: Option<u32>,
    pub(crate) duration_seconds: Option<u32>,
    pub(crate) radiant_score: Option<u32>,
    pub(crate) dire_score: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) net_worth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) items: Option<Vec<Option<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) backpack: Option<Vec<Option<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) neutral_item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) game_mode: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) patch: Option<String>,
}

impl LastFinishedMatchRecord {
    pub(crate) fn valid(&self) -> bool {
        self.epoch > 0
            && self.epoch <= 9_007_199_254_740_991
            && self.ended_at > 0
            && self.ended_at <= 9_007_199_254_740_991
            && self.match_key.len() == 64
            && self
                .match_key
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            && self.end_values.hero_id.as_ref().is_none_or(|hero| {
                hero.starts_with("npc_dota_hero_")
                    && hero.len() <= 64
                    && hero
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            })
            && self.end_values.items.as_ref().is_none_or(|items| {
                items.len() == 6 && items.iter().flatten().all(|item| valid_item_id(item))
            })
            && self.end_values.backpack.as_ref().is_none_or(|items| {
                items.len() == 3 && items.iter().flatten().all(|item| valid_item_id(item))
            })
            && self
                .end_values
                .neutral_item
                .as_ref()
                .is_none_or(|item| valid_item_id(item))
    }
}

fn valid_item_id(item: &str) -> bool {
    item.strip_prefix("item_").is_some_and(|tail| {
        !tail.is_empty()
            && tail.len() <= 64
            && tail
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

fn observed_item_names(body: &Value, first_slot: u8, count: u8) -> Option<Vec<Option<String>>> {
    let items = body.get("items")?.as_object()?;
    Some(
        (first_slot..first_slot + count)
            .map(|slot| {
                let key = format!("slot{slot}");
                items
                    .get(&key)
                    .and_then(|value| value.get("name"))
                    .and_then(Value::as_str)
                    .filter(|name| valid_item_id(name))
                    .map(str::to_owned)
            })
            .collect(),
    )
}

fn observed_neutral_item(body: &Value) -> Option<String> {
    body.pointer("/items/neutral0/name")
        .and_then(Value::as_str)
        .filter(|name| valid_item_id(name))
        .map(str::to_owned)
}

fn nonnegative_u32(field: &Field<i64>) -> Option<u32> {
    field.value().and_then(|value| u32::try_from(*value).ok())
}

fn duration_ms(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(MAX_SAFE_INTEGER_MS)) as u64
}

fn game_clock_seconds(body: &Value) -> Option<u64> {
    body.pointer("/map/clock_time")
        .and_then(Value::as_i64)
        .filter(|seconds| *seconds >= 0)
        .map(|seconds| seconds as u64)
}

#[derive(Debug, Clone, PartialEq)]
pub enum IntakeState {
    NotConfigured(&'static str),
    Listening,
    Unavailable(&'static str),
}

pub struct Shared {
    pub state: IntakeState,
    pub port: Option<u16>,
    pub generation: u64,
    sequence: u64,
    last_admitted: Option<(Instant, Outcome)>,
    auth_reject_log: AuthRejectLogLimiter,
    /// Arrival of the latest request with a wrong token in this run (first-use setup facts).
    last_auth_rejected: Option<Instant>,
    /// Hash of the owned configuration as recorded in settings: at startup and after each setup.
    config_sha256: Option<String>,
    /// Hash of the owned configuration that a payload has been admitted for. Persisted in
    /// `runtime-state.json`, so "data has arrived" survives a restart.
    first_data_config_sha256: Option<String>,
    last_loadout: OwnLoadout,
    /// Every other GSI field of the latest admitted payload (own-snapshot 2.3.0 `observed`); memory only.
    last_observed: Option<ObservedExtras>,
    /// Own Blink Dagger activation edge detector (Blink booster).
    blink: crate::booster::BlinkDetector,
    /// Last-seen enemy marks (UI-027). Memory only: positions never reach disk, logs or the network.
    last_seen: kohbor_gsi::last_seen::LastSeenTracker,
    /// The top-bar reader setting is persisted separately; observations remain memory-only.
    topbar_reader_enabled: bool,
    sessions: SessionTracker,
    detector: Detector,
    detector_epoch: Option<u64>,
    events: VecDeque<StoredEvent>,
    started_at: Instant,
    pub epoch: Option<u64>,
    pub phase: Option<Phase>,
    pub ownership: Option<Ownership>,
    pub ownership_reason: Option<&'static str>,
    freshness_state: Mutex<Option<bool>>,
    /// Current verified hero identity is transient and scoped to the process.
    session_hero_id: Option<String>,
    /// Current raw Dota match ID; memory only and exposed solely through the post-game summary command.
    session_match_id: Option<String>,
    token: Option<String>,
    engine: Option<EngineTx>,
    objective_scheduler: ObjectiveScheduler,
    /// Parsed objective-only GSI fields; the raw request body is never retained.
    objective_map_fields: Option<ObjectiveMapFields>,
    objective_flags: Arc<ObjectiveRuntimeFlags>,
    objective_alerts: Option<SyncSender<ObjectiveAlertBatch>>,
    objective_diagnostics: Option<SyncSender<MapDiagnostic>>,
    last_objective_diagnostic: Option<MapDiagnostic>,
    data_dir: PathBuf,
    window: (Instant, u32),
    /// Local own-match history (OVERVIEW-002). Shared with the `match_history_get` command.
    match_history: MatchHistoryStore,
    match_tracker: MatchTracker,
    pub(crate) last_finished_match: Option<LastFinishedMatchRecord>,
}

#[derive(Default)]
struct AuthRejectLogLimiter {
    last_emitted: Option<Instant>,
    suppressed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthRejectLogAction {
    First,
    Suppressed,
    /// `window_ms` is the real time since the previous log line, not a fixed 60 s, so a burst followed by a long
    /// quiet gap is never reported as "the last 60 seconds".
    Summary {
        count: u64,
        window_ms: u64,
    },
}

impl AuthRejectLogLimiter {
    fn observe(&mut self, now: Instant) -> AuthRejectLogAction {
        let Some(last_emitted) = self.last_emitted else {
            self.last_emitted = Some(now);
            return AuthRejectLogAction::First;
        };
        self.suppressed = self.suppressed.saturating_add(1);
        if now.saturating_duration_since(last_emitted) < AUTH_REJECT_LOG_WINDOW {
            return AuthRejectLogAction::Suppressed;
        }
        let count = self.suppressed;
        let window_ms = u64::try_from(now.saturating_duration_since(last_emitted).as_millis())
            .unwrap_or(u64::MAX);
        self.suppressed = 0;
        self.last_emitted = Some(now);
        AuthRejectLogAction::Summary { count, window_ms }
    }
}

pub type Handle = Arc<Mutex<Shared>>;

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn write_json_atomic(path: &Path, v: &Value) -> std::io::Result<()> {
    atomic::write(path, &serde_json::to_vec_pretty(v).expect("serializable"))
}

pub(crate) fn settings_path(dir: &Path) -> PathBuf {
    dir.join("user-settings.json")
}
fn runtime_path(dir: &Path) -> PathBuf {
    dir.join("runtime-state.json")
}

pub(crate) fn default_settings() -> Value {
    json!({"schema_version": "1.0.0", "revision": 1, "locale": "en",
           "replay_auto_fetch_enabled": false,
           "topbar_reader_enabled": true,
           "gsi": {"game_dir": null, "port": null, "config_sha256": null, "token_ref": null}})
}

pub(crate) fn load_settings(dir: &Path) -> Value {
    read_json(&settings_path(dir)).unwrap_or_else(default_settings)
}

fn platform_steamid64() -> Option<u64> {
    #[cfg(windows)]
    {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey(r"Software\Valve\Steam\ActiveProcess")
            .ok()?;
        let id: u32 = key.get_value("ActiveUser").ok()?;
        crate::logging::register_secret(&id.to_string());
        (id != 0)
            .then(|| kohbor_gsi::steamid64_from_account_id(id))
            .inspect(|owner| crate::logging::register_secret(&owner.to_string()))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Process identity from the process list only. `Some(None)` means the list was
/// read and Dota is absent; `None` means the list could not be read. No helper
/// process is spawned (GSI-INTAKE-SPEC §2.4).
#[cfg(windows)]
pub(crate) fn game_process_id() -> Option<Option<u32>> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if let Err(error) = Process32FirstW(snapshot, &mut entry) {
            let _ = CloseHandle(snapshot);
            return if (error.code().0 as u32 & 0xffff) == ERROR_NO_MORE_FILES.0 {
                Some(None)
            } else {
                None
            };
        }
        let mut found = None;
        loop {
            let len = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("dota2.exe") {
                found = Some(entry.th32ProcessID);
                break;
            }
            match Process32NextW(snapshot, &mut entry) {
                Ok(()) => {}
                Err(error) if (error.code().0 as u32 & 0xffff) == ERROR_NO_MORE_FILES.0 => break,
                Err(_) => {
                    let _ = CloseHandle(snapshot);
                    return None;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        Some(found)
    }
}

#[cfg(not(windows))]
pub(crate) fn game_process_id() -> Option<Option<u32>> {
    None
}

pub(crate) fn game_running() -> Option<bool> {
    game_process_id().map(|process_id| process_id.is_some())
}

fn port_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// Bind the loopback intake with a read timeout before tiny_http accepts clients.
/// tiny_http can read a small body before returning its Request to `recv()`.
fn bind_server(addr: impl ToSocketAddrs) -> io::Result<tiny_http::Server> {
    let listener = TcpListener::bind(addr)?;
    SockRef::from(&listener).set_read_timeout(Some(INTAKE_READ_TIMEOUT))?;
    tiny_http::Server::from_listener(listener, None).map_err(io::Error::other)
}

/// A manifest `installdir` must be one plain folder name: no separators, no
/// `..`, no drive or root. Anything else could point the owned file elsewhere.
fn single_component(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    )
}

/// Where the game is, with the three ways of not finding it kept apart for first-use setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GameLookup {
    Found(PathBuf),
    /// No Steam installation is registered for this Windows account.
    SteamMissing,
    NotFound,
    Multiple,
}

/// Look for exactly one game installation among the given Steam libraries.
///
/// The Steam path in the registry and the same library listed in
/// `libraryfolders.vdf` usually differ in case and separators, so candidates are
/// compared by their resolved location, not by spelling.
fn search_libraries(libraries: impl IntoIterator<Item = PathBuf>) -> GameLookup {
    let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
    for lib in libraries {
        if !lib.is_absolute() {
            continue;
        }
        let Ok(text) = fs::read_to_string(lib.join("steamapps/appmanifest_570.acf")) else {
            continue;
        };
        let Some(dir) = text.lines().find_map(|l| {
            l.trim()
                .strip_prefix("\"installdir\"")
                .map(|r| r.trim().trim_matches('"').to_owned())
        }) else {
            continue;
        };
        if !single_component(&dir) {
            continue;
        }
        let game = lib.join("steamapps/common").join(dir);
        if !game.join("game/dota/cfg").is_dir() {
            continue;
        }
        let Ok(resolved) = fs::canonicalize(&game) else {
            continue;
        };
        if !found.iter().any(|(known, _)| *known == resolved) {
            found.push((resolved, game));
        }
    }
    match found.as_slice() {
        [] => GameLookup::NotFound,
        [(_, game)] => GameLookup::Found(game.clone()),
        _ => GameLookup::Multiple,
    }
}

/// `search_libraries` as setup reports it: one code for every way of not finding the game.
pub(crate) fn find_game(
    libraries: impl IntoIterator<Item = PathBuf>,
) -> Result<PathBuf, &'static str> {
    match search_libraries(libraries) {
        GameLookup::Found(game) => Ok(game),
        _ => Err("GSI_GAME_NOT_FOUND"),
    }
}

/// The lookup for `libraries`, where `None` means no Steam installation.
pub(crate) fn look_up_libraries(libraries: Option<Vec<PathBuf>>) -> GameLookup {
    libraries.map_or(GameLookup::SteamMissing, search_libraries)
}

/// The Steam libraries of the current user; `None` when no Steam installation is registered.
fn steam_libraries() -> Option<Vec<PathBuf>> {
    #[cfg(windows)]
    let steam: PathBuf = {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let key = hkcu.open_subkey(r"Software\Valve\Steam").ok()?;
        let p: String = key.get_value("SteamPath").ok()?;
        PathBuf::from(p)
    };
    #[cfg(not(windows))]
    let steam: PathBuf = return None;
    let mut libs = vec![steam.clone()];
    if let Ok(text) = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")) {
        for line in text.lines() {
            if let Some(rest) = line.trim().strip_prefix("\"path\"") {
                let v = rest.trim().trim_matches('"').replace("\\\\", "\\");
                if !v.is_empty() {
                    libs.push(PathBuf::from(v));
                }
            }
        }
    }
    Some(libs)
}

/// Locate exactly one game installation (GSI-INTAKE-SPEC §2.1).
pub fn locate_game() -> Result<PathBuf, &'static str> {
    steam_libraries().map_or(Err("GSI_GAME_NOT_FOUND"), find_game)
}

/// `locate_game` with the reason kept.
pub(crate) fn look_up_game() -> GameLookup {
    look_up_libraries(steam_libraries())
}

fn gsi_dir(game: &Path) -> PathBuf {
    game.join("game/dota/cfg/gamestate_integration")
}

/// The owned configuration file below a game directory.
pub(crate) fn owned_config_path(game: &Path) -> PathBuf {
    gsi_dir(game).join(owned_config_name())
}

fn owned_config_name() -> String {
    format!("gamestate_integration_{SLUG}.cfg")
}

fn new_token() -> Option<String> {
    secrets::random::<32>()
        .map(|b| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))
        .inspect(|value| crate::logging::register_secret(value))
}

pub(crate) fn token_from(dir: &Path) -> Option<String> {
    let raw = secrets::load_or_create(&dir.join("gsi-token.bin"), || {
        new_token().map(String::into_bytes)
    })?;
    String::from_utf8(raw)
        .ok()
        .inspect(|value| crate::logging::register_secret(value))
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Shared {
    pub fn clock(&self) -> MonoClock {
        MonoClock::from_origin(self.started_at)
    }

    pub(crate) fn attach_engine(&mut self, tx: EngineTx) {
        tx.set_audition_match_active(self.phase.is_some());
        self.engine = Some(tx);
    }

    pub(crate) fn current_match_id_for_epoch(&self, epoch: u64) -> Option<String> {
        (self.epoch == Some(epoch)
            && self
                .last_finished_match
                .as_ref()
                .is_some_and(|record| record.epoch == epoch))
        .then(|| self.session_match_id.clone())
        .flatten()
    }

    fn set_phase(&mut self, phase: Option<Phase>) {
        if self.phase.is_some() != phase.is_some() {
            if let Some(tx) = &self.engine {
                tx.set_audition_match_active(phase.is_some());
            }
        }
        self.phase = phase;
    }

    fn end_live_session(&mut self) -> bool {
        let active = self.phase.is_some()
            || self.ownership.is_some()
            || self.epoch.is_some()
            || self.sessions.epoch().is_some();
        if !active {
            return false;
        }

        // The next fresh payload uses the existing SessionChange::Started path to
        // advance the engine epoch. Do not fence active playback at loss time:
        // that would cut a critical cue already qualified from fresh data.
        self.sessions.end();
        self.set_phase(None);
        self.epoch = None;
        self.ownership = None;
        self.ownership_reason = None;
        self.last_admitted = None;
        self.last_loadout = OwnLoadout::unknown();
        self.last_observed = None;
        self.objective_map_fields = None;
        self.last_seen.reset();
        self.session_hero_id = None;
        self.objective_scheduler.resync_clock();
        self.last_objective_diagnostic = None;
        self.events.clear();
        self.reset_detector();
        self.leave_history();
        *lock(&self.freshness_state) = None;
        self.persist_runtime();
        true
    }

    /// The store behind the `match_history_get` command.
    pub(crate) fn match_history(&self) -> MatchHistoryStore {
        self.match_history.clone()
    }

    fn record_history(&mut self, admitted: &kohbor_gsi::admission::Admitted, body: &Value) {
        let Some(match_key) = self.sessions.current().map(|s| s.match_key.clone()) else {
            return;
        };
        let observation = crate::match_history::Observation {
            match_key: &match_key,
            phase: admitted.phase,
            team: admitted.team,
            hero: admitted.hero.hero_id.value().map(String::as_str),
            kills: admitted.counters.kills.value().copied(),
            deaths: admitted.counters.deaths.value().copied(),
            assists: admitted.counters.assists.value().copied(),
            clock_s: game_clock_seconds(body),
            win_team: body.pointer("/map/win_team").and_then(Value::as_str),
            match_type: match_type_from_gsi(body),
        };
        for entry in self.match_tracker.observe(&observation, unix_seconds()) {
            self.store_history(entry);
        }
    }

    fn record_last_finished_match(&mut self, admitted: &Admitted, body: &Value) {
        if admitted.phase != Phase::PostGame || admitted.ownership != Ownership::Verified {
            return;
        }
        let Some(session) = self.sessions.current() else {
            return;
        };
        if self.epoch != Some(session.epoch) {
            return;
        }
        let match_key = session.match_key.clone();
        let history = self
            .match_history
            .entries()
            .into_iter()
            .find(|entry| entry.source == "kohbor" && entry.match_key == match_key);
        let ended_at = self
            .last_finished_match
            .as_ref()
            .filter(|record| record.epoch == session.epoch && record.match_key == match_key)
            .map(|record| record.ended_at)
            .or_else(|| history.as_ref().map(|entry| entry.ended_at))
            .unwrap_or_else(unix_seconds);
        let record = LastFinishedMatchRecord {
            epoch: session.epoch,
            match_key,
            end_values: LastFinishedMatchValues {
                hero_id: admitted.hero.hero_id.value().cloned(),
                result: history.as_ref().and_then(|entry| entry.result),
                kills: nonnegative_u32(&admitted.counters.kills),
                deaths: nonnegative_u32(&admitted.counters.deaths),
                assists: nonnegative_u32(&admitted.counters.assists),
                last_hits: nonnegative_u32(&admitted.counters.last_hits),
                denies: nonnegative_u32(&admitted.counters.denies),
                gpm: nonnegative_u32(&admitted.counters.gpm),
                xpm: nonnegative_u32(&admitted.counters.xpm),
                duration_seconds: nonnegative_u32(&admitted.map.clock_time)
                    .or_else(|| history.as_ref().and_then(|entry| entry.duration_s)),
                radiant_score: nonnegative_u32(&admitted.map.radiant_score),
                dire_score: nonnegative_u32(&admitted.map.dire_score),
                level: nonnegative_u32(&admitted.hero.level),
                // GSI has no admitted net-worth field; gold sources are not substituted.
                net_worth: None,
                items: observed_item_names(body, 0, 6),
                backpack: observed_item_names(body, 6, 3),
                neutral_item: observed_neutral_item(body),
                game_mode: body
                    .pointer("/map/game_mode")
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok()),
                patch: body
                    .pointer("/map/game_version")
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned),
            },
            ended_at,
        };
        if !record.valid() {
            return;
        }
        self.last_finished_match = Some(record);
        self.persist_runtime();
    }

    fn leave_history(&mut self) {
        if let Some(entry) = self.match_tracker.leave(unix_seconds()) {
            self.store_history(entry);
        }
    }

    fn store_history(&self, entry: MatchEntry) {
        let end = match entry.end {
            crate::match_history::MatchEnd::Completed => "completed",
            crate::match_history::MatchEnd::Abandoned => "abandoned",
        };
        if self.match_history.upsert(entry).is_ok() {
            crate::log_info!(
                "history",
                "match_recorded",
                "local match history entry recorded",
                end = end
            );
        }
    }

    pub fn new(data_dir: PathBuf) -> Self {
        if fs::create_dir_all(&data_dir).is_err() {
            crate::log_warn!(
                "gsi",
                "data_dir_create_failed",
                "game state data directory creation failed",
                code = "GSI_DATA_DIR_CREATE_FAILED"
            );
        }
        let topbar_reader_enabled = crate::settings::topbar_reader_enabled(&data_dir);
        let rt_path = runtime_path(&data_dir);
        let rt = read_json(&rt_path);
        let generation = rt
            .as_ref()
            .and_then(|v| v["source_generation"].as_u64())
            .unwrap_or(0);
        let key = secrets::load_or_create(&data_dir.join("install-key.bin"), || {
            secrets::random::<32>().map(|b| b.to_vec())
        });
        let key: Option<[u8; 32]> = key.and_then(|k| k.try_into().ok());
        if let Some(key) = key.as_ref() {
            crate::logging::register_secret(
                &base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key),
            );
        }
        let persisted: Option<PersistedSessions> = rt
            .as_ref()
            .and_then(|v| serde_json::from_value(v["sessions"].clone()).ok());
        let last_finished_match = rt
            .as_ref()
            .and_then(|v| {
                serde_json::from_value::<LastFinishedMatchRecord>(v["last_finished_match"].clone())
                    .ok()
            })
            .filter(LastFinishedMatchRecord::valid);
        // A runtime-state file that exists but cannot be read back is corrupt. The
        // epoch counter must still never be reused (GSI-INTAKE-SPEC §6): with no
        // recoverable value, jump once to wall-clock seconds.
        let corrupt = persisted.is_none() && rt_path.exists();
        let (sessions, secret_ok) = match (key, persisted) {
            (Some(k), Some(p)) => (SessionTracker::restore(k, p), true),
            (Some(k), None) if corrupt => {
                crate::log_warn!(
                    "gsi",
                    "runtime_state_recovered",
                    "runtime state unreadable; session epoch recovered from wall clock",
                    code = "RUNTIME_STATE_UNREADABLE"
                );
                let recovered = PersistedSessions {
                    schema_version: "1.0.0".into(),
                    last_session_epoch: unix_seconds(),
                    current_session: None,
                };
                (SessionTracker::restore(k, recovered), true)
            }
            (Some(k), None) => (SessionTracker::new(k), true),
            (None, _) => (SessionTracker::new([0; 32]), false),
        };
        let config_sha256 = load_settings(&data_dir)["gsi"]["config_sha256"]
            .as_str()
            .map(str::to_owned);
        let first_data_config_sha256 = rt
            .as_ref()
            .and_then(|v| v["first_data_config_sha256"].as_str())
            .map(str::to_owned);
        let token = if secret_ok {
            token_from(&data_dir)
        } else {
            None
        };
        let state = if token.is_none() {
            IntakeState::Unavailable("GSI_SECRET_UNAVAILABLE")
        } else {
            IntakeState::NotConfigured("SOURCE_UNAVAILABLE")
        };
        let started_at = Instant::now();
        let match_history = MatchHistoryStore::open_in(&data_dir);
        Self {
            state,
            port: None,
            generation,
            sequence: 0,
            last_admitted: None,
            auth_reject_log: AuthRejectLogLimiter::default(),
            last_auth_rejected: None,
            config_sha256,
            first_data_config_sha256,
            last_loadout: OwnLoadout::unknown(),
            last_observed: None,
            blink: crate::booster::BlinkDetector::default(),
            last_seen: kohbor_gsi::last_seen::LastSeenTracker::default(),
            topbar_reader_enabled,
            sessions,
            detector: Detector::with_config(crate::lab::current_config()),
            detector_epoch: None,
            events: VecDeque::with_capacity(MAX_STORED_EVENTS),
            started_at,
            epoch: None,
            phase: None,
            ownership: None,
            ownership_reason: None,
            freshness_state: Mutex::new(None),
            session_hero_id: None,
            session_match_id: None,
            token,
            engine: None,
            objective_scheduler: ObjectiveScheduler::default(),
            objective_map_fields: None,
            objective_flags: Arc::new(ObjectiveRuntimeFlags::default()),
            objective_alerts: None,
            objective_diagnostics: None,
            last_objective_diagnostic: None,
            data_dir,
            window: (started_at, 0),
            match_history,
            match_tracker: MatchTracker::default(),
            last_finished_match,
        }
    }

    fn with_objectives(
        data_dir: PathBuf,
        wiring: ObjectiveIntakeWiring,
        alerts: SyncSender<ObjectiveAlertBatch>,
    ) -> Self {
        let mut shared = Self::new(data_dir);
        shared.objective_flags = wiring.flags;
        shared.objective_alerts = Some(alerts);
        shared.objective_diagnostics = Some(wiring.diagnostics);
        shared
    }

    fn observe_objectives(&mut self, body: &Value, stale_gap: bool, new_match: bool) {
        let Some(map) = body.get("map").and_then(Value::as_object) else {
            self.objective_scheduler.observe(
                None,
                false,
                None,
                stale_gap,
                new_match,
                self.objective_flags.objective_settings(),
            );
            self.last_objective_diagnostic = None;
            return;
        };

        let clock = map.get("clock_time").and_then(Value::as_i64);
        let in_progress = map.get("game_state").and_then(Value::as_str)
            == Some("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS");
        let paused = map.get("paused").and_then(Value::as_bool);
        if let Some(batch) = self.objective_scheduler.observe(
            clock,
            in_progress,
            paused,
            stale_gap,
            new_match,
            self.objective_flags.objective_settings(),
        ) {
            if let Some(sender) = &self.objective_alerts {
                match sender.try_send(batch) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                        // Intake is a trust boundary: no wait or retry queue here.
                    }
                }
            }
        }

        if !self
            .objective_flags
            .diagnostic_enabled()
            .load(std::sync::atomic::Ordering::Acquire)
        {
            self.last_objective_diagnostic = None;
            return;
        }
        let Some(diagnostic) = MapDiagnostic::from_map(map) else {
            self.last_objective_diagnostic = None;
            return;
        };
        if self.last_objective_diagnostic.as_ref() == Some(&diagnostic) {
            return;
        }
        let Some(sender) = &self.objective_diagnostics else {
            return;
        };
        if sender.try_send(diagnostic.clone()).is_ok() {
            self.last_objective_diagnostic = Some(diagnostic);
        }
    }

    /// Feed the last-seen tracker (UI-027). Only a verified admitted payload counts; anything else
    /// withdraws the match data. Reads `minimap` hero objects only; nothing is logged or stored.
    fn observe_last_seen(&mut self, outcome: &Outcome, body: &Value) {
        match outcome {
            Outcome::Admitted(admitted) if admitted.ownership == Ownership::Verified => {
                self.last_seen.observe(&kohbor_gsi::last_seen::Observation {
                    in_progress: admitted.phase == Phase::Live,
                    own_team: admitted.team,
                    clock: admitted.map.clock_time.value().copied(),
                    match_id: admitted.match_id.as_deref(),
                    heroes: kohbor_gsi::last_seen::heroes_from_block(body.get("minimap")),
                });
            }
            _ => self.last_seen.reset(),
        }
    }

    fn set_topbar_reader_enabled(&mut self, enabled: bool) {
        self.topbar_reader_enabled = enabled;
    }

    /// Intake is the final gate for a dead mark. The capture host sends only current, observed
    /// enemy keys after releasing its roster lock; this check makes sure that the same live
    /// verified GSI session and team are still current when the callback reaches us.
    fn mark_dead_topbar_heroes_at(
        &mut self,
        keys: &[String],
        live_team: crate::hero_stats::counters::Side,
        epoch: u64,
        now: Instant,
    ) {
        if !self.topbar_reader_enabled
            || self.epoch != Some(epoch)
            || self.phase != Some(Phase::Live)
            || self.ownership != Some(Ownership::Verified)
            || self
                .last_age_ms_at(now)
                .is_none_or(|age| age > FRESH_MAX_AGE_MS)
        {
            return;
        }
        let Some((_, Outcome::Admitted(admitted))) = self.last_admitted.as_ref() else {
            return;
        };
        let current_team = admitted.team.map(|team| match team {
            Team::Radiant => crate::hero_stats::counters::Side::Radiant,
            Team::Dire => crate::hero_stats::counters::Side::Dire,
        });
        if admitted.phase != Phase::Live
            || admitted.ownership != Ownership::Verified
            || current_team != Some(live_team)
        {
            return;
        }
        for key in keys.iter().filter(|key| {
            key.strip_prefix("npc_dota_hero_")
                .is_some_and(|suffix| !suffix.is_empty())
        }) {
            self.last_seen.mark_dead(key);
        }
    }

    /// Read model of the last-seen marks (UI-027). `enabled` is the user's setting; turning it off
    /// clears the tracker at once. Marks are drawn only while the latest admitted payload is fresh.
    pub(crate) fn last_seen_read_model_at(&mut self, enabled: bool, now: Instant) -> Value {
        self.last_seen.set_enabled(enabled);
        let fresh = self
            .last_age_ms_at(now)
            .is_some_and(|age| age <= FRESH_MAX_AGE_MS)
            && self.ownership == Some(Ownership::Verified)
            && self.phase == Some(Phase::Live);
        kohbor_gsi::last_seen::read_model(
            &self.last_seen.view(fresh),
            kohbor_gsi::last_seen::active_calibration(),
        )
    }

    fn persist_runtime(&self) {
        let v = json!({"schema_version": "1.0.0", "source_generation": self.generation,
                       "sessions": self.sessions.persisted(),
                       "last_finished_match": self.last_finished_match,
                       "first_data_config_sha256": self.first_data_config_sha256});
        if write_json_atomic(&runtime_path(&self.data_dir), &v).is_err() {
            crate::log_warn!(
                "gsi",
                "runtime_persist_failed",
                "GSI runtime state persistence failed",
                code = "GSI_RUNTIME_PERSIST_FAILED"
            );
        }
    }

    fn next_generation(&mut self) {
        self.generation += 1;
        self.sequence = 0;
        self.last_admitted = None;
        self.last_loadout = OwnLoadout::unknown();
        self.last_observed = None;
        self.objective_map_fields = None;
        self.last_seen.reset();
        self.objective_scheduler.resync_clock();
        self.last_objective_diagnostic = None;
        self.reset_detector();
        self.persist_runtime();
    }

    pub(crate) fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Whether a payload has been admitted for the current owned configuration.
    pub(crate) fn first_data_seen(&self) -> bool {
        self.config_sha256.is_some() && self.first_data_config_sha256 == self.config_sha256
    }

    /// Time since the latest wrong token in this run; `None` when there was none.
    pub(crate) fn auth_rejected_age_ms_at(&self, now: Instant) -> Option<u64> {
        self.last_auth_rejected
            .map(|at| duration_ms(now.saturating_duration_since(at)).min(MAX_SAFE_INTEGER_MS))
    }

    /// Record, once per owned configuration, that data has arrived for it.
    fn record_first_data(&mut self) {
        if self.config_sha256.is_some() && !self.first_data_seen() {
            self.first_data_config_sha256 = self.config_sha256.clone();
            self.persist_runtime();
        }
    }

    /// Own snapshot (own-snapshot 2.3.0) for the latest admitted payload.
    pub fn snapshot(&self) -> Value {
        if let Some(age_ms) = self.last_age_ms() {
            self.log_freshness_transition(age_ms);
        }
        let generation = self.generation.max(1);
        match &self.last_admitted {
            None => build_snapshot(
                &Outcome::NotPlaying,
                SourceState {
                    generation,
                    sequence: None,
                    age_ms: None,
                    session_epoch: None,
                    identity_revision: 1,
                },
            ),
            Some((at, outcome)) => build_snapshot_with_observed(
                outcome,
                &self.last_loadout,
                self.last_observed.as_ref(),
                SourceState {
                    generation,
                    sequence: Some(self.sequence.max(1)),
                    age_ms: Some(at.elapsed().as_millis() as u64),
                    session_epoch: self.epoch,
                    identity_revision: 1,
                },
            ),
        }
    }

    fn objective_read_model_at(&self, now: Instant) -> Value {
        let admitted_for_objectives = matches!(
            self.last_admitted.as_ref().map(|(_, outcome)| outcome),
            Some(Outcome::Admitted(admitted))
                if admitted.ownership == Ownership::Verified
                    && matches!(admitted.phase, Phase::Pregame | Phase::Live)
        ) && self.ownership == Some(Ownership::Verified);
        let age_ms = admitted_for_objectives
            .then(|| self.last_age_ms_at(now))
            .flatten();
        let fresh = age_ms.is_some_and(|age| age <= FRESH_MAX_AGE_MS);
        let availability = match age_ms {
            Some(age) if age <= FRESH_MAX_AGE_MS => "fresh",
            Some(_) => "stale",
            None => "unknown",
        };
        let map_fields = admitted_for_objectives
            .then_some(self.objective_map_fields.as_ref())
            .flatten();
        let clock_seconds = if fresh {
            map_fields.and_then(|fields| fields.clock_time.value().copied())
        } else {
            None
        };
        let upcoming = clock_seconds
            .map(|clock| {
                self.objective_scheduler
                    .next_occurrences(clock)
                    .into_iter()
                    .map(|item| {
                        json!({
                            "objective": item.objective.as_str(),
                            "occurrence_seconds": item.occurrence_seconds,
                            "last_occurrence_seconds": item.last_occurrence_seconds,
                            "lead_s": []
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        json!({
            "schema_version": 1,
            "availability": availability,
            "source": {
                "generation": self.generation.max(1),
                "sequence": admitted_for_objectives.then_some(self.sequence.max(1)),
                "age_ms": age_ms
            },
            "schedule": {
                "schema_version": 1,
                "rule_source": "ALERT-008",
                "patch_version": self.objective_scheduler.patch_version(),
                "observed_clock_seconds": clock_seconds,
                "upcoming": upcoming
            },
            "map": kohbor_gsi::snapshot::objective_map_fields(map_fields, age_ms)
        })
    }

    pub fn last_age_ms(&self) -> Option<u64> {
        self.last_age_ms_at(Instant::now())
    }

    /// Seconds since this intake was created (the app start).
    pub(crate) fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub(crate) fn last_age_ms_at(&self, now: Instant) -> Option<u64> {
        self.last_admitted
            .as_ref()
            .map(|(at, _)| duration_ms(now.saturating_duration_since(*at)))
    }

    fn current_own_account_id_at(&self, now: Instant) -> Option<u32> {
        if self.last_age_ms_at(now)? > FRESH_MAX_AGE_MS
            || self.ownership != Some(Ownership::Verified)
        {
            return None;
        }
        let Some((_, Outcome::Admitted(admitted))) = self.last_admitted.as_ref() else {
            return None;
        };
        if admitted.ownership != Ownership::Verified {
            return None;
        }
        let account_id = admitted.steamid64?.checked_sub(STEAMID64_BASE)?;
        u32::try_from(account_id).ok().filter(|id| *id > 0)
    }

    /// Read only the values required by the draft-column phase gate. Match IDs, Steam IDs,
    /// player fields, and mutable runtime state are not returned.
    pub(crate) fn draft_column_observation_at(
        &self,
        now: Instant,
    ) -> crate::hero_stats::host::DraftObservation {
        let Some((arrival, Outcome::Admitted(admitted))) = self.last_admitted.as_ref() else {
            return crate::hero_stats::host::DraftObservation::default();
        };
        let phase = admitted.draft_screen.map(|screen| match screen {
            DraftScreen::HeroSelection => crate::hero_stats::DraftPhase::HeroSelection,
            DraftScreen::StrategyTime => crate::hero_stats::DraftPhase::StrategyTime,
        });
        let ownership_verified = self.ownership == Some(Ownership::Verified)
            && admitted.ownership == Ownership::Verified
            && self.identifies_game(admitted)
            && self.epoch.is_some();
        crate::hero_stats::host::DraftObservation {
            phase,
            admitted_session: true,
            ownership_verified,
            session_epoch: if ownership_verified { self.epoch } else { None },
            age_ms: Some(duration_ms(now.saturating_duration_since(*arrival))),
            own_hero_key: if ownership_verified && phase.is_some() {
                admitted.hero.hero_id.value().cloned()
            } else {
                None
            },
            own_side: if ownership_verified && phase.is_some() {
                admitted.team.map(|team| match team {
                    Team::Radiant => crate::hero_stats::counters::Side::Radiant,
                    Team::Dire => crate::hero_stats::counters::Side::Dire,
                })
            } else {
                None
            },
        }
    }

    /// Read model for the capture host. The draft age comes from intake itself because the own
    /// snapshot deliberately withholds `source.age_ms` outside Pregame/Live.
    pub(crate) fn capture_gsi_snapshot_at(&self, now: Instant) -> crate::capture_host::GsiSnapshot {
        let mut view = crate::capture_host::GsiSnapshot::from_snapshot(&self.snapshot());
        // In match only while the intake phase is Live (pregame also exposes own data).
        view.in_match = self.phase == Some(kohbor_gsi::Phase::Live);
        view.game_phase = self.phase.map(crate::capture_host::GamePhase::from);
        view.draft_bar_allowed = self.draft_bar_allowed();
        view.draft_age_ms = if view.draft_bar_allowed {
            self.last_age_ms_at(now)
        } else {
            None
        };
        if view.draft_bar_allowed {
            let draft = self.draft_column_observation_at(now);
            view.own_side = draft.own_side;
            view.own_hero_key = draft.own_hero_key;
            // Only the two strip screens authorize identification; TEAM_SHOWCASE keeps
            // `draft_bar_allowed` (UI-012 strip shown) but is `None` here (owner 2026-12-11).
            view.draft_screen = draft.phase.map(|phase| match phase {
                crate::hero_stats::DraftPhase::HeroSelection => "hero_selection",
                crate::hero_stats::DraftPhase::StrategyTime => "strategy_time",
            });
        }
        view.recent_events = self
            .recent_health_events(now, 5000)
            .into_iter()
            .map(|(id, at_ms)| crate::capture_host::GsiEvent { id, at_ms })
            .collect();
        view
    }

    /// Read-only projection for Lab's minimap recorder. It is available only for a fresh,
    /// verified live payload. A known match ID reuses the same install-keyed session hash as
    /// match history; an absent ID leaves the hash unknown so the recorder marks its epoch
    /// fallback explicitly instead of reusing stale match identity.
    #[cfg(feature = "lab")]
    pub(crate) fn minimap_recorder_snapshot_at(
        &self,
        now: Instant,
    ) -> Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot> {
        let epoch = self.epoch?;
        if self.last_age_ms_at(now)? > FRESH_MAX_AGE_MS
            || self.phase != Some(Phase::Live)
            || self.ownership != Some(Ownership::Verified)
        {
            return None;
        }
        let Some((_, Outcome::Admitted(admitted))) = self.last_admitted.as_ref() else {
            return None;
        };
        if admitted.phase != Phase::Live || admitted.ownership != Ownership::Verified {
            return None;
        }
        let match_hash = admitted.match_id.as_ref().and_then(|_| {
            self.sessions
                .current()
                .filter(|session| session.epoch == epoch)
                .map(|session| session.match_key.clone())
        });
        Some(crate::lab::minimap_recorder::RecorderIntakeSnapshot {
            session_epoch: epoch,
            match_hash,
            game_clock_seconds: admitted
                .map
                .clock_time
                .value()
                .copied()
                .filter(|seconds| *seconds >= 0),
            team_side: admitted.team.map(|team| match team {
                Team::Radiant => crate::hero_stats::counters::Side::Radiant,
                Team::Dire => crate::hero_stats::counters::Side::Dire,
            }),
            own_hero_x: self
                .last_observed
                .as_ref()
                .and_then(|observed| observed.hero.xpos.value().copied()),
            own_hero_y: self
                .last_observed
                .as_ref()
                .and_then(|observed| observed.hero.ypos.value().copied()),
            own_hero_alive: admitted.hero.alive.value().copied(),
            map_paused: self
                .last_observed
                .as_ref()
                .and_then(|observed| observed.map.paused.value().copied()),
        })
    }

    /// The session epoch belongs to this payload's game: the payload names its match, or the
    /// session is a local one. A missing id inside a match that has one is not evidence.
    fn identifies_game(&self, admitted: &Admitted) -> bool {
        admitted.match_id.is_some() || self.sessions.is_local()
    }

    /// Private capture eligibility from the latest admitted payload. An old epoch
    /// carried over from an earlier match is not evidence for an unidentified draft.
    pub(crate) fn draft_bar_allowed(&self) -> bool {
        matches!(
            self.last_admitted.as_ref().map(|(_, outcome)| outcome),
            Some(Outcome::Admitted(admitted))
                if admitted.draft_bar_phase
                    && admitted.ownership == Ownership::Verified
                    && self.identifies_game(admitted)
        ) && self.epoch.is_some()
    }

    fn log_freshness_transition(&self, age_ms: u64) {
        let is_fresh = age_ms <= FRESH_MAX_AGE_MS;
        let mut previous = lock(&self.freshness_state);
        if *previous != Some(is_fresh) {
            *previous = Some(is_fresh);
            let state = if is_fresh { "fresh" } else { "stale" };
            crate::log_info!(
                "gsi",
                "snapshot_freshness_changed",
                "GSI snapshot crossed a freshness boundary",
                state = state,
                age_ms = age_ms
            );
        }
    }

    pub(crate) fn last_event_age_ms_at(&self, now: Instant) -> Option<u64> {
        self.events
            .back()
            .map(|event| duration_ms(now.saturating_duration_since(event.arrival)))
    }

    /// Health events (`health_low`, `health_danger`) detected within `window_ms` of `now`,
    /// as (event id, game-clock ms). Read-only: feeds the risk meter, never audio or admission.
    pub(crate) fn recent_health_events(
        &self,
        now: Instant,
        window_ms: u64,
    ) -> Vec<(&'static str, u64)> {
        self.events
            .iter()
            .filter(|event| {
                matches!(event.id, EventId::HealthLow | EventId::HealthDanger)
                    && duration_ms(now.saturating_duration_since(event.arrival)) <= window_ms
            })
            .map(|event| (event.id.as_str(), event.at_ms))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn detected_events(&self) -> &VecDeque<StoredEvent> {
        &self.events
    }

    pub(crate) fn event_detector_running(&self, source_age_ms: Option<u64>) -> bool {
        let Some(current_epoch) = self.sessions.epoch() else {
            return false;
        };
        source_age_ms.is_some_and(|age| age <= FRESH_MAX_AGE_MS)
            && self.epoch == Some(current_epoch)
            && self.detector_epoch == Some(current_epoch)
            && self.ownership == Some(Ownership::Verified)
            && matches!(
                self.last_admitted.as_ref().map(|(_, outcome)| outcome),
                Some(Outcome::Admitted(admitted))
                    if admitted.ownership == Ownership::Verified
            )
    }

    fn reset_detector(&mut self) {
        self.detector = Detector::with_config(crate::lab::current_config());
        self.detector_epoch = None;
        self.blink.reset();
    }

    fn store_events(&mut self, detected: impl IntoIterator<Item = Event>, arrival: Instant) {
        for event in detected {
            if EVENT_UNAVAILABLE.contains(&event.id) {
                continue;
            }
            if self.events.len() == MAX_STORED_EVENTS {
                self.events.pop_front();
            }
            self.events.push_back(StoredEvent {
                id: event.id,
                tier: event.tier,
                at_ms: event.at_ms,
                arrival,
            });
        }
    }

    fn rate_ok(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.window.0) >= Duration::from_secs(1) {
            self.window = (now, 0);
        }
        self.window.1 += 1;
        self.window.1 <= MAX_REQUESTS_PER_SECOND
    }

    /// Handle one parsed, size-checked body. Returns the HTTP status to send.
    ///
    /// `platform` is the signed-in platform identity read by the caller for this
    /// request (`None` when unreadable, which can never yield verified ownership).
    pub(crate) fn accept(&mut self, body: &Value, arrival: Instant, platform: Option<u64>) -> u16 {
        let Some(token) = self.token.clone() else {
            crate::log_warn!(
                "gsi",
                "intake_unavailable",
                "GSI intake rejected request",
                code = "GSI_SECRET_UNAVAILABLE"
            );
            return 503;
        };
        let presented = body.pointer("/auth/token").and_then(Value::as_str);
        if !presented.is_some_and(|t| token_matches(&token, t)) {
            self.last_auth_rejected = Some(arrival);
            match self.auth_reject_log.observe(arrival) {
                AuthRejectLogAction::First => crate::log_warn!(
                    "gsi",
                    "request_rejected",
                    "GSI request rejected",
                    code = "GSI_AUTH_REJECTED"
                ),
                AuthRejectLogAction::Suppressed => {}
                AuthRejectLogAction::Summary { count, window_ms } => crate::log_info!(
                    "gsi",
                    "request_rejected_summary",
                    "GSI auth rejections counted since the previous rejection log line",
                    code = "GSI_AUTH_REJECTED",
                    count = count,
                    window_ms = window_ms
                ),
            }
            return 401;
        }
        if !self.rate_ok() {
            crate::log_warn!(
                "gsi",
                "request_rejected",
                "GSI request rejected",
                code = "GSI_RATE_LIMITED"
            );
            return 429;
        }
        // A different verified owner within a match is handled by the session tracker
        // as an owner change (new epoch, values withdrawn), so no session owner is passed.
        let mut outcome = admit(body, &token, platform, None);
        if let Outcome::Rejected(reason) = &outcome {
            crate::log_warn!(
                "gsi",
                "admission_rejected",
                "GSI payload rejected",
                code = reason.code()
            );
            // Authenticated but failing admission (for example a foreign provider):
            // it never renews freshness, changes session identity or consumes a
            // sequence number (GSI-INTAKE-SPEC §3, §5). The reply stays 200 so the
            // response reveals no admission detail.
            return 200;
        }
        // LAB-004: clones and queues only; redaction and file I/O happen on the recorder's thread.
        #[cfg(feature = "lab")]
        crate::lab::match_recorder::service::tap(body, &outcome);
        let loadout = match &outcome {
            Outcome::Admitted(admitted)
                if admitted.ownership == Ownership::Verified
                    && matches!(admitted.phase, Phase::Pregame | Phase::Live) =>
            {
                parse_own_loadout(body)
            }
            _ => OwnLoadout::unknown(),
        };
        let observed_extras = match &outcome {
            Outcome::Admitted(admitted)
                if admitted.ownership == Ownership::Verified
                    && matches!(admitted.phase, Phase::Pregame | Phase::Live) =>
            {
                Some(parse_observed_extras(body))
            }
            _ => None,
        };
        let stale_source_gap = self.last_admitted.as_ref().is_some_and(|(previous, _)| {
            arrival.saturating_duration_since(*previous) > Duration::from_millis(FRESH_MAX_AGE_MS)
        });
        let mut new_match = false;
        let previous_phase = self.phase;
        #[cfg(feature = "lab")]
        let previous_epoch = self.epoch;
        #[cfg(feature = "lab")]
        let previous_draft_screen =
            self.last_admitted
                .as_ref()
                .and_then(|(_, previous)| match previous {
                    Outcome::Admitted(admitted)
                        if admitted.ownership == Ownership::Verified
                            && admitted.draft_bar_phase
                            && self.identifies_game(admitted) =>
                    {
                        admitted.draft_screen
                    }
                    _ => None,
                });
        let previous_ownership = self.ownership;
        let mut reset_detector = stale_source_gap;
        if let Outcome::Admitted(a) = &mut outcome {
            self.set_phase(Some(a.phase));
            if a.ownership == Ownership::Verified {
                if let Some(owner) = a.steamid64 {
                    crate::logging::register_secret(&owner.to_string());
                    let change = self.sessions.observe(a.match_id.as_deref(), owner, || {
                        secrets::random::<16>()
                            .map(|b| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))
                            .unwrap_or_default()
                    });
                    new_match = matches!(&change, SessionChange::Started { .. });
                    if matches!(
                        &change,
                        SessionChange::Started { .. }
                            | SessionChange::OwnerChanged { .. }
                            | SessionChange::Resumed { .. }
                    ) {
                        reset_detector = true;
                    }
                    let change_code = match &change {
                        SessionChange::Started { .. } => Some("started"),
                        SessionChange::OwnerChanged { .. } => Some("owner_changed"),
                        SessionChange::Resumed { .. } => Some("resumed"),
                        SessionChange::Unchanged { .. } | SessionChange::NoEvidence => None,
                    };
                    if let Some(change) = change_code {
                        crate::log_info!(
                            "gsi",
                            "session_changed",
                            "GSI session ownership changed",
                            change = change
                        );
                    }
                    let changed_epoch = match &change {
                        SessionChange::Started { epoch }
                        | SessionChange::OwnerChanged { epoch }
                        | SessionChange::Resumed { epoch } => Some(*epoch),
                        SessionChange::Unchanged { .. } | SessionChange::NoEvidence => None,
                    };
                    if let (Some(tx), Some(epoch)) = (&self.engine, changed_epoch) {
                        let _ = tx.control(Control::Session { epoch });
                    }
                    match change {
                        SessionChange::Started { epoch }
                        | SessionChange::OwnerChanged { epoch } => {
                            self.epoch = Some(epoch);
                            self.session_hero_id = a.hero.hero_id.value().cloned();
                            self.session_match_id = a.match_id.clone();
                            self.persist_runtime();
                        }
                        SessionChange::Resumed { epoch } => {
                            self.epoch = Some(epoch);
                            self.verify_session_hero(a);
                            self.session_match_id =
                                a.match_id.clone().or(self.session_match_id.take());
                        }
                        SessionChange::Unchanged { epoch } => {
                            self.epoch = Some(epoch);
                            self.verify_session_hero(a);
                            self.session_match_id =
                                a.match_id.clone().or(self.session_match_id.take());
                        }
                        SessionChange::NoEvidence => self.verify_session_hero(a),
                    }
                }
            }
            self.ownership = Some(a.ownership);
            self.ownership_reason = match a.ownership {
                Ownership::Unverified | Ownership::Mismatch => Some("OWNER_UNVERIFIED"),
                Ownership::Verified => None,
            };
        } else {
            reset_detector = true;
            self.set_phase(None);
            if matches!(outcome, Outcome::NotPlaying) {
                // Menu/idle data is admitted as a fresh source heartbeat, but it
                // carries no active ownership assertion or reason.
                self.ownership = None;
                self.ownership_reason = None;
                self.session_hero_id = None;
            }
        }
        if reset_detector {
            self.reset_detector();
        }
        let blink_snapshot = match &outcome {
            Outcome::Admitted(admitted)
                if admitted.ownership == Ownership::Verified
                    && matches!(admitted.phase, Phase::Pregame | Phase::Live) =>
            {
                crate::booster::snapshot_from(&loadout, &admitted.hero)
            }
            _ => None,
        };
        if let Some(kind) = self.blink.observe(blink_snapshot, arrival) {
            crate::booster::offer(kind);
        }
        match &outcome {
            Outcome::Admitted(admitted) if admitted.ownership == Ownership::Verified => {
                if let Some(epoch) = self.sessions.epoch() {
                    let at_ms = duration_ms(arrival.saturating_duration_since(self.started_at));
                    let tick = tick_from_admitted(admitted, at_ms, epoch, true);
                    let ultimate_context =
                        ultimate_context_from_admitted(admitted, &loadout, self.generation.max(1));
                    let detected = crate::lab::observe_with_ultimate(
                        &mut self.detector,
                        &tick,
                        &ultimate_context,
                    );
                    let detected_at = Instant::now();
                    if !detected.is_empty() {
                        if let Some(tx) = &self.engine {
                            tx.offer_tick(TickMsg {
                                arrival,
                                detected: detected_at,
                                at_ms,
                                session_epoch: epoch,
                                game_clock_seconds: game_clock_seconds(body),
                                own_hero: admitted.hero.hero_id.value().cloned(),
                                generation: self.generation.max(1),
                                sequence: self.sequence.saturating_add(1),
                                events: detected.clone(),
                            });
                        }
                    }
                    self.detector_epoch = Some(epoch);
                    self.store_events(detected, arrival);
                } else {
                    self.reset_detector();
                }
            }
            Outcome::Admitted(_) | Outcome::NotPlaying | Outcome::Unsupported(_) => {
                self.reset_detector();
            }
            Outcome::Rejected(_) => {}
        }
        match &outcome {
            Outcome::Admitted(admitted) if admitted.ownership == Ownership::Verified => {
                self.record_history(admitted, body);
            }
            Outcome::NotPlaying | Outcome::Unsupported(_) => {
                self.sessions.leave();
                self.leave_history();
            }
            Outcome::Admitted(_) | Outcome::Rejected(_) => {}
        }
        if let Outcome::Admitted(admitted) = &outcome {
            self.record_last_finished_match(admitted, body);
        }
        if matches!(&outcome, Outcome::Admitted(_)) {
            self.observe_objectives(body, stale_source_gap, new_match);
        } else {
            self.objective_scheduler.resync_clock();
            self.last_objective_diagnostic = None;
        }
        self.observe_last_seen(&outcome, body);
        self.objective_map_fields = match &outcome {
            Outcome::Admitted(admitted)
                if admitted.ownership == Ownership::Verified
                    && matches!(admitted.phase, Phase::Pregame | Phase::Live) =>
            {
                Some(parse_objective_map_fields(body.get("map")))
            }
            _ => None,
        };
        self.sequence += 1;
        #[cfg(feature = "lab")]
        let current_draft_screen = match &outcome {
            Outcome::Admitted(admitted)
                if admitted.ownership == Ownership::Verified
                    && admitted.draft_bar_phase
                    && self.identifies_game(admitted) =>
            {
                admitted.draft_screen
            }
            _ => None,
        };
        self.last_admitted = Some((arrival, outcome));
        self.record_first_data();
        self.last_loadout = loadout;
        self.last_observed = observed_extras;
        if self.phase != previous_phase {
            let phase = match self.phase {
                Some(Phase::Draft) => "draft",
                Some(Phase::Pregame) => "pregame",
                Some(Phase::Live) => "live",
                Some(Phase::PostGame) => "post_game",
                None => "unknown",
            };
            crate::log_info!("gsi", "phase_changed", "GSI phase changed", phase = phase);
            #[cfg(feature = "lab")]
            crate::lab::ui_evidence::host::submit_phase_changed(
                previous_phase,
                self.phase,
                self.epoch,
            );
        }
        #[cfg(feature = "lab")]
        if previous_phase == Some(Phase::Draft) && self.phase == Some(Phase::Draft) {
            if let (Some(epoch), Some(from), Some(to)) =
                (previous_epoch, previous_draft_screen, current_draft_screen)
            {
                if Some(epoch) == self.epoch && from != to {
                    crate::lab::ui_evidence::host::submit_draft_screen_changed(from, to, epoch);
                }
            }
        }
        if self.ownership != previous_ownership {
            let ownership = match self.ownership {
                Some(Ownership::Verified) => "verified",
                Some(Ownership::Unverified) => "unverified",
                Some(Ownership::Mismatch) => "mismatch",
                None => "unknown",
            };
            crate::log_info!(
                "gsi",
                "ownership_changed",
                "GSI ownership state changed",
                state = ownership
            );
        }
        self.log_freshness_transition(0);
        200
    }

    /// Preserve the session's first observed non-empty hero. Missing hero data,
    /// including the empty name used during selection, is not a change.
    fn verify_session_hero(&mut self, admitted: &mut kohbor_gsi::admission::Admitted) {
        let Some(hero_id) = admitted.hero.hero_id.value() else {
            return;
        };
        match self.session_hero_id.as_deref() {
            Some(previous) if previous != hero_id => admitted.ownership = Ownership::Mismatch,
            Some(_) => {}
            None => self.session_hero_id = Some(hero_id.clone()),
        }
    }
}

/// Checks that run before any body byte is read. Returns the status to send, or
/// `None` to go on and read the body.
fn precheck(req: &tiny_http::Request) -> Option<u16> {
    if *req.method() != tiny_http::Method::Post || req.url() != "/" {
        return Some(404);
    }
    // The game client is not a browser. A request carrying `Origin` was issued by
    // web content (a page, or a DNS-rebinding host) and is refused unread, so web
    // pages cannot make the intake parse bodies.
    if req.headers().iter().any(|h| h.field.equiv("Origin")) {
        return Some(403);
    }
    if req.body_length().is_some_and(|n| n > BODY_LIMIT_BYTES) {
        return Some(413);
    }
    None
}

fn serve(handle: Handle, server: Arc<tiny_http::Server>) {
    loop {
        let mut req = match server.recv() {
            Ok(req) => req,
            Err(_) => {
                crate::log_info!("gsi", "listener_unbound", "GSI intake listener stopped");
                break;
            }
        };
        let status = if let Some(status) = precheck(&req) {
            let code = match status {
                403 => "GSI_ORIGIN_REJECTED",
                413 => "GSI_BODY_REJECTED",
                _ => "GSI_REQUEST_REJECTED",
            };
            crate::log_warn!(
                "gsi",
                "request_rejected",
                "GSI request rejected",
                code = code,
                status = status
            );
            status
        } else {
            let mut body = Vec::new();
            let read = req
                .as_reader()
                .take(BODY_LIMIT_BYTES as u64 + 1)
                .read_to_end(&mut body);
            // Arrival: the complete body is in hand, before parsing (§5).
            let arrival = Instant::now();
            if read.is_err() {
                crate::log_warn!(
                    "gsi",
                    "request_rejected",
                    "GSI request body read failed",
                    code = "GSI_BODY_REJECTED"
                );
                400
            } else if body.len() > BODY_LIMIT_BYTES {
                crate::log_warn!(
                    "gsi",
                    "request_rejected",
                    "GSI request body rejected",
                    code = "GSI_BODY_REJECTED"
                );
                413
            } else {
                match strict_json::parse(&body) {
                    Ok(v) => {
                        let platform = platform_steamid64();
                        lock(&handle).accept(&v, arrival, platform)
                    }
                    Err(_) => {
                        crate::log_warn!(
                            "gsi",
                            "request_rejected",
                            "GSI request parse failed",
                            code = "GSI_BODY_REJECTED"
                        );
                        400
                    }
                }
            }
        };
        let _ = req.respond(tiny_http::Response::empty(status));
    }
}

pub struct Runtime {
    pub shared: Handle,
    server: Mutex<Option<Arc<tiny_http::Server>>>,
    /// Serializes setup: overlapping runs must not interleave file and port work.
    setup_gate: Mutex<()>,
    /// Game root used instead of the located install (see `set_game_root`); None normally.
    game_root: Mutex<Option<PathBuf>>,
}

pub(crate) struct EnemyTimerIntake {
    pub(crate) epoch: Option<u64>,
    pub(crate) live: bool,
    pub(crate) fresh: bool,
    pub(crate) paused: Option<bool>,
    pub(crate) game_s: Option<i64>,
    pub(crate) own_side: Option<crate::hero_stats::counters::Side>,
    pub(crate) match_ended: bool,
}

impl Runtime {
    pub fn new(data_dir: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            shared: Arc::new(Mutex::new(Shared::new(data_dir))),
            server: Mutex::new(None),
            setup_gate: Mutex::new(()),
            game_root: Mutex::new(None),
        })
    }

    /// Read-only objective schedule and explicitly admitted map fields for the pinned deck.
    pub(crate) fn objective_read_model(&self) -> Value {
        lock(&self.shared).objective_read_model_at(Instant::now())
    }

    /// Timer input from the currently admitted Live GSI payload; missing pause/clock is frozen.
    pub(crate) fn enemy_timer_clock(&self) -> EnemyTimerIntake {
        let shared = lock(&self.shared);
        let now = Instant::now();
        let fresh = shared
            .last_age_ms_at(now)
            .is_some_and(|age| age <= FRESH_MAX_AGE_MS);
        let live = fresh
            && shared.phase == Some(Phase::Live)
            && shared.ownership == Some(Ownership::Verified);
        let paused = shared
            .last_observed
            .as_ref()
            .and_then(|observed| observed.map.paused.value().copied());
        let clock = live
            .then(|| {
                shared
                    .objective_map_fields
                    .as_ref()
                    .and_then(|fields| fields.clock_time.value().copied())
            })
            .flatten();
        let own_side = live
            .then(|| {
                shared
                    .last_admitted
                    .as_ref()
                    .and_then(|(_, outcome)| match outcome {
                        Outcome::Admitted(admitted)
                            if admitted.phase == Phase::Live
                                && admitted.ownership == Ownership::Verified =>
                        {
                            admitted.team.map(|team| match team {
                                Team::Radiant => crate::hero_stats::counters::Side::Radiant,
                                Team::Dire => crate::hero_stats::counters::Side::Dire,
                            })
                        }
                        _ => None,
                    })
            })
            .flatten();
        EnemyTimerIntake {
            epoch: shared.epoch,
            live,
            fresh,
            paused,
            game_s: clock,
            own_side,
            match_ended: shared.phase == Some(Phase::PostGame),
        }
    }

    /// Last-seen enemy marks for the Live minimap (UI-027); image-space values only.
    pub(crate) fn last_seen_read_model(&self, enabled: bool) -> Value {
        lock(&self.shared).last_seen_read_model_at(enabled, Instant::now())
    }

    pub(crate) fn topbar_reader_enabled(&self) -> bool {
        lock(&self.shared).topbar_reader_enabled
    }

    pub(crate) fn set_topbar_reader_enabled(&self, enabled: bool) {
        lock(&self.shared).set_topbar_reader_enabled(enabled);
    }

    /// Called only after the capture host has released its roster lock.
    pub(crate) fn mark_dead_topbar_heroes(
        &self,
        keys: &[String],
        live_team: crate::hero_stats::counters::Side,
        epoch: u64,
    ) {
        lock(&self.shared).mark_dead_topbar_heroes_at(keys, live_team, epoch, Instant::now());
    }

    /// Return only the fresh verified own 32-bit account ID; never expose SteamID64 over IPC.
    pub(crate) fn current_own_account_id(&self) -> Option<u32> {
        lock(&self.shared).current_own_account_id_at(Instant::now())
    }

    pub(crate) fn with_objectives(
        data_dir: PathBuf,
        wiring: ObjectiveIntakeWiring,
    ) -> (Arc<Self>, Receiver<ObjectiveAlertBatch>) {
        let (alert_sender, alert_receiver) = crate::objectives::ObjectiveHost::new_alert_channel();
        let runtime = Arc::new(Self {
            shared: Arc::new(Mutex::new(Shared::with_objectives(
                data_dir,
                wiring,
                alert_sender,
            ))),
            server: Mutex::new(None),
            setup_gate: Mutex::new(()),
            game_root: Mutex::new(None),
        });
        (runtime, alert_receiver)
    }

    /// End the admitted GSI session after the game window or process is lost.
    /// A later admitted payload goes through the ordinary ownership/session path.
    pub(crate) fn end_live_session(&self, reason: &'static str) -> bool {
        let ended = lock(&self.shared).end_live_session();
        if ended {
            crate::log_info!(
                "hud",
                "live_surfaces_hidden",
                "Live HUD and overlay content hidden",
                reason = reason
            );
        }
        ended
    }

    /// Stop the current listener, if any, and return the port it held.
    fn release(&self) -> Option<u16> {
        let old = lock(&self.server).take()?;
        old.unblock();
        lock(&self.shared).port
    }

    /// Listen on `port`. `retries` covers the short window in which a listener we
    /// released ourselves is still closing its socket.
    fn bind(&self, port: u16, retries: u32) -> Result<(), &'static str> {
        let mut attempts = 0;
        let server = loop {
            match bind_server(("127.0.0.1", port)) {
                Ok(s) => break Arc::new(s),
                Err(_) if attempts < retries => {
                    attempts += 1;
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return Err("GSI_PORT_UNAVAILABLE"),
            }
        };
        if let Some(old) = lock(&self.server).replace(server.clone()) {
            old.unblock();
        }
        let handle = self.shared.clone();
        if std::thread::Builder::new()
            .name("gsi-intake".into())
            .spawn(move || {
                crate::host::set_current_thread_priority(crate::host::ThreadPriority::AboveNormal);
                serve(handle, server)
            })
            .is_err()
        {
            lock(&self.server).take();
            return Err("GSI_PORT_UNAVAILABLE");
        }
        let mut s = lock(&self.shared);
        s.port = Some(port);
        s.state = IntakeState::Listening;
        s.next_generation();
        drop(s);
        crate::log_info!(
            "gsi",
            "listener_bound",
            "GSI intake listener bound",
            port = port
        );
        Ok(())
    }

    /// Use `root` as the game root instead of locating the Steam install: the owned configuration
    /// is then written below `root/game/dota/cfg/gamestate_integration` by setup and by the restart
    /// path, and the located install is neither read nor written. The caller decides when this
    /// applies (an isolated run); nothing here reads the environment.
    pub fn set_game_root(&self, root: PathBuf) {
        *lock(&self.game_root) = Some(root);
    }

    pub(crate) fn game_root(&self) -> Option<PathBuf> {
        lock(&self.game_root).clone()
    }

    /// Startup: bind the persisted port only (GSI-INTAKE-SPEC §2.4). With a game root set and
    /// nothing persisted yet, the first setup runs here, so an isolated run listens without a
    /// click on setup.
    pub fn start(&self) {
        self.start_using(locate_game);
    }

    /// `start` with the install locator injected (tests never read the real Steam install).
    fn start_using(&self, locate: impl Fn() -> Result<PathBuf, &'static str> + Copy) {
        let (dir, has_token) = {
            let s = lock(&self.shared);
            (s.data_dir.clone(), s.token.is_some())
        };
        if !has_token {
            return;
        }
        let settings = load_settings(&dir);
        let persisted = settings["gsi"]["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| (PORT_FIRST..=PORT_LAST).contains(p));
        let Some(port) = persisted else {
            if self.game_root().is_some() {
                let _ = self.setup_using(locate, false);
            }
            return;
        };
        if self.bind(port, 0).is_ok() {
            return;
        }
        match game_running() {
            // Game closed: move to another candidate and rewrite the owned file.
            Some(false) => {
                let _ = self.setup_using(locate, false);
            }
            // Game running, or the process list is unreadable: never rewrite the
            // configuration under a game that may be using it.
            _ => lock(&self.shared).state = IntakeState::Unavailable("GSI_PORT_UNAVAILABLE"),
        }
    }

    /// User-initiated setup: write only the owned configuration, then listen.
    ///
    /// `replace` is the explicit "replace owned configuration" action for a file
    /// that was edited outside the app (GSI-INTAKE-SPEC §2.2); it rotates the token.
    pub fn setup(&self, replace: bool) -> Result<(), &'static str> {
        self.setup_using(locate_game, replace)
    }

    /// Setup below the game root when one is set, otherwise with `locate` (the located install).
    fn setup_using(
        &self,
        locate: impl FnOnce() -> Result<PathBuf, &'static str>,
        replace: bool,
    ) -> Result<(), &'static str> {
        let result = match self.game_root() {
            Some(root) => self.setup_with(|| Ok(root), replace),
            None => self.setup_with(locate, replace),
        };
        match result {
            Ok(()) => crate::log_info!("gsi", "setup_result", "GSI setup completed", result = "ok"),
            Err(code) => crate::log_warn!("gsi", "setup_result", "GSI setup failed", code = code),
        }
        result
    }

    fn setup_with(
        &self,
        locate: impl FnOnce() -> Result<PathBuf, &'static str>,
        replace: bool,
    ) -> Result<(), &'static str> {
        let _gate = lock(&self.setup_gate);
        let result = self.setup_inner(locate, replace);
        if let Err(code) = result {
            // Nothing is listening: report why, never a leftover "listening".
            if lock(&self.server).is_none() {
                let mut s = lock(&self.shared);
                s.port = None;
                s.state = IntakeState::Unavailable(code);
            }
        }
        result
    }

    fn setup_inner(
        &self,
        locate: impl FnOnce() -> Result<PathBuf, &'static str>,
        replace: bool,
    ) -> Result<(), &'static str> {
        if lock(&self.shared).token.is_none() {
            return Err("GSI_SECRET_UNAVAILABLE");
        }
        let game = locate()?;
        let mut own_port = None;
        let port = self.install_config(&game, replace, |claimed| {
            // Release our own listener only now, after the conflict rule passed. Its
            // port stays a candidate even while the socket is still closing.
            own_port = self.release();
            choose_port(claimed, |p| Some(p) == own_port || port_free(p))
        })?;
        self.bind(port, if own_port == Some(port) { 20 } else { 0 })
    }

    /// File half of setup (GSI-INTAKE-SPEC §2.2–§2.4): the conflict rule, token
    /// rotation on replacement, the owned file and the persisted settings.
    /// `pick_port` receives the loopback ports other configurations claim.
    fn install_config(
        &self,
        game: &Path,
        replace: bool,
        pick_port: impl FnOnce(&[u16]) -> Option<u16>,
    ) -> Result<u16, &'static str> {
        let (dir, token) = {
            let s = lock(&self.shared);
            (s.data_dir.clone(), s.token.clone())
        };
        let mut token = token.ok_or("GSI_SECRET_UNAVAILABLE")?;
        // Setup keeps its long-standing recovery behaviour: a missing or unparseable
        // settings file starts again from the defaults. A file that parses but carries
        // an unusable revision is never silently reset; setup fails before any side effect.
        let mut settings = load_settings(&dir);
        let revision = crate::settings::checked_next_revision(&settings["revision"])
            .map_err(|_| "GSI_CONFIG_WRITE_FAILED")?;
        let gdir = gsi_dir(game);
        fs::create_dir_all(&gdir).map_err(|_| "GSI_CONFIG_WRITE_FAILED")?;
        let own_name = owned_config_name();
        let target = gdir.join(&own_name);
        // An owned file that no longer matches the recorded hash was edited outside
        // the app and is never overwritten without the explicit replace action.
        let conflict = fs::read(&target).is_ok_and(|existing| {
            settings["gsi"]["config_sha256"].as_str() != Some(sha256_hex(&existing).as_str())
        });
        if conflict && !replace {
            return Err("GSI_CONFIG_CONFLICT");
        }
        let others: Vec<String> = fs::read_dir(&gdir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| {
                        let name = e.file_name().to_string_lossy().to_lowercase();
                        name.starts_with("gamestate_integration_")
                            && name.ends_with(".cfg")
                            && name != own_name
                    })
                    .filter(|e| {
                        e.metadata()
                            .is_ok_and(|m| m.is_file() && m.len() <= OTHER_CONFIG_MAX_BYTES)
                    })
                    .filter_map(|e| fs::read_to_string(e.path()).ok())
                    .collect()
            })
            .unwrap_or_default();
        let claimed = claimed_ports(others.iter().map(String::as_str));
        let port = pick_port(&claimed).ok_or("GSI_PORT_EXHAUSTED")?;
        if conflict {
            token = new_token().ok_or("GSI_SECRET_UNAVAILABLE")?;
            secrets::store(&dir.join("gsi-token.bin"), token.as_bytes())
                .ok_or("GSI_SECRET_UNAVAILABLE")?;
            lock(&self.shared).token = Some(token.clone());
        }
        let cfg = GsiConfig {
            display_name: "Kohbor",
            slug: SLUG,
            port,
            token: &token,
            data_blocks: &DATA_BLOCKS,
        };
        let text = cfg.render().map_err(|_| "GSI_CONFIG_WRITE_FAILED")?;
        let written_sha256 = sha256_hex(text.as_bytes());
        // A deleted or edited file that is written again can have the recorded bytes (same
        // port and token), so the hash alone cannot show that it was gone.
        let was_on_disk =
            fs::read(&target).is_ok_and(|existing| sha256_hex(&existing) == written_sha256);
        atomic::write(&target, text.as_bytes()).map_err(|_| "GSI_CONFIG_WRITE_FAILED")?;
        if !was_on_disk {
            let mut s = lock(&self.shared);
            if s.first_data_config_sha256.take().is_some() {
                s.persist_runtime();
            }
        }
        settings["revision"] = json!(revision);
        settings["gsi"] = json!({
            "game_dir": game.to_string_lossy(),
            "port": port,
            "config_sha256": written_sha256,
            "token_ref": "dpapi:gsi-token",
        });
        write_json_atomic(&settings_path(&dir), &settings)
            .map_err(|_| "GSI_CONFIG_WRITE_FAILED")?;
        lock(&self.shared).config_sha256 = Some(written_sha256);
        Ok(port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn game_clock_is_kept_only_when_local_gsi_reports_a_non_negative_integer() {
        assert_eq!(
            game_clock_seconds(&json!({"map": {"clock_time": 75}})),
            Some(75)
        );
        assert_eq!(
            game_clock_seconds(&json!({"map": {"clock_time": -10}})),
            None
        );
        assert_eq!(
            game_clock_seconds(&json!({"map": {"clock_time": "75"}})),
            None
        );
        assert_eq!(game_clock_seconds(&json!({"map": {}})), None);
    }

    #[test]
    fn auth_rejection_logging_emits_first_then_one_sixty_second_summary() {
        let start = Instant::now();
        let mut limiter = AuthRejectLogLimiter::default();
        assert_eq!(limiter.observe(start), AuthRejectLogAction::First);
        assert_eq!(
            limiter.observe(start + Duration::from_secs(1)),
            AuthRejectLogAction::Suppressed
        );
        assert_eq!(
            limiter.observe(start + Duration::from_secs(59)),
            AuthRejectLogAction::Suppressed
        );
        assert_eq!(
            limiter.observe(start + Duration::from_secs(60)),
            AuthRejectLogAction::Summary {
                count: 3,
                window_ms: 60_000
            }
        );
        assert_eq!(
            limiter.observe(start + Duration::from_secs(61)),
            AuthRejectLogAction::Suppressed
        );
        assert_eq!(
            limiter.observe(start + Duration::from_secs(120)),
            AuthRejectLogAction::Summary {
                count: 2,
                window_ms: 60_000
            }
        );
    }

    #[test]
    fn auth_rejection_summary_reports_the_real_gap_after_a_quiet_period() {
        let start = Instant::now();
        let mut limiter = AuthRejectLogLimiter::default();
        assert_eq!(limiter.observe(start), AuthRejectLogAction::First);
        assert_eq!(
            limiter.observe(start + Duration::from_secs(2)),
            AuthRejectLogAction::Suppressed
        );
        assert_eq!(
            limiter.observe(start + Duration::from_secs(3_600)),
            AuthRejectLogAction::Summary {
                count: 2,
                window_ms: 3_600_000
            }
        );
    }

    const ACCOUNT: u32 = 12_345;

    pub(super) fn owner() -> u64 {
        kohbor_gsi::steamid64_from_account_id(ACCOUNT)
    }

    fn temp_dir(tag: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kohbor-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub(super) fn shared_with_token() -> Shared {
        let mut s = Shared::new(temp_dir("intake"));
        s.token = Some("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNO-_".into());
        s.generation = 1;
        s
    }

    pub(super) fn menu(token: &str) -> Value {
        json!({"provider": {"appid": 570}, "player": {}, "auth": {"token": token}})
    }

    /// Fabricated in-game payload (synthetic evidence only, never shipped).
    pub(super) fn in_game(token: &str) -> Value {
        json!({
            "provider": {"name": "Dota 2", "appid": 570},
            "map": {"matchid": "8000000001", "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "customgamename": ""},
            "player": {"steamid": owner().to_string(), "activity": "playing", "team_name": "radiant"},
            "hero": {"name": "npc_dota_hero_axe", "level": 12, "health": 850, "max_health": 1200,
                     "mana_percent": 43, "alive": true, "respawn_seconds": 0},
            "auth": {"token": token}
        })
    }

    #[test]
    fn admitted_map_frames_drive_alerts_and_opt_in_sanitized_diagnostics() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let (alert_sender, alert_receiver) = std::sync::mpsc::sync_channel(8);
        let (diagnostic_sender, diagnostic_receiver) = std::sync::mpsc::sync_channel(8);
        shared.objective_alerts = Some(alert_sender);
        shared.objective_diagnostics = Some(diagnostic_sender);
        shared.objective_flags = Arc::new(ObjectiveRuntimeFlags::default());
        shared
            .objective_flags
            .diagnostic_enabled()
            .store(true, std::sync::atomic::Ordering::Release);

        let mut first = in_game(&token);
        first["map"]["clock_time"] = json!(89);
        first["map"]["paused"] = json!(false);
        assert_eq!(shared.accept(&first, Instant::now(), Some(owner())), 200);
        let initial_diagnostic = diagnostic_receiver.try_recv().unwrap();
        assert!(initial_diagnostic
            .map_keys
            .contains(&"clock_time".to_owned()));
        assert!(initial_diagnostic.roshan_values.is_empty());
        assert!(alert_receiver.try_recv().is_err());

        let mut second = first.clone();
        second["map"]["clock_time"] = json!(90);
        assert_eq!(
            shared.accept(
                &second,
                Instant::now() + Duration::from_millis(10),
                Some(owner())
            ),
            200
        );
        let batch = alert_receiver.try_recv().unwrap();
        assert!(batch.alerts.iter().any(|alert| {
            alert.objective == kohbor_events::ObjectiveId::WaterRune
                && alert.phase == (kohbor_events::ObjectivePhase::PreWarn { lead_s: 30 })
                && alert.due_seconds == 90
        }));
        assert!(
            diagnostic_receiver.try_recv().is_err(),
            "unchanged map diagnostics are not repeated"
        );

        let mut third = second.clone();
        third["map"]["clock_time"] = json!(91);
        third["map"]["roshan_state"] = json!("alive");
        assert_eq!(
            shared.accept(
                &third,
                Instant::now() + Duration::from_millis(20),
                Some(owner())
            ),
            200
        );
        let changed_diagnostic = diagnostic_receiver.try_recv().unwrap();
        assert!(changed_diagnostic
            .roshan_values
            .contains(&("roshan_state".to_owned(), json!("alive"))));
        assert!(alert_receiver.try_recv().is_err());
    }

    #[test]
    fn objective_read_model_uses_fresh_admitted_clock_and_keeps_unknown_values_explicit() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let arrival = Instant::now();
        let mut body = in_game(&token);
        body["map"]["clock_time"] = json!(361);
        body["map"]["daytime"] = json!(true);
        body["map"]["roshan_state"] = json!("alive");
        body["map"]["roshan_respawn_seconds"] = json!(42);
        assert_eq!(shared.accept(&body, arrival, Some(owner())), 200);

        let fresh = shared.objective_read_model_at(arrival + Duration::from_millis(50));
        assert_eq!(fresh["availability"], "fresh");
        assert_eq!(fresh["schedule"]["rule_source"], "ALERT-008");
        assert_eq!(fresh["schedule"]["patch_version"], "7.42");
        assert_eq!(fresh["schedule"]["observed_clock_seconds"], 361);
        let power = fresh["schedule"]["upcoming"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["objective"] == "power_rune")
            .unwrap();
        assert_eq!(power["occurrence_seconds"], 480);
        assert_eq!(fresh["map"]["daytime"]["value"], true);
        assert_eq!(fresh["map"]["roshan_respawn_seconds"]["value"], 42);
        assert_eq!(
            fresh["map"]["nightstalker_night"],
            json!({
                "value": null,
                "availability": "unknown"
            })
        );

        let stale = shared.objective_read_model_at(arrival + Duration::from_secs(3));
        assert_eq!(stale["availability"], "stale");
        assert_eq!(stale["schedule"]["observed_clock_seconds"], Value::Null);
        assert_eq!(stale["schedule"]["upcoming"], json!([]));
        assert_eq!(stale["map"]["daytime"]["availability"], "stale");
    }

    fn in_game_with_hud_stats(token: &str, kills: i64, gold: i64) -> Value {
        let mut body = in_game(token);
        body["player"]["kills"] = json!(kills);
        body["player"]["deaths"] = json!(2);
        body["player"]["assists"] = json!(3);
        body["player"]["gold"] = json!(gold);
        body["player"]["gpm"] = json!(456);
        body["player"]["xpm"] = json!(512);
        body
    }

    fn assert_hud_hidden_unknown(snapshot: &Value) {
        let hud = crate::hud::build_hud_state(snapshot);
        assert_eq!(hud["visible"], false);
        for field in ["kills", "deaths", "assists", "gold", "gpm", "xpm"] {
            assert_eq!(hud["fields"][field]["value"], Value::Null, "{field}");
            assert_eq!(hud["fields"][field]["availability"], "unknown", "{field}");
        }
        assert_eq!(hud["net_worth"]["value"], Value::Null);
        assert_eq!(hud["net_worth"]["availability"], "unknown");
    }

    #[test]
    fn window_loss_or_process_change_ends_session_and_reconnect_uses_only_new_values() {
        for boundary in ["no_game_window", "process_change"] {
            let mut shared = shared_with_token();
            let token = shared.token.clone().unwrap();
            let old_body = in_game_with_hud_stats(&token, 4, 900);
            let old_arrival = Instant::now() - Duration::from_millis(2001);
            assert_eq!(shared.accept(&old_body, old_arrival, Some(owner())), 200);
            let old_session_id = shared.sessions.current().unwrap().session_id.clone();

            let stale = shared.snapshot();
            assert_eq!(stale["availability"], "stale");
            let old_hud = crate::hud::build_hud_state(&stale);
            assert_eq!(old_hud["visible"], true);
            assert_eq!(old_hud["fields"]["kills"]["value"], 4);

            let mut watch = crate::hud::GameProcessWatch::default();
            assert_eq!(watch.observe(Some(Some(41)), Some("live"), true), None);
            let end_reason = if boundary == "no_game_window" {
                watch.observe(Some(Some(41)), Some("no_game_window"), true)
            } else {
                watch.observe(Some(Some(42)), Some("live"), true)
            };
            assert_eq!(
                end_reason,
                Some(if boundary == "no_game_window" {
                    "game_window_lost"
                } else {
                    "game_process_changed"
                })
            );
            assert!(shared.end_live_session());
            assert!(shared.phase.is_none());
            assert!(shared.sessions.current().is_none());
            assert_hud_hidden_unknown(&shared.snapshot());

            // A 20-minute old snapshot is also rejected by the HUD freshness limit.
            let mut twenty_minutes_old = stale;
            twenty_minutes_old["source"]["age_ms"] = json!(1_200_000);
            assert_hud_hidden_unknown(&twenty_minutes_old);

            // No GSI traffic leaves the live snapshot empty; a menu heartbeat stays hidden.
            assert_hud_hidden_unknown(&shared.snapshot());
            assert_eq!(
                shared.accept(&menu(&token), Instant::now(), Some(owner())),
                200
            );
            assert_hud_hidden_unknown(&shared.snapshot());

            let new_body = in_game_with_hud_stats(&token, 9, 1500);
            assert_eq!(shared.accept(&new_body, Instant::now(), Some(owner())), 200);
            let new_session = shared.sessions.current().unwrap();
            assert_ne!(new_session.session_id, old_session_id);
            assert_eq!(shared.epoch, Some(2));
            let new_hud = crate::hud::build_hud_state(&shared.snapshot());
            assert_eq!(new_hud["visible"], true);
            assert_eq!(new_hud["fields"]["kills"]["value"], 9);
            assert_eq!(new_hud["fields"]["gold"]["value"], 1500);
        }
    }

    /// Captured post-game fixture (redacted bot match, 2026-11-11) with this test's token,
    /// owner and a synthetic match id substituted for the placeholders.
    fn captured_post_game(token: &str, match_id: &str) -> Value {
        let mut body: Value = serde_json::from_str(include_str!(
            "../../../../crates/kohbor-gsi/tests/captured/post-game.json"
        ))
        .unwrap();
        body["auth"]["token"] = json!(token);
        body["player"]["steamid"] = json!(owner().to_string());
        body["map"]["matchid"] = json!(match_id);
        body
    }

    #[test]
    fn verified_match_reaching_post_game_records_one_own_history_entry() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let mut live = in_game_with_hud_stats(&token, 4, 900);
        live["hero"]["name"] = json!("npc_dota_hero_silencer");
        live["map"]["clock_time"] = json!(2101);
        let start = Instant::now();
        assert_eq!(shared.accept(&live, start, Some(owner())), 200);
        let post = captured_post_game(&token, "8000000001");
        assert_eq!(
            shared.accept(&post, start + Duration::from_millis(500), Some(owner())),
            200
        );
        assert_eq!(
            shared.accept(&post, start + Duration::from_millis(900), Some(owner())),
            200
        );
        assert_eq!(
            shared.accept(
                &menu(&token),
                start + Duration::from_millis(1200),
                Some(owner())
            ),
            200
        );

        let entries = shared.match_history().entries();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        // The fixture's own team is radiant and dire won: a loss, with the post-game kills.
        assert_eq!(e.result, Some(crate::match_history::MatchResult::Loss));
        assert_eq!(e.hero.as_deref(), Some("npc_dota_hero_silencer"));
        assert_eq!((e.kills, e.deaths, e.assists), (Some(6), Some(2), Some(3)));
        assert_eq!(e.duration_s, Some(2101));
        // A bot match: GSI cannot tell the type, so it is unknown; until types are known it
        // counts in the all-modes win rate (owner, 2026-11-23 "Count all, labelled").
        assert_eq!(e.match_type, crate::match_history::MatchType::Unknown);
        assert_eq!(e.match_key, shared.sessions.current().unwrap().match_key);
        assert_eq!(
            shared.phase, None,
            "the subsequent menu payload leaves the phase at none"
        );
        let last_match = shared
            .last_finished_match
            .clone()
            .expect("post-game record is retained");
        assert_eq!(last_match.epoch, shared.epoch.unwrap());
        assert_eq!(last_match.match_key, e.match_key);
        assert_eq!(
            last_match.end_values.hero_id.as_deref(),
            Some("npc_dota_hero_silencer")
        );
        assert_eq!(
            last_match.end_values.result,
            Some(crate::match_history::MatchResult::Loss)
        );
        assert_eq!(
            (
                last_match.end_values.radiant_score,
                last_match.end_values.dire_score
            ),
            (Some(36), Some(52))
        );
        assert_eq!(last_match.end_values.duration_seconds, Some(2101));
        assert_eq!(last_match.end_values.level, Some(22));
        assert_eq!(
            last_match.end_values.net_worth, None,
            "GSI does not supply admitted net worth"
        );
        assert_eq!(
            last_match.end_values.items, None,
            "unobserved item slots stay unknown"
        );
        assert_eq!(
            last_match.end_values.backpack, None,
            "unobserved backpack stays unknown"
        );
        let data_dir = shared.data_dir.clone();
        drop(shared);
        let restarted = Shared::new(data_dir);
        assert_eq!(restarted.last_finished_match.as_ref(), Some(&last_match));
        let stored =
            fs::read_to_string(restarted.data_dir.join(crate::match_history::FILE_NAME)).unwrap();
        let stored_runtime = fs::read_to_string(runtime_path(&restarted.data_dir)).unwrap();
        assert!(
            !stored_runtime.contains("8000000001"),
            "raw match id is never stored in runtime state"
        );
        assert!(
            !stored.contains("8000000001"),
            "raw match id is never stored"
        );
        assert!(
            !stored.contains(&owner().to_string()),
            "SteamID64 is never stored"
        );
        assert_eq!(restarted.current_match_id_for_epoch(last_match.epoch), None);
        assert_eq!(
            restarted.match_history().view(None)["summary"]["counted"],
            1
        );
    }

    #[test]
    fn old_last_finished_match_records_default_new_end_values_to_unknown() {
        let old_record = json!({
            "epoch": 8,
            "matchKey": "a".repeat(64),
            "endedAt": 1_800_000_000u64,
            "endValues": {
                "heroId": "npc_dota_hero_axe", "result": "win", "kills": 8,
                "deaths": 2, "assists": 10, "lastHits": 210, "denies": 13,
                "gpm": 520, "xpm": 610, "durationSeconds": 2520,
                "radiantScore": 36, "direScore": 28
            }
        });
        let record: LastFinishedMatchRecord = serde_json::from_value(old_record).unwrap();
        assert_eq!(record.end_values.level, None);
        assert_eq!(record.end_values.net_worth, None);
        assert_eq!(record.end_values.items, None);
        assert_eq!(record.end_values.backpack, None);
        assert_eq!(record.end_values.neutral_item, None);
        assert_eq!(record.end_values.game_mode, None);
        assert_eq!(record.end_values.patch, None);
    }

    #[test]
    fn leaving_a_live_match_records_an_abandoned_entry_without_a_result() {
        for leave in ["menu", "window_loss"] {
            let mut shared = shared_with_token();
            let token = shared.token.clone().unwrap();
            let start = Instant::now();
            assert_eq!(
                shared.accept(
                    &in_game_with_hud_stats(&token, 1, 300),
                    start,
                    Some(owner())
                ),
                200
            );
            if leave == "menu" {
                assert_eq!(
                    shared.accept(
                        &menu(&token),
                        start + Duration::from_millis(400),
                        Some(owner())
                    ),
                    200
                );
            } else {
                assert!(shared.end_live_session());
            }
            let entries = shared.match_history().entries();
            assert_eq!(entries.len(), 1, "{leave}");
            assert_eq!(entries[0].result, None, "{leave}");
            assert_eq!(
                entries[0].end,
                crate::match_history::MatchEnd::Abandoned,
                "{leave}"
            );
            assert_eq!(entries[0].duration_s, None, "{leave}");
        }
    }

    #[test]
    fn custom_games_and_unverified_owners_are_never_recorded() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let start = Instant::now();
        let mut custom = captured_post_game(&token, "8000000002");
        custom["map"]["customgamename"] = json!("some_custom_game");
        assert_eq!(shared.accept(&custom, start, Some(owner())), 200);
        let post = captured_post_game(&token, "8000000003");
        assert_eq!(
            shared.accept(&post, start + Duration::from_millis(100), None),
            200
        );
        assert_eq!(
            shared.accept(&post, start + Duration::from_millis(200), Some(owner() + 1)),
            200
        );
        assert!(shared.match_history().entries().is_empty());
        assert!(!shared
            .data_dir
            .join(crate::match_history::FILE_NAME)
            .exists());
    }

    #[test]
    fn repeated_pause_heartbeat_refreshes_the_admitted_snapshot() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let mut paused = in_game_with_hud_stats(&token, 4, 900);
        paused["map"]["paused"] = json!(true);
        let second = Instant::now();
        let first = second - Duration::from_millis(1059);
        assert_eq!(shared.accept(&paused, first, Some(owner())), 200);
        let session_id = shared.sessions.current().unwrap().session_id.clone();
        assert_eq!(shared.accept(&paused, second, Some(owner())), 200);
        assert_eq!(shared.sessions.current().unwrap().session_id, session_id);

        let snapshot = shared.snapshot();
        assert_eq!(snapshot["availability"], "fresh");
        assert!(snapshot["source"]["age_ms"].as_u64().unwrap() <= 2000);
        assert_eq!(crate::hud::build_hud_state(&snapshot)["visible"], true);
    }

    #[test]
    fn wrong_token_never_renews_freshness() {
        let mut s = shared_with_token();
        assert_eq!(s.accept(&menu("x"), Instant::now(), None), 401);
        assert!(s.last_admitted.is_none());
        assert_eq!(s.snapshot()["availability"], "unknown");
    }

    #[cfg(feature = "lab")]
    #[test]
    fn minimap_recorder_snapshot_returns_current_hashed_match_clock_and_side_only_while_fresh_live()
    {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let mut live = in_game(&token);
        live["map"]["matchid"] = json!("8000000001");
        live["map"]["clock_time"] = json!(321);
        live["map"]["paused"] = json!(false);
        live["hero"]["xpos"] = json!(1234);
        live["hero"]["ypos"] = json!(-4321);
        live["hero"]["alive"] = json!(true);
        let received_at = Instant::now();
        assert_eq!(shared.accept(&live, received_at, Some(owner())), 200);

        let snapshot = shared
            .minimap_recorder_snapshot_at(received_at + Duration::from_millis(20))
            .expect("fresh live GSI provides a recorder snapshot");
        assert_eq!(snapshot.session_epoch, shared.epoch.unwrap());
        assert_eq!(snapshot.game_clock_seconds, Some(321));
        assert_eq!(snapshot.own_hero_x, Some(1234));
        assert_eq!(snapshot.own_hero_y, Some(-4321));
        assert_eq!(snapshot.own_hero_alive, Some(true));
        assert_eq!(snapshot.map_paused, Some(false));
        assert_eq!(
            snapshot.team_side,
            Some(crate::hero_stats::counters::Side::Radiant)
        );
        assert_eq!(
            snapshot.match_hash.as_deref(),
            shared
                .sessions
                .current()
                .map(|session| session.match_key.as_str())
        );
        assert_ne!(snapshot.match_hash.as_deref(), Some("8000000001"));
        assert!(!format!("{snapshot:?}").contains("8000000001"));

        let mut missing_match_id = live.clone();
        missing_match_id["map"]
            .as_object_mut()
            .unwrap()
            .remove("matchid");
        assert_eq!(
            shared.accept(
                &missing_match_id,
                received_at + Duration::from_millis(100),
                Some(owner())
            ),
            200
        );
        let fallback = shared
            .minimap_recorder_snapshot_at(received_at + Duration::from_millis(120))
            .expect("fresh live GSI with an existing epoch provides the fallback snapshot");
        assert_eq!(fallback.session_epoch, snapshot.session_epoch);
        assert_eq!(fallback.match_hash, None);
        assert_eq!(fallback.game_clock_seconds, Some(321));

        let mut unknown = missing_match_id;
        unknown["hero"].as_object_mut().unwrap().remove("xpos");
        unknown["hero"].as_object_mut().unwrap().remove("ypos");
        unknown["hero"].as_object_mut().unwrap().remove("alive");
        unknown["map"].as_object_mut().unwrap().remove("paused");
        assert_eq!(
            shared.accept(
                &unknown,
                received_at + Duration::from_millis(200),
                Some(owner())
            ),
            200
        );
        let unknown_snapshot = shared
            .minimap_recorder_snapshot_at(received_at + Duration::from_millis(220))
            .expect("fresh live payload still admits a recorder snapshot");
        assert_eq!(unknown_snapshot.own_hero_x, None);
        assert_eq!(unknown_snapshot.own_hero_y, None);
        assert_eq!(unknown_snapshot.own_hero_alive, None);
        assert_eq!(unknown_snapshot.map_paused, None);
        assert!(shared
            .minimap_recorder_snapshot_at(received_at + Duration::from_millis(2_301))
            .is_none());
    }

    fn with_minimap(mut body: Value, clock: i64, heroes: &[(&str, i64, i64, i64)]) -> Value {
        body["map"]["clock_time"] = json!(clock);
        let mut block = serde_json::Map::new();
        for (index, (name, team, x, y)) in heroes.iter().enumerate() {
            block.insert(
                format!("o{index}"),
                json!({"unitname": format!("npc_dota_hero_{name}"), "team": team, "xpos": x, "ypos": y,
                       "name": "never read", "image": "minimap_hero", "yaw": 3, "visionrange": 1800}),
            );
        }
        body["minimap"] = Value::Object(block);
        body
    }

    #[test]
    fn last_seen_marks_follow_fresh_verified_live_payloads_and_clear_on_every_exit() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let live = in_game(&token); // own team radiant
        let at = Instant::now();
        let five = [
            ("axe", 3, 1000, -2000),
            ("bane", 3, 1100, -2000),
            ("lion", 3, 1200, -2000),
            ("pudge", 3, 1300, -2000),
            ("sven", 3, 1400, -2000),
        ];
        assert_eq!(
            shared.accept(&with_minimap(live.clone(), 100, &five), at, Some(owner())),
            200
        );
        let seen = |shared: &mut Shared, enabled: bool, now: Instant| {
            shared.last_seen_read_model_at(enabled, now)
        };
        let all_visible = seen(&mut shared, true, at + Duration::from_millis(50));
        assert_eq!(all_visible["availability"], "fresh");
        assert!(all_visible["marks"].as_array().unwrap().is_empty());

        let t1 = at + Duration::from_millis(1000);
        shared.accept(
            &with_minimap(live.clone(), 104, &[("axe", 3, 1010, -2010)]),
            t1,
            Some(owner()),
        );
        let model = seen(&mut shared, true, t1 + Duration::from_millis(10));
        assert_eq!(model["game_clock_s"], 104);
        let marks = model["marks"].as_array().unwrap();
        assert_eq!(marks.len(), 4, "four enemies are not visible, axe is");
        assert!(marks.iter().all(|m| m["age_s"] == 4 && m["fade"] == 0));
        assert!(!marks.iter().any(|m| m["unitname"] == "npc_dota_hero_axe"));
        let text = model.to_string();
        for forbidden in [
            "never read",
            "minimap_hero",
            "yaw",
            "visionrange",
            "xpos",
            "auth",
        ] {
            assert!(
                !text.contains(forbidden),
                "{forbidden} leaked into the read model"
            );
        }

        // A payload older than the freshness limit hides every mark; the setting off clears them.
        let stale = seen(
            &mut shared,
            true,
            t1 + Duration::from_millis(FRESH_MAX_AGE_MS + 1),
        );
        assert_eq!(stale["availability"], "stale_source");
        assert!(stale["marks"].as_array().unwrap().is_empty());
        let off = seen(&mut shared, false, t1 + Duration::from_millis(20));
        assert_eq!(off["availability"], "setting_off");
        assert!(off["marks"].as_array().unwrap().is_empty());
        shared.accept(
            &with_minimap(live.clone(), 106, &five),
            t1 + Duration::from_millis(500),
            Some(owner()),
        );
        shared.accept(
            &with_minimap(live.clone(), 108, &[]),
            t1 + Duration::from_millis(900),
            Some(owner()),
        );
        let still_off = seen(&mut shared, false, t1 + Duration::from_millis(950));
        assert!(
            still_off["marks"].as_array().unwrap().is_empty(),
            "nothing recorded while off"
        );
        let on = seen(&mut shared, true, t1 + Duration::from_millis(960));
        assert!(
            on["marks"].as_array().unwrap().is_empty(),
            "turning on starts from nothing"
        );

        // An unverified owner never contributes, and a menu payload clears.
        shared.accept(
            &with_minimap(live.clone(), 110, &five),
            t1 + Duration::from_millis(1000),
            Some(owner()),
        );
        shared.accept(
            &with_minimap(live.clone(), 112, &[]),
            t1 + Duration::from_millis(1100),
            Some(owner()),
        );
        assert_eq!(
            seen(&mut shared, true, t1 + Duration::from_millis(1110))["marks"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        shared.accept(
            &menu(&token),
            t1 + Duration::from_millis(1200),
            Some(owner()),
        );
        let after_menu = seen(&mut shared, true, t1 + Duration::from_millis(1210));
        assert!(after_menu["marks"].as_array().unwrap().is_empty());
        assert_eq!(after_menu["availability"], "not_in_progress");

        // Session end clears as well.
        shared.accept(
            &with_minimap(live.clone(), 120, &five),
            t1 + Duration::from_millis(1300),
            Some(owner()),
        );
        shared.accept(
            &with_minimap(live.clone(), 122, &[]),
            t1 + Duration::from_millis(1400),
            Some(owner()),
        );
        assert!(shared.end_live_session());
        assert!(
            seen(&mut shared, true, t1 + Duration::from_millis(1410))["marks"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    fn live_shared_with_last_seen_marks() -> (Shared, Instant, u64) {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let live = in_game(&token);
        let arrival = Instant::now();
        let five = [
            ("axe", 3, 1000, -2000),
            ("bane", 3, 1100, -2000),
            ("lion", 3, 1200, -2000),
            ("pudge", 3, 1300, -2000),
            ("sven", 3, 1400, -2000),
        ];
        assert_eq!(
            shared.accept(
                &with_minimap(live.clone(), 100, &five),
                arrival,
                Some(owner())
            ),
            200
        );
        let marked_at = arrival + Duration::from_millis(100);
        assert_eq!(
            shared.accept(&with_minimap(live, 102, &[]), marked_at, Some(owner())),
            200
        );
        let epoch = shared
            .epoch
            .expect("verified live GSI establishes an epoch");
        assert_eq!(shared.last_seen.view(true).marks.len(), 5);
        (shared, marked_at, epoch)
    }

    #[test]
    fn observed_current_dead_enemy_removes_its_last_seen_mark() {
        let (mut shared, marked_at, epoch) = live_shared_with_last_seen_marks();
        shared.mark_dead_topbar_heroes_at(
            &["npc_dota_hero_bane".to_owned()],
            crate::hero_stats::counters::Side::Radiant,
            epoch,
            marked_at + Duration::from_millis(50),
        );
        let after = shared.last_seen.view(true).marks;
        assert_eq!(after.len(), 4);
        assert!(!after
            .iter()
            .any(|mark| mark.unitname == "npc_dota_hero_bane"));
    }

    #[test]
    fn unknown_or_stale_topbar_life_state_keeps_last_seen_marks() {
        let (mut shared, marked_at, epoch) = live_shared_with_last_seen_marks();
        shared.mark_dead_topbar_heroes_at(
            &[],
            crate::hero_stats::counters::Side::Radiant,
            epoch,
            marked_at + Duration::from_millis(50),
        );
        assert_eq!(shared.last_seen.view(true).marks.len(), 5);

        shared.mark_dead_topbar_heroes_at(
            &["npc_dota_hero_bane".to_owned()],
            crate::hero_stats::counters::Side::Radiant,
            epoch,
            marked_at + Duration::from_millis(FRESH_MAX_AGE_MS + 1),
        );
        assert_eq!(shared.last_seen.view(true).marks.len(), 5);
    }

    #[test]
    fn topbar_setting_off_keeps_existing_last_seen_marks_untouched() {
        let (mut shared, marked_at, epoch) = live_shared_with_last_seen_marks();
        shared.set_topbar_reader_enabled(false);
        shared.mark_dead_topbar_heroes_at(
            &["npc_dota_hero_bane".to_owned()],
            crate::hero_stats::counters::Side::Radiant,
            epoch,
            marked_at + Duration::from_millis(50),
        );
        assert_eq!(shared.last_seen.view(true).marks.len(), 5);
    }

    #[test]
    fn topbar_dead_mark_from_wrong_live_team_is_ignored() {
        let (mut shared, marked_at, epoch) = live_shared_with_last_seen_marks();
        shared.mark_dead_topbar_heroes_at(
            &["npc_dota_hero_bane".to_owned()],
            crate::hero_stats::counters::Side::Dire,
            epoch,
            marked_at + Duration::from_millis(50),
        );
        assert_eq!(shared.last_seen.view(true).marks.len(), 5);
    }

    #[test]
    fn last_seen_ignores_a_payload_whose_owner_is_not_verified() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let live = in_game(&token);
        let at = Instant::now();
        let five = [
            ("axe", 3, 1000, -2000),
            ("bane", 3, 1100, -2000),
            ("lion", 3, 1200, -2000),
            ("pudge", 3, 1300, -2000),
            ("sven", 3, 1400, -2000),
        ];
        shared.accept(&with_minimap(live.clone(), 100, &five), at, None);
        shared.accept(
            &with_minimap(live.clone(), 102, &[]),
            at + Duration::from_millis(100),
            None,
        );
        let model = shared.last_seen_read_model_at(true, at + Duration::from_millis(120));
        assert!(model["marks"].as_array().unwrap().is_empty());
        assert_ne!(model["availability"], "fresh");
    }

    #[test]
    fn startup_loads_the_persisted_topbar_reader_setting() {
        let dir = temp_dir("topbar-setting-startup");
        let mut settings = default_settings();
        settings["topbar_reader_enabled"] = json!(false);
        write_json_atomic(&settings_path(&dir), &settings).unwrap();

        let shared = Shared::new(dir.clone());
        assert!(!shared.topbar_reader_enabled);
        drop(shared);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn menu_payload_is_admitted_as_not_playing() {
        let mut s = shared_with_token();
        let tok = s.token.clone().unwrap();
        assert_eq!(s.accept(&menu(&tok), Instant::now(), None), 200);
        assert_eq!(s.snapshot()["availability"], "unknown");
        assert!(s.last_age_ms().is_some());
    }

    #[test]
    fn gsi_blocks_audition_from_selection_through_postgame_even_without_a_session_epoch() {
        let mut s = shared_with_token();
        let token = s.token.clone().unwrap();
        let (tx, _rx) = crate::audio::lanes::lanes(
            std::thread::current(),
            Arc::new(crate::audio::lanes::EngineShared::new()),
        );
        s.attach_engine(tx.clone());
        assert!(!tx.audition_match_active());
        for game_state in [
            "DOTA_GAMERULES_STATE_HERO_SELECTION",
            "DOTA_GAMERULES_STATE_STRATEGY_TIME",
            "DOTA_GAMERULES_STATE_PRE_GAME",
            "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
            "DOTA_GAMERULES_STATE_POST_GAME",
        ] {
            let mut body = in_game(&token);
            body["map"]["game_state"] = json!(game_state);
            assert_eq!(s.accept(&body, Instant::now(), None), 200);
            assert!(tx.audition_match_active(), "{game_state}");
            assert_eq!(s.epoch, None, "phase can be known before session ownership");
        }
        assert_eq!(s.phase, Some(Phase::PostGame));
        assert_eq!(s.accept(&menu(&token), Instant::now(), None), 200);
        assert!(!tx.audition_match_active());

        let mut postgame = in_game(&token);
        postgame["map"]["game_state"] = json!("DOTA_GAMERULES_STATE_POST_GAME");
        assert_eq!(s.accept(&postgame, Instant::now(), None), 200);
        assert_eq!(s.phase, Some(Phase::PostGame));
        assert!(
            tx.audition_match_active(),
            "postgame alone blocks admission"
        );
    }

    #[test]
    fn rate_limit_drops_beyond_50_per_second() {
        let mut s = shared_with_token();
        let tok = s.token.clone().unwrap();
        let body = menu(&tok);
        let codes: Vec<u16> = (0..55)
            .map(|_| s.accept(&body, Instant::now(), None))
            .collect();
        assert_eq!(codes.iter().filter(|c| **c == 429).count(), 5);
    }

    #[test]
    fn authenticated_foreign_provider_never_renews_freshness_or_sequence() {
        let mut s = shared_with_token();
        let tok = s.token.clone().unwrap();
        let mut body = in_game(&tok);
        body["provider"]["appid"] = json!(730);
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert!(s.last_admitted.is_none());
        assert_eq!(s.sequence, 0);
        assert!(s.epoch.is_none() && s.ownership.is_none());
        // A valid payload afterwards takes the first sequence number.
        assert_eq!(s.accept(&in_game(&tok), Instant::now(), Some(owner())), 200);
        assert_eq!(s.snapshot()["source"]["sequence"], 1);
    }

    #[test]
    fn own_values_need_verified_ownership() {
        let mut s = shared_with_token();
        let tok = s.token.clone().unwrap();
        let body = in_game(&tok);
        // Platform identity unreadable: never verified, no values, no session.
        assert_eq!(s.accept(&body, Instant::now(), None), 200);
        assert_eq!(s.ownership, Some(Ownership::Unverified));
        assert_eq!(s.ownership_reason, Some("OWNER_UNVERIFIED"));
        assert!(s.snapshot()["own"].is_null() && s.epoch.is_none());
        // A different signed-in account: mismatch, still no values.
        assert_eq!(s.accept(&body, Instant::now(), Some(owner() + 1)), 200);
        assert_eq!(s.ownership, Some(Ownership::Mismatch));
        assert!(s.snapshot()["own"].is_null() && s.epoch.is_none());
        // Matching identity: values and a session appear.
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert_eq!(s.ownership, Some(Ownership::Verified));
        let snap = s.snapshot();
        assert_eq!(snap["availability"], "fresh");
        assert_eq!(snap["own"]["fields"]["hp"]["value"], 850);
        assert_eq!(snap["session_epoch"], 1);
    }

    #[test]
    fn current_own_account_id_returns_only_fresh_verified_32_bit_identity() {
        let runtime = Runtime::new(temp_dir("own-account-id"));
        let arrival = Instant::now();
        {
            let mut shared = lock(&runtime.shared);
            let token = shared.token.clone().unwrap();
            assert_eq!(shared.accept(&in_game(&token), arrival, Some(owner())), 200);
            assert_eq!(shared.current_own_account_id_at(arrival), Some(ACCOUNT));
        }
        let account_id = runtime.current_own_account_id().unwrap();
        assert_eq!(account_id, ACCOUNT);
        assert_ne!(u64::from(account_id), owner());
        assert_eq!(
            lock(&runtime.shared)
                .current_own_account_id_at(arrival + Duration::from_millis(FRESH_MAX_AGE_MS + 1)),
            None,
            "stale admitted data cannot supply an account ID"
        );

        let mut unverified = shared_with_token();
        let token = unverified.token.clone().unwrap();
        assert_eq!(unverified.accept(&in_game(&token), arrival, None), 200);
        assert_eq!(unverified.current_own_account_id_at(arrival), None);

        let mut mismatched = shared_with_token();
        let token = mismatched.token.clone().unwrap();
        assert_eq!(
            mismatched.accept(&in_game(&token), arrival, Some(owner() + 1)),
            200
        );
        assert_eq!(mismatched.current_own_account_id_at(arrival), None);
    }

    #[test]
    fn draft_column_accessor_returns_only_exact_fresh_verified_draft_fields() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        for (game_state, expected) in [
            (
                "DOTA_GAMERULES_STATE_HERO_SELECTION",
                Some(crate::hero_stats::DraftPhase::HeroSelection),
            ),
            (
                "DOTA_GAMERULES_STATE_STRATEGY_TIME",
                Some(crate::hero_stats::DraftPhase::StrategyTime),
            ),
            ("DOTA_GAMERULES_STATE_TEAM_SHOWCASE", None),
        ] {
            let arrival = Instant::now();
            let mut body = in_game(&token);
            body["map"]["game_state"] = json!(game_state);
            body["player"]["team_name"] = json!("dire");
            assert_eq!(shared.accept(&body, arrival, Some(owner())), 200);
            let observation =
                shared.draft_column_observation_at(arrival + Duration::from_millis(250));
            assert_eq!(observation.phase, expected, "{game_state}");
            assert!(observation.admitted_session);
            assert!(observation.ownership_verified);
            assert_eq!(observation.session_epoch, Some(1));
            assert_eq!(observation.age_ms, Some(250));
            assert_eq!(
                observation.own_hero_key,
                expected.map(|_| "npc_dota_hero_axe".to_owned())
            );
            assert_eq!(
                observation.own_side,
                expected.map(|_| crate::hero_stats::counters::Side::Dire)
            );
        }

        let mut unverified = shared_with_token();
        let token = unverified.token.clone().unwrap();
        let mut body = in_game(&token);
        body["map"]["game_state"] = json!("DOTA_GAMERULES_STATE_HERO_SELECTION");
        let arrival = Instant::now();
        assert_eq!(unverified.accept(&body, arrival, None), 200);
        let observation = unverified.draft_column_observation_at(arrival);
        assert!(observation.admitted_session);
        assert!(!observation.ownership_verified);
        assert_eq!(observation.session_epoch, None);
        assert_eq!(observation.own_hero_key, None);
        assert_eq!(
            observation.own_side, None,
            "no own side without verified ownership"
        );
    }

    /// Regression for the 2026-11-22 live test on a050ae8: the own snapshot carries no
    /// `source.age_ms` during the draft, so a gate on that age never opened Draft Bar capture.
    /// Uses the redacted M0 hero-selection capture; evidence class is synthetic replay.
    #[test]
    fn captured_hero_selection_payload_opens_the_draft_bar_gate() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let text = include_str!(
            "../../../../crates/kohbor-gsi/tests/captured/hero-selection-no-pick.json"
        )
        .replace("<TOKEN>", &token)
        .replace("<STEAMID>", &owner().to_string())
        .replace("<MATCHID>", "8000000001");
        let body: Value = serde_json::from_str(&text).unwrap();
        let arrival = Instant::now();
        assert_eq!(shared.accept(&body, arrival, Some(owner())), 200);
        let now = arrival + Duration::from_millis(250);

        // The own snapshot hides the age in draft; this is the shape the capture host saw.
        assert!(shared.snapshot()["source"]["age_ms"].is_null());
        let view = shared.capture_gsi_snapshot_at(now);
        assert_eq!(view.age_ms, None);
        assert_eq!(view.game_phase, Some(crate::capture_host::GamePhase::Draft));
        assert!(view.draft_bar_allowed);
        assert_eq!(view.draft_age_ms, Some(250));
        assert_eq!(crate::capture_host::draft_epoch(&view), Some(1));
        assert_eq!(view.draft_screen, Some("hero_selection"));

        // TEAM_SHOWCASE keeps the Draft Bar gate open (UI-012 strip) but is not an exact draft
        // screen, so its frames are never scored (owner 2026-12-11).
        let mut showcase = body.clone();
        showcase["map"]["game_state"] = json!("DOTA_GAMERULES_STATE_TEAM_SHOWCASE");
        assert_eq!(shared.accept(&showcase, arrival, Some(owner())), 200);
        let view = shared.capture_gsi_snapshot_at(now);
        assert!(view.draft_bar_allowed);
        assert_eq!(crate::capture_host::draft_epoch(&view), Some(1));
        assert_eq!(view.draft_screen, None);
        let mut strategy = body.clone();
        strategy["map"]["game_state"] = json!("DOTA_GAMERULES_STATE_STRATEGY_TIME");
        assert_eq!(shared.accept(&strategy, arrival, Some(owner())), 200);
        assert_eq!(
            shared.capture_gsi_snapshot_at(now).draft_screen,
            Some("strategy_time")
        );

        // Stale intake still closes the gate.
        let stale = shared.capture_gsi_snapshot_at(now + Duration::from_millis(FRESH_MAX_AGE_MS));
        assert_eq!(crate::capture_host::draft_epoch(&stale), None);

        // Pre-game is not a Draft Bar screen: no draft age, no draft epoch.
        let mut pregame = body.clone();
        pregame["map"]["game_state"] = json!("DOTA_GAMERULES_STATE_PRE_GAME");
        assert_eq!(shared.accept(&pregame, arrival, Some(owner())), 200);
        let view = shared.capture_gsi_snapshot_at(now);
        assert_eq!(view.draft_age_ms, None);
        assert_eq!(crate::capture_host::draft_epoch(&view), None);
    }

    #[test]
    fn verified_intake_projects_own_items_and_abilities_into_snapshot() {
        let mut shared = shared_with_token();
        let token = shared.token.clone().unwrap();
        let mut body = in_game(&token);
        body["items"] = json!({
            "slot0": {"name": "item_blink", "can_cast": true, "cooldown": 0.25,
                      "passive": false, "charges": 0},
            "slot6": {"name": "empty"}
        });
        body["abilities"] = json!({
            "ability0": {"name": "axe_berserkers_call", "level": 4, "can_cast": true,
                          "passive": false, "ability_active": true, "cooldown": 1.2,
                          "ultimate": false}
        });

        assert_eq!(shared.accept(&body, Instant::now(), Some(owner())), 200);
        let snapshot = shared.snapshot();
        assert_eq!(
            snapshot["own"]["fields"]["items"]["value"][0]["name"],
            "item_blink"
        );
        assert_eq!(
            snapshot["own"]["fields"]["items"]["value"][1]["name"],
            Value::Null
        );
        assert_eq!(
            snapshot["own"]["fields"]["abilities"]["value"][0]["active"],
            true
        );
        assert_eq!(
            snapshot["own"]["fields"]["abilities"]["value"][0]["cooldown"],
            2
        );
    }

    #[test]
    fn changed_hero_within_session_is_mismatched_and_withdrawn() {
        let mut s = shared_with_token();
        let tok = s.token.clone().unwrap();
        let mut body = in_game(&tok);
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert_eq!(s.ownership, Some(Ownership::Verified));
        let epoch = s.epoch;
        assert_eq!(s.snapshot()["own"]["fields"]["hp"]["value"], 850);

        body["hero"]["name"] = json!("npc_dota_hero_lina");
        body["hero"]["health"] = json!(111);
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert_eq!(
            s.ownership,
            Some(Ownership::Mismatch),
            "a hero change within the same session must mismatch ownership"
        );
        assert_eq!(
            s.epoch, epoch,
            "a hero mismatch must not create a session boundary"
        );
        assert!(
            s.snapshot()["own"].is_null(),
            "mismatched hero values must be withdrawn"
        );
    }

    #[test]
    fn returning_to_menu_releases_verified_ownership() {
        let mut s = shared_with_token();
        let tok = s.token.clone().unwrap();
        assert_eq!(s.accept(&in_game(&tok), Instant::now(), Some(owner())), 200);
        assert_eq!(s.ownership, Some(Ownership::Verified));
        assert_eq!(s.accept(&menu(&tok), Instant::now(), Some(owner())), 200);
        assert!(
            s.ownership.is_none(),
            "menu must release ownership to unknown"
        );
        assert!(
            s.ownership_reason.is_none(),
            "menu must clear the prior ownership reason"
        );
        assert!(
            s.snapshot()["own"].is_null(),
            "menu must withdraw own values"
        );
    }

    #[test]
    fn corrupt_runtime_state_never_reuses_an_epoch() {
        let dir = temp_dir("corrupt");
        fs::write(runtime_path(&dir), b"{ not json").unwrap();
        let before = unix_seconds();
        let mut s = Shared::new(dir);
        let tok = s
            .token
            .clone()
            .expect("DPAPI available on the test machine");
        assert_eq!(s.accept(&in_game(&tok), Instant::now(), Some(owner())), 200);
        assert!(
            s.epoch.unwrap() > before,
            "epoch jumps past wall-clock seconds"
        );
        // A missing file is a fresh installation and starts at 1.
        let mut fresh = Shared::new(temp_dir("fresh"));
        let tok = fresh.token.clone().unwrap();
        fresh.accept(&in_game(&tok), Instant::now(), Some(owner()));
        assert_eq!(fresh.epoch, Some(1));
    }

    fn first_data_on_disk(dir: &Path) -> Value {
        read_json(&runtime_path(dir)).unwrap()["first_data_config_sha256"].clone()
    }

    /// A set-up runtime, its data and game directories and the token Dota 2 would send.
    fn set_up(tag: &str) -> (Arc<Runtime>, PathBuf, PathBuf, String) {
        let rt = Runtime::new(temp_dir(&format!("{tag}-data")));
        let game = temp_dir(&format!("{tag}-game"));
        assert_eq!(rt.install_config(&game, false, |_| Some(3005)), Ok(3005));
        let (dir, token) = {
            let shared = lock(&rt.shared);
            (shared.data_dir.clone(), shared.token.clone().unwrap())
        };
        (rt, dir, game, token)
    }

    #[test]
    fn first_data_is_stored_once_and_survives_restart() {
        let (rt, dir, _game, token) = set_up("first-once");
        assert!(!lock(&rt.shared).first_data_seen());
        assert_eq!(
            lock(&rt.shared).accept(&menu(&token), Instant::now(), Some(owner())),
            200
        );
        assert!(lock(&rt.shared).first_data_seen());
        let stored = first_data_on_disk(&dir);
        assert_eq!(stored, load_settings(&dir)["gsi"]["config_sha256"]);

        // Later payloads do not write it again.
        fs::remove_file(runtime_path(&dir)).unwrap();
        for _ in 0..3 {
            lock(&rt.shared).accept(&menu(&token), Instant::now(), Some(owner()));
        }
        assert!(!runtime_path(&dir).exists());
        lock(&rt.shared).persist_runtime();
        drop(rt);
        assert!(Runtime::new(dir).shared.lock().unwrap().first_data_seen());
    }

    #[test]
    fn first_data_clears_when_a_deleted_file_is_written_again() {
        let (rt, dir, game, token) = set_up("first-clear");
        lock(&rt.shared).accept(&menu(&token), Instant::now(), Some(owner()));
        let target = owned_config_path(&game);
        let before = fs::read(&target).unwrap();

        // Writing over the same bytes keeps the answer.
        assert_eq!(rt.install_config(&game, false, |_| Some(3005)), Ok(3005));
        assert!(lock(&rt.shared).first_data_seen());

        fs::remove_file(&target).unwrap();
        assert_eq!(rt.install_config(&game, false, |_| Some(3005)), Ok(3005));
        assert_eq!(fs::read(&target).unwrap(), before);
        assert!(!lock(&rt.shared).first_data_seen());
        assert_eq!(first_data_on_disk(&dir), Value::Null);
    }

    #[test]
    fn first_data_ignores_rejected_payloads() {
        let (rt, _dir, _game, token) = set_up("first-rejected");
        let now = Instant::now();
        let mut shared = lock(&rt.shared);
        assert_eq!(shared.auth_rejected_age_ms_at(now), None);
        assert_eq!(shared.accept(&menu("wrong"), now, Some(owner())), 401);
        assert_eq!(
            shared.auth_rejected_age_ms_at(now + Duration::from_secs(2)),
            Some(2_000)
        );
        let foreign = json!({"provider": {"appid": 1}, "auth": {"token": token}});
        assert_eq!(shared.accept(&foreign, now, Some(owner())), 200);
        assert!(!shared.first_data_seen());
    }

    #[test]
    fn old_runtime_state_loads_without_first_data() {
        let (rt, dir, _game, token) = set_up("first-old");
        lock(&rt.shared).accept(&in_game(&token), Instant::now(), Some(owner()));
        let mut old = read_json(&runtime_path(&dir)).unwrap();
        old.as_object_mut()
            .unwrap()
            .remove("first_data_config_sha256");
        write_json_atomic(&runtime_path(&dir), &old).unwrap();
        drop(rt);

        let mut restarted = Shared::new(dir);
        assert!(!restarted.first_data_seen());
        restarted.accept(&in_game(&token), Instant::now(), Some(owner()));
        assert_eq!(restarted.epoch, Some(1), "the session counter is kept");
        assert!(restarted.first_data_seen());
    }

    fn fake_library(root: &Path, installdir: &str) -> PathBuf {
        let lib = root.join("SteamLib");
        fs::create_dir_all(lib.join("steamapps/common/dota 2 beta/game/dota/cfg")).unwrap();
        fs::write(
            lib.join("steamapps/appmanifest_570.acf"),
            format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"570\"\n\t\"installdir\"\t\t\"{installdir}\"\n}}\n"),
        )
        .unwrap();
        lib
    }

    #[test]
    fn one_library_spelled_two_ways_is_one_game() {
        let root = temp_dir("locate");
        let lib = fake_library(&root, "dota 2 beta");
        // The registry spells the library in lower case with forward slashes; the
        // library list spells it with its real case.
        let other_spelling = PathBuf::from(lib.to_string_lossy().to_lowercase().replace('\\', "/"));
        let game = find_game([other_spelling, lib.clone()]).expect("exactly one game");
        assert!(game.join("game/dota/cfg").is_dir());
        assert_eq!(find_game([root.join("missing")]), Err("GSI_GAME_NOT_FOUND"));
        assert_eq!(
            find_game([PathBuf::from("relative/lib")]),
            Err("GSI_GAME_NOT_FOUND")
        );
    }

    #[test]
    fn manifest_installdir_cannot_leave_the_library() {
        let root = temp_dir("traverse");
        // A real game folder exists outside steamapps/common; the manifest points at it.
        fs::create_dir_all(root.join("SteamLib/steamapps/elsewhere/game/dota/cfg")).unwrap();
        let lib = fake_library(&root, "..\\\\elsewhere");
        assert_eq!(find_game([lib]), Err("GSI_GAME_NOT_FOUND"));
        assert!(single_component("dota 2 beta"));
        for bad in ["", "..", "a/b", "a\\b", "C:\\x", "\\x"] {
            assert!(!single_component(bad), "{bad:?}");
        }
    }

    fn token_in(cfg_text: &str) -> String {
        cfg_text
            .lines()
            .find_map(|l| l.trim().strip_prefix("\"token\""))
            .map(|r| r.trim().trim_matches('"').to_owned())
            .expect("token line")
    }

    #[test]
    fn previously_owned_config_with_old_blocks_is_rewritten_by_normal_setup() {
        let rt = Runtime::new(temp_dir("setup-outdated-config-data"));
        let game = temp_dir("setup-outdated-config-game");
        let gdir = gsi_dir(&game);
        fs::create_dir_all(&gdir).unwrap();
        let target = gdir.join(owned_config_name());
        let (data_dir, token) = {
            let shared = lock(&rt.shared);
            (shared.data_dir.clone(), shared.token.clone().unwrap())
        };
        let old_blocks = ["provider", "map", "player", "hero", "abilities", "items"];
        let old_config = GsiConfig {
            display_name: "Kohbor",
            slug: SLUG,
            port: 3005,
            token: &token,
            data_blocks: &old_blocks,
        }
        .render()
        .unwrap();
        fs::write(&target, &old_config).unwrap();
        let mut settings = default_settings();
        settings["revision"] = json!(41);
        settings["gsi"] = json!({
            "game_dir": game.to_string_lossy(),
            "port": 3005,
            "config_sha256": sha256_hex(old_config.as_bytes()),
            "token_ref": "dpapi:gsi-token"
        });
        write_json_atomic(&settings_path(&data_dir), &settings).unwrap();

        let port = rt.install_config(&game, false, |claimed| {
            assert!(claimed.is_empty());
            Some(3005)
        });
        assert_eq!(port, Ok(3005));
        let rewritten = fs::read_to_string(&target).unwrap();
        assert_ne!(rewritten, old_config);
        for block in DATA_BLOCKS {
            assert!(rewritten.contains(&format!("\"{block}\" \"1\"")));
        }
        assert!(!rewritten.contains("\"allplayers\""));
        assert_eq!(
            token_in(&rewritten),
            token,
            "an owned version update keeps the token"
        );
        let updated = load_settings(&data_dir);
        assert_eq!(
            updated["gsi"]["config_sha256"],
            sha256_hex(rewritten.as_bytes())
        );
    }

    #[test]
    fn edited_owned_config_is_kept_until_explicit_replace_which_rotates_the_token() {
        let rt = Runtime::new(temp_dir("setup-data"));
        let game = temp_dir("setup-game");
        let gdir = gsi_dir(&game);
        fs::create_dir_all(&gdir).unwrap();
        fs::write(
            gdir.join("gamestate_integration_other.cfg"),
            "\"Other\"\n{\n  \"uri\" \"http://127.0.0.1:3000/\"\n}\n",
        )
        .unwrap();
        // A leftover temporary file of our own must not claim our port.
        fs::write(
            gdir.join("gamestate_integration_kohbor.cfg.tmp"),
            "\"x\"\n{\n  \"uri\" \"http://127.0.0.1:3005/\"\n}\n",
        )
        .unwrap();
        let target = gdir.join(owned_config_name());
        let pick = |claimed: &[u16]| {
            assert_eq!(claimed, [3000]);
            Some(3005)
        };

        assert_eq!(rt.install_config(&game, false, pick), Ok(3005));
        let first = fs::read_to_string(&target).unwrap();
        assert!(first.contains("http://127.0.0.1:3005/"));
        let first_token = token_in(&first);
        assert_eq!(
            lock(&rt.shared).token.as_deref(),
            Some(first_token.as_str())
        );
        // Unchanged file: a rewrite is allowed and keeps the token.
        assert_eq!(rt.install_config(&game, false, pick), Ok(3005));
        assert_eq!(token_in(&fs::read_to_string(&target).unwrap()), first_token);

        // Edited outside the app: refused, byte-for-byte untouched, port never picked.
        let edited = first.replace("3005", "3009");
        fs::write(&target, &edited).unwrap();
        let never = |_: &[u16]| -> Option<u16> { panic!("port must not be picked on conflict") };
        assert_eq!(
            rt.install_config(&game, false, never),
            Err("GSI_CONFIG_CONFLICT")
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), edited);

        // Explicit replace: owned file rewritten with a new token.
        assert_eq!(rt.install_config(&game, true, pick), Ok(3005));
        let replaced = fs::read_to_string(&target).unwrap();
        let rotated = token_in(&replaced);
        assert_ne!(rotated, first_token);
        assert_eq!(lock(&rt.shared).token.as_deref(), Some(rotated.as_str()));
        let data_dir = lock(&rt.shared).data_dir.clone();
        assert_eq!(token_from(&data_dir).as_deref(), Some(rotated.as_str()));
        let settings = load_settings(&data_dir);
        assert_eq!(
            settings["gsi"]["config_sha256"],
            sha256_hex(replaced.as_bytes())
        );
        assert_eq!(settings["gsi"]["port"], 3005);
        assert!(!serde_json::to_string(&settings).unwrap().contains(&rotated));
        // The other application's file is untouched.
        assert!(
            fs::read_to_string(gdir.join("gamestate_integration_other.cfg"))
                .unwrap()
                .contains("3000")
        );
    }

    #[test]
    fn a_game_root_redirects_setup_below_it_and_never_touches_a_located_install() {
        let data_dir = temp_dir("root-data");
        // Stand-in for the located install: a Kohbor-owned file this fresh data dir never
        // recorded. Setup against it conflicts (the old failure) and leaves it byte for byte.
        let located = temp_dir("root-located");
        let located_gdir = gsi_dir(&located);
        fs::create_dir_all(&located_gdir).unwrap();
        let located_file = located_gdir.join(owned_config_name());
        let located_bytes = "\"Kohbor\"
{
  \"uri\" \"http://127.0.0.1:3001/\"
}
";
        fs::write(&located_file, located_bytes).unwrap();
        let rt = Runtime::new(data_dir.clone());
        assert_eq!(rt.game_root(), None, "no root unless the caller sets one");
        assert_eq!(
            rt.install_config(&located, false, |_| Some(3005)),
            Err("GSI_CONFIG_CONFLICT")
        );

        let root = data_dir.join("isolated-cfg");
        rt.set_game_root(root.clone());
        assert_eq!(rt.game_root(), Some(root.clone()));
        let never =
            || -> Result<PathBuf, &'static str> { panic!("the located install must not be used") };
        rt.setup_using(never, false)
            .expect("setup below the root needs no install");
        let written = gsi_dir(&root).join(owned_config_name());
        assert!(written.is_file());
        assert!(written.starts_with(&data_dir));
        assert_eq!(fs::read_to_string(&located_file).unwrap(), located_bytes);
        assert_eq!(fs::read_dir(&located_gdir).unwrap().count(), 1);
        let settings = load_settings(&data_dir);
        assert!(settings["gsi"]["game_dir"]
            .as_str()
            .unwrap()
            .contains("isolated-cfg"));
        assert_eq!(lock(&rt.shared).state, IntakeState::Listening);
    }

    #[test]
    fn start_with_a_game_root_installs_and_listens_and_without_one_installs_nothing() {
        let data_dir = temp_dir("root-start");
        let rt = Runtime::new(data_dir.clone());
        let never =
            || -> Result<PathBuf, &'static str> { panic!("the located install must not be used") };
        // No root, nothing persisted: nothing is written and nothing listens (and the locator,
        // which would read the real install, is never asked).
        rt.start_using(never);
        assert!(lock(&rt.shared).port.is_none());
        assert!(!data_dir.join("isolated-cfg").exists());
        // With a root the first setup runs at start.
        let root = data_dir.join("isolated-cfg");
        rt.set_game_root(root.clone());
        rt.start_using(never);
        assert!(gsi_dir(&root).join(owned_config_name()).is_file());
        assert_eq!(lock(&rt.shared).state, IntakeState::Listening);
    }

    #[test]
    fn failed_setup_reports_its_reason_as_unavailable() {
        let rt = Runtime::new(temp_dir("setup-fail"));
        assert_eq!(
            rt.setup_with(|| Err("GSI_GAME_NOT_FOUND"), false),
            Err("GSI_GAME_NOT_FOUND")
        );
        let s = lock(&rt.shared);
        assert_eq!(s.state, IntakeState::Unavailable("GSI_GAME_NOT_FOUND"));
        assert_eq!(s.port, None);
    }

    fn http(port: u16, request: &str) -> u16 {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        line.split_whitespace().nth(1).unwrap().parse().unwrap()
    }

    fn post(body: &str, extra_headers: &str) -> String {
        format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[test]
    fn stalled_body_is_cut_off_and_later_request_is_admitted() {
        let shared = shared_with_token();
        let tok = shared.token.clone().unwrap();
        let handle: Handle = Arc::new(Mutex::new(shared));
        let server = Arc::new(bind_server("127.0.0.1:0").unwrap());
        let port = server.server_addr().to_ip().unwrap().port();
        let worker = {
            let (handle, server) = (handle.clone(), server.clone());
            std::thread::spawn(move || serve(handle, server))
        };
        let mut stalled = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stalled
            .set_read_timeout(Some(Duration::from_secs(6)))
            .unwrap();
        stalled.write_all(b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{").unwrap();
        // Give the server time to enter the partial body read before the next request.
        std::thread::sleep(Duration::from_millis(200));
        let good = post(&menu(&tok).to_string(), "");
        let (tx, rx) = std::sync::mpsc::channel();
        let client = std::thread::spawn(move || {
            let _ = tx.send(http(port, &good));
        });
        let mut response = Vec::new();
        let cutoff = stalled.read_to_end(&mut response);
        let later = rx.recv_timeout(Duration::from_secs(2));
        // Always release the stalled connection and join both threads before asserting.
        drop(stalled);
        let _ = client.join();
        server.unblock();
        worker.join().unwrap();
        assert!(
            cutoff.is_ok(),
            "stalled body must be cut off within six seconds: {cutoff:?}"
        );
        assert_eq!(
            later.ok(),
            Some(200),
            "later authenticated request must be admitted while the stalled client remains open"
        );
        assert_eq!(
            lock(&handle).sequence,
            1,
            "only the complete request advances the sequence"
        );
    }

    #[test]
    fn loopback_server_refuses_before_parsing_and_admits_only_the_token() {
        let shared = shared_with_token();
        let tok = shared.token.clone().unwrap();
        let handle: Handle = Arc::new(Mutex::new(shared));
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let port = server.server_addr().to_ip().unwrap().port();
        let worker = {
            let (handle, server) = (handle.clone(), server.clone());
            std::thread::spawn(move || serve(handle, server))
        };
        let good = menu(&tok).to_string();

        assert_eq!(
            http(
                port,
                "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
            ),
            404
        );
        assert_eq!(
            http(port, &post(&good, "").replace("POST / ", "POST /other ")),
            404
        );
        // Web content always sends Origin on a cross-origin POST: refused unread,
        // even with the right token.
        assert_eq!(
            http(port, &post(&good, "Origin: https://example.invalid\r\n")),
            403
        );
        assert_eq!(
            http(
                port,
                "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 131073\r\nConnection: close\r\n\r\n"
            ),
            413
        );
        assert_eq!(http(port, &post("{\"a\":1,\"a\":2}", "")), 400);
        assert_eq!(http(port, &post(&menu("wrong").to_string(), "")), 401);
        assert!(
            lock(&handle).last_admitted.is_none(),
            "nothing admitted so far"
        );
        assert_eq!(http(port, &post(&good, "")), 200);
        assert!(lock(&handle).last_age_ms().is_some());

        server.unblock();
        worker.join().unwrap();
    }

    #[test]
    fn idle_listener_survives_longer_than_read_timeout() {
        let shared = shared_with_token();
        let tok = shared.token.clone().unwrap();
        let handle: Handle = Arc::new(Mutex::new(shared));
        let server = Arc::new(bind_server(("127.0.0.1", 0)).unwrap());
        let addr = server.server_addr().to_ip().unwrap();
        let worker = {
            let (handle, server) = (handle.clone(), server.clone());
            std::thread::spawn(move || serve(handle, server))
        };
        std::thread::sleep(Duration::from_secs(6));
        let running_after_idle = !worker.is_finished();
        let started = Instant::now();
        let response = (|| -> io::Result<String> {
            let mut stream = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            stream.set_write_timeout(Some(Duration::from_secs(2)))?;
            stream.write_all(post(&menu(&tok).to_string(), "").as_bytes())?;
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line)?;
            Ok(line)
        })();
        let elapsed = started.elapsed();
        let running_after_request = !worker.is_finished();
        server.unblock();
        worker.join().unwrap();
        assert!(running_after_idle, "serve thread exited while idle");
        assert!(running_after_request, "serve thread exited after request");
        let line = response.expect("menu POST must receive a response within two seconds");
        assert!(
            elapsed <= Duration::from_secs(2),
            "menu POST took {elapsed:?}"
        );
        assert_eq!(line.split_whitespace().nth(1), Some("200"));
    }

    #[test]
    fn resumed_session_does_not_replace_established_hero() {
        let key = [7; 32];
        let mut previous = SessionTracker::new(key);
        assert_eq!(
            previous.observe(Some("8000000001"), owner(), || "session".into()),
            SessionChange::Started { epoch: 1 }
        );
        let persisted = previous.persisted();
        let epoch = persisted.current_session.as_ref().unwrap().epoch;
        let mut s = shared_with_token();
        s.sessions = SessionTracker::restore(key, persisted);
        let tok = s.token.clone().unwrap();
        let mut body = in_game(&tok);
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        body["map"].as_object_mut().unwrap().remove("matchid");
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert_eq!(s.ownership, Some(Ownership::Verified));
        assert_eq!(s.session_hero_id.as_deref(), Some("npc_dota_hero_axe"));

        body["map"]["matchid"] = json!("8000000001");
        body["hero"]["name"] = json!("npc_dota_hero_lina");
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert_eq!(
            s.epoch,
            Some(epoch),
            "resuming must retain the persisted epoch"
        );
        assert_eq!(s.sessions.current().unwrap().epoch, epoch);
        assert_eq!(
            s.ownership,
            Some(Ownership::Mismatch),
            "a resumed session must compare an already established hero"
        );
        assert!(
            s.snapshot()["own"].is_null(),
            "mismatched values must be withdrawn"
        );
    }

    #[test]
    fn menu_clears_hero_baseline_so_new_game_without_match_id_is_not_mismatch() {
        let mut s = shared_with_token();
        let tok = s.token.clone().unwrap();
        let mut body = in_game(&tok);
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert_eq!(s.ownership, Some(Ownership::Verified));
        assert_eq!(s.accept(&menu(&tok), Instant::now(), Some(owner())), 200);
        body["map"].as_object_mut().unwrap().remove("matchid");
        body["hero"]["name"] = json!("npc_dota_hero_lina");
        assert_eq!(s.accept(&body, Instant::now(), Some(owner())), 200);
        assert_eq!(
            s.ownership,
            Some(Ownership::Verified),
            "menu ends the previous game's hero baseline"
        );
        assert_eq!(s.snapshot()["own"]["fields"]["hp"]["value"], 850);
    }
}

#[cfg(test)]
mod settings_revision_tests {
    use crate::settings::checked_next_revision;
    use serde_json::json;

    #[test]
    fn setup_revision_accepts_integral_float_notation() {
        assert_eq!(checked_next_revision(&json!(7.0)), Ok(8));
    }

    #[test]
    fn setup_revision_stays_within_the_maximum_safe_json_integer() {
        assert_eq!(
            checked_next_revision(&json!(9_007_199_254_740_990_u64)),
            Ok(9_007_199_254_740_991_u64)
        );
        assert_eq!(
            checked_next_revision(&json!(9_007_199_254_740_991_u64)),
            Err("VERSION_UNSUPPORTED")
        );
        assert_eq!(
            checked_next_revision(&json!(9_007_199_254_740_992_u64)),
            Err("SOURCE_INVALID")
        );
    }
}

#[cfg(test)]
mod s0_6_tests {
    use super::*;
    use crate::{containment::Sample, status};

    fn fresh_runtime() -> Arc<Runtime> {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-s0-6-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).expect("create a new empty data directory");
        Runtime::new(dir)
    }

    #[test]
    fn cold_start_status_preserves_unknowns_and_matches_schema() {
        let runtime = fresh_runtime();
        runtime.start();
        let shared = lock(&runtime.shared);
        let sample = Sample {
            cpu_percent: None,
            working_set_bytes: None,
            process_count: None,
        };
        let value = status::build(
            &shared,
            &sample,
            true,
            1,
            ("not_ready", Some("MEDIA_UNMAPPED")),
        );
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../contracts/runtime-status.schema.json"
        ))
        .unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        let errors: Vec<_> = validator
            .iter_errors(&value)
            .map(|e| e.to_string())
            .collect();
        assert!(
            errors.is_empty(),
            "status schema errors: {errors:?}; {value:#}"
        );
        assert_eq!(value["intake"]["state"], "not_configured");
        assert!(value["intake"]["port"].is_null());
        assert!(value["intake"]["last_admitted_age_ms"].is_null());
        assert_eq!(value["ownership"]["state"], "unknown");
        assert_eq!(value["session"]["phase"], "none");
        assert!(value["session"]["session_epoch"].is_null());
        assert_eq!(value["events"]["detector"], "idle");
        assert!(value["events"]["last_event_age_ms"].is_null());
        assert_eq!(value["events"]["unavailable"][0]["id"], "first_blood");
        assert_eq!(value["mode"]["state"], "unverified");
        assert!(value["mode"]["value"].is_null());
        assert_eq!(value["resource"]["cpu"]["state"], "unavailable");
        assert!(value["resource"]["cpu"]["last_sample_percent"].is_null());
        assert_eq!(value["resource"]["memory"]["state"], "unavailable");
        assert!(value["resource"]["memory"]["working_set_bytes"].is_null());
        assert_eq!(shared.snapshot()["availability"], "unknown");
    }

    #[test]
    fn cold_start_without_setup_binds_no_listener() {
        // GSI-INTAKE-SPEC 2.4: the port is chosen during first setup, so an empty
        // data directory must not open any socket and must report not_configured.
        let runtime = fresh_runtime();
        runtime.start();
        assert!(
            lock(&runtime.server).is_none(),
            "cold startup opened a listener before setup"
        );
        assert!(lock(&runtime.shared).port.is_none());
    }

    #[test]
    fn startup_source_and_direct_dependencies_have_a_bounded_network_surface() {
        let manifest = include_str!("../Cargo.toml");
        let allowed = [
            "kohbor-gsi",
            "kohbor-events",
            // S3-5 (docs/design/S3-5-HOST-CRITICAL-PATH.md, P7): workspace path crates
            // with no network client; kohbor-audio-native brings wasapi, an OS audio API.
            "kohbor-audio",
            "kohbor-audio-native",
            "kohbor-pack",
            // MVP-1: workspace path crates, no network client. kohbor-capture and
            // kohbor-risk are pure; kohbor-minimap-cv is std only; kohbor-capture-native
            // uses only the `windows` DXGI APIs (read-only screen capture).
            "kohbor-capture",
            "kohbor-capture-native",
            "kohbor-minimap-cv",
            "kohbor-risk",
            // Workspace path crate, reads the user's installed game files read-only,
            // no network client; flate2: pinned compression library, no network.
            "kohbor-game-assets",
            // Game-data delivery checks (UPDATE-006/007): workspace path crate, pure (no network,
            // file system or clock; the host supplies the transport). Reviewed 2026-12-22 by the
            // lead agent (not owner-confirmed).
            "kohbor-gamedata",
            // Kohbor Lab (docs/design/KOHBOR-LAB.md): workspace path crate, pure logic
            // (serde_json, sha2); its override reader is cfg-gated out of release builds
            // and reads only a local file; no network client.
            "kohbor-lab",
            // Voice (VOICE-001..007): workspace path crate, no new external dependency.
            // Reviewed 2026-12-04 by the PM under owner delegation (not owner-confirmed):
            // the only network client is OllamaAnswer over std TcpStream, which accepts
            // only the IPv4 literal 127.0.0.1 (check_loopback in ollama.rs; names are never
            // resolved); no other file in the crate opens a socket. It spawns only
            // externally configured sidecar processes (voice/config.rs: absolute local
            // program paths, no PATH search). No cloud path (DEC-VOICE-CLOUD is open).
            "kohbor-voice",
            // Product-health measurement core (MEASURE-001..003): workspace path crate, pure (no
            // network, file system or clock; serde, serde_json, getrandom). The host sends: one
            // HTTPS POST in measure/transport.rs over WinHTTP to a compile-time Supabase host and
            // path, redirects refused, response body not read; the crate gates it on the player's
            // opt-in (off by default; revoke and delete notices go out after switching off) and on
            // an idle or post-match phase (DEC-MEASURE-HEALTH-20261221). Reviewed 2026-12-22 by the
            // lead agent (not owner-confirmed).
            "kohbor-measure",
            "flate2",
            // Replay fetch (MEM-008): pinned local Zstandard decoder, no network client.
            "ruzstd",
            "tauri",
            "serde",
            "serde_json",
            "getrandom",
            "base64",
            "sha2",
            "tiny_http",
            "socket2",
            // In-app updater (docs/design/UPDATER.md, PR #80): optional, behind the `updater`
            // feature; reaches only the compile-time GitHub endpoint and verifies the owner's
            // minisign signature before installing; never runs during a match.
            "tauri-plugin-updater",
            "winreg",
            "windows",
        ];
        let mut dependencies = false;
        for line in manifest.lines().map(str::trim) {
            if line.starts_with('[') {
                dependencies = line == "[dependencies]"
                    || (line.starts_with("[target.") && line.ends_with(".dependencies]"));
            } else if dependencies
                && !line.is_empty()
                && !line.starts_with('#')
                && !line.starts_with('"')
                && !line.starts_with(']')
            {
                if let Some((name, value)) = line.split_once('=') {
                    // The std-only account crate is an optional workspace dependency.
                    if name.trim() == "kohbor-account" {
                        assert_eq!(
                            value.trim(),
                            r#"{ path = "../../../crates/kohbor-account", optional = true }"#
                        );
                        continue;
                    }
                    // LAB-003 view capture (lab_ui_evidence/webview_preview.rs): asks the app's own
                    // WebView2 control window for a PNG preview. Lab builds only, so both entries
                    // must stay optional and pinned. No network call. Reviewed 2026-12-22 by the
                    // lead agent (not owner-confirmed).
                    if name.trim() == "webview2-com" {
                        assert_eq!(value.trim(), r#"{ version = "=0.39.1", optional = true }"#);
                        continue;
                    }
                    if name.trim() == "windows062" {
                        assert_eq!(
                            value.trim(),
                            r#"{ package = "windows", version = "=0.62.2", optional = true, features = ["Win32_Foundation", "Win32_System_Com", "Win32_UI_Shell"] }"#
                        );
                        continue;
                    }
                    assert!(
                        allowed.contains(&name.trim()),
                        "review new host dependency: {name}"
                    );
                }
            }
        }
        let intake = include_str!("intake.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        for source in [intake, include_str!("lib.rs"), include_str!("main.rs")] {
            for forbidden in [
                "TcpStream::connect",
                "UdpSocket::bind",
                "UdpSocket::connect",
                "reqwest::",
                "ureq::",
                "hyper::",
            ] {
                assert!(
                    !source.contains(forbidden),
                    "review startup network operation: {forbidden}"
                );
            }
        }
        // OVERVIEW-003 (owner decision 2026-11-23 item 4): the Overview news feed fetches one
        // fixed public file at startup through the existing WinHTTP transport, so no crate was
        // added. Every origin the host can open is a compile-time constant: the opt-in
        // public-statistics API, opt-in own-history API, and the news repository on GitHub. Review
        // every origin, path builder and field projection for the own-history request here.
        let transport = include_str!("hero_stats/transport.rs")
            .split("#[cfg(all(test, windows))]")
            .next()
            .unwrap();
        assert_eq!(transport.matches("WinHttpConnect(").count(), 1);
        assert!(transport.contains("PCWSTR(host_wide.as_ptr())"));
        assert!(transport.contains(r#"host: "api.opendota.com","#));
        let opendota = include_str!("opendota.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(opendota.contains(r#"host: "api.opendota.com","#));
        assert!(opendota
            .contains("/api/players/{account_id}/matches?limit={HISTORY_LIMIT}&project={project}"));
        assert!(opendota.contains("match_id,hero_id,player_slot,radiant_win,kills,deaths,assists,duration,start_time,lobby_type,game_mode"));
        assert!(opendota.contains("body_limit: BODY_LIMIT_BYTES"));
        assert_eq!(opendota.matches("WinHttpConnect(").count(), 0);
        // MEASURE-002: the P-HEALTH sender has its own WinHTTP call with one fixed recipient.
        let measure = include_str!("measure/transport.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert_eq!(measure.matches("WinHttpConnect(").count(), 1);
        assert!(measure.contains("PCWSTR(host.as_ptr())"));
        assert!(measure.contains("let host = wide(ENDPOINT_HOST);"));
        assert!(measure.contains(
            r#"pub(crate) const ENDPOINT_HOST: &str = "wmmvawvfnwdfzxvumlfc.supabase.co";"#
        ));
        assert!(measure.contains("WINHTTP_OPTION_REDIRECT_POLICY_NEVER"));
        let news = include_str!("news.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(news.contains(r#"pub const HOST: &str = "raw.githubusercontent.com";"#));
        assert!(news.contains(
            r#"pub const FEED_PATH: &str = "/Freshair129/kohbor-updates/main/news.json";"#
        ));
        assert_eq!(news.matches("host: HOST,").count(), 2);
        assert_eq!(
            news.matches("host:").count(),
            2,
            "news uses only its fixed host"
        );
        for forbidden in ["TcpStream", "UdpSocket", "reqwest::", "ureq::", "hyper::"] {
            assert!(
                !news.contains(forbidden),
                "review news network operation: {forbidden}"
            );
        }
    }
}

#[cfg(test)]
mod s1_6_tests {
    use super::*;
    use crate::{containment::Sample, status};
    use kohbor_events::EventId;
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn event_validator() -> jsonschema::Validator {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../contracts/runtime-status.schema.json"
        ))
        .unwrap();
        jsonschema::validator_for(&schema).unwrap()
    }

    fn at(start: Instant, offset_ms: u64) -> Instant {
        start + Duration::from_millis(offset_ms)
    }

    fn game(token: &str, kills: u64, score: u64) -> Value {
        let mut body = tests::in_game(token);
        body["player"]["kills"] = json!(kills);
        body["player"]["deaths"] = json!(0);
        body["player"]["kill_streak"] = json!(kills);
        body["map"]["radiant_score"] = json!(score);
        body["map"]["dire_score"] = json!(0);
        body
    }

    fn ready_shared() -> Shared {
        tests::shared_with_token()
    }

    fn accept_verified(s: &mut Shared, body: &Value, arrival: Instant) {
        let token = s.token.as_deref().unwrap_or_default();
        let mut body = body.clone();
        body["auth"]["token"] = json!(token);
        assert_eq!(s.accept(&body, arrival, Some(tests::owner())), 200);
    }

    #[test]
    fn attached_engine_receives_session_and_detected_tick_hooks() {
        use crate::audio::lanes::{lanes, Control, EngineShared};
        use std::sync::Arc;
        use std::thread;

        let mut shared = ready_shared();
        let started = Instant::now();
        shared.started_at = started;
        let engine_shared = Arc::new(EngineShared::new());
        let (engine, receiver) = lanes(thread::current(), engine_shared);
        shared.attach_engine(engine);

        let token = shared.token.clone().unwrap_or_default();
        accept_verified(&mut shared, &game(&token, 0, 0), started);
        assert!(matches!(
            receiver.control.try_recv(),
            Ok(Control::Session { epoch: 1 })
        ));

        accept_verified(&mut shared, &game(&token, 1, 1), at(started, 1_000));
        let tick = receiver
            .ordinary
            .try_recv()
            .expect("detected ordinary tick offered");
        assert_eq!(tick.session_epoch, 1);
        assert_eq!(tick.generation, 1);
        assert_eq!(tick.sequence, 2);
        assert!(tick
            .events
            .iter()
            .any(|event| event.id == EventId::HeroKill));
        assert!(shared
            .detected_events()
            .iter()
            .any(|event| event.id == EventId::HeroKill));
    }

    #[test]
    fn attached_engine_is_notified_for_owner_change_and_resume() {
        use crate::audio::lanes::{lanes, Control, EngineShared};
        use std::sync::Arc;
        use std::thread;

        let mut shared = ready_shared();
        let key = [7; 32];
        shared.sessions = SessionTracker::new(key);
        let engine_shared = Arc::new(EngineShared::new());
        let (engine, receiver) = lanes(thread::current(), engine_shared);
        shared.attach_engine(engine);
        let token = shared.token.clone().unwrap_or_default();
        let mut body = game(&token, 0, 0);

        assert_eq!(
            shared.accept(&body, Instant::now(), Some(tests::owner())),
            200
        );
        assert!(matches!(
            receiver.control.try_recv(),
            Ok(Control::Session { epoch: 1 })
        ));

        let changed_owner = tests::owner() + 1;
        body["player"]["steamid"] = json!(changed_owner.to_string());
        assert_eq!(
            shared.accept(&body, Instant::now(), Some(changed_owner)),
            200
        );
        assert!(matches!(
            receiver.control.try_recv(),
            Ok(Control::Session { epoch: 2 })
        ));

        let persisted = shared.sessions.persisted();
        shared.sessions = SessionTracker::restore(key, persisted);
        assert_eq!(
            shared.accept(&body, Instant::now(), Some(changed_owner)),
            200
        );
        assert!(matches!(
            receiver.control.try_recv(),
            Ok(Control::Session { epoch: 2 })
        ));
    }

    #[test]
    fn verified_kill_series_stores_kill_and_six_second_multi_kill() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();
        accept_verified(&mut s, &game(&token, 0, 0), at(start, 0));
        accept_verified(&mut s, &game(&token, 1, 1), at(start, 1_000));
        accept_verified(&mut s, &game(&token, 1, 1), at(start, 3_000));
        accept_verified(&mut s, &game(&token, 1, 1), at(start, 5_000));
        accept_verified(&mut s, &game(&token, 2, 2), at(start, 7_000));

        let events = s.detected_events();
        assert!(events.iter().any(|event| event.id == EventId::HeroKill));
        let multi_kill = events
            .iter()
            .find(|event| event.id == EventId::MultiKill)
            .expect("the second kill should complete a multi-kill");
        assert_eq!(multi_kill.tier, Some(2));
        assert_eq!(multi_kill.at_ms, 7_000);
        assert!(events.iter().all(|event| event.at_ms <= 7_000));
    }

    #[test]
    fn first_verified_payload_only_establishes_baseline_even_with_existing_kills() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();

        accept_verified(&mut s, &game(&token, 4, 4), start);

        assert!(s.detected_events().is_empty());
    }

    #[test]
    fn unverified_and_mismatched_payloads_never_produce_events() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();
        accept_verified(&mut s, &game(&token, 0, 0), start);

        let unverified = game(&token, 1, 1);
        assert_eq!(s.accept(&unverified, at(start, 1_000), None), 200);
        assert!(s.detected_events().is_empty());

        let mut mismatch = game(&token, 2, 2);
        mismatch["hero"]["name"] = json!("npc_dota_hero_lina");
        assert_eq!(
            s.accept(&mismatch, at(start, 2_000), Some(tests::owner())),
            200
        );
        assert_eq!(s.ownership, Some(Ownership::Mismatch));
        assert!(s.detected_events().is_empty());
    }

    #[test]
    fn menu_then_resumed_game_with_higher_kills_does_not_replay_kills() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();
        accept_verified(&mut s, &game(&token, 0, 0), start);
        assert_eq!(
            s.accept(&tests::menu(&token), at(start, 1_000), Some(tests::owner())),
            200
        );
        accept_verified(&mut s, &game(&token, 5, 5), at(start, 2_000));

        assert!(s.detected_events().is_empty());
    }

    #[test]
    fn resumed_session_reinitializes_existing_detector_baseline() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();
        let key = [7; 32];
        s.sessions = SessionTracker::new(key);
        accept_verified(&mut s, &game(&token, 0, 0), start);

        let persisted = s.sessions.persisted();
        s.sessions = SessionTracker::restore(key, persisted);
        accept_verified(&mut s, &game(&token, 5, 5), at(start, 1_000));

        assert!(s.detected_events().is_empty());
    }

    #[test]
    fn stale_arrival_gap_resets_kill_baseline() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();
        accept_verified(&mut s, &game(&token, 0, 0), start);
        accept_verified(&mut s, &game(&token, 2, 2), at(start, 2_001));
        assert!(s.detected_events().is_empty());

        accept_verified(&mut s, &game(&token, 3, 3), at(start, 2_500));
        assert!(s
            .detected_events()
            .iter()
            .any(|event| event.id == EventId::HeroKill));
    }

    #[test]
    fn first_blood_is_filtered_when_score_and_own_kills_rise_together() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();
        accept_verified(&mut s, &game(&token, 0, 0), start);
        accept_verified(&mut s, &game(&token, 1, 1), at(start, 1_000));

        assert!(s
            .detected_events()
            .iter()
            .all(|event| event.id != EventId::FirstBlood));
    }

    #[test]
    fn status_events_contract_validates_idle_running_and_unavailable_states() {
        let validator = event_validator();
        let sample = Sample {
            cpu_percent: Some(0.0),
            working_set_bytes: Some(200_000_000),
            process_count: Some(1),
        };
        let mut idle = ready_shared();
        let idle_value = status::build(
            &idle,
            &sample,
            false,
            1,
            ("not_ready", Some("MEDIA_UNMAPPED")),
        );
        assert_eq!(idle_value["events"]["detector"], "idle");
        assert_eq!(idle_value["events"]["last_event_age_ms"], Value::Null);
        assert!(validator.iter_errors(&idle_value).next().is_none());

        let start = Instant::now() - Duration::from_millis(100);
        idle.started_at = start;
        idle.state = IntakeState::Listening;
        idle.port = Some(3_000);
        let token = idle.token.clone().unwrap_or_default();
        accept_verified(&mut idle, &game(&token, 0, 0), start);
        accept_verified(&mut idle, &game(&token, 1, 1), at(start, 10));
        let running_value = status::build(
            &idle,
            &sample,
            false,
            2,
            ("not_ready", Some("MEDIA_UNMAPPED")),
        );
        assert_eq!(running_value["events"]["detector"], "running");
        assert!(running_value["events"]["last_event_age_ms"]
            .as_u64()
            .is_some_and(|age| age <= FRESH_MAX_AGE_MS));
        assert!(validator.iter_errors(&running_value).next().is_none());

        let mut unavailable = ready_shared();
        let token = unavailable.token.clone().unwrap_or_default();
        let body = game(&token, 0, 0);
        assert_eq!(unavailable.accept(&body, Instant::now(), None), 200);
        let unavailable_value = status::build(
            &unavailable,
            &sample,
            false,
            3,
            ("not_ready", Some("MEDIA_UNMAPPED")),
        );
        assert_eq!(unavailable_value["events"]["detector"], "idle");
        assert_eq!(
            unavailable_value["events"]["unavailable"][0]["id"],
            "first_blood"
        );
        assert_eq!(
            unavailable_value["events"]["unavailable"]
                .as_array()
                .map(Vec::len),
            Some(1)
        );
        assert!(validator.iter_errors(&unavailable_value).next().is_none());

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let index: Value =
            serde_json::from_str(&fs::read_to_string(root.join("fixtures/index.json")).unwrap())
                .unwrap();
        let cases = index["cases"].as_array().expect("fixture cases are listed");
        let mut runtime_fixtures = 0;
        for case in cases
            .iter()
            .filter(|case| case["schema"] == "contracts/runtime-status.schema.json")
        {
            runtime_fixtures += 1;
            let fixture = root.join(case["fixture"].as_str().expect("fixture path is a string"));
            let value: Value = serde_json::from_str(&fs::read_to_string(fixture).unwrap()).unwrap();
            let valid = validator.iter_errors(&value).next().is_none();
            assert_eq!(
                valid,
                case["schema_valid"].as_bool().expect("validity is boolean"),
                "runtime-status fixture {} disagrees with its index",
                case["id"]
            );
        }
        assert_eq!(
            runtime_fixtures, 5,
            "all indexed runtime-status fixtures checked"
        );
    }

    #[test]
    fn detected_events_do_not_create_data_directory_files() {
        let mut s = ready_shared();
        let start = Instant::now();
        s.started_at = start;
        let token = s.token.clone().unwrap_or_default();
        accept_verified(&mut s, &game(&token, 0, 0), start);
        let existing: BTreeSet<_> = fs::read_dir(&s.data_dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();

        accept_verified(&mut s, &game(&token, 1, 1), at(start, 1_000));
        accept_verified(&mut s, &game(&token, 1, 1), at(start, 3_000));
        accept_verified(&mut s, &game(&token, 1, 1), at(start, 5_000));
        accept_verified(&mut s, &game(&token, 2, 2), at(start, 7_000));

        let after: BTreeSet<_> = fs::read_dir(&s.data_dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert!(!s.detected_events().is_empty());
        assert_eq!(after, existing);
    }
}

/// Games whose payloads name no match, for example solo Play vs Bots
/// (DEC-GSI-LOCAL-SESSION-20261223, GSI-INTAKE-SPEC §6).
#[cfg(test)]
mod local_session_tests {
    use super::tests::{in_game, menu, owner, shared_with_token};
    use super::*;

    /// A game payload with `map.matchid` replaced, or removed when `match_id` is `None`.
    fn game(token: &str, match_id: Option<&str>, state: &str, kills: i64) -> Value {
        let mut body = in_game(token);
        match match_id {
            Some(id) => body["map"]["matchid"] = json!(id),
            None => {
                body["map"].as_object_mut().unwrap().remove("matchid");
            }
        }
        body["map"]["game_state"] = json!(state);
        body["map"]["clock_time"] = json!(600);
        body["player"]["kills"] = json!(kills);
        body["player"]["deaths"] = json!(0);
        body["player"]["assists"] = json!(0);
        body
    }

    fn live(token: &str, match_id: Option<&str>, kills: i64) -> Value {
        game(
            token,
            match_id,
            "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
            kills,
        )
    }

    /// Post-game with a winner; the own team of `in_game` is radiant.
    fn post_game(token: &str, match_id: Option<&str>, kills: i64) -> Value {
        let mut body = game(token, match_id, "DOTA_GAMERULES_STATE_POST_GAME", kills);
        body["map"]["win_team"] = json!("dire");
        body
    }

    fn post(s: &mut Shared, body: &Value, at: Instant) {
        assert_eq!(s.accept(body, at, Some(owner())), 200);
    }

    fn session(s: &Shared) -> Value {
        let sample = crate::containment::Sample {
            cpu_percent: None,
            working_set_bytes: None,
            process_count: None,
        };
        let media = ("not_ready", Some("MEDIA_UNMAPPED"));
        crate::status::build(s, &sample, false, 1, media)["session"].clone()
    }

    const NO_MATCH_ID: [Option<&str>; 3] = [Some("0"), Some(""), None];

    #[test]
    fn game_without_a_match_id_is_followed_as_a_local_session() {
        for match_id in NO_MATCH_ID {
            let mut s = shared_with_token();
            let token = s.token.clone().unwrap();
            let start = Instant::now();

            let draft = game(&token, match_id, "DOTA_GAMERULES_STATE_HERO_SELECTION", 0);
            post(&mut s, &draft, start);
            assert_eq!(session(&s), json!({"phase": "draft", "session_epoch": 1}));
            assert!(s.draft_bar_allowed(), "{match_id:?}");
            assert_eq!(
                s.draft_column_observation_at(start).session_epoch,
                Some(1),
                "{match_id:?}"
            );

            post(
                &mut s,
                &live(&token, match_id, 0),
                start + Duration::from_millis(500),
            );
            post(
                &mut s,
                &live(&token, match_id, 1),
                start + Duration::from_millis(1000),
            );
            assert_eq!(session(&s), json!({"phase": "live", "session_epoch": 1}));
            assert!(s.event_detector_running(Some(0)), "{match_id:?}");
            assert!(
                s.detected_events()
                    .iter()
                    .any(|e| e.id == EventId::HeroKill),
                "{match_id:?}"
            );
        }
    }

    #[test]
    fn game_without_a_match_id_writes_nothing_to_match_history() {
        let mut s = shared_with_token();
        let token = s.token.clone().unwrap();
        let start = Instant::now();
        post(&mut s, &live(&token, None, 3), start);
        post(
            &mut s,
            &post_game(&token, None, 3),
            start + Duration::from_millis(500),
        );
        post(&mut s, &menu(&token), start + Duration::from_millis(1000));
        assert!(s.match_history().entries().is_empty());
        assert!(s.last_finished_match.is_none());
    }

    /// The match before must keep its row whether it finished or was left early.
    #[test]
    fn game_without_a_match_id_after_a_match_leaves_that_match_alone() {
        for first_finished in [true, false] {
            let mut s = shared_with_token();
            let token = s.token.clone().unwrap();
            let start = Instant::now();
            let at = |ms| start + Duration::from_millis(ms);
            post(&mut s, &live(&token, Some("8000000001"), 6), at(0));
            if first_finished {
                post(&mut s, &post_game(&token, Some("8000000001"), 6), at(100));
            }
            post(&mut s, &menu(&token), at(200));
            let entries = s.match_history().entries();
            assert_eq!(entries.len(), 1);
            let finished_record = s.last_finished_match.clone();

            post(&mut s, &live(&token, Some("0"), 20), at(300));
            assert_eq!(session(&s), json!({"phase": "live", "session_epoch": 2}));
            assert_eq!(s.current_match_id_for_epoch(1), None);
            post(&mut s, &post_game(&token, Some("0"), 20), at(400));
            post(&mut s, &menu(&token), at(500));

            assert_eq!(
                s.match_history().entries(),
                entries,
                "finished={first_finished}"
            );
            assert_eq!(s.last_finished_match, finished_record);
        }
    }

    #[test]
    fn restored_session_is_not_continued_by_a_game_without_a_match_id() {
        let key = [7; 32];
        let mut previous = SessionTracker::new(key);
        previous.observe(Some("8000000001"), owner(), || "session".into());
        let mut s = shared_with_token();
        s.sessions = SessionTracker::restore(key, previous.persisted());
        let token = s.token.clone().unwrap();
        post(&mut s, &live(&token, None, 2), Instant::now());
        assert_eq!(session(&s), json!({"phase": "live", "session_epoch": 2}));
        assert!(s.sessions.current().is_none());
        assert!(s.match_history().entries().is_empty());
    }

    #[test]
    fn each_game_without_a_match_id_gets_its_own_session() {
        let mut s = shared_with_token();
        let token = s.token.clone().unwrap();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        post(&mut s, &live(&token, None, 0), at(0));
        post(&mut s, &menu(&token), at(100));
        post(&mut s, &live(&token, None, 5), at(200));
        assert_eq!(session(&s), json!({"phase": "live", "session_epoch": 2}));
        assert!(
            s.detected_events()
                .iter()
                .all(|e| e.id != EventId::HeroKill),
            "the second game starts from its own baseline"
        );
    }

    #[test]
    fn missing_match_id_and_reconnect_keep_the_match_session() {
        let mut s = shared_with_token();
        let token = s.token.clone().unwrap();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        post(&mut s, &live(&token, Some("8000000001"), 0), at(0));
        post(&mut s, &live(&token, None, 0), at(100));
        assert_eq!(session(&s), json!({"phase": "live", "session_epoch": 1}));
        assert!(!s.draft_bar_allowed());
        post(&mut s, &menu(&token), at(200));
        post(&mut s, &live(&token, Some("8000000001"), 0), at(300));
        assert_eq!(session(&s), json!({"phase": "live", "session_epoch": 1}));
    }

    #[test]
    fn a_match_id_ends_the_local_session() {
        let mut s = shared_with_token();
        let token = s.token.clone().unwrap();
        let start = Instant::now();
        post(&mut s, &live(&token, None, 0), start);
        post(
            &mut s,
            &live(&token, Some("8000000001"), 0),
            start + Duration::from_millis(100),
        );
        assert_eq!(session(&s), json!({"phase": "live", "session_epoch": 2}));
        assert!(s.sessions.current().is_some());
    }
}

//! Delivery of the Game Data text and image set for the app's dataset build (UPDATE-007).
//!
//! While neither the installer nor the cache holds a complete set, the host asks one fixed
//! public origin for the signed manifest of the dataset build and then for the files it names
//! that the host does not hold: at app start with one retry, and on a user action. The round
//! itself is [`kohbor_gamedata::sync`]; this module supplies its transport, its store
//! ([`crate::gamedata_store`]) and the rules about when a request may start.
//!
//! - Fixed host and bucket prefix only. The path below the prefix is made from the dataset build
//!   number and file names of the verified manifest; nothing from the renderer reaches it.
//! - WinHTTP with no proxy, no redirects, no cookies and a ten-second deadline (the
//!   draft-statistics transport), reading no more than the size the manifest declares.
//! - No request starts while admitted game state reports a draft, a pre-game or a match, or
//!   while the Settings switch is off. Both are checked before every request, so a round that
//!   a draft interrupts waits and goes on after the match. Game state is unknown for the first
//!   moments of a run, so the start round first waits until the phase has stayed clear for a
//!   short time (the game sends a heartbeat every second while it runs).
//! - The app is built without a data key until the owner supplies one ([`DATA_KEYS`]). Without
//!   a key no manifest can be verified, so nothing is requested and nothing cached is used.
//! - Logs carry outcome codes, counts and byte totals only: never a URL, a file name or content.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use kohbor_gamedata::sync::{sync, FetchFailure, Origin, Request};
use kohbor_gamedata::DataKey;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Manager;

use crate::command_error::{CommandError, CommandResult};
use crate::gamedata_store::{lock, CachedNumbers, RoundShelf, SetState, Store};
use crate::hero_stats::transport::{Cancellation, Endpoint, TransportError, WinHttpTransport};

/// The build of the game dataset numbers compiled into this app release
/// (`apps/desktop/src/assets/game-data/*/gamedata-b<build>.numbers.json`). A test keeps the
/// two in step.
pub(crate) const DATASET_BUILD: u32 = 6997;

/// The one origin of game-data delivery: the public Storage bucket `game-data` of the owner's
/// Supabase project (docs/security/SECURITY-PRIVACY.md, game-data delivery).
pub(crate) const HOST: &str = "wmmvawvfnwdfzxvumlfc.supabase.co";
const BUCKET_PATH: &str = "/storage/v1/object/public/game-data/";

/// Minisign public keys that may sign a manifest, in base64. Empty until the owner creates the
/// data key and supplies its public half; an agent adds no key here.
const DATA_KEYS: &[&str] = &[];

const RETRY_DELAY: Duration = Duration::from_secs(3);
const PHASE_POLL: Duration = Duration::from_secs(5);
/// Looks at the phase, one [`PHASE_POLL`] apart, that must be clear in a row before the start
/// round and before a round goes on after it was held back: ten seconds.
const SETTLE_LOOKS: u32 = 3;
/// Rounds of one run that may be held back before the run gives up. Each costs at most one
/// more manifest request.
const MAX_HELD_BACK: u8 = 10;
/// The least the transport may read of one response. A file is read up to its declared size;
/// the floor keeps a short error page of the origin from being reported as an oversized file.
const MIN_BODY_LIMIT: u64 = 16 * 1024;
pub(crate) const PREFS_FILE: &str = "gamedata-prefs.json";

fn data_keys() -> Vec<DataKey> {
    DATA_KEYS
        .iter()
        .filter_map(|key| DataKey::from_base64(key))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Transport

/// The only request the delivery module can make: GET one object below the bucket prefix.
pub(crate) trait GameDataFetch: Send + Sync {
    /// `path` comes from [`Request::path`]. At most `max_bytes` of body are read.
    fn get(&self, path: &str, max_bytes: u64) -> Result<(u16, Vec<u8>), TransportError>;
}

fn object_path(path: &str) -> String {
    format!("{BUCKET_PATH}{path}")
}

fn body_limit(max_bytes: u64) -> Option<usize> {
    usize::try_from(max_bytes.max(MIN_BODY_LIMIT)).ok()
}

#[derive(Default)]
pub(crate) struct WinHttpGameData(WinHttpTransport);

impl GameDataFetch for WinHttpGameData {
    fn get(&self, path: &str, max_bytes: u64) -> Result<(u16, Vec<u8>), TransportError> {
        let endpoint = Endpoint {
            host: HOST,
            body_limit: body_limit(max_bytes).ok_or(TransportError::NotSent)?,
            log_module: "gamedata",
        };
        let response = self
            .0
            .get_from(endpoint, &object_path(path), &Cancellation::default())?;
        Ok((response.status, response.body))
    }
}

// ---------------------------------------------------------------------------------------------
// Preferences

/// The delivery switch of UPDATE-006, which also covers UPDATE-007.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GameDataPrefs {
    pub(crate) schema_version: u8,
    /// On by default; with it off nothing is requested and earlier files stay in use.
    pub(crate) enabled: bool,
    /// The user has seen what a request tells the server operator.
    pub(crate) disclosure_seen: bool,
}

impl Default for GameDataPrefs {
    fn default() -> Self {
        Self {
            schema_version: 1,
            enabled: true,
            disclosure_seen: false,
        }
    }
}

/// No file gives the default. A file that exists and cannot be read as these preferences gives
/// delivery off: the user may have switched it off in a form this version does not know.
fn load_prefs(path: &Path) -> GameDataPrefs {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return GameDataPrefs::default()
        }
        Err(_) => Vec::new(),
    };
    serde_json::from_slice::<GameDataPrefs>(&bytes)
        .ok()
        .filter(|prefs| prefs.schema_version == 1)
        .unwrap_or(GameDataPrefs {
            enabled: false,
            ..GameDataPrefs::default()
        })
}

// ---------------------------------------------------------------------------------------------
// Service

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No round is running. Either none was due, or the last one ended.
    Idle,
    /// A round is due and waits for the draft, pre-game or match to end.
    Waiting,
    Loading,
    /// The last round ended with every file held.
    Done,
    /// The last round ended with a failure; `last_code` says which.
    Failed,
}

impl Phase {
    fn code(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Waiting => "waiting_match",
            Self::Loading => "loading",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

struct State {
    phase: Phase,
    last_code: Option<&'static str>,
    /// Totals of the rounds since the last start or user action.
    fetched_files: u32,
    fetched_bytes: u64,
    failed_files: u32,
}

type Blocked = Arc<dyn Fn() -> bool + Send + Sync>;

/// Whether admitted game state reports a draft, a pre-game or a match in progress. No state
/// and a finished match do not hold a request back.
pub(crate) fn holds_back(phase: Option<kohbor_gsi::admission::Phase>) -> bool {
    use kohbor_gsi::admission::Phase as Game;
    match phase {
        Some(Game::Draft | Game::Pregame | Game::Live) => true,
        Some(Game::PostGame) | None => false,
    }
}

/// How a run waits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// Between a failed round and its one retry.
    pub(crate) retry_delay: Duration,
    /// Between two looks at the match phase.
    pub(crate) phase_poll: Duration,
    /// Looks that must be clear in a row before the start round, and before a round goes on
    /// after it was held back.
    pub(crate) settle_looks: u32,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            retry_delay: RETRY_DELAY,
            phase_poll: PHASE_POLL,
            settle_looks: SETTLE_LOOKS,
        }
    }
}

struct Inner {
    data_dir: PathBuf,
    prefs_path: PathBuf,
    /// The switch of UPDATE-006 and UPDATE-007, shared by every lane of one service.
    prefs: Arc<Mutex<GameDataPrefs>>,
    store: Store,
    keys: Arc<Vec<DataKey>>,
    fetch: Arc<dyn GameDataFetch>,
    /// Admitted game state reports a draft, a pre-game or a match in progress.
    blocked: Blocked,
    state: Mutex<State>,
    pace: Pace,
    /// The lane of the cooldown table of the installed Dota build (UPDATE-006), opened by
    /// [`GameDataService::start_numbers`] once the installed build is known. It has its own
    /// store, state and rounds; only the switch, the key, the transport and the match-phase
    /// check are shared. Its progress is not part of [`GameDataService::view`], which is the
    /// text and image page.
    numbers: OnceLock<GameDataService>,
}

impl Inner {
    fn enabled(&self) -> bool {
        lock(&self.prefs).enabled
    }

    /// Why no round runs, or `None` when one is due.
    fn not_due(&self) -> Option<Option<&'static str>> {
        if !self.enabled() {
            Some(Some("switched_off"))
        } else if self.store.set_state().is_complete() {
            Some(None)
        } else if self.keys.is_empty() {
            Some(Some("no_data_key"))
        } else {
            None
        }
    }
}

/// The transport of one round, with the switch and the match phase checked before each request.
struct Gated<'a> {
    inner: &'a Inner,
    /// A request was held back by the switch or the match phase.
    held_back: bool,
}

impl Origin for Gated<'_> {
    fn get(&mut self, request: &Request<'_>) -> Result<Vec<u8>, FetchFailure> {
        if !self.inner.enabled() || (self.inner.blocked)() {
            self.held_back = true;
            return Err(FetchFailure::NotSent);
        }
        let path = request.path().ok_or(FetchFailure::NotSent)?;
        match self.inner.fetch.get(&path, request.max_bytes()) {
            Ok((200, body)) => Ok(body),
            // The storage service documents 404 for a missing object and also a legacy error
            // form with status 400. Which one the bucket answers with is not verified, so both
            // count as "this object is missing": the round then goes on to the other files.
            Ok((404 | 400, _)) => Err(FetchFailure::NotFound),
            Ok(_) => Err(FetchFailure::Http),
            Err(TransportError::Network) => Err(FetchFailure::Network),
            Err(TransportError::Timeout) => Err(FetchFailure::Timeout),
            Err(TransportError::TooLarge) => Err(FetchFailure::TooLarge),
            Err(
                TransportError::Cancelled
                | TransportError::CancelledBeforeSend
                | TransportError::NotSent
                | TransportError::LocalFailure,
            ) => Err(FetchFailure::NotSent),
        }
    }
}

#[derive(Clone)]
pub(crate) struct GameDataService {
    inner: Arc<Inner>,
}

impl GameDataService {
    pub(crate) fn open(data_dir: &Path, resource_dir: Option<&Path>, blocked: Blocked) -> Self {
        Self::with_parts(
            data_dir,
            resource_dir,
            data_keys(),
            Arc::new(WinHttpGameData::default()),
            blocked,
            Pace::default(),
        )
    }

    pub(crate) fn with_parts(
        data_dir: &Path,
        resource_dir: Option<&Path>,
        keys: Vec<DataKey>,
        fetch: Arc<dyn GameDataFetch>,
        blocked: Blocked,
        pace: Pace,
    ) -> Self {
        let prefs_path = data_dir.join(PREFS_FILE);
        let store = Store::open(DATASET_BUILD, resource_dir, data_dir, &keys);
        let prefs = Arc::new(Mutex::new(load_prefs(&prefs_path)));
        Self::lane(
            data_dir,
            prefs_path,
            prefs,
            store,
            Arc::new(keys),
            fetch,
            blocked,
            pace,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn lane(
        data_dir: &Path,
        prefs_path: PathBuf,
        prefs: Arc<Mutex<GameDataPrefs>>,
        store: Store,
        keys: Arc<Vec<DataKey>>,
        fetch: Arc<dyn GameDataFetch>,
        blocked: Blocked,
        pace: Pace,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                state: Mutex::new(State {
                    phase: Phase::Idle,
                    last_code: None,
                    fetched_files: 0,
                    fetched_bytes: 0,
                    failed_files: 0,
                }),
                data_dir: data_dir.to_path_buf(),
                prefs_path,
                prefs,
                store,
                keys,
                fetch,
                blocked,
                pace,
                numbers: OnceLock::new(),
            }),
        }
    }

    /// Opens the lane of the cooldown table for `installed` (once) and starts its round, when
    /// one is due. `None` means the host does not know the installed build: nothing is asked.
    pub(crate) fn start_numbers(&self, installed: Option<u32>) {
        let Some(lane) = self.numbers_lane(installed) else {
            return;
        };
        lane.spawn(2, lane.inner.pace.settle_looks);
    }

    fn numbers_lane(&self, installed: Option<u32>) -> Option<&GameDataService> {
        let build = installed?;
        let inner = &*self.inner;
        let lane = inner.numbers.get_or_init(|| {
            Self::lane(
                &inner.data_dir,
                inner.prefs_path.clone(),
                inner.prefs.clone(),
                Store::open_numbers(build, &inner.data_dir, &inner.keys),
                inner.keys.clone(),
                inner.fetch.clone(),
                inner.blocked.clone(),
                inner.pace,
            )
        });
        // The installed build does not change while the app runs; a second one is ignored.
        (lane.inner.store.build() == build).then_some(lane)
    }

    /// App start: one background round with one retry, when a round is due. Game state is
    /// not known yet, so the round first waits for the phase to stay clear.
    pub(crate) fn start(&self) {
        self.spawn(2, self.inner.pace.settle_looks);
    }

    /// The user's retry on the Game Data page: one round. Ignored while one is running or
    /// waiting, and when none is due.
    pub(crate) fn refresh(&self) -> Value {
        let numbers = self
            .inner
            .numbers
            .get()
            .is_some_and(|lane| lane.spawn(1, 1));
        json!({"started": self.spawn(1, 1) || numbers})
    }

    fn spawn(&self, attempts: u8, looks: u32) -> bool {
        if self.inner.not_due().is_some() {
            return false;
        }
        {
            let mut state = lock(&self.inner.state);
            if matches!(state.phase, Phase::Waiting | Phase::Loading) {
                return false;
            }
            state.phase = Phase::Loading;
        }
        let service = self.clone();
        let spawned = std::thread::Builder::new()
            .name("gamedata-delivery".into())
            .spawn(move || service.run(attempts, looks))
            .is_ok();
        if !spawned {
            let mut state = lock(&self.inner.state);
            state.phase = Phase::Failed;
            state.last_code = Some("not_sent");
        }
        spawned
    }

    /// Waits until the phase was clear at `looks` looks in a row, one poll apart. Returns
    /// `false` when no round is due any more.
    fn wait_until_clear(&self, looks: u32) -> bool {
        let inner = &*self.inner;
        let mut clear = 0u32;
        loop {
            if inner.not_due().is_some() {
                return false;
            }
            if (inner.blocked)() {
                clear = 0;
                lock(&inner.state).phase = Phase::Waiting;
            } else {
                clear += 1;
                if clear >= looks {
                    return true;
                }
            }
            std::thread::sleep(inner.pace.phase_poll);
        }
    }

    /// Runs rounds until one ends with every file held, `attempts` rounds have failed, or no
    /// round is due any more (blocking). `looks` is how long the phase must have stayed clear
    /// before the first round. A round that the switch or the match phase held back is not an
    /// attempt: the run waits for the phase to settle and goes on, up to [`MAX_HELD_BACK`] times.
    pub(crate) fn run(&self, attempts: u8, looks: u32) {
        let inner = &*self.inner;
        // A panic in the round must not leave the page saying "loading" for the rest of the run.
        struct Ended<'a>(&'a Inner);
        impl Drop for Ended<'_> {
            fn drop(&mut self) {
                let mut state = lock(&self.0.state);
                if matches!(state.phase, Phase::Waiting | Phase::Loading) {
                    state.phase = Phase::Failed;
                    state.last_code = Some("not_sent");
                }
            }
        }
        let _ended = Ended(inner);
        {
            let mut state = lock(&inner.state);
            state.fetched_files = 0;
            state.fetched_bytes = 0;
            state.failed_files = 0;
            state.last_code = None;
        }
        let mut attempt = 0u8;
        let mut held_back_rounds = 0u8;
        let mut looks = looks;
        let mut retry = false;
        loop {
            if retry {
                std::thread::sleep(inner.pace.retry_delay);
            }
            if !self.wait_until_clear(looks) {
                let mut state = lock(&inner.state);
                state.phase = if inner.store.set_state().is_complete() {
                    Phase::Done
                } else {
                    Phase::Idle
                };
                return;
            }
            lock(&inner.state).phase = Phase::Loading;
            let mut origin = Gated {
                inner,
                held_back: false,
            };
            let result = sync(
                inner.store.build(),
                inner.store.purpose().wanted(),
                &inner.keys,
                inner.store.known(),
                &mut origin,
                &mut RoundShelf(&inner.store),
            );
            let (code, files, bytes, failed) = match &result {
                Ok(round) => (None, round.fetched_files, round.fetched_bytes, 0),
                Err(stopped) => {
                    if let Some(seen) = stopped.seen {
                        inner.store.note_seen(seen);
                    }
                    (
                        Some(stopped.stop.code()),
                        stopped.fetched_files,
                        stopped.fetched_bytes,
                        stopped.failed_files,
                    )
                }
            };
            let held_back = origin.held_back && result.is_err();
            if held_back {
                held_back_rounds = held_back_rounds.saturating_add(1);
            } else {
                attempt = attempt.saturating_add(1);
            }
            crate::log_info!(
                "gamedata",
                "delivery_round",
                "game data delivery round finished",
                attempt = attempt,
                outcome = if held_back {
                    "held_back"
                } else {
                    code.unwrap_or("ok")
                },
                fetched_files = files,
                fetched_bytes = bytes,
                failed_files = failed
            );
            let mut state = lock(&inner.state);
            state.fetched_files = state.fetched_files.saturating_add(files);
            state.fetched_bytes = state.fetched_bytes.saturating_add(bytes);
            state.failed_files = failed;
            if result.is_ok() {
                state.phase = Phase::Done;
                state.last_code = None;
                return;
            }
            if held_back && held_back_rounds <= MAX_HELD_BACK {
                // Wait for the phase to settle and run again; kept files are not asked for twice.
                state.phase = Phase::Waiting;
                looks = inner.pace.settle_looks.max(1);
                retry = false;
                continue;
            }
            state.last_code = if held_back { Some("not_sent") } else { code };
            if held_back || attempt >= attempts {
                state.phase = Phase::Failed;
                return;
            }
            looks = 1;
            retry = true;
        }
    }

    pub(crate) fn prefs(&self) -> GameDataPrefs {
        *lock(&self.inner.prefs)
    }

    /// Patch `{enabled?: bool, disclosure_seen?: bool}`. Switching delivery on is a user action
    /// and starts one round when one is due.
    pub(crate) fn set_prefs(&self, patch: &Value) -> Result<GameDataPrefs, String> {
        let object = patch.as_object().ok_or("SOURCE_INVALID")?;
        if object.is_empty()
            || object
                .keys()
                .any(|key| key != "enabled" && key != "disclosure_seen")
        {
            return Err("SOURCE_INVALID".to_owned());
        }
        let mut next = self.prefs();
        for (key, value) in object {
            let flag = value.as_bool().ok_or("SOURCE_INVALID")?;
            match key.as_str() {
                "enabled" => next.enabled = flag,
                _ => next.disclosure_seen = flag,
            }
        }
        let bytes = serde_json::to_vec(&next).map_err(|_| "GAMEDATA_PREFS_WRITE_FAILED")?;
        crate::atomic::write(&self.inner.prefs_path, &bytes)
            .map_err(|_| "GAMEDATA_PREFS_WRITE_FAILED".to_owned())?;
        let switched_on = {
            let mut prefs = lock(&self.inner.prefs);
            let switched_on = next.enabled && !prefs.enabled;
            *prefs = next;
            switched_on
        };
        crate::log_info!(
            "gamedata",
            "prefs_changed",
            "game data delivery preferences changed",
            enabled = next.enabled
        );
        if switched_on {
            self.spawn(1, 1);
            if let Some(lane) = self.inner.numbers.get() {
                lane.spawn(1, 1);
            }
        }
        Ok(next)
    }

    /// What the Game Data page and Settings show. It names the host of the origin for the
    /// disclosure and carries no path, file name or file content.
    pub(crate) fn view(&self) -> Value {
        let inner = &*self.inner;
        let set = inner.store.set_state();
        let not_due = inner.not_due();
        let prefs = *lock(&inner.prefs);
        let state = lock(&inner.state);
        let running = matches!(state.phase, Phase::Waiting | Phase::Loading);
        // A round ended with every file held, and a file has since failed its check on a read.
        let changed = state.phase == Phase::Done && !set.is_complete();
        let phase = if changed { Phase::Idle } else { state.phase };
        let code = match not_due {
            Some(reason) if !running => reason.or(state.last_code),
            _ if changed => Some("cache_changed"),
            _ => state.last_code,
        };
        json!({
            "build": inner.store.build(),
            "enabled": prefs.enabled,
            "disclosure_seen": prefs.disclosure_seen,
            "host": HOST,
            "set": set.code(),
            "phase": phase.code(),
            "code": code,
            "fetched_files": state.fetched_files,
            "fetched_bytes": state.fetched_bytes,
            "failed_files": state.failed_files,
            "fetched_at": if set == SetState::Installer { None } else { inner.store.fetched_at() },
        })
    }

    /// The text file of the cached set for `build`, when delivery verified one.
    pub(crate) fn cached_text(&self, build: u32) -> Option<String> {
        (build == self.inner.store.build())
            .then(|| self.inner.store.cached_text())
            .flatten()
    }

    /// The cooldown table delivery verified for the installed `build` (UPDATE-006), read from the
    /// cache and checked again. It is used with the switch off too: earlier verified files stay
    /// in use. `None` when the lane for that build was never opened or holds no table.
    pub(crate) fn cooldown_table(&self, build: u32) -> Option<CachedNumbers> {
        let lane = self.inner.numbers.get()?;
        (lane.inner.store.build() == build)
            .then(|| lane.inner.store.cached_numbers())
            .flatten()
    }

    /// One unit's portrait of the cached set for `build`, when delivery verified one.
    pub(crate) fn cached_image(&self, build: u32, unit_id: &str) -> Option<Vec<u8>> {
        (build == self.inner.store.build())
            .then(|| self.inner.store.cached_image(unit_id))
            .flatten()
    }
}

/// The service, when the host has created it.
pub(crate) fn service(app: &tauri::AppHandle) -> Option<GameDataService> {
    app.try_state::<GameDataService>()
        .map(|state| state.inner().clone())
}

// ---------------------------------------------------------------------------------------------
// Commands

/// The delivery state for the Game Data page and Settings.
#[tauri::command(async)]
pub(crate) fn gamedata_delivery_get(service: tauri::State<'_, GameDataService>) -> Value {
    service.view()
}

/// The user's retry. Requests only the manifest and files of the dataset build.
#[tauri::command(async)]
pub(crate) fn gamedata_delivery_refresh(service: tauri::State<'_, GameDataService>) -> Value {
    service.refresh()
}

#[tauri::command(async)]
pub(crate) fn gamedata_delivery_prefs_set(
    service: tauri::State<'_, GameDataService>,
    patch: Value,
) -> CommandResult<GameDataPrefs> {
    service.set_prefs(&patch).map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata_store::tests::{temp_dir, write_installer};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};

    const VECTORS: &str =
        include_str!("../../../../crates/kohbor-gamedata/tests/vectors/manifest-vectors.json");
    const MANIFEST: &str = "v1/b6997/manifest.json";
    const TEXT: &str = "v1/b6997/gamedata-b6997.text.json";
    const NUMBERS: &str = "v1/b6997/cooldowns-b6997.numbers.json";
    const KOBOLD: &str = "v1/b6997/images/npc_dota_neutral_kobold__portrait_landscape.png";
    const ALPHA_WOLF: &str = "v1/b6997/images/npc_dota_neutral_alpha_wolf__portrait_landscape.png";

    type Answer = Result<(u16, Vec<u8>), TransportError>;
    /// Something a test does while one numbered request is being answered.
    type DuringRequest = (usize, Box<dyn FnOnce() + Send>);

    fn vectors() -> Value {
        serde_json::from_str(VECTORS).expect("vectors are JSON")
    }

    /// TEST keys of the vectors: trusted by nothing outside these tests.
    fn test_keys(vectors: &Value) -> Vec<DataKey> {
        vec![DataKey::from_base64(vectors["test_public_key"].as_str().unwrap()).unwrap()]
    }

    fn case_manifest(vectors: &Value, name: &str) -> Vec<u8> {
        vectors["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"] == name)
            .unwrap_or_else(|| panic!("no case {name}"))["manifest"]
            .as_str()
            .unwrap()
            .as_bytes()
            .to_vec()
    }

    fn bodies(files: &Value) -> HashMap<String, Vec<u8>> {
        files
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, body)| {
                let body = body.as_str().unwrap();
                let bytes = if name.ends_with(".png") {
                    (0..body.len())
                        .step_by(2)
                        .map(|at| u8::from_str_radix(&body[at..at + 2], 16).unwrap())
                        .collect()
                } else {
                    body.as_bytes().to_vec()
                };
                (format!("v1/b6997/{name}"), bytes)
            })
            .collect()
    }

    /// A transport that answers from a script and records every path and cap it was asked for.
    /// Like the real transport, it reads no more of a body than the cap it was given.
    struct Scripted {
        /// Answers to manifest requests in order; the last one repeats.
        manifests: Mutex<Vec<Answer>>,
        files: HashMap<String, Vec<u8>>,
        failing: HashMap<&'static str, Answer>,
        asked: Mutex<Vec<(String, u64)>>,
        /// Runs once, while the request with this number (from 1) is being answered.
        on_request: Mutex<Option<DuringRequest>>,
    }

    impl Scripted {
        fn publish(section: &Value, manifest: Vec<u8>) -> Self {
            Self {
                manifests: Mutex::new(vec![Ok((200, manifest))]),
                files: bodies(&section["files"]),
                failing: HashMap::new(),
                asked: Mutex::new(Vec::new()),
                on_request: Mutex::new(None),
            }
        }

        fn base(vectors: &Value) -> Self {
            Self::publish(vectors, case_manifest(vectors, "valid"))
        }

        fn section(vectors: &Value, name: &str) -> Self {
            let section = &vectors[name];
            Self::publish(
                section,
                section["manifest"].as_str().unwrap().as_bytes().to_vec(),
            )
        }

        fn failing_manifest(vectors: &Value, answer: Answer) -> Self {
            let fetch = Self::base(vectors);
            *lock(&fetch.manifests) = vec![answer];
            fetch
        }

        fn paths(&self) -> Vec<String> {
            lock(&self.asked)
                .iter()
                .map(|(path, _)| path.clone())
                .collect()
        }

        fn during_request(&self, number: usize, action: impl FnOnce() + Send + 'static) {
            *lock(&self.on_request) = Some((number, Box::new(action)));
        }

        fn answer(&self, path: &str) -> Answer {
            if let Some(answer) = self.failing.get(path) {
                return answer.clone();
            }
            if path == MANIFEST {
                let mut manifests = lock(&self.manifests);
                return if manifests.len() > 1 {
                    manifests.remove(0)
                } else {
                    manifests[0].clone()
                };
            }
            match self.files.get(path) {
                Some(body) => Ok((200, body.clone())),
                None => Ok((404, Vec::new())),
            }
        }
    }

    impl GameDataFetch for Scripted {
        fn get(&self, path: &str, max_bytes: u64) -> Answer {
            let count = {
                let mut asked = lock(&self.asked);
                asked.push((path.to_owned(), max_bytes));
                asked.len()
            };
            let action = {
                let mut on_request = lock(&self.on_request);
                match on_request.as_ref() {
                    Some((number, _)) if *number == count => on_request.take(),
                    _ => None,
                }
            };
            if let Some((_, action)) = action {
                action();
            }
            match self.answer(path) {
                Ok((_, body)) if body.len() as u64 > max_bytes => Err(TransportError::TooLarge),
                answer => answer,
            }
        }
    }

    struct Rig {
        dir: std::path::PathBuf,
        fetch: Arc<Scripted>,
        blocked: Arc<AtomicBool>,
        service: GameDataService,
    }

    impl Rig {
        fn new(fetch: Scripted, keys: Vec<DataKey>) -> Self {
            Self::build(temp_dir("delivery"), false, fetch, keys, 1, 5)
        }

        /// A second run of the app over the data folder of `earlier`.
        fn restart(earlier: Rig, fetch: Scripted, keys: Vec<DataKey>) -> Self {
            let dir = earlier.dir.clone();
            std::mem::forget(earlier);
            Self::build(dir, false, fetch, keys, 1, 5)
        }

        fn build(
            dir: std::path::PathBuf,
            installer: bool,
            fetch: Scripted,
            keys: Vec<DataKey>,
            settle_looks: u32,
            poll_ms: u64,
        ) -> Self {
            let blocked = Arc::new(AtomicBool::new(false));
            let fetch = Arc::new(fetch);
            let flag = blocked.clone();
            let resources = dir.join("resources");
            let service = GameDataService::with_parts(
                &dir,
                installer.then_some(resources.as_path()),
                keys,
                fetch.clone(),
                Arc::new(move || flag.load(Ordering::SeqCst)),
                Pace {
                    retry_delay: Duration::ZERO,
                    phase_poll: Duration::from_millis(poll_ms),
                    settle_looks,
                },
            );
            Self {
                dir,
                fetch,
                blocked,
                service,
            }
        }

        fn view(&self, key: &str) -> Value {
            self.service.view()[key].clone()
        }

        fn wait_for_phase(&self, phase: &str) {
            for _ in 0..5000 {
                if self.view("phase") == phase {
                    return;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            panic!("phase {phase} not reached: {}", self.service.view());
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn the_dataset_build_is_the_build_of_the_compiled_in_numbers_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/assets/game-data");
        let mut found = Vec::new();
        for patch in std::fs::read_dir(&root).unwrap().flatten() {
            for file in std::fs::read_dir(patch.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                let name = file.file_name().to_string_lossy().into_owned();
                if name.starts_with("gamedata-b") && name.ends_with(".numbers.json") {
                    let value: Value =
                        serde_json::from_slice(&std::fs::read(file.path()).unwrap()).unwrap();
                    found.push((name, value["build"].as_u64()));
                }
            }
        }
        assert_eq!(
            found,
            [(
                format!("gamedata-b{DATASET_BUILD}.numbers.json"),
                Some(u64::from(DATASET_BUILD))
            )]
        );
    }

    #[test]
    fn every_compiled_in_data_key_parses_and_the_origin_is_fixed() {
        assert_eq!(data_keys().len(), DATA_KEYS.len());
        assert_eq!(HOST, "wmmvawvfnwdfzxvumlfc.supabase.co");
        assert_eq!(
            object_path(MANIFEST),
            "/storage/v1/object/public/game-data/v1/b6997/manifest.json"
        );
        // A file is read up to its declared size, and never less than the floor.
        assert_eq!(body_limit(25), Some(16 * 1024));
        assert_eq!(body_limit(64 * 1024), Some(64 * 1024));
        assert_eq!(body_limit(1024 * 1024), Some(1024 * 1024));
    }

    #[test]
    fn a_draft_a_pre_game_and_a_match_hold_requests_back_and_nothing_else_does() {
        use kohbor_gsi::admission::Phase as Game;
        for (phase, held) in [
            (Some(Game::Draft), true),
            (Some(Game::Pregame), true),
            (Some(Game::Live), true),
            (Some(Game::PostGame), false),
            (None, false),
        ] {
            assert_eq!(holds_back(phase), held, "{phase:?}");
        }
        // The pace of a real run: the start round waits ten seconds of clear looks.
        let pace = Pace::default();
        assert_eq!(
            pace.phase_poll * (pace.settle_looks - 1),
            Duration::from_secs(10)
        );
    }

    #[test]
    fn a_host_without_a_key_requests_nothing() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), Vec::new());
        rig.service.start();
        assert_eq!(rig.service.refresh(), json!({"started": false}));
        rig.service.run(2, 1);
        assert!(rig.fetch.paths().is_empty());
        assert_eq!(rig.view("code"), "no_data_key");
        assert_eq!(rig.view("set"), "none");
        assert_eq!(rig.view("phase"), "idle");
    }

    #[test]
    fn a_complete_installer_set_requests_nothing() {
        let vectors = vectors();
        let dir = temp_dir("delivery-installer");
        write_installer(&dir.join("resources"));
        let rig = Rig::build(
            dir,
            true,
            Scripted::base(&vectors),
            test_keys(&vectors),
            1,
            5,
        );
        rig.service.start();
        assert_eq!(rig.service.refresh(), json!({"started": false}));
        rig.service.run(2, 1);
        assert!(rig.fetch.paths().is_empty());
        assert_eq!(rig.view("set"), "installer");
        assert_eq!(rig.view("code"), Value::Null);
        assert_eq!(rig.view("fetched_at"), Value::Null);
    }

    #[test]
    fn a_first_delivery_requests_the_manifest_and_its_text_and_images_and_stores_them() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        rig.service.run(2, 1);

        // Only paths made from the dataset build and the manifest's file names, each read up to
        // the size the manifest declares. The cooldown table is not a file of this requirement.
        assert_eq!(
            *lock(&rig.fetch.asked),
            [
                (MANIFEST.to_owned(), 64 * 1024),
                (TEXT.to_owned(), 25),
                (KOBOLD.to_owned(), 25),
                (ALPHA_WOLF.to_owned(), 25),
            ]
        );
        assert_eq!(rig.view("phase"), "done");
        assert_eq!(rig.view("set"), "cache");
        assert_eq!(rig.view("code"), Value::Null);
        assert_eq!(
            (rig.view("fetched_files"), rig.view("fetched_bytes")),
            (json!(3), json!(75))
        );
        assert!(rig.view("fetched_at").as_u64().is_some());

        let files = bodies(&vectors["files"]);
        assert_eq!(
            rig.service
                .cached_text(6997)
                .map(String::into_bytes)
                .as_ref(),
            Some(&files[TEXT])
        );
        assert_eq!(
            rig.service
                .cached_image(6997, "npc_dota_neutral_kobold")
                .as_ref(),
            Some(&files[KOBOLD])
        );
        assert_eq!(
            rig.service.cached_image(6997, "npc_dota_neutral_ghost"),
            None
        );
        assert_eq!(rig.service.cached_image(6997, "../kobold"), None);
        assert_eq!(rig.service.cached_text(6998), None);
        assert_eq!(
            rig.service.cached_image(6998, "npc_dota_neutral_kobold"),
            None
        );
    }

    #[test]
    fn a_complete_cached_set_requests_nothing_after_a_restart() {
        let vectors = vectors();
        let first = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        first.service.run(2, 1);

        let again = Rig::restart(first, Scripted::base(&vectors), test_keys(&vectors));
        again.service.start();
        assert_eq!(again.service.refresh(), json!({"started": false}));
        again.service.run(2, 1);
        assert!(again.fetch.paths().is_empty());
        assert_eq!(again.view("set"), "cache");
        assert!(again.service.cached_text(6997).is_some());

        // Without the key that signed it, the cached set is not used.
        let keyless = Rig::restart(again, Scripted::base(&vectors), Vec::new());
        assert_eq!(keyless.view("set"), "none");
        assert_eq!(keyless.service.cached_text(6997), None);
    }

    #[test]
    fn a_failed_round_is_retried_once_and_no_more() {
        let vectors = vectors();
        let good = case_manifest(&vectors, "valid");

        // A network failure, then success.
        let fetch = Scripted::base(&vectors);
        *lock(&fetch.manifests) = vec![Err(TransportError::Network), Ok((200, good.clone()))];
        let rig = Rig::new(fetch, test_keys(&vectors));
        rig.service.run(2, 1);
        assert_eq!(
            rig.fetch.paths(),
            [MANIFEST, MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]
        );
        assert_eq!(rig.view("phase"), "done");

        // Two failures: two attempts, then the reason.
        for (answer, code) in [
            (Err(TransportError::Network), "network"),
            (Err(TransportError::Timeout), "timeout"),
            (Err(TransportError::TooLarge), "too_large"),
            (Err(TransportError::NotSent), "not_sent"),
            (Ok((404, Vec::new())), "manifest_missing"),
            (Ok((400, Vec::new())), "manifest_missing"),
            (Ok((500, Vec::new())), "http_error"),
            (Ok((301, Vec::new())), "http_error"),
            (Ok((204, Vec::new())), "http_error"),
        ] {
            let fetch = Scripted::failing_manifest(&vectors, answer);
            let rig = Rig::new(fetch, test_keys(&vectors));
            rig.service.run(2, 1);
            assert_eq!(rig.fetch.paths(), [MANIFEST, MANIFEST], "{code}");
            assert_eq!(rig.view("phase"), "failed", "{code}");
            assert_eq!(rig.view("code"), code);
            assert_eq!(rig.view("set"), "none", "{code}");
        }

        // The start round is the one with the retry; the user's retry is one attempt.
        let fetch = Scripted::failing_manifest(&vectors, Err(TransportError::Network));
        let rig = Rig::new(fetch, test_keys(&vectors));
        rig.service.start();
        rig.wait_for_phase("failed");
        assert_eq!(rig.fetch.paths(), [MANIFEST, MANIFEST]);
        assert_eq!(rig.service.refresh(), json!({"started": true}));
        for _ in 0..5000 {
            if rig.fetch.paths().len() == 3 && rig.view("phase") == "failed" {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(rig.fetch.paths(), [MANIFEST, MANIFEST, MANIFEST]);
        assert_eq!(rig.view("phase"), "failed");
    }

    #[test]
    fn a_refused_manifest_stores_nothing() {
        let vectors = vectors();
        let mut too_large = case_manifest(&vectors, "valid");
        too_large.resize(64 * 1024 + 1, b' ');
        for (manifest, code) in [
            (
                case_manifest(&vectors, "signed_by_wrong_key_with_known_id"),
                "bad_signature",
            ),
            (b"not json".to_vec(), "manifest_not_json"),
            // The transport stops reading at the manifest cap.
            (too_large, "too_large"),
            // Signed by the test key for build 1: a manifest for another build.
            (case_manifest(&vectors, "valid_build_lowest"), "other_build"),
            (
                case_manifest(&vectors, "total_above_cap"),
                "total_too_large",
            ),
        ] {
            let fetch = Scripted::failing_manifest(&vectors, Ok((200, manifest)));
            let rig = Rig::new(fetch, test_keys(&vectors));
            rig.service.run(1, 1);
            assert_eq!(rig.view("code"), code);
            assert_eq!(rig.fetch.paths(), [MANIFEST], "{code}");
            assert_eq!(rig.view("set"), "none", "{code}");
            assert!(!rig.dir.join("gamedata-cache").exists(), "{code}");
        }
    }

    #[test]
    fn a_file_that_fails_is_never_shown_and_the_others_are() {
        let vectors = vectors();
        let files = bodies(&vectors["files"]);
        let mut wrong = files[KOBOLD].clone();
        *wrong.last_mut().unwrap() ^= 1;
        let mut longer = files[KOBOLD].clone();
        longer.push(0);
        let cases: [(&str, Answer); 6] = [
            ("file_hash", Ok((200, wrong))),
            ("too_large", Ok((200, longer))),
            ("file_size", Ok((200, Vec::new()))),
            ("file_missing", Ok((404, Vec::new()))),
            ("file_missing", Ok((400, Vec::new()))),
            ("too_large", Err(TransportError::TooLarge)),
        ];
        for (code, answer) in cases {
            let mut fetch = Scripted::base(&vectors);
            fetch.failing.insert(KOBOLD, answer);
            let rig = Rig::new(fetch, test_keys(&vectors));
            rig.service.run(1, 1);
            assert_eq!(rig.view("code"), code);
            assert_eq!(
                rig.fetch.paths(),
                [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF],
                "{code}"
            );
            assert_eq!(rig.view("phase"), "failed", "{code}");
            assert_eq!(rig.view("set"), "partial", "{code}");
            assert_eq!(
                (rig.view("fetched_files"), rig.view("failed_files")),
                (json!(2), json!(1))
            );
            assert_eq!(
                rig.service.cached_image(6997, "npc_dota_neutral_kobold"),
                None,
                "{code}"
            );
            assert!(rig.service.cached_text(6997).is_some(), "{code}");
            assert!(rig
                .service
                .cached_image(6997, "npc_dota_neutral_alpha_wolf")
                .is_some());
        }

        // A failure of the route ends the round: an outage is not met with a request per file.
        let mut fetch = Scripted::base(&vectors);
        fetch.failing.insert(TEXT, Ok((503, Vec::new())));
        let rig = Rig::new(fetch, test_keys(&vectors));
        rig.service.run(1, 1);
        assert_eq!(rig.fetch.paths(), [MANIFEST, TEXT]);
        assert_eq!(rig.view("code"), "http_error");
    }

    #[test]
    fn a_text_file_for_another_build_and_a_file_that_is_no_png_are_never_shown() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::section(&vectors, "broken"), test_keys(&vectors));
        rig.service.run(2, 1);
        assert_eq!(rig.view("code"), "file_other_build");
        assert_eq!(rig.view("set"), "partial");
        assert_eq!(rig.service.cached_text(6997), None);
        assert_eq!(
            rig.service.cached_image(6997, "npc_dota_neutral_kobold"),
            None
        );
        assert!(rig
            .service
            .cached_image(6997, "npc_dota_neutral_alpha_wolf")
            .is_some());
        assert!(!rig.fetch.paths().iter().any(|path| path == NUMBERS));
    }

    #[test]
    fn a_later_publish_that_fails_keeps_the_files_in_use() {
        let vectors = vectors();
        let base = bodies(&vectors["files"]);
        // The first publish arrives without the kobold portrait: a partial set is in use.
        let mut fetch = Scripted::base(&vectors);
        fetch.failing.insert(KOBOLD, Ok((404, Vec::new())));
        let first = Rig::new(fetch, test_keys(&vectors));
        first.service.run(1, 1);
        assert_eq!(first.view("set"), "partial");

        // After a restart the origin serves a later publish. Its text file arrives and is kept;
        // one portrait is missing and the route fails at the next.
        let mut fetch = Scripted::section(&vectors, "next");
        fetch.failing.insert(KOBOLD, Ok((404, Vec::new())));
        fetch
            .failing
            .insert(ALPHA_WOLF, Err(TransportError::Network));
        let rig = Rig::restart(first, fetch, test_keys(&vectors));
        rig.service.run(1, 1);
        assert_eq!(rig.fetch.paths(), [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]);
        // The page states the first failure of the round.
        assert_eq!(rig.view("code"), "file_missing");
        assert_eq!(rig.view("phase"), "failed");
        assert_eq!(
            (rig.view("fetched_files"), rig.view("failed_files")),
            (json!(1), json!(2))
        );

        // The manifest in use is still the first one, with the text and portrait it named.
        assert_eq!(
            rig.service
                .cached_text(6997)
                .map(String::into_bytes)
                .as_ref(),
            Some(&base[TEXT])
        );
        assert_eq!(
            rig.service
                .cached_image(6997, "npc_dota_neutral_alpha_wolf")
                .as_ref(),
            Some(&base[ALPHA_WOLF])
        );
        assert_eq!(
            rig.service
                .cached_image(6997, "npc_dota_neutral_harpy_scout"),
            None,
            "a unit only the later publish names"
        );
        assert_eq!(rig.view("set"), "partial");

        // The withdrawn first publish is not taken again once the later one was seen.
        let again = Rig::restart(rig, Scripted::base(&vectors), test_keys(&vectors));
        again.service.run(1, 1);
        assert_eq!(again.view("code"), "lower_sequence");
        assert_eq!(again.fetch.paths(), [MANIFEST]);
        assert!(again.service.cached_text(6997).is_some());
    }

    #[test]
    fn a_cached_file_that_was_changed_on_disk_is_not_shown_and_is_requested_again() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        rig.service.run(2, 1);
        assert_eq!(rig.view("phase"), "done");
        let files_dir = rig.dir.join("gamedata-cache").join("b6997").join("files");
        let text = std::fs::read_dir(&files_dir)
            .unwrap()
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().ends_with(".text"))
            .unwrap()
            .path();
        std::fs::write(&text, br#"{"build":6997,"units":{"x":1}}"#).unwrap();

        // In the same run: the read finds the change, and the page is told.
        assert_eq!(rig.service.cached_text(6997), None);
        assert_eq!(rig.view("set"), "partial");
        assert_eq!(rig.view("phase"), "idle");
        assert_eq!(rig.view("code"), "cache_changed");

        // After a restart the changed file does not count as held, and the round asks for it.
        let again = Rig::restart(rig, Scripted::base(&vectors), test_keys(&vectors));
        assert_eq!(again.view("set"), "partial");
        assert_eq!(again.service.cached_text(6997), None);
        again.service.run(2, 1);
        assert_eq!(again.fetch.paths(), [MANIFEST, TEXT]);
        assert_eq!(again.view("set"), "cache");
        assert!(again.service.cached_text(6997).is_some());
    }

    #[test]
    fn nothing_is_requested_during_a_draft_a_pre_game_or_a_match_and_the_round_runs_after() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        rig.blocked.store(true, Ordering::SeqCst);
        rig.service.start();
        rig.wait_for_phase("waiting_match");
        std::thread::sleep(Duration::from_millis(60));
        assert!(rig.fetch.paths().is_empty());
        // A user action while a round waits starts no second one.
        assert_eq!(rig.service.refresh(), json!({"started": false}));

        rig.blocked.store(false, Ordering::SeqCst);
        rig.wait_for_phase("done");
        assert_eq!(rig.fetch.paths(), [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]);
        assert_eq!(rig.view("set"), "cache");
    }

    #[test]
    fn the_start_round_waits_until_game_state_had_time_to_arrive() {
        let vectors = vectors();
        // Three clear looks 150 ms apart: no request before 300 ms.
        let rig = Rig::build(
            temp_dir("delivery-settle"),
            false,
            Scripted::base(&vectors),
            test_keys(&vectors),
            3,
            150,
        );
        rig.service.start();
        // The app was started during a match; the first game state arrives a moment later.
        rig.blocked.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(700));
        assert!(rig.fetch.paths().is_empty());
        assert_eq!(rig.view("phase"), "waiting_match");

        rig.blocked.store(false, Ordering::SeqCst);
        rig.wait_for_phase("done");
        assert_eq!(rig.fetch.paths(), [MANIFEST, TEXT, KOBOLD, ALPHA_WOLF]);
    }

    #[test]
    fn a_round_that_a_draft_interrupts_waits_and_goes_on_without_using_an_attempt() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        // The draft starts while the text file is being fetched.
        let flag = rig.blocked.clone();
        rig.fetch
            .during_request(2, move || flag.store(true, Ordering::SeqCst));
        let service = rig.service.clone();
        let round = std::thread::spawn(move || service.run(1, 1));
        rig.wait_for_phase("waiting_match");
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(rig.fetch.paths(), [MANIFEST, TEXT]);
        assert_eq!(rig.view("set"), "partial");

        // The match ends: the one attempt is still there, and the text file is not asked twice.
        rig.blocked.store(false, Ordering::SeqCst);
        round.join().unwrap();
        assert_eq!(rig.view("phase"), "done");
        assert_eq!(rig.view("set"), "cache");
        assert_eq!(
            rig.fetch.paths(),
            [MANIFEST, TEXT, MANIFEST, KOBOLD, ALPHA_WOLF]
        );
    }

    #[test]
    fn a_phase_that_keeps_changing_ends_the_run_after_a_bounded_number_of_requests() {
        let vectors = vectors();
        let mut script = Scripted::base(&vectors);
        // Nothing is kept, so every round has the same two requests to make.
        script.failing.insert(TEXT, Ok((404, Vec::new())));
        script.failing.insert(KOBOLD, Ok((404, Vec::new())));
        script.failing.insert(ALPHA_WOLF, Ok((404, Vec::new())));
        let fetch = Arc::new(script);
        let dir = temp_dir("delivery-flap");
        // The phase is clear at every look before a round and before its manifest request, and
        // a draft is reported at the first look after each request: every round is held back
        // after one request.
        let asked = fetch.clone();
        let seen = Mutex::new(0usize);
        let blocked: Blocked = Arc::new(move || {
            let count = lock(&asked.asked).len();
            let mut seen = lock(&seen);
            let new_request = count > *seen;
            *seen = count;
            new_request
        });
        let service = GameDataService::with_parts(
            &dir,
            None,
            test_keys(&vectors),
            fetch.clone(),
            blocked,
            Pace {
                retry_delay: Duration::ZERO,
                phase_poll: Duration::from_millis(1),
                settle_looks: 1,
            },
        );
        service.run(2, 1);
        let view = service.view();
        assert_eq!(view["phase"], "failed");
        assert_eq!(view["code"], "not_sent");
        let paths = fetch.paths();
        assert!(paths.iter().all(|path| path == MANIFEST), "{paths:?}");
        assert_eq!(paths.len(), usize::from(MAX_HELD_BACK) + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_the_switch_off_nothing_is_requested_and_earlier_files_stay_in_use() {
        let vectors = vectors();
        // A partial set from an earlier run.
        let mut fetch = Scripted::base(&vectors);
        fetch.failing.insert(KOBOLD, Ok((404, Vec::new())));
        let first = Rig::new(fetch, test_keys(&vectors));
        first.service.run(1, 1);

        let rig = Rig::restart(first, Scripted::base(&vectors), test_keys(&vectors));
        let off = rig.service.set_prefs(&json!({"enabled": false})).unwrap();
        assert!(!off.enabled);
        rig.service.start();
        assert_eq!(rig.service.refresh(), json!({"started": false}));
        rig.service.run(2, 1);
        assert!(rig.fetch.paths().is_empty());
        assert_eq!(rig.view("code"), "switched_off");
        assert_eq!(rig.view("enabled"), false);
        assert!(rig.service.cached_text(6997).is_some());
        assert!(rig
            .service
            .cached_image(6997, "npc_dota_neutral_alpha_wolf")
            .is_some());

        // The switch is persisted: the next run starts with it off and requests nothing.
        assert!(!load_prefs(&rig.dir.join(PREFS_FILE)).enabled);
        let next = Rig::restart(rig, Scripted::base(&vectors), test_keys(&vectors));
        next.service.start();
        next.service.run(2, 1);
        assert!(next.fetch.paths().is_empty());

        // Switching it on is a user action that starts one round.
        next.service.set_prefs(&json!({"enabled": true})).unwrap();
        next.wait_for_phase("done");
        assert_eq!(next.fetch.paths(), [MANIFEST, KOBOLD]);
        assert_eq!(next.view("set"), "cache");
    }

    #[test]
    fn switching_off_during_a_round_stops_it_before_the_next_request() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        let service = rig.service.clone();
        rig.fetch.during_request(2, move || {
            service.set_prefs(&json!({"enabled": false})).unwrap();
        });
        rig.service.run(2, 1);
        assert_eq!(rig.fetch.paths(), [MANIFEST, TEXT]);
        assert_eq!(rig.view("code"), "switched_off");
        assert_eq!(rig.view("phase"), "idle");
        // The text file that was being fetched was verified and stays in use.
        assert!(rig.service.cached_text(6997).is_some());
    }

    #[test]
    fn a_round_that_panics_does_not_leave_the_page_loading() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        rig.fetch
            .during_request(1, || panic!("scripted failure of the transport"));
        let service = rig.service.clone();
        assert!(std::thread::spawn(move || service.run(2, 1))
            .join()
            .is_err());
        assert_eq!(rig.view("phase"), "failed");
        assert_eq!(rig.view("code"), "not_sent");
        // A user action can start a round again.
        assert_eq!(rig.service.refresh(), json!({"started": true}));
        rig.wait_for_phase("done");
    }

    #[test]
    fn a_preferences_patch_takes_the_two_flags_only() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), Vec::new());
        assert_eq!(rig.service.prefs(), GameDataPrefs::default());
        assert!(rig.service.prefs().enabled, "delivery is on by default");
        for bad in [
            json!({}),
            json!([]),
            json!({"enabled": 1}),
            json!({"host": "x"}),
            json!({"enabled": true, "x": 1}),
        ] {
            assert_eq!(
                rig.service.set_prefs(&bad),
                Err("SOURCE_INVALID".to_owned()),
                "{bad}"
            );
        }
        let seen = rig
            .service
            .set_prefs(&json!({"disclosure_seen": true}))
            .unwrap();
        assert!(seen.disclosure_seen && seen.enabled);
        assert_eq!(load_prefs(&rig.dir.join(PREFS_FILE)), seen);
        assert_eq!(rig.view("host"), HOST);
    }

    #[test]
    fn a_preferences_file_that_cannot_be_read_means_off() {
        let dir = temp_dir("delivery-prefs");
        let path = dir.join(PREFS_FILE);
        assert!(load_prefs(&path).enabled, "no file: the default");
        for unreadable in [
            "",
            "not json",
            r#"{"schema_version":2,"enabled":true,"disclosure_seen":true}"#,
            r#"{"schema_version":1,"enabled":true,"disclosure_seen":true,"later_field":1}"#,
            r#"{"schema_version":1,"enabled":true}"#,
        ] {
            std::fs::write(&path, unreadable).unwrap();
            assert!(!load_prefs(&path).enabled, "{unreadable}");
        }
        std::fs::write(
            &path,
            r#"{"schema_version":1,"enabled":true,"disclosure_seen":false}"#,
        )
        .unwrap();
        assert!(load_prefs(&path).enabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn numbers_lane(rig: &Rig) -> &GameDataService {
        rig.service
            .numbers_lane(Some(6997))
            .expect("the lane of the installed build")
    }

    fn wait_for_lane(lane: &GameDataService, phase: &str) {
        for _ in 0..5000 {
            if lane.view()["phase"] == phase {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("phase {phase} not reached: {}", lane.view());
    }

    #[test]
    fn the_cooldown_table_of_the_installed_build_is_fetched_then_used_as_cached() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        assert!(rig.service.cooldown_table(6997).is_none(), "no lane yet");
        numbers_lane(&rig).run(2, 1);
        // Only the manifest of the installed build and the table it names: no text, no image.
        assert_eq!(rig.fetch.paths(), [MANIFEST, NUMBERS]);
        let files = bodies(&vectors["files"]);
        let table = rig.service.cooldown_table(6997).expect("a verified table");
        assert_eq!(table.bytes, files[NUMBERS]);
        assert!(table.delivered, "this run fetched it");
        assert!(rig.service.cooldown_table(6998).is_none());
        // The text and image set is another purpose and is not held.
        assert_eq!(rig.view("set"), "none");

        let again = Rig::restart(rig, Scripted::base(&vectors), test_keys(&vectors));
        let lane = numbers_lane(&again);
        let table = again.service.cooldown_table(6997).expect("cached table");
        assert!(!table.delivered, "an earlier run fetched it");
        lane.run(2, 1);
        assert!(
            again.fetch.paths().is_empty(),
            "a held table is not asked for"
        );

        // Without the key that signed it, the cached table is not used.
        let keyless = Rig::restart(again, Scripted::base(&vectors), Vec::new());
        numbers_lane(&keyless);
        assert!(keyless.service.cooldown_table(6997).is_none());
    }

    #[test]
    fn the_cooldown_table_lane_asks_nothing_without_a_key_a_build_or_the_switch() {
        let vectors = vectors();
        let keyless = Rig::new(Scripted::base(&vectors), Vec::new());
        assert!(keyless.service.numbers_lane(None).is_none());
        let lane = numbers_lane(&keyless);
        assert!(!lane.spawn(1, 1));
        lane.run(2, 1);
        assert!(keyless.fetch.paths().is_empty());
        assert_eq!(lane.view()["code"], "no_data_key");

        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        rig.service.set_prefs(&json!({"enabled": false})).unwrap();
        let lane = numbers_lane(&rig);
        assert!(!lane.spawn(1, 1));
        lane.run(2, 1);
        assert!(rig.fetch.paths().is_empty());
        assert_eq!(lane.view()["code"], "switched_off");
        // Only the build the lane was opened for is served.
        assert!(rig.service.numbers_lane(Some(6998)).is_none());
    }

    #[test]
    fn the_cooldown_table_waits_for_a_match_and_switching_on_starts_its_round() {
        let vectors = vectors();
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        rig.blocked.store(true, Ordering::SeqCst);
        let lane = numbers_lane(&rig);
        assert!(lane.spawn(2, 1));
        wait_for_lane(lane, "waiting_match");
        std::thread::sleep(Duration::from_millis(60));
        assert!(rig.fetch.paths().is_empty());
        rig.blocked.store(false, Ordering::SeqCst);
        wait_for_lane(lane, "done");
        assert_eq!(rig.fetch.paths(), [MANIFEST, NUMBERS]);

        // Off, then on: the switch is one for both lanes, and switching on starts both rounds.
        let rig = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        let lane = numbers_lane(&rig);
        rig.service.set_prefs(&json!({"enabled": false})).unwrap();
        assert!(!lane.spawn(1, 1));
        rig.service.set_prefs(&json!({"enabled": true})).unwrap();
        wait_for_lane(lane, "done");
        rig.wait_for_phase("done");
        let paths = rig.fetch.paths();
        assert!(paths.iter().any(|path| path == NUMBERS), "{paths:?}");
        assert!(rig.service.cooldown_table(6997).is_some());
    }

    #[test]
    fn a_table_that_changed_on_disk_is_not_used_and_a_failed_round_reports_its_reason() {
        let vectors = vectors();
        let first = Rig::new(Scripted::base(&vectors), test_keys(&vectors));
        numbers_lane(&first).run(2, 1);
        assert!(first.service.cooldown_table(6997).is_some());

        // The same manifest cannot repair a table that changed on disk: it is asked for again,
        // and while the origin fails the earlier verified table is not shown.
        let dir = first.dir.clone();
        let hash: String = {
            let table = first.service.cooldown_table(6997).unwrap();
            crate::gamedata_store::tests::hex_of(&table.sha256)
        };
        let file = dir
            .join("gamedata-cache")
            .join("b6997")
            .join("files")
            .join(format!("{hash}.numbers"));
        std::fs::write(&file, b"{\"build\":6997,\"heroes\":[1]}").unwrap();
        let broken = Rig::restart(
            first,
            Scripted::failing_manifest(&vectors, Err(TransportError::Network)),
            test_keys(&vectors),
        );
        let lane = numbers_lane(&broken);
        assert!(
            broken.service.cooldown_table(6997).is_none(),
            "changed file is not used"
        );
        lane.run(2, 1);
        assert_eq!(lane.view()["phase"], "failed");
        assert_eq!(lane.view()["code"], "network");
        assert!(broken.service.cooldown_table(6997).is_none());
    }
}

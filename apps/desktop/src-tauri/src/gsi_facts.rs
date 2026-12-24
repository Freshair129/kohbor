//! Read-only facts for the first-use GSI setup steps (GSI-INTAKE-SPEC §9.1).
//!
//! Everything here is observed, never assumed: what cannot be read is `unknown`. No path, hash,
//! token, process id or name is returned or logged. Nothing is written and no game memory is read;
//! the Dota 2 process is opened only to ask for its start time.

use crate::intake::{self, lock, GameLookup, Runtime};
use crate::util::sha256_hex;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

const SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GameLookupFact {
    Found,
    SteamMissing,
    NotFound,
    Multiple,
}

/// The owned configuration file compared with the hash recorded in settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ConfigFileFact {
    NotRecorded,
    Match,
    Absent,
    Changed,
    Unknown,
}

/// When the running Dota 2 process started, compared with when the owned file was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DotaStartFact {
    Closed,
    BeforeConfig,
    AfterConfig,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct GsiSetupFacts {
    schema_version: &'static str,
    game_lookup: GameLookupFact,
    config_file: ConfigFileFact,
    dota_start: DotaStartFact,
    first_data: bool,
    auth_rejected_age_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GameProcess {
    /// The process list could not be read.
    Unknown,
    Closed,
    /// `None` when the start time could not be read.
    Running(Option<SystemTime>),
}

pub(crate) fn read(runtime: &Runtime) -> GsiSetupFacts {
    read_using(runtime, intake::look_up_game, game_process)
}

/// `read` with the Steam lookup and the process probe injected, so tests touch neither.
fn read_using(
    runtime: &Runtime,
    look_up: impl FnOnce() -> GameLookup,
    process: impl FnOnce() -> GameProcess,
) -> GsiSetupFacts {
    let (data_dir, first_data, auth_rejected_age_ms) = {
        let shared = lock(&runtime.shared);
        (
            shared.data_dir().to_path_buf(),
            shared.first_data_seen(),
            shared.auth_rejected_age_ms_at(Instant::now()),
        )
    };
    // With a game root set (isolated run), setup writes below it and never asks Steam.
    let game_lookup = if runtime.game_root().is_some() {
        GameLookupFact::Found
    } else {
        lookup_fact(&look_up())
    };
    let (config_file, written_at) = config_file(&data_dir);
    GsiSetupFacts {
        schema_version: SCHEMA_VERSION,
        game_lookup,
        config_file,
        dota_start: dota_start(process(), written_at),
        first_data,
        auth_rejected_age_ms,
    }
}

fn lookup_fact(lookup: &GameLookup) -> GameLookupFact {
    match lookup {
        GameLookup::Found(_) => GameLookupFact::Found,
        GameLookup::SteamMissing => GameLookupFact::SteamMissing,
        GameLookup::NotFound => GameLookupFact::NotFound,
        GameLookup::Multiple => GameLookupFact::Multiple,
    }
}

/// The recorded game directory and configuration hash. `Ok(None)` when setup never recorded them;
/// `Err` when the settings file exists but cannot be read, which says nothing either way.
fn recorded_config(data_dir: &Path) -> Result<Option<(PathBuf, String)>, ()> {
    let bytes = match fs::read(intake::settings_path(data_dir)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    let settings: Value = serde_json::from_slice(&bytes).map_err(|_| ())?;
    let gsi = &settings["gsi"];
    Ok(gsi["game_dir"]
        .as_str()
        .zip(gsi["config_sha256"].as_str())
        .map(|(game, sha256)| (PathBuf::from(game), sha256.to_owned())))
}

/// The state of the owned file and, when it could be read, the time it was last written.
fn config_file(data_dir: &Path) -> (ConfigFileFact, Option<SystemTime>) {
    let (game, recorded) = match recorded_config(data_dir) {
        Ok(Some(recorded)) => recorded,
        Ok(None) => return (ConfigFileFact::NotRecorded, None),
        Err(()) => return (ConfigFileFact::Unknown, None),
    };
    let path = intake::owned_config_path(&game);
    match fs::read(&path) {
        Ok(bytes) => {
            let fact = if sha256_hex(&bytes) == recorded {
                ConfigFileFact::Match
            } else {
                ConfigFileFact::Changed
            };
            let written_at = fs::metadata(&path).and_then(|meta| meta.modified()).ok();
            (fact, written_at)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => (ConfigFileFact::Absent, None),
        Err(_) => (ConfigFileFact::Unknown, None),
    }
}

fn dota_start(process: GameProcess, written_at: Option<SystemTime>) -> DotaStartFact {
    match (process, written_at) {
        (GameProcess::Closed, _) => DotaStartFact::Closed,
        (GameProcess::Running(Some(started)), Some(written)) if started > written => {
            DotaStartFact::AfterConfig
        }
        (GameProcess::Running(Some(started)), Some(written)) if started < written => {
            DotaStartFact::BeforeConfig
        }
        _ => DotaStartFact::Unknown,
    }
}

fn game_process() -> GameProcess {
    match intake::game_process_id() {
        None => GameProcess::Unknown,
        Some(None) => GameProcess::Closed,
        Some(Some(process_id)) => GameProcess::Running(process_started_at(process_id)),
    }
}

#[cfg(windows)]
fn process_started_at(process_id: u32) -> Option<SystemTime> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let (mut created, mut exited) = (FILETIME::default(), FILETIME::default());
    let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
    // SAFETY: the handle is checked, used only for this call and closed; all four outputs are
    // valid for writes.
    let read = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let read = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        let _ = CloseHandle(process);
        read
    };
    read.ok()?;
    system_time_from_filetime(
        (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime),
    )
}

#[cfg(not(windows))]
fn process_started_at(_process_id: u32) -> Option<SystemTime> {
    None
}

/// A `FILETIME` counts 100 ns ticks from 1601-01-01; times before 1970 are not process times.
#[cfg(windows)]
fn system_time_from_filetime(ticks: u64) -> Option<SystemTime> {
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    const TICKS_PER_SECOND: u64 = 10_000_000;
    let ticks = ticks.checked_sub(UNIX_EPOCH_TICKS)?;
    let nanos = u32::try_from((ticks % TICKS_PER_SECOND) * 100).ok()?;
    SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::new(ticks / TICKS_PER_SECOND, nanos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    fn temp_dir(tag: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kohbor-facts-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn library(root: &Path, name: &str) -> PathBuf {
        let lib = root.join(name);
        fs::create_dir_all(lib.join("steamapps/common/dota 2 beta/game/dota/cfg")).unwrap();
        fs::write(
            lib.join("steamapps/appmanifest_570.acf"),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"dota 2 beta\"\n}\n",
        )
        .unwrap();
        lib
    }

    #[test]
    fn lookup_splits_the_three_failures() {
        let root = temp_dir("lookup");
        let one = library(&root, "one");
        let two = library(&root, "two");
        let fact = |libraries| lookup_fact(&intake::look_up_libraries(libraries));
        assert_eq!(fact(None), GameLookupFact::SteamMissing);
        assert_eq!(
            fact(Some(vec![root.join("empty")])),
            GameLookupFact::NotFound
        );
        assert_eq!(
            fact(Some(vec![one.clone(), two.clone()])),
            GameLookupFact::Multiple
        );
        assert_eq!(fact(Some(vec![one.clone()])), GameLookupFact::Found);
        // Setup still reports every failure with the one existing code.
        assert_eq!(
            intake::find_game([root.join("empty")]),
            Err("GSI_GAME_NOT_FOUND")
        );
        assert_eq!(intake::find_game([one, two]), Err("GSI_GAME_NOT_FOUND"));
    }

    #[test]
    fn config_file_states() {
        let data = temp_dir("config-data");
        let game = temp_dir("config-game");
        let target = intake::owned_config_path(&game);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        // No settings file, then settings without a recorded setup.
        assert_eq!(config_file(&data).0, ConfigFileFact::NotRecorded);
        let settings = intake::settings_path(&data);
        fs::write(&settings, intake::default_settings().to_string()).unwrap();
        assert_eq!(config_file(&data).0, ConfigFileFact::NotRecorded);
        // A settings file that cannot be parsed says nothing either way.
        fs::write(&settings, "{ not json").unwrap();
        assert_eq!(config_file(&data).0, ConfigFileFact::Unknown);

        let recorded = json!({"gsi": {"game_dir": game.to_string_lossy(),
                                      "config_sha256": sha256_hex(b"owned")}});
        fs::write(&settings, recorded.to_string()).unwrap();
        assert_eq!(config_file(&data), (ConfigFileFact::Absent, None));
        fs::write(&target, "owned").unwrap();
        let (fact, written_at) = config_file(&data);
        assert_eq!(fact, ConfigFileFact::Match);
        assert!(written_at.is_some());
        fs::write(&target, "edited").unwrap();
        assert_eq!(config_file(&data).0, ConfigFileFact::Changed);
        // A directory in the file's place cannot be read and is not "not found".
        fs::remove_file(&target).unwrap();
        fs::create_dir(&target).unwrap();
        assert_eq!(config_file(&data), (ConfigFileFact::Unknown, None));
    }

    #[test]
    fn dota_start_compares_process_and_file_time() {
        let written = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let second = Duration::from_secs(1);
        let running = |at| GameProcess::Running(Some(at));
        assert_eq!(
            dota_start(running(written - second), Some(written)),
            DotaStartFact::BeforeConfig
        );
        assert_eq!(
            dota_start(running(written + second), Some(written)),
            DotaStartFact::AfterConfig
        );
        assert_eq!(
            dota_start(running(written), Some(written)),
            DotaStartFact::Unknown
        );
        assert_eq!(
            dota_start(GameProcess::Closed, Some(written)),
            DotaStartFact::Closed
        );
        assert_eq!(dota_start(GameProcess::Closed, None), DotaStartFact::Closed);
        for process in [GameProcess::Unknown, GameProcess::Running(None)] {
            assert_eq!(dota_start(process, Some(written)), DotaStartFact::Unknown);
        }
        assert_eq!(dota_start(running(written), None), DotaStartFact::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn a_running_process_reports_its_start_time() {
        let started = process_started_at(std::process::id()).expect("own process is readable");
        let age = SystemTime::now()
            .duration_since(started)
            .expect("started in the past");
        assert!(age < Duration::from_secs(3_600), "{age:?}");
    }

    #[test]
    fn payload_has_no_private_value() {
        let data = temp_dir("payload-data");
        let game = temp_dir("payload-game");
        let target = intake::owned_config_path(&game);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, "owned").unwrap();
        fs::write(
            intake::settings_path(&data),
            json!({"gsi": {"game_dir": game.to_string_lossy(),
                           "config_sha256": sha256_hex(b"owned")}})
            .to_string(),
        )
        .unwrap();
        let runtime = Runtime::new(data);
        let facts = read_using(
            &runtime,
            || GameLookup::Found(game.clone()),
            || GameProcess::Closed,
        );
        assert_eq!(
            serde_json::to_value(&facts).unwrap(),
            json!({"schema_version": "1.0.0", "game_lookup": "found", "config_file": "match",
                   "dota_start": "closed", "first_data": false, "auth_rejected_age_ms": null})
        );
    }

    #[test]
    fn a_game_root_is_found_without_asking_steam() {
        let runtime = Runtime::new(temp_dir("root-data"));
        runtime.set_game_root(temp_dir("root-game"));
        let facts = read_using(
            &runtime,
            || panic!("Steam must not be read"),
            || GameProcess::Unknown,
        );
        assert_eq!(facts.game_lookup, GameLookupFact::Found);
        assert_eq!(facts.config_file, ConfigFileFact::NotRecorded);
        assert_eq!(facts.dota_start, DotaStartFact::Unknown);
    }
}

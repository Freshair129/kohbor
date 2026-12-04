use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub const ENGINE_VERSION: &str = "0.5.0";
pub const ENGINE_SHA256: &str = "c3aa986727cd53b83f560336ef60edfa47b89a6a25e0d191d706cec5e8953f4b";
pub const ENGINE_SIZE_BYTES: u64 = 5_334_528;
#[cfg(test)]
pub const ENGINE_SOURCE_COMMIT: &str = "240f694495a3e93a82bf77f60d6295096a89eeef";
pub const BUNDLE_SCHEMA: &str = "3.3";
pub const MAX_DEM_BYTES: u64 = 400 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
pub const MAX_MATCH_BYTES: u64 = 48 * 1024 * 1024;
pub const MAX_WORLD_BYTES: u64 = 24 * 1024 * 1024;
pub const MAX_BUNDLE_BYTES: u64 = MAX_MANIFEST_BYTES + MAX_MATCH_BYTES + MAX_WORLD_BYTES;
pub const ENGINE_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_CAPTURE_BYTES: usize = 1024 * 1024;
const PROCESS_POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EngineFailure {
    Unavailable,
    HashMismatch,
    SpawnFailed,
    Timeout,
    OutputTooLarge,
    CaptureTooLarge,
    MatchBecameActive,
    NeedsPack,
    InvalidInput,
    SourceMissing,
    EngineFailed,
    InvalidProtocol,
    InvalidBundle,
    StorageConflict,
}

impl EngineFailure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "engine_unavailable",
            Self::HashMismatch => "engine_hash_mismatch",
            Self::SpawnFailed => "engine_spawn_failed",
            Self::Timeout => "timeout",
            Self::OutputTooLarge => "output_too_large",
            Self::CaptureTooLarge => "engine_output_too_large",
            Self::MatchBecameActive => "match_active",
            Self::NeedsPack => "needs_pack",
            Self::InvalidInput => "invalid_input",
            Self::SourceMissing => "source_missing",
            Self::EngineFailed => "engine_failed",
            Self::InvalidProtocol => "engine_protocol_invalid",
            Self::InvalidBundle => "invalid_bundle",
            Self::StorageConflict => "storage_conflict",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnginePin {
    pub path: PathBuf,
    pub version: &'static str,
    pub sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedBundle {
    pub match_id: String,
    pub engine_version: String,
    pub bundle_bytes: u64,
}

#[derive(Debug)]
pub struct EngineRun {
    pub engine_version: String,
    pub engine_sha256: String,
    pub stderr_code: Option<&'static str>,
}

struct CapturedChild {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

struct BoundedCapture {
    bytes: Vec<u8>,
    overflowed: bool,
}

fn pinned_hash(hash: &str) -> bool {
    hash.eq_ignore_ascii_case(ENGINE_SHA256)
}

fn supported_bundle_schema(schema: &str) -> bool {
    matches!(schema, "3.0" | "3.1" | "3.2" | BUNDLE_SCHEMA)
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn resolve_engine_path(
    bundled_path: Option<&Path>,
    development_path: Option<&Path>,
    allow_development_path: bool,
) -> Result<EnginePin, EngineFailure> {
    let candidate = preferred_engine_path(bundled_path, development_path, allow_development_path)?;

    let canonical = candidate
        .canonicalize()
        .map_err(|_| EngineFailure::Unavailable)?;
    let size = fs::metadata(&canonical)
        .map_err(|_| EngineFailure::Unavailable)?
        .len();
    if size != ENGINE_SIZE_BYTES {
        return Err(EngineFailure::HashMismatch);
    }
    let digest = sha256_file(&canonical).map_err(|_| EngineFailure::Unavailable)?;
    if !pinned_hash(&digest) {
        return Err(EngineFailure::HashMismatch);
    }
    Ok(EnginePin {
        path: canonical,
        version: ENGINE_VERSION,
        sha256: digest,
    })
}

fn preferred_engine_path<'a>(
    bundled_path: Option<&'a Path>,
    development_path: Option<&'a Path>,
    allow_development_path: bool,
) -> Result<&'a Path, EngineFailure> {
    bundled_path
        .filter(|path| path.is_file())
        .or_else(|| {
            allow_development_path
                .then_some(development_path)
                .flatten()
                .filter(|path| path.is_file())
        })
        .ok_or(EngineFailure::Unavailable)
}

pub fn validate_input_path(path: &Path) -> Result<u64, EngineFailure> {
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dem"))
    {
        return Err(EngineFailure::InvalidInput);
    }
    let metadata = fs::metadata(path).map_err(|_| EngineFailure::InvalidInput)?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_DEM_BYTES {
        return Err(EngineFailure::InvalidInput);
    }
    let mut file = File::open(path).map_err(|_| EngineFailure::InvalidInput)?;
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic)
        .map_err(|_| EngineFailure::InvalidInput)?;
    if &magic != b"PBDEMS2\0" {
        return Err(EngineFailure::InvalidInput);
    }
    Ok(metadata.len())
}

pub(super) fn ensure_idle(match_active: &dyn Fn() -> bool) -> Result<(), EngineFailure> {
    if match_active() {
        Err(EngineFailure::MatchBecameActive)
    } else {
        Ok(())
    }
}

pub fn run_pinned_engine(
    bundled_path: Option<&Path>,
    development_path: Option<&Path>,
    allow_development_path: bool,
    dem_path: &Path,
    output_dir: &Path,
    match_active: &dyn Fn() -> bool,
) -> Result<EngineRun, EngineFailure> {
    let _dem_size = validate_input_path(dem_path)?;
    let pin = resolve_engine_path(bundled_path, development_path, allow_development_path)?;
    ensure_idle(match_active)?;

    let mut command = Command::new(&pin.path);
    command
        .arg("analyze")
        .arg(dem_path)
        .arg("--out")
        .arg(output_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
    }

    let capture = run_child(
        command,
        ENGINE_TIMEOUT,
        || ensure_output_sizes(output_dir),
        match_active,
    )?;

    if !capture.status.success() {
        return match engine_error_code(&capture.stdout).as_deref() {
            Some("unknown_patch") => Err(EngineFailure::NeedsPack),
            Some("not_a_replay" | "truncated") => Err(EngineFailure::InvalidInput),
            _ => Err(EngineFailure::EngineFailed),
        };
    }

    let summary: Value =
        serde_json::from_slice(&capture.stdout).map_err(|_| EngineFailure::InvalidProtocol)?;
    if summary.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(EngineFailure::InvalidProtocol);
    }

    Ok(EngineRun {
        engine_version: pin.version.to_owned(),
        engine_sha256: pin.sha256,
        stderr_code: (!capture.stderr.is_empty()).then_some("ENGINE_STDERR_CAPTURED"),
    })
}

fn engine_error_code(stdout: &[u8]) -> Option<String> {
    let response: Value = serde_json::from_slice(stdout).ok()?;
    let code = response.get("error")?.get("code")?.as_str()?;
    if code.is_empty()
        || code.len() > 64
        || !code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return None;
    }
    Some(code.to_owned())
}

fn run_child(
    mut command: Command,
    timeout: Duration,
    check_output: impl Fn() -> Result<(), EngineFailure>,
    should_cancel: impl Fn() -> bool,
) -> Result<CapturedChild, EngineFailure> {
    if should_cancel() {
        return Err(EngineFailure::MatchBecameActive);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|_| EngineFailure::SpawnFailed)?;
    let stdout = child.stdout.take().ok_or(EngineFailure::SpawnFailed)?;
    let stderr = child.stderr.take().ok_or(EngineFailure::SpawnFailed)?;
    let stdout_overflow = Arc::new(AtomicBool::new(false));
    let stderr_overflow = Arc::new(AtomicBool::new(false));
    let stdout_thread = capture_thread(stdout, stdout_overflow.clone());
    let stderr_thread = capture_thread(stderr, stderr_overflow.clone());
    let started = Instant::now();

    let status = loop {
        if should_cancel() {
            kill_and_wait(&mut child);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(EngineFailure::MatchBecameActive);
        }
        if started.elapsed() >= timeout {
            kill_and_wait(&mut child);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(EngineFailure::Timeout);
        }
        if stdout_overflow.load(Ordering::Relaxed) || stderr_overflow.load(Ordering::Relaxed) {
            kill_and_wait(&mut child);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(EngineFailure::CaptureTooLarge);
        }
        if let Err(error) = check_output() {
            kill_and_wait(&mut child);
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(error);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(PROCESS_POLL),
            Err(_) => {
                kill_and_wait(&mut child);
                let _ = stdout_thread.join();
                let _ = stderr_thread.join();
                return Err(EngineFailure::EngineFailed);
            }
        }
    };

    let stdout = stdout_thread
        .join()
        .map_err(|_| EngineFailure::EngineFailed)?;
    let stderr = stderr_thread
        .join()
        .map_err(|_| EngineFailure::EngineFailed)?;
    if stdout.overflowed || stderr.overflowed {
        return Err(EngineFailure::CaptureTooLarge);
    }
    Ok(CapturedChild {
        status,
        stdout: stdout.bytes,
        stderr: stderr.bytes,
    })
}

fn capture_thread<R: Read + Send + 'static>(
    mut reader: R,
    overflow_flag: Arc<AtomicBool>,
) -> thread::JoinHandle<BoundedCapture> {
    thread::spawn(move || {
        let mut bytes = Vec::with_capacity(MAX_CAPTURE_BYTES.min(16 * 1024));
        let mut chunk = [0u8; 8192];
        let mut overflowed = false;
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let remaining = MAX_CAPTURE_BYTES.saturating_sub(bytes.len());
                    let copied = count.min(remaining);
                    bytes.extend_from_slice(&chunk[..copied]);
                    if copied < count {
                        overflowed = true;
                        overflow_flag.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        BoundedCapture { bytes, overflowed }
    })
}

fn kill_and_wait(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn ensure_output_sizes(output_dir: &Path) -> Result<(), EngineFailure> {
    ensure_output_sizes_with(output_dir, false)
}

/// The library folder also holds the host's own `meta.json`; only `open_bundle` allows it.
const MAX_LIBRARY_META_BYTES: u64 = 64 * 1024;

fn ensure_output_sizes_with(
    output_dir: &Path,
    allow_library_meta: bool,
) -> Result<(), EngineFailure> {
    let Ok(entries) = fs::read_dir(output_dir) else {
        return Ok(());
    };
    let mut total = 0u64;
    for entry in entries {
        let entry = entry.map_err(|_| EngineFailure::OutputTooLarge)?;
        let kind = entry
            .file_type()
            .map_err(|_| EngineFailure::OutputTooLarge)?;
        if !kind.is_file() {
            return Err(EngineFailure::OutputTooLarge);
        }
        let name = entry.file_name();
        let limit = match name.to_str() {
            Some("manifest.json") => MAX_MANIFEST_BYTES,
            Some("match.json") => MAX_MATCH_BYTES,
            Some("world.json") => MAX_WORLD_BYTES,
            Some("meta.json") if allow_library_meta => MAX_LIBRARY_META_BYTES,
            _ => return Err(EngineFailure::InvalidBundle),
        };
        let size = entry
            .metadata()
            .map_err(|_| EngineFailure::OutputTooLarge)?
            .len();
        if size > limit {
            return Err(EngineFailure::OutputTooLarge);
        }
        total = total
            .checked_add(size)
            .ok_or(EngineFailure::OutputTooLarge)?;
        if total > MAX_BUNDLE_BYTES {
            return Err(EngineFailure::OutputTooLarge);
        }
    }
    Ok(())
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, EngineFailure> {
    let file = File::open(path).map_err(|_| EngineFailure::InvalidBundle)?;
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| EngineFailure::InvalidBundle)?;
    if bytes.len() as u64 > limit {
        return Err(EngineFailure::OutputTooLarge);
    }
    Ok(bytes)
}

fn object(value: &Value) -> Option<&serde_json::Map<String, Value>> {
    value.as_object()
}

fn string_field<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str()
}

fn number_field(value: &Value, name: &str) -> bool {
    value.get(name).is_some_and(Value::is_number)
}

fn integer_field(value: &Value, name: &str) -> bool {
    value
        .get(name)
        .is_some_and(|field| field.as_i64().is_some() || field.as_u64().is_some())
}

fn uint_field(value: &Value, name: &str) -> Option<u64> {
    value.get(name)?.as_u64()
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn has_object(value: &Value, name: &str) -> bool {
    value.get(name).is_some_and(Value::is_object)
}

fn has_array(value: &Value, name: &str) -> bool {
    value.get(name).is_some_and(Value::is_array)
}

fn number_array(value: &Value, name: &str) -> bool {
    value
        .get(name)
        .and_then(Value::as_array)
        .is_some_and(|values| values.iter().all(Value::is_number))
}

fn three_number_arrays(value: &Value) -> bool {
    value.as_array().is_some_and(|arrays| {
        arrays.len() == 3
            && arrays.iter().all(|array| {
                array
                    .as_array()
                    .is_some_and(|values| values.iter().all(Value::is_number))
            })
    })
}

fn string_array(value: &Value, name: &str) -> bool {
    value
        .get(name)
        .and_then(Value::as_array)
        .is_some_and(|values| values.iter().all(Value::is_string))
}

fn valid_hero_id(value: &str) -> bool {
    value.strip_prefix("npc_dota_hero_").is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

fn valid_draft_entry(value: &Value) -> bool {
    let Some(entry) = value.as_object() else {
        return false;
    };
    let keys = ["order", "team", "kind", "hero"];
    if entry.len() != keys.len() || !keys.iter().all(|key| entry.contains_key(*key)) {
        return false;
    }
    if entry.get("order").and_then(Value::as_u64).is_none()
        || !matches!(
            entry.get("team").and_then(Value::as_str),
            Some("radiant" | "dire")
        )
        || !matches!(
            entry.get("kind").and_then(Value::as_str),
            Some("pick" | "ban")
        )
    {
        return false;
    }
    match entry.get("hero") {
        Some(value) if value.is_null() => true,
        Some(value) => value.as_str().is_some_and(valid_hero_id),
        None => false,
    }
}

fn validate_reasoned_field(
    value: &Value,
    field: &str,
    reason: &str,
    valid_known: impl Fn(&Value) -> bool,
) -> bool {
    match (value.get(field), value.get(reason)) {
        (None, None) => true,
        (None, Some(_)) => false,
        (Some(value), Some(reason)) if value.is_null() => {
            reason.as_str().is_some_and(|text| !text.is_empty())
        }
        (Some(value), None) if value.is_null() => false,
        (Some(value), None) => valid_known(value),
        (Some(_), Some(_)) => false,
    }
}

fn valid_daynight(value: &Value) -> bool {
    value.as_array().is_some_and(|rows| {
        !rows.is_empty()
            && rows.iter().all(|row| {
                row.as_array().is_some_and(|parts| {
                    parts.len() == 2
                        && parts[0].as_f64().is_some_and(f64::is_finite)
                        && matches!(parts[1].as_str(), Some("day" | "night"))
                })
            })
    })
}

fn valid_modifier_source(value: &Value) -> bool {
    if value.is_null() {
        return true;
    }
    if let Some(hero) = value.as_str() {
        return valid_hero_id(hero);
    }
    value.as_object().is_some_and(|source| {
        source.len() == 2
            && source
                .get("unit")
                .and_then(Value::as_str)
                .is_some_and(|unit| !unit.is_empty())
            && source.get("team").is_some_and(|team| {
                team.is_null() || matches!(team.as_str(), Some("radiant" | "dire" | "neutral"))
            })
    })
}

fn valid_mods_long(value: &Value) -> bool {
    value.as_array().is_some_and(|rows| {
        rows.iter().all(|row| {
            row.as_array().is_some_and(|parts| {
                parts.len() == 5
                    && parts[0].as_f64().is_some_and(f64::is_finite)
                    && (parts[1].is_null() || parts[1].as_f64().is_some_and(f64::is_finite))
                    && parts[2].as_str().is_some_and(|name| !name.is_empty())
                    && valid_modifier_source(&parts[3])
                    && parts[4].as_array().is_some_and(|flags| {
                        flags.iter().all(|flag| {
                            matches!(
                                flag.as_str(),
                                Some("aura" | "permanent" | "stacking" | "subtle")
                            )
                        })
                    })
            })
        })
    })
}

fn valid_mod_stacks(value: &Value) -> bool {
    value.as_array().is_some_and(|rows| {
        rows.iter().all(|row| {
            row.as_array().is_some_and(|parts| {
                parts.len() == 3
                    && parts[0].as_f64().is_some_and(f64::is_finite)
                    && parts[1].as_str().is_some_and(|name| !name.is_empty())
                    && parts[2].as_u64().is_some()
            })
        })
    })
}

fn validate_match_meta_additions(meta: &Value, schema: &str) -> bool {
    validate_reasoned_field(meta, "winner", "winner_reason", |value| {
        matches!(value.as_str(), Some("radiant" | "dire"))
    }) && validate_reasoned_field(meta, "draft", "draft_reason", |value| {
        value
            .as_array()
            .is_some_and(|entries| entries.iter().all(valid_draft_entry))
    }) && validate_reasoned_field(meta, "daynight", "daynight_reason", valid_daynight)
        && (schema != "3.2" && schema != "3.3" || meta.get("daynight").is_some())
        && (schema != "3.3"
            || (meta.get("camps").is_some()
                && validate_reasoned_field(meta, "camps", "camps_reason", valid_camps)
                && uint_field(meta, "gold_unattached").is_some()
                && uint_field(meta, "neut_gold_unattached").is_some()))
}

fn valid_camps(value: &Value) -> bool {
    value.is_null()
        || value.as_array().is_some_and(|camps| {
            camps.iter().all(|camp| {
                let Some(camp) = camp.as_object() else {
                    return false;
                };
                let camp_type = camp.get("type");
                let type_valid = match camp_type {
                    Some(value) if value.is_null() => camp
                        .get("type_reason")
                        .and_then(Value::as_str)
                        .is_some_and(|reason| !reason.is_empty()),
                    Some(value) => {
                        matches!(
                            value.as_str(),
                            Some("small" | "medium" | "large" | "ancient")
                        ) && !camp.contains_key("type_reason")
                    }
                    None => false,
                };
                let expected_len = if camp.get("type").is_some_and(Value::is_null) {
                    5
                } else {
                    4
                };
                camp.len() == expected_len
                    && camp.get("id").and_then(Value::as_u64).is_some()
                    && camp.get("x").and_then(Value::as_i64).is_some()
                    && camp.get("y").and_then(Value::as_i64).is_some()
                    && type_valid
            })
        })
}

fn valid_neut_gold(value: &Value) -> bool {
    value.as_array().is_some_and(|rows| {
        rows.iter().all(|row| {
            row.as_array().is_some_and(|parts| {
                parts.len() == 3
                    && parts[0].as_f64().is_some_and(f64::is_finite)
                    && (parts[1].is_null() || parts[1].as_u64().is_some())
                    && parts[2].as_u64().is_some()
            })
        })
    })
}

fn valid_bounty(value: &Value) -> bool {
    value.is_null()
        || value.as_object().is_some_and(|bounty| {
            bounty
                .iter()
                .all(|(hero, gold)| valid_hero_id(hero) && gold.as_u64().is_some())
        })
}

fn validate_damage_out(value: &Value) -> bool {
    let Some(damage) = value.as_object() else {
        return false;
    };
    let keys = ["total", "p", "m", "u"];
    damage.len() == keys.len()
        && keys
            .iter()
            .all(|key| damage.get(*key).and_then(Value::as_u64).is_some())
}

fn validate_hero_additions(hero: &Value, schema: &str) -> bool {
    let earned_valid = hero.get("gold_earned").is_none_or(|value| {
        value.as_array().is_some_and(|values| {
            values
                .iter()
                .all(|value| value.is_null() || value.as_u64().is_some())
        })
    });
    let final_valid = hero
        .get("gold_earned_final")
        .is_none_or(|value| value.is_null() || value.as_u64().is_some());
    let damage_valid = hero.get("dmg_out").is_none_or(validate_damage_out);
    let mods_long_valid = hero.get("mods_long").is_none_or(valid_mods_long);
    let mod_stacks_valid = hero.get("mod_stacks").is_none_or(valid_mod_stacks);
    let schema32_required = !matches!(schema, "3.2" | "3.3")
        || (hero.get("mods_long").is_some() && hero.get("mod_stacks").is_some());
    let schema33_required = schema != "3.3"
        || (hero.get("neut_gold").is_some()
            && hero
                .get("neut_gold_unattached")
                .and_then(Value::as_u64)
                .is_some()
            && validate_reasoned_field(hero, "neut_gold", "neut_gold_reason", valid_neut_gold));
    earned_valid
        && final_valid
        && damage_valid
        && mods_long_valid
        && mod_stacks_valid
        && schema32_required
        && schema33_required
}

fn validate_manifest(value: &Value) -> Result<String, EngineFailure> {
    object(value).ok_or(EngineFailure::InvalidBundle)?;
    let schema = string_field(value, "schema").ok_or(EngineFailure::InvalidBundle)?;
    if !supported_bundle_schema(schema)
        || string_field(value, "engine_version").is_none_or(|field| field.is_empty())
        || string_field(value, "patch").is_none_or(|field| field.is_empty())
        || uint_field(value, "match_id").is_none_or(|id| id == 0)
        || !has_object(value, "pack")
        || !has_object(value, "files")
        || !has_object(value, "map")
        || !has_object(value, "icons")
        || !has_object(value, "run")
    {
        return Err(EngineFailure::InvalidBundle);
    }
    let dem_sha = string_field(value, "dem_sha256").ok_or(EngineFailure::InvalidBundle)?;
    if !valid_sha256(dem_sha) {
        return Err(EngineFailure::InvalidBundle);
    }
    let pack = value.get("pack").ok_or(EngineFailure::InvalidBundle)?;
    if string_field(pack, "id").is_none() || string_field(pack, "source").is_none() {
        return Err(EngineFailure::InvalidBundle);
    }
    let map = value.get("map").ok_or(EngineFailure::InvalidBundle)?;
    if string_field(map, "image").is_none()
        || string_field(map, "pack_path").is_none()
        || uint_field(map, "size").is_none_or(|size| size == 0)
        || string_field(map, "coord").is_none()
        || !has_object(map, "calibration")
    {
        return Err(EngineFailure::InvalidBundle);
    }
    let calibration = map.get("calibration").ok_or(EngineFailure::InvalidBundle)?;
    if !number_array(calibration, "px")
        || !number_array(calibration, "py")
        || string_field(calibration, "formula").is_none()
    {
        return Err(EngineFailure::InvalidBundle);
    }
    let icons = value.get("icons").ok_or(EngineFailure::InvalidBundle)?;
    if !has_object(icons, "dirs") || !has_object(icons, "needed") {
        return Err(EngineFailure::InvalidBundle);
    }
    let needed = icons.get("needed").ok_or(EngineFailure::InvalidBundle)?;
    if !string_array(needed, "heroes")
        || !string_array(needed, "items")
        || !string_array(needed, "abilities")
    {
        return Err(EngineFailure::InvalidBundle);
    }
    let run = value.get("run").ok_or(EngineFailure::InvalidBundle)?;
    if uint_field(run, "parser_passes").is_none_or(|passes| passes == 0)
        || !has_object(run, "timing_s")
    {
        return Err(EngineFailure::InvalidBundle);
    }

    let files = value
        .get("files")
        .and_then(Value::as_object)
        .ok_or(EngineFailure::InvalidBundle)?;
    if files.len() != 2 || !files.contains_key("match.json") || !files.contains_key("world.json") {
        return Err(EngineFailure::InvalidBundle);
    }
    for name in ["match.json", "world.json"] {
        let record = files.get(name).ok_or(EngineFailure::InvalidBundle)?;
        if !record.is_object()
            || uint_field(record, "bytes").is_none()
            || !string_field(record, "sha256").is_some_and(valid_sha256)
        {
            return Err(EngineFailure::InvalidBundle);
        }
    }
    let match_id = uint_field(value, "match_id").ok_or(EngineFailure::InvalidBundle)?;
    let engine_version =
        string_field(value, "engine_version").ok_or(EngineFailure::InvalidBundle)?;
    Ok(format!("{match_id}:{engine_version}:{dem_sha}"))
}

fn validate_match(value: &Value) -> Result<(String, String), EngineFailure> {
    let match_object = object(value).ok_or(EngineFailure::InvalidBundle)?;
    const MATCH_KEYS: [&str; 9] = [
        "meta", "t0", "t1", "dtick", "heroes", "deaths", "names", "statdb", "sampleT",
    ];
    if match_object
        .keys()
        .any(|key| !MATCH_KEYS.contains(&key.as_str()))
    {
        return Err(EngineFailure::InvalidBundle);
    }
    if !number_field(value, "t0")
        || !number_field(value, "t1")
        || !number_field(value, "dtick")
        || !has_array(value, "heroes")
        || !has_array(value, "deaths")
        || !has_object(value, "names")
        || !has_object(value, "statdb")
        || !has_array(value, "sampleT")
    {
        return Err(EngineFailure::InvalidBundle);
    }
    if !number_array(value, "sampleT") {
        return Err(EngineFailure::InvalidBundle);
    }
    let meta = value.get("meta").ok_or(EngineFailure::InvalidBundle)?;
    let schema = string_field(meta, "schema").ok_or(EngineFailure::InvalidBundle)?;
    if !supported_bundle_schema(schema)
        || string_field(meta, "engine_version").is_none_or(|field| field.is_empty())
        || string_field(meta, "patch").is_none_or(|field| field.is_empty())
        || string_field(meta, "pack").is_none()
        || string_field(meta, "server_build").is_none()
        || !integer_field(meta, "build_num")
        || uint_field(meta, "match_id").is_none_or(|id| id == 0)
        || !meta
            .get("end_time_utc")
            .is_some_and(|time| time.is_null() || time.is_string())
        || !integer_field(meta, "game_mode")
        // Contract replay-bundle 1.0.1: duration_s is a number with minimum 0.
        || !meta
            .get("duration_s")
            .and_then(|duration| duration.as_f64())
            .is_some_and(|seconds| seconds.is_finite() && seconds >= 0.0)
        || !string_field(meta, "dem_sha256").is_some_and(valid_sha256)
        || !meta
            .get("dem_file")
            .is_some_and(|file| file.is_null() || file.is_string())
        || !meta
            .get("parse_error")
            .is_some_and(|error| error.is_null() || error.is_object())
        || !validate_match_meta_additions(meta, schema)
    {
        return Err(EngineFailure::InvalidBundle);
    }
    let heroes = value
        .get("heroes")
        .and_then(Value::as_array)
        .ok_or(EngineFailure::InvalidBundle)?;
    if heroes.iter().any(|hero| {
        !hero.is_object()
            || !validate_hero_additions(hero, schema)
            || string_field(hero, "id").is_none()
            || string_field(hero, "name").is_none()
            || !integer_field(hero, "team")
            || !integer_field(hero, "pid")
            || string_field(hero, "color").is_none()
            || ![
                "pos", "hp", "mhp", "mp", "mmp", "lvl", "alive", "eco", "abil", "inv", "mods",
                "casts", "buys", "finds", "din", "hin",
            ]
            .iter()
            .all(|name| has_array(hero, name))
            || !["icd", "st"].iter().all(|name| has_object(hero, name))
            || !integer_field(hero, "prim")
    }) {
        return Err(EngineFailure::InvalidBundle);
    }
    let deaths = value
        .get("deaths")
        .and_then(Value::as_array)
        .ok_or(EngineFailure::InvalidBundle)?;
    if deaths.iter().any(|death| {
        !death.is_object()
            || !number_field(death, "t")
            || string_field(death, "hero").is_none()
            || !death
                .get("killer")
                .is_some_and(|killer| killer.is_null() || killer.is_string())
            || !["last", "by", "win", "hits", "heals"]
                .iter()
                .all(|name| has_array(death, name))
            || !has_object(death, "seen")
            || !integer_field(death, "out")
            || (schema == "3.3"
                && (death.get("gold_lost").is_none()
                    || !validate_reasoned_field(death, "gold_lost", "gold_lost_reason", |value| {
                        value.as_u64().is_some()
                    })
                    || death.get("bounty").is_none()
                    || !validate_reasoned_field(death, "bounty", "bounty_reason", valid_bounty)))
    }) {
        return Err(EngineFailure::InvalidBundle);
    }
    if value
        .get("names")
        .and_then(Value::as_object)
        .is_some_and(|names| names.values().any(|name| !name.is_string()))
    {
        return Err(EngineFailure::InvalidBundle);
    }
    Ok((
        uint_field(meta, "match_id")
            .ok_or(EngineFailure::InvalidBundle)?
            .to_string(),
        string_field(meta, "engine_version")
            .ok_or(EngineFailure::InvalidBundle)?
            .to_owned(),
    ))
}

fn validate_world(value: &Value) -> Result<(), EngineFailure> {
    if !object(value).is_some_and(|data| {
        ["v", "qh", "qu", "t0", "heroes", "tracks", "runes"]
            .iter()
            .all(|name| data.contains_key(*name))
    }) || !integer_field(value, "v")
        || !number_field(value, "qh")
        || !number_field(value, "qu")
        || !number_field(value, "t0")
        || !has_object(value, "heroes")
        || !has_array(value, "tracks")
        || !has_array(value, "runes")
    {
        return Err(EngineFailure::InvalidBundle);
    }
    let heroes = value.get("heroes").and_then(Value::as_object).unwrap();
    if heroes.values().any(|hero| {
        !number_array(hero, "t")
            || !number_array(hero, "x")
            || !number_array(hero, "y")
            || !has_array(hero, "brk")
            || !has_array(hero, "dead")
            || !has_array(hero, "vis")
    }) {
        return Err(EngineFailure::InvalidBundle);
    }
    let tracks = value.get("tracks").and_then(Value::as_array).unwrap();
    if tracks.iter().any(|track| {
        !track.is_object()
            || string_field(track, "k").is_none()
            || !integer_field(track, "team")
            || !number_field(track, "t0")
            || !has_array(track, "vis")
            || !number_field(track, "t1")
            || !track.get("p").is_some_and(three_number_arrays)
            || track.get("hp").is_some_and(|hp| !hp.is_array())
            || track.get("n").is_some_and(|name| !name.is_string())
    }) {
        return Err(EngineFailure::InvalidBundle);
    }
    let runes = value.get("runes").and_then(Value::as_array).unwrap();
    if runes.iter().any(|rune| {
        !rune.is_object()
            || !number_field(rune, "t0")
            || !number_field(rune, "t1")
            || string_field(rune, "type").is_none()
            || !number_field(rune, "x")
            || !number_field(rune, "y")
            || string_field(rune, "out").is_none()
            || !rune
                .get("by")
                .is_some_and(|hero| hero.is_null() || hero.is_string())
    }) {
        return Err(EngineFailure::InvalidBundle);
    }
    Ok(())
}

pub fn validate_bundle_dir(
    directory: &Path,
    expected_dem_sha256: &str,
) -> Result<ValidatedBundle, EngineFailure> {
    validate_bundle_dir_with(directory, expected_dem_sha256, false)
}

/// Re-validates a stored library folder, which also holds the host's `meta.json`.
pub fn validate_library_bundle_dir(
    directory: &Path,
    expected_dem_sha256: &str,
) -> Result<ValidatedBundle, EngineFailure> {
    validate_bundle_dir_with(directory, expected_dem_sha256, true)
}

fn validate_bundle_dir_with(
    directory: &Path,
    expected_dem_sha256: &str,
    allow_library_meta: bool,
) -> Result<ValidatedBundle, EngineFailure> {
    ensure_output_sizes_with(directory, allow_library_meta)?;
    let manifest_bytes = read_limited(&directory.join("manifest.json"), MAX_MANIFEST_BYTES)?;
    let match_bytes = read_limited(&directory.join("match.json"), MAX_MATCH_BYTES)?;
    let world_bytes = read_limited(&directory.join("world.json"), MAX_WORLD_BYTES)?;

    for entry in fs::read_dir(directory).map_err(|_| EngineFailure::InvalidBundle)? {
        let entry = entry.map_err(|_| EngineFailure::InvalidBundle)?;
        let kind = entry
            .file_type()
            .map_err(|_| EngineFailure::InvalidBundle)?;
        let name_allowed = matches!(
            entry.file_name().to_str(),
            Some("manifest.json" | "match.json" | "world.json")
        ) || (allow_library_meta
            && entry.file_name().to_str() == Some("meta.json"));
        if !kind.is_file() || !name_allowed {
            return Err(EngineFailure::InvalidBundle);
        }
    }

    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|_| EngineFailure::InvalidBundle)?;
    let match_data: Value =
        serde_json::from_slice(&match_bytes).map_err(|_| EngineFailure::InvalidBundle)?;
    let world: Value =
        serde_json::from_slice(&world_bytes).map_err(|_| EngineFailure::InvalidBundle)?;

    let manifest_identity = validate_manifest(&manifest)?;
    let (match_id, match_engine_version) = validate_match(&match_data)?;
    validate_world(&world)?;

    let mut identity_parts = manifest_identity.splitn(3, ':');
    let manifest_match_id = identity_parts.next().unwrap_or_default();
    let manifest_engine_version = identity_parts.next().unwrap_or_default();
    let manifest_dem_sha = identity_parts.next().unwrap_or_default();
    if manifest_match_id != match_id
        || manifest_engine_version != match_engine_version
        || string_field(&manifest, "schema") != string_field(&match_data["meta"], "schema")
        || manifest_dem_sha != expected_dem_sha256
        || string_field(&match_data["meta"], "dem_sha256") != Some(expected_dem_sha256)
    {
        return Err(EngineFailure::InvalidBundle);
    }

    let file_records = manifest["files"]
        .as_object()
        .ok_or(EngineFailure::InvalidBundle)?;
    for (name, bytes) in [
        ("match.json", match_bytes.as_slice()),
        ("world.json", world_bytes.as_slice()),
    ] {
        let record = file_records.get(name).ok_or(EngineFailure::InvalidBundle)?;
        if uint_field(record, "bytes") != Some(bytes.len() as u64)
            || string_field(record, "sha256") != Some(sha256_bytes(bytes).as_str())
        {
            return Err(EngineFailure::InvalidBundle);
        }
    }

    let engine_version = string_field(&manifest, "engine_version")
        .ok_or(EngineFailure::InvalidBundle)?
        .to_owned();
    let bundle_bytes = (manifest_bytes.len() + match_bytes.len() + world_bytes.len()) as u64;
    Ok(ValidatedBundle {
        match_id,
        engine_version,
        bundle_bytes,
    })
}

#[cfg(test)]
fn run_child_test_adapter(
    command: Command,
    timeout: Duration,
    should_cancel: impl Fn() -> bool,
) -> Result<ExitStatus, EngineFailure> {
    run_child(command, timeout, || Ok(()), should_cancel).map(|capture| capture.status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "kohbor-replay-engine-test-{label}-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn match_fixture(schema: &str, unknown_new_values: bool, dem_sha: &str) -> Value {
        let engine_version = match schema {
            "3.0" => "0.2.0",
            "3.1" => "0.3.0",
            "3.2" => "0.4.2",
            _ => ENGINE_VERSION,
        };
        let mut match_doc = json!({
            "meta": {
                "schema": schema,
                "engine_version": engine_version,
                "patch": "7.42",
                "pack": "7.42",
                "server_build": "dota_v123",
                "build_num": 123,
                "match_id": 55,
                "end_time_utc": null,
                "game_mode": 22,
                "duration_s": 1200,
                "dem_sha256": dem_sha,
                "dem_file": "fixture.dem",
                "parse_error": null
            },
            "t0": 0,
            "t1": 2,
            "dtick": 30,
            "heroes": [{
                "id": "npc_dota_hero_alpha",
                "name": "Alpha",
                "team": 2,
                "pid": 0,
                "color": "#3375FF",
                "pos": [], "hp": [], "mhp": [], "mp": [], "mmp": [], "lvl": [],
                "alive": [], "eco": [], "abil": [], "inv": [], "icd": {}, "mods": [],
                "casts": [], "buys": [], "finds": [], "st": {}, "prim": 0, "din": [], "hin": []
            }],
            "deaths": [],
            "names": {},
            "statdb": {},
            "sampleT": []
        });

        if matches!(schema, "3.1" | "3.2" | "3.3") {
            if unknown_new_values {
                match_doc["meta"]["winner"] = Value::Null;
                match_doc["meta"]["winner_reason"] = json!("not recorded in the replay");
                match_doc["meta"]["draft"] = Value::Null;
                match_doc["meta"]["draft_reason"] = json!("draft not present in the replay");
                match_doc["heroes"][0]["gold_earned"] = json!([null, 250, 400]);
                match_doc["heroes"][0]["gold_earned_final"] = Value::Null;
            } else {
                match_doc["meta"]["winner"] = json!("radiant");
                match_doc["meta"]["draft"] = json!([
                    {"order": 0, "team": "radiant", "kind": "pick", "hero": "npc_dota_hero_alpha"},
                    {"order": 1, "team": "dire", "kind": "ban", "hero": null}
                ]);
                match_doc["heroes"][0]["gold_earned"] = json!([null, 250, 400]);
                match_doc["heroes"][0]["gold_earned_final"] = json!(400);
            }
            match_doc["heroes"][0]["dmg_out"] = json!({"total": 75, "p": 25, "m": 40, "u": 10});
        }
        if matches!(schema, "3.2" | "3.3") {
            match_doc["meta"]["daynight"] = if unknown_new_values {
                match_doc["meta"]["daynight_reason"] = json!("not in replay");
                Value::Null
            } else {
                json!([[-90.0, "night"], [0.0, "day"], [300.0, "night"]])
            };
            match_doc["heroes"][0]["mods_long"] = json!([
                [1.2, null, "modifier_alpha_permanent", "npc_dota_hero_alpha", ["permanent", "stacking"]],
                [2.0, 3.0, "modifier_tower_aura", {"unit": "dota_goodguys_tower3_mid", "team": "radiant"}, ["aura"]],
                [2.5, 4.0, "modifier_unknown_source", null, []]
            ]);
            match_doc["heroes"][0]["mod_stacks"] = json!([
                [1.2, "modifier_alpha_permanent", 1],
                [2.0, "modifier_alpha_permanent", 0]
            ]);
        }
        if schema == "3.3" {
            match_doc["meta"]["camps"] = json!([{"id":0,"x":-8313,"y":-553,"type":"small"}]);
            match_doc["meta"]["gold_unattached"] = json!(0);
            match_doc["meta"]["neut_gold_unattached"] = json!(0);
            match_doc["heroes"][0]["neut_gold"] = json!([[10.0, 0, 100]]);
            match_doc["heroes"][0]["neut_gold_unattached"] = json!(0);
            match_doc["deaths"] = json!([{
                "t": 1.0,
                "hero": "npc_dota_hero_alpha",
                "killer": null,
                "last": [], "by": [], "win": [], "hits": [], "heals": [],
                "seen": {}, "out": 0,
                "gold_lost": null, "gold_lost_reason": "not recorded",
                "bounty": null, "bounty_reason": "not recorded"
            }]);
        }
        match_doc
    }

    fn write_bundle_fixture(
        directory: &Path,
        manifest_schema: &str,
        match_doc: &Value,
        dem_sha: &str,
    ) {
        let engine_version = match manifest_schema {
            "3.0" => "0.2.0",
            "3.1" => "0.3.0",
            "3.2" => "0.4.2",
            _ => ENGINE_VERSION,
        };
        let world_doc = json!({
            "v": 1, "qh": 8, "qu": 30, "t0": 0,
            "heroes": {}, "tracks": [], "runes": []
        });
        let match_bytes = serde_json::to_vec(match_doc).unwrap();
        let world_bytes = serde_json::to_vec(&world_doc).unwrap();
        let manifest = json!({
            "schema": manifest_schema,
            "engine_version": engine_version,
            "match_id": 55,
            "patch": "7.42",
            "pack": {"id": "7.42", "source": "embedded"},
            "dem_sha256": dem_sha,
            "files": {
                "match.json": {"bytes": match_bytes.len(), "sha256": sha256_bytes(&match_bytes)},
                "world.json": {"bytes": world_bytes.len(), "sha256": sha256_bytes(&world_bytes)}
            },
            "map": {
                "image": "map.png", "pack_path": "7.42/map.png", "size": 1, "coord": "world",
                "calibration": {"px": [], "py": [], "formula": "linear"}
            },
            "icons": {"dirs": {}, "needed": {"heroes": [], "items": [], "abilities": []}},
            "run": {"parser_passes": 1, "timing_s": {}}
        });
        fs::write(
            directory.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        fs::write(directory.join("match.json"), match_bytes).unwrap();
        fs::write(directory.join("world.json"), world_bytes).unwrap();
    }

    #[test]
    fn wrong_executable_hash_is_refused_before_spawn() {
        let directory = temp_dir("wrong-pin");
        let executable = directory.join("wrong.exe");
        fs::write(&executable, vec![0; ENGINE_SIZE_BYTES as usize]).unwrap();
        let result = resolve_engine_path(Some(&executable), None, false);
        assert_eq!(result, Err(EngineFailure::HashMismatch));
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn bundled_engine_path_takes_precedence_over_development_path() {
        let directory = temp_dir("precedence");
        let bundled = directory.join("bundled.exe");
        let development = directory.join("dev.exe");
        fs::write(&bundled, b"bad").unwrap();
        fs::write(&development, b"also bad").unwrap();
        assert_eq!(
            preferred_engine_path(Some(&bundled), Some(&development), true),
            Ok(bundled.as_path())
        );
        let result = resolve_engine_path(Some(&bundled), Some(&development), true);
        // A present but unpinned bundled executable fails closed; it never
        // falls through to a development override.
        assert_eq!(result, Err(EngineFailure::HashMismatch));
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn development_path_is_used_only_when_allowed_and_no_bundle_exists() {
        let directory = temp_dir("dev-path");
        let development = directory.join("dev.exe");
        fs::write(&development, b"dev").unwrap();
        assert_eq!(
            preferred_engine_path(None, Some(&development), true),
            Ok(development.as_path())
        );
        assert_eq!(
            preferred_engine_path(None, Some(&development), false),
            Err(EngineFailure::Unavailable)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn timeout_kills_the_child_process() {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .arg("timeout_helper_child_process")
            .arg("--nocapture")
            .env("KOHBOR_REPLAY_TEST_TIMEOUT_CHILD", "1");
        let result = run_child_test_adapter(command, Duration::from_millis(150), || false);
        assert_eq!(result, Err(EngineFailure::Timeout));
    }

    #[test]
    fn timeout_helper_child_process() {
        if std::env::var_os("KOHBOR_REPLAY_TEST_TIMEOUT_CHILD").is_some() {
            thread::sleep(Duration::from_secs(10));
        }
    }

    #[test]
    fn structural_validation_rejects_an_incomplete_match_document() {
        let directory = temp_dir("invalid-bundle");
        let dem_sha = "a".repeat(64);
        let match_bytes = br#"{"meta":{"schema":"3.0"}}"#;
        let world_bytes = br#"{"v":1,"qh":2,"qu":8,"t0":0,"heroes":{},"tracks":[],"runes":[]}"#;
        let manifest = json!({
            "schema": "3.0",
            "engine_version": ENGINE_VERSION,
            "match_id": 55,
            "patch": "7.42",
            "pack": {"id": "7.42", "source": "embedded"},
            "dem_sha256": dem_sha,
            "files": {
                "match.json": {"bytes": match_bytes.len(), "sha256": sha256_bytes(match_bytes)},
                "world.json": {"bytes": world_bytes.len(), "sha256": sha256_bytes(world_bytes)}
            },
            "map": {"image": "map.png", "pack_path": "7.42/map.png", "size": 1, "coord": "world", "calibration": {}},
            "icons": {"dirs": {}, "needed": {}},
            "run": {"parser_passes": 1, "timing_s": {}}
        });
        fs::write(
            directory.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        fs::write(directory.join("match.json"), match_bytes).unwrap();
        fs::write(directory.join("world.json"), world_bytes).unwrap();
        assert_eq!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn structural_validation_accepts_a_complete_schema3_bundle_fixture() {
        let directory = temp_dir("valid-bundle");
        let dem_sha = "a".repeat(64);
        let match_doc = json!({
            "meta": {
                "schema": "3.0",
                "engine_version": "0.2.0",
                "patch": "7.42",
                "pack": "7.42",
                "server_build": "dota_v123",
                "build_num": 123,
                "match_id": 55,
                "end_time_utc": null,
                "game_mode": 22,
                "duration_s": 1200,
                "dem_sha256": dem_sha,
                "dem_file": "55.dem",
                "parse_error": null
            },
            "t0": 0,
            "t1": 1200,
            "dtick": 30,
            "heroes": [{
                "id": "npc_dota_hero_axe",
                "name": "Axe",
                "team": 2,
                "pid": 0,
                "color": "#3375FF",
                "pos": [], "hp": [], "mhp": [], "mp": [], "mmp": [], "lvl": [],
                "alive": [], "eco": [], "abil": [], "inv": [], "icd": {}, "mods": [],
                "casts": [], "buys": [], "finds": [], "st": {}, "prim": 0, "din": [], "hin": []
            }],
            "deaths": [{
                "t": 900,
                "hero": "Axe",
                "killer": null,
                "last": [], "by": [], "win": [], "hits": [], "heals": [],
                "seen": {},
                "out": 0
            }],
            "names": {},
            "statdb": {},
            "sampleT": [],
        });
        let world_doc = json!({
            "v": 1,
            "qh": 8,
            "qu": 30,
            "t0": 0,
            "heroes": {
                "npc_dota_hero_axe": { "t": [], "x": [], "y": [], "brk": [], "dead": [], "vis": [] }
            },
            "tracks": [
                { "k": "ward", "team": 2, "t0": 10, "vis": [], "t1": 20, "p": [[], [], []] },
                { "k": "rosh", "team": 3, "t0": 11, "vis": [], "hp": [[11, 100]], "n": "roshan", "t1": 21, "p": [[], [], []] }
            ],
            "runes": [
                { "t0": 10, "t1": 11, "type": "bounty", "x": 1, "y": 2, "out": "collected", "by": "Axe" },
                { "t0": 20, "t1": 21, "type": "wisdom", "x": 3, "y": 4, "out": "expired", "by": null }
            ]
        });
        let match_bytes = serde_json::to_vec(&match_doc).unwrap();
        let world_bytes = serde_json::to_vec(&world_doc).unwrap();
        let manifest = json!({
            "schema": "3.0",
            "engine_version": "0.2.0",
            "match_id": 55,
            "patch": "7.42",
            "pack": { "id": "7.42", "source": "embedded" },
            "dem_sha256": dem_sha,
            "files": {
                "match.json": { "bytes": match_bytes.len(), "sha256": sha256_bytes(&match_bytes) },
                "world.json": { "bytes": world_bytes.len(), "sha256": sha256_bytes(&world_bytes) }
            },
            "map": {
                "image": "map.png", "pack_path": "7.42/map.png", "size": 1, "coord": "world",
                "calibration": { "px": [], "py": [], "formula": "linear" }
            },
            "icons": {
                "dirs": {},
                "needed": { "heroes": [], "items": [], "abilities": [] }
            },
            "run": { "parser_passes": 1, "timing_s": {} }
        });
        fs::write(
            directory.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        fs::write(directory.join("match.json"), match_bytes).unwrap();
        fs::write(directory.join("world.json"), world_bytes).unwrap();

        let result = validate_bundle_dir(&directory, &dem_sha).unwrap();
        assert_eq!(result.match_id, "55");
        assert_eq!(result.engine_version, "0.2.0");

        // A stored library folder also holds the host's meta.json: only the library re-check allows it.
        fs::write(directory.join("meta.json"), b"{}").unwrap();
        assert!(matches!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle)
        ));
        assert_eq!(
            validate_library_bundle_dir(&directory, &dem_sha)
                .unwrap()
                .match_id,
            "55"
        );
        fs::remove_file(directory.join("meta.json")).unwrap();

        // Contract replay-bundle 1.1.0 sets duration_s minimum 0: a negative duration is rejected.
        let mut negative = match_doc.clone();
        negative["meta"]["duration_s"] = json!(-1);
        let negative_bytes = serde_json::to_vec(&negative).unwrap();
        let mut negative_manifest = manifest.clone();
        negative_manifest["files"]["match.json"] =
            json!({ "bytes": negative_bytes.len(), "sha256": sha256_bytes(&negative_bytes) });
        fs::write(
            directory.join("manifest.json"),
            serde_json::to_vec(&negative_manifest).unwrap(),
        )
        .unwrap();
        fs::write(directory.join("match.json"), negative_bytes).unwrap();
        assert!(matches!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle)
        ));
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn world_tracks_allow_absent_optional_health_and_name_but_reject_wrong_types() {
        let mut world = json!({
            "v": 1, "qh": 8, "qu": 30, "t0": 0,
            "heroes": {},
            "tracks": [{ "k": "lane", "team": 2, "t0": 1, "vis": [], "t1": 2, "p": [[], [], []] }],
            "runes": []
        });
        assert!(validate_world(&world).is_ok());

        world["tracks"][0]["hp"] = json!("unknown");
        assert_eq!(validate_world(&world), Err(EngineFailure::InvalidBundle));
        world["tracks"][0].as_object_mut().unwrap().remove("hp");
        world["tracks"][0]["n"] = json!(false);
        assert_eq!(validate_world(&world), Err(EngineFailure::InvalidBundle));
    }

    #[test]
    fn non_pinned_hash_is_not_in_the_allowlist() {
        assert_eq!(ENGINE_VERSION, "0.5.0");
        assert_eq!(
            ENGINE_SHA256,
            "c3aa986727cd53b83f560336ef60edfa47b89a6a25e0d191d706cec5e8953f4b"
        );
        assert_eq!(ENGINE_SIZE_BYTES, 5_334_528);
        assert_eq!(
            ENGINE_SOURCE_COMMIT,
            "240f694495a3e93a82bf77f60d6295096a89eeef"
        );
        assert!(!pinned_hash(&sha256_bytes(b"wrong engine")));
        assert!(pinned_hash(ENGINE_SHA256));
        let directory = temp_dir("wrong-hash-code");
        let executable = directory.join("wrong.exe");
        fs::write(&executable, vec![0; ENGINE_SIZE_BYTES as usize]).unwrap();
        let mismatch = resolve_engine_path(Some(&executable), None, false).unwrap_err();
        assert_eq!(mismatch.code(), "engine_hash_mismatch");
        let _ = fs::remove_dir_all(directory);
        assert!(!pinned_hash(
            "5955ddc1b2c8bc5881876ca29e6fb73d1be7c449a6715fe76ede849f5828b46a"
        ));
    }

    #[test]
    fn structural_validation_accepts_schema_3_1_with_all_new_values() {
        let directory = temp_dir("schema-3-1-values");
        let dem_sha = "a".repeat(64);
        let match_doc = match_fixture("3.1", false, &dem_sha);
        write_bundle_fixture(&directory, "3.1", &match_doc, &dem_sha);

        let result = validate_bundle_dir(&directory, &dem_sha).unwrap();
        assert_eq!(result.engine_version, "0.3.0");
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn structural_validation_accepts_schema_3_1_null_values_with_reasons() {
        let directory = temp_dir("schema-3-1-unknown");
        let dem_sha = "b".repeat(64);
        let match_doc = match_fixture("3.1", true, &dem_sha);
        write_bundle_fixture(&directory, "3.1", &match_doc, &dem_sha);

        assert!(validate_bundle_dir(&directory, &dem_sha).is_ok());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn structural_validation_rejects_wrong_types_on_schema_3_1_fields() {
        let directory = temp_dir("schema-3-1-wrong-type");
        let dem_sha = "c".repeat(64);
        let match_doc = match_fixture("3.1", false, &dem_sha);
        write_bundle_fixture(&directory, "3.1", &match_doc, &dem_sha);
        assert!(validate_bundle_dir(&directory, &dem_sha).is_ok());

        let mut match_doc = match_fixture("3.1", false, &dem_sha);
        match_doc["heroes"][0]["dmg_out"]["total"] = json!("75");
        write_bundle_fixture(&directory, "3.1", &match_doc, &dem_sha);

        assert_eq!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn structural_validation_accepts_schemas_3_0_through_3_3_and_rejects_schema_mismatch() {
        let directory = temp_dir("schema-3-2");
        let dem_sha = "d".repeat(64);
        for schema in ["3.0", "3.1", "3.2"] {
            let match_doc = match_fixture(schema, false, &dem_sha);
            write_bundle_fixture(&directory, schema, &match_doc, &dem_sha);
            assert!(
                validate_bundle_dir(&directory, &dem_sha).is_ok(),
                "schema {schema}"
            );
            if schema == "3.2" {
                fs::write(directory.join("match.json"), b"tampered match").unwrap();
                assert_eq!(
                    validate_bundle_dir(&directory, &dem_sha),
                    Err(EngineFailure::InvalidBundle),
                    "schema 3.2 file hash"
                );
                write_bundle_fixture(&directory, schema, &match_doc, &dem_sha);
            }
        }

        let match_doc = match_fixture("3.3", false, &dem_sha);
        write_bundle_fixture(&directory, "3.3", &match_doc, &dem_sha);
        assert!(
            validate_bundle_dir(&directory, &dem_sha).is_ok(),
            "schema 3.3"
        );

        let mut missing = match_doc.clone();
        missing["heroes"][0]
            .as_object_mut()
            .unwrap()
            .remove("neut_gold_unattached");
        write_bundle_fixture(&directory, "3.3", &missing, &dem_sha);
        assert_eq!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle),
            "schema 3.3 requires every appended key"
        );

        let mut forbidden_top_level = match_doc.clone();
        forbidden_top_level["opponent_stats"] = json!({});
        write_bundle_fixture(&directory, "3.3", &forbidden_top_level, &dem_sha);
        assert_eq!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle),
            "match remains closed"
        );

        for (path, parent) in [
            ("gold_lost_reason", "/deaths/0"),
            ("bounty_reason", "/deaths/0"),
        ] {
            let mut missing_reason = match_doc.clone();
            missing_reason
                .pointer_mut(parent)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(path);
            write_bundle_fixture(&directory, "3.3", &missing_reason, &dem_sha);
            assert_eq!(
                validate_bundle_dir(&directory, &dem_sha),
                Err(EngineFailure::InvalidBundle),
                "missing reason: {path}"
            );
        }
        let mut reason_for_known_neutral_gold = match_doc.clone();
        reason_for_known_neutral_gold["heroes"][0]["neut_gold_reason"] = json!("unexpected");
        write_bundle_fixture(&directory, "3.3", &reason_for_known_neutral_gold, &dem_sha);
        assert_eq!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle),
            "known neut_gold must not have a reason"
        );
        let mut reason_for_known_camps = match_doc.clone();
        reason_for_known_camps["meta"]["camps_reason"] = json!("unexpected");
        write_bundle_fixture(&directory, "3.3", &reason_for_known_camps, &dem_sha);
        assert_eq!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle),
            "known camps must not have a reason"
        );

        let match_doc = match_fixture("3.1", false, &dem_sha);
        write_bundle_fixture(&directory, "3.0", &match_doc, &dem_sha);
        assert_eq!(
            validate_bundle_dir(&directory, &dem_sha),
            Err(EngineFailure::InvalidBundle)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn structural_validation_rejects_wrong_types_on_schema_3_2_fields() {
        let directory = temp_dir("schema-3-2-wrong-types");
        let dem_sha = "e".repeat(64);
        let valid = match_fixture("3.2", false, &dem_sha);
        write_bundle_fixture(&directory, "3.2", &valid, &dem_sha);
        assert!(validate_bundle_dir(&directory, &dem_sha).is_ok());

        for (path, value) in [
            ("daynight", json!("day")),
            ("mods_long", json!(["not a modifier row"])),
            ("mod_stacks", json!([[1.0, "modifier_stack", "two"]])),
        ] {
            let mut invalid = valid.clone();
            if path == "daynight" {
                invalid["meta"][path] = value;
            } else {
                invalid["heroes"][0][path] = value;
            }
            write_bundle_fixture(&directory, "3.2", &invalid, &dem_sha);
            assert_eq!(
                validate_bundle_dir(&directory, &dem_sha),
                Err(EngineFailure::InvalidBundle),
                "{path}"
            );
        }
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn active_match_gate_cancels_before_spawning_the_engine() {
        let command = Command::new("this-replay-engine-must-not-be-spawned.exe");
        let result = run_child_test_adapter(command, Duration::from_secs(1), || true);
        assert_eq!(result, Err(EngineFailure::MatchBecameActive));
    }

    #[test]
    fn opt_in_bundled_engine_parses_one_saved_demo() {
        if std::env::var_os("KOHBOR_REPLAY_ENGINE").is_none() {
            return;
        }
        let engine_path = PathBuf::from(std::env::var_os("KOHBOR_REPLAY_ENGINE").unwrap());
        let demo_root = Path::new(r"F:\gsi-log\demos");
        let demo = fs::read_dir(demo_root)
            .expect("the configured replay demo folder must be readable")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.is_file()
                    && path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("dem"))
            })
            .expect("one saved demo is required for opt-in integration");
        let directory = temp_dir("dev-integration");
        let started = Instant::now();
        let run = run_pinned_engine(Some(&engine_path), None, false, &demo, &directory, &|| {
            false
        })
        .expect("the pinned bundled replay engine should parse the selected demo");
        let dem_sha = sha256_file(&demo).expect("the saved demo should be readable");
        let bundle = validate_bundle_dir(&directory, &dem_sha)
            .expect("the bundled engine output should satisfy Match Bundle 3.2");
        assert_eq!(bundle.engine_version, run.engine_version);
        eprintln!(
            "replay_integration engine=bundled elapsed_ms={} result=ready",
            started.elapsed().as_millis()
        );
        let _ = fs::remove_dir_all(directory);
    }
}

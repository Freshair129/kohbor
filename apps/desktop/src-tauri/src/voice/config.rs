//! Sidecar configuration loader (slice S2; VOICE-001/005/007 host wiring). Reads
//! `voice-sidecars.json` from the app data dir and validates it. Nothing here starts a process,
//! opens a socket or searches PATH: a missing file is the typed state `NotConfigured`, and a
//! path that is not absolute is refused rather than resolved against anything.
//!
//! Rules (all provisional where a number is named; see crates/kohbor-voice/NOTES.md items 57-60):
//! - sidecar `program` must be an absolute path (no base directory, no PATH, no cwd), not a UNC
//!   or device path, without `..`, and an existing regular file;
//! - `ollama_addr` must pass `kohbor_voice::ollama::parse_loopback_addr` (IPv4 127.0.0.1 only);
//! - every timeout is required (the crate has no defaults) and must be 1..=`MAX_TIMEOUT_MS`;
//! - unknown keys are refused, at every level;
//! - the file is read through a size bound (`MAX_FILE_BYTES`).
//!
//! Errors are closed enums that never echo file content, paths or key names.
#![allow(dead_code)] // wired into the app state in a later slice

use kohbor_voice::ollama::{parse_loopback_addr, OllamaConfigError};
use serde::Deserialize;
use serde_json::Value;
use std::io::Read;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};

pub(crate) const FILE_NAME: &str = "voice-sidecars.json";
/// Provisional: far above any sane config, small enough to never matter.
pub(crate) const MAX_FILE_BYTES: u64 = 16 * 1024;
/// Provisional upper bound for every timeout (10 minutes).
pub(crate) const MAX_TIMEOUT_MS: u64 = 600_000;
/// Provisional bounds on sidecar arguments and the model name.
pub(crate) const MAX_ARGS: usize = 32;
pub(crate) const MAX_ARG_BYTES: usize = 1024;
pub(crate) const MAX_MODEL_BYTES: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Stt,
    Tts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimeoutField {
    Stt,
    TtsClause,
    Answer,
    OllamaConnect,
    OllamaFirstByte,
    OllamaTotal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConfigError {
    /// The file does not exist: voice is not configured. Never a reason to guess a path.
    NotConfigured,
    /// The path exists but is not a readable regular file, or the read failed.
    Unreadable,
    TooLarge,
    /// Not JSON, not an object, a missing key or a value of the wrong type.
    Malformed,
    UnknownKey,
    RelativePath(Role),
    /// UNC, verbatim-device or other non-local prefix.
    NonLocalPath(Role),
    ParentComponent(Role),
    ProgramMissing(Role),
    BadArgs(Role),
    OllamaAddr(OllamaConfigError),
    BadModel,
    BadTimeout(TimeoutField),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SidecarSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Timeouts {
    pub stt_ms: u64,
    pub tts_clause_ms: u64,
    pub answer_ms: u64,
    pub ollama_connect_ms: u64,
    pub ollama_first_byte_ms: u64,
    pub ollama_total_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VoiceSidecarConfig {
    pub stt: SidecarSpec,
    pub tts: SidecarSpec,
    pub ollama_addr: SocketAddr,
    pub ollama_model: String,
    pub timeouts: Timeouts,
}

#[derive(Deserialize)]
struct RawSidecar {
    program: String,
    args: Vec<Value>,
}

#[derive(Deserialize)]
struct RawTimeouts {
    stt_ms: Value,
    tts_clause_ms: Value,
    answer_ms: Value,
    ollama_connect_ms: Value,
    ollama_first_byte_ms: Value,
    ollama_total_ms: Value,
}

#[derive(Deserialize)]
struct Raw {
    stt: RawSidecar,
    tts: RawSidecar,
    ollama_addr: String,
    ollama_model: String,
    timeouts_ms: RawTimeouts,
}

const TOP_KEYS: [&str; 5] = ["stt", "tts", "ollama_addr", "ollama_model", "timeouts_ms"];
const SIDECAR_KEYS: [&str; 2] = ["program", "args"];
const TIMEOUT_KEYS: [&str; 6] = [
    "stt_ms",
    "tts_clause_ms",
    "answer_ms",
    "ollama_connect_ms",
    "ollama_first_byte_ms",
    "ollama_total_ms",
];

/// Load from `<data_dir>/voice-sidecars.json`. Reads at most `MAX_FILE_BYTES + 1` bytes.
pub(crate) fn load(data_dir: &Path) -> Result<VoiceSidecarConfig, ConfigError> {
    let path = data_dir.join(FILE_NAME);
    let file = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ConfigError::NotConfigured)
        }
        Err(_) => return Err(ConfigError::Unreadable),
    };
    let is_file = file.metadata().map(|m| m.is_file()).unwrap_or(false);
    if !is_file {
        return Err(ConfigError::Unreadable);
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ConfigError::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ConfigError::TooLarge);
    }
    parse_with(&bytes, &|p| p.is_file())
}

/// Validate file content. `is_file` says whether a program path is an existing regular file
/// (injected so tests need no real executables).
pub(crate) fn parse_with(
    bytes: &[u8],
    is_file: &dyn Fn(&Path) -> bool,
) -> Result<VoiceSidecarConfig, ConfigError> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| ConfigError::Malformed)?;
    let Some(top) = value.as_object() else {
        return Err(ConfigError::Malformed);
    };
    check_keys(top, &TOP_KEYS)?;
    for key in ["stt", "tts"] {
        if let Some(Value::Object(o)) = top.get(key) {
            check_keys(o, &SIDECAR_KEYS)?;
        }
    }
    if let Some(Value::Object(o)) = top.get("timeouts_ms") {
        check_keys(o, &TIMEOUT_KEYS)?;
    }
    let raw: Raw = serde_json::from_value(value).map_err(|_| ConfigError::Malformed)?;

    let stt = sidecar(Role::Stt, raw.stt, is_file)?;
    let tts = sidecar(Role::Tts, raw.tts, is_file)?;
    let ollama_addr = parse_loopback_addr(&raw.ollama_addr).map_err(ConfigError::OllamaAddr)?;
    check_model(&raw.ollama_model)?;
    let t = raw.timeouts_ms;
    let timeouts = Timeouts {
        stt_ms: timeout(&t.stt_ms, TimeoutField::Stt)?,
        tts_clause_ms: timeout(&t.tts_clause_ms, TimeoutField::TtsClause)?,
        answer_ms: timeout(&t.answer_ms, TimeoutField::Answer)?,
        ollama_connect_ms: timeout(&t.ollama_connect_ms, TimeoutField::OllamaConnect)?,
        ollama_first_byte_ms: timeout(&t.ollama_first_byte_ms, TimeoutField::OllamaFirstByte)?,
        ollama_total_ms: timeout(&t.ollama_total_ms, TimeoutField::OllamaTotal)?,
    };
    Ok(VoiceSidecarConfig {
        stt,
        tts,
        ollama_addr,
        ollama_model: raw.ollama_model,
        timeouts,
    })
}

fn check_keys(o: &serde_json::Map<String, Value>, allowed: &[&str]) -> Result<(), ConfigError> {
    if o.keys().all(|k| allowed.contains(&k.as_str())) {
        Ok(())
    } else {
        Err(ConfigError::UnknownKey)
    }
}

fn timeout(v: &Value, field: TimeoutField) -> Result<u64, ConfigError> {
    match v.as_u64() {
        Some(ms) if (1..=MAX_TIMEOUT_MS).contains(&ms) => Ok(ms),
        _ => Err(ConfigError::BadTimeout(field)),
    }
}

fn check_model(m: &str) -> Result<(), ConfigError> {
    if m.trim().is_empty() || m.len() > MAX_MODEL_BYTES || m.chars().any(char::is_control) {
        Err(ConfigError::BadModel)
    } else {
        Ok(())
    }
}

fn sidecar(
    role: Role,
    raw: RawSidecar,
    is_file: &dyn Fn(&Path) -> bool,
) -> Result<SidecarSpec, ConfigError> {
    let program = PathBuf::from(&raw.program);
    check_program(role, &program)?;
    if !is_file(&program) {
        return Err(ConfigError::ProgramMissing(role));
    }
    if raw.args.len() > MAX_ARGS {
        return Err(ConfigError::BadArgs(role));
    }
    let mut args = Vec::with_capacity(raw.args.len());
    for a in raw.args {
        match a {
            Value::String(s) if s.len() <= MAX_ARG_BYTES && !s.contains('\0') => args.push(s),
            _ => return Err(ConfigError::BadArgs(role)),
        }
    }
    Ok(SidecarSpec { program, args })
}

/// Absolute, local, no `..`. Decided purely from the text: nothing is resolved or searched.
fn check_program(role: Role, p: &Path) -> Result<(), ConfigError> {
    use std::path::Prefix;
    if let Some(Component::Prefix(prefix)) = p.components().next() {
        match prefix.kind() {
            Prefix::Disk(_) | Prefix::VerbatimDisk(_) => {}
            _ => return Err(ConfigError::NonLocalPath(role)),
        }
    }
    if !p.is_absolute() {
        return Err(ConfigError::RelativePath(role));
    }
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(ConfigError::ParentComponent(role));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir() -> PathBuf {
        let i = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kohbor-voice-config-test-{}-{i}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn abs(name: &str) -> String {
        if cfg!(windows) {
            format!("C:\\voice\\{name}")
        } else {
            format!("/voice/{name}")
        }
    }

    fn good() -> Value {
        json!({
            "stt": {"program": abs("stt.exe"), "args": ["--model", "small"]},
            "tts": {"program": abs("tts.exe"), "args": []},
            "ollama_addr": "127.0.0.1:11434",
            "ollama_model": "qwen3.5:9b",
            "timeouts_ms": {
                "stt_ms": 8000,
                "tts_clause_ms": 3000,
                "answer_ms": 15000,
                "ollama_connect_ms": 2500,
                "ollama_first_byte_ms": 10000,
                "ollama_total_ms": 20000
            }
        })
    }

    fn all_exist(_: &Path) -> bool {
        true
    }

    fn parse(v: &Value) -> Result<VoiceSidecarConfig, ConfigError> {
        parse_with(v.to_string().as_bytes(), &all_exist)
    }

    #[test]
    fn a_complete_valid_file_is_accepted_and_mapped() {
        let c = parse(&good()).unwrap();
        assert_eq!(c.stt.program, PathBuf::from(abs("stt.exe")));
        assert_eq!(c.stt.args, vec!["--model".to_owned(), "small".to_owned()]);
        assert_eq!(c.tts.program, PathBuf::from(abs("tts.exe")));
        assert!(c.tts.args.is_empty());
        assert_eq!(c.ollama_addr, "127.0.0.1:11434".parse().unwrap());
        assert_eq!(c.ollama_model, "qwen3.5:9b");
        assert_eq!(c.timeouts.stt_ms, 8000);
        assert_eq!(c.timeouts.tts_clause_ms, 3000);
        assert_eq!(c.timeouts.answer_ms, 15000);
        assert_eq!(c.timeouts.ollama_connect_ms, 2500);
        assert_eq!(c.timeouts.ollama_first_byte_ms, 10000);
        assert_eq!(c.timeouts.ollama_total_ms, 20000);
    }

    #[test]
    fn relative_programs_are_refused_and_never_searched_on_path() {
        for (role, key) in [(Role::Stt, "stt"), (Role::Tts, "tts")] {
            for bad in [
                "python",
                "stt.exe",
                "./stt.exe",
                "sub/stt.exe",
                "..\\stt.exe",
            ] {
                let mut v = good();
                v[key]["program"] = json!(bad);
                // Even if the fake filesystem says every path exists.
                assert_eq!(parse(&v), Err(ConfigError::RelativePath(role)), "{bad}");
            }
        }
        if cfg!(windows) {
            for bad in ["\\rooted.exe", "C:drive-relative.exe"] {
                let mut v = good();
                v["stt"]["program"] = json!(bad);
                assert_eq!(
                    parse(&v),
                    Err(ConfigError::RelativePath(Role::Stt)),
                    "{bad}"
                );
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn unc_and_device_paths_are_refused() {
        for bad in [
            "\\\\server\\share\\stt.exe",
            "\\\\?\\UNC\\server\\share\\stt.exe",
            "\\\\.\\pipe\\x",
        ] {
            let mut v = good();
            v["tts"]["program"] = json!(bad);
            assert_eq!(
                parse(&v),
                Err(ConfigError::NonLocalPath(Role::Tts)),
                "{bad}"
            );
        }
    }

    #[test]
    fn parent_components_in_an_absolute_path_are_refused() {
        let mut v = good();
        let p = format!(
            "{}{}..{}x.exe",
            abs("a"),
            std::path::MAIN_SEPARATOR,
            std::path::MAIN_SEPARATOR
        );
        v["stt"]["program"] = json!(p);
        assert_eq!(parse(&v), Err(ConfigError::ParentComponent(Role::Stt)));
    }

    #[test]
    fn a_program_that_is_not_an_existing_regular_file_is_refused() {
        let stt = PathBuf::from(abs("stt.exe"));
        let only_tts = move |p: &Path| p != stt.as_path();
        let r = parse_with(good().to_string().as_bytes(), &only_tts);
        assert_eq!(r, Err(ConfigError::ProgramMissing(Role::Stt)));
        let none = |_: &Path| false;
        let r = parse_with(good().to_string().as_bytes(), &none);
        assert_eq!(r, Err(ConfigError::ProgramMissing(Role::Stt)));
    }

    #[test]
    fn a_missing_file_is_not_configured_and_nothing_is_guessed() {
        let dir = temp_dir();
        assert_eq!(load(&dir), Err(ConfigError::NotConfigured));
        let _ = fs::remove_dir_all(dir);
        // A data dir that does not exist is the same state.
        assert_eq!(
            load(Path::new("Z:\\no\\such\\kohbor\\dir")),
            Err(ConfigError::NotConfigured)
        );
    }

    #[test]
    fn a_directory_in_place_of_the_file_is_unreadable_not_not_configured() {
        let dir = temp_dir();
        fs::create_dir_all(dir.join(FILE_NAME)).unwrap();
        assert_eq!(load(&dir), Err(ConfigError::Unreadable));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_read_is_size_bounded() {
        let dir = temp_dir();
        let mut big = good().to_string().into_bytes();
        big.resize(MAX_FILE_BYTES as usize + 1, b' ');
        fs::write(dir.join(FILE_NAME), &big).unwrap();
        assert_eq!(load(&dir), Err(ConfigError::TooLarge));
        // Exactly at the bound the size check passes (the programs then do not exist).
        big.truncate(MAX_FILE_BYTES as usize);
        fs::write(dir.join(FILE_NAME), &big).unwrap();
        assert_eq!(load(&dir), Err(ConfigError::ProgramMissing(Role::Stt)));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_accepts_real_files_on_disk() {
        let dir = temp_dir();
        let stt = dir.join("stt-fake.exe");
        let tts = dir.join("tts-fake.exe");
        fs::write(&stt, b"x").unwrap();
        fs::write(&tts, b"x").unwrap();
        let mut v = good();
        v["stt"]["program"] = json!(stt.to_string_lossy());
        v["tts"]["program"] = json!(tts.to_string_lossy());
        fs::write(dir.join(FILE_NAME), v.to_string()).unwrap();
        let c = load(&dir).unwrap();
        assert_eq!(c.stt.program, stt);
        assert_eq!(c.tts.program, tts);
        // A directory as the program is not a regular file.
        v["tts"]["program"] = json!(dir.to_string_lossy());
        fs::write(dir.join(FILE_NAME), v.to_string()).unwrap();
        assert_eq!(load(&dir), Err(ConfigError::ProgramMissing(Role::Tts)));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn non_loopback_or_unparsable_ollama_addresses_are_refused() {
        for (bad, want) in [
            ("192.168.1.5:11434", OllamaConfigError::NotLoopback),
            ("0.0.0.0:11434", OllamaConfigError::NotLoopback),
            ("10.0.0.1:11434", OllamaConfigError::NotLoopback),
            ("[::1]:11434", OllamaConfigError::NotLoopback),
            ("localhost:11434", OllamaConfigError::BadAddress),
            ("127.0.0.1", OllamaConfigError::BadAddress),
            ("", OllamaConfigError::BadAddress),
            ("http://127.0.0.1:11434", OllamaConfigError::BadAddress),
        ] {
            let mut v = good();
            v["ollama_addr"] = json!(bad);
            assert_eq!(parse(&v), Err(ConfigError::OllamaAddr(want)), "{bad}");
        }
        let mut v = good();
        v["ollama_addr"] = json!("127.0.0.1:1");
        assert!(parse(&v).is_ok());
    }

    #[test]
    fn bad_timeouts_are_refused_for_every_field() {
        let fields = [
            ("stt_ms", TimeoutField::Stt),
            ("tts_clause_ms", TimeoutField::TtsClause),
            ("answer_ms", TimeoutField::Answer),
            ("ollama_connect_ms", TimeoutField::OllamaConnect),
            ("ollama_first_byte_ms", TimeoutField::OllamaFirstByte),
            ("ollama_total_ms", TimeoutField::OllamaTotal),
        ];
        for (key, field) in fields {
            for bad in [
                json!(0),
                json!(MAX_TIMEOUT_MS + 1),
                json!(-1),
                json!(1.5),
                json!("100"),
                json!(null),
                json!(u64::MAX),
            ] {
                let mut v = good();
                v["timeouts_ms"][key] = bad.clone();
                assert_eq!(
                    parse(&v),
                    Err(ConfigError::BadTimeout(field)),
                    "{key} {bad}"
                );
            }
            for ok in [1u64, MAX_TIMEOUT_MS] {
                let mut v = good();
                v["timeouts_ms"][key] = json!(ok);
                assert!(parse(&v).is_ok(), "{key} {ok}");
            }
        }
    }

    #[test]
    fn unknown_keys_are_refused_at_every_level() {
        let mut v = good();
        v["extra"] = json!(1);
        assert_eq!(parse(&v), Err(ConfigError::UnknownKey));
        let mut v = good();
        v["stt"]["shell"] = json!(true);
        assert_eq!(parse(&v), Err(ConfigError::UnknownKey));
        let mut v = good();
        v["tts"]["env"] = json!({});
        assert_eq!(parse(&v), Err(ConfigError::UnknownKey));
        let mut v = good();
        v["timeouts_ms"]["default_ms"] = json!(1);
        assert_eq!(parse(&v), Err(ConfigError::UnknownKey));
    }

    #[test]
    fn missing_keys_and_wrong_shapes_are_malformed_with_no_defaults() {
        for key in ["stt", "tts", "ollama_addr", "ollama_model", "timeouts_ms"] {
            let mut v = good();
            v.as_object_mut().unwrap().remove(key);
            assert_eq!(parse(&v), Err(ConfigError::Malformed), "{key}");
        }
        let mut v = good();
        v["timeouts_ms"].as_object_mut().unwrap().remove("stt_ms");
        assert_eq!(parse(&v), Err(ConfigError::Malformed));
        let mut v = good();
        v["stt"].as_object_mut().unwrap().remove("args");
        assert_eq!(parse(&v), Err(ConfigError::Malformed));
        for raw in ["", "not json", "[]", "null", "42", "{"] {
            assert_eq!(
                parse_with(raw.as_bytes(), &all_exist),
                Err(ConfigError::Malformed),
                "{raw:?}"
            );
        }
        assert_eq!(
            parse_with(&[0xff, 0xfe, 0x00], &all_exist),
            Err(ConfigError::Malformed)
        );
    }

    #[test]
    fn sidecar_arguments_are_bounded_plain_strings() {
        let too_many: Vec<Value> = (0..=MAX_ARGS).map(|_| json!("a")).collect();
        let long = "x".repeat(MAX_ARG_BYTES + 1);
        for bad in [
            json!(too_many),
            json!([long]),
            json!(["has\u{0}nul"]),
            json!([1]),
            json!([null]),
            json!([["nested"]]),
        ] {
            let mut v = good();
            v["tts"]["args"] = bad.clone();
            assert_eq!(parse(&v), Err(ConfigError::BadArgs(Role::Tts)), "{bad}");
        }
        let at_limit: Vec<Value> = (0..MAX_ARGS)
            .map(|_| json!("x".repeat(MAX_ARG_BYTES)))
            .collect();
        let mut v = good();
        v["tts"]["args"] = json!(at_limit);
        assert!(parse(&v).is_ok());
    }

    #[test]
    fn the_model_name_must_be_a_short_printable_string() {
        for bad in [
            json!(""),
            json!("   "),
            json!("a\nb"),
            json!("x".repeat(MAX_MODEL_BYTES + 1)),
        ] {
            let mut v = good();
            v["ollama_model"] = bad.clone();
            assert_eq!(parse(&v), Err(ConfigError::BadModel), "{bad}");
        }
    }

    #[test]
    fn errors_never_echo_paths_or_values() {
        let mut v = good();
        v["stt"]["program"] = json!("SECRETNAME.exe");
        let e = parse(&v).unwrap_err();
        assert!(!format!("{e:?}").contains("SECRETNAME"));
    }
}

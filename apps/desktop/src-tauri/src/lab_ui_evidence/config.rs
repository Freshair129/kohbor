//! Saved switch and per-trigger configuration for LAB-003.
//!
//! The saved Lab switch gates capture. `KOHBOR_LAB_UI_EVIDENCE=0` can force capture off, while
//! `KOHBOR_LAB_UI_EVIDENCE=1` is recorded as ignored and never enables capture by itself.

use super::model::TriggerKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const CONFIG_FILE_NAME: &str = "ui-evidence.json";
pub(crate) const MIN_INTERVAL_SECONDS: u64 = 30;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum KohborSide {
    #[default]
    Monitor,
    Window,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UiEvidenceConfig {
    #[serde(default)]
    pub(crate) enabled: bool,
    #[serde(default = "default_trigger_switches")]
    pub(crate) triggers: BTreeMap<TriggerKind, bool>,
    #[serde(default = "default_interval_seconds")]
    pub(crate) interval_seconds: u64,
    #[serde(default)]
    pub(crate) kohbor_side: KohborSide,
}

impl Default for UiEvidenceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            triggers: default_trigger_switches(),
            interval_seconds: MIN_INTERVAL_SECONDS,
            kohbor_side: KohborSide::Monitor,
        }
    }
}

impl UiEvidenceConfig {
    pub(crate) fn normalize(mut self) -> Self {
        for kind in automatic_trigger_kinds() {
            self.triggers.entry(kind).or_insert(true);
        }
        self.triggers.entry(TriggerKind::Manual).or_insert(true);
        self.triggers.entry(TriggerKind::Interval).or_insert(false);
        self.interval_seconds = self.interval_seconds.max(MIN_INTERVAL_SECONDS);
        self
    }

    pub(crate) fn trigger_enabled(&self, kind: TriggerKind) -> bool {
        self.triggers.get(&kind).copied().unwrap_or(false)
    }
}

fn automatic_trigger_kinds() -> [TriggerKind; 9] {
    [
        TriggerKind::PhaseChanged,
        TriggerKind::DraftScreenChanged,
        TriggerKind::IdleHeadlineChanged,
        TriggerKind::LiveLayoutChanged,
        TriggerKind::WindowSettled,
        TriggerKind::PopoverOpened,
        TriggerKind::TopologyChanged,
        TriggerKind::StateDisagreement,
        TriggerKind::RendererSilent,
    ]
}

fn default_trigger_switches() -> BTreeMap<TriggerKind, bool> {
    let mut switches = BTreeMap::new();
    for kind in automatic_trigger_kinds() {
        switches.insert(kind, true);
    }
    switches.insert(TriggerKind::Manual, true);
    switches.insert(TriggerKind::Interval, false);
    switches
}

const fn default_interval_seconds() -> u64 {
    MIN_INTERVAL_SECONDS
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EffectiveSource {
    SavedSetting,
    Environment,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Effective {
    pub(crate) enabled: bool,
    pub(crate) source: EffectiveSource,
    pub(crate) env_value: Option<&'static str>,
    /// True only when exact value `1` was observed and deliberately ignored for enabling.
    pub(crate) env_ignored: bool,
}

impl Effective {
    pub(crate) fn status_notice(&self) -> Option<&'static str> {
        match self.env_value {
            Some("0") => Some("KOHBOR_LAB_UI_EVIDENCE=0 forces capture off"),
            Some("1") => {
                Some("KOHBOR_LAB_UI_EVIDENCE=1 does not enable capture; use the Lab switch")
            }
            _ => None,
        }
    }
}

pub(crate) fn effective_enabled(saved: bool, env: Option<&str>) -> Effective {
    match env {
        // A scripted-run override is a possible later owner decision.
        Some("1") => Effective {
            enabled: saved,
            source: EffectiveSource::SavedSetting,
            env_value: Some("1"),
            env_ignored: true,
        },
        Some("0") => Effective {
            enabled: false,
            source: EffectiveSource::Environment,
            env_value: Some("0"),
            env_ignored: false,
        },
        _ => Effective {
            enabled: saved,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
    }
}

pub(crate) fn config_path(evidence_root: &Path) -> PathBuf {
    evidence_root
        .parent()
        .unwrap_or(evidence_root)
        .join(CONFIG_FILE_NAME)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConfigProblem {
    ReadFailed,
    InvalidJson,
    RootNotPlainDirectory,
}

impl ConfigProblem {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::ReadFailed => "config_read_failed",
            Self::InvalidJson => "config_invalid",
            Self::RootNotPlainDirectory => "root_not_a_plain_directory",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ConfigLoad {
    pub(crate) config: UiEvidenceConfig,
    pub(crate) problem: Option<ConfigProblem>,
}

pub(crate) fn load(path: &Path) -> ConfigLoad {
    let Some(parent) = path.parent() else {
        return ConfigLoad {
            config: UiEvidenceConfig::default(),
            problem: Some(ConfigProblem::RootNotPlainDirectory),
        };
    };
    match fs::symlink_metadata(parent) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return ConfigLoad {
                config: UiEvidenceConfig::default(),
                problem: None,
            };
        }
        Ok(metadata) if metadata.is_dir() && !is_reparse_point(&metadata) => {}
        _ => {
            return ConfigLoad {
                config: UiEvidenceConfig::default(),
                problem: Some(ConfigProblem::RootNotPlainDirectory),
            };
        }
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !is_reparse_point(&metadata) => {}
        Ok(_) => {
            return ConfigLoad {
                config: UiEvidenceConfig::default(),
                problem: Some(ConfigProblem::RootNotPlainDirectory),
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => {
            return ConfigLoad {
                config: UiEvidenceConfig::default(),
                problem: Some(ConfigProblem::ReadFailed),
            }
        }
    }
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<UiEvidenceConfig>(&bytes) {
            Ok(config) => ConfigLoad {
                config: config.normalize(),
                problem: None,
            },
            Err(_) => ConfigLoad {
                config: UiEvidenceConfig::default(),
                problem: Some(ConfigProblem::InvalidJson),
            },
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => ConfigLoad {
            config: UiEvidenceConfig::default(),
            problem: None,
        },
        Err(_) => ConfigLoad {
            config: UiEvidenceConfig::default(),
            problem: Some(ConfigProblem::ReadFailed),
        },
    }
}

pub(crate) fn save(path: &Path, config: &UiEvidenceConfig) -> Result<(), ConfigError> {
    if !plain_config_parent(path) {
        return Err(ConfigError::UnsafeRoot);
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !is_reparse_point(&metadata) => {}
        Ok(_) => return Err(ConfigError::UnsafeRoot),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(ConfigError::Io(error)),
    }
    let bytes =
        serde_json::to_vec_pretty(&config.clone().normalize()).map_err(ConfigError::Serialize)?;
    let parent = path.parent().ok_or(ConfigError::UnsafeRoot)?;
    write_atomic_scoped(parent, path, &bytes).map_err(ConfigError::Io)?;
    if !plain_config_parent(path)
        || fs::symlink_metadata(path)
            .map(|metadata| !metadata.is_file() || is_reparse_point(&metadata))
            .unwrap_or(true)
    {
        return Err(ConfigError::UnsafeRoot);
    }
    Ok(())
}

/// Snapshot the bytes currently saved at this config path so a failed worker start can restore
/// the exact prior file. A missing file is represented by `None`; callers restore that state as a
/// disabled config file rather than deleting the file they just wrote.
pub(crate) fn read_saved_bytes(path: &Path) -> Result<Option<Vec<u8>>, ConfigError> {
    if !plain_config_parent(path) {
        return Err(ConfigError::UnsafeRoot);
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !is_reparse_point(&metadata) => {
            fs::read(path).map(Some).map_err(ConfigError::Io)
        }
        Ok(_) => Err(ConfigError::UnsafeRoot),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ConfigError::Io(error)),
    }
}

/// Restore a previously captured, already validated regular config file without interpreting or
/// rewriting its bytes. The target remains subject to the same plain-directory checks as save.
pub(crate) fn restore_saved_bytes(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    if !plain_config_parent(path) {
        return Err(ConfigError::UnsafeRoot);
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !is_reparse_point(&metadata) => {}
        Ok(_) => return Err(ConfigError::UnsafeRoot),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(ConfigError::Io(error)),
    }
    let parent = path.parent().ok_or(ConfigError::UnsafeRoot)?;
    write_atomic_scoped(parent, path, bytes).map_err(ConfigError::Io)?;
    if !plain_config_parent(path)
        || fs::symlink_metadata(path)
            .map(|metadata| !metadata.is_file() || is_reparse_point(&metadata))
            .unwrap_or(true)
    {
        return Err(ConfigError::UnsafeRoot);
    }
    Ok(())
}

/// Atomically replace a file below a checked plain-directory root using a unique sibling temp.
///
/// `crate::atomic::write` uses a predictable `<target>.tmp` opened with `File::create`, which can
/// follow a pre-existing reparse point. Evidence files need a fresh `create_new` sibling instead.
pub(super) fn write_atomic_scoped(root: &Path, target: &Path, bytes: &[u8]) -> io::Result<()> {
    let counter = TEMP_FILE_COUNTER
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map_err(|_| io::Error::other("temporary_file_counter_exhausted"))?;
    let mut temporary_name = target
        .file_name()
        .ok_or_else(unsafe_path_error)?
        .to_os_string();
    temporary_name.push(format!(".tmp-{}-{counter}", std::process::id()));
    let parent = target.parent().ok_or_else(unsafe_path_error)?;
    write_atomic_with_temp(root, target, &parent.join(temporary_name), bytes)
}

fn write_atomic_with_temp(
    root: &Path,
    target: &Path,
    temporary: &Path,
    bytes: &[u8],
) -> io::Result<()> {
    let parent = target.parent().ok_or_else(unsafe_path_error)?;
    ensure_plain_directory_chain(root, parent)?;
    if temporary.parent() != Some(parent) || temporary == target {
        return Err(unsafe_path_error());
    }
    validate_target_file(root, target)?;

    // create_new refuses any pre-existing file, directory, symlink, or junction at this name.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporary)?;
    let write_result = (|| {
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()
    })();
    drop(file);
    if let Err(error) = write_result {
        remove_owned_temporary(root, temporary);
        return Err(error);
    }

    let pre_rename_check = (|| {
        ensure_plain_directory_chain(root, parent)?;
        validate_target_file(root, target)?;
        match fs::symlink_metadata(temporary) {
            Ok(metadata) if metadata.is_file() && !is_reparse_point(&metadata) => Ok(()),
            _ => Err(unsafe_path_error()),
        }
    })();
    if let Err(error) = pre_rename_check {
        remove_owned_temporary(root, temporary);
        return Err(error);
    }
    if let Err(error) = fs::rename(temporary, target) {
        remove_owned_temporary(root, temporary);
        return Err(error);
    }
    validate_target_file(root, target)
}

fn ensure_plain_directory_chain(root: &Path, directory: &Path) -> io::Result<()> {
    if !is_plain_directory(root).unwrap_or(false) {
        return Err(unsafe_path_error());
    }
    let relative = directory
        .strip_prefix(root)
        .map_err(|_| unsafe_path_error())?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(unsafe_path_error());
        };
        current.push(name);
        if !is_plain_directory(&current).unwrap_or(false) {
            return Err(unsafe_path_error());
        }
    }
    Ok(())
}

pub(super) fn validate_target_file(root: &Path, target: &Path) -> io::Result<()> {
    let parent = target.parent().ok_or_else(unsafe_path_error)?;
    ensure_plain_directory_chain(root, parent)?;
    match fs::symlink_metadata(target) {
        Ok(metadata) if metadata.is_file() && !is_reparse_point(&metadata) => Ok(()),
        Ok(_) => Err(unsafe_path_error()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn remove_owned_temporary(root: &Path, temporary: &Path) {
    let Some(parent) = temporary.parent() else {
        return;
    };
    if ensure_plain_directory_chain(root, parent).is_err() {
        return;
    }
    if fs::symlink_metadata(temporary)
        .is_ok_and(|metadata| metadata.is_file() && !is_reparse_point(&metadata))
    {
        let _ = fs::remove_file(temporary);
    }
}

fn unsafe_path_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "evidence_path_not_plain")
}

#[cfg(test)]
pub(super) fn write_atomic_with_temp_name_for_test(
    root: &Path,
    target: &Path,
    temporary: &Path,
    bytes: &[u8],
) -> io::Result<()> {
    write_atomic_with_temp(root, target, temporary, bytes)
}

fn plain_config_parent(path: &Path) -> bool {
    path.parent()
        .and_then(|parent| fs::symlink_metadata(parent).ok())
        .is_some_and(|metadata| metadata.is_dir() && !is_reparse_point(&metadata))
}

fn is_plain_directory(path: &Path) -> io::Result<bool> {
    let metadata = fs::symlink_metadata(path)?;
    Ok(metadata.is_dir() && !is_reparse_point(&metadata))
}

fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

#[derive(Debug)]
pub(crate) enum ConfigError {
    Serialize(serde_json::Error),
    Io(io::Error),
    UnsafeRoot,
}

impl ConfigError {
    pub(crate) const fn code(&self) -> &'static str {
        match self {
            Self::Serialize(_) => "config_serialize_failed",
            Self::Io(_) => "config_write_failed",
            Self::UnsafeRoot => "root_not_a_plain_directory",
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            loop {
                let path = std::env::temp_dir().join(format!(
                    "kohbor-ui-evidence-config-{label}-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("create owned temp directory: {error}"),
                }
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn defaults_off_with_automatic_triggers_on_and_interval_off() {
        let config = UiEvidenceConfig::default();
        assert!(!config.enabled);
        assert_eq!(config.kohbor_side, KohborSide::Monitor);
        assert_eq!(config.interval_seconds, MIN_INTERVAL_SECONDS);
        assert!(config.trigger_enabled(TriggerKind::PhaseChanged));
        assert!(config.trigger_enabled(TriggerKind::Manual));
        assert!(!config.trigger_enabled(TriggerKind::Interval));
    }

    #[test]
    fn missing_lab_directory_is_the_default_off_configuration() {
        let directory = TempDir::new("missing-lab");
        let path = directory.0.join("not-created").join(CONFIG_FILE_NAME);
        let loaded = load(&path);
        assert_eq!(loaded.config, UiEvidenceConfig::default());
        assert_eq!(loaded.problem, None);
        assert!(!path.parent().unwrap().exists());
    }

    #[test]
    fn saved_config_round_trips_and_normalizes_interval() {
        let directory = TempDir::new("roundtrip");
        let path = directory.0.join(CONFIG_FILE_NAME);
        let config = UiEvidenceConfig {
            enabled: true,
            interval_seconds: 1,
            triggers: BTreeMap::from([(TriggerKind::Interval, true)]),
            ..UiEvidenceConfig::default()
        };
        save(&path, &config).expect("save config");

        let loaded = load(&path);
        assert_eq!(loaded.problem, None);
        assert!(loaded.config.enabled);
        assert_eq!(loaded.config.interval_seconds, MIN_INTERVAL_SECONDS);
        assert!(loaded.config.trigger_enabled(TriggerKind::Interval));
        assert!(loaded.config.trigger_enabled(TriggerKind::PhaseChanged));
    }

    #[test]
    fn corrupt_config_returns_default_off_and_a_safe_problem_code() {
        let directory = TempDir::new("corrupt");
        let path = directory.0.join(CONFIG_FILE_NAME);
        fs::write(&path, b"{not-json").expect("write fixture");

        let loaded = load(&path);
        assert!(!loaded.config.enabled);
        assert_eq!(loaded.problem, Some(ConfigProblem::InvalidJson));
        assert_eq!(
            loaded.problem.map(ConfigProblem::code),
            Some("config_invalid")
        );
    }

    #[test]
    fn environment_matrix_keeps_saved_switch_as_gate_and_zero_as_force_off() {
        let cases = [
            (
                false,
                None,
                false,
                EffectiveSource::SavedSetting,
                None,
                false,
            ),
            (true, None, true, EffectiveSource::SavedSetting, None, false),
            (
                false,
                Some("1"),
                false,
                EffectiveSource::SavedSetting,
                Some("1"),
                true,
            ),
            (
                true,
                Some("1"),
                true,
                EffectiveSource::SavedSetting,
                Some("1"),
                true,
            ),
            (
                false,
                Some("0"),
                false,
                EffectiveSource::Environment,
                Some("0"),
                false,
            ),
            (
                true,
                Some("0"),
                false,
                EffectiveSource::Environment,
                Some("0"),
                false,
            ),
            (
                false,
                Some("true"),
                false,
                EffectiveSource::SavedSetting,
                None,
                false,
            ),
            (
                true,
                Some("bad"),
                true,
                EffectiveSource::SavedSetting,
                None,
                false,
            ),
        ];
        for (saved, env, expected, source, env_value, env_ignored) in cases {
            let effective = effective_enabled(saved, env);
            assert_eq!(effective.enabled, expected);
            assert_eq!(effective.source, source);
            assert_eq!(effective.env_value, env_value);
            assert_eq!(effective.env_ignored, env_ignored);
        }
        assert_eq!(
            effective_enabled(false, Some("1")).status_notice(),
            Some("KOHBOR_LAB_UI_EVIDENCE=1 does not enable capture; use the Lab switch")
        );
        assert_eq!(
            effective_enabled(true, Some("0")).status_notice(),
            Some("KOHBOR_LAB_UI_EVIDENCE=0 forces capture off")
        );
    }

    #[test]
    fn save_to_missing_directory_reports_error_without_a_partial_target() {
        let directory = TempDir::new("missing-parent");
        let missing = directory.0.join("missing").join(CONFIG_FILE_NAME);
        let result = save(&missing, &UiEvidenceConfig::default());
        assert!(result.is_err());
        assert!(!missing.exists());
        assert!(!missing.with_extension("json.tmp").exists());
    }

    #[test]
    fn atomic_writer_ignores_the_old_predictable_temp_name() {
        let directory = TempDir::new("old-temp-name");
        let root = &directory.0;
        let target = root.join("run.json");
        let mut stale_name = target.as_os_str().to_owned();
        stale_name.push(".tmp");
        let stale_path = PathBuf::from(stale_name);
        fs::write(&stale_path, b"stale content").expect("create harmless old temp file");

        write_atomic_scoped(root, &target, b"fresh content").expect("write through unique temp");

        assert_eq!(fs::read(&target).expect("target bytes"), b"fresh content");
        assert_eq!(
            fs::read(&stale_path).expect("stale bytes"),
            b"stale content"
        );
    }

    #[test]
    fn atomic_writer_refuses_a_directory_at_the_temp_name() {
        let directory = TempDir::new("directory-temp-name");
        let root = &directory.0;
        let target = root.join("run.json");
        let temp_name = root.join("run.json.tmp-test-directory");
        fs::create_dir(&temp_name).expect("create occupied temp directory");

        let result = write_atomic_with_temp_name_for_test(root, &target, &temp_name, b"data");

        assert!(result.is_err());
        assert!(fs::symlink_metadata(&temp_name)
            .expect("temp directory remains")
            .is_dir());
        assert!(!target.exists());

        write_atomic_scoped(root, &target, b"next attempt")
            .expect("next attempt uses a fresh temp name");
        assert_eq!(fs::read(&target).expect("target bytes"), b"next attempt");
        assert!(temp_name.is_dir());
    }

    #[cfg(windows)]
    #[test]
    fn atomic_writer_refuses_a_junction_at_the_temp_name_without_writing_under_target() {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        struct OwnedJunction(PathBuf);

        impl Drop for OwnedJunction {
            fn drop(&mut self) {
                let _ = fs::remove_dir(&self.0);
            }
        }

        let directory = TempDir::new("junction-temp-name");
        let canonical = fs::canonicalize(&directory.0).expect("canonicalize test temp directory");
        let canonical_text = canonical.to_string_lossy();
        let canonical_path = canonical_text
            .strip_prefix("\\\\?\\")
            .unwrap_or(canonical_text.as_ref());
        let base = PathBuf::from(canonical_path);
        let root = base.join("evidence");
        let outside_target = base.join("junction-target");
        let target = root.join("run.json");
        let link = root.join("run.json.tmp-test-junction");
        fs::create_dir(&root).expect("create evidence root");
        fs::create_dir(&outside_target).expect("create outside junction target");
        assert!(matches!(
            fs::symlink_metadata(&link),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        ));
        let _junction = OwnedJunction(link.clone());
        let command = format!(
            "/C mklink /J \"{}\" \"{}\"",
            link.display(),
            outside_target.display()
        );
        let output = Command::new("cmd.exe")
            .raw_arg(command)
            .output()
            .expect("run mklink for test-owned junction");
        assert!(
            output.status.success(),
            "mklink /J failed: stderr={}, stdout={}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );

        let result = write_atomic_with_temp_name_for_test(&root, &target, &link, b"data");

        assert!(result.is_err());
        assert!(!target.exists());
        assert_eq!(
            fs::read_dir(&outside_target)
                .expect("outside target remains readable")
                .count(),
            0
        );
    }
}

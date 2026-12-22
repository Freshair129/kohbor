//! Files of the P-HEALTH host (MEASURE-001, MEASURE-002): the persisted state, the retention record, the crash marker
//! and the performance summary of the running app.
//!
//! Everything lives in the settings directory. The state file holds exactly what `kohbor_measure::Persisted`
//! serialises (consent, consent_version, retention binding, installation_id, queue, sent-log); the host adds nothing.

use std::path::{Path, PathBuf};

use kohbor_measure::{Persisted, RetentionCheck};

pub(crate) const STATE_FILE: &str = "measure-health-state.json";
/// The recorded check of the hosting provider's platform-log retention. Absent or invalid means the switch is hidden.
pub(crate) const RETENTION_FILE: &str = "measure-retention.json";
pub(crate) const CRASH_MARKER_FILE: &str = "measure-health-crash-marker";
pub(crate) const PERF_FILE: &str = "measure-health-perf.json";

pub(crate) struct Store {
    dir: PathBuf,
}

impl Store {
    pub(crate) fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Stored state as text; `None` when the file is missing or unreadable (the crate then starts switched off).
    pub(crate) fn read_state(&self) -> Option<String> {
        std::fs::read_to_string(self.path(STATE_FILE)).ok()
    }

    pub(crate) fn write_state(&self, persisted: &Persisted) -> std::io::Result<()> {
        crate::atomic::write(&self.path(STATE_FILE), persisted.to_json().as_bytes())
    }

    /// The retention record from the first directory that holds a valid one. A missing, unreadable or
    /// implausible record is `None`: the switch stays hidden (crate rule F8/B3).
    pub(crate) fn read_retention(dirs: &[&Path]) -> Option<RetentionCheck> {
        dirs.iter().find_map(|dir| {
            let text = std::fs::read_to_string(dir.join(RETENTION_FILE)).ok()?;
            RetentionCheck::parse(&text)
        })
    }

    /// Whether a crash marker was left by the previous run. The marker is removed either way.
    pub(crate) fn take_crash_marker(&self) -> bool {
        std::fs::remove_file(self.path(CRASH_MARKER_FILE)).is_ok()
    }

    /// The summary of the run so far; rewritten while the app runs, reported by the next start.
    pub(crate) fn write_perf(&self, text: &str) -> std::io::Result<()> {
        crate::atomic::write(&self.path(PERF_FILE), text.as_bytes())
    }

    /// The summary a previous run left. The file is removed either way.
    pub(crate) fn take_perf(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.path(PERF_FILE)).ok();
        self.remove_perf();
        text
    }

    pub(crate) fn remove_perf(&self) {
        let _ = std::fs::remove_file(self.path(PERF_FILE));
    }
}

/// Writes the marker. Called from the panic hook, so it must not panic or allocate more than it has to.
pub(crate) fn write_crash_marker(dir: &Path) {
    let _ = std::fs::write(dir.join(CRASH_MARKER_FILE), b"panic_3");
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_measure::{Limits, Measure};

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kohbor-measure-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_state_loads_switched_off() {
        let dir = temp("missing");
        let store = Store::new(&dir);
        assert!(store.read_state().is_none());
        let persisted = Persisted::load(None, kohbor_measure::random_installation_id);
        let measure = Measure::new(
            persisted,
            Limits::default(),
            None,
            Box::new(|| "0".repeat(32)),
        );
        assert!(!measure.is_on());
        assert!(!measure.switch_visible());
    }

    #[test]
    fn state_round_trips_and_corrupt_state_loads_off() {
        let dir = temp("roundtrip");
        let store = Store::new(&dir);
        let persisted = Persisted::load(None, kohbor_measure::random_installation_id);
        store.write_state(&persisted).unwrap();
        let text = store.read_state().unwrap();
        let again = Persisted::load(Some(&text), kohbor_measure::random_installation_id);
        assert_eq!(again.installation_id(), persisted.installation_id());
        std::fs::write(dir.join(STATE_FILE), b"{not json").unwrap();
        let text = store.read_state().unwrap();
        let fresh = Persisted::load(Some(&text), kohbor_measure::random_installation_id);
        assert_ne!(fresh.installation_id(), persisted.installation_id());
    }

    #[test]
    fn retention_record_is_read_only_when_valid() {
        let dir = temp("retention");
        assert!(Store::read_retention(&[dir.as_path()]).is_none());
        std::fs::write(dir.join(RETENTION_FILE), b"{\"plan\":\"free\"}").unwrap();
        assert!(Store::read_retention(&[dir.as_path()]).is_none());
        std::fs::write(
            dir.join(RETENTION_FILE),
            br#"{"plan":"free","platform_log_days":1,"checked_on":"2026-12-21","dashboard_inspected":false}"#,
        )
        .unwrap();
        let record = Store::read_retention(&[dir.as_path()]).unwrap();
        assert_eq!(record.platform_log_days, 1);
        // an implausible number of days is refused
        std::fs::write(
            dir.join(RETENTION_FILE),
            br#"{"plan":"free","platform_log_days":0,"checked_on":"2026-12-21","dashboard_inspected":false}"#,
        )
        .unwrap();
        assert!(Store::read_retention(&[dir.as_path()]).is_none());
    }

    #[test]
    fn crash_marker_is_taken_once() {
        let dir = temp("marker");
        let store = Store::new(&dir);
        assert!(!store.take_crash_marker());
        write_crash_marker(&dir);
        assert!(store.take_crash_marker());
        assert!(!store.take_crash_marker());
    }
}

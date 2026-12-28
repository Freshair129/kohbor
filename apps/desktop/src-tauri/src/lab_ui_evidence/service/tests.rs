use super::*;
use crate::lab::ui_evidence::config;
use crate::lab::ui_evidence::model::TriggerRecord;
use crate::lab::ui_evidence::model::{
    HostPhase, Nullable, RendererReportState, RendererStateRecord, SeenPhase, TopologyClass,
    ViewportRecord,
};
use crate::lab::ui_evidence::observer::{self, WatcherFactsSource};
use crate::lab::ui_evidence::screen_copy::{CopyError, CopyErrorKind, RawFrame};
use crate::lab::ui_evidence::service::worker::{StoreEntry, WritePhase};
use crate::lab::ui_evidence::topology::{ControlWindowFact, DotaWindowFact, RawMonitor};
use crate::lab::ui_evidence::view_capture::{ViewError, ViewOutcome};
use crate::lab::ui_evidence::watchers::{WatcherFacts, Watchers};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Condvar;
use std::sync::OnceLock;

#[derive(Default)]
struct FakeClock {
    now: AtomicU64,
}

impl FakeClock {
    fn advance(&self, milliseconds: u64) {
        let _ = self
            .now
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                Some(now.saturating_add(milliseconds))
            });
    }
}

impl super::super::budget::MonotonicClock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::Acquire)
    }
}

impl Clock for FakeClock {
    fn wall_utc(&self) -> String {
        "2026-12-21T12:34:56.000Z".to_owned()
    }

    fn unix_ms(&self) -> u64 {
        1_798_000_000_000
    }
}

struct FakeRandom(AtomicUsize);

impl RandomSource for FakeRandom {
    fn fill_bytes(&self, output: &mut [u8]) -> Result<(), super::super::ids::RandomError> {
        let salt = self.0.fetch_add(1, Ordering::AcqRel) as u8;
        for (index, byte) in output.iter_mut().enumerate() {
            *byte = salt.wrapping_add(index as u8);
        }
        Ok(())
    }
}

struct FakeTopology {
    monitors: Vec<RawMonitor>,
    dota: DotaWindowFact,
    control: ControlWindowFact,
}

impl TopologySource for FakeTopology {
    fn monitors(&self) -> Result<Vec<RawMonitor>, QueryError> {
        Ok(self.monitors.clone())
    }

    fn dota_window(&self) -> Result<DotaWindowFact, QueryError> {
        Ok(self.dota.clone())
    }

    fn control_window(&self) -> Result<ControlWindowFact, QueryError> {
        Ok(self.control.clone())
    }
}

struct FakeScreen {
    fail_copy: bool,
    fail_x: Option<i64>,
    black: bool,
    exclusive: bool,
    stall: Option<Arc<StallGate>>,
    panic_once: Option<Arc<AtomicBool>>,
    pixel_sentinel: Option<[u8; 4]>,
    copied: Mutex<Vec<Rect>>,
}

#[derive(Default)]
struct StallGate {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}

impl StallGate {
    fn wait_until_started(&self) {
        let until = Instant::now() + Duration::from_secs(3);
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while !state.0 && Instant::now() < until {
            let remaining = until.saturating_duration_since(Instant::now());
            let waited = self.changed.wait_timeout(state, remaining);
            state = waited.unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
        assert!(state.0, "worker did not reach the stalled copy");
    }

    fn release(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.1 = true;
        self.changed.notify_all();
    }
}

impl ScreenSource for FakeScreen {
    fn copy_rect(&self, rect: &Rect) -> Result<RawFrame, CopyError> {
        self.copied
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(rect.clone());
        if let Some(stall) = self.stall.as_ref() {
            let mut state = stall
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.0 = true;
            stall.changed.notify_all();
            while !state.1 {
                state = stall
                    .changed
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        }
        if self
            .panic_once
            .as_ref()
            .is_some_and(|panic_once| panic_once.swap(false, Ordering::AcqRel))
        {
            panic!("SENTINEL_FAKE_HOME_SENTINEL_PLAYER");
        }
        if self.fail_copy || self.fail_x == Some(rect.x) {
            return Err(CopyError {
                kind: CopyErrorKind::SourceUnavailable,
                os_code: None,
            });
        }
        let pixel = if self.black {
            [0, 0, 0, 255]
        } else {
            self.pixel_sentinel.unwrap_or([0, 0, 255, 255])
        };
        let pixel2 = if self.black { pixel } else { [0, 255, 0, 255] };
        Ok(RawFrame {
            width: 2,
            height: 1,
            stride: 8,
            bgra: [pixel, pixel2].concat(),
        })
    }

    fn exclusive_fullscreen(&self) -> Option<bool> {
        Some(self.exclusive)
    }
}

struct FakeView {
    timeout: bool,
}

impl ViewSource for FakeView {
    fn capture_png(&self, _timeout_ms: u64) -> ViewOutcome {
        if self.timeout {
            return ViewOutcome {
                result: Err(ViewError::Timeout),
                main_thread_us: None,
                finished_mono_ms: 0,
            };
        }
        let image = screen_copy::finish_frame(CopiedFrame {
            role: ArtifactRole::KohborView,
            result: Ok(RawFrame {
                width: 2,
                height: 1,
                stride: 8,
                bgra: vec![0, 0, 255, 255, 0, 255, 0, 255],
            }),
            captured_mono_ms: 0,
        });
        ViewOutcome {
            result: image
                .map(|image| image.png)
                .map_err(|failure| ViewError::StartFailed(failure.detail)),
            main_thread_us: Some(10),
            finished_mono_ms: 0,
        }
    }
}

struct FakeHost {
    facts: HostFacts,
    report: RendererReport,
}

struct TestWatcherFacts {
    facts: WatcherFacts,
    reads: AtomicUsize,
    panic_once: AtomicBool,
}

impl WatcherFactsSource for TestWatcherFacts {
    fn read(&self) -> WatcherFacts {
        self.reads.fetch_add(1, Ordering::AcqRel);
        if self.panic_once.swap(false, Ordering::AcqRel) {
            panic!("observer fact read panic sentinel");
        }
        self.facts.clone()
    }
}

impl HostFactsSource for FakeHost {
    fn host_facts(&self) -> HostFacts {
        self.facts.clone()
    }

    fn renderer_report(&self) -> RendererReport {
        self.report.clone()
    }
}

fn unknown_host_facts() -> HostFacts {
    HostFacts {
        phase: None,
        phase_age_ms: None,
        session_epoch: None,
        draft_screen: None,
        gsi: None,
        steam: None,
        capture: None,
        game_clock_s: None,
        control: None,
        dota: None,
        overlays_visible_to_capture: false,
        player_names_displayed: None,
    }
}

#[derive(Default)]
struct RecordingLog(Mutex<Vec<String>>);

impl LogSink for RecordingLog {
    fn write(&self, _level: LogLevel, event: &'static str, fields: &[LogField]) {
        let fields = fields
            .iter()
            .map(|field| format!("{}={}", field.key, field.value))
            .collect::<Vec<_>>()
            .join(" ");
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(format!("{event} {fields}"));
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FailurePoint {
    Artifact,
    SetRecord,
    Index,
    Ledger,
    Viewer,
}

struct FaultStore {
    point: FailurePoint,
    fail_once: Arc<AtomicBool>,
}

impl FaultStore {
    fn new(point: FailurePoint) -> Self {
        Self {
            point,
            fail_once: Arc::new(AtomicBool::new(true)),
        }
    }

    fn fail_atomic(&self, phase: WritePhase) -> bool {
        let target = match self.point {
            FailurePoint::Artifact => phase == WritePhase::Artifact,
            FailurePoint::SetRecord => phase == WritePhase::SetRecord,
            FailurePoint::Viewer => phase == WritePhase::Viewer,
            FailurePoint::Index | FailurePoint::Ledger => false,
        };
        target && self.fail_once.swap(false, Ordering::AcqRel)
    }
}

impl EvidenceStore for FaultStore {
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        FsEvidenceStore.create_dir_all(path)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        FsEvidenceStore.create_dir(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        FsEvidenceStore.read_file(path)
    }

    fn entries(&self, path: &Path) -> io::Result<Vec<StoreEntry>> {
        FsEvidenceStore.entries(path)
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        FsEvidenceStore.file_len(path)
    }

    fn write_atomic(
        &self,
        root: &Path,
        path: &Path,
        bytes: &[u8],
        phase: WritePhase,
    ) -> io::Result<()> {
        if self.fail_atomic(phase) {
            return Err(io::Error::other(
                r"C:\fake-home\SENTINEL_PLAYER_WINDOW_TITLE",
            ));
        }
        FsEvidenceStore.write_atomic(root, path, bytes, phase)
    }

    fn write_ledger(&self, root: &Path, path: &Path, ledger: &CapLedger) -> io::Result<()> {
        if self.point == FailurePoint::Ledger && self.fail_once.swap(false, Ordering::AcqRel) {
            return Err(io::Error::other(
                r"C:\fake-home\SENTINEL_PLAYER_WINDOW_TITLE",
            ));
        }
        FsEvidenceStore.write_ledger(root, path, ledger)
    }

    fn open_index(&self, root: &Path, path: &Path) -> io::Result<Box<dyn Write + Send>> {
        let inner = FsEvidenceStore.open_index(root, path)?;
        Ok(Box::new(FaultIndexWriter {
            inner,
            point: self.point,
            fail_once: Arc::clone(&self.fail_once),
            write_count: 0,
            partial_pending: false,
        }))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        FsEvidenceStore.rename(from, to)
    }

    fn remove_partial(&self, path: &Path) -> io::Result<()> {
        FsEvidenceStore.remove_partial(path)
    }
}

struct CrashStore {
    point: FailurePoint,
    crashed: Arc<AtomicBool>,
}

impl CrashStore {
    fn new(point: FailurePoint) -> Self {
        Self {
            point,
            crashed: Arc::new(AtomicBool::new(false)),
        }
    }

    fn unavailable_after_crash(&self) -> io::Result<()> {
        if self.crashed.load(Ordering::Acquire) {
            Err(io::Error::other("synthetic store stopped after crash step"))
        } else {
            Ok(())
        }
    }

    fn trip(&self, matches: bool) -> bool {
        matches && !self.crashed.swap(true, Ordering::AcqRel)
    }
}

impl EvidenceStore for CrashStore {
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.unavailable_after_crash()?;
        FsEvidenceStore.create_dir_all(path)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        self.unavailable_after_crash()?;
        FsEvidenceStore.create_dir(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        FsEvidenceStore.read_file(path)
    }

    fn entries(&self, path: &Path) -> io::Result<Vec<StoreEntry>> {
        FsEvidenceStore.entries(path)
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        FsEvidenceStore.file_len(path)
    }

    fn write_atomic(
        &self,
        root: &Path,
        path: &Path,
        bytes: &[u8],
        phase: WritePhase,
    ) -> io::Result<()> {
        self.unavailable_after_crash()?;
        let crashes_here = match self.point {
            FailurePoint::Artifact => phase == WritePhase::Artifact,
            FailurePoint::SetRecord => phase == WritePhase::SetRecord,
            FailurePoint::Viewer => phase == WritePhase::Viewer,
            FailurePoint::Index | FailurePoint::Ledger => false,
        };
        if self.trip(crashes_here) {
            return Err(io::Error::other("synthetic store stopped after crash step"));
        }
        FsEvidenceStore.write_atomic(root, path, bytes, phase)
    }

    fn write_ledger(&self, root: &Path, path: &Path, ledger: &CapLedger) -> io::Result<()> {
        self.unavailable_after_crash()?;
        if self.trip(self.point == FailurePoint::Ledger) {
            return Err(io::Error::other("synthetic store stopped after crash step"));
        }
        FsEvidenceStore.write_ledger(root, path, ledger)
    }

    fn open_index(&self, root: &Path, path: &Path) -> io::Result<Box<dyn Write + Send>> {
        self.unavailable_after_crash()?;
        Ok(Box::new(CrashIndexWriter {
            inner: FsEvidenceStore.open_index(root, path)?,
            point: self.point,
            crashed: Arc::clone(&self.crashed),
        }))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.unavailable_after_crash()?;
        FsEvidenceStore.rename(from, to)
    }

    fn remove_partial(&self, path: &Path) -> io::Result<()> {
        self.unavailable_after_crash()?;
        FsEvidenceStore.remove_partial(path)
    }
}

struct CrashIndexWriter {
    inner: Box<dyn Write + Send>,
    point: FailurePoint,
    crashed: Arc<AtomicBool>,
}

impl Write for CrashIndexWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.crashed.load(Ordering::Acquire) {
            return Err(io::Error::other("synthetic store stopped after crash step"));
        }
        let is_set_saved = bytes
            .strip_suffix(b"\n")
            .and_then(|json| serde_json::from_slice::<IndexLine>(json).ok())
            .is_some_and(|line| matches!(line, IndexLine::SetSaved { .. }));
        if self.point == FailurePoint::Index
            && is_set_saved
            && !self.crashed.swap(true, Ordering::AcqRel)
        {
            let partial_len = (bytes.len() / 2).max(1).min(bytes.len());
            return self.inner.write(&bytes[..partial_len]);
        }
        self.inner.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.crashed.load(Ordering::Acquire) {
            return Err(io::Error::other("synthetic store stopped after crash step"));
        }
        self.inner.flush()
    }
}

struct SeededCapStore {
    seed_file: PathBuf,
    virtual_len: u64,
}

impl EvidenceStore for SeededCapStore {
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        FsEvidenceStore.create_dir_all(path)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        FsEvidenceStore.create_dir(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        FsEvidenceStore.read_file(path)
    }

    fn entries(&self, path: &Path) -> io::Result<Vec<StoreEntry>> {
        FsEvidenceStore.entries(path)
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        if path == self.seed_file.as_path() {
            FsEvidenceStore.file_len(path)?;
            Ok(self.virtual_len)
        } else {
            FsEvidenceStore.file_len(path)
        }
    }

    fn write_atomic(
        &self,
        root: &Path,
        path: &Path,
        bytes: &[u8],
        phase: WritePhase,
    ) -> io::Result<()> {
        FsEvidenceStore.write_atomic(root, path, bytes, phase)
    }

    fn write_ledger(&self, root: &Path, path: &Path, ledger: &CapLedger) -> io::Result<()> {
        FsEvidenceStore.write_ledger(root, path, ledger)
    }

    fn open_index(&self, root: &Path, path: &Path) -> io::Result<Box<dyn Write + Send>> {
        FsEvidenceStore.open_index(root, path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        FsEvidenceStore.rename(from, to)
    }

    fn remove_partial(&self, path: &Path) -> io::Result<()> {
        FsEvidenceStore.remove_partial(path)
    }
}

struct FaultIndexWriter {
    inner: Box<dyn Write + Send>,
    point: FailurePoint,
    fail_once: Arc<AtomicBool>,
    write_count: usize,
    partial_pending: bool,
}

impl Write for FaultIndexWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.partial_pending {
            self.partial_pending = false;
            return Err(io::Error::other(
                r"C:\fake-home\SENTINEL_PLAYER_WINDOW_TITLE",
            ));
        }
        if self.point == FailurePoint::Index
            && self.write_count > 0
            && self.fail_once.swap(false, Ordering::AcqRel)
        {
            let partial_len = (bytes.len() / 2).max(1).min(bytes.len());
            let written = self.inner.write(&bytes[..partial_len])?;
            self.partial_pending = true;
            self.write_count = self.write_count.saturating_add(1);
            return Ok(written);
        }
        self.write_count = self.write_count.saturating_add(1);
        self.inner.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[test]
fn remove_partial_deletes_only_a_flat_partial_folder_it_could_have_created() {
    let temp = TempRoot::new("remove-partial");
    let store = FsEvidenceStore;

    // A flat `.partial` folder with regular files is removed.
    let flat = temp.0.join("set-a.partial");
    fs::create_dir(&flat).expect("create partial folder");
    fs::write(flat.join("a.png"), b"x").expect("write file");
    fs::write(flat.join("set.json"), b"{}").expect("write file");
    store.remove_partial(&flat).expect("remove flat partial");
    assert!(!flat.exists());

    // A missing folder is not an error.
    store.remove_partial(&flat).expect("missing is fine");

    // A folder whose name is not `<name>.partial` is refused and left untouched.
    let final_folder = temp.0.join("set-b");
    fs::create_dir(&final_folder).expect("create final folder");
    fs::write(final_folder.join("keep.png"), b"x").expect("write file");
    assert!(store.remove_partial(&final_folder).is_err());
    assert!(final_folder.join("keep.png").exists());

    // A bare `.partial` name is refused.
    let bare = temp.0.join(".partial");
    fs::create_dir(&bare).expect("create bare folder");
    assert!(store.remove_partial(&bare).is_err());
    assert!(bare.exists());

    // A nested directory is never removed recursively: the call fails and the subfolder stays.
    let nested = temp.0.join("set-c.partial");
    fs::create_dir_all(nested.join("inner")).expect("create nested folder");
    fs::write(nested.join("inner").join("deep.png"), b"x").expect("write file");
    assert!(store.remove_partial(&nested).is_err());
    assert!(nested.join("inner").join("deep.png").exists());

    // A plain file named like a partial folder is refused.
    let file_like = temp.0.join("set-d.partial");
    fs::write(&file_like, b"x").expect("write file");
    assert!(store.remove_partial(&file_like).is_err());
    assert!(file_like.exists());
}

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        loop {
            let path = std::env::temp_dir().join(format!(
                "kohbor-ui-evidence-service-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create owned temp root: {error}"),
            }
        }
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn monitor(x: i64) -> RawMonitor {
    RawMonitor {
        rect: Rect {
            x,
            y: 0,
            width: 2,
            height: 1,
        },
        primary: Some(x == 0),
        scale_factor: Some(1.0),
    }
}

fn deps(root: PathBuf, topology: FakeTopology, screen: FakeScreen, view: FakeView) -> ServiceDeps {
    deps_with_clock(root, topology, screen, view, Arc::new(FakeClock::default()))
}

fn deps_with_clock(
    root: PathBuf,
    topology: FakeTopology,
    screen: FakeScreen,
    view: FakeView,
    clock: Arc<FakeClock>,
) -> ServiceDeps {
    static RANDOM_SEED: AtomicUsize = AtomicUsize::new(0);
    ServiceDeps {
        clock,
        random: Arc::new(FakeRandom(AtomicUsize::new(
            RANDOM_SEED.fetch_add(1, Ordering::AcqRel),
        ))),
        topology: Arc::new(topology),
        screen: Arc::new(screen),
        view: Arc::new(view),
        host_facts: Arc::new(FakeHost {
            facts: HostFacts {
                player_names_displayed: Some(false),
                overlays_visible_to_capture: true,
                ..unknown_host_facts()
            },
            report: RendererReport::default(),
        }),
        root,
        build: BuildInfo {
            app_version: "0.4.0-alpha.6".to_owned(),
            git_sha_short: Some("abcdef123".to_owned()),
            git_dirty: Some(false),
            source_revision_full: Some("abcdef1234567890abcdef1234567890abcdef12".to_owned()),
            build_date: None,
            profile: BuildProfile::Debug,
            exe_sha256: None,
            exe_bytes: None,
            machine_tag: None,
            os_build: None,
            environment: SwitchEnvironment {
                kohbor_lab: Nullable::some("1".to_owned()),
                kohbor_lab_debug_clips: Nullable::none(),
                kohbor_lab_ui_evidence: Nullable::none(),
                kohbor_demo: Nullable::some("1".to_owned()),
                kohbor_capture: Nullable::none(),
                kohbor_hide_overlays_from_capture: Nullable::none(),
            },
            minimap_recorder_enabled: None,
            debug_clips_enabled: false,
        },
        set_priority: || {},
    }
}

fn manual_request() -> TriggerRequest {
    TriggerRequest {
        trigger: TriggerRecord {
            kind: TriggerKind::Manual,
            source: TriggerSource::Manual,
            fired_mono_ms: 0,
            detail: BTreeMap::from([("control".to_owned(), Value::String("button".to_owned()))]),
        },
        dedupe_key: None,
        transition: None,
        worst_case_bytes: 8 * 1024 * 1024,
    }
}

fn test_renderer_state(
    sequence: u64,
    phase: Option<SeenPhase>,
    viewport: Option<ViewportRecord>,
) -> RendererStateRecord {
    RendererStateRecord {
        report_state: RendererReportState::Fresh,
        source: "renderer_reported".to_owned(),
        report_seq: Nullable::some(sequence),
        report_age_ms: Nullable::none(),
        page: Nullable::none(),
        field_kind: Nullable::none(),
        idle_headline: Nullable::none(),
        layout_mode: Nullable::none(),
        arrangement: Nullable::none(),
        card_form: Nullable::none(),
        card_sections: Nullable::none(),
        too_small: Nullable::none(),
        second_monitor_setting: Nullable::none(),
        pinned_side: Nullable::none(),
        popover: Nullable::none(),
        measured_box: Nullable::none(),
        viewport: Nullable(viewport),
        phase_seen: Nullable(phase),
        host_lost: Nullable::none(),
        locale: Nullable::none(),
    }
}

fn phase_request() -> TriggerRequest {
    TriggerRequest {
        trigger: TriggerRecord {
            kind: TriggerKind::PhaseChanged,
            source: TriggerSource::Host,
            fired_mono_ms: 0,
            detail: BTreeMap::from([
                ("from".to_owned(), Value::String("draft".to_owned())),
                ("to".to_owned(), Value::String("live".to_owned())),
            ]),
        },
        dedupe_key: None,
        transition: Some(("draft".to_owned(), "live".to_owned())),
        worst_case_bytes: 8 * 1024 * 1024,
    }
}

fn wait_for_sets(handle: &Handle, expected: u64) {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if handle.status().sets_saved >= expected {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        handle.status().sets_saved,
        expected,
        "{:?}",
        handle.status()
    );
}

fn wait_for_error(handle: &Handle, expected: &str) {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if handle.status().last_error.as_deref() == Some(expected) {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(handle.status().last_error.as_deref(), Some(expected));
}

fn wait_for_any_error(handle: &Handle) {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if handle.status().last_error.is_some() {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(handle.status().last_error.is_some());
}

fn spawn_shutdown(handle: &Handle) -> mpsc::Receiver<()> {
    let (done_sender, done_receiver) = mpsc::channel();
    let shutdown_handle = handle.clone();
    let _ = thread::spawn(move || {
        shutdown_handle.shutdown();
        let _ = done_sender.send(());
    });
    done_receiver
}

fn finish_shutdown(done_receiver: mpsc::Receiver<()>) {
    assert!(
        done_receiver.recv_timeout(Duration::from_secs(3)).is_ok(),
        "worker shutdown did not finish within the bounded test wait"
    );
}

fn shutdown_with_timeout(handle: &Handle) {
    finish_shutdown(spawn_shutdown(handle));
}

fn phase_request_with_id(index: usize, at_ms: u64) -> TriggerRequest {
    let from = format!("test-phase-{index}-from");
    let to = format!("test-phase-{index}-to");
    let mut request = phase_request();
    request.trigger.fired_mono_ms = at_ms;
    request
        .trigger
        .detail
        .insert("from".to_owned(), Value::String(from.clone()));
    request
        .trigger
        .detail
        .insert("to".to_owned(), Value::String(to.clone()));
    request.transition = Some((from, to));
    request
}

fn budget_with_active_queue_and_optional_pending(
    queued_sets: usize,
    pending_set: bool,
) -> BudgetState {
    let config = BudgetConfig::default();
    assert!(queued_sets <= config.queue_cap);
    assert!(!pending_set || queued_sets < config.queue_cap);
    let mut budget = BudgetState::with_config(config.clone(), 0);
    let mut now = 0_u64;
    let scheduled = budget.transition(phase_request_with_id(0, now), now);
    assert_eq!(scheduled.outcome, BudgetOutcome::Scheduled);
    budget = scheduled.state;
    let mut deadline = budget
        .pending
        .as_ref()
        .map(|pending| pending.settle_until_ms)
        .expect("initial pending set");
    let started = budget.advance(deadline);
    assert_eq!(started.outcome, BudgetOutcome::Started);
    budget = started.state;
    now = deadline;

    for index in 0..queued_sets {
        now = now.saturating_add(config.auto_spacing_ms);
        let scheduled = budget.transition(phase_request_with_id(index + 1, now), now);
        assert_eq!(scheduled.outcome, BudgetOutcome::Scheduled);
        budget = scheduled.state;
        deadline = budget
            .pending
            .as_ref()
            .map(|pending| pending.settle_until_ms)
            .expect("queued pending set");
        let queued = budget.advance(deadline);
        assert_eq!(queued.outcome, BudgetOutcome::Queued);
        budget = queued.state;
        now = deadline;
    }

    if pending_set {
        now = now.saturating_add(config.auto_spacing_ms);
        let scheduled = budget.transition(phase_request_with_id(queued_sets + 1, now), now);
        assert_eq!(scheduled.outcome, BudgetOutcome::Scheduled);
        budget = scheduled.state;
    }
    assert!(budget.active.is_some());
    assert_eq!(budget.queue.len(), queued_sets);
    assert_eq!(budget.pending.is_some(), pending_set);
    budget
}

fn wait_for_cap(handle: &Handle) {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if handle.status().cap_reached {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(handle.status().cap_reached);
}

fn service(root: PathBuf, topology: FakeTopology, screen: FakeScreen, view: FakeView) -> Handle {
    start(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        deps(root, topology, screen, view),
        Arc::new(NullLog),
    )
    .expect("start worker")
    .expect("enabled service")
}

fn service_with_store(
    root: PathBuf,
    topology: FakeTopology,
    screen: FakeScreen,
    view: FakeView,
    store_and_log: (Arc<dyn EvidenceStore>, Arc<dyn LogSink>),
    clock: Arc<FakeClock>,
    set_priority: fn(),
) -> Handle {
    let (store, log) = store_and_log;
    let mut deps = deps_with_clock(root, topology, screen, view, clock);
    deps.set_priority = set_priority;
    start_with_store(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        deps,
        log,
        store,
        BudgetConfig::default(),
    )
    .expect("start worker")
}

fn service_with_facts(
    root: PathBuf,
    topology: FakeTopology,
    screen: FakeScreen,
    view: FakeView,
    facts: HostFacts,
) -> Handle {
    let mut deps = deps(root, topology, screen, view);
    deps.host_facts = Arc::new(FakeHost {
        facts,
        report: RendererReport::default(),
    });
    start(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        deps,
        Arc::new(NullLog),
    )
    .expect("start worker")
    .expect("enabled service")
}

fn rect(x: i64, y: i64, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn saved_set_dirs(root: &Path) -> Vec<PathBuf> {
    let mut folders = fs::read_dir(root.join(RUNS_DIR_NAME))
        .expect("runs directory")
        .flatten()
        .filter_map(|run| {
            let sets = run.path().join(SETS_DIR_NAME);
            fs::read_dir(sets).ok().map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| {
                        entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false)
                            && !entry.file_name().to_string_lossy().ends_with(".partial")
                    })
                    .map(|entry| entry.path())
                    .collect::<Vec<_>>()
            })
        })
        .flatten()
        .collect::<Vec<_>>();
    folders.sort();
    folders
}

fn assert_indexed_sets_are_complete(run_dir: &Path) {
    let index_path = run_dir.join("index.jsonl");
    assert!(matches!(
        index::verify_chain(index_path).expect("verify index"),
        index::ChainVerification::Verified { .. }
            | index::ChainVerification::TruncatedLastLine { .. }
    ));
    let bytes = fs::read(run_dir.join("index.jsonl")).expect("read index");
    for line in bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let Ok(IndexLine::SetSaved {
            folder, set_sha256, ..
        }) = serde_json::from_slice::<IndexLine>(line)
        else {
            continue;
        };
        let set_dir = run_dir.join(SETS_DIR_NAME).join(folder);
        let set_bytes = fs::read(set_dir.join("set.json")).expect("indexed set record");
        assert_eq!(index::sha256(&set_bytes), set_sha256);
        let set: SetRecord = serde_json::from_slice(&set_bytes).expect("parse indexed set");
        assert!(set.validate().is_ok());
        for artifact in &set.artifacts {
            let artifact_path = set_dir.join(&artifact.file);
            let artifact_bytes = fs::read(&artifact_path).expect("indexed artifact");
            assert_eq!(
                u64::try_from(artifact_bytes.len()).expect("artifact length"),
                artifact.byte_size
            );
            assert_eq!(index::sha256(&artifact_bytes), artifact.sha256);
        }
    }
}

fn assert_run_closed_once(run_dir: &Path) {
    let index_text = fs::read_to_string(run_dir.join("index.jsonl")).expect("index text");
    assert_eq!(index_text.matches("\"type\":\"run_closed\"").count(), 1);
}

fn run_and_set(root: &Path) -> (PathBuf, SetRecord) {
    let runs = root.join(RUNS_DIR_NAME);
    let run_dir = fs::read_dir(runs)
        .expect("runs directory")
        .flatten()
        .find(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .expect("run folder")
        .path();
    let set_dir = fs::read_dir(run_dir.join(SETS_DIR_NAME))
        .expect("sets directory")
        .flatten()
        .find(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .expect("set folder")
        .path();
    let record = serde_json::from_slice(&fs::read(set_dir.join("set.json")).expect("set bytes"))
        .expect("parse set");
    (run_dir, record)
}

fn split_topology() -> FakeTopology {
    FakeTopology {
        monitors: vec![monitor(0), monitor(2)],
        dota: DotaWindowFact::Visible(Rect {
            x: 0,
            y: 0,
            width: 2,
            height: 1,
        }),
        control: ControlWindowFact::Visible(Rect {
            x: 2,
            y: 0,
            width: 2,
            height: 1,
        }),
    }
}

fn shared_topology() -> FakeTopology {
    FakeTopology {
        monitors: vec![monitor(0)],
        dota: DotaWindowFact::Visible(Rect {
            x: 0,
            y: 0,
            width: 2,
            height: 1,
        }),
        control: ControlWindowFact::Visible(Rect {
            x: 0,
            y: 0,
            width: 2,
            height: 1,
        }),
    }
}

fn good_screen() -> FakeScreen {
    FakeScreen {
        fail_copy: false,
        fail_x: None,
        black: false,
        exclusive: false,
        stall: None,
        panic_once: None,
        pixel_sentinel: None,
        copied: Mutex::new(Vec::new()),
    }
}

#[test]
fn two_monitor_capture_writes_complete_artifacts_set_index_ledger_and_viewer() {
    let root = TempRoot::new("two-monitor");
    let handle = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();

    let (run_dir, set) = run_and_set(&root.0);
    assert_eq!(set.topology.class, TopologyClass::TwoMonitorSplit);
    assert_eq!(set.artifacts.len(), 3);
    let run_name = run_dir
        .file_name()
        .and_then(|name| name.to_str())
        .expect("generated run folder name");
    assert!(!run_name.contains(['/', '\\']));
    assert!(RunId::parse(run_name).is_ok());
    assert!(!set.folder.contains(['/', '\\']));
    assert!(EvidenceId::parse(&set.evidence_id.to_string()).is_ok());
    for artifact in &set.artifacts {
        assert!(!artifact.file.contains(['/', '\\']));
        assert!(ArtifactId::parse(&artifact.artifact_id.to_string()).is_ok());
        assert_eq!(artifact.artifact_id.role(), artifact.role.slug());
        assert_eq!(
            artifact.file,
            format!("e{:04}.{}.png", set.seq, artifact.role.slug().as_str())
        );
    }
    assert!(set.state.overlays.visible_to_capture);
    assert!(set.validate().is_ok());
    assert!(run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.dota-monitor.png")
        .is_file());
    assert!(run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.kohbor-monitor.png")
        .is_file());
    assert!(run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.kohbor-view.png")
        .is_file());
    assert!(matches!(
        index::verify_chain(run_dir.join("index.jsonl")),
        Ok(index::ChainVerification::Verified { .. })
    ));
    let ledger: LedgerRecord =
        serde_json::from_slice(&fs::read(root.0.join(LEDGER_FILE_NAME)).expect("ledger bytes"))
            .expect("ledger json");
    assert_eq!(
        ledger.total_bytes,
        scan_run_bytes(&FsEvidenceStore, &root.0.join(RUNS_DIR_NAME)).expect("scan run bytes")
    );
    let viewer = fs::read_to_string(root.0.join(VIEWER_FILE_NAME)).expect("viewer file");
    assert!(viewer.contains(set.run_id.as_str()));
}

#[test]
fn written_file_names_use_generated_ids_and_fixed_role_slugs() {
    let root = TempRoot::new("generated-file-names");
    let handle = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    let mut request = manual_request();
    request.trigger.detail.insert(
        "window_title".to_owned(),
        Value::String("SENTINEL_FILE_NAME_FROM_HOST".to_owned()),
    );
    request.trigger.detail.insert(
        "player".to_owned(),
        Value::String("SENTINEL_FILE_NAME_FROM_PLAYER".to_owned()),
    );
    assert_eq!(handle.submit(request), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    shutdown_with_timeout(&handle);

    let (run_dir, set) = run_and_set(&root.0);
    let run_name = run_dir
        .file_name()
        .and_then(|name| name.to_str())
        .expect("run folder name");
    assert_eq!(run_name, set.run_id.as_str());
    assert!(RunId::parse(run_name).is_ok());
    let trigger_kind = set
        .triggers
        .first()
        .map(|trigger| trigger.kind)
        .expect("set has trigger");
    assert_eq!(
        set.folder,
        set_folder_name(set.seq, &set.captured_at_utc, trigger_kind)
    );
    for artifact in &set.artifacts {
        let id = ArtifactId::parse(&artifact.artifact_id.to_string()).expect("artifact id");
        assert_eq!(
            artifact.file,
            format!("e{:04}.{}.png", id.evidence_id().seq(), id.role().as_str())
        );
    }

    let mut files = Vec::new();
    collect_files(&root.0, &mut files);
    for path in files {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("UTF-8 generated file name");
        assert!(!file_name.contains(['/', '\\']));
        assert!(!file_name.contains("SENTINEL_FILE_NAME_FROM_HOST"));
        assert!(!file_name.contains("SENTINEL_FILE_NAME_FROM_PLAYER"));
    }
}

#[test]
fn missing_evidence_root_is_created_as_one_plain_directory() {
    let temp = TempRoot::new("missing-root");
    let root = temp.0.join("evidence");
    assert!(!root.exists());
    let handle = service(
        root.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();
    assert!(root.is_dir());
    assert_eq!(saved_set_dirs(&root).len(), 1);
}

#[test]
fn plain_file_evidence_root_is_refused_without_writing_children() {
    let temp = TempRoot::new("file-root");
    let root = temp.0.join("evidence-file");
    fs::write(&root, b"keep this file").expect("make plain file root");
    let handle = service(
        root.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(
        handle.status().last_error.as_deref(),
        Some("root_not_a_plain_directory")
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    handle.shutdown();
    assert_eq!(
        fs::read(&root).expect("root file remains"),
        b"keep this file"
    );
    assert!(!temp.0.join("evidence-file").join(RUNS_DIR_NAME).exists());
    assert_eq!(
        handle.status().last_error.as_deref(),
        Some("root_not_a_plain_directory")
    );
}

#[cfg(windows)]
struct OwnedJunction(PathBuf);

#[cfg(windows)]
impl Drop for OwnedJunction {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(windows)]
#[test]
fn evidence_root_junction_is_refused_without_writing_under_target() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let temp = TempRoot::new("junction-root");
    let canonical = fs::canonicalize(&temp.0).expect("canonicalize test temp directory");
    let canonical_text = canonical.to_string_lossy();
    let canonical_path = canonical_text
        .strip_prefix("\\\\?\\")
        .unwrap_or(canonical_text.as_ref());
    let base = PathBuf::from(canonical_path);
    let target = base.join("target");
    let link = base.join("evidence-link");
    fs::create_dir(&target).expect("create junction target");
    assert!(matches!(
        fs::symlink_metadata(&link),
        Err(error) if error.kind() == io::ErrorKind::NotFound
    ));
    let _junction = OwnedJunction(link.clone());
    // `mklink` is a cmd builtin and cmd does not understand the `\"` escaping that `args` adds.
    let command = format!(
        "/C mklink /J \"{}\" \"{}\"",
        link.display(),
        target.display()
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

    let handle = service(
        link.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(
        handle.status().last_error.as_deref(),
        Some("root_not_a_plain_directory")
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    handle.shutdown();
    assert_eq!(
        handle.status().last_error.as_deref(),
        Some("root_not_a_plain_directory")
    );
    assert_eq!(
        fs::read_dir(&target).expect("target stays plain").count(),
        0
    );
}

#[test]
fn one_monitor_capture_uses_one_shared_image_for_both_roles() {
    let root = TempRoot::new("shared-monitor");
    let handle = service(
        root.0.clone(),
        shared_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();

    let (_, set) = run_and_set(&root.0);
    assert_eq!(set.topology.class, TopologyClass::SingleMonitorShared);
    assert!(set.artifacts.iter().any(|artifact| {
        artifact.role == ArtifactRole::SharedMonitor
            && artifact.contains == vec![ContainedRole::Dota, ContainedRole::KohborControl]
    }));
}

#[test]
fn unknown_names_flag_skips_kohbor_images_and_records_the_closed_reason() {
    let root = TempRoot::new("names-unknown");
    let host = FakeHost {
        facts: unknown_host_facts(),
        report: RendererReport::default(),
    };
    let mut deps = deps(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    deps.host_facts = Arc::new(host);
    let handle = start(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        deps,
        Arc::new(NullLog),
    )
    .expect("start")
    .expect("enabled");
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();

    let (_, set) = run_and_set(&root.0);
    assert!(set
        .artifacts
        .iter()
        .any(|artifact| artifact.role == ArtifactRole::DotaMonitor));
    assert!(!set.artifacts.iter().any(|artifact| matches!(
        artifact.role,
        ArtifactRole::KohborMonitor | ArtifactRole::KohborView
    )));
    assert!(set
        .unavailable
        .iter()
        .any(|entry| entry.reason == UnavailableReason::NamesDisplayedNoDecision));
}

#[test]
fn exclusive_fullscreen_does_not_copy_dota_monitor() {
    let root = TempRoot::new("exclusive");
    let screen = FakeScreen {
        exclusive: true,
        ..good_screen()
    };
    let handle = service(
        root.0.clone(),
        split_topology(),
        screen,
        FakeView { timeout: false },
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();
    let (_, set) = run_and_set(&root.0);
    assert!(!set
        .artifacts
        .iter()
        .any(|artifact| artifact.role == ArtifactRole::DotaMonitor));
    assert!(set.unavailable.iter().any(|entry| {
        entry.target == "dota_monitor" && entry.reason == UnavailableReason::DotaExclusiveFullscreen
    }));
}

#[test]
fn failed_monitor_copy_and_black_frames_are_saved_as_unavailable_roles() {
    let failed_root = TempRoot::new("copy-failure");
    let facts = HostFacts {
        player_names_displayed: Some(false),
        ..unknown_host_facts()
    };
    let failed = service_with_facts(
        failed_root.0.clone(),
        split_topology(),
        FakeScreen {
            fail_x: Some(0),
            ..good_screen()
        },
        FakeView { timeout: false },
        facts.clone(),
    );
    assert_eq!(failed.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&failed, 1);
    failed.shutdown();
    let (run_dir, set) = run_and_set(&failed_root.0);
    assert!(set
        .unavailable
        .iter()
        .any(|entry| entry.target == "dota_monitor"
            && entry.reason == UnavailableReason::ScreenCopyFailed));
    assert!(!run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.dota-monitor.png")
        .exists());
    assert!(set
        .artifacts
        .iter()
        .any(|artifact| artifact.role == ArtifactRole::KohborMonitor));

    let black_root = TempRoot::new("all-black");
    let black = service_with_facts(
        black_root.0.clone(),
        split_topology(),
        FakeScreen {
            black: true,
            ..good_screen()
        },
        FakeView { timeout: false },
        facts,
    );
    assert_eq!(black.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&black, 1);
    black.shutdown();
    let (run_dir, set) = run_and_set(&black_root.0);
    assert!(set.unavailable.iter().any(|entry| {
        entry.target == "dota_monitor" && entry.reason == UnavailableReason::FrameAllBlack
    }));
    assert!(set.unavailable.iter().any(|entry| {
        entry.target == "kohbor_monitor" && entry.reason == UnavailableReason::FrameAllBlack
    }));
    assert!(!run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.dota-monitor.png")
        .exists());
    assert!(!run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.kohbor-monitor.png")
        .exists());
    assert!(set
        .artifacts
        .iter()
        .any(|artifact| artifact.role == ArtifactRole::KohborView));
}

#[test]
fn timed_out_view_uses_only_an_eligible_monitor_crop_fallback() {
    let eligible_root = TempRoot::new("crop-eligible");
    let eligible_facts = HostFacts {
        player_names_displayed: Some(false),
        control: Some(ControlFacts {
            client_rect: Some(rect(2, 0, 2, 1)),
            ..ControlFacts::default()
        }),
        ..unknown_host_facts()
    };
    let eligible = service_with_facts(
        eligible_root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: true },
        eligible_facts,
    );
    assert_eq!(eligible.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&eligible, 1);
    eligible.shutdown();
    let (_, set) = run_and_set(&eligible_root.0);
    let view = set
        .artifacts
        .iter()
        .find(|artifact| artifact.role == ArtifactRole::KohborView)
        .expect("fallback view artifact");
    assert_eq!(view.method, ArtifactMethod::GdiCropOfMonitorFrame);
    assert!(!set
        .unavailable
        .iter()
        .any(|entry| entry.target == "kohbor_view"));

    let ineligible_root = TempRoot::new("crop-ineligible");
    let ineligible_facts = HostFacts {
        player_names_displayed: Some(false),
        ..unknown_host_facts()
    };
    let ineligible = service_with_facts(
        ineligible_root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: true },
        ineligible_facts,
    );
    assert_eq!(ineligible.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&ineligible, 1);
    ineligible.shutdown();
    let (_, set) = run_and_set(&ineligible_root.0);
    assert!(!set
        .artifacts
        .iter()
        .any(|artifact| artifact.role == ArtifactRole::KohborView));
    assert!(set.unavailable.iter().any(|entry| {
        entry.target == "kohbor_view" && entry.reason == UnavailableReason::ViewCaptureUnsupported
    }));
}

#[test]
fn minimized_kohbor_and_missing_dota_are_recorded_without_missing_role_files() {
    let minimized_root = TempRoot::new("minimized");
    let mut minimized_topology = split_topology();
    minimized_topology.control = ControlWindowFact::Minimized;
    let facts = HostFacts {
        player_names_displayed: Some(false),
        ..unknown_host_facts()
    };
    let minimized = service_with_facts(
        minimized_root.0.clone(),
        minimized_topology,
        good_screen(),
        FakeView { timeout: true },
        facts.clone(),
    );
    assert_eq!(minimized.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&minimized, 1);
    minimized.shutdown();
    let (run_dir, set) = run_and_set(&minimized_root.0);
    assert!(set.unavailable.iter().any(|entry| {
        entry.target == "kohbor_monitor" && entry.reason == UnavailableReason::KohborMinimized
    }));
    assert!(!set
        .artifacts
        .iter()
        .any(|artifact| artifact.role == ArtifactRole::KohborView));
    assert!(!run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.kohbor-monitor.png")
        .exists());

    let dota_root = TempRoot::new("dota-not-running");
    let mut dota_topology = split_topology();
    dota_topology.dota = DotaWindowFact::NotRunning;
    let dota = service_with_facts(
        dota_root.0.clone(),
        dota_topology,
        good_screen(),
        FakeView { timeout: false },
        facts,
    );
    assert_eq!(dota.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&dota, 1);
    dota.shutdown();
    let (run_dir, set) = run_and_set(&dota_root.0);
    assert!(set
        .unavailable
        .iter()
        .any(|entry| entry.target == "dota_monitor"
            && entry.reason == UnavailableReason::DotaNotRunning));
    assert!(!run_dir
        .join("sets")
        .join(&set.folder)
        .join("e0001.dota-monitor.png")
        .exists());
}

#[test]
fn no_capturable_role_writes_a_set_failed_line_without_a_set_folder() {
    let root = TempRoot::new("no-capture");
    let mut topology = split_topology();
    topology.dota = DotaWindowFact::NotRunning;
    topology.control = ControlWindowFact::Minimized;
    let facts = HostFacts {
        player_names_displayed: Some(false),
        ..unknown_host_facts()
    };
    let handle = service_with_facts(
        root.0.clone(),
        topology,
        good_screen(),
        FakeView { timeout: false },
        facts,
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    handle.shutdown();

    assert!(saved_set_dirs(&root.0).is_empty());
    let run = fs::read_dir(root.0.join(RUNS_DIR_NAME))
        .expect("runs")
        .flatten()
        .find(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .expect("run folder");
    assert!(matches!(
        index::verify_chain(run.path().join("index.jsonl")).expect("verify index"),
        index::ChainVerification::Verified { .. }
    ));
    let lines = fs::read_to_string(run.path().join("index.jsonl")).expect("index text");
    assert!(lines.contains("\"type\":\"set_failed\""));
    assert!(lines.contains("\"code\":\"no_capture\""));
}

#[test]
fn worst_case_run_bound_stops_before_any_monitor_copy_or_encode() {
    let root = TempRoot::new("run-bound-before-copy");
    let screen = Arc::new(good_screen());
    let mut dependencies = deps(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    dependencies.screen = screen.clone();
    let budget = BudgetConfig {
        run_byte_cap: 200_000,
        ..BudgetConfig::default()
    };
    let handle = start_with_store(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        dependencies,
        Arc::new(NullLog),
        Arc::new(FsEvidenceStore),
        budget,
    )
    .expect("start worker");
    let mut request = manual_request();
    request.worst_case_bytes = 1;
    assert_eq!(handle.submit(request), SubmitResult::Accepted);
    handle.shutdown();

    assert!(screen
        .copied
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_empty());
    assert_eq!(handle.status().sets_saved, 0);
    assert!(handle.status().run_budget_reached);
}

#[test]
fn saved_actual_bytes_above_trigger_bound_are_accounted_and_reported() {
    let root = TempRoot::new("actual-over-trigger-bound");
    let handle = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    let mut request = manual_request();
    request.worst_case_bytes = 1;
    assert_eq!(handle.submit(request), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();

    let status = handle.status();
    assert_eq!(status.sets_saved, 1);
    assert!(status.bytes_this_run > 1);
    assert_eq!(status.last_error.as_deref(), Some("bound_exceeded"));
    assert_eq!(status.internal_error_count, 1);
}

#[test]
fn total_cap_indexes_once_stops_saving_and_restart_reconciles_deleted_folder() {
    let root = TempRoot::new("total-cap-reconcile");
    let seed_folder = root.0.join(RUNS_DIR_NAME).join("legacy-seed");
    fs::create_dir_all(&seed_folder).expect("create seed folder");
    let seed_file = seed_folder.join("seed.bin");
    fs::write(&seed_file, b"synthetic cap fixture").expect("write seed file");
    let store_impl = Arc::new(SeededCapStore {
        seed_file,
        virtual_len: DEFAULT_TOTAL_CAP_BYTES.saturating_sub(300_000),
    });
    let store: Arc<dyn EvidenceStore> = store_impl.clone();
    let screen = Arc::new(good_screen());
    let clock = Arc::new(FakeClock::default());
    let mut dependencies = deps_with_clock(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
        Arc::clone(&clock),
    );
    dependencies.screen = screen.clone();
    let handle = start_with_store(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        dependencies,
        Arc::new(NullLog),
        store.clone(),
        BudgetConfig::default(),
    )
    .expect("start capped worker");
    let mut request = manual_request();
    request.worst_case_bytes = 1;
    assert_eq!(handle.submit(request.clone()), SubmitResult::Accepted);
    wait_for_cap(&handle);
    assert!(screen
        .copied
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_empty());
    assert!(
        seed_folder.exists(),
        "cap handling must not delete evidence"
    );
    clock.advance(1_000);
    assert_eq!(handle.submit(request), SubmitResult::Accepted);
    handle.shutdown();

    let mut cap_lines = 0;
    for run in fs::read_dir(root.0.join(RUNS_DIR_NAME))
        .expect("runs")
        .flatten()
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
    {
        let index_path = run.path().join("index.jsonl");
        if !index_path.is_file() {
            continue;
        }
        let text = fs::read_to_string(index_path).expect("index text");
        cap_lines += text.matches("\"type\":\"cap_reached\"").count();
    }
    assert_eq!(cap_lines, 1);
    assert!(saved_set_dirs(&root.0).is_empty());

    fs::remove_dir_all(&seed_folder).expect("test removes its synthetic seed folder");
    let restarted = service_with_store(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
        (store, Arc::new(NullLog)),
        Arc::new(FakeClock::default()),
        || {},
    );
    assert_eq!(restarted.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&restarted, 1);
    restarted.shutdown();
    assert_eq!(saved_set_dirs(&root.0).len(), 1);
}

#[test]
fn each_set_write_failure_leaves_no_half_set_and_the_next_set_succeeds() {
    for point in [
        FailurePoint::Artifact,
        FailurePoint::SetRecord,
        FailurePoint::Index,
        FailurePoint::Ledger,
        FailurePoint::Viewer,
    ] {
        let root = TempRoot::new(&format!("fault-{point:?}"));
        let clock = Arc::new(FakeClock::default());
        let store: Arc<dyn EvidenceStore> = Arc::new(FaultStore::new(point));
        let handle = service_with_store(
            root.0.clone(),
            split_topology(),
            good_screen(),
            FakeView { timeout: false },
            (store, Arc::new(NullLog)),
            Arc::clone(&clock),
            || {},
        );
        assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
        let expected_error = match point {
            FailurePoint::Artifact => "artifact_write_failed",
            FailurePoint::SetRecord => "set_record_write_failed",
            FailurePoint::Index => "index_append_failed",
            FailurePoint::Ledger => "ledger_write_failed",
            FailurePoint::Viewer => "viewer_write_failed",
        };
        wait_for_error(&handle, expected_error);
        clock.advance(1_000);
        assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
        handle.shutdown();

        let set_dirs = saved_set_dirs(&root.0);
        assert!(!set_dirs.is_empty(), "second set missing for {point:?}");
        assert_all_set_dirs_complete(&root.0);
        let run_dirs = fs::read_dir(root.0.join(RUNS_DIR_NAME))
            .expect("runs")
            .flatten()
            .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
            .map(|entry| entry.path())
            .collect::<Vec<_>>();
        let indexed_sets = run_dirs
            .iter()
            .filter_map(|run_dir| fs::read_to_string(run_dir.join("index.jsonl")).ok())
            .map(|text| text.matches("\"type\":\"set_saved\"").count())
            .sum::<usize>();
        assert!(
            indexed_sets >= 1,
            "second set was not indexed for {point:?}"
        );
        for run_dir in &run_dirs {
            assert_indexed_sets_are_complete(run_dir);
        }
        assert_no_partial_set_dirs(&root.0);
    }
}

fn assert_no_partial_set_dirs(root: &Path) {
    let runs = fs::read_dir(root.join(RUNS_DIR_NAME)).expect("runs directory");
    for run in runs.flatten() {
        let sets = run.path().join(SETS_DIR_NAME);
        let Ok(entries) = fs::read_dir(sets) else {
            continue;
        };
        for entry in entries.flatten() {
            assert!(
                !entry.file_name().to_string_lossy().ends_with(".partial"),
                "partial set remains after the failed write"
            );
        }
    }
}

fn assert_all_set_dirs_complete(root: &Path) {
    for set_dir in saved_set_dirs(root) {
        let bytes = fs::read(set_dir.join("set.json")).expect("set record exists");
        let set: SetRecord = serde_json::from_slice(&bytes).expect("parse set record");
        assert!(set.validate().is_ok());
        for artifact in set.artifacts {
            assert!(set_dir.join(artifact.file).is_file());
        }
    }
}

static PRIORITY_CALLS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn record_priority_call() {
    let name = thread::current().name().unwrap_or("unnamed").to_owned();
    PRIORITY_CALLS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(name);
}

#[test]
fn full_queue_is_nonblocking_and_priority_hook_runs_once_on_named_worker() {
    let root = TempRoot::new("queue-full");
    let gate = Arc::new(StallGate::default());
    let screen = Arc::new(FakeScreen {
        stall: Some(Arc::clone(&gate)),
        ..good_screen()
    });
    let mut dependencies = deps(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    dependencies.screen = screen;
    dependencies.set_priority = record_priority_call;
    PRIORITY_CALLS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    let handle = start(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        dependencies,
        Arc::new(NullLog),
    )
    .expect("start worker")
    .expect("enabled service");
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    gate.wait_until_started();
    for _ in 0..QUEUE {
        assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    }
    let started = Instant::now();
    assert_eq!(handle.submit(manual_request()), SubmitResult::Busy);
    assert!(started.elapsed() < Duration::from_millis(100));
    assert_eq!(handle.status().skip_counts.get("busy"), Some(&1));
    gate.release();
    shutdown_with_timeout(&handle);
    assert_eq!(handle.submit(manual_request()), SubmitResult::Stopped);

    let calls = PRIORITY_CALLS
        .get()
        .expect("priority hook was initialized")
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(
        calls,
        vec![view_capture::EVIDENCE_WORKER_THREAD_NAME.to_owned()]
    );
    let run = fs::read_dir(root.0.join(RUNS_DIR_NAME))
        .expect("runs")
        .flatten()
        .find(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .expect("run folder");
    let index_text = fs::read_to_string(run.path().join("index.jsonl")).expect("index text");
    assert_eq!(index_text.matches("\"type\":\"run_closed\"").count(), 1);
}

#[test]
fn shutdown_during_settle_cancels_the_pending_set_and_closes_run_once() {
    let root = TempRoot::new("shutdown-settle");
    let clock = Arc::new(FakeClock::default());
    let handle = service_with_store(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
        (Arc::new(FsEvidenceStore), Arc::new(NullLog)),
        Arc::clone(&clock),
        || {},
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    clock.advance(1_000);
    assert_eq!(handle.submit(phase_request()), SubmitResult::Accepted);
    thread::sleep(Duration::from_millis(30));
    shutdown_with_timeout(&handle);
    shutdown_with_timeout(&handle);
    assert_eq!(handle.status().sets_saved, 1);
    assert_eq!(handle.submit(manual_request()), SubmitResult::Stopped);
    assert_eq!(saved_set_dirs(&root.0).len(), 1);
    assert_no_partial_set_dirs(&root.0);
    let run = fs::read_dir(root.0.join(RUNS_DIR_NAME))
        .expect("runs directory")
        .flatten()
        .find(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .expect("run folder");
    let index_text = fs::read_to_string(run.path().join("index.jsonl")).expect("index text");
    assert_eq!(index_text.matches("\"type\":\"run_closed\"").count(), 1);
    assert_indexed_sets_are_complete(&run.path());
}

#[test]
fn shutdown_drains_one_two_and_maximum_queued_sets_then_closes_once() {
    // The final case has one queued set and one still-pending set. Advancing that pending set
    // fills the budget queue, so the drain bound must cover the active set plus both queue slots.
    for (queued_sets, pending_set) in [(0, false), (1, false), (1, true)] {
        let root = TempRoot::new(&format!("shutdown-queue-{queued_sets}-{pending_set}"));
        let handle = service(
            root.0.clone(),
            split_topology(),
            good_screen(),
            FakeView { timeout: false },
        );
        assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
        wait_for_sets(&handle, 1);

        let budget = budget_with_active_queue_and_optional_pending(queued_sets, pending_set);
        assert!(handle
            .sender
            .send(Message::SeedBudgetForTest(Box::new(budget)))
            .is_ok());
        shutdown_with_timeout(&handle);

        assert_eq!(handle.submit(manual_request()), SubmitResult::Stopped);
        assert_eq!(handle.status().internal_error_count, 0);
        let run_dir = run_and_set(&root.0).0;
        assert_run_closed_once(&run_dir);
        assert_indexed_sets_are_complete(&run_dir);
    }
}

#[test]
fn shutdown_while_capture_is_blocked_finishes_without_half_writes() {
    let root = TempRoot::new("shutdown-capture");
    let gate = Arc::new(StallGate::default());
    let mut dependencies = deps(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    dependencies.screen = Arc::new(FakeScreen {
        stall: Some(Arc::clone(&gate)),
        ..good_screen()
    });
    let handle = start(
        UiEvidenceConfig::default(),
        effective_enabled(true, None),
        dependencies,
        Arc::new(NullLog),
    )
    .expect("start worker")
    .expect("enabled service");
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    gate.wait_until_started();
    let shutdown = spawn_shutdown(&handle);
    let until = Instant::now() + Duration::from_secs(2);
    while handle.submit(manual_request()) != SubmitResult::Stopped && Instant::now() < until {
        thread::yield_now();
    }
    assert_eq!(handle.submit(manual_request()), SubmitResult::Stopped);
    gate.release();
    finish_shutdown(shutdown);
    shutdown_with_timeout(&handle);
    assert_eq!(handle.submit(manual_request()), SubmitResult::Stopped);
    assert_eq!(saved_set_dirs(&root.0).len(), 1);
    assert_no_partial_set_dirs(&root.0);
    let run = fs::read_dir(root.0.join(RUNS_DIR_NAME))
        .expect("runs directory")
        .flatten()
        .find(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .expect("run folder");
    let index_text = fs::read_to_string(run.path().join("index.jsonl")).expect("index text");
    assert_eq!(index_text.matches("\"type\":\"run_closed\"").count(), 1);
    assert_indexed_sets_are_complete(&run.path());
}

#[test]
fn worker_catches_capture_panics_releases_budget_and_accepts_the_next_trigger() {
    let root = TempRoot::new("worker-panic");
    let clock = Arc::new(FakeClock::default());
    let mut dependencies = deps_with_clock(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
        Arc::clone(&clock),
    );
    dependencies.screen = Arc::new(FakeScreen {
        panic_once: Some(Arc::new(AtomicBool::new(true))),
        ..good_screen()
    });
    let handle = start_with_store(
        UiEvidenceConfig::default(),
        effective_enabled(true, None),
        dependencies,
        Arc::new(NullLog),
        Arc::new(FsEvidenceStore),
        BudgetConfig::default(),
    )
    .expect("start worker");
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_error(&handle, "worker_capture_panicked");
    assert_eq!(handle.status().internal_error_count, 1);
    clock.advance(1_000);
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    assert!(handle.status().bytes_this_run > 0);
    shutdown_with_timeout(&handle);
    let run_dir = run_and_set(&root.0).0;
    assert_run_closed_once(&run_dir);
    assert_indexed_sets_are_complete(&run_dir);
}

#[test]
fn store_stops_writing_after_each_step_then_a_fresh_service_recovers() {
    for point in [
        FailurePoint::Artifact,
        FailurePoint::SetRecord,
        FailurePoint::Index,
        FailurePoint::Ledger,
        FailurePoint::Viewer,
    ] {
        let root = TempRoot::new(&format!("crash-recovery-{point:?}"));
        let crash_store: Arc<dyn EvidenceStore> = Arc::new(CrashStore::new(point));
        let first = service_with_store(
            root.0.clone(),
            split_topology(),
            good_screen(),
            FakeView { timeout: false },
            (crash_store, Arc::new(NullLog)),
            Arc::new(FakeClock::default()),
            || {},
        );
        assert_eq!(first.submit(manual_request()), SubmitResult::Accepted);
        wait_for_any_error(&first);
        first.shutdown();

        let second = service_with_store(
            root.0.clone(),
            split_topology(),
            good_screen(),
            FakeView { timeout: false },
            (Arc::new(FsEvidenceStore), Arc::new(NullLog)),
            Arc::new(FakeClock::default()),
            || {},
        );
        assert_eq!(second.submit(manual_request()), SubmitResult::Accepted);
        wait_for_sets(&second, 1);
        second.shutdown();
        assert_all_set_dirs_complete(&root.0);
        let mut verified_saved_set = false;
        for run in fs::read_dir(root.0.join(RUNS_DIR_NAME))
            .expect("runs directory")
            .flatten()
            .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        {
            let run_dir = run.path();
            match index::verify_chain(run_dir.join("index.jsonl")).expect("verify chain") {
                index::ChainVerification::Verified { .. }
                | index::ChainVerification::TruncatedLastLine { .. } => {}
                other => panic!("unexpected crash-tail chain result: {other:?}"),
            }
            assert_indexed_sets_are_complete(&run_dir);
            let index_text = fs::read_to_string(run_dir.join("index.jsonl")).expect("index text");
            verified_saved_set |= index_text.contains("\"type\":\"set_saved\"");
        }
        assert!(
            verified_saved_set,
            "restarted service did not save a set for {point:?}"
        );
    }
}

#[test]
fn write_errors_are_reduced_to_safe_codes_in_status_and_logs() {
    let root = TempRoot::new("privacy-error");
    let log = Arc::new(RecordingLog::default());
    let store: Arc<dyn EvidenceStore> = Arc::new(FaultStore::new(FailurePoint::Artifact));
    let handle = service_with_store(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
        (store, log.clone()),
        Arc::new(FakeClock::default()),
        || {},
    );
    assert_eq!(handle.submit(manual_request()), SubmitResult::Accepted);
    handle.shutdown();

    let status = serde_json::to_string(&handle.status()).expect("status JSON");
    let logs = log
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .join("\n");
    assert_eq!(
        handle.status().last_error.as_deref(),
        Some("artifact_write_failed")
    );
    assert!(!status.contains("SENTINEL_PLAYER_WINDOW_TITLE"));
    assert!(!logs.contains("SENTINEL_PLAYER_WINDOW_TITLE"));
}

#[test]
fn privacy_sentinels_stay_out_of_logs_status_titles_and_non_schema_fields() {
    let root = TempRoot::new("privacy-full-sentinels");
    let log = Arc::new(RecordingLog::default());
    let mut dependencies = deps(
        root.0.clone(),
        split_topology(),
        FakeScreen {
            pixel_sentinel: Some([0xA3, 0x5C, 0xE7, 0xFF]),
            ..good_screen()
        },
        FakeView { timeout: false },
    );
    dependencies.build.app_version = "SENTINEL_BUILD_VERSION".to_owned();
    dependencies.build.source_revision_full = Some("SENTINEL_BUILD_REVISION".to_owned());
    dependencies.build.build_date = Some("SENTINEL_BUILD_DATE".to_owned());
    dependencies.build.machine_tag = Some("d00dfeed".to_owned());
    dependencies.build.os_build = Some("SENTINEL_OS_BUILD".to_owned());
    dependencies.build.environment.kohbor_lab = Nullable::some("SENTINEL_LAB_SWITCH".to_owned());
    dependencies.build.environment.kohbor_lab_debug_clips =
        Nullable::some("SENTINEL_DEBUG_CLIPS_SWITCH".to_owned());
    dependencies.build.environment.kohbor_lab_ui_evidence =
        Nullable::some("SENTINEL_UI_EVIDENCE_SWITCH".to_owned());
    dependencies.build.environment.kohbor_demo = Nullable::some("SENTINEL_DEMO_SWITCH".to_owned());
    dependencies.build.environment.kohbor_capture =
        Nullable::some("SENTINEL_CAPTURE_SWITCH".to_owned());
    dependencies
        .build
        .environment
        .kohbor_hide_overlays_from_capture = Nullable::some("SENTINEL_OVERLAY_SWITCH".to_owned());

    let mut facts = HostFacts {
        player_names_displayed: Some(false),
        ..unknown_host_facts()
    };
    facts.gsi = Some(model::HostGsiRecord {
        intake_state: Nullable::some("SENTINEL_HOST_GSI_STATE".to_owned()),
        last_admitted_age_ms: Nullable::none(),
        ownership: model::GsiOwnership::Unknown,
    });
    facts.capture = Some(model::HostCaptureRecord {
        phase: Nullable::some("SENTINEL_HOST_CAPTURE_PHASE".to_owned()),
        paused: Nullable::none(),
        phase_reason: Nullable::some("SENTINEL_HOST_CAPTURE_REASON".to_owned()),
    });
    let mut renderer = super::helpers::never_renderer_state();
    // TopologySource input types only carry rectangles and typed visibility states. They have no
    // window title/class or monitor device-name fields, so those strings cannot enter this worker.
    // The sentinels below cover the actual free-text fields supplied by the host and renderer.
    renderer.source = "SENTINEL_RENDERER_SOURCE".to_owned();
    renderer.report_seq = Nullable::some(41);
    renderer.page = Nullable::some(model::RendererPage::Overview);
    dependencies.host_facts = Arc::new(FakeHost {
        facts,
        report: RendererReport {
            age_ms: Some(1),
            record: Some(renderer),
        },
    });

    let store: Arc<dyn EvidenceStore> = Arc::new(FaultStore::new(FailurePoint::Ledger));
    let handle = start_with_store(
        UiEvidenceConfig::default(),
        effective_enabled(true, None),
        dependencies,
        log.clone(),
        store,
        BudgetConfig::default(),
    )
    .expect("start privacy worker");
    let mut request = manual_request();
    request.trigger.detail.insert(
        "window_title".to_owned(),
        Value::String("SENTINEL_TRIGGER_WINDOW_TITLE".to_owned()),
    );
    request.trigger.detail.insert(
        "player".to_owned(),
        Value::String("SENTINEL_TRIGGER_PLAYER_NAME".to_owned()),
    );
    assert_eq!(handle.submit(request), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();

    let status = handle.status();
    let status_json = serde_json::to_string(&status).expect("status JSON");
    let logs = log
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .join("\n");
    assert_eq!(status.last_error.as_deref(), Some("ledger_write_failed"));
    for sentinel in [
        "SENTINEL_BUILD_VERSION",
        "SENTINEL_BUILD_REVISION",
        "SENTINEL_BUILD_DATE",
        "d00dfeed",
        "SENTINEL_OS_BUILD",
        "SENTINEL_LAB_SWITCH",
        "SENTINEL_DEBUG_CLIPS_SWITCH",
        "SENTINEL_UI_EVIDENCE_SWITCH",
        "SENTINEL_DEMO_SWITCH",
        "SENTINEL_CAPTURE_SWITCH",
        "SENTINEL_OVERLAY_SWITCH",
        "SENTINEL_HOST_GSI_STATE",
        "SENTINEL_HOST_CAPTURE_PHASE",
        "SENTINEL_HOST_CAPTURE_REASON",
        "SENTINEL_RENDERER_SOURCE",
        "SENTINEL_DOTA_WINDOW_TITLE",
        "SENTINEL_MONITOR_DEVICE_NAME",
        "SENTINEL_PLAYER_NAME",
        "SENTINEL_TRIGGER_WINDOW_TITLE",
        "SENTINEL_TRIGGER_PLAYER_NAME",
        "SENTINEL_PLAYER_WINDOW_TITLE",
        "fake-home",
        "A35CE7",
        "163,92,231",
    ] {
        assert!(!status_json.contains(sentinel), "status leaked {sentinel}");
        assert!(!logs.contains(sentinel), "logs leaked {sentinel}");
        assert!(!status
            .last_error
            .as_deref()
            .unwrap_or_default()
            .contains(sentinel));
    }

    let mut files = Vec::new();
    collect_files(&root.0, &mut files);
    let mut run_text = String::new();
    let mut set_text = String::new();
    let mut saw_png = false;
    let run_schema_sentinels = [
        "SENTINEL_BUILD_VERSION",
        "SENTINEL_BUILD_REVISION",
        "SENTINEL_BUILD_DATE",
        "d00dfeed",
        "SENTINEL_OS_BUILD",
        "SENTINEL_LAB_SWITCH",
        "SENTINEL_DEBUG_CLIPS_SWITCH",
        "SENTINEL_UI_EVIDENCE_SWITCH",
        "SENTINEL_DEMO_SWITCH",
        "SENTINEL_CAPTURE_SWITCH",
        "SENTINEL_OVERLAY_SWITCH",
    ];
    let set_schema_sentinels = [
        "SENTINEL_HOST_GSI_STATE",
        "SENTINEL_HOST_CAPTURE_PHASE",
        "SENTINEL_HOST_CAPTURE_REASON",
    ];
    let all_sentinels = [
        "SENTINEL_BUILD_VERSION",
        "SENTINEL_BUILD_REVISION",
        "SENTINEL_BUILD_DATE",
        "d00dfeed",
        "SENTINEL_OS_BUILD",
        "SENTINEL_LAB_SWITCH",
        "SENTINEL_DEBUG_CLIPS_SWITCH",
        "SENTINEL_UI_EVIDENCE_SWITCH",
        "SENTINEL_DEMO_SWITCH",
        "SENTINEL_CAPTURE_SWITCH",
        "SENTINEL_OVERLAY_SWITCH",
        "SENTINEL_HOST_GSI_STATE",
        "SENTINEL_HOST_CAPTURE_PHASE",
        "SENTINEL_HOST_CAPTURE_REASON",
        "SENTINEL_RENDERER_SOURCE",
        "SENTINEL_DOTA_WINDOW_TITLE",
        "SENTINEL_MONITOR_DEVICE_NAME",
        "SENTINEL_PLAYER_NAME",
        "SENTINEL_TRIGGER_WINDOW_TITLE",
        "SENTINEL_TRIGGER_PLAYER_NAME",
        "SENTINEL_PLAYER_WINDOW_TITLE",
        "fake-home",
        "A35CE7",
        "163,92,231",
    ];
    for path in files {
        let bytes = fs::read(&path).expect("read test-owned output");
        if path.extension().and_then(|extension| extension.to_str()) == Some("png") {
            saw_png = true;
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let file_name = path.file_name().and_then(|name| name.to_str());
        for sentinel in all_sentinels {
            let schema_allows = match file_name {
                Some("run.json") => run_schema_sentinels.contains(&sentinel),
                Some("set.json") => set_schema_sentinels.contains(&sentinel),
                _ => false,
            };
            assert!(
                schema_allows || !text.contains(sentinel),
                "{} leaked non-schema sentinel {sentinel}",
                path.display()
            );
        }
        if file_name == Some("run.json") {
            run_text.push_str(&text);
        } else if file_name == Some("set.json") {
            set_text.push_str(&text);
        }
    }
    // Schema-owned sentinels are persisted in run.json build/machine and stored environment
    // fields, and in set.json host.gsi.intake_state plus host.capture.phase/phase_reason. The
    // UI-evidence switch comes from the effective launch value, not the fake build field; the
    // viewer drops raw switch text and every other output keeps these values out.
    for sentinel in [
        "SENTINEL_BUILD_VERSION",
        "SENTINEL_BUILD_REVISION",
        "SENTINEL_BUILD_DATE",
        "d00dfeed",
        "SENTINEL_OS_BUILD",
        "SENTINEL_LAB_SWITCH",
        "SENTINEL_DEBUG_CLIPS_SWITCH",
        "SENTINEL_DEMO_SWITCH",
        "SENTINEL_CAPTURE_SWITCH",
        "SENTINEL_OVERLAY_SWITCH",
    ] {
        assert!(
            run_text.contains(sentinel),
            "run schema field missing {sentinel}"
        );
    }
    // The UI-evidence switch recorded in run.json comes from the effective launch value, never
    // from free text supplied by the build info.
    assert!(
        !run_text.contains("SENTINEL_UI_EVIDENCE_SWITCH"),
        "run file leaked SENTINEL_UI_EVIDENCE_SWITCH"
    );
    for sentinel in [
        "SENTINEL_HOST_GSI_STATE",
        "SENTINEL_HOST_CAPTURE_PHASE",
        "SENTINEL_HOST_CAPTURE_REASON",
    ] {
        assert!(
            set_text.contains(sentinel),
            "set schema field missing {sentinel}"
        );
        assert!(!run_text.contains(sentinel), "run file leaked {sentinel}");
    }
    for sentinel in [
        "SENTINEL_BUILD_VERSION",
        "SENTINEL_BUILD_REVISION",
        "SENTINEL_BUILD_DATE",
        "d00dfeed",
        "SENTINEL_OS_BUILD",
        "SENTINEL_LAB_SWITCH",
        "SENTINEL_DEBUG_CLIPS_SWITCH",
        "SENTINEL_UI_EVIDENCE_SWITCH",
        "SENTINEL_DEMO_SWITCH",
        "SENTINEL_CAPTURE_SWITCH",
        "SENTINEL_OVERLAY_SWITCH",
    ] {
        assert!(!set_text.contains(sentinel), "set file leaked {sentinel}");
    }
    assert!(
        saw_png,
        "synthetic pixel sentinel must be stored only in PNG artifacts"
    );
}

fn collect_files(root: &Path, output: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            collect_files(&path, output);
        } else if entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            output.push(path);
        }
    }
}

#[test]
fn no_service_is_a_nonblocking_noop() {
    let _global_guard = super::GLOBAL_SLOT_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(submit(manual_request()), SubmitResult::NoService);
}

#[test]
fn replaceable_service_slot_installs_replaces_and_uninstalls_without_losing_the_handle() {
    let first_root = TempRoot::new("slot-first");
    let second_root = TempRoot::new("slot-second");
    let slot = ServiceSlot::new();
    let first = service(
        first_root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    let second = service(
        second_root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );

    assert_eq!(slot.try_submit(phase_request()), SubmitResult::NoService);
    assert_eq!(slot.try_submit_manual(), SubmitResult::NoService);
    assert!(slot.install(first).is_none());
    let replaced = slot.install(second).expect("previous handle is returned");
    assert!(slot.get().is_some());
    replaced.shutdown();

    assert_eq!(slot.try_submit_manual(), SubmitResult::Accepted);
    let active = slot.get().expect("replacement remains installed");
    wait_for_sets(&active, 1);
    let removed = slot.uninstall().expect("installed handle is returned");
    assert_eq!(slot.try_submit(phase_request()), SubmitResult::NoService);
    removed.shutdown();
    removed.shutdown();
    assert_run_closed_once(&run_and_set(&second_root.0).0);
    assert!(!slot.installed.load(Ordering::Acquire));
}

#[test]
fn same_root_replacement_joins_and_closes_old_run_before_new_run_writes() {
    let root = TempRoot::new("slot-same-root-replacement");
    let slot = ServiceSlot::new();
    let first = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert!(slot.install(first).is_none());
    assert_eq!(slot.try_submit_manual(), SubmitResult::Accepted);
    let first_handle = slot.get().expect("first service is installed");
    wait_for_sets(&first_handle, 1);
    let first_run_id = first_handle.status().run_id.expect("first run id");
    let first_run_path = root.0.join(RUNS_DIR_NAME).join(&first_run_id);

    let old = slot.uninstall().expect("uninstall the first service");
    assert!(old.shutdown_timeout(Duration::from_secs(3)));
    assert!(old.control.join.lock().expect("join slot").is_none());
    assert_run_closed_once(&first_run_path);
    let first_index = fs::read_to_string(first_run_path.join("index.jsonl"))
        .expect("first run index after joined shutdown");
    assert_eq!(first_index.matches("\"type\":\"run_closed\"").count(), 1);

    // The new worker is not constructed until the old worker has joined and its close record was
    // verified above, so the replacement cannot write to this root concurrently with run A.
    let second = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert!(slot.install(second).is_none());
    assert_eq!(slot.try_submit_manual(), SubmitResult::Accepted);
    let second_handle = slot.get().expect("replacement service is installed");
    wait_for_sets(&second_handle, 1);
    let second_run_id = second_handle.status().run_id.expect("second run id");
    assert_ne!(second_run_id, first_run_id);
    let second_run_path = root.0.join(RUNS_DIR_NAME).join(second_run_id);
    let second_index = fs::read_to_string(second_run_path.join("index.jsonl"))
        .expect("second worker wrote its first index");
    assert!(second_index.lines().next().is_some());
    let active = slot.uninstall().expect("uninstall replacement");
    assert!(active.shutdown_timeout(Duration::from_secs(3)));
    assert_run_closed_once(&second_run_path);
}

#[test]
fn manual_button_returns_spacing_without_waiting_for_worker_budget_processing() {
    let root = TempRoot::new("manual-spacing");
    let handle = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );

    assert_eq!(handle.submit_manual_now(), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    assert_eq!(handle.submit_manual_now(), SubmitResult::Spacing);
    assert_eq!(handle.status().skip_counts.get("spacing"), Some(&1));
    handle.shutdown();
    assert_run_closed_once(&run_and_set(&root.0).0);
}

#[test]
fn disabled_service_slot_submission_uses_the_atomic_fast_path() {
    let slot = ServiceSlot::new();
    let _held = slot.handle.write().expect("lock the empty slot");

    // A lock-taking off path would deadlock here; disabled submissions must return before trying
    // to acquire the slot lock.
    assert_eq!(slot.try_submit(phase_request()), SubmitResult::NoService);
}

#[test]
fn deleting_one_run_rebuilds_the_ledger_and_viewer_without_touching_siblings() {
    let temp = TempRoot::new("delete-run");
    let lab = temp.0.join("lab");
    fs::create_dir(&lab).expect("create fixed lab parent");
    let root = lab.join("ui-evidence");
    let handle = service(
        root.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(handle.submit_manual_now(), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    handle.shutdown();
    let run_dir = run_and_set(&root).0;
    let run_id = run_dir
        .file_name()
        .and_then(|name| name.to_str())
        .expect("validated run folder name")
        .to_owned();
    let runs = root.join(RUNS_DIR_NAME);
    let sibling = runs.join("keep.bin");
    fs::write(&sibling, b"keep this sibling").expect("write sibling marker");
    let expected_bytes = fs::metadata(&sibling).expect("marker metadata").len();

    let removed = delete_run(&root, &run_id).expect("delete selected run");

    assert_eq!(removed.sets, 1);
    assert!(removed.bytes > 0);
    assert!(removed.viewer_rebuilt);
    assert!(!run_dir.exists());
    assert_eq!(
        fs::read(&sibling).expect("sibling remains"),
        b"keep this sibling"
    );
    let ledger: LedgerRecord =
        serde_json::from_slice(&fs::read(root.join(LEDGER_FILE_NAME)).expect("rebuilt ledger"))
            .expect("parse rebuilt ledger");
    assert_eq!(ledger.total_bytes, expected_bytes);
    assert!(worker::viewer_is_ready(&root));
}

#[test]
fn viewer_rebuild_failure_after_delete_keeps_stale_file_but_marks_it_unopenable() {
    let temp = TempRoot::new("delete-viewer-rebuild-failure");
    let lab = temp.0.join("lab");
    fs::create_dir(&lab).expect("create fixed lab parent");
    let root = lab.join("ui-evidence");
    let first = service(
        root.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(first.submit_manual_now(), SubmitResult::Accepted);
    wait_for_sets(&first, 1);
    first.shutdown();
    let run_path = run_and_set(&root).0;
    let run_id = run_path
        .file_name()
        .and_then(|name| name.to_str())
        .expect("run folder name")
        .to_owned();
    let viewer_path = root.join(VIEWER_FILE_NAME);
    let stale_viewer = fs::read(&viewer_path).expect("viewer produced before delete");
    let store = Arc::new(FaultStore::new(FailurePoint::Viewer));
    let second = service_with_store(
        root.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
        (store.clone(), Arc::new(NullLog)),
        Arc::new(FakeClock::default()),
        || {},
    );
    store.fail_once.store(true, Ordering::Release);

    let removed = second
        .delete_run_now(RunId::parse(&run_id).expect("run id grammar"))
        .expect("delete stays successful when only viewer rebuilding fails");
    assert_eq!(removed.sets, 1);
    assert!(removed.bytes > 0);
    assert!(!removed.viewer_rebuilt);
    assert!(!run_path.exists());
    assert_eq!(
        fs::read(&viewer_path).expect("stale viewer is left in place"),
        stale_viewer
    );
    let status = second.status();
    assert!(status.viewer_stale);
    assert_eq!(
        status.last_error.as_deref(),
        Some("UI_EVIDENCE_VIEWER_REBUILD_FAILED")
    );
    assert!(!viewer_is_ready_with_stale(&root, status.viewer_stale));
    second.shutdown();
}

#[test]
fn disabling_during_a_pending_set_saves_off_then_joins_once_released() {
    let temp = TempRoot::new("disable-pending-set-worker");
    let lab = temp.0.join("lab");
    fs::create_dir(&lab).expect("create fixed lab parent");
    let root = lab.join("ui-evidence");
    let config_path = config::config_path(&root);
    let enabled = UiEvidenceConfig {
        enabled: true,
        ..UiEvidenceConfig::default()
    };
    config::save(&config_path, &enabled).expect("save enabled state");
    let previous = config::load(&config_path);
    let previous_bytes = config::read_saved_bytes(&config_path).expect("snapshot config bytes");
    let stall = Arc::new(StallGate::default());
    let screen = FakeScreen {
        fail_copy: false,
        fail_x: None,
        black: false,
        exclusive: false,
        stall: Some(Arc::clone(&stall)),
        panic_once: None,
        pixel_sentinel: None,
        copied: Mutex::new(Vec::new()),
    };
    let handle = service(
        root.clone(),
        split_topology(),
        screen,
        FakeView { timeout: false },
    );
    assert_eq!(handle.submit_manual_now(), SubmitResult::Accepted);
    stall.wait_until_started();
    let disabled = UiEvidenceConfig::default();

    assert_eq!(
        crate::lab::ui_evidence::host::apply_saved_config(
            &config_path,
            &previous,
            previous_bytes.as_deref(),
            &disabled,
            false,
            true,
            true,
            || {
                if handle.shutdown_timeout(Duration::from_millis(10)) {
                    Ok(())
                } else {
                    Err("UI_EVIDENCE_STOP_TIMEOUT")
                }
            },
            |_| panic!("disable during pending capture must not start a service"),
        ),
        Err("UI_EVIDENCE_STOP_TIMEOUT")
    );
    assert!(!config::load(&config_path).config.enabled);
    assert!(!handle
        .control
        .join
        .lock()
        .expect("worker join slot")
        .as_ref()
        .is_some_and(|join| join.is_finished()));

    stall.release();
    assert!(handle.shutdown_timeout(Duration::from_secs(3)));
    let run_path = run_and_set(&root).0;
    assert_run_closed_once(&run_path);
}

#[test]
fn service_worker_refuses_to_delete_its_current_run() {
    let temp = TempRoot::new("delete-active-worker");
    let lab = temp.0.join("lab");
    fs::create_dir(&lab).expect("create fixed lab parent");
    let root = lab.join("ui-evidence");
    let handle = service(
        root.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    assert_eq!(handle.submit_manual_now(), SubmitResult::Accepted);
    wait_for_sets(&handle, 1);
    let run_id = handle.status().run_id.expect("active run id");
    let run_id_value = RunId::parse(&run_id).expect("worker run id is valid");

    assert_eq!(
        handle.delete_run_now(run_id_value),
        Err("UI_EVIDENCE_RUN_ACTIVE")
    );
    assert!(root.join(RUNS_DIR_NAME).join(&run_id).is_dir());
    handle.shutdown();
    assert_run_closed_once(&root.join(RUNS_DIR_NAME).join(&run_id));
}

#[test]
fn deleting_unknown_malformed_and_path_like_run_ids_is_refused_without_mutation() {
    let temp = TempRoot::new("delete-invalid-id");
    let lab = temp.0.join("lab");
    fs::create_dir(&lab).expect("create fixed lab parent");
    let root = lab.join("ui-evidence");
    ensure_evidence_root(&root, true).expect("create evidence root");
    let before = fs::read_dir(&root).expect("root before").count();

    assert_eq!(
        delete_run(&root, "not-a-run-id"),
        Err("UI_EVIDENCE_RUN_ID_INVALID")
    );
    assert_eq!(
        delete_run(&root, "20261222T000000Z-uie-nosha-00000\\child"),
        Err("UI_EVIDENCE_RUN_ID_INVALID")
    );
    assert_eq!(
        delete_run(&root, "20261222T000000Z-uie-nosha-00000"),
        Err("UI_EVIDENCE_RUN_NOT_FOUND")
    );
    assert_eq!(fs::read_dir(&root).expect("root after").count(), before);
}

#[cfg(windows)]
#[test]
fn run_junction_is_refused_and_its_target_is_left_untouched() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let temp = TempRoot::new("delete-run-junction");
    let lab = temp.0.join("lab");
    let root = lab.join("ui-evidence");
    let runs = root.join(RUNS_DIR_NAME);
    let target = temp.0.join("target");
    fs::create_dir(&lab).expect("create fixed lab parent");
    fs::create_dir(&root).expect("create evidence root");
    fs::create_dir(&runs).expect("create runs directory");
    fs::create_dir(&target).expect("create junction target");
    fs::write(target.join("keep.bin"), b"keep target").expect("write target marker");
    let run_id = "20261222T000000Z-uie-nosha-00000";
    let link = runs.join(run_id);
    let _junction = OwnedJunction(link.clone());
    let command = format!(
        "/C mklink /J \"{}\" \"{}\"",
        link.display(),
        target.display()
    );
    let output = Command::new("cmd.exe")
        .raw_arg(command)
        .output()
        .expect("run test-owned junction command");
    assert!(output.status.success(), "mklink /J failed");

    assert_eq!(delete_run(&root, run_id), Err("UI_EVIDENCE_PATH_UNSAFE"));
    assert_eq!(
        fs::read(target.join("keep.bin")).expect("target marker"),
        b"keep target"
    );
}

#[test]
fn ignored_environment_enable_is_reported_without_changing_saved_source() {
    let root = TempRoot::new("ignored-environment-enable");
    let handle = start(
        UiEvidenceConfig::default(),
        effective_enabled(true, Some("1")),
        deps(
            root.0.clone(),
            split_topology(),
            good_screen(),
            FakeView { timeout: false },
        ),
        Arc::new(NullLog),
    )
    .expect("start worker")
    .expect("saved switch enabled service");

    let status = handle.status();
    assert!(status.enabled);
    assert_eq!(status.source, "saved_setting");
    assert_eq!(
        status.environment_notice.as_deref(),
        Some("KOHBOR_LAB_UI_EVIDENCE=1 does not enable capture; use the Lab switch")
    );
    handle.shutdown();
}

#[test]
fn interval_trigger_is_counted_as_disabled_and_never_captures() {
    let root = TempRoot::new("interval-is-not-scheduled");
    let handle = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    let mut request = manual_request();
    request.trigger.kind = TriggerKind::Interval;
    request.trigger.source = TriggerSource::Timer;
    request.trigger.detail.clear();
    assert_eq!(handle.submit(request), SubmitResult::Accepted);
    handle.shutdown();
    assert_eq!(handle.status().sets_saved, 0);
    assert_eq!(handle.status().skip_counts.get("disabled"), Some(&1));
    assert!(!root.0.join(RUNS_DIR_NAME).exists());
}

#[test]
fn watcher_detail_maps_pass_the_existing_safe_detail_rules_without_changes() {
    let mut requests = Vec::new();
    let enabled = BTreeSet::from([
        TriggerKind::WindowSettled,
        TriggerKind::TopologyChanged,
        TriggerKind::StateDisagreement,
        TriggerKind::RendererSilent,
    ]);

    let mut window_watchers = Watchers::new(0);
    let window_facts = WatcherFacts {
        control_outer: Some(rect(-40, 12, 816, 600)),
        control_monitor_index: Some(0),
        control_visible: Some(true),
        ..WatcherFacts::default()
    };
    window_watchers.tick(0, &window_facts, &enabled);
    let settled = WatcherFacts {
        control_outer: Some(rect(-40, 12, 832, 600)),
        ..window_facts.clone()
    };
    window_watchers.tick(1, &settled, &enabled);
    requests.extend(window_watchers.tick(801, &settled, &enabled));

    let mut topology_watchers = Watchers::new(0);
    topology_watchers.tick(
        0,
        &WatcherFacts {
            topology_class: Some(TopologyClass::SingleMonitorShared.as_str().to_owned()),
            topology_signature: Some("signature-a".to_owned()),
            ..WatcherFacts::default()
        },
        &enabled,
    );
    requests.extend(topology_watchers.tick(
        1,
        &WatcherFacts {
            topology_class: Some(TopologyClass::TwoMonitorSplit.as_str().to_owned()),
            topology_signature: Some("signature-b".to_owned()),
            ..WatcherFacts::default()
        },
        &enabled,
    ));

    let mut disagreement_watchers = Watchers::new(0);
    let disagreement = WatcherFacts {
        host_phase: Some(HostPhase::Live),
        renderer_report_ever: true,
        renderer: Some((0, test_renderer_state(1, Some(SeenPhase::Draft), None))),
        ..WatcherFacts::default()
    };
    disagreement_watchers.tick(0, &disagreement, &enabled);
    requests.extend(disagreement_watchers.tick(2_001, &disagreement, &enabled));

    let mut silent_watchers = Watchers::new(0);
    let visible = WatcherFacts {
        control_visible: Some(true),
        ..WatcherFacts::default()
    };
    silent_watchers.tick(0, &visible, &enabled);
    requests.extend(silent_watchers.tick(10_000, &visible, &enabled));

    assert_eq!(requests.len(), 4);
    for request in requests {
        assert_eq!(
            super::helpers::sanitize_detail(request.trigger.kind, request.trigger.detail.clone(),),
            request.trigger.detail,
            "watcher detail must already satisfy the saved-set allowlist",
        );
    }
}

#[test]
fn watcher_topology_and_renderer_silence_requests_are_saved_by_the_real_worker() {
    let root = TempRoot::new("watcher-end-to-end");
    let clock = Arc::new(FakeClock::default());
    let handle = start(
        UiEvidenceConfig::default(),
        Effective {
            enabled: true,
            source: EffectiveSource::SavedSetting,
            env_value: None,
            env_ignored: false,
        },
        deps_with_clock(
            root.0.clone(),
            split_topology(),
            good_screen(),
            FakeView { timeout: false },
            Arc::clone(&clock),
        ),
        Arc::new(NullLog),
    )
    .expect("start worker")
    .expect("enabled service");
    let enabled = BTreeSet::from([TriggerKind::TopologyChanged, TriggerKind::RendererSilent]);
    let mut watchers = Watchers::new(0);
    let initial = WatcherFacts {
        control_visible: Some(true),
        topology_class: Some(TopologyClass::SingleMonitorShared.as_str().to_owned()),
        topology_signature: Some("single-signature".to_owned()),
        ..WatcherFacts::default()
    };
    watchers.tick(0, &initial, &enabled);
    let changed = WatcherFacts {
        topology_class: Some(TopologyClass::TwoMonitorSplit.as_str().to_owned()),
        topology_signature: Some("split-signature".to_owned()),
        ..initial.clone()
    };
    clock.advance(200);
    let topology = watchers.tick(200, &changed, &enabled);
    assert_eq!(topology.len(), 1);
    assert_eq!(topology[0].trigger.kind, TriggerKind::TopologyChanged);
    assert_eq!(
        handle.submit(topology.into_iter().next().expect("topology request")),
        SubmitResult::Accepted
    );
    // Give the worker time to record the pending set at the current fake time, then let the 2000 ms settle pass.
    thread::sleep(Duration::from_millis(150));
    clock.advance(2_100);
    wait_for_sets(&handle, 1);

    clock.advance(7_700);
    let silent = watchers.tick(10_000, &changed, &enabled);
    assert_eq!(silent.len(), 1);
    assert_eq!(silent[0].trigger.kind, TriggerKind::RendererSilent);
    assert_eq!(
        handle.submit(silent.into_iter().next().expect("silence request")),
        SubmitResult::Accepted
    );
    wait_for_sets(&handle, 2);
    handle.shutdown();

    let mut records = saved_set_dirs(&root.0)
        .into_iter()
        .map(|directory| {
            serde_json::from_slice::<SetRecord>(
                &fs::read(directory.join("set.json")).expect("saved set record"),
            )
            .expect("parse saved set")
        })
        .collect::<Vec<_>>();
    records.sort_by_key(|record| record.seq);
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].triggers[0].kind, TriggerKind::TopologyChanged);
    assert_eq!(
        records[0].triggers[0].detail["from"],
        "single_monitor_shared"
    );
    assert_eq!(records[0].triggers[0].detail["to"], "two_monitor_split");
    assert_eq!(records[1].triggers[0].kind, TriggerKind::RendererSilent);
    assert_eq!(records[1].triggers[0].detail["seconds"], 10);
}

#[test]
fn observer_panic_is_contained_and_reported_in_service_status() {
    let _test_guard = observer::TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = TempRoot::new("observer-panic");
    let handle = service(
        root.0.clone(),
        split_topology(),
        good_screen(),
        FakeView { timeout: false },
    );
    let source = Arc::new(TestWatcherFacts {
        facts: WatcherFacts::default(),
        reads: AtomicUsize::new(0),
        panic_once: AtomicBool::new(true),
    });
    let observer_handle = observer::start_fake_for_test(
        source,
        BTreeSet::new(),
        handle.started_mono_ms(),
        Arc::new(crate::lab::ui_evidence::view_capture::monotonic_ms),
        Arc::new(super::submit),
        handle.observer_failure_sink(),
        Duration::from_secs(3),
    )
    .expect("start observer");
    assert!(handle.attach_observer(observer_handle).is_ok());
    let deadline = Instant::now() + Duration::from_secs(2);
    while handle.status().observer_error.is_none() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        handle.status().observer_error.as_deref(),
        Some("UI_EVIDENCE_OBSERVER_FAILED")
    );
    assert!(handle.shutdown_timeout(Duration::from_secs(1)));
}

#[test]
fn observer_is_joined_on_service_stop_and_uninstall_before_each_replacement() {
    let _global_guard = super::GLOBAL_SLOT_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _observer_guard = observer::TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(previous) = super::uninstall() {
        previous.shutdown();
    }

    for cycle in 0..2 {
        let root = TempRoot::new(&format!("observer-replace-{cycle}"));
        let handle = service(
            root.0.clone(),
            split_topology(),
            good_screen(),
            FakeView { timeout: false },
        );
        assert!(super::install_if_empty(handle.clone()).is_ok());
        let source = Arc::new(TestWatcherFacts {
            facts: WatcherFacts {
                control_visible: Some(true),
                ..WatcherFacts::default()
            },
            reads: AtomicUsize::new(0),
            panic_once: AtomicBool::new(false),
        });
        let now = Arc::new(AtomicU64::new(0));
        let observer_handle = observer::start_fake_for_test(
            source.clone(),
            BTreeSet::from([TriggerKind::RendererSilent]),
            0,
            Arc::new({
                let now = Arc::clone(&now);
                move || now.load(Ordering::Acquire)
            }),
            Arc::new(super::submit),
            handle.observer_failure_sink(),
            Duration::from_secs(3),
        )
        .expect("start observer");
        assert!(handle.attach_observer(observer_handle).is_ok());
        let deadline = Instant::now() + Duration::from_secs(2);
        while source.reads.load(Ordering::Acquire) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert!(source.reads.load(Ordering::Acquire) > 0);
        assert_eq!(observer::ACTIVE_OBSERVERS.load(Ordering::Acquire), 1);

        if cycle == 0 {
            let removed = super::uninstall().expect("uninstall service");
            assert_eq!(observer::ACTIVE_OBSERVERS.load(Ordering::Acquire), 0);
            let reads_after_stop = source.reads.load(Ordering::Acquire);
            now.store(10_000, Ordering::Release);
            thread::sleep(Duration::from_millis(20));
            assert_eq!(source.reads.load(Ordering::Acquire), reads_after_stop);
            assert_eq!(removed.status().sets_saved, 0);
            assert!(removed.shutdown_timeout(Duration::from_secs(1)));
        } else {
            assert!(handle.shutdown_timeout(Duration::from_secs(1)));
            assert_eq!(observer::ACTIVE_OBSERVERS.load(Ordering::Acquire), 0);
            let removed = super::uninstall().expect("uninstall stopped service");
            assert!(removed.shutdown_timeout(Duration::from_secs(1)));
        }
        assert!(!super::is_installed());
        assert_eq!(observer::ACTIVE_OBSERVERS.load(Ordering::Acquire), 0);
    }
}

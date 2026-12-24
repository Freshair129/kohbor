//! Local evidence for hangs and native crashes (docs/design/HANG-CRASH-EVIDENCE.md). Nothing here
//! leaves the computer, and no process memory is written: only stage names, exception codes and
//! code addresses as `module+offset`.

pub(crate) mod native;
pub(crate) mod watchdog;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use watchdog::{Report, Watch};

const STATE_FILE: &str = "run-state.txt";
pub(crate) const CRASH_FILE: &str = "crash-last.txt";

macro_rules! stages {
    ($($variant:ident => $text:literal,)*) => {
        /// The last startup step that finished; the order is the order of startup.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum Stage { $($variant,)* }
        const STAGES: &[(Stage, &str)] = &[$((Stage::$variant, $text),)*];
    };
}

stages! {
    Process => "process",
    Instance => "instance_acquired",
    SetupBegin => "setup_begin",
    Window => "window_and_tray",
    LocalServices => "local_services",
    Host => "host",
    Voice => "voice",
    Capture => "capture_host",
    DataServices => "data_services",
    Account => "account",
    SetupComplete => "setup_complete",
    FirstScreen => "first_screen",
    Exiting => "exiting",
}

impl Stage {
    pub fn name(self) -> &'static str {
        STAGES[self as usize].1
    }
}

/// What the previous run left behind when it did not exit cleanly.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Previous {
    pub version: String,
    pub stage: String,
    /// Lines written by the crash handler, when there was one.
    pub crash: Vec<String>,
}

/// The run-state file of the one running instance.
pub(crate) struct RunMarker {
    dir: PathBuf,
    version: String,
}

impl RunMarker {
    pub(crate) fn begin(dir: &Path, version: &str) -> (Self, Option<Previous>) {
        let marker = Self {
            dir: dir.to_path_buf(),
            version: version.to_owned(),
        };
        let state = fs::read_to_string(dir.join(STATE_FILE)).unwrap_or_default();
        let mut parts = state.trim_end().split('\t');
        let previous = match (parts.next(), parts.next(), parts.next()) {
            (Some("running"), Some(version), Some(stage)) => Some(Previous {
                version: version.to_owned(),
                stage: stage.to_owned(),
                crash: fs::read_to_string(dir.join(CRASH_FILE))
                    .unwrap_or_default()
                    .lines()
                    .take(native::MAX_CRASH_LINES)
                    .map(str::to_owned)
                    .collect(),
            }),
            _ => None,
        };
        let _ = fs::remove_file(dir.join(CRASH_FILE));
        marker.stage(Stage::Process);
        (marker, previous)
    }

    pub(crate) fn stage(&self, stage: Stage) {
        let _ = fs::write(
            self.dir.join(STATE_FILE),
            format!("running\t{}\t{}\n", self.version, stage.name()),
        );
    }

    pub(crate) fn clean_exit(&self) {
        let _ = fs::write(self.dir.join(STATE_FILE), "clean\n");
        // Emptied rather than removed: the crash handler holds the file open.
        let _ = fs::write(self.dir.join(CRASH_FILE), "");
        let _ = fs::remove_file(self.dir.join(CRASH_FILE));
    }
}

/// Queues `answer` on the event loop; false when there is no loop to queue on.
pub(crate) type Ping = Box<dyn Fn(Answer) -> bool + Send>;
pub(crate) type Answer = Box<dyn FnOnce() + Send>;
type Stack = Box<dyn Fn() -> Vec<String> + Send>;

/// The webview has this long after start to draw its first screen.
const FIRST_SCREEN_MS: u64 = 15_000;

#[derive(Default)]
pub(crate) struct Shared {
    /// Set by a stage change or an answered ping; consumed by the next tick.
    pub answered: AtomicBool,
    pub stage: AtomicU8,
    pub first_screen: AtomicBool,
}

impl Shared {
    fn stage_name(&self) -> &'static str {
        STAGES
            .get(usize::from(self.stage.load(Ordering::Relaxed)))
            .map_or("unknown", |(_, text)| text)
    }
}

/// Runs on the watching thread: asks the event loop to answer and logs when it stops doing so.
pub(crate) struct Monitor {
    shared: Arc<Shared>,
    watch: Watch,
    ping: Ping,
    pinging: Arc<AtomicBool>,
    stack: Stack,
    first_screen_reported: bool,
}

impl Monitor {
    pub(crate) fn new(shared: Arc<Shared>, ping: Ping, stack: Stack) -> Self {
        Self {
            shared,
            watch: Watch::default(),
            ping,
            pinging: Arc::default(),
            stack,
            first_screen_reported: false,
        }
    }

    pub(crate) fn tick(&mut self, now_ms: u64) {
        if self.shared.answered.swap(false, Ordering::AcqRel) {
            self.watch.beat(now_ms);
        }
        if !self.pinging.swap(true, Ordering::AcqRel) {
            let shared = self.shared.clone();
            let pinging = self.pinging.clone();
            let queued = (self.ping)(Box::new(move || {
                shared.answered.store(true, Ordering::Release);
                pinging.store(false, Ordering::Release);
            }));
            if !queued {
                self.pinging.store(false, Ordering::Release);
            }
        }
        let stage = self.shared.stage_name();
        match self.watch.observe(now_ms) {
            Some(Report::Unresponsive { blocked_ms })
            | Some(Report::StillUnresponsive { blocked_ms }) => {
                crate::log_warn!(
                    "app",
                    "main_thread_unresponsive",
                    "main thread stopped responding",
                    stage = stage,
                    blocked_ms = blocked_ms
                );
                // The report is on disk before the thread is touched.
                crate::logging::flush();
                let frames = (self.stack)();
                if !frames.is_empty() {
                    let (first, more) = frames.split_at(frames.len().min(12));
                    crate::log_warn!(
                        "app",
                        "main_thread_stack",
                        "main thread code addresses",
                        stage = stage,
                        at = first.join(" "),
                        at_more = more.join(" ")
                    );
                    crate::logging::flush();
                }
            }
            Some(Report::Recovered { blocked_ms }) => crate::log_info!(
                "app",
                "main_thread_recovered",
                "main thread responds again",
                stage = stage,
                blocked_ms = blocked_ms
            ),
            None => {}
        }
        if !self.first_screen_reported
            && now_ms >= FIRST_SCREEN_MS
            && !self.shared.first_screen.load(Ordering::Relaxed)
        {
            self.first_screen_reported = true;
            crate::log_warn!(
                "app",
                "first_screen_missing",
                "the first screen has not been drawn",
                stage = stage
            );
            crate::logging::flush();
        }
    }
}

struct Live {
    marker: Mutex<RunMarker>,
    shared: Arc<Shared>,
    ping: Arc<Mutex<Option<Ping>>>,
}

static LIVE: OnceLock<Live> = OnceLock::new();

/// Call once, on the main thread, by the one running instance: reports how the previous run ended
/// and starts watching this one.
pub(crate) fn start(data_dir: &Path, version: &str) {
    let dir = data_dir.join("logs");
    if crate::logging::check_logs_dir(&dir).is_err() {
        crate::log_warn!("app", "evidence_unavailable", "logs folder is not usable");
        return;
    }
    let (marker, previous) = RunMarker::begin(&dir, version);
    if let Some(previous) = previous {
        crate::log_warn!(
            "app",
            "previous_run_unclean",
            "the previous run did not exit cleanly",
            version = previous.version,
            stage = previous.stage
        );
        for line in previous.crash {
            crate::log_error!("app", "previous_run_crashed", line);
        }
        crate::logging::flush();
    }
    if !native::install_crash_handler(&dir.join(CRASH_FILE)) {
        crate::log_warn!("app", "evidence_unavailable", "crash handler not installed");
    }
    let live = LIVE.get_or_init(|| Live {
        marker: Mutex::new(marker),
        shared: Arc::default(),
        ping: Arc::default(),
    });
    let ping = live.ping.clone();
    let main_thread = native::MainThread::current();
    let mut monitor = Monitor::new(
        live.shared.clone(),
        Box::new(move |answer| {
            ping.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .as_ref()
                .is_some_and(|ping| ping(answer))
        }),
        Box::new(move || {
            main_thread
                .as_ref()
                .map_or_else(Vec::new, native::thread_stack)
        }),
    );
    let spawned = std::thread::Builder::new()
        .name("hang-watchdog".into())
        .spawn(move || {
            let epoch = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(watchdog::INTERVAL_MS));
                monitor.tick(u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX));
            }
        });
    if spawned.is_err() {
        crate::log_warn!("app", "evidence_unavailable", "watchdog not started");
    }
}

/// The event loop exists: from now on it is pinged.
pub(crate) fn attach_event_loop(ping: Ping) {
    if let Some(live) = LIVE.get() {
        *live
            .ping
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(ping);
    }
}

/// A startup step finished.
pub(crate) fn stage(stage: Stage) {
    let Some(live) = LIVE.get() else {
        return;
    };
    live.shared.stage.store(stage as u8, Ordering::Relaxed);
    live.shared.answered.store(true, Ordering::Release);
    native::set_stage(stage);
    live.marker
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .stage(stage);
    crate::log_info!(
        "app",
        "startup_stage",
        "startup step finished",
        stage = stage.name()
    );
    crate::logging::flush();
}

/// The webview drew its first screen. Later calls (a reload) change nothing.
pub(crate) fn first_screen() {
    if let Some(live) = LIVE.get() {
        if !live.shared.first_screen.swap(true, Ordering::Relaxed) {
            stage(Stage::FirstScreen);
        }
    }
}

/// This run is ending on purpose.
pub(crate) fn clean_exit() {
    if let Some(live) = LIVE.get() {
        live.marker
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clean_exit();
    }
}

/// Debug builds only: stops the calling thread the way a defect would, to prove the evidence.
#[cfg(debug_assertions)]
pub(crate) fn simulate_fault(at: Stage) {
    let Ok(wanted) = std::env::var("KOHBOR_SIMULATE") else {
        return;
    };
    if wanted == format!("hang@{}", at.name()) {
        std::thread::sleep(Duration::from_secs(12));
    } else if wanted == format!("crash@{}", at.name()) {
        // SAFETY: deliberately invalid, to die with an access violation.
        unsafe { std::ptr::write_volatile(std::hint::black_box(8) as *mut u8, 1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn temp_dir(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("kohbor-diag-{tag}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn events(shared: &Arc<Shared>, ping: Ping, seconds: u64) -> Vec<(String, serde_json::Value)> {
        let mut monitor = Monitor::new(
            shared.clone(),
            ping,
            Box::new(|| vec!["kohbor-desktop.exe+0x1a2b3c".to_owned(); 14]),
        );
        crate::logging::collect_test_logs(|| {
            for second in 0..=seconds {
                monitor.tick(second * 1_000);
            }
        })
        .into_iter()
        .map(|entry| (entry.event, entry.fields))
        .collect()
    }

    #[test]
    fn a_simulated_hang_names_the_stage_and_the_code() {
        let shared = Arc::new(Shared::default());
        shared.stage.store(Stage::Voice as u8, Ordering::Relaxed);
        shared.first_screen.store(true, Ordering::Relaxed);
        // The event loop takes the ping and never runs it.
        let logged = events(&shared, Box::new(|_answer| true), 8);
        assert_eq!(logged.len(), 2, "{logged:?}");
        assert_eq!(logged[0].0, "main_thread_unresponsive");
        assert_eq!(logged[0].1["stage"], "voice");
        assert_eq!(logged[0].1["blocked_ms"], 5_000);
        let (event, fields) = &logged[1];
        assert_eq!(event, "main_thread_stack");
        assert_eq!(fields["stage"], "voice");
        assert!(fields["at"]
            .as_str()
            .unwrap()
            .starts_with("kohbor-desktop.exe+0x1a2b3c "));
        assert!(fields["at_more"]
            .as_str()
            .unwrap()
            .ends_with("kohbor-desktop.exe+0x1a2b3c"));
    }

    #[test]
    fn an_answering_loop_is_quiet_but_a_missing_first_screen_is_not() {
        let shared = Arc::new(Shared::default());
        shared
            .stage
            .store(Stage::SetupComplete as u8, Ordering::Relaxed);
        let logged = events(
            &shared,
            Box::new(|answer| {
                answer();
                true
            }),
            40,
        );
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert_eq!(logged[0].0, "first_screen_missing");
        assert_eq!(logged[0].1["stage"], "setup_complete");
    }

    #[test]
    fn fault_simulation_is_compiled_into_debug_builds_only() {
        // Release builds are Lab builds, and `lab` implies `demo`: a feature gate would ship it.
        let gated = "#[cfg(debug_assertions)]\n";
        let definition = include_str!("mod.rs").replace('\r', "");
        assert!(definition.contains(&format!("{gated}pub(crate) fn simulate_fault(")));
        let call = include_str!("../lib.rs").replace('\r', "");
        assert!(call.contains(&format!("{gated}            diag::simulate_fault(")));
    }

    #[test]
    fn a_run_that_never_exits_is_reported_with_its_last_stage() {
        let dir = temp_dir("unclean");
        let (first, previous) = RunMarker::begin(&dir, "1.0.0");
        assert_eq!(previous, None);
        first.stage(Stage::Host);
        drop(first);
        let (_, previous) = RunMarker::begin(&dir, "1.0.1");
        assert_eq!(
            previous,
            Some(Previous {
                version: "1.0.0".into(),
                stage: "host".into(),
                crash: Vec::new()
            })
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_clean_exit_reports_nothing_and_drops_non_fatal_crash_lines() {
        let dir = temp_dir("clean");
        let (first, _) = RunMarker::begin(&dir, "1.0.0");
        fs::write(dir.join(CRASH_FILE), "alloc_failed size=1 stage=host\n").unwrap();
        first.clean_exit();
        let (_, previous) = RunMarker::begin(&dir, "1.0.0");
        assert_eq!(previous, None);
        assert!(!dir.join(CRASH_FILE).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn crash_lines_are_reported_once() {
        let dir = temp_dir("crash");
        let (first, _) = RunMarker::begin(&dir, "1.0.0");
        first.stage(Stage::SetupBegin);
        fs::write(dir.join(CRASH_FILE), "crash code=0xc0000005\n").unwrap();
        let (second, previous) = RunMarker::begin(&dir, "1.0.0");
        assert_eq!(previous.unwrap().crash, vec!["crash code=0xc0000005"]);
        second.clean_exit();
        assert_eq!(RunMarker::begin(&dir, "1.0.0").1, None);
        fs::remove_dir_all(dir).unwrap();
    }
}

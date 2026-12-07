//! Sidecar launcher (slice S7; VOICE-001/005/007 host wiring). Decides when the local STT and
//! TTS sidecars from `voice-sidecars.json` may be started, proves they can start, supervises the
//! restart backoff and answers one honest question: are the providers usable?
//!
//! Rules (every number is a provisional placeholder and an owner decision, see the constants):
//! - nothing starts without a loaded config, and nothing starts before microphone consent: a
//!   press that passed the consent check is the first "need" (lazy start);
//! - stdio only: the sidecar protocols (`KSTT1`, `KTTS1`) have no network and no health verb, so
//!   the health check is "the process starts and is still alive after `HEALTH_GRACE_MS`". It
//!   proves the program launches, not that the model loaded; model state is learned by the first
//!   request (`preparing`, `missing_model`) and reported by the providers themselves;
//! - the probe children are killed as soon as the check ends, on `shutdown` and on drop; the real
//!   providers (`SidecarStt`, `SidecarTts`) start their own long-lived child lazily and kill it
//!   on timeout, cancel and drop;
//! - a failed start backs off (`BACKOFF_INITIAL_MS`, doubled, capped at `BACKOFF_MAX_MS`) and
//!   after `MAX_START_ATTEMPTS` failures the role is exhausted until consent is toggled;
//! - process creation sits behind the `Spawner` seam: tests never start a real process;
//! - errors are closed enums; this module logs nothing and never carries a path or speech.
#![allow(dead_code)] // reached through the host in the next step of the wiring

use super::config::{Role, SidecarSpec, VoiceSidecarConfig};
use std::sync::Arc;

/// Placeholder (owner decision): a probe child must still be alive this long after it started.
pub(crate) const HEALTH_GRACE_MS: u64 = 1_500;
/// Placeholder: real-time pause between liveness checks while waiting.
pub(crate) const HEALTH_POLL_MS: u64 = 25;
/// Placeholder: first retry delay after a failed start; doubled per failure.
pub(crate) const BACKOFF_INITIAL_MS: u64 = 2_000;
/// Placeholder: ceiling of the retry delay.
pub(crate) const BACKOFF_MAX_MS: u64 = 60_000;
/// Placeholder: failed starts of one role before it stops retrying (until consent is toggled).
pub(crate) const MAX_START_ATTEMPTS: u32 = 5;
/// Placeholder: longest `ensure_ready` blocks the caller (grace plus slack).
pub(crate) const ENSURE_BOUND_MS: u64 = HEALTH_GRACE_MS + 500;

/// Retry delay after `attempts` failed starts (1 = the first failure): `BACKOFF_INITIAL_MS`,
/// doubled per failure, capped at `BACKOFF_MAX_MS`. Shared with the STT warm-up, which must not
/// retry faster than the launcher does.
pub(crate) fn backoff_delay_ms(attempts: u32) -> u64 {
    let shift = attempts.saturating_sub(1).min(16);
    (BACKOFF_INITIAL_MS << shift).min(BACKOFF_MAX_MS)
}

/// A started child, as far as the launcher needs it.
pub(crate) trait ChildProc: Send {
    fn is_alive(&mut self) -> bool;
    /// Idempotent. Must not block for long.
    fn kill(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpawnFailed;

/// The process-creation seam.
pub(crate) trait Spawner: Send {
    fn spawn(&mut self, role: Role, spec: &SidecarSpec) -> Result<Box<dyn ChildProc>, SpawnFailed>;
}

/// Why the providers are or are not usable. Closed; carries no path and no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Availability {
    /// No `voice-sidecars.json`.
    NotConfigured,
    /// The file exists but failed validation.
    ConfigInvalid,
    ConsentOff,
    /// A start is being verified.
    Starting,
    /// A start failed; the next try waits for the backoff.
    Backoff,
    /// Too many failed starts.
    Exhausted,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoleState {
    Idle,
    Starting { since: u64 },
    Healthy,
    Backoff { until: u64 },
    Exhausted,
}

struct Slot {
    state: RoleState,
    attempts: u32,
    child: Option<Box<dyn ChildProc>>,
}

impl Slot {
    fn new() -> Self {
        Self {
            state: RoleState::Idle,
            attempts: 0,
            child: None,
        }
    }
}

pub(crate) struct Launcher {
    config: Option<VoiceSidecarConfig>,
    config_invalid: bool,
    spawner: Box<dyn Spawner>,
    now: Box<dyn FnMut() -> u64 + Send>,
    sleep: Box<dyn FnMut(u64) + Send>,
    consent: bool,
    closed: bool,
    stt: Slot,
    tts: Slot,
}

impl Launcher {
    pub(crate) fn new(
        config: Option<VoiceSidecarConfig>,
        config_invalid: bool,
        spawner: Box<dyn Spawner>,
        now: Box<dyn FnMut() -> u64 + Send>,
        sleep: Box<dyn FnMut(u64) + Send>,
    ) -> Self {
        Self {
            config,
            config_invalid,
            spawner,
            now,
            sleep,
            consent: false,
            closed: false,
            stt: Slot::new(),
            tts: Slot::new(),
        }
    }

    fn slot(&mut self, role: Role) -> &mut Slot {
        match role {
            Role::Stt => &mut self.stt,
            Role::Tts => &mut self.tts,
        }
    }

    pub(crate) fn availability(&self) -> Availability {
        if self.config.is_none() {
            return if self.config_invalid {
                Availability::ConfigInvalid
            } else {
                Availability::NotConfigured
            };
        }
        if !self.consent {
            return Availability::ConsentOff;
        }
        let states = [self.stt.state, self.tts.state];
        if states.contains(&RoleState::Exhausted) {
            Availability::Exhausted
        } else if states
            .iter()
            .any(|s| matches!(s, RoleState::Backoff { .. }))
        {
            Availability::Backoff
        } else if states.iter().all(|s| *s == RoleState::Healthy) {
            Availability::Ready
        } else {
            Availability::Starting
        }
    }

    fn stop_all(&mut self) {
        for slot in [&mut self.stt, &mut self.tts] {
            if let Some(mut child) = slot.child.take() {
                child.kill();
            }
        }
    }

    fn fail(&mut self, role: Role, now_ms: u64) {
        let slot = self.slot(role);
        if let Some(mut child) = slot.child.take() {
            child.kill();
        }
        slot.state = if slot.attempts >= MAX_START_ATTEMPTS {
            RoleState::Exhausted
        } else {
            RoleState::Backoff {
                until: now_ms.saturating_add(backoff_delay_ms(slot.attempts)),
            }
        };
    }

    fn start(&mut self, role: Role, now_ms: u64) {
        let Some(spec) = self.config.as_ref().map(|c| match role {
            Role::Stt => c.stt.clone(),
            Role::Tts => c.tts.clone(),
        }) else {
            return;
        };
        self.slot(role).attempts += 1;
        match self.spawner.spawn(role, &spec) {
            Ok(child) => {
                let slot = self.slot(role);
                slot.child = Some(child);
                slot.state = RoleState::Starting { since: now_ms };
            }
            Err(SpawnFailed) => self.fail(role, now_ms),
        }
    }

    /// First "need": start the roles that are idle (or whose backoff ended), only with consent.
    pub(crate) fn request(&mut self, consent: bool, now_ms: u64) {
        self.consent = consent;
        if self.closed || self.config.is_none() {
            return;
        }
        if !consent {
            self.stop_all();
            self.stt = Slot::new();
            self.tts = Slot::new();
            return;
        }
        for role in [Role::Stt, Role::Tts] {
            let due = match self.slot(role).state {
                RoleState::Idle => true,
                RoleState::Backoff { until } => now_ms >= until,
                _ => false,
            };
            if due {
                self.start(role, now_ms);
            }
        }
    }

    /// Advance the health checks to `now_ms`.
    pub(crate) fn tick(&mut self, now_ms: u64) {
        for role in [Role::Stt, Role::Tts] {
            let RoleState::Starting { since } = self.slot(role).state else {
                continue;
            };
            let alive = self.slot(role).child.as_mut().is_some_and(|c| c.is_alive());
            if !alive {
                self.fail(role, now_ms);
            } else if now_ms.saturating_sub(since) >= HEALTH_GRACE_MS {
                let slot = self.slot(role);
                if let Some(mut child) = slot.child.take() {
                    child.kill();
                }
                slot.state = RoleState::Healthy;
                slot.attempts = 0;
            }
        }
    }

    /// `request` then wait (bounded by `ENSURE_BOUND_MS`) for the checks to settle. True only when
    /// both roles are healthy.
    pub(crate) fn ensure_ready(&mut self, consent: bool) -> bool {
        let started = (self.now)();
        self.request(consent, started);
        while self.availability() == Availability::Starting {
            let now = (self.now)();
            if now.saturating_sub(started) >= ENSURE_BOUND_MS {
                break;
            }
            (self.sleep)(HEALTH_POLL_MS);
            let now = (self.now)();
            self.tick(now);
        }
        self.availability() == Availability::Ready
    }

    /// Kill every child and refuse further starts. Idempotent.
    pub(crate) fn shutdown(&mut self) {
        self.closed = true;
        self.stop_all();
    }

    pub(crate) fn config(&self) -> Option<&VoiceSidecarConfig> {
        self.config.as_ref()
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Real process creation: hidden window, piped stdio held open (a sidecar that reads stdin must
/// not see an end of file), no shell, no PATH search (the config already holds an absolute path).
pub(crate) struct StdSpawner;

struct StdChild {
    child: std::process::Child,
    // Held open so a sidecar that reads stdin does not see end of file.
    _stdin: Option<std::process::ChildStdin>,
    _stdout: Option<std::process::ChildStdout>,
}

impl ChildProc for StdChild {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for StdChild {
    fn drop(&mut self) {
        self.kill();
    }
}

impl Spawner for StdSpawner {
    fn spawn(&mut self, _: Role, spec: &SidecarSpec) -> Result<Box<dyn ChildProc>, SpawnFailed> {
        use std::process::{Command, Stdio};
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(|_| SpawnFailed)?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        Ok(Box::new(StdChild {
            child,
            _stdin: stdin,
            _stdout: stdout,
        }))
    }
}

/// Shared handle type used by the host.
pub(crate) type SharedLauncher = Arc<std::sync::Mutex<Launcher>>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::config::{Timeouts, VoiceSidecarConfig};
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Log {
        spawns: Vec<Role>,
        kills: u32,
        children: Vec<(Role, Arc<AtomicBool>)>,
        /// Scripted failures, consumed per spawn call: true means the spawn itself fails.
        fail_spawn: VecDeque<bool>,
    }

    struct FakeChild {
        alive: Arc<AtomicBool>,
        log: Arc<Mutex<Log>>,
        killed: bool,
    }
    impl ChildProc for FakeChild {
        fn is_alive(&mut self) -> bool {
            !self.killed && self.alive.load(Ordering::SeqCst)
        }
        fn kill(&mut self) {
            if !self.killed {
                self.killed = true;
                self.log.lock().unwrap().kills += 1;
            }
        }
    }

    struct FakeSpawner(Arc<Mutex<Log>>);
    impl Spawner for FakeSpawner {
        fn spawn(
            &mut self,
            role: Role,
            _: &SidecarSpec,
        ) -> Result<Box<dyn ChildProc>, SpawnFailed> {
            let mut log = self.0.lock().unwrap();
            log.spawns.push(role);
            if log.fail_spawn.pop_front().unwrap_or(false) {
                return Err(SpawnFailed);
            }
            let alive = Arc::new(AtomicBool::new(true));
            log.children.push((role, alive.clone()));
            Ok(Box::new(FakeChild {
                alive,
                log: self.0.clone(),
                killed: false,
            }))
        }
    }

    fn config() -> VoiceSidecarConfig {
        VoiceSidecarConfig {
            stt: SidecarSpec {
                program: PathBuf::from("stt"),
                args: vec![],
            },
            tts: SidecarSpec {
                program: PathBuf::from("tts"),
                args: vec![],
            },
            ollama_addr: "127.0.0.1:11434".parse().unwrap(),
            ollama_model: "m".into(),
            timeouts: Timeouts {
                stt_ms: 1,
                tts_clause_ms: 1,
                answer_ms: 1,
                ollama_connect_ms: 1,
                ollama_first_byte_ms: 1,
                ollama_total_ms: 1,
            },
        }
    }

    fn launcher(config: Option<VoiceSidecarConfig>) -> (Launcher, Arc<Mutex<Log>>) {
        let log = Arc::new(Mutex::new(Log::default()));
        let l = Launcher::new(
            config,
            false,
            Box::new(FakeSpawner(log.clone())),
            Box::new(|| 0),
            Box::new(|_| {}),
        );
        (l, log)
    }

    fn spawn_count(log: &Arc<Mutex<Log>>) -> usize {
        log.lock().unwrap().spawns.len()
    }

    #[test]
    fn without_a_config_nothing_is_ever_started_and_the_state_says_not_configured() {
        let (mut l, log) = launcher(None);
        l.request(true, 0);
        l.tick(HEALTH_GRACE_MS * 10);
        assert!(!l.ensure_ready(true));
        assert_eq!(spawn_count(&log), 0);
        assert_eq!(l.availability(), Availability::NotConfigured);
    }

    #[test]
    fn an_invalid_config_is_reported_as_such_and_starts_nothing() {
        let log = Arc::new(Mutex::new(Log::default()));
        let mut l = Launcher::new(
            None,
            true,
            Box::new(FakeSpawner(log.clone())),
            Box::new(|| 0),
            Box::new(|_| {}),
        );
        l.request(true, 0);
        assert_eq!(l.availability(), Availability::ConfigInvalid);
        assert_eq!(spawn_count(&log), 0);
    }

    #[test]
    fn nothing_starts_before_consent_even_with_a_valid_config() {
        let (mut l, log) = launcher(Some(config()));
        assert_eq!(l.availability(), Availability::ConsentOff);
        l.request(false, 0);
        l.tick(10_000);
        assert!(!l.ensure_ready(false));
        assert_eq!(spawn_count(&log), 0);
        assert_eq!(l.availability(), Availability::ConsentOff);
    }

    #[test]
    fn with_consent_both_roles_start_once_and_are_ready_after_the_grace() {
        let (mut l, log) = launcher(Some(config()));
        l.request(true, 100);
        assert_eq!(l.availability(), Availability::Starting);
        assert_eq!(log.lock().unwrap().spawns, vec![Role::Stt, Role::Tts]);
        l.tick(100 + HEALTH_GRACE_MS - 1);
        assert_eq!(
            l.availability(),
            Availability::Starting,
            "not before the grace"
        );
        l.tick(100 + HEALTH_GRACE_MS);
        assert_eq!(l.availability(), Availability::Ready);
        assert_eq!(
            log.lock().unwrap().kills,
            2,
            "probe children end with the check"
        );
        // Already healthy: a second need starts nothing.
        l.request(true, 5_000);
        assert_eq!(spawn_count(&log), 2);
    }

    #[test]
    fn a_child_that_dies_inside_the_grace_fails_the_check_and_backs_off() {
        let (mut l, log) = launcher(Some(config()));
        l.request(true, 0);
        log.lock().unwrap().children[1]
            .1
            .store(false, Ordering::SeqCst); // tts exits
        l.tick(500);
        assert_eq!(l.availability(), Availability::Backoff);
        // No spawn while the backoff runs.
        let before = spawn_count(&log);
        l.request(true, 500 + BACKOFF_INITIAL_MS - 1);
        assert_eq!(spawn_count(&log), before);
        // After it, only the failed role is retried.
        l.request(true, 500 + BACKOFF_INITIAL_MS);
        assert_eq!(log.lock().unwrap().spawns[before..], [Role::Tts]);
    }

    #[test]
    fn a_failed_spawn_backs_off_and_a_later_start_recovers() {
        let (mut l, log) = launcher(Some(config()));
        log.lock().unwrap().fail_spawn = VecDeque::from([true, true]);
        l.request(true, 0);
        assert_eq!(l.availability(), Availability::Backoff);
        assert_eq!(spawn_count(&log), 2);
        l.request(true, BACKOFF_INITIAL_MS);
        assert_eq!(l.availability(), Availability::Starting);
        l.tick(BACKOFF_INITIAL_MS + HEALTH_GRACE_MS);
        assert_eq!(l.availability(), Availability::Ready);
    }

    #[test]
    fn the_backoff_doubles_is_capped_and_attempts_are_bounded() {
        let (mut l, log) = launcher(Some(config()));
        log.lock().unwrap().fail_spawn = VecDeque::from(vec![true; 64]);
        let mut now = 0;
        let mut delays = Vec::new();
        for _ in 0..MAX_START_ATTEMPTS - 1 {
            l.request(true, now);
            assert_eq!(l.availability(), Availability::Backoff);
            // Find the exact delay: the first instant a spawn happens again.
            let mut waited = 0;
            let n = spawn_count(&log);
            while spawn_count(&log) == n {
                waited += 1;
                l.request(true, now + waited);
                assert!(waited <= BACKOFF_MAX_MS, "delay exceeds the cap");
            }
            delays.push(waited);
            now += waited;
        }
        assert_eq!(delays[0], BACKOFF_INITIAL_MS);
        assert_eq!(delays[1], BACKOFF_INITIAL_MS * 2);
        assert_eq!(delays[2], BACKOFF_INITIAL_MS * 4);
        assert!(delays.iter().all(|d| *d <= BACKOFF_MAX_MS));
        // The last allowed attempt failed: exhausted, and no later time starts anything.
        let total = spawn_count(&log);
        assert_eq!(l.availability(), Availability::Exhausted);
        l.request(true, now + BACKOFF_MAX_MS * 100);
        assert_eq!(spawn_count(&log), total);
        assert_eq!(l.availability(), Availability::Exhausted);
    }

    #[test]
    fn toggling_consent_off_then_on_resets_an_exhausted_launcher() {
        let (mut l, log) = launcher(Some(config()));
        log.lock().unwrap().fail_spawn = VecDeque::from(vec![true; 64]);
        let mut now = 0;
        for _ in 0..MAX_START_ATTEMPTS {
            l.request(true, now);
            now += BACKOFF_MAX_MS;
        }
        assert_eq!(l.availability(), Availability::Exhausted);
        l.request(false, now);
        assert_eq!(l.availability(), Availability::ConsentOff);
        log.lock().unwrap().fail_spawn.clear();
        l.request(true, now);
        assert_eq!(l.availability(), Availability::Starting);
    }

    #[test]
    fn revoking_consent_after_ready_makes_the_providers_unavailable_again() {
        let (mut l, log) = launcher(Some(config()));
        l.request(true, 0);
        l.tick(HEALTH_GRACE_MS);
        assert_eq!(l.availability(), Availability::Ready);
        l.request(false, HEALTH_GRACE_MS + 1);
        assert_eq!(l.availability(), Availability::ConsentOff);
        let n = spawn_count(&log);
        l.tick(HEALTH_GRACE_MS * 5);
        assert_eq!(spawn_count(&log), n);
    }

    #[test]
    fn ensure_ready_is_bounded_and_uses_the_injected_time() {
        let log = Arc::new(Mutex::new(Log::default()));
        let clock = Arc::new(AtomicU64::new(0));
        let sleeps = Arc::new(AtomicU32::new(0));
        let (c, c2, s) = (clock.clone(), clock.clone(), sleeps.clone());
        let mut l = Launcher::new(
            Some(config()),
            false,
            Box::new(FakeSpawner(log.clone())),
            Box::new(move || c.load(Ordering::SeqCst)),
            Box::new(move |ms| {
                s.fetch_add(1, Ordering::SeqCst);
                c2.fetch_add(ms, Ordering::SeqCst);
            }),
        );
        assert!(l.ensure_ready(true));
        assert_eq!(l.availability(), Availability::Ready);
        let waited = clock.load(Ordering::SeqCst);
        assert!(
            (HEALTH_GRACE_MS..=ENSURE_BOUND_MS).contains(&waited),
            "waited {waited}"
        );
        assert!(sleeps.load(Ordering::SeqCst) > 0);
    }

    #[test]
    fn ensure_ready_gives_up_within_the_bound_when_a_child_dies() {
        let (mut l, log) = launcher(Some(config()));
        let clock = Arc::new(AtomicU64::new(0));
        let (c, c2) = (clock.clone(), clock.clone());
        l.now = Box::new(move || c.load(Ordering::SeqCst));
        let l_log = log.clone();
        l.sleep = Box::new(move |ms| {
            c2.fetch_add(ms, Ordering::SeqCst);
            for (_, a) in &l_log.lock().unwrap().children {
                a.store(false, Ordering::SeqCst);
            }
        });
        assert!(!l.ensure_ready(true));
        assert_eq!(l.availability(), Availability::Backoff);
        assert!(clock.load(Ordering::SeqCst) <= ENSURE_BOUND_MS);
    }

    #[test]
    fn shutdown_and_drop_kill_live_children_and_refuse_new_starts() {
        let (mut l, log) = launcher(Some(config()));
        l.request(true, 0);
        assert_eq!(log.lock().unwrap().kills, 0);
        l.shutdown();
        assert_eq!(log.lock().unwrap().kills, 2);
        l.request(true, 10_000);
        assert_eq!(spawn_count(&log), 2, "a closed launcher starts nothing");

        let (mut l2, log2) = launcher(Some(config()));
        l2.request(true, 0);
        drop(l2);
        assert_eq!(log2.lock().unwrap().kills, 2, "drop kills the children");
    }

    #[test]
    fn debug_and_errors_carry_no_path() {
        // Availability and the failure type are closed enums with no payload.
        let text = format!("{:?} {:?}", Availability::Backoff, SpawnFailed);
        assert!(!text.contains('\\') && !text.contains('/'), "{text}");
    }

    /// Real child process, hidden window. Not run by default (starts `ping.exe` on loopback).
    #[test]
    #[ignore = "starts a real process; run by hand on Windows"]
    #[cfg(windows)]
    fn real_spawner_starts_a_hidden_child_that_dies_on_kill() {
        let spec = SidecarSpec {
            program: PathBuf::from(r"C:\Windows\System32\ping.exe"),
            args: vec!["-n".into(), "5".into(), "127.0.0.1".into()],
        };
        let mut child = StdSpawner.spawn(Role::Stt, &spec).expect("spawn");
        assert!(child.is_alive());
        child.kill();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!child.is_alive());
    }
}

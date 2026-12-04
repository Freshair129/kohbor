//! Voice host (VOICE-001/006/007): the object `AppState` holds. It owns the worker thread, the
//! closed status view and the adapter that turns push-to-talk edges into `press` / `release`.
//!
//! Safe defaults of this slice: every provider is the crate's unavailable stub and the clause
//! sink drops everything. The capture device is the native default input, opened only by the
//! pipeline on a consented press (never at startup); with no input device it reports a missing
//! device as before. No sidecar, no network and no audio output exist in this slice. The status never claims a
//! provider is ready: `providers` is `unavailable` and the idle state is `unavailable`.
//!
//! Nothing here carries speech or text: the status is a closed set of snake_case names.
//! TODO(integration owner): `voice_status` codes and fields are not in `contracts/` yet (see
//! F:\kohbor-coord\reports\voice-wiring-contract-patch-20261204.md).

use super::worker::{
    spawn, SendError, StopOutcome, VoiceEvent, VoiceWorker, WorkerConfig, WorkerDeps,
};
use crate::ptt_hotkey::{EdgeSink, PttEdge, TurnGate};
use kohbor_voice::answer::UnavailableAnswer;
use kohbor_voice::pcm::{CaptureDevice, OpenPoll};
use kohbor_voice::pipeline::{
    FailureKind, FailureStage, PipelineConfig, PipelineParts, VoicePipeline,
};
use kohbor_voice::stt::{SttConfig, UnavailableStt};
use kohbor_voice::tts::{ClauseSink, PcmClause, TtsConfig, UnavailableTts};
use kohbor_voice::turn::Generation;
use kohbor_voice::Millis;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Provisional placeholder timeouts. The unavailable stubs never use them; real values are an
/// owner decision (crates/kohbor-voice/NOTES.md) and arrive with `voice-sidecars.json`.
const PLACEHOLDER_TIMEOUT_MS: Millis = 10_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// The default capture device: it never opens anything and reports that no device exists.
pub(crate) struct UnavailableCapture;

impl CaptureDevice for UnavailableCapture {
    fn poll_open(&mut self) -> OpenPoll {
        OpenPoll::Missing
    }
    fn read(&mut self, _out: &mut [i16]) -> usize {
        0
    }
    fn close(&mut self) {}
}

/// Boxed capture device so production can inject the native microphone or a fake.
pub(crate) struct DynCapture(Box<dyn CaptureDevice>);

impl DynCapture {
    pub(crate) fn new(device: impl CaptureDevice + 'static) -> Self {
        Self(Box::new(device))
    }
}

impl CaptureDevice for DynCapture {
    fn poll_open(&mut self) -> OpenPoll {
        self.0.poll_open()
    }
    fn read(&mut self, out: &mut [i16]) -> usize {
        self.0.read(out)
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// Native open states to the pipeline's poll results (no state is lost or invented).
pub(crate) fn map_open(state: kohbor_audio_native::capture_core::OpenState) -> OpenPoll {
    use kohbor_audio_native::capture_core::OpenState;
    match state {
        OpenState::Pending => OpenPoll::Pending,
        OpenState::Ready => OpenPoll::Ready,
        OpenState::Missing => OpenPoll::Missing,
        OpenState::Denied => OpenPoll::Denied,
    }
}

/// The real default input device (VOICE-001/004). Constructing it starts the open, so it is
/// built only inside the pipeline's device opener, after a consented press.
#[cfg(windows)]
struct NativeMic(kohbor_audio_native::MicCapture);

#[cfg(windows)]
impl CaptureDevice for NativeMic {
    fn poll_open(&mut self) -> OpenPoll {
        map_open(self.0.poll_open())
    }
    fn read(&mut self, out: &mut [i16]) -> usize {
        self.0.read(out)
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// The production opener: the native microphone on Windows, the missing-device stub elsewhere.
/// Called by the pipeline on a press that passed the consent check, never at startup.
fn production_opener() -> Box<dyn FnMut() -> DynCapture + Send> {
    #[cfg(windows)]
    {
        Box::new(|| DynCapture::new(NativeMic(kohbor_audio_native::MicCapture::start())))
    }
    #[cfg(not(windows))]
    {
        Box::new(|| DynCapture::new(UnavailableCapture))
    }
}

/// The default clause sink: there is no audio output in this slice, clauses are dropped.
struct DiscardSink;

impl ClauseSink for DiscardSink {
    fn push(&mut self, _generation: Generation, _clause: PcmClause) {}
}

/// What the status says about the providers. Only the unavailable stubs exist today.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Providers {
    Unavailable,
    /// Set by a later slice once real providers pass a readiness check; never by default.
    #[allow(dead_code)]
    Configured,
}

/// Closed state names. No generation, no audio, no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StatusState {
    /// The worker is not running (never started, spawn failed or stopped for exit).
    Stopped,
    /// Idle and the providers are the unavailable stubs.
    Unavailable,
    #[allow(dead_code)] // idle with real providers: a later slice
    Idle,
    Preparing,
    Listening,
    Transcribing,
    Answering,
    Speaking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    MicConsentOff,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct VoiceStatusReply {
    pub(crate) state: StatusState,
    pub(crate) providers: Providers,
    /// The persisted `voice_mic_consent`, read when the status is asked for.
    pub(crate) mic_consent: bool,
    pub(crate) ptt_registered: bool,
    pub(crate) last_outcome: Option<Outcome>,
    pub(crate) failure_stage: Option<&'static str>,
    pub(crate) failure_kind: Option<&'static str>,
}

fn stage_name(stage: FailureStage) -> &'static str {
    match stage {
        FailureStage::Capture => "capture",
        FailureStage::Stt => "stt",
        FailureStage::Answer => "answer",
        FailureStage::Tts => "tts",
    }
}

fn kind_name(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::Preparing => "preparing",
        FailureKind::MissingModel => "missing_model",
        FailureKind::DeviceMissing => "device_missing",
        FailureKind::PermissionDenied => "permission_denied",
        FailureKind::Timeout => "timeout",
        FailureKind::Unavailable => "unavailable",
    }
}

struct View {
    state: StatusState,
    last_outcome: Option<Outcome>,
    failure_stage: Option<&'static str>,
    failure_kind: Option<&'static str>,
}

/// Everything the host needs that is not a provider; tests inject time and consent.
pub(crate) struct HostDeps {
    pub(crate) now: Arc<dyn Fn() -> Millis + Send + Sync>,
    /// Re-read by the worker on every press: the persisted `voice_mic_consent`.
    pub(crate) mic_consent: Box<dyn Fn() -> bool + Send>,
    pub(crate) gate: Arc<TurnGate>,
    pub(crate) providers: Providers,
    pub(crate) config: WorkerConfig,
}

pub(crate) struct VoiceHost {
    worker: Mutex<Option<VoiceWorker>>,
    view: Arc<Mutex<View>>,
    providers: Providers,
}

impl VoiceHost {
    /// Build the host with the unavailable default providers. Reads consent from the settings
    /// file on every press. Starts one idle thread; opens no device.
    pub(crate) fn start_default(settings_dir: PathBuf, gate: Arc<TurnGate>) -> Self {
        Self::start_default_with(
            settings_dir,
            gate,
            Providers::Unavailable,
            production_opener(),
        )
    }

    /// As `start_default` with an injected device opener (tests pass fakes; production passes
    /// the native microphone). The opener runs only on a consented press.
    pub(crate) fn start_default_with(
        settings_dir: PathBuf,
        gate: Arc<TurnGate>,
        providers: Providers,
        mut open: Box<dyn FnMut() -> DynCapture + Send>,
    ) -> Self {
        let started = Instant::now();
        let deps = HostDeps {
            now: Arc::new(move || started.elapsed().as_millis() as Millis),
            mic_consent: Box::new(move || crate::settings::voice_mic_consent(&settings_dir)),
            gate,
            providers,
            config: WorkerConfig::default(),
        };
        Self::start_with(deps, move |observer| {
            let clock_started = Instant::now();
            VoicePipeline::new(PipelineParts {
                // Gate: with unavailable providers the audio could not be used, so the opener is
                // never called (no microphone, no OS indicator); the stub reports a missing device.
                open_device: Box::new(move || match providers {
                    Providers::Configured => open(),
                    Providers::Unavailable => DynCapture::new(UnavailableCapture),
                }),
                stt: UnavailableStt,
                answer: UnavailableAnswer,
                tts: UnavailableTts,
                sink: Box::new(DiscardSink),
                observer,
                clock: Box::new(move || clock_started.elapsed().as_millis() as Millis),
                config: PipelineConfig {
                    stt: SttConfig {
                        timeout_ms: PLACEHOLDER_TIMEOUT_MS,
                    },
                    tts: TtsConfig {
                        clause_timeout_ms: PLACEHOLDER_TIMEOUT_MS,
                    },
                    answer_timeout_ms: PLACEHOLDER_TIMEOUT_MS,
                },
            })
        })
    }

    /// Generic over the pipeline so tests inject fakes. A failed spawn leaves the host
    /// `stopped`: presses are then refused and the microphone is never touched.
    pub(crate) fn start_with<D, S, A, T, F>(deps: HostDeps, build: F) -> Self
    where
        D: CaptureDevice + 'static,
        S: kohbor_voice::stt::SttProvider + 'static,
        A: kohbor_voice::answer::AnswerProvider + 'static,
        T: kohbor_voice::tts::TtsProvider + 'static,
        F: FnOnce(Box<dyn kohbor_voice::pipeline::VoiceObserver>) -> VoicePipeline<D, S, A, T>
            + Send
            + 'static,
    {
        let HostDeps {
            now,
            mic_consent,
            gate,
            providers,
            config,
        } = deps;
        let idle = idle_state(providers);
        let view = Arc::new(Mutex::new(View {
            state: idle,
            last_outcome: None,
            failure_stage: None,
            failure_kind: None,
        }));
        let event_view = Arc::clone(&view);
        let events: Arc<dyn Fn(VoiceEvent) + Send + Sync> =
            Arc::new(move |event| apply_event(&event_view, &gate, idle, event));
        let worker = spawn(
            WorkerDeps {
                now,
                mic_consent,
                events,
                config,
            },
            build,
        )
        .ok();
        if worker.is_none() {
            lock(&view).state = StatusState::Stopped;
        }
        Self {
            worker: Mutex::new(worker),
            view,
            providers,
        }
    }

    /// The closed status. `mic_consent` and `ptt_registered` are read by the caller.
    pub(crate) fn status(&self, mic_consent: bool, ptt_registered: bool) -> VoiceStatusReply {
        let view = lock(&self.view);
        VoiceStatusReply {
            state: view.state,
            providers: self.providers,
            mic_consent,
            ptt_registered,
            last_outcome: view.last_outcome,
            failure_stage: view.failure_stage,
            failure_kind: view.failure_kind,
        }
    }

    /// Thin adapter: a push-to-talk press becomes `press`, a release becomes `release`. The
    /// worker stamps the edges itself and re-reads consent on every press.
    pub(crate) fn on_ptt_edge(&self, edge: PttEdge) -> Result<(), SendError> {
        let guard = lock(&self.worker);
        let Some(worker) = guard.as_ref() else {
            return Err(SendError::Stopped);
        };
        match edge {
            PttEdge::Press { .. } => worker.press(),
            PttEdge::Release { .. } => worker.release(),
        }
    }

    /// The sink handed to `ptt_hotkey::Service::start` / `set`.
    pub(crate) fn edge_sink(self: &Arc<Self>) -> EdgeSink {
        let host = Arc::clone(self);
        Arc::new(move |edge| {
            let _ = host.on_ptt_edge(edge);
        })
    }

    /// Consent was revoked: end a held turn now so the microphone closes. Later presses are
    /// refused by the per-press consent read.
    pub(crate) fn on_consent_revoked(&self) {
        if let Some(worker) = lock(&self.worker).as_ref() {
            let _ = worker.release();
        }
    }

    /// Stop the worker at app exit, waiting at most `bound`. A stuck worker yields `TimedOut`
    /// and is left to finish on its own: exit is never held past the bound.
    pub(crate) fn stop_for_exit(&self, bound: Duration) -> StopOutcome {
        let outcome = match lock(&self.worker).as_mut() {
            Some(worker) => worker.stop_for_exit(bound),
            None => StopOutcome::Stopped,
        };
        if outcome == StopOutcome::Stopped {
            lock(&self.view).state = StatusState::Stopped;
        }
        outcome
    }
}

fn idle_state(providers: Providers) -> StatusState {
    match providers {
        Providers::Unavailable => StatusState::Unavailable,
        Providers::Configured => StatusState::Idle,
    }
}

fn apply_event(view: &Mutex<View>, gate: &TurnGate, idle: StatusState, event: VoiceEvent) {
    let mut view = lock(view);
    let finish = |view: &mut View, outcome: Outcome| {
        view.state = idle;
        view.last_outcome = Some(outcome);
        view.failure_stage = None;
        view.failure_kind = None;
        gate.set_busy(false);
    };
    match event {
        VoiceEvent::Preparing => active(&mut view, gate, StatusState::Preparing),
        VoiceEvent::Listening => active(&mut view, gate, StatusState::Listening),
        VoiceEvent::Transcribing => active(&mut view, gate, StatusState::Transcribing),
        VoiceEvent::Answering => active(&mut view, gate, StatusState::Answering),
        VoiceEvent::Speaking => active(&mut view, gate, StatusState::Speaking),
        VoiceEvent::MicConsentOff => {
            // A refused press starts no turn: the gate and the state are left as they were.
            view.last_outcome = Some(Outcome::MicConsentOff);
            view.failure_stage = None;
            view.failure_kind = None;
        }
        VoiceEvent::Completed => finish(&mut view, Outcome::Completed),
        VoiceEvent::Cancelled(_) => finish(&mut view, Outcome::Cancelled),
        VoiceEvent::Failed { stage, kind } => {
            finish(&mut view, Outcome::Failed);
            view.failure_stage = Some(stage_name(stage));
            view.failure_kind = Some(kind_name(kind));
        }
        VoiceEvent::Stopped => {
            view.state = StatusState::Stopped;
            gate.set_busy(false);
        }
    }
}

fn active(view: &mut View, gate: &TurnGate, state: StatusState) {
    view.state = state;
    gate.set_busy(true);
}

/// Fakes shared by the host tests and the push-to-talk link tests. Test builds only.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

    /// Hang guard for blocking waits only; a passing test never reaches it.
    pub(crate) const GUARD: Duration = Duration::from_secs(20);

    pub(crate) struct Rig {
        pub(crate) host: Arc<VoiceHost>,
        pub(crate) gate: Arc<TurnGate>,
        pub(crate) clock: Arc<AtomicU64>,
        pub(crate) consent: Arc<AtomicBool>,
        pub(crate) opens: Arc<AtomicU32>,
    }

    /// The default unavailable providers behind a counting opener and an injected clock.
    pub(crate) fn rig(consent: bool) -> Rig {
        let clock = Arc::new(AtomicU64::new(0));
        let consent = Arc::new(AtomicBool::new(consent));
        let opens = Arc::new(AtomicU32::new(0));
        let gate = Arc::new(TurnGate::default());
        let (now_clock, pipe_clock, flag, count) =
            (clock.clone(), clock.clone(), consent.clone(), opens.clone());
        let host = VoiceHost::start_with(
            HostDeps {
                now: Arc::new(move || now_clock.load(Ordering::SeqCst)),
                mic_consent: Box::new(move || flag.load(Ordering::SeqCst)),
                gate: gate.clone(),
                providers: Providers::Unavailable,
                config: WorkerConfig {
                    queue_capacity: 16,
                    poll_interval: Duration::ZERO,
                },
            },
            move |observer| {
                VoicePipeline::new(PipelineParts {
                    open_device: Box::new(move || {
                        count.fetch_add(1, Ordering::SeqCst);
                        UnavailableCapture
                    }),
                    stt: UnavailableStt,
                    answer: UnavailableAnswer,
                    tts: UnavailableTts,
                    sink: Box::new(DiscardSink),
                    observer,
                    clock: Box::new(move || pipe_clock.load(Ordering::SeqCst)),
                    config: PipelineConfig {
                        stt: SttConfig { timeout_ms: 1_000 },
                        tts: TtsConfig {
                            clause_timeout_ms: 1_000,
                        },
                        answer_timeout_ms: 1_000,
                    },
                })
            },
        );
        Rig {
            host: Arc::new(host),
            gate,
            clock,
            consent,
            opens,
        }
    }

    impl Rig {
        /// Poll the closed status until `done` holds (hang guard only).
        pub(crate) fn wait(&self, done: impl Fn(&VoiceStatusReply) -> bool) -> VoiceStatusReply {
            let start = Instant::now();
            loop {
                let status = self.host.status(false, false);
                if done(&status) {
                    return status;
                }
                assert!(start.elapsed() < GUARD, "timed out; last status {status:?}");
                std::thread::yield_now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{rig, GUARD};
    use super::*;
    use kohbor_voice::answer::{AnswerProvider, AnswerReply, AnswerText};
    use kohbor_voice::pcm::PcmHandoff;
    use kohbor_voice::stt::{SttProvider, SttReply, Transcript};
    use kohbor_voice::tts::{TtsProvider, TtsReadiness, TtsReply};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::channel;

    const SECRET: &str = "ZZSPEECHSECRETZZ";

    fn press() -> PttEdge {
        PttEdge::Press { at: 0 }
    }
    fn release() -> PttEdge {
        PttEdge::Release {
            at: 1_000,
            held_ms: 1_000,
            cause: crate::ptt_hotkey::ReleaseCause::KeyUp,
        }
    }

    #[test]
    fn default_providers_report_unavailable_never_ready() {
        let dir = std::env::temp_dir().join(format!("kohbor-voice-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let host = VoiceHost::start_default(dir.clone(), Arc::new(TurnGate::default()));
        let status = host.status(false, false);
        assert_eq!(status.state, StatusState::Unavailable);
        assert_eq!(status.providers, Providers::Unavailable);
        assert_eq!(status.last_outcome, None);
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["state"], "unavailable");
        assert_eq!(json["providers"], "unavailable");
        let text = json.to_string();
        assert!(!text.contains("ready") && !text.contains("idle"), "{text}");
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mic_is_never_opened_while_consent_is_off() {
        let r = rig(false);
        r.host.on_ptt_edge(press()).unwrap();
        let status = r.wait(|s| s.last_outcome == Some(Outcome::MicConsentOff));
        r.host.on_ptt_edge(release()).unwrap();
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
        assert_eq!(status.state, StatusState::Unavailable);
        assert!(r.gate.is_idle());
    }

    #[test]
    fn unavailable_stubs_fail_honestly_when_consent_is_on() {
        let r = rig(true);
        r.host.on_ptt_edge(press()).unwrap();
        let status = r.wait(|s| s.last_outcome == Some(Outcome::Failed));
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
        assert_eq!(status.failure_stage, Some("capture"));
        assert_eq!(status.failure_kind, Some("device_missing"));
        assert_eq!(status.providers, Providers::Unavailable);
        assert_eq!(status.state, StatusState::Unavailable);
        assert!(r.gate.is_idle());
        // Revoked afterwards: the next press is refused and nothing is opened again.
        r.consent.store(false, Ordering::SeqCst);
        r.host.on_ptt_edge(press()).unwrap();
        r.wait(|s| s.last_outcome == Some(Outcome::MicConsentOff));
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn edges_after_stop_are_refused_and_the_state_says_stopped() {
        let r = rig(true);
        assert_eq!(
            r.host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        assert_eq!(r.host.on_ptt_edge(press()), Err(SendError::Stopped));
        assert_eq!(r.host.status(true, false).state, StatusState::Stopped);
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
    }

    /// Counting fake behind the production seam. Never a real device.
    struct CountingMic {
        opens: Arc<AtomicU32>,
        closes: Arc<AtomicU32>,
        closed: bool,
    }
    impl CaptureDevice for CountingMic {
        fn poll_open(&mut self) -> OpenPoll {
            OpenPoll::Ready
        }
        fn read(&mut self, out: &mut [i16]) -> usize {
            let n = out.len().min(160);
            out[..n].fill(5);
            n
        }
        fn close(&mut self) {
            if !self.closed {
                self.closed = true;
                self.closes.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    fn seam_host(
        tag: &str,
        consent: Option<bool>,
    ) -> (VoiceHost, PathBuf, Arc<AtomicU32>, Arc<AtomicU32>) {
        let dir =
            std::env::temp_dir().join(format!("kohbor-voice-seam-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(on) = consent {
            crate::settings::set_voice_mic_consent(&dir, on, true).unwrap();
        }
        let (opens, closes) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let (o, c) = (opens.clone(), closes.clone());
        let host = VoiceHost::start_default_with(
            dir.clone(),
            Arc::new(TurnGate::default()),
            Providers::Configured,
            Box::new(move || {
                o.fetch_add(1, Ordering::SeqCst);
                DynCapture::new(CountingMic {
                    opens: o.clone(),
                    closes: c.clone(),
                    closed: false,
                })
            }),
        );
        (host, dir, opens, closes)
    }

    #[test]
    fn the_device_opener_is_not_called_at_startup() {
        let (host, dir, opens, _) = seam_host("startup", Some(true));
        // Idle worker, consent already on: still nothing opened without a press.
        assert_eq!(host.status(true, false).state, StatusState::Idle);
        assert_eq!(opens.load(Ordering::SeqCst), 0);
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        assert_eq!(opens.load(Ordering::SeqCst), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_device_opener_is_not_called_while_persisted_consent_is_off() {
        for (tag, consent) in [("none", None), ("off", Some(false))] {
            let (host, dir, opens, _) = seam_host(tag, consent);
            host.on_ptt_edge(press()).unwrap();
            wait_on(&host, |s| s.last_outcome == Some(Outcome::MicConsentOff));
            host.on_ptt_edge(release()).unwrap();
            assert_eq!(opens.load(Ordering::SeqCst), 0, "{tag}");
            assert_eq!(
                host.stop_for_exit(Duration::from_secs(5)),
                StopOutcome::Stopped
            );
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn the_device_is_opened_once_after_consent_and_closed_on_exit() {
        let (host, dir, opens, closes) = seam_host("consented", Some(true));
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.state == StatusState::Listening);
        assert_eq!(opens.load(Ordering::SeqCst), 1);
        assert_eq!(closes.load(Ordering::SeqCst), 0);
        // App exit while the key is still held: the device is released.
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        assert_eq!(closes.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn revoking_persisted_consent_refuses_the_next_press_without_opening() {
        let (host, dir, opens, _) = seam_host("revoked", Some(true));
        crate::settings::set_voice_mic_consent(&dir, false, false).unwrap();
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.last_outcome == Some(Outcome::MicConsentOff));
        assert_eq!(opens.load(Ordering::SeqCst), 0);
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn native_open_states_map_to_the_existing_poll_results() {
        use kohbor_audio_native::capture_core::OpenState;
        assert_eq!(map_open(OpenState::Pending), OpenPoll::Pending);
        assert_eq!(map_open(OpenState::Ready), OpenPoll::Ready);
        assert_eq!(map_open(OpenState::Missing), OpenPoll::Missing);
        assert_eq!(map_open(OpenState::Denied), OpenPoll::Denied);
    }

    #[test]
    fn the_microphone_never_opens_while_the_providers_are_unavailable() {
        let dir = std::env::temp_dir().join(format!("kohbor-voice-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::settings::set_voice_mic_consent(&dir, true, true).unwrap();
        let opens = Arc::new(AtomicU32::new(0));
        let o = opens.clone();
        let host = VoiceHost::start_default_with(
            dir.clone(),
            Arc::new(TurnGate::default()),
            Providers::Unavailable,
            Box::new(move || {
                o.fetch_add(1, Ordering::SeqCst);
                DynCapture::new(UnavailableCapture)
            }),
        );
        host.on_ptt_edge(press()).unwrap();
        let status = wait_on(&host, |s| s.last_outcome == Some(Outcome::Failed));
        assert_eq!(opens.load(Ordering::SeqCst), 0);
        assert_eq!(status.state, StatusState::Unavailable);
        assert_eq!(status.providers, Providers::Unavailable);
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_unavailable_opener_keeps_the_old_default_failure() {
        let dir = std::env::temp_dir().join(format!("kohbor-voice-unav-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::settings::set_voice_mic_consent(&dir, true, true).unwrap();
        let host = VoiceHost::start_default_with(
            dir.clone(),
            Arc::new(TurnGate::default()),
            Providers::Unavailable,
            Box::new(|| DynCapture::new(UnavailableCapture)),
        );
        host.on_ptt_edge(press()).unwrap();
        let status = wait_on(&host, |s| s.last_outcome == Some(Outcome::Failed));
        assert_eq!(status.failure_stage, Some("capture"));
        assert_eq!(status.failure_kind, Some("device_missing"));
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    struct ReadyMic {
        closes: Arc<AtomicU32>,
        closed: bool,
    }
    impl CaptureDevice for ReadyMic {
        fn poll_open(&mut self) -> OpenPoll {
            OpenPoll::Ready
        }
        fn read(&mut self, out: &mut [i16]) -> usize {
            let n = out.len().min(160);
            out[..n].fill(5);
            n
        }
        fn close(&mut self) {
            if !self.closed {
                self.closed = true;
                self.closes.fetch_add(1, Ordering::SeqCst);
            }
        }
    }
    struct SecretStt;
    impl SttProvider for SecretStt {
        fn transcribe(&mut self, _: &mut PcmHandoff) -> SttReply {
            SttReply::Transcript(Transcript::new(SECRET.to_string()))
        }
    }
    struct SecretAnswer;
    impl AnswerProvider for SecretAnswer {
        fn answer(&mut self, _: &Transcript, _: &dyn Fn() -> bool) -> AnswerReply {
            AnswerReply::Answer(AnswerText::new("en".into(), vec![SECRET.to_string()]))
        }
    }
    struct QuietTts;
    impl TtsProvider for QuietTts {
        fn readiness(&self) -> TtsReadiness {
            TtsReadiness::Ready
        }
        fn synthesize(&mut self, _: &str, _: &str, _: &dyn Fn() -> bool) -> TtsReply {
            TtsReply::Clause(PcmClause {
                sample_rate: 24_000,
                samples: vec![1; 3],
            })
        }
    }

    fn ready_host(clock: Arc<AtomicU64>, closes: Arc<AtomicU32>, gate: Arc<TurnGate>) -> VoiceHost {
        let (now_clock, pipe_clock) = (clock.clone(), clock);
        VoiceHost::start_with(
            HostDeps {
                now: Arc::new(move || now_clock.load(Ordering::SeqCst)),
                mic_consent: Box::new(|| true),
                gate,
                providers: Providers::Configured,
                config: WorkerConfig {
                    queue_capacity: 16,
                    poll_interval: Duration::ZERO,
                },
            },
            move |observer| {
                VoicePipeline::new(PipelineParts {
                    open_device: Box::new(move || ReadyMic {
                        closes: closes.clone(),
                        closed: false,
                    }),
                    stt: SecretStt,
                    answer: SecretAnswer,
                    tts: QuietTts,
                    sink: Box::new(DiscardSink),
                    observer,
                    clock: Box::new(move || pipe_clock.load(Ordering::SeqCst)),
                    config: PipelineConfig {
                        stt: SttConfig { timeout_ms: 1_000 },
                        tts: TtsConfig {
                            clause_timeout_ms: 1_000,
                        },
                        answer_timeout_ms: 1_000,
                    },
                })
            },
        )
    }

    fn wait_on(host: &VoiceHost, done: impl Fn(&VoiceStatusReply) -> bool) -> VoiceStatusReply {
        let start = Instant::now();
        loop {
            let status = host.status(true, true);
            if done(&status) {
                return status;
            }
            assert!(start.elapsed() < GUARD, "timed out; last {status:?}");
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_full_turn_leaves_no_speech_or_text_in_the_status() {
        let (clock, closes, gate) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU32::new(0)),
            Arc::new(TurnGate::default()),
        );
        let host = ready_host(clock.clone(), closes.clone(), gate.clone());
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.state == StatusState::Listening);
        assert!(!gate.is_idle(), "a started turn marks the pipeline busy");
        clock.store(1_000, Ordering::SeqCst);
        host.on_ptt_edge(release()).unwrap();
        let status = wait_on(&host, |s| s.last_outcome == Some(Outcome::Completed));
        assert!(gate.is_idle());
        let dump = format!("{status:?} {}", serde_json::to_string(&status).unwrap());
        assert!(!dump.contains("ZZ"), "{dump}");
        let json = serde_json::to_value(&status).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "failure_kind",
                "failure_stage",
                "last_outcome",
                "mic_consent",
                "providers",
                "ptt_registered",
                "state"
            ]
        );
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn revoking_consent_ends_a_held_turn_and_closes_the_mic() {
        let (clock, closes, gate) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU32::new(0)),
            Arc::new(TurnGate::default()),
        );
        let host = ready_host(clock, closes.clone(), gate);
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.state == StatusState::Listening);
        host.on_consent_revoked();
        wait_on(&host, |s| s.last_outcome == Some(Outcome::Cancelled));
        assert_eq!(closes.load(Ordering::SeqCst), 1);
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn exit_is_bounded_when_the_worker_is_stuck_opening_the_device() {
        let (gate_tx, gate_rx) = channel::<()>();
        let (entered_tx, entered_rx) = channel::<()>();
        let clock = Arc::new(AtomicBool::new(true));
        let flag = clock.clone();
        let host = VoiceHost::start_with(
            HostDeps {
                now: Arc::new(|| 0),
                mic_consent: Box::new(move || flag.load(Ordering::SeqCst)),
                gate: Arc::new(TurnGate::default()),
                providers: Providers::Unavailable,
                config: WorkerConfig {
                    queue_capacity: 4,
                    poll_interval: Duration::ZERO,
                },
            },
            move |observer| {
                VoicePipeline::new(PipelineParts {
                    open_device: Box::new(move || {
                        let _ = entered_tx.send(());
                        let _ = gate_rx.recv_timeout(GUARD);
                        UnavailableCapture
                    }),
                    stt: UnavailableStt,
                    answer: UnavailableAnswer,
                    tts: UnavailableTts,
                    sink: Box::new(DiscardSink),
                    observer,
                    clock: Box::new(|| 0),
                    config: PipelineConfig {
                        stt: SttConfig { timeout_ms: 1_000 },
                        tts: TtsConfig {
                            clause_timeout_ms: 1_000,
                        },
                        answer_timeout_ms: 1_000,
                    },
                })
            },
        );
        host.on_ptt_edge(press()).unwrap();
        entered_rx.recv_timeout(GUARD).unwrap();
        let started = Instant::now();
        assert_eq!(
            host.stop_for_exit(Duration::from_millis(50)),
            StopOutcome::TimedOut
        );
        assert!(started.elapsed() < Duration::from_secs(5));
        // Not killed: once the device call returns the worker ends and a later call collects it.
        gate_tx.send(()).unwrap();
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }
}

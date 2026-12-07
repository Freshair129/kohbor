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

use super::last_turn::{LastTurn, LastTurnCell, TapAnswer, TapStt, TapTts};
use super::sink::{ClauseTx, EngineClauseSink};
use super::worker::{
    spawn, CancelKind, SendError, StopOutcome, VoiceEvent, VoiceWorker, WorkerConfig, WorkerDeps,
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

/// Default timeouts, owner-confirmed (adopted PM recommendation, 2026-12-05; DEC-MODELS in
/// docs/governance/DECISION-LOG.md), adjustable. The unavailable stubs never use them; the real
/// values arrive with `voice-sidecars.json`.
const DEFAULT_STT_TIMEOUT_MS: Millis = 5_000;
/// TTS first audio.
const DEFAULT_TTS_CLAUSE_TIMEOUT_MS: Millis = 3_000;
/// Answer total (first token 3 s is the sidecar's own limit).
const DEFAULT_ANSWER_TIMEOUT_MS: Millis = 6_000;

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

/// What the status says about the providers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Providers {
    Unavailable,
    /// Set only while the launcher has verified that both sidecars start; never by default.
    Configured,
}

/// Live, shared view of the providers. Written by the launcher gate, read by the status.
#[derive(Clone, Debug)]
pub(crate) struct ProvidersCell(Arc<std::sync::atomic::AtomicBool>);

impl ProvidersCell {
    pub(crate) fn new(initial: Providers) -> Self {
        Self(Arc::new(std::sync::atomic::AtomicBool::new(
            initial == Providers::Configured,
        )))
    }
    pub(crate) fn get(&self) -> Providers {
        if self.0.load(std::sync::atomic::Ordering::SeqCst) {
            Providers::Configured
        } else {
            Providers::Unavailable
        }
    }
    pub(crate) fn set(&self, providers: Providers) {
        self.0.store(
            providers == Providers::Configured,
            std::sync::atomic::Ordering::SeqCst,
        );
    }
}

/// The microphone opener behind the launcher: on a consented press it asks the launcher to make
/// sure both sidecars start (lazy start, bounded wait), publishes the honest result and opens the
/// real device only when they do. Otherwise the pipeline gets the missing-device stub, so the
/// microphone is never touched without usable providers. The caller guarantees the press already
/// passed the consent check.
pub(crate) fn gated_opener(
    launcher: super::launcher::SharedLauncher,
    cell: ProvidersCell,
    mut open: Box<dyn FnMut() -> DynCapture + Send>,
) -> impl FnMut() -> DynCapture + Send {
    move || {
        let ready = lock(&launcher).ensure_ready(true);
        cell.set(if ready {
            Providers::Configured
        } else {
            Providers::Unavailable
        });
        if ready {
            open()
        } else {
            DynCapture::new(UnavailableCapture)
        }
    }
}

/// Closed state names. No generation, no audio, no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StatusState {
    /// The worker is not running (never started, spawn failed or stopped for exit).
    Stopped,
    /// Idle and the providers are the unavailable stubs.
    Unavailable,
    /// Idle with providers the launcher verified.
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
    /// Whether the local answer provider is `ready` (a bounded probe succeeded) or not.
    pub(crate) answer: super::answer::AnswerAvailability,
    /// The persisted `voice_mic_consent`, read when the status is asked for.
    pub(crate) mic_consent: bool,
    pub(crate) ptt_registered: bool,
    pub(crate) last_outcome: Option<Outcome>,
    pub(crate) failure_stage: Option<&'static str>,
    pub(crate) failure_kind: Option<&'static str>,
    /// Closed state of the speech-to-text model: `cold` (nothing running), `loading`, `ready`.
    /// Learned from silent warm-up requests and real turns; never from the microphone.
    pub(crate) stt_model: super::worker::SttModel,
    /// Closed state of the text-to-speech model, learned from a tiny discarded synthesis (never
    /// played, never stored) and real turns.
    pub(crate) tts_model: super::worker::TtsModel,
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
    stt_model: super::worker::SttModel,
    tts_model: super::worker::TtsModel,
}

/// Everything the host needs that is not a provider; tests inject time and consent.
pub(crate) struct HostDeps {
    pub(crate) now: Arc<dyn Fn() -> Millis + Send + Sync>,
    /// Re-read by the worker on every press: the persisted `voice_mic_consent`.
    pub(crate) mic_consent: Box<dyn Fn() -> bool + Send>,
    pub(crate) gate: Arc<TurnGate>,
    pub(crate) providers: ProvidersCell,
    /// The speech output (cut on every press, preemption source). None: no audio output.
    pub(crate) output: Option<Arc<dyn ClauseTx>>,
    pub(crate) config: WorkerConfig,
}

/// The local Ollama provider with the closed context projection; None when its config is refused.
fn ollama_provider(
    config: &super::config::VoiceSidecarConfig,
    mut source: Box<dyn super::answer::ContextSource>,
) -> Option<Box<dyn kohbor_voice::answer::AnswerProvider + Send>> {
    use super::answer::{ollama_config, project};
    use kohbor_voice::ollama::OllamaAnswer;
    let clock = Instant::now();
    let t = config.timeouts;
    OllamaAnswer::new(
        ollama_config(
            config.ollama_addr,
            Some(&config.ollama_model),
            t.ollama_connect_ms,
            t.ollama_first_byte_ms,
            t.ollama_total_ms,
        ),
        Box::new(move || Some(project(source.facts().as_ref()))),
        Box::new(move || clock.elapsed().as_millis() as Millis),
    )
    .ok()
    .map(|p| Box::new(p) as Box<dyn kohbor_voice::answer::AnswerProvider + Send>)
}

pub(crate) struct VoiceHost {
    worker: Mutex<Option<VoiceWorker>>,
    view: Arc<Mutex<View>>,
    providers: ProvidersCell,
    /// What the providers read as when the host was built; consent being granted again restores it.
    restore: Providers,
    /// The local-only last-turn panel data (demo mode). Never part of `status`.
    last_turn: LastTurnCell,
    output: Option<Arc<dyn ClauseTx>>,
    /// Probe-backed availability of the local answer model; None: no answer provider configured.
    answer: Option<Arc<super::answer::AnswerGate>>,
    /// Manual advice (ADVICE-001): its own provider behind the same gate; unconfigured by default.
    advice: Arc<super::manual_advice::AdviceHost>,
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

    /// Production entry: with a valid `voice-sidecars.json` the host runs the local sidecar
    /// providers behind the launcher gate; with none (or an invalid one) it is exactly
    /// `start_default` (unavailable, nothing started).
    pub(crate) fn start_from_data_dir(
        dir: PathBuf,
        gate: Arc<TurnGate>,
        output: Option<Arc<dyn ClauseTx>>,
        live: Option<super::live_context::SnapshotReader>,
    ) -> Self {
        match super::config::load(&dir) {
            Ok(config) => Self::start_launched(dir, gate, config, output, live),
            Err(_) => Self::start_default(dir, gate),
        }
    }

    /// Real sidecar providers. Nothing starts here: the launcher starts the sidecars on the
    /// first consented press, and the providers start their own child lazily on first use.
    pub(crate) fn start_launched(
        settings_dir: PathBuf,
        gate: Arc<TurnGate>,
        config: super::config::VoiceSidecarConfig,
        output: Option<Arc<dyn ClauseTx>>,
        live: Option<super::live_context::SnapshotReader>,
    ) -> Self {
        use super::answer::{AnswerGate, ContextSource, GatedAnswer, NoLiveState, TcpModelProbe};
        use super::live_context::LiveStateSource;
        use kohbor_voice::answer::AnswerProvider;
        use kohbor_voice::sidecar::{SidecarConfig, SidecarStt};
        use kohbor_voice::tts_sidecar::SidecarTts;
        // Configured, not started: a valid `voice-sidecars.json` is loaded and nothing has failed.
        // The sidecars start on the first consented press; if that start fails the gate flips the
        // cell to `Unavailable` and the status says so. Showing "unavailable" before any press
        // was wrong (the owner saw "not installed" with everything configured).
        let cell = ProvidersCell::new(Providers::Configured);
        let last_turn = LastTurnCell::new(super::last_turn::demo_mode());
        let tap = last_turn.clone();
        let origin = Instant::now();
        // The answer gate: a bounded probe of the local model server, cached, never on the press
        // path. Config already guarantees loopback; if the gate still refuses, stay on defaults.
        let Ok(answer_gate) = AnswerGate::new(
            config.ollama_addr,
            &config.ollama_model,
            Arc::new(move || origin.elapsed().as_millis() as Millis),
            Box::new(TcpModelProbe),
        ) else {
            return Self::start_default(settings_dir, gate);
        };
        let answer_gate = Arc::new(answer_gate);
        // Manual advice: a second local provider behind the same gate, with the same closed context
        // projection as the voice turn. It is built here and runs only when a request arrives.
        let advice = {
            let source: Box<dyn ContextSource> = match live.clone() {
                Some(read) => Box::new(LiveStateSource::new(read)),
                None => Box::new(NoLiveState),
            };
            match ollama_provider(&config, source) {
                Some(inner) => {
                    super::manual_advice::AdviceHost::new(super::manual_advice::ManualAdvice::new(
                        GatedAnswer::new(Arc::clone(&answer_gate), inner),
                    ))
                }
                None => super::manual_advice::AdviceHost::unconfigured(),
            }
        };
        // First probe runs on its own thread now so the status can turn ready without a press.
        let _ = answer_gate.availability();
        let pipeline_gate = Arc::clone(&answer_gate);
        let launcher: super::launcher::SharedLauncher =
            Arc::new(Mutex::new(super::launcher::Launcher::new(
                Some(config.clone()),
                false,
                Box::new(super::launcher::StdSpawner),
                Box::new(move || origin.elapsed().as_millis() as u64),
                Box::new(|ms| std::thread::sleep(Duration::from_millis(ms))),
            )));
        let gated = gated_opener(launcher, cell.clone(), production_opener());
        let deps = HostDeps {
            now: Arc::new(move || origin.elapsed().as_millis() as Millis),
            mic_consent: Box::new(move || crate::settings::voice_mic_consent(&settings_dir)),
            gate,
            providers: cell,
            output: output.clone(),
            config: WorkerConfig::default(),
        };
        let to_cfg = |spec: &super::config::SidecarSpec| SidecarConfig {
            program: spec.program.clone(),
            args: spec.args.iter().map(std::ffi::OsString::from).collect(),
        };
        Self::start_with_last_turn(deps, last_turn, move |observer| {
            let gated = gated;
            let clock = Instant::now();
            let tts_clock = Instant::now();
            VoicePipeline::new(PipelineParts {
                open_device: Box::new(gated),
                stt: TapStt::new(
                    SidecarStt::new(
                        to_cfg(&config.stt),
                        config.timeouts.stt_ms,
                        Box::new(move || clock.elapsed().as_millis() as Millis),
                    ),
                    tap.clone(),
                ),
                answer: {
                    let source: Box<dyn ContextSource> = match live {
                        // Live state through the existing read model; without a reader
                        // (tests) nothing is known.
                        Some(read) => Box::new(LiveStateSource::new(read)),
                        None => Box::new(NoLiveState),
                    };
                    let inner: Box<dyn AnswerProvider + Send> = ollama_provider(&config, source)
                        .unwrap_or_else(|| Box::new(UnavailableAnswer));
                    TapAnswer::new(GatedAnswer::new(pipeline_gate, inner), tap.clone())
                },
                tts: TapTts::new(
                    SidecarTts::new(
                        to_cfg(&config.tts),
                        config.timeouts.tts_clause_ms,
                        Box::new(move || tts_clock.elapsed().as_millis() as Millis),
                    ),
                    tap,
                ),
                sink: match output {
                    Some(tx) => Box::new(EngineClauseSink::new(tx)),
                    None => Box::new(DiscardSink),
                },
                observer,
                clock: Box::new(move || origin.elapsed().as_millis() as Millis),
                config: PipelineConfig {
                    stt: SttConfig {
                        timeout_ms: config.timeouts.stt_ms,
                    },
                    tts: TtsConfig {
                        clause_timeout_ms: config.timeouts.tts_clause_ms,
                    },
                    answer_timeout_ms: config.timeouts.answer_ms,
                },
            })
        })
        .with_answer_gate(answer_gate)
        .with_advice(advice)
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
            providers: ProvidersCell::new(providers),
            output: None,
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
                        timeout_ms: DEFAULT_STT_TIMEOUT_MS,
                    },
                    tts: TtsConfig {
                        clause_timeout_ms: DEFAULT_TTS_CLAUSE_TIMEOUT_MS,
                    },
                    answer_timeout_ms: DEFAULT_ANSWER_TIMEOUT_MS,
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
        Self::start_with_last_turn(deps, LastTurnCell::disabled(), build)
    }

    /// As `start_with`, with the last-turn cell the pipeline's providers write to (the same cell
    /// the caller wrapped them with). A press that starts a turn clears it.
    pub(crate) fn start_with_last_turn<D, S, A, T, F>(
        deps: HostDeps,
        last_turn: LastTurnCell,
        build: F,
    ) -> Self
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
            output,
            config,
        } = deps;
        let view = Arc::new(Mutex::new(View {
            state: idle_state(providers.get()),
            last_outcome: None,
            failure_stage: None,
            failure_kind: None,
            stt_model: super::worker::SttModel::Cold,
            tts_model: super::worker::TtsModel::Cold,
        }));
        let event_view = Arc::clone(&view);
        let event_providers = providers.clone();
        let event_last = last_turn.clone();
        let events: Arc<dyn Fn(VoiceEvent) + Send + Sync> = Arc::new(move |event| {
            apply_event(&event_view, &gate, &event_providers, &event_last, event)
        });
        let worker = spawn(
            WorkerDeps {
                now,
                mic_consent,
                events,
                config,
                preempt_source: output.clone().map(|tx| {
                    Arc::new(move || tx.take_preempt()) as Arc<dyn Fn() -> u8 + Send + Sync>
                }),
            },
            build,
        )
        .ok();
        if worker.is_none() {
            lock(&view).state = StatusState::Stopped;
        }
        let restore = providers.get();
        Self {
            worker: Mutex::new(worker),
            view,
            restore,
            last_turn,
            providers,
            output,
            answer: None,
            advice: Arc::new(super::manual_advice::AdviceHost::unconfigured()),
        }
    }

    pub(crate) fn with_advice(mut self, advice: super::manual_advice::AdviceHost) -> Self {
        self.advice = Arc::new(advice);
        self
    }

    pub(crate) fn advice(&self) -> Arc<super::manual_advice::AdviceHost> {
        Arc::clone(&self.advice)
    }

    /// Attach the answer availability gate (read by the status).
    pub(crate) fn with_answer_gate(mut self, gate: Arc<super::answer::AnswerGate>) -> Self {
        self.answer = Some(gate);
        self
    }

    /// The closed status. `mic_consent` and `ptt_registered` are read by the caller.
    pub(crate) fn status(&self, mic_consent: bool, ptt_registered: bool) -> VoiceStatusReply {
        let view = lock(&self.view);
        // An idle host follows the providers as they read now (a revoked consent publishes
        // "unavailable", granting it again restores the build's own answer).
        let state = match view.state {
            StatusState::Unavailable | StatusState::Idle => idle_state(self.providers.get()),
            busy => busy,
        };
        VoiceStatusReply {
            state,
            providers: self.providers.get(),
            answer: self
                .answer
                .as_ref()
                .map_or(super::answer::AnswerAvailability::Unavailable, |g| {
                    g.availability()
                }),
            mic_consent,
            ptt_registered,
            last_outcome: view.last_outcome,
            failure_stage: view.failure_stage,
            failure_kind: view.failure_kind,
            stt_model: view.stt_model,
            tts_model: view.tts_model,
        }
    }

    /// The last turn for the control window: `None` outside demo mode or before any press.
    pub(crate) fn last_turn(&self) -> Option<LastTurn> {
        self.last_turn.snapshot()
    }

    /// Consent was granted again: undo the "unavailable" that a revocation published, so the
    /// status does not claim the build lacks the voice parts. No device and no sidecar is touched.
    pub(crate) fn on_consent_granted(&self) {
        self.providers.set(self.restore);
        self.warm_models();
    }

    /// Ask the worker to start the STT and TTS sidecars and load their models now, so the first
    /// press and the first spoken answer are not the ones that wait 10-20 s. Sends only a message:
    /// no device is opened here or by the warm-up (silent STT requests, one discarded Thai word
    /// for TTS, never played or stored), the worker re-reads consent itself, and stub providers
    /// have nothing to warm. Safe to call at startup and after a consent grant.
    pub(crate) fn warm_models(&self) {
        if let Some(worker) = lock(&self.worker).as_ref() {
            let _ = worker.warm();
        }
    }

    /// Thin adapter: a push-to-talk press becomes `press`, a release becomes `release`. The
    /// worker stamps the edges itself and re-reads consent on every press.
    pub(crate) fn on_ptt_edge(&self, edge: PttEdge) -> Result<(), SendError> {
        // A new press cuts any speech at once (VOICE-006): an atomic bump, never a wait.
        if matches!(edge, PttEdge::Press { .. }) {
            if let Some(output) = &self.output {
                output.cancel();
            }
        }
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
        // The providers are no longer usable for the user: say so at once (no lock taken).
        self.providers.set(Providers::Unavailable);
        {
            let mut view = lock(&self.view);
            view.stt_model = super::worker::SttModel::Cold;
            view.tts_model = super::worker::TtsModel::Cold;
        }
        if let Some(output) = &self.output {
            output.cancel();
        }
        if let Some(worker) = lock(&self.worker).as_ref() {
            let _ = worker.release();
            // Stop warming and release the sidecar (the worker also re-checks consent itself).
            let _ = worker.cool();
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

fn apply_event(
    view: &Mutex<View>,
    gate: &TurnGate,
    providers: &ProvidersCell,
    last_turn: &LastTurnCell,
    event: VoiceEvent,
) {
    let idle = idle_state(providers.get());
    let mut view = lock(view);
    let finish = |view: &mut View, outcome: Outcome| {
        view.state = idle;
        view.last_outcome = Some(outcome);
        view.failure_stage = None;
        view.failure_kind = None;
        gate.set_busy(false);
    };
    match event {
        VoiceEvent::Preparing => {
            last_turn.begin_turn();
            active(&mut view, gate, StatusState::Preparing)
        }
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
        VoiceEvent::SttModel(model) => view.stt_model = model,
        VoiceEvent::TtsModel(model) => view.tts_model = model,
        // A finished turn proves the model is loaded.
        VoiceEvent::Completed => {
            view.stt_model = super::worker::SttModel::Ready;
            view.tts_model = super::worker::TtsModel::Ready;
            finish(&mut view, Outcome::Completed)
        }
        VoiceEvent::Cancelled(kind) => {
            if kind == CancelKind::ShortInput {
                last_turn.mark_short_input();
            }
            finish(&mut view, Outcome::Cancelled)
        }
        VoiceEvent::Failed { stage, kind } => {
            finish(&mut view, Outcome::Failed);
            if matches!(stage, FailureStage::Tts) {
                // A failed TTS stage ends the sidecar the same way: not loaded now.
                view.tts_model = super::worker::TtsModel::Cold;
            }
            if matches!(stage, FailureStage::Stt) {
                // A failed STT stage ends the sidecar (timeout, terminal state): not loaded now.
                view.stt_model = super::worker::SttModel::Cold;
            }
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
        #[allow(dead_code)] // test rig keeps the shared clock handle for tests that advance time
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
                providers: ProvidersCell::new(Providers::Unavailable),
                output: None,
                config: WorkerConfig {
                    queue_capacity: 16,
                    poll_interval: Duration::ZERO,
                    ..WorkerConfig::default()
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
        #[allow(dead_code)]
        // counter handle is held for symmetry with `closes`; open count is read via the rig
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
        fn warm(&mut self) -> Option<kohbor_voice::stt::Warmth> {
            Some(kohbor_voice::stt::Warmth::Ready)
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
        fn warm(&mut self) -> Option<kohbor_voice::stt::Warmth> {
            Some(kohbor_voice::stt::Warmth::Ready)
        }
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
                providers: ProvidersCell::new(Providers::Configured),
                output: None,
                config: WorkerConfig {
                    queue_capacity: 16,
                    poll_interval: Duration::ZERO,
                    ..WorkerConfig::default()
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
    fn warming_turns_the_status_model_ready_without_a_press_and_revoking_consent_resets_it() {
        use crate::voice::worker::SttModel;
        let (clock, closes, gate) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU32::new(0)),
            Arc::new(TurnGate::default()),
        );
        let host = ready_host(clock, closes.clone(), gate.clone());
        assert_eq!(host.status(true, true).stt_model, SttModel::Cold);
        host.on_consent_granted();
        let status = wait_on(&host, |s| s.stt_model == SttModel::Ready);
        assert_eq!(status.state, StatusState::Idle, "a warm-up is not a turn");
        assert!(gate.is_idle(), "a warm-up never marks the pipeline busy");
        assert_eq!(status.last_outcome, None);
        assert_eq!(
            closes.load(Ordering::SeqCst),
            0,
            "no device was opened or closed"
        );
        host.on_consent_revoked();
        assert_eq!(host.status(false, true).stt_model, SttModel::Cold);
        // Closed values only: the serialised word is one of the three.
        let json = serde_json::to_value(host.status(false, true)).unwrap();
        assert_eq!(json["stt_model"], "cold");
    }

    #[test]
    fn warming_turns_the_tts_model_ready_too_and_revoking_consent_resets_both() {
        use crate::voice::worker::TtsModel;
        let (clock, closes, gate) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU32::new(0)),
            Arc::new(TurnGate::default()),
        );
        let host = ready_host(clock, closes.clone(), gate.clone());
        assert_eq!(host.status(true, true).tts_model, TtsModel::Cold);
        host.on_consent_granted();
        let status = wait_on(&host, |s| s.tts_model == TtsModel::Ready);
        assert_eq!(status.state, StatusState::Idle, "a warm-up is not a turn");
        assert!(gate.is_idle());
        assert_eq!(status.last_outcome, None);
        assert_eq!(closes.load(Ordering::SeqCst), 0, "no device was opened");
        host.on_consent_revoked();
        let after = host.status(false, true);
        assert_eq!(
            (after.stt_model, after.tts_model),
            (TtsModel::Cold, TtsModel::Cold)
        );
        let json = serde_json::to_value(host.status(false, true)).unwrap();
        assert_eq!(json["tts_model"], "cold");
    }

    #[test]
    fn the_tts_model_follows_events_and_turn_outcomes() {
        use crate::voice::worker::TtsModel;
        let view = Mutex::new(View {
            state: StatusState::Idle,
            last_outcome: None,
            failure_stage: None,
            failure_kind: None,
            stt_model: TtsModel::Cold,
            tts_model: TtsModel::Cold,
        });
        let gate = TurnGate::default();
        let providers = ProvidersCell::new(Providers::Configured);
        let cell = LastTurnCell::new(false);
        let apply = |event| apply_event(&view, &gate, &providers, &cell, event);
        apply(VoiceEvent::TtsModel(TtsModel::Loading));
        assert_eq!(lock(&view).tts_model, TtsModel::Loading);
        assert_eq!(
            lock(&view).stt_model,
            TtsModel::Cold,
            "the two are separate"
        );
        apply(VoiceEvent::TtsModel(TtsModel::Ready));
        assert_eq!(lock(&view).tts_model, TtsModel::Ready);
        // A failure at another stage leaves a loaded model loaded; a TTS failure means it is not.
        apply(VoiceEvent::Failed {
            stage: FailureStage::Stt,
            kind: FailureKind::Unavailable,
        });
        assert_eq!(lock(&view).tts_model, TtsModel::Ready);
        apply(VoiceEvent::Failed {
            stage: FailureStage::Tts,
            kind: FailureKind::Timeout,
        });
        assert_eq!(lock(&view).tts_model, TtsModel::Cold);
        // A completed turn spoke through the sidecar: both models are proven.
        apply(VoiceEvent::Completed);
        assert_eq!(lock(&view).tts_model, TtsModel::Ready);
        assert_eq!(lock(&view).stt_model, TtsModel::Ready);
    }

    #[test]
    fn the_status_model_follows_turn_outcomes() {
        use crate::voice::worker::SttModel;
        let view = Mutex::new(View {
            state: StatusState::Idle,
            last_outcome: None,
            failure_stage: None,
            failure_kind: None,
            stt_model: SttModel::Cold,
            tts_model: SttModel::Cold,
        });
        let gate = TurnGate::default();
        let providers = ProvidersCell::new(Providers::Configured);
        let cell = LastTurnCell::new(false);
        let apply = |event| apply_event(&view, &gate, &providers, &cell, event);
        apply(VoiceEvent::SttModel(SttModel::Loading));
        assert_eq!(lock(&view).stt_model, SttModel::Loading);
        apply(VoiceEvent::SttModel(SttModel::Ready));
        assert_eq!(lock(&view).stt_model, SttModel::Ready);
        // A failure at another stage leaves a loaded model loaded; an STT failure means it is not.
        apply(VoiceEvent::Failed {
            stage: FailureStage::Tts,
            kind: FailureKind::Unavailable,
        });
        assert_eq!(lock(&view).stt_model, SttModel::Ready);
        apply(VoiceEvent::Failed {
            stage: FailureStage::Stt,
            kind: FailureKind::Timeout,
        });
        assert_eq!(lock(&view).stt_model, SttModel::Cold);
        apply(VoiceEvent::Completed);
        assert_eq!(
            lock(&view).stt_model,
            SttModel::Ready,
            "a real turn proves the model"
        );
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
                "answer",
                "failure_kind",
                "failure_stage",
                "last_outcome",
                "mic_consent",
                "providers",
                "ptt_registered",
                "state",
                "stt_model",
                "tts_model"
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
                providers: ProvidersCell::new(Providers::Unavailable),
                output: None,
                config: WorkerConfig {
                    queue_capacity: 4,
                    poll_interval: Duration::ZERO,
                    ..WorkerConfig::default()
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

    // ---- S7: launcher-gated providers ----

    use crate::voice::config::{SidecarSpec, Timeouts, VoiceSidecarConfig};
    use crate::voice::launcher::{ChildProc, Launcher, SpawnFailed, Spawner, HEALTH_POLL_MS};

    struct LiveChild;
    impl ChildProc for LiveChild {
        fn is_alive(&mut self) -> bool {
            true
        }
        fn kill(&mut self) {}
    }
    struct CountingSpawner {
        spawns: Arc<AtomicU32>,
        fail: bool,
    }
    impl Spawner for CountingSpawner {
        fn spawn(
            &mut self,
            _: crate::voice::config::Role,
            _: &SidecarSpec,
        ) -> Result<Box<dyn ChildProc>, SpawnFailed> {
            self.spawns.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err(SpawnFailed)
            } else {
                Ok(Box::new(LiveChild))
            }
        }
    }

    fn launcher_config() -> VoiceSidecarConfig {
        let spec = || SidecarSpec {
            program: PathBuf::from("x"),
            args: vec![],
        };
        VoiceSidecarConfig {
            stt: spec(),
            tts: spec(),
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

    /// Host with fake providers whose microphone opener sits behind the launcher gate.
    fn gated_host(
        consent: bool,
        fail: bool,
        config: Option<VoiceSidecarConfig>,
    ) -> (VoiceHost, Arc<AtomicU32>, Arc<AtomicU32>) {
        let (spawns, opens) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let virtual_ms = Arc::new(AtomicU64::new(0));
        let (n, s) = (virtual_ms.clone(), virtual_ms);
        let launcher = Arc::new(Mutex::new(Launcher::new(
            config,
            false,
            Box::new(CountingSpawner {
                spawns: spawns.clone(),
                fail,
            }),
            Box::new(move || n.load(Ordering::SeqCst)),
            Box::new(move |ms| {
                s.fetch_add(ms.max(HEALTH_POLL_MS), Ordering::SeqCst);
            }),
        )));
        let cell = ProvidersCell::new(Providers::Unavailable);
        let o = opens.clone();
        let gated = gated_opener(
            launcher,
            cell.clone(),
            Box::new(move || {
                o.fetch_add(1, Ordering::SeqCst);
                DynCapture::new(ReadyMic {
                    closes: Arc::new(AtomicU32::new(0)),
                    closed: false,
                })
            }),
        );
        let clock = Arc::new(AtomicU64::new(0));
        let (now_clock, pipe_clock) = (clock.clone(), clock);
        let host = VoiceHost::start_with(
            HostDeps {
                now: Arc::new(move || now_clock.load(Ordering::SeqCst)),
                mic_consent: Box::new(move || consent),
                gate: Arc::new(TurnGate::default()),
                providers: cell,
                output: None,
                config: WorkerConfig {
                    queue_capacity: 16,
                    poll_interval: Duration::ZERO,
                    ..WorkerConfig::default()
                },
            },
            move |observer| {
                let gated = gated;
                VoicePipeline::new(PipelineParts {
                    open_device: Box::new(gated),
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
        );
        (host, spawns, opens)
    }

    #[test]
    fn healthy_sidecars_after_a_consented_press_make_the_providers_configured() {
        let (host, spawns, opens) = gated_host(true, false, Some(launcher_config()));
        assert_eq!(host.status(true, true).providers, Providers::Unavailable);
        assert_eq!(
            spawns.load(Ordering::SeqCst),
            0,
            "nothing starts at startup"
        );
        host.on_ptt_edge(press()).unwrap();
        let status = wait_on(&host, |s| s.state == StatusState::Listening);
        assert_eq!(status.providers, Providers::Configured);
        assert_eq!(spawns.load(Ordering::SeqCst), 2);
        assert_eq!(opens.load(Ordering::SeqCst), 1);
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn failing_sidecars_never_open_the_mic_and_status_stays_unavailable() {
        let (host, spawns, opens) = gated_host(true, true, Some(launcher_config()));
        host.on_ptt_edge(press()).unwrap();
        let status = wait_on(&host, |s| s.last_outcome == Some(Outcome::Failed));
        assert_eq!(status.providers, Providers::Unavailable);
        assert_eq!(status.state, StatusState::Unavailable);
        assert_eq!(opens.load(Ordering::SeqCst), 0);
        let first = spawns.load(Ordering::SeqCst);
        // Inside the backoff a second press does not spawn again.
        host.on_ptt_edge(release()).unwrap();
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.state == StatusState::Unavailable);
        assert_eq!(spawns.load(Ordering::SeqCst), first);
        assert_eq!(
            host.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn without_a_config_or_consent_nothing_is_spawned_and_the_mic_stays_closed() {
        for (consent, config) in [(true, None), (false, Some(launcher_config()))] {
            let (host, spawns, opens) = gated_host(consent, false, config);
            host.on_ptt_edge(press()).unwrap();
            let status = wait_on(&host, |s| s.last_outcome.is_some());
            assert_eq!(status.providers, Providers::Unavailable);
            assert_eq!(spawns.load(Ordering::SeqCst), 0);
            assert_eq!(opens.load(Ordering::SeqCst), 0);
            assert_eq!(
                host.stop_for_exit(Duration::from_secs(5)),
                StopOutcome::Stopped
            );
        }
    }

    // ---- S6: speech output hooks ----

    use crate::voice::sink::ClauseTx;

    #[derive(Default)]
    struct FakeOutput {
        cancels: AtomicU32,
        preempt: std::sync::atomic::AtomicU8,
    }
    impl ClauseTx for FakeOutput {
        fn clause(&self, _: u64, _: kohbor_audio::pcm::Pcm) -> bool {
            true
        }
        fn cancel(&self) {
            self.cancels.fetch_add(1, Ordering::SeqCst);
        }
        fn take_preempt(&self) -> u8 {
            self.preempt.swap(0, Ordering::SeqCst)
        }
    }

    fn output_host(output: Arc<FakeOutput>, consent: bool) -> VoiceHost {
        let clock = Arc::new(AtomicU64::new(0));
        let (now_clock, pipe_clock) = (clock.clone(), clock);
        VoiceHost::start_with(
            HostDeps {
                now: Arc::new(move || now_clock.load(Ordering::SeqCst)),
                mic_consent: Box::new(move || consent),
                gate: Arc::new(TurnGate::default()),
                providers: ProvidersCell::new(Providers::Unavailable),
                output: Some(output),
                config: WorkerConfig {
                    queue_capacity: 16,
                    poll_interval: Duration::ZERO,
                    ..WorkerConfig::default()
                },
            },
            move |observer| {
                VoicePipeline::new(PipelineParts {
                    open_device: Box::new(|| UnavailableCapture),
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
        )
    }

    #[test]
    fn every_press_and_a_consent_revocation_cut_speech_and_a_release_does_not() {
        for consent in [true, false] {
            let out = Arc::new(FakeOutput::default());
            let host = output_host(out.clone(), consent);
            host.on_ptt_edge(press()).unwrap();
            assert_eq!(out.cancels.load(Ordering::SeqCst), 1, "press cuts at once");
            host.on_ptt_edge(release()).unwrap();
            assert_eq!(out.cancels.load(Ordering::SeqCst), 1);
            host.on_ptt_edge(press()).unwrap();
            assert_eq!(out.cancels.load(Ordering::SeqCst), 2);
            host.on_consent_revoked();
            assert_eq!(out.cancels.load(Ordering::SeqCst), 3);
            assert_eq!(
                host.stop_for_exit(Duration::from_secs(5)),
                StopOutcome::Stopped
            );
        }
    }

    // ---- answer wiring: honest availability in the status ----

    use crate::voice::answer::{AnswerAvailability, AnswerGate, ModelProbe, ProbeOutcome};

    struct FixedProbe(ProbeOutcome);
    impl ModelProbe for FixedProbe {
        fn probe(&mut self, _: std::net::SocketAddr, _: &str, _: Duration) -> ProbeOutcome {
            self.0
        }
    }

    fn answer_gate(outcome: ProbeOutcome) -> Arc<AnswerGate> {
        Arc::new(
            AnswerGate::new(
                "127.0.0.1:11434".parse().unwrap(),
                "m",
                Arc::new(|| 0),
                Box::new(FixedProbe(outcome)),
            )
            .unwrap(),
        )
    }

    fn plain_host(dir_tag: &str) -> VoiceHost {
        let dir =
            std::env::temp_dir().join(format!("kohbor-voice-ans-{dir_tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        VoiceHost::start_default(dir, Arc::new(TurnGate::default()))
    }

    #[test]
    fn the_status_reports_answer_unavailable_without_a_gate_and_after_a_failed_probe() {
        let host = plain_host("none");
        assert_eq!(
            host.status(false, false).answer,
            AnswerAvailability::Unavailable
        );
        let gate = answer_gate(ProbeOutcome::Unreachable);
        gate.probe_blocking();
        let host = plain_host("fail").with_answer_gate(gate);
        assert_eq!(
            host.status(false, false).answer,
            AnswerAvailability::Unavailable
        );
    }

    /// Cross-language contract: the renderer parses exactly this shape (fixtures/voice-status-reply.json,
    /// read by apps/desktop/tests/voice-settings.test.ts). If the host adds or renames a status field this
    /// fails here, instead of the renderer silently showing "unknown" and disabling the consent switch.
    #[test]
    fn the_serialised_status_matches_the_shared_renderer_fixture() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../fixtures/voice-status-reply.json"
        ))
        .unwrap();
        let actual = serde_json::to_value(plain_host("fixture").status(false, false)).unwrap();
        assert_eq!(actual, fixture);
    }

    #[test]
    fn the_status_reports_answer_ready_only_after_a_successful_probe() {
        let gate = answer_gate(ProbeOutcome::Ready);
        let host = plain_host("ready").with_answer_gate(gate.clone());
        gate.probe_blocking();
        let json = serde_json::to_value(host.status(false, false)).unwrap();
        assert_eq!(json["answer"], "ready");
    }

    #[test]
    fn a_failed_answer_probe_changes_nothing_else_in_the_status() {
        let base = serde_json::to_value(plain_host("base").status(true, true)).unwrap();
        let gate = answer_gate(ProbeOutcome::ModelMissing);
        gate.probe_blocking();
        let with =
            serde_json::to_value(plain_host("with").with_answer_gate(gate).status(true, true))
                .unwrap();
        assert_eq!(base["answer"], "unavailable");
        let (mut a, mut b) = (base, with);
        a.as_object_mut().unwrap().remove("answer");
        b.as_object_mut().unwrap().remove("answer");
        assert_eq!(a, b);
    }

    #[test]
    fn the_status_with_a_ready_answer_carries_no_question_or_answer_text() {
        let gate = answer_gate(ProbeOutcome::Ready);
        gate.probe_blocking();
        let host = ready_host(
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU32::new(0)),
            Arc::new(TurnGate::default()),
        )
        .with_answer_gate(gate);
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.state == StatusState::Listening);
        let status = host.status(true, true);
        let dump = format!("{status:?} {}", serde_json::to_string(&status).unwrap());
        assert!(!dump.contains(SECRET), "{dump}");
        assert_eq!(status.answer, AnswerAvailability::Ready);
        host.stop_for_exit(Duration::from_secs(5));
    }

    // ---- demo feedback: honest configured status and the local last-turn panel ----

    use crate::voice::last_turn::{LastTurnCell, TapAnswer, TapStt, TapTts};

    fn tapped_host(cell: LastTurnCell, clock: Arc<AtomicU64>) -> VoiceHost {
        let (now_clock, pipe_clock) = (clock.clone(), clock);
        let tap = cell.clone();
        VoiceHost::start_with_last_turn(
            HostDeps {
                now: Arc::new(move || now_clock.load(Ordering::SeqCst)),
                mic_consent: Box::new(|| true),
                gate: Arc::new(TurnGate::default()),
                providers: ProvidersCell::new(Providers::Configured),
                output: None,
                config: WorkerConfig {
                    queue_capacity: 16,
                    poll_interval: Duration::ZERO,
                    ..WorkerConfig::default()
                },
            },
            cell,
            move |observer| {
                VoicePipeline::new(PipelineParts {
                    open_device: Box::new(|| ReadyMic {
                        closes: Arc::new(AtomicU32::new(0)),
                        closed: false,
                    }),
                    stt: TapStt::new(SecretStt, tap.clone()),
                    answer: TapAnswer::new(SecretAnswer, tap.clone()),
                    tts: TapTts::new(QuietTts, tap),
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

    fn full_turn(host: &VoiceHost, clock: &AtomicU64) -> VoiceStatusReply {
        host.on_ptt_edge(press()).unwrap();
        wait_on(host, |s| s.state == StatusState::Listening);
        clock.store(1_000, Ordering::SeqCst);
        host.on_ptt_edge(release()).unwrap();
        wait_on(host, |s| s.last_outcome == Some(Outcome::Completed))
    }

    #[test]
    fn the_last_turn_holds_text_and_figures_but_the_status_never_does() {
        let clock = Arc::new(AtomicU64::new(0));
        let host = tapped_host(LastTurnCell::new(true), clock.clone());
        assert_eq!(host.last_turn(), None, "nothing before the first press");
        let status = full_turn(&host, &clock);
        let turn = host.last_turn().expect("a turn happened");
        assert_eq!(turn.transcript.as_deref(), Some(SECRET));
        assert_eq!(turn.answer.as_deref(), Some(SECRET));
        assert!(turn.mic_ms.unwrap() > 0 && turn.peak_pct.is_some());
        assert!(turn.stt_ms.is_some() && turn.answer_ms.is_some());
        assert!(turn.tts_first_audio_ms.is_some());
        let dump = format!("{status:?} {}", serde_json::to_string(&status).unwrap());
        assert!(!dump.contains(SECRET), "{dump}");
        assert!(!format!("{turn:?}").contains(SECRET), "Debug is redacted");
        // The next press overwrites the turn.
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.state == StatusState::Listening);
        assert_eq!(host.last_turn().unwrap().transcript, None);
        host.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn a_disabled_cell_keeps_no_text_even_after_a_full_turn() {
        let clock = Arc::new(AtomicU64::new(0));
        let host = tapped_host(LastTurnCell::disabled(), clock.clone());
        full_turn(&host, &clock);
        assert_eq!(host.last_turn(), None);
        host.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn the_command_returns_none_outside_demo_mode_even_with_data() {
        let clock = Arc::new(AtomicU64::new(0));
        let host = tapped_host(LastTurnCell::new(true), clock.clone());
        full_turn(&host, &clock);
        assert!(crate::commands::voice_last_turn_with(&host, false).is_none());
        let shown = crate::commands::voice_last_turn_with(&host, true).unwrap();
        assert_eq!(shown.transcript.as_deref(), Some(SECRET));
        host.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn a_short_press_is_flagged_in_the_last_turn() {
        let clock = Arc::new(AtomicU64::new(0));
        let host = tapped_host(LastTurnCell::new(true), clock.clone());
        host.on_ptt_edge(press()).unwrap();
        wait_on(&host, |s| s.state == StatusState::Listening);
        clock.store(10, Ordering::SeqCst);
        host.on_ptt_edge(PttEdge::Release {
            at: 10,
            held_ms: 10,
            cause: crate::ptt_hotkey::ReleaseCause::KeyUp,
        })
        .unwrap();
        wait_on(&host, |s| s.last_outcome == Some(Outcome::Cancelled));
        assert!(host.last_turn().unwrap().short_input);
        host.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn a_launched_host_with_a_config_says_configured_before_any_press() {
        let dir = std::env::temp_dir().join(format!("kohbor-voice-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let host = VoiceHost::start_launched(
            dir.clone(),
            Arc::new(TurnGate::default()),
            launcher_config(),
            None,
            None,
        );
        let status = host.status(true, true);
        assert_eq!(status.providers, Providers::Configured);
        assert_eq!(status.state, StatusState::Idle);
        assert_eq!(status.last_outcome, None);
        // Revoking publishes unavailable; granting again restores the honest configured status.
        host.on_consent_revoked();
        assert_eq!(host.status(false, true).state, StatusState::Unavailable);
        host.on_consent_granted();
        let again = host.status(true, true);
        assert_eq!(
            (again.providers, again.state),
            (Providers::Configured, StatusState::Idle)
        );
        host.stop_for_exit(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(dir);
    }
}

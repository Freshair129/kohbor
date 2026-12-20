//! Voice worker (slice S4; VOICE-001/003/006/007 host wiring). One thread owns a
//! `kohbor_voice::pipeline::VoicePipeline` and drives it from a bounded command channel.
//!
//! Wired by `voice::host` (AppState field, status, consent, PTT adapter, exit); the default
//! providers are the unavailable stubs and there is no real capture device.
//!
//! Design (numbers are provisional, see crates/kohbor-voice/NOTES.md items 61-66):
//! - The pipeline is built on the worker thread by a `Send` factory, because its ports are not
//!   `Send`. Edges are stamped with the injected clock by the caller, not when the worker
//!   happens to read them, so hold-time rules see the real edge times.
//! - Consent is read through a closure on EVERY press (the persisted `voice_mic_consent`).
//!   When it reads false the pipeline rejects the press and the device opener is never called.
//! - Preemption is `PreemptHandle::preempt`: two atomic stores, no channel and no lock.
//! - The queue holds `QUEUE_CAPACITY` edges. A full queue refuses a press (safe: no mic). A
//!   release that does not fit is remembered in an atomic and applied before the next command,
//!   so a lost release can never leave the microphone open.
//! - `stop_for_exit` signals, waits at most the given bound on a completion channel, and never
//!   kills or detaches silently: it reports `TimedOut` and leaves the thread to finish.
//! - Events are a closed enum: no generation, no audio, no transcript or answer text.

#![allow(dead_code)] // wired into the app state in a later slice

use kohbor_voice::answer::AnswerProvider;
use kohbor_voice::pcm::CaptureDevice;
use kohbor_voice::pipeline::{
    ConsentState, FailureKind, FailureStage, PreemptHandle, VoiceObserver, VoicePipeline,
    VoiceStatus,
};
use kohbor_voice::stt::{SttProvider, Warmth};
use kohbor_voice::tts::{AudioPriority, TtsProvider};
use kohbor_voice::turn::EndReason;
use kohbor_voice::Millis;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Provisional: edges held between worker reads. A hotkey produces two edges per turn.
pub(crate) const QUEUE_CAPACITY: usize = 16;
/// Provisional: pause between steps of an active turn.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Provisional: how long `stop_for_exit` waits for the worker (spike TTS stop latency was up to
/// 0.87 s, NOTES 28).
pub(crate) const STOP_JOIN_BOUND: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CancelKind {
    ShortInput,
    Superseded,
    CriticalPreempt,
    AnnouncerPreempt,
    UserCancel,
    ReleasedWhilePreparing,
    Other,
}

/// Where the speech-to-text model stands, as the host knows it. Closed; no text. `Cold`: nothing
/// is running (or it was stopped); `Loading`: the sidecar is up and loading its model; `Ready`:
/// the model answered (a silent warm-up request or a real turn).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SttModel {
    Cold,
    Loading,
    Ready,
}

/// Where the text-to-speech model stands: the same closed three values as `SttModel`.
pub(crate) type TtsModel = SttModel;

/// Provisional: pause between "still loading" checks of a warming model. A check is one silent
/// request on the already running sidecar, never a respawn.
pub(crate) const WARM_LOADING_POLL_MS: u64 = 2_000;
/// Provisional: "still loading" checks before the warm-up gives up (about two minutes); the first
/// press then starts the sidecar the old way.
pub(crate) const WARM_MAX_LOADING_POLLS: u32 = 60;

/// The warm-up schedule, pure and clocked by the caller. A failed start waits the launcher's own
/// backoff (`backoff_delay_ms`) and gives up after `MAX_START_ATTEMPTS`, so it can never spin; a
/// loading model is asked again at a fixed slow pace. A fresh `request` (consent toggled on)
/// starts over; `clear` (consent revoked) stops everything.
#[derive(Debug, Default)]
pub(crate) struct WarmPlan {
    failures: u32,
    loading_polls: u32,
    next_at: Option<u64>,
    poll_ms: u64,
}

impl WarmPlan {
    pub(crate) fn new(poll_ms: u64) -> Self {
        Self {
            poll_ms,
            ..Self::default()
        }
    }

    /// Warm now, from scratch.
    pub(crate) fn request(&mut self, now: u64) {
        self.failures = 0;
        self.loading_polls = 0;
        self.next_at = Some(now);
    }

    pub(crate) fn clear(&mut self) {
        self.failures = 0;
        self.loading_polls = 0;
        self.next_at = None;
    }

    pub(crate) fn next_at(&self) -> Option<u64> {
        self.next_at
    }

    pub(crate) fn due(&self, now: u64) -> bool {
        self.next_at.is_some_and(|at| now >= at)
    }

    /// Put a due warm-up off without counting it (a turn is running).
    pub(crate) fn defer(&mut self, until: u64) {
        if self.next_at.is_some() {
            self.next_at = Some(until);
        }
    }

    /// Record the result of one warm-up call made at `now`; returns what to tell the UI.
    pub(crate) fn step(&mut self, now: u64, result: Option<Warmth>) -> SttModel {
        match result {
            Some(Warmth::Ready) => {
                self.clear();
                SttModel::Ready
            }
            Some(Warmth::Loading) => {
                self.loading_polls += 1;
                if self.loading_polls > WARM_MAX_LOADING_POLLS {
                    self.clear();
                    SttModel::Cold
                } else {
                    self.next_at = Some(now.saturating_add(self.poll_ms));
                    SttModel::Loading
                }
            }
            Some(Warmth::Failed) => {
                self.failures += 1;
                self.next_at = (self.failures < super::launcher::MAX_START_ATTEMPTS)
                    .then(|| now.saturating_add(super::launcher::backoff_delay_ms(self.failures)));
                SttModel::Cold
            }
            // Nothing to warm (stub providers): nothing to schedule.
            None => {
                self.clear();
                SttModel::Cold
            }
        }
    }
}

/// What the host tells the UI. Closed: nothing here can carry speech or text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VoiceEvent {
    /// A press was refused because `voice_mic_consent` is off; the microphone stayed closed.
    MicConsentOff,
    Preparing,
    Listening,
    Transcribing,
    Answering,
    Speaking,
    Completed,
    /// The speech-to-text model state changed (warm-up, a real turn, a stop). Starts no turn.
    SttModel(SttModel),
    /// The text-to-speech model state changed (warm-up, a real turn, a stop). Starts no turn.
    TtsModel(TtsModel),
    Cancelled(CancelKind),
    Failed {
        stage: FailureStage,
        kind: FailureKind,
    },
    /// The worker left its loop (shutdown or all handles dropped).
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SendError {
    /// The queue is full; the edge was dropped (a release is remembered instead).
    QueueFull,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StopOutcome {
    Stopped,
    /// The worker did not finish within the bound; it keeps running and will exit when it can.
    TimedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpawnError {
    Thread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WorkerConfig {
    pub queue_capacity: usize,
    pub poll_interval: Duration,
    /// Pause between "still loading" checks while warming the model.
    pub warm_poll_ms: u64,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            queue_capacity: QUEUE_CAPACITY,
            poll_interval: POLL_INTERVAL,
            warm_poll_ms: WARM_LOADING_POLL_MS,
        }
    }
}

pub(crate) struct WorkerDeps {
    /// Injected monotonic milliseconds; stamps every edge when the caller sends it.
    pub now: Arc<dyn Fn() -> Millis + Send + Sync>,
    /// Re-read on every press: the persisted `voice_mic_consent`.
    pub mic_consent: Box<dyn Fn() -> bool + Send>,
    pub events: Arc<dyn Fn(VoiceEvent) + Send + Sync>,
    pub config: WorkerConfig,
    /// Returns and clears the audio engine's "speech was preempted" code (0 none, 1 announcer
    /// level, 2 critical). Read only while a turn is active; cleared by every press so a flag
    /// left by earlier speech never cancels a new turn.
    pub preempt_source: Option<Arc<dyn Fn() -> u8 + Send + Sync>>,
}

enum Command {
    Press {
        at: Millis,
    },
    Release {
        at: Millis,
    },
    /// Consent was granted (or the app started with it on): start the STT and TTS sidecars and
    /// load their models (silent requests; one discarded Thai word). Opens no device, no sink.
    Warm,
    /// Consent was revoked: stop both warm-ups and release both sidecars.
    Cool,
    Shutdown,
}

const NO_RELEASE: u64 = u64::MAX;

struct Shared {
    stop: AtomicBool,
    /// Timestamp of a release that did not fit the queue, or `NO_RELEASE`.
    lost_release: AtomicU64,
}

pub(crate) struct VoiceWorker {
    tx: SyncSender<Command>,
    shared: Arc<Shared>,
    now: Arc<dyn Fn() -> Millis + Send + Sync>,
    preempt: PreemptHandle,
    join: Option<JoinHandle<()>>,
    done: Receiver<()>,
    finished: bool,
}

fn cancel_kind(reason: EndReason) -> CancelKind {
    match reason {
        EndReason::ShortInput => CancelKind::ShortInput,
        EndReason::Superseded => CancelKind::Superseded,
        EndReason::CriticalPreempt => CancelKind::CriticalPreempt,
        EndReason::AnnouncerPreempt => CancelKind::AnnouncerPreempt,
        EndReason::UserCancel => CancelKind::UserCancel,
        EndReason::ReleasedWhilePreparing => CancelKind::ReleasedWhilePreparing,
        _ => CancelKind::Other,
    }
}

/// The generation is dropped on purpose: the UI never needs it (plan section 4).
pub(crate) fn map_status(status: VoiceStatus) -> VoiceEvent {
    match status {
        VoiceStatus::Rejected { .. } => VoiceEvent::MicConsentOff,
        VoiceStatus::Preparing { .. } => VoiceEvent::Preparing,
        VoiceStatus::Listening { .. } => VoiceEvent::Listening,
        VoiceStatus::Transcribing { .. } => VoiceEvent::Transcribing,
        VoiceStatus::Answering { .. } => VoiceEvent::Answering,
        VoiceStatus::Speaking { .. } => VoiceEvent::Speaking,
        VoiceStatus::Completed { .. } => VoiceEvent::Completed,
        VoiceStatus::Cancelled { reason, .. } => VoiceEvent::Cancelled(cancel_kind(reason)),
        VoiceStatus::Failed { stage, kind, .. } => VoiceEvent::Failed { stage, kind },
    }
}

struct EventObserver(Arc<dyn Fn(VoiceEvent) + Send + Sync>);

impl VoiceObserver for EventObserver {
    fn status(&mut self, status: VoiceStatus) {
        (self.0)(map_status(status));
    }
}

/// Start the worker. `build` runs on the new thread (the pipeline's ports are not `Send`) and
/// receives the observer that turns statuses into `VoiceEvent`s. Returns once the pipeline
/// exists, so `build` must be cheap: no sidecar is started by constructing the providers.
pub(crate) fn spawn<D, S, A, T, F>(deps: WorkerDeps, build: F) -> Result<VoiceWorker, SpawnError>
where
    D: CaptureDevice + 'static,
    S: SttProvider + 'static,
    A: AnswerProvider + 'static,
    T: TtsProvider + 'static,
    F: FnOnce(Box<dyn VoiceObserver>) -> VoicePipeline<D, S, A, T> + Send + 'static,
{
    let WorkerDeps {
        now,
        mic_consent,
        events,
        config,
        preempt_source,
    } = deps;
    let (tx, rx) = sync_channel(config.queue_capacity.max(1));
    let (ready_tx, ready_rx) = sync_channel::<PreemptHandle>(1);
    let (done_tx, done) = sync_channel::<()>(1);
    let shared = Arc::new(Shared {
        stop: AtomicBool::new(false),
        lost_release: AtomicU64::new(NO_RELEASE),
    });
    let thread_shared = Arc::clone(&shared);
    let thread_events = Arc::clone(&events);
    let join = std::thread::Builder::new()
        .name("kohbor-voice-worker".to_owned())
        .spawn(move || {
            let pipe = build(Box::new(EventObserver(Arc::clone(&thread_events))));
            if ready_tx.send(pipe.handle()).is_err() {
                return;
            }
            run(
                pipe,
                rx,
                &thread_shared,
                &*mic_consent,
                preempt_source.as_deref(),
                config,
                &*thread_events,
            );
            thread_events(VoiceEvent::Stopped);
            let _ = done_tx.send(());
        })
        .map_err(|_| SpawnError::Thread)?;
    let preempt = ready_rx.recv().map_err(|_| SpawnError::Thread)?;
    Ok(VoiceWorker {
        tx,
        shared,
        now,
        preempt,
        join: Some(join),
        done,
        finished: false,
    })
}

fn run<D, S, A, T>(
    mut pipe: VoicePipeline<D, S, A, T>,
    rx: Receiver<Command>,
    shared: &Shared,
    mic_consent: &dyn Fn() -> bool,
    preempt_source: Option<&(dyn Fn() -> u8 + Send + Sync)>,
    config: WorkerConfig,
    events: &(dyn Fn(VoiceEvent) + Send + Sync),
) where
    D: CaptureDevice,
    S: SttProvider,
    A: AnswerProvider,
    T: TtsProvider,
{
    // Warm-up timing uses the worker's own monotonic clock; the injected edge clock stays for edges.
    let (interval, warm_poll_ms) = (config.poll_interval, config.warm_poll_ms);
    let origin = Instant::now();
    let elapsed = || origin.elapsed().as_millis() as u64;
    // One schedule per sidecar: speech-to-text and text-to-speech load side by side.
    let mut plan = WarmPlan::new(warm_poll_ms);
    let mut tts_plan = WarmPlan::new(warm_poll_ms);
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let lost = shared.lost_release.swap(NO_RELEASE, Ordering::SeqCst);
        if lost != NO_RELEASE {
            pipe.release(lost);
        }
        let active = pipe.phase().is_some() || pipe.holds_transient_data();
        let command = if active {
            match rx.recv_timeout(interval) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else if let Some(at) = [plan.next_at(), tts_plan.next_at()]
            .into_iter()
            .flatten()
            .min()
        {
            // A warm-up is scheduled: wake for it, never spin (`at` is always in the future here
            // unless it is due, in which case the wait is the shortest one).
            let wait = Duration::from_millis(at.saturating_sub(elapsed()).max(1));
            match rx.recv_timeout(wait) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };
        match command {
            Some(Command::Press { at }) => {
                if let Some(source) = preempt_source {
                    let _ = source(); // discard a flag left by speech that ended earlier
                }
                // Read on every press: a revoked consent closes the microphone at once.
                let consent = ConsentState {
                    mic_opt_in: mic_consent(),
                    account_signed_in: false,
                    other_consent: false,
                };
                pipe.press(at, consent);
            }
            Some(Command::Release { at }) => pipe.release(at),
            Some(Command::Warm) => {
                if mic_consent() {
                    plan.request(elapsed());
                    tts_plan.request(elapsed());
                }
            }
            Some(Command::Cool) => {
                plan.clear();
                tts_plan.clear();
                pipe.cool_stt();
                pipe.cool_tts();
                events(VoiceEvent::SttModel(SttModel::Cold));
                events(VoiceEvent::TtsModel(TtsModel::Cold));
            }
            Some(Command::Shutdown) => break,
            None => {}
        }
        let (stt_due, tts_due) = (plan.due(elapsed()), tts_plan.due(elapsed()));
        if stt_due || tts_due {
            if !mic_consent() {
                // Consent went away: stop warming and release both sidecars.
                plan.clear();
                tts_plan.clear();
                pipe.cool_stt();
                pipe.cool_tts();
                events(VoiceEvent::SttModel(SttModel::Cold));
                events(VoiceEvent::TtsModel(TtsModel::Cold));
            } else if pipe.phase().is_some() || pipe.holds_transient_data() {
                // A started press is never disturbed: put the warm-up off without counting it.
                let later = elapsed().saturating_add(warm_poll_ms.max(1));
                if stt_due {
                    plan.defer(later);
                }
                if tts_due {
                    tts_plan.defer(later);
                }
            } else {
                // Announce loading for both first, so the status never reads ready while the
                // other model has not even been asked.
                if stt_due {
                    events(VoiceEvent::SttModel(SttModel::Loading));
                }
                if tts_due {
                    events(VoiceEvent::TtsModel(TtsModel::Loading));
                }
                if stt_due {
                    let result = pipe.warm_stt();
                    events(VoiceEvent::SttModel(plan.step(elapsed(), result)));
                }
                if tts_due {
                    let result = pipe.warm_tts();
                    events(VoiceEvent::TtsModel(tts_plan.step(elapsed(), result)));
                }
            }
        }
        if pipe.phase().is_some() {
            if let Some(priority) = preempt_source
                .map(|source| source())
                .and_then(super::sink::preempt_priority)
            {
                pipe.preempt(priority);
            }
        }
        if pipe.phase().is_some() || pipe.holds_transient_data() {
            pipe.poll();
        }
    }
    // Dropping the pipeline closes the capture device and zeroes every transient buffer.
    drop(pipe);
}

impl VoiceWorker {
    fn send(&self, command: Command) -> Result<(), SendError> {
        if self.finished || self.shared.stop.load(Ordering::SeqCst) {
            return Err(SendError::Stopped);
        }
        self.tx.try_send(command).map_err(|e| match e {
            TrySendError::Full(_) => SendError::QueueFull,
            TrySendError::Disconnected(_) => SendError::Stopped,
        })
    }

    /// Held PTT press, stamped now. A full queue refuses it: no microphone is opened.
    pub(crate) fn press(&self) -> Result<(), SendError> {
        self.send(Command::Press { at: (self.now)() })
    }

    /// PTT release, stamped now. A release that does not fit is remembered and applied before
    /// the next command, so it is never lost.
    pub(crate) fn release(&self) -> Result<(), SendError> {
        let at = (self.now)();
        match self.send(Command::Release { at }) {
            Err(SendError::QueueFull) => {
                self.shared.lost_release.store(at, Ordering::SeqCst);
                Ok(())
            }
            other => other,
        }
    }

    /// Ask the worker to warm the STT and TTS models (consent granted, or the app started with it on). A
    /// full queue drops it: the next press loads the model as before.
    pub(crate) fn warm(&self) -> Result<(), SendError> {
        self.send(Command::Warm)
    }

    /// Ask the worker to stop warming and release both sidecars (consent revoked).
    pub(crate) fn cool(&self) -> Result<(), SendError> {
        self.send(Command::Cool)
    }

    /// Two atomic stores: no channel, no lock, no wait on the worker (VOICE-006).
    pub(crate) fn preempt(&self, priority: AudioPriority) -> bool {
        self.preempt.preempt(priority)
    }

    pub(crate) fn preempt_handle(&self) -> PreemptHandle {
        self.preempt.clone()
    }

    /// Ask the worker to stop and wait at most `bound` (use `STOP_JOIN_BOUND` at app exit). On
    /// `Stopped` the thread has ended, the microphone is closed and the buffers are zeroed. On
    /// `TimedOut` the worker is stuck inside a provider call; it keeps running, will exit when
    /// the call returns, and a later call can collect it. Nothing is killed.
    pub(crate) fn stop_for_exit(&mut self, bound: Duration) -> StopOutcome {
        if self.finished {
            return StopOutcome::Stopped;
        }
        self.shared.stop.store(true, Ordering::SeqCst);
        let _ = self.tx.try_send(Command::Shutdown);
        match self.done.recv_timeout(bound) {
            Err(RecvTimeoutError::Timeout) => StopOutcome::TimedOut,
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                if let Some(join) = self.join.take() {
                    let _ = join.join();
                }
                self.finished = true;
                StopOutcome::Stopped
            }
        }
    }
}

impl Drop for VoiceWorker {
    /// Never blocks: it only signals. Use `stop_for_exit` to wait.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        let _ = self.tx.try_send(Command::Shutdown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_voice::answer::{AnswerReply, AnswerText};
    use kohbor_voice::pcm::OpenPoll;
    use kohbor_voice::pcm::PcmHandoff;
    use kohbor_voice::pipeline::{PipelineConfig, PipelineParts};
    use kohbor_voice::stt::{SttConfig, SttReply, Transcript};
    use kohbor_voice::tts::{ClauseSink, PcmClause, TtsConfig, TtsReadiness, TtsReply};
    use kohbor_voice::turn::Generation;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::Mutex;
    use std::time::Instant as TestInstant;

    const SECRET_Q: &str = "ZZQUESTIONSECRETZZ";
    const SECRET_A: &str = "ZZANSWERSECRETZZ";
    /// Hang guard for blocking waits only; a passing test never reaches it.
    const GUARD: Duration = Duration::from_secs(20);

    struct Mic {
        closes: Arc<AtomicU32>,
        closed: bool,
        remaining: usize,
    }
    impl CaptureDevice for Mic {
        fn poll_open(&mut self) -> OpenPoll {
            OpenPoll::Ready
        }
        fn read(&mut self, out: &mut [i16]) -> usize {
            let n = self.remaining.min(out.len());
            out[..n].fill(7);
            self.remaining -= n;
            n
        }
        fn close(&mut self) {
            // Idempotent, as the port requires: only the first close is counted.
            if !self.closed {
                self.closed = true;
                self.closes.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    struct FakeStt {
        calls: Arc<AtomicU32>,
        entered: Sender<()>,
        gate: Option<Receiver<()>>,
        warms: Arc<AtomicU32>,
        cools: Arc<AtomicU32>,
        /// Results of successive `warm` calls (front first); empty means `Ready`.
        warm_results: Arc<Mutex<Vec<Warmth>>>,
    }
    impl SttProvider for FakeStt {
        fn warm(&mut self) -> Option<Warmth> {
            self.warms.fetch_add(1, Ordering::SeqCst);
            let mut results = self.warm_results.lock().unwrap();
            Some(if results.is_empty() {
                Warmth::Ready
            } else {
                results.remove(0)
            })
        }
        fn cool(&mut self) {
            self.cools.fetch_add(1, Ordering::SeqCst);
        }
        fn transcribe(&mut self, _: &mut PcmHandoff) -> SttReply {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let _ = self.entered.send(());
            if let Some(g) = &self.gate {
                let _ = g.recv_timeout(GUARD);
            }
            SttReply::Transcript(Transcript::new(SECRET_Q.to_string()))
        }
    }
    struct FakeAnswer;
    impl AnswerProvider for FakeAnswer {
        fn answer(&mut self, _: &Transcript, _: &dyn Fn() -> bool) -> AnswerReply {
            AnswerReply::Answer(AnswerText::new(
                "en".into(),
                vec![format!("{SECRET_A} one"), format!("{SECRET_A} two")],
            ))
        }
    }
    struct FakeTts {
        warms: Arc<AtomicU32>,
        cools: Arc<AtomicU32>,
        /// Results of successive `warm` calls (front first); empty means `Ready`.
        warm_results: Arc<Mutex<Vec<Warmth>>>,
    }
    impl TtsProvider for FakeTts {
        fn warm(&mut self) -> Option<Warmth> {
            self.warms.fetch_add(1, Ordering::SeqCst);
            let mut results = self.warm_results.lock().unwrap();
            Some(if results.is_empty() {
                Warmth::Ready
            } else {
                results.remove(0)
            })
        }
        fn cool(&mut self) {
            self.cools.fetch_add(1, Ordering::SeqCst);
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
    struct Sink(Arc<AtomicU32>);
    impl ClauseSink for Sink {
        fn push(&mut self, _: Generation, _: PcmClause) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct Rig {
        worker: VoiceWorker,
        clock: Arc<AtomicU64>,
        consent: Arc<AtomicBool>,
        consent_reads: Arc<AtomicU32>,
        opens: Arc<AtomicU32>,
        closes: Arc<AtomicU32>,
        clauses: Arc<AtomicU32>,
        stt_calls: Arc<AtomicU32>,
        stt_entered: Receiver<()>,
        stt_gate: Option<Sender<()>>,
        open_entered: Receiver<()>,
        open_gate: Option<Sender<()>>,
        events: Receiver<VoiceEvent>,
        seen: Vec<VoiceEvent>,
        preempt_flag: Arc<std::sync::atomic::AtomicU8>,
        warms: Arc<AtomicU32>,
        cools: Arc<AtomicU32>,
        warm_results: Arc<Mutex<Vec<Warmth>>>,
        tts_warms: Arc<AtomicU32>,
        tts_cools: Arc<AtomicU32>,
        tts_warm_results: Arc<Mutex<Vec<Warmth>>>,
    }

    #[derive(Default)]
    struct Opt {
        block_stt: bool,
        block_open: bool,
        queue_capacity: Option<usize>,
    }

    fn rig(opt: Opt) -> Rig {
        let clock = Arc::new(AtomicU64::new(0));
        let consent = Arc::new(AtomicBool::new(true));
        let consent_reads = Arc::new(AtomicU32::new(0));
        let opens = Arc::new(AtomicU32::new(0));
        let closes = Arc::new(AtomicU32::new(0));
        let clauses = Arc::new(AtomicU32::new(0));
        let stt_calls = Arc::new(AtomicU32::new(0));
        let (stt_entered_tx, stt_entered) = channel();
        let (open_entered_tx, open_entered) = channel();
        let (stt_gate_tx, stt_gate_rx) = channel();
        let (open_gate_tx, open_gate_rx) = channel();
        let (ev_tx, events) = channel();
        let ev_tx = Mutex::new(ev_tx);
        let preempt_flag = Arc::new(std::sync::atomic::AtomicU8::new(0));
        let pf = preempt_flag.clone();
        let warms = Arc::new(AtomicU32::new(0));
        let cools = Arc::new(AtomicU32::new(0));
        let warm_results = Arc::new(Mutex::new(Vec::new()));
        let (warms2, cools2, results2) = (warms.clone(), cools.clone(), warm_results.clone());
        let tts_warms = Arc::new(AtomicU32::new(0));
        let tts_cools = Arc::new(AtomicU32::new(0));
        let tts_warm_results = Arc::new(Mutex::new(Vec::new()));
        let (twarms2, tcools2, tresults2) = (
            tts_warms.clone(),
            tts_cools.clone(),
            tts_warm_results.clone(),
        );

        let (c2, cons2, reads2) = (clock.clone(), consent.clone(), consent_reads.clone());
        let deps = WorkerDeps {
            now: Arc::new({
                let c = clock.clone();
                move || c.load(Ordering::SeqCst)
            }),
            mic_consent: Box::new(move || {
                reads2.fetch_add(1, Ordering::SeqCst);
                cons2.load(Ordering::SeqCst)
            }),
            events: Arc::new(move |e| {
                let _ = ev_tx.lock().unwrap().send(e);
            }),
            config: WorkerConfig {
                queue_capacity: opt.queue_capacity.unwrap_or(QUEUE_CAPACITY),
                poll_interval: Duration::ZERO,
                // Real milliseconds in the warm-up loop: keep the "still loading" pause tiny.
                warm_poll_ms: 5,
            },
            preempt_source: Some(Arc::new(move || pf.swap(0, Ordering::SeqCst))),
        };
        let (opens2, closes2, clauses2, stt2) = (
            opens.clone(),
            closes.clone(),
            clauses.clone(),
            stt_calls.clone(),
        );
        let (block_stt, block_open) = (opt.block_stt, opt.block_open);
        let worker = spawn(deps, move |observer| {
            let open_gate = if block_open { Some(open_gate_rx) } else { None };
            let open_device: Box<dyn FnMut() -> Mic> = Box::new(move || {
                opens2.fetch_add(1, Ordering::SeqCst);
                let _ = open_entered_tx.send(());
                if let Some(g) = &open_gate {
                    let _ = g.recv_timeout(GUARD);
                }
                Mic {
                    closes: closes2.clone(),
                    closed: false,
                    remaining: 48_000,
                }
            });
            VoicePipeline::new(PipelineParts {
                open_device,
                stt: FakeStt {
                    calls: stt2,
                    entered: stt_entered_tx,
                    gate: if block_stt { Some(stt_gate_rx) } else { None },
                    warms: warms2,
                    cools: cools2,
                    warm_results: results2,
                },
                answer: FakeAnswer,
                tts: FakeTts {
                    warms: twarms2,
                    cools: tcools2,
                    warm_results: tresults2,
                },
                sink: Box::new(Sink(clauses2)),
                observer,
                clock: Box::new(move || c2.load(Ordering::SeqCst)),
                config: PipelineConfig {
                    stt: SttConfig { timeout_ms: 8_000 },
                    tts: TtsConfig {
                        clause_timeout_ms: 1_000,
                    },
                    answer_timeout_ms: 5_000,
                },
            })
        })
        .expect("spawn");
        Rig {
            worker,
            clock,
            consent,
            consent_reads,
            opens,
            closes,
            clauses,
            stt_calls,
            stt_entered,
            stt_gate: block_stt.then_some(stt_gate_tx),
            open_entered,
            open_gate: block_open.then_some(open_gate_tx),
            events,
            seen: Vec::new(),
            preempt_flag,
            warms,
            cools,
            warm_results,
            tts_warms,
            tts_cools,
            tts_warm_results,
        }
    }

    impl Rig {
        /// Block until `want` arrives (events before it are kept in `seen`).
        fn wait_for(&mut self, want: VoiceEvent) {
            loop {
                let e = self.events.recv_timeout(GUARD).unwrap_or_else(|_| {
                    panic!("timed out waiting for {want:?}; saw {:?}", self.seen)
                });
                self.seen.push(e);
                if e == want {
                    return;
                }
            }
        }
        fn at(&self, ms: u64) {
            self.clock.store(ms, Ordering::SeqCst);
        }
    }

    // ---- STT warm-up ----

    fn model(m: SttModel) -> VoiceEvent {
        VoiceEvent::SttModel(m)
    }

    fn tts(m: TtsModel) -> VoiceEvent {
        VoiceEvent::TtsModel(m)
    }

    /// Only the speech-to-text model events of a log (the text-to-speech ones are checked apart).
    fn stt_only(seen: &[VoiceEvent]) -> Vec<VoiceEvent> {
        seen.iter()
            .copied()
            .filter(|e| matches!(e, VoiceEvent::SttModel(_)))
            .collect()
    }

    #[test]
    fn warm_plan_retries_a_failed_start_only_on_the_launcher_backoff_and_then_gives_up() {
        use crate::voice::launcher::{backoff_delay_ms, MAX_START_ATTEMPTS};
        let mut plan = WarmPlan::new(2_000);
        assert_eq!(plan.next_at(), None);
        plan.request(1_000);
        assert!(plan.due(1_000));
        let mut now = 1_000;
        for failure in 1..MAX_START_ATTEMPTS {
            assert_eq!(plan.step(now, Some(Warmth::Failed)), SttModel::Cold);
            let due = now + backoff_delay_ms(failure);
            assert_eq!(plan.next_at(), Some(due), "failure {failure}");
            assert!(!plan.due(due - 1), "never earlier than the backoff");
            now = due;
        }
        // The last allowed failure stops the schedule: no more attempts until consent toggles.
        assert_eq!(plan.step(now, Some(Warmth::Failed)), SttModel::Cold);
        assert_eq!(plan.next_at(), None);
        assert!(!plan.due(u64::MAX));
        // A new request (consent granted again) starts over.
        plan.request(now);
        assert!(plan.due(now));
    }

    #[test]
    fn warm_plan_polls_a_loading_model_slowly_then_finishes_or_gives_up() {
        let mut plan = WarmPlan::new(2_000);
        plan.request(0);
        assert_eq!(plan.step(0, Some(Warmth::Loading)), SttModel::Loading);
        assert_eq!(plan.next_at(), Some(2_000));
        assert_eq!(plan.step(2_000, Some(Warmth::Ready)), SttModel::Ready);
        assert_eq!(plan.next_at(), None);
        // A model that never finishes loading stops the polling after the bound.
        plan.request(0);
        for _ in 0..WARM_MAX_LOADING_POLLS {
            assert_eq!(plan.step(0, Some(Warmth::Loading)), SttModel::Loading);
        }
        assert_eq!(plan.step(0, Some(Warmth::Loading)), SttModel::Cold);
        assert_eq!(plan.next_at(), None);
        // A provider with nothing to warm schedules nothing; clear stops a pending warm-up.
        plan.request(0);
        assert_eq!(plan.step(0, None), SttModel::Cold);
        assert_eq!(plan.next_at(), None);
        plan.request(5);
        plan.clear();
        assert!(!plan.due(u64::MAX));
        // A due warm-up put off while a turn runs is not counted as a failure or a poll.
        plan.request(0);
        plan.defer(500);
        assert_eq!(plan.next_at(), Some(500));
        plan.clear();
        plan.defer(500);
        assert_eq!(plan.next_at(), None);
    }

    #[test]
    fn warm_command_loads_the_model_without_a_press_and_never_opens_the_microphone() {
        let mut r = rig(Opt::default());
        r.worker.warm().unwrap();
        r.wait_for(model(SttModel::Ready));
        assert_eq!(
            stt_only(&r.seen),
            vec![model(SttModel::Loading), model(SttModel::Ready)]
        );
        assert_eq!(r.warms.load(Ordering::SeqCst), 1);
        assert_eq!(
            r.opens.load(Ordering::SeqCst),
            0,
            "warm-up never opens a device"
        );
        assert_eq!(
            r.stt_calls.load(Ordering::SeqCst),
            0,
            "no audio is transcribed"
        );
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn a_loading_model_is_asked_again_until_ready() {
        let mut r = rig(Opt::default());
        *r.warm_results.lock().unwrap() = vec![Warmth::Loading, Warmth::Loading];
        r.worker.warm().unwrap();
        r.wait_for(model(SttModel::Ready));
        assert_eq!(r.warms.load(Ordering::SeqCst), 3);
        assert!(r.seen.contains(&model(SttModel::Loading)));
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn warm_without_consent_does_nothing_and_a_revoked_consent_stops_a_running_warm_up() {
        // No consent: the command is ignored.
        let mut r = rig(Opt::default());
        r.consent.store(false, Ordering::SeqCst);
        r.worker.warm().unwrap();
        r.worker.cool().unwrap(); // a later message proves the warm command was already handled
        r.wait_for(model(SttModel::Cold));
        assert_eq!(r.warms.load(Ordering::SeqCst), 0);
        assert_eq!(stt_only(&r.seen), vec![model(SttModel::Cold)]);
        r.worker.stop_for_exit(Duration::from_secs(5));

        // Consent revoked while the model is still loading: the next tick stops it and cools.
        let mut r = rig(Opt::default());
        *r.warm_results.lock().unwrap() = vec![Warmth::Loading; 40];
        r.worker.warm().unwrap();
        r.wait_for(model(SttModel::Loading));
        r.consent.store(false, Ordering::SeqCst);
        r.wait_for(model(SttModel::Cold));
        assert!(
            r.cools.load(Ordering::SeqCst) >= 1,
            "the sidecar is released"
        );
        let after = r.warms.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(
            r.warms.load(Ordering::SeqCst),
            after,
            "no warm-up after revoke"
        );
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn a_failed_warm_up_waits_for_the_launcher_backoff_instead_of_spinning() {
        let mut r = rig(Opt::default());
        *r.warm_results.lock().unwrap() = vec![Warmth::Failed];
        r.worker.warm().unwrap();
        r.wait_for(model(SttModel::Cold));
        let started = TestInstant::now();
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(
            r.warms.load(Ordering::SeqCst),
            1,
            "a failure waits the backoff ({} ms), not a tight loop; {:?} elapsed",
            crate::voice::launcher::backoff_delay_ms(1),
            started.elapsed()
        );
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn cool_releases_the_provider_and_reports_cold() {
        let mut r = rig(Opt::default());
        r.worker.cool().unwrap();
        r.wait_for(model(SttModel::Cold));
        assert_eq!(r.cools.load(Ordering::SeqCst), 1);
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    // ---- TTS warm-up (same schedule, same worker thread, same child as the first real turn) ----

    #[test]
    fn warm_command_loads_the_tts_model_without_a_press_a_device_or_the_sink() {
        let mut r = rig(Opt::default());
        r.worker.warm().unwrap();
        r.wait_for(tts(TtsModel::Ready));
        // Loading is announced for both before either call, so the status never flashes ready early.
        assert_eq!(
            r.seen,
            vec![
                model(SttModel::Loading),
                tts(TtsModel::Loading),
                model(SttModel::Ready),
                tts(TtsModel::Ready),
            ]
        );
        assert_eq!(r.tts_warms.load(Ordering::SeqCst), 1);
        assert_eq!(r.opens.load(Ordering::SeqCst), 0, "no device is opened");
        assert_eq!(r.clauses.load(Ordering::SeqCst), 0, "the sink is not used");
        assert_eq!(r.stt_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn a_loading_tts_model_is_asked_again_until_ready_without_touching_stt() {
        let mut r = rig(Opt::default());
        *r.tts_warm_results.lock().unwrap() = vec![Warmth::Loading, Warmth::Loading];
        r.worker.warm().unwrap();
        r.wait_for(tts(TtsModel::Ready));
        assert_eq!(r.tts_warms.load(Ordering::SeqCst), 3);
        assert_eq!(r.warms.load(Ordering::SeqCst), 1, "STT was already ready");
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn a_failed_tts_warm_up_waits_for_the_launcher_backoff_and_does_not_spin() {
        let mut r = rig(Opt::default());
        *r.tts_warm_results.lock().unwrap() = vec![Warmth::Failed];
        r.worker.warm().unwrap();
        r.wait_for(tts(TtsModel::Cold));
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(
            r.tts_warms.load(Ordering::SeqCst),
            1,
            "a failure waits the backoff ({} ms), not a tight loop",
            crate::voice::launcher::backoff_delay_ms(1)
        );
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn revoking_consent_stops_the_tts_warm_up_and_releases_its_child() {
        let mut r = rig(Opt::default());
        *r.tts_warm_results.lock().unwrap() = vec![Warmth::Loading; 40];
        r.worker.warm().unwrap();
        r.wait_for(tts(TtsModel::Loading));
        r.consent.store(false, Ordering::SeqCst);
        r.wait_for(tts(TtsModel::Cold));
        assert!(
            r.tts_cools.load(Ordering::SeqCst) >= 1,
            "the child is released"
        );
        let after = r.tts_warms.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(
            r.tts_warms.load(Ordering::SeqCst),
            after,
            "no warm-up after revoke"
        );
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
        r.worker.stop_for_exit(Duration::from_secs(5));

        // Without consent the warm command is ignored for TTS as well; cool releases it.
        let mut r = rig(Opt::default());
        r.consent.store(false, Ordering::SeqCst);
        r.worker.warm().unwrap();
        r.worker.cool().unwrap();
        r.wait_for(tts(TtsModel::Cold));
        assert_eq!(r.tts_warms.load(Ordering::SeqCst), 0);
        assert_eq!(r.tts_cools.load(Ordering::SeqCst), 1);
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn a_press_during_the_tts_warm_up_runs_its_turn_undisturbed() {
        let mut r = rig(Opt::default());
        *r.tts_warm_results.lock().unwrap() = vec![Warmth::Loading; 40];
        r.worker.warm().unwrap();
        r.wait_for(tts(TtsModel::Loading));
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        r.at(1_000);
        r.worker.release().unwrap();
        r.wait_for(VoiceEvent::Completed);
        assert_eq!(r.clauses.load(Ordering::SeqCst), 2, "the real turn spoke");
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
        let start = r
            .seen
            .iter()
            .position(|e| *e == VoiceEvent::Preparing)
            .unwrap();
        let during: Vec<_> = r.seen[start..]
            .iter()
            .filter(|e| matches!(e, VoiceEvent::TtsModel(_) | VoiceEvent::SttModel(_)))
            .collect();
        assert!(
            during.is_empty(),
            "no warm-up event inside a turn: {during:?}"
        );
        r.worker.stop_for_exit(Duration::from_secs(5));
    }

    #[test]
    fn press_then_release_drives_a_full_turn_and_reports_closed_events() {
        let mut r = rig(Opt::default());
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        r.at(1_000);
        r.worker.release().unwrap();
        r.wait_for(VoiceEvent::Completed);
        assert_eq!(
            r.seen,
            vec![
                VoiceEvent::Preparing,
                VoiceEvent::Listening,
                VoiceEvent::Transcribing,
                VoiceEvent::Answering,
                VoiceEvent::Speaking,
                VoiceEvent::Completed,
            ]
        );
        assert_eq!(r.clauses.load(Ordering::SeqCst), 2);
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
        assert_eq!(r.closes.load(Ordering::SeqCst), 1);
        // No raw speech or text can appear in any event.
        let dump = format!("{:?}", r.seen);
        assert!(!dump.contains("ZZ"), "{dump}");
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn edge_times_come_from_the_caller_clock_not_from_when_the_worker_reads_them() {
        for (release_at, want) in [
            (249, VoiceEvent::Cancelled(CancelKind::ShortInput)),
            (250, VoiceEvent::Transcribing),
        ] {
            let mut r = rig(Opt::default());
            r.at(0);
            r.worker.press().unwrap();
            r.wait_for(VoiceEvent::Listening);
            r.at(release_at);
            r.worker.release().unwrap();
            r.wait_for(want);
            assert_eq!(
                r.worker.stop_for_exit(Duration::from_secs(5)),
                StopOutcome::Stopped
            );
        }
    }

    #[test]
    fn consent_is_re_read_on_every_press_and_a_closed_mic_is_never_opened() {
        let mut r = rig(Opt::default());
        r.consent.store(false, Ordering::SeqCst);
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::MicConsentOff);
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
        assert_eq!(r.consent_reads.load(Ordering::SeqCst), 1);

        // Granted later: the very next press reads it again and opens the microphone.
        r.consent.store(true, Ordering::SeqCst);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
        assert_eq!(r.consent_reads.load(Ordering::SeqCst), 2);
        r.at(1_000);
        r.worker.release().unwrap();
        r.wait_for(VoiceEvent::Completed);

        // Revoked after a turn: closed again on the next press.
        r.consent.store(false, Ordering::SeqCst);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::MicConsentOff);
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
        assert_eq!(r.consent_reads.load(Ordering::SeqCst), 3);
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn the_engine_preempt_flag_cancels_an_active_turn_but_a_stale_flag_never_cancels_a_new_one() {
        let mut r = rig(Opt {
            block_stt: true,
            ..Opt::default()
        });
        // Left over from speech that ended before this press: must be discarded by the press.
        r.preempt_flag.store(2, Ordering::SeqCst);
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        r.at(1_000);
        r.worker.release().unwrap();
        r.stt_entered.recv_timeout(GUARD).unwrap();
        r.preempt_flag.store(1, Ordering::SeqCst);
        r.stt_gate.as_ref().unwrap().send(()).unwrap();
        r.wait_for(VoiceEvent::Cancelled(CancelKind::AnnouncerPreempt));
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn preempt_settles_the_turn_and_closes_the_mic_without_the_channel() {
        let mut r = rig(Opt::default());
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        assert!(!r.worker.preempt(AudioPriority::Normal));
        assert!(r.worker.preempt(AudioPriority::Critical));
        r.wait_for(VoiceEvent::Cancelled(CancelKind::CriticalPreempt));
        assert_eq!(r.closes.load(Ordering::SeqCst), 1);
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );

        let mut r = rig(Opt::default());
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        assert!(r.worker.preempt(AudioPriority::Announcer));
        r.wait_for(VoiceEvent::Cancelled(CancelKind::AnnouncerPreempt));
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn r7_critical_preempt_during_blocked_stt_is_nonblocking_and_drops_the_late_result() {
        let mut r = rig(Opt {
            block_stt: true,
            ..Opt::default()
        });
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        r.at(1_000);
        r.worker.release().unwrap();
        r.stt_entered.recv_timeout(GUARD).unwrap();

        let (done_tx, done_rx) = channel();
        let handle = r.worker.preempt_handle();
        let cancel = std::thread::spawn(move || {
            let result = handle.preempt(AudioPriority::Critical);
            let _ = done_tx.send(result);
        });
        assert!(done_rx.recv_timeout(Duration::from_millis(250)).unwrap());
        r.stt_gate.as_ref().unwrap().send(()).unwrap();
        r.wait_for(VoiceEvent::Cancelled(CancelKind::CriticalPreempt));
        assert!(!r.seen.contains(&VoiceEvent::Answering));
        assert_eq!(r.closes.load(Ordering::SeqCst), 1);
        cancel.join().unwrap();
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn r9_inactive_critical_preempt_does_not_cancel_the_next_turn() {
        let mut r = rig(Opt::default());
        assert!(r.worker.preempt(AudioPriority::Critical));
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        r.at(1_000);
        r.worker.release().unwrap();
        r.wait_for(VoiceEvent::Completed);
        assert_eq!(r.clauses.load(Ordering::SeqCst), 2);
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn r10_a_turn_after_critical_cancellation_completes_without_a_stale_fence() {
        let mut r = rig(Opt::default());
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        assert!(r.worker.preempt(AudioPriority::Critical));
        r.wait_for(VoiceEvent::Cancelled(CancelKind::CriticalPreempt));

        r.at(2_000);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        r.at(3_000);
        r.worker.release().unwrap();
        r.wait_for(VoiceEvent::Completed);
        assert_eq!(r.clauses.load(Ordering::SeqCst), 2);
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn stop_for_exit_closes_the_mic_emits_stopped_and_refuses_later_edges() {
        let mut r = rig(Opt::default());
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        assert_eq!(r.closes.load(Ordering::SeqCst), 0);
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        assert_eq!(r.closes.load(Ordering::SeqCst), 1);
        r.wait_for(VoiceEvent::Stopped);
        assert_eq!(r.worker.press(), Err(SendError::Stopped));
        assert_eq!(r.worker.release(), Err(SendError::Stopped));
        // Idempotent.
        assert_eq!(r.worker.stop_for_exit(Duration::ZERO), StopOutcome::Stopped);
    }

    #[test]
    fn stop_for_exit_is_bounded_when_the_worker_is_stuck_in_a_provider() {
        let mut r = rig(Opt {
            block_stt: true,
            ..Opt::default()
        });
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        r.at(1_000);
        r.worker.release().unwrap();
        r.stt_entered.recv_timeout(GUARD).unwrap();
        // The worker is blocked inside the STT call: a zero bound reports TimedOut at once.
        assert_eq!(
            r.worker.stop_for_exit(Duration::ZERO),
            StopOutcome::TimedOut
        );
        // Not killed, not forgotten: once the provider returns the worker exits and a later call
        // reports Stopped.
        r.stt_gate.take().unwrap().send(()).unwrap();
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
        assert_eq!(r.closes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_full_queue_refuses_a_press_but_never_loses_a_release() {
        let mut r = rig(Opt {
            block_open: true,
            queue_capacity: Some(1),
            ..Opt::default()
        });
        r.at(0);
        r.worker.press().unwrap();
        // The worker is now blocked inside the device opener of turn one.
        r.open_entered.recv_timeout(GUARD).unwrap();
        r.at(2_000);
        r.worker.press().unwrap(); // fills the single slot
        assert_eq!(r.worker.press(), Err(SendError::QueueFull));
        r.at(1_000);
        // The release does not fit but is remembered, so it is still Ok.
        assert_eq!(r.worker.release(), Ok(()));
        r.open_gate.take().unwrap().send(()).unwrap();
        // The remembered release ends the listening of turn one: it reaches Transcribing even
        // though the queue never had room for it.
        r.wait_for(VoiceEvent::Transcribing);
        assert_eq!(
            r.worker.stop_for_exit(Duration::from_secs(5)),
            StopOutcome::Stopped
        );
    }

    #[test]
    fn dropping_the_handle_stops_the_worker_without_blocking() {
        let mut r = rig(Opt::default());
        r.at(0);
        r.worker.press().unwrap();
        r.wait_for(VoiceEvent::Listening);
        let Rig {
            worker,
            events,
            closes,
            ..
        } = r;
        drop(worker);
        loop {
            if events.recv_timeout(GUARD).unwrap() == VoiceEvent::Stopped {
                break;
            }
        }
        assert_eq!(closes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn every_pipeline_status_maps_to_a_closed_event_without_generation_or_text() {
        use kohbor_voice::turn::{EndReason, Rejection};
        let g = Generation(9);
        let cases = [
            (
                VoiceStatus::Rejected {
                    reason: Rejection::MicDisabled,
                },
                VoiceEvent::MicConsentOff,
            ),
            (
                VoiceStatus::Preparing { generation: g },
                VoiceEvent::Preparing,
            ),
            (
                VoiceStatus::Listening { generation: g },
                VoiceEvent::Listening,
            ),
            (
                VoiceStatus::Transcribing { generation: g },
                VoiceEvent::Transcribing,
            ),
            (
                VoiceStatus::Answering { generation: g },
                VoiceEvent::Answering,
            ),
            (
                VoiceStatus::Speaking { generation: g },
                VoiceEvent::Speaking,
            ),
            (
                VoiceStatus::Completed { generation: g },
                VoiceEvent::Completed,
            ),
            (
                VoiceStatus::Failed {
                    generation: g,
                    stage: FailureStage::Tts,
                    kind: FailureKind::Timeout,
                },
                VoiceEvent::Failed {
                    stage: FailureStage::Tts,
                    kind: FailureKind::Timeout,
                },
            ),
        ];
        for (status, want) in cases {
            let got = map_status(status);
            assert_eq!(got, want);
            // The generation number is not exposed.
            assert!(!format!("{got:?}").contains('9'));
        }
        for (reason, want) in [
            (EndReason::ShortInput, CancelKind::ShortInput),
            (EndReason::Superseded, CancelKind::Superseded),
            (EndReason::CriticalPreempt, CancelKind::CriticalPreempt),
            (EndReason::AnnouncerPreempt, CancelKind::AnnouncerPreempt),
            (EndReason::UserCancel, CancelKind::UserCancel),
            (
                EndReason::ReleasedWhilePreparing,
                CancelKind::ReleasedWhilePreparing,
            ),
            (EndReason::MicOff, CancelKind::Other),
            (EndReason::DeviceMissing, CancelKind::Other),
            (EndReason::RejectedInput, CancelKind::Other),
        ] {
            assert_eq!(
                map_status(VoiceStatus::Cancelled {
                    generation: g,
                    reason
                }),
                VoiceEvent::Cancelled(want)
            );
        }
    }
}

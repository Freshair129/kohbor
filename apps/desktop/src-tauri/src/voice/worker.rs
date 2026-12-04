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
use kohbor_voice::stt::SttProvider;
use kohbor_voice::tts::{AudioPriority, TtsProvider};
use kohbor_voice::turn::EndReason;
use kohbor_voice::Millis;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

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
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            queue_capacity: QUEUE_CAPACITY,
            poll_interval: POLL_INTERVAL,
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
    Press { at: Millis },
    Release { at: Millis },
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
    let interval = config.poll_interval;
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
                interval,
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
    interval: Duration,
) where
    D: CaptureDevice,
    S: SttProvider,
    A: AnswerProvider,
    T: TtsProvider,
{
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
            Some(Command::Shutdown) => break,
            None => {}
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
    }
    impl SttProvider for FakeStt {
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
    struct FakeTts;
    impl TtsProvider for FakeTts {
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
                },
                answer: FakeAnswer,
                tts: FakeTts,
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

//! TTS provider port (VOICE-003/006/007). Pure logic: no engine, audio output, network, thread or clock.
//!
//! The engines measured in the spike do not stream inside one utterance, so streaming is clause by
//! clause: synthesize one clause, check the fence, hand it to the sink, continue. A `TtsFence` is
//! one atomic word: cancelling it is a single store that never joins or waits on the worker and takes
//! no Voice lock (VOICE-006). A clause that finishes after a cancel or after a newer speak
//! superseded the request is dropped before the sink sees it, so no stale answer resumes
//! (VOICE-003, VOICE-006 failure text). There is no cloud fallback and nothing here is stored.

use crate::stt::{DeviceError, Warmth};
use crate::turn::{EndReason, Generation};
use crate::Millis;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Minimal local audio priority. `kohbor-audio` is not a dependency of this crate, so its type is
/// not reused (see NOTES.md). Order: Normal < Announcer < Critical.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AudioPriority {
    Normal,
    Announcer,
    Critical,
}

impl AudioPriority {
    /// Voice answers are Normal and are preemptible by announcer and critical audio (VOICE-006).
    pub fn preempts(self, other: AudioPriority) -> bool {
        self > other
    }

    /// Turn end reason when this class preempts a voice answer; `None` for Normal.
    pub fn preempt_reason(self) -> Option<EndReason> {
        match self {
            AudioPriority::Normal => None,
            AudioPriority::Announcer => Some(EndReason::AnnouncerPreempt),
            AudioPriority::Critical => Some(EndReason::CriticalPreempt),
        }
    }
}

/// The states VOICE-007 distinguishes, plus unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TtsState {
    Preparing,
    MissingModel,
    Device(DeviceError),
    Timeout,
    /// No local TTS provider is available (the default stub).
    Unavailable,
}

impl TtsState {
    /// Closed turn-end reason, only where one exists unambiguously in `EndReason`.
    pub fn end_reason(self) -> Option<EndReason> {
        match self {
            TtsState::MissingModel => Some(EndReason::ModelMissing),
            TtsState::Device(DeviceError::Missing) => Some(EndReason::DeviceMissing),
            TtsState::Device(DeviceError::PermissionDenied) => Some(EndReason::PermissionDenied),
            TtsState::Preparing | TtsState::Timeout | TtsState::Unavailable => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TtsReadiness {
    Ready,
    NotReady(TtsState),
}

/// One synthesized clause. Resampling belongs to the audio owner; any rate is accepted here.
#[derive(Clone, PartialEq, Eq)]
pub struct PcmClause {
    pub sample_rate: u32,
    pub samples: Vec<i16>,
}

impl fmt::Debug for PcmClause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PcmClause")
            .field("sample_rate", &self.sample_rate)
            .field("samples", &self.samples.len())
            .finish()
    }
}

/// What an engine returns for one clause.
#[derive(Debug)]
pub enum TtsReply {
    Clause(PcmClause),
    State(TtsState),
}

/// The port. `abort` lets an engine with an abort callback (sherpa-onnx) stop early; an engine
/// without one just finishes the clause and the driver drops the result.
pub trait TtsProvider {
    fn readiness(&self) -> TtsReadiness;
    fn synthesize(&mut self, clause: &str, language: &str, abort: &dyn Fn() -> bool) -> TtsReply;

    /// Start the provider and learn whether its model is loaded, WITHOUT any audio device and
    /// without the output: one tiny synthesis whose audio is discarded (zeroed, never played, never
    /// stored). `None`: this provider has nothing to warm (the default).
    fn warm(&mut self) -> Option<Warmth> {
        None
    }

    /// Release what `warm` started (stop the process). Idempotent; the default does nothing.
    fn cool(&mut self) {}
}

/// Default provider: reports unavailable.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnavailableTts;

impl TtsProvider for UnavailableTts {
    fn readiness(&self) -> TtsReadiness {
        TtsReadiness::NotReady(TtsState::Unavailable)
    }
    fn synthesize(&mut self, _: &str, _: &str, _: &dyn Fn() -> bool) -> TtsReply {
        TtsReply::State(TtsState::Unavailable)
    }
}

/// Lock-free generation fence shared between the controller and the worker. Holds the one
/// current generation (offset by one so 0 means none). Every operation is a single atomic access.
#[derive(Clone, Debug, Default)]
pub struct TtsFence(Arc<AtomicU64>);

impl TtsFence {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new speak supersedes whatever was current.
    pub fn admit(&self, generation: Generation) {
        self.0
            .store(generation.0.saturating_add(1), Ordering::SeqCst);
    }

    /// Non-blocking cancel of whatever is current (preemption, user cancel, mic off).
    pub fn cancel(&self) {
        self.0.store(0, Ordering::SeqCst);
    }

    /// Cancel only if `generation` is still current; a newer speak is left alone.
    pub fn cancel_generation(&self, generation: Generation) {
        let _ = self.0.compare_exchange(
            generation.0.saturating_add(1),
            0,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
    }

    pub fn is_current(&self, generation: Generation) -> bool {
        self.0.load(Ordering::SeqCst) == generation.0.saturating_add(1)
    }
}

/// A speak request. Clauses are split by the caller; no size is imposed here (see NOTES.md).
pub struct TtsRequest {
    pub generation: Generation,
    pub priority: AudioPriority,
    pub language: String,
    pub clauses: Vec<String>,
}

impl TtsRequest {
    /// A voice answer: Normal priority (VOICE-006).
    pub fn answer(generation: Generation, language: String, clauses: Vec<String>) -> Self {
        Self {
            generation,
            priority: AudioPriority::Normal,
            language,
            clauses,
        }
    }
}

impl fmt::Debug for TtsRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TtsRequest")
            .field("generation", &self.generation)
            .field("priority", &self.priority)
            .field("clauses", &self.clauses.len())
            .field("text", &"<redacted>")
            .finish()
    }
}

/// Receives clauses that passed the fence, in order.
pub trait ClauseSink {
    fn push(&mut self, generation: Generation, clause: PcmClause);
}

/// No default: the timeout value is not in requirement text (see NOTES.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TtsConfig {
    /// Per clause, from the start of its synthesis to its result.
    pub clause_timeout_ms: Millis,
}

/// Counters only. Failed, rejected and cancelled speaks are counted too (VOICE-007 failure text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TtsStats {
    /// Every speak that reached the driver, whatever happened to it.
    pub speaks: u64,
    pub completed: u64,
    pub cancelled: u64,
    pub preparing: u64,
    pub missing_model: u64,
    pub device_missing: u64,
    pub permission_denied: u64,
    pub timeout: u64,
    pub unavailable: u64,
    /// Clauses handed to the sink, and clauses dropped by the fence after synthesis.
    pub clauses_delivered: u64,
    pub clauses_dropped: u64,
    /// Sum and maximum latency (start to end) over all `speaks`, successes and failures alike.
    pub latency_total_ms: u64,
    pub latency_max_ms: u64,
}

impl TtsStats {
    pub fn failed(&self) -> u64 {
        self.preparing
            + self.missing_model
            + self.device_missing
            + self.permission_denied
            + self.timeout
            + self.unavailable
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TtsOutcome {
    /// All clauses were delivered.
    Completed {
        clauses: usize,
    },
    Failed(TtsState),
    /// Cancelled or superseded; no further clause was delivered.
    Cancelled,
}

pub struct TtsDriver<P: TtsProvider> {
    provider: P,
    config: TtsConfig,
    stats: TtsStats,
}

impl<P: TtsProvider> fmt::Debug for TtsDriver<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TtsDriver")
            .field("config", &self.config)
            .field("stats", &self.stats)
            .finish()
    }
}

impl<P: TtsProvider> TtsDriver<P> {
    pub fn new(provider: P, config: TtsConfig) -> Self {
        Self {
            provider,
            config,
            stats: TtsStats::default(),
        }
    }

    pub fn config(&self) -> TtsConfig {
        self.config
    }

    pub fn stats(&self) -> TtsStats {
        self.stats
    }

    /// Warm the provider (see `TtsProvider::warm`). Touches no device, no sink and no speak.
    pub fn warm(&mut self) -> Option<Warmth> {
        self.provider.warm()
    }

    /// Release the provider's process (see `TtsProvider::cool`).
    pub fn cool(&mut self) {
        self.provider.cool();
    }

    /// Run one speak on the worker. The caller admits the generation on `fence` first; the
    /// controller side only ever touches `fence`, never this driver, so cancelling cannot wait on it.
    /// `now` is the injected monotonic clock.
    pub fn run(
        &mut self,
        request: &TtsRequest,
        fence: &TtsFence,
        now: &mut dyn FnMut() -> Millis,
        sink: &mut dyn ClauseSink,
    ) -> TtsOutcome {
        let started = now();
        let outcome = self.run_inner(request, fence, now, sink);
        let latency = now().saturating_sub(started);
        self.stats.speaks += 1;
        self.stats.latency_total_ms += latency;
        self.stats.latency_max_ms = self.stats.latency_max_ms.max(latency);
        match outcome {
            TtsOutcome::Completed { .. } => self.stats.completed += 1,
            TtsOutcome::Cancelled => self.stats.cancelled += 1,
            TtsOutcome::Failed(s) => match s {
                TtsState::Preparing => self.stats.preparing += 1,
                TtsState::MissingModel => self.stats.missing_model += 1,
                TtsState::Device(DeviceError::Missing) => self.stats.device_missing += 1,
                TtsState::Device(DeviceError::PermissionDenied) => {
                    self.stats.permission_denied += 1
                }
                TtsState::Timeout => self.stats.timeout += 1,
                TtsState::Unavailable => self.stats.unavailable += 1,
            },
        }
        outcome
    }

    fn run_inner(
        &mut self,
        request: &TtsRequest,
        fence: &TtsFence,
        now: &mut dyn FnMut() -> Millis,
        sink: &mut dyn ClauseSink,
    ) -> TtsOutcome {
        let generation = request.generation;
        if !fence.is_current(generation) {
            return TtsOutcome::Cancelled;
        }
        if let TtsReadiness::NotReady(state) = self.provider.readiness() {
            return TtsOutcome::Failed(state);
        }
        let mut delivered = 0;
        for clause in &request.clauses {
            if !fence.is_current(generation) {
                return TtsOutcome::Cancelled;
            }
            let clause_started = now();
            let abort = || !fence.is_current(generation);
            let reply = self.provider.synthesize(clause, &request.language, &abort);
            let elapsed = now().saturating_sub(clause_started);
            // Fence first: a late clause of a superseded answer is dropped unread.
            if !fence.is_current(generation) {
                self.stats.clauses_dropped += 1;
                return TtsOutcome::Cancelled;
            }
            if elapsed >= self.config.clause_timeout_ms {
                return TtsOutcome::Failed(TtsState::Timeout);
            }
            match reply {
                TtsReply::Clause(pcm) => {
                    sink.push(generation, pcm);
                    self.stats.clauses_delivered += 1;
                    delivered += 1;
                }
                TtsReply::State(s) => return TtsOutcome::Failed(s),
            }
        }
        TtsOutcome::Completed { clauses: delivered }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;
    use std::sync::mpsc;
    use std::sync::Mutex;

    #[derive(Default)]
    struct VecSink(Vec<(Generation, PcmClause)>);
    impl ClauseSink for VecSink {
        fn push(&mut self, g: Generation, c: PcmClause) {
            self.0.push((g, c));
        }
    }

    fn pcm(n: usize) -> PcmClause {
        PcmClause {
            sample_rate: 24_000,
            samples: vec![1; n],
        }
    }

    fn req(g: u64, clauses: &[&str]) -> TtsRequest {
        TtsRequest::answer(
            Generation(g),
            "th".into(),
            clauses.iter().map(|c| c.to_string()).collect(),
        )
    }

    fn cfg() -> TtsConfig {
        TtsConfig {
            clause_timeout_ms: 1000,
        }
    }

    /// Scripted fake: each call pops a step, advances the injected clock, may run a hook.
    struct Fake {
        ready: TtsReadiness,
        steps: VecDeque<(Millis, TtsReply)>,
        clock: &'static std::thread::LocalKey<Cell<Millis>>,
        calls: usize,
        hook: Option<Box<dyn FnMut(usize)>>,
    }

    thread_local! { static CLOCK: Cell<Millis> = const { Cell::new(0) }; }

    impl Fake {
        fn new(steps: Vec<(Millis, TtsReply)>) -> Self {
            CLOCK.with(|c| c.set(0));
            Fake {
                ready: TtsReadiness::Ready,
                steps: steps.into(),
                clock: &CLOCK,
                calls: 0,
                hook: None,
            }
        }
    }

    impl TtsProvider for Fake {
        fn readiness(&self) -> TtsReadiness {
            self.ready
        }
        fn synthesize(&mut self, _: &str, _: &str, _: &dyn Fn() -> bool) -> TtsReply {
            self.calls += 1;
            if let Some(h) = self.hook.as_mut() {
                h(self.calls);
            }
            let (dt, reply) = self.steps.pop_front().expect("scripted step");
            self.clock.with(|c| c.set(c.get() + dt));
            reply
        }
    }

    fn clock() -> impl FnMut() -> Millis {
        || CLOCK.with(|c| c.get())
    }

    fn ok(n: usize) -> (Millis, TtsReply) {
        (10, TtsReply::Clause(pcm(n)))
    }

    #[test]
    fn completes_all_clauses_in_order() {
        let mut d = TtsDriver::new(Fake::new(vec![ok(1), ok(2)]), cfg());
        let f = TtsFence::new();
        f.admit(Generation(1));
        let mut s = VecSink::default();
        let o = d.run(&req(1, &["a", "b"]), &f, &mut clock(), &mut s);
        assert_eq!(o, TtsOutcome::Completed { clauses: 2 });
        assert_eq!(s.0.len(), 2);
        assert_eq!(s.0[1].1.samples.len(), 2);
        assert_eq!(d.stats().completed, 1);
        assert_eq!(d.stats().latency_total_ms, 20);
    }

    #[test]
    fn cancel_before_start_calls_no_engine() {
        let mut d = TtsDriver::new(Fake::new(vec![]), cfg());
        let f = TtsFence::new();
        f.admit(Generation(1));
        f.cancel();
        let mut s = VecSink::default();
        let o = d.run(&req(1, &["a"]), &f, &mut clock(), &mut s);
        assert_eq!(o, TtsOutcome::Cancelled);
        assert!(s.0.is_empty());
        assert_eq!(d.provider.calls, 0);
        assert_eq!(d.stats().speaks, 1);
        assert_eq!(d.stats().cancelled, 1);
    }

    #[test]
    fn cancel_mid_clause_drops_the_late_clause() {
        let f = TtsFence::new();
        f.admit(Generation(1));
        let mut fake = Fake::new(vec![ok(1), ok(2), ok(3)]);
        let f2 = f.clone();
        fake.hook = Some(Box::new(move |call| {
            if call == 2 {
                f2.cancel();
            }
        }));
        let mut d = TtsDriver::new(fake, cfg());
        let mut s = VecSink::default();
        let o = d.run(&req(1, &["a", "b", "c"]), &f, &mut clock(), &mut s);
        assert_eq!(o, TtsOutcome::Cancelled);
        assert_eq!(
            s.0.len(),
            1,
            "clause 2 finished after cancel and is dropped"
        );
        assert_eq!(d.provider.calls, 2, "clause 3 never started");
        assert_eq!(d.stats().clauses_dropped, 1);
        assert_eq!(d.stats().clauses_delivered, 1);
    }

    #[test]
    fn new_speak_supersedes_and_old_late_clause_is_dropped() {
        let f = TtsFence::new();
        f.admit(Generation(1));
        let mut fake = Fake::new(vec![ok(1), ok(2)]);
        let f2 = f.clone();
        fake.hook = Some(Box::new(move |call| {
            if call == 1 {
                f2.admit(Generation(2));
            }
        }));
        let mut d = TtsDriver::new(fake, cfg());
        let mut s = VecSink::default();
        let o = d.run(&req(1, &["a", "b"]), &f, &mut clock(), &mut s);
        assert_eq!(o, TtsOutcome::Cancelled);
        assert!(s.0.is_empty());
        assert!(f.is_current(Generation(2)));
        // cancelling the old generation must not cancel the newer one
        f.cancel_generation(Generation(1));
        assert!(f.is_current(Generation(2)));
        f.cancel_generation(Generation(2));
        assert!(!f.is_current(Generation(2)));
    }

    #[test]
    fn stale_generation_request_is_cancelled_without_engine() {
        let f = TtsFence::new();
        f.admit(Generation(2));
        let mut d = TtsDriver::new(Fake::new(vec![]), cfg());
        let mut s = VecSink::default();
        let o = d.run(&req(1, &["a"]), &f, &mut clock(), &mut s);
        assert_eq!(o, TtsOutcome::Cancelled);
        assert_eq!(d.provider.calls, 0);
    }

    struct Hang {
        started: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
    }
    impl TtsProvider for Hang {
        fn readiness(&self) -> TtsReadiness {
            TtsReadiness::Ready
        }
        fn synthesize(&mut self, _: &str, _: &str, _: &dyn Fn() -> bool) -> TtsReply {
            self.started.send(()).unwrap();
            let _ = self.release.recv(); // hangs until the test lets go
            TtsReply::Clause(pcm(5))
        }
    }

    struct SharedSink(Arc<Mutex<Vec<PcmClause>>>);
    impl ClauseSink for SharedSink {
        fn push(&mut self, _: Generation, c: PcmClause) {
            self.0.lock().unwrap().push(c);
        }
    }

    #[test]
    fn critical_preempt_does_not_wait_on_a_hanging_worker() {
        assert!(AudioPriority::Critical.preempts(AudioPriority::Normal));
        assert!(AudioPriority::Announcer.preempts(AudioPriority::Normal));
        assert!(!AudioPriority::Normal.preempts(AudioPriority::Normal));
        assert_eq!(
            AudioPriority::Critical.preempt_reason(),
            Some(EndReason::CriticalPreempt)
        );
        assert_eq!(req(1, &[]).priority, AudioPriority::Normal);

        let f = TtsFence::new();
        f.admit(Generation(1));
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let sink = Arc::new(Mutex::new(Vec::new()));
        let (wf, ws) = (f.clone(), sink.clone());
        let worker = std::thread::spawn(move || {
            let mut d = TtsDriver::new(
                Hang {
                    started: started_tx,
                    release: release_rx,
                },
                cfg(),
            );
            let mut now = || 0;
            let o = d.run(&req(1, &["a", "b"]), &wf, &mut now, &mut SharedSink(ws));
            (o, d.stats())
        });
        started_rx.recv().unwrap(); // the worker is now stuck inside the engine
        f.cancel(); // returns at once; a join here would deadlock this test
        assert!(!f.is_current(Generation(1)));
        release_tx.send(()).unwrap(); // let the worker finish in the background
        let (o, stats) = worker.join().unwrap();
        assert_eq!(o, TtsOutcome::Cancelled);
        assert!(sink.lock().unwrap().is_empty());
        assert_eq!(stats.clauses_dropped, 1);
    }

    #[test]
    fn readiness_states_map_to_failures() {
        let cases = [
            (TtsState::Preparing, None),
            (TtsState::MissingModel, Some(EndReason::ModelMissing)),
            (
                TtsState::Device(DeviceError::Missing),
                Some(EndReason::DeviceMissing),
            ),
            (
                TtsState::Device(DeviceError::PermissionDenied),
                Some(EndReason::PermissionDenied),
            ),
            (TtsState::Timeout, None),
            (TtsState::Unavailable, None),
        ];
        for (state, reason) in cases {
            assert_eq!(state.end_reason(), reason);
            let mut fake = Fake::new(vec![]);
            fake.ready = TtsReadiness::NotReady(state);
            let mut d = TtsDriver::new(fake, cfg());
            let f = TtsFence::new();
            f.admit(Generation(1));
            let mut s = VecSink::default();
            let o = d.run(&req(1, &["a"]), &f, &mut clock(), &mut s);
            assert_eq!(o, TtsOutcome::Failed(state));
            assert_eq!(d.provider.calls, 0);
            assert_eq!(d.stats().failed(), 1);
            assert_eq!(d.stats().speaks, 1);
        }
        assert_eq!(
            UnavailableTts.readiness(),
            TtsReadiness::NotReady(TtsState::Unavailable)
        );
    }

    #[test]
    fn engine_state_reply_fails_the_speak() {
        let mut d = TtsDriver::new(
            Fake::new(vec![ok(1), (5, TtsReply::State(TtsState::Preparing))]),
            cfg(),
        );
        let f = TtsFence::new();
        f.admit(Generation(1));
        let mut s = VecSink::default();
        let o = d.run(&req(1, &["a", "b"]), &f, &mut clock(), &mut s);
        assert_eq!(o, TtsOutcome::Failed(TtsState::Preparing));
        assert_eq!(s.0.len(), 1);
        assert_eq!(d.stats().preparing, 1);
    }

    #[test]
    fn slow_clause_times_out_by_injected_time() {
        let mut d = TtsDriver::new(
            Fake::new(vec![
                (999, TtsReply::Clause(pcm(1))),
                (1000, TtsReply::Clause(pcm(2))),
            ]),
            cfg(),
        );
        let f = TtsFence::new();
        f.admit(Generation(1));
        let mut s = VecSink::default();
        let o = d.run(&req(1, &["a", "b"]), &f, &mut clock(), &mut s);
        assert_eq!(o, TtsOutcome::Failed(TtsState::Timeout));
        assert_eq!(s.0.len(), 1, "the late clause is not delivered");
        assert_eq!(d.stats().timeout, 1);
        assert_eq!(d.stats().latency_max_ms, 1999);
    }

    #[test]
    fn stats_include_failures_and_cancellations() {
        let mut d = TtsDriver::new(
            Fake::new(vec![
                ok(1),
                (7, TtsReply::State(TtsState::MissingModel)),
                (30, TtsReply::Clause(pcm(1))),
            ]),
            cfg(),
        );
        let f = TtsFence::new();
        let mut s = VecSink::default();
        f.admit(Generation(1));
        d.run(&req(1, &["a"]), &f, &mut clock(), &mut s);
        f.admit(Generation(2));
        d.run(&req(2, &["a"]), &f, &mut clock(), &mut s);
        f.admit(Generation(3));
        let f2 = f.clone();
        d.provider.hook = Some(Box::new(move |_| f2.cancel()));
        d.run(&req(3, &["a"]), &f, &mut clock(), &mut s);
        let st = d.stats();
        assert_eq!(
            (st.speaks, st.completed, st.missing_model, st.cancelled),
            (3, 1, 1, 1)
        );
        assert_eq!(st.latency_total_ms, 10 + 7 + 30);
        assert_eq!(st.latency_max_ms, 30);
    }

    #[test]
    fn debug_hides_text() {
        let r = req(1, &["secret words"]);
        assert!(!format!("{r:?}").contains("secret"));
    }
}

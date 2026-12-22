//! Voice pipeline orchestrator (VOICE-001/003/004/006/007). Pure logic with injected parts: PTT
//! press and release events drive the fenced turn machine, which drives bounded PCM capture, the
//! STT port, the answer port and the TTS port. No audio device, network, model, thread, sleep or
//! real clock lives here; time comes from the injected clock and the event timestamps.
//!
//! Stepping: `poll` advances the active turn by exactly one step (open, listen, transcribe,
//! apply transcript, answer, apply answer, speak), so every provider result is applied in a later
//! step than the call and is checked against the generation fence at that moment. A press or a
//! preemption between steps therefore drops the late result unread and nothing stale resumes
//! (VOICE-003/006). The path is local only: there is no cloud variant and no fallback.
//!
//! Nothing here keeps or prints raw speech or text: statuses and stats are closed enums and
//! counters, Debug of every type is redacted, and audio and text are zeroed on every path.

use crate::answer::{zero_string, AnswerProvider, AnswerReply, AnswerState, AnswerText};
use crate::pcm::{CaptureDevice, CaptureError, CaptureState, PcmCapture, PcmHandoff};
use crate::stt::{
    DeviceError, SttCall, SttConfig, SttDriver, SttOutcome, SttProvider, SttState, SttStats,
    Transcript,
};
use crate::tts::{
    AudioPriority, ClauseSink, TtsConfig, TtsDriver, TtsFence, TtsOutcome, TtsProvider, TtsRequest,
    TtsState, TtsStats,
};
use crate::turn::{EndReason, Generation, Outcome, Phase, Rejection, TurnMachine};
use crate::Millis;
use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

/// Local consent inputs. Only `mic_opt_in` can enable the microphone (VOICE-001): signing in and
/// any other consent are carried so that a caller cannot pass them off as mic consent, and they
/// are ignored for this decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConsentState {
    pub mic_opt_in: bool,
    pub account_signed_in: bool,
    pub other_consent: bool,
}

impl ConsentState {
    pub fn mic_enabled(&self) -> bool {
        self.mic_opt_in
    }
}

/// Which part of the pipeline reported a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureStage {
    Capture,
    Stt,
    Answer,
    Tts,
}

/// The distinct failure states VOICE-007 names, plus unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    Preparing,
    MissingModel,
    DeviceMissing,
    PermissionDenied,
    Timeout,
    Unavailable,
}

/// What the observer is told. State and generation only: no audio, transcript or answer text
/// (VOICE-005 and VOICE-007).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceStatus {
    /// A press that did not start a turn (the microphone was not opened).
    Rejected {
        reason: Rejection,
    },
    /// The turn began and the capture device is opening.
    Preparing {
        generation: Generation,
    },
    /// The device is open and the turn is listening.
    Listening {
        generation: Generation,
    },
    Transcribing {
        generation: Generation,
    },
    Answering {
        generation: Generation,
    },
    Speaking {
        generation: Generation,
    },
    Completed {
        generation: Generation,
    },
    /// Ended without work to report as a failure: short input, superseded, preempted, cancelled.
    Cancelled {
        generation: Generation,
        reason: EndReason,
    },
    Failed {
        generation: Generation,
        stage: FailureStage,
        kind: FailureKind,
    },
}

/// Receives statuses in order.
pub trait VoiceObserver {
    fn status(&mut self, status: VoiceStatus);
}

/// Timeouts are not in requirement text, so there is no default (see NOTES.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipelineConfig {
    pub stt: SttConfig,
    pub tts: TtsConfig,
    /// Answer call, judged after the fact from the injected clock.
    pub answer_timeout_ms: Millis,
}

/// Counters only. Failed, rejected and cancelled turns are counted (VOICE-007 failure text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipelineStats {
    /// Presses refused without starting a turn (microphone not opted in).
    pub rejected: u64,
    /// Every started turn that ended, whatever happened to it.
    pub turns: u64,
    pub completed: u64,
    pub short_input: u64,
    pub superseded: u64,
    pub preempted: u64,
    /// Other cancellations (user cancel, released while preparing).
    pub other_cancelled: u64,
    pub preparing: u64,
    pub missing_model: u64,
    pub device_missing: u64,
    pub permission_denied: u64,
    pub timeout: u64,
    pub unavailable: u64,
    /// STT handoffs seen zeroed after the provider call.
    pub handoffs_zeroed: u64,
    /// Sum and maximum latency (press to end) over all `turns`.
    pub latency_total_ms: u64,
    pub latency_max_ms: u64,
}

impl PipelineStats {
    pub fn failed(&self) -> u64 {
        self.preparing
            + self.missing_model
            + self.device_missing
            + self.permission_denied
            + self.timeout
            + self.unavailable
    }
}

const REASON_NONE: u8 = 0;
const REASON_ANNOUNCER: u8 = 1;
const REASON_CRITICAL: u8 = 2;

/// Cloneable, `Send + Sync` preemption entry point. It is two atomic stores: it never takes a
/// lock, never touches the pipeline and never waits on a worker, so critical audio cannot be
/// delayed by a busy voice turn (VOICE-006). The pipeline settles the turn at its next step.
#[derive(Clone, Debug)]
pub struct PreemptHandle {
    fence: TtsFence,
    reason: Arc<AtomicU8>,
}

impl PreemptHandle {
    /// Cancel the active turn when `priority` outranks Normal; returns whether it did.
    pub fn preempt(&self, priority: AudioPriority) -> bool {
        let code = match priority {
            AudioPriority::Normal => return false,
            AudioPriority::Announcer => REASON_ANNOUNCER,
            AudioPriority::Critical => REASON_CRITICAL,
        };
        // Reason first, then the fence, so a reader that sees the cancel also sees the reason.
        self.reason.fetch_max(code, Ordering::SeqCst);
        self.fence.cancel();
        true
    }
}

enum Work<D: CaptureDevice> {
    Idle,
    Capture(PcmCapture<D>),
    Stt(PcmHandoff),
    SttDone(SttCall),
    Answer(Transcript),
    AnswerDone { reply: AnswerReply, started: Millis },
    Speak(AnswerText),
}

enum End {
    Completed,
    Cancelled(EndReason),
    Failed(FailureStage, FailureKind),
}

/// Everything injected. The device opener is called only for a held, opted-in PTT turn.
pub struct PipelineParts<D, S, A, T>
where
    D: CaptureDevice,
    S: SttProvider,
    A: AnswerProvider,
    T: TtsProvider,
{
    pub open_device: Box<dyn FnMut() -> D>,
    pub stt: S,
    pub answer: A,
    pub tts: T,
    pub sink: Box<dyn ClauseSink>,
    pub observer: Box<dyn VoiceObserver>,
    /// Injected monotonic milliseconds, the same source as the event timestamps.
    pub clock: Box<dyn FnMut() -> Millis>,
    pub config: PipelineConfig,
}

pub struct VoicePipeline<D, S, A, T>
where
    D: CaptureDevice,
    S: SttProvider,
    A: AnswerProvider,
    T: TtsProvider,
{
    machine: TurnMachine,
    work: Work<D>,
    open_device: Box<dyn FnMut() -> D>,
    stt: SttDriver<S>,
    answer: A,
    tts: TtsDriver<T>,
    sink: Box<dyn ClauseSink>,
    observer: Box<dyn VoiceObserver>,
    clock: Box<dyn FnMut() -> Millis>,
    fence: TtsFence,
    preempt_reason: Arc<AtomicU8>,
    answer_timeout_ms: Millis,
    turn_started: Millis,
    stats: PipelineStats,
}

impl<D, S, A, T> fmt::Debug for VoicePipeline<D, S, A, T>
where
    D: CaptureDevice,
    S: SttProvider,
    A: AnswerProvider,
    T: TtsProvider,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VoicePipeline")
            .field("phase", &self.machine.phase())
            .field("generation", &self.machine.generation())
            .field("stats", &self.stats)
            .finish()
    }
}

fn stt_kind(s: SttState) -> FailureKind {
    match s {
        SttState::Preparing => FailureKind::Preparing,
        SttState::MissingModel => FailureKind::MissingModel,
        SttState::Device(DeviceError::Missing) => FailureKind::DeviceMissing,
        SttState::Device(DeviceError::PermissionDenied) => FailureKind::PermissionDenied,
        SttState::Timeout => FailureKind::Timeout,
        SttState::Unavailable => FailureKind::Unavailable,
    }
}

fn tts_kind(s: TtsState) -> FailureKind {
    match s {
        TtsState::Preparing => FailureKind::Preparing,
        TtsState::MissingModel => FailureKind::MissingModel,
        TtsState::Device(DeviceError::Missing) => FailureKind::DeviceMissing,
        TtsState::Device(DeviceError::PermissionDenied) => FailureKind::PermissionDenied,
        TtsState::Timeout => FailureKind::Timeout,
        TtsState::Unavailable => FailureKind::Unavailable,
    }
}

fn answer_kind(s: AnswerState) -> FailureKind {
    match s {
        AnswerState::Preparing => FailureKind::Preparing,
        AnswerState::MissingModel => FailureKind::MissingModel,
        AnswerState::Timeout => FailureKind::Timeout,
        AnswerState::Unavailable => FailureKind::Unavailable,
    }
}

/// `EndReason` has no entry for preparing, timeout or unavailable (NOTES.md): the machine is
/// ended with `RejectedInput` internally and the observer gets the precise `FailureKind`.
fn machine_reason(r: Option<EndReason>) -> EndReason {
    r.unwrap_or(EndReason::RejectedInput)
}

impl<D, S, A, T> VoicePipeline<D, S, A, T>
where
    D: CaptureDevice,
    S: SttProvider,
    A: AnswerProvider,
    T: TtsProvider,
{
    pub fn new(parts: PipelineParts<D, S, A, T>) -> Self {
        Self {
            machine: TurnMachine::new(),
            work: Work::Idle,
            open_device: parts.open_device,
            stt: SttDriver::new(parts.stt, parts.config.stt),
            answer: parts.answer,
            tts: TtsDriver::new(parts.tts, parts.config.tts),
            sink: parts.sink,
            observer: parts.observer,
            clock: parts.clock,
            fence: TtsFence::new(),
            preempt_reason: Arc::new(AtomicU8::new(REASON_NONE)),
            answer_timeout_ms: parts.config.answer_timeout_ms,
            turn_started: 0,
            stats: PipelineStats::default(),
        }
    }

    /// Warm the speech-to-text provider with a silent request: never opens the capture device
    /// and never touches a turn. `None` while a turn is active (a warm-up must not compete with
    /// it) or when the provider has nothing to warm.
    pub fn warm_stt(&mut self) -> Option<crate::stt::Warmth> {
        if self.machine.phase().is_some() || self.holds_transient_data() {
            return None;
        }
        self.stt.warm()
    }

    /// Stop what `warm_stt` started. Only while idle; an active turn keeps its provider.
    pub fn cool_stt(&mut self) {
        if self.machine.phase().is_none() && !self.holds_transient_data() {
            self.stt.cool();
        }
    }

    /// Warm the text-to-speech provider with one tiny discarded synthesis: never opens the capture
    /// device, never uses the clause sink and never touches a turn. `None` while a turn is active
    /// or when the provider has nothing to warm.
    pub fn warm_tts(&mut self) -> Option<crate::stt::Warmth> {
        if self.machine.phase().is_some() || self.holds_transient_data() {
            return None;
        }
        self.tts.warm()
    }

    /// Stop what `warm_tts` started. Only while idle; an active turn keeps its provider.
    pub fn cool_tts(&mut self) {
        if self.machine.phase().is_none() && !self.holds_transient_data() {
            self.tts.cool();
        }
    }

    pub fn handle(&self) -> PreemptHandle {
        PreemptHandle {
            fence: self.fence.clone(),
            reason: Arc::clone(&self.preempt_reason),
        }
    }

    pub fn stats(&self) -> PipelineStats {
        self.stats
    }

    pub fn stt_stats(&self) -> SttStats {
        self.stt.stats()
    }

    pub fn tts_stats(&self) -> TtsStats {
        self.tts.stats()
    }

    pub fn phase(&self) -> Option<Phase> {
        self.machine.phase()
    }

    pub fn generation(&self) -> Option<Generation> {
        self.machine.generation()
    }

    /// True while a capture stream is open.
    pub fn mic_open(&self) -> bool {
        matches!(self.work, Work::Capture(_))
    }

    /// True while any audio, transcript or answer text is held.
    pub fn holds_transient_data(&self) -> bool {
        !matches!(self.work, Work::Idle)
    }

    /// The active generation, only if the fence still admits it.
    fn current(&self) -> Option<Generation> {
        self.machine
            .generation()
            .filter(|g| self.fence.is_current(*g))
    }

    /// Held PTT press. The microphone is opened only here, only when `consent` has mic opt-in.
    pub fn press(&mut self, at: Millis, consent: ConsentState) {
        self.settle_if_fenced();
        match self.machine.press(at, consent.mic_enabled()) {
            Outcome::Rejected(reason) => {
                self.stats.rejected += 1;
                self.observer.status(VoiceStatus::Rejected { reason });
            }
            Outcome::Started {
                generation,
                superseded,
            } => {
                if let Some(old) = superseded {
                    self.drop_work_late(at);
                    self.account(old, End::Cancelled(EndReason::Superseded), at);
                }
                // Admit first, then clear a stale reason. The other order lets a critical preempt
                // that lands between the two stores be overwritten by the admit, so the new turn
                // would run on although the alert was raised (VOICE-006). If the fence is already
                // cancelled here, a preempt landed after the admit: keep its reason and its cancel.
                // A preempt between the check and the store still cancels the turn (the fence stays
                // cancelled); only its reason name can read as user cancel in that single instant.
                self.fence.admit(generation);
                if self.fence.is_current(generation) {
                    self.preempt_reason.store(REASON_NONE, Ordering::SeqCst);
                }
                self.turn_started = at;
                let device = (self.open_device)();
                self.work = Work::Capture(PcmCapture::new(device, at));
                self.observer.status(VoiceStatus::Preparing { generation });
            }
            _ => {}
        }
    }

    /// PTT release. An unmatched release does nothing.
    pub fn release(&mut self, at: Millis) {
        self.settle_if_fenced();
        match self.machine.release(at) {
            Outcome::Ended { generation, reason } => {
                self.account(generation, End::Cancelled(reason), at);
            }
            Outcome::Advanced {
                generation,
                phase: Phase::Decoding,
            } => self.begin_decode(generation),
            _ => {}
        }
    }

    /// Preempt by priority from the controller thread; same effect as the handle, plus the turn
    /// is settled at once. Returns whether the priority outranks a voice answer.
    pub fn preempt(&mut self, priority: AudioPriority) -> bool {
        let preempted = self.handle().preempt(priority);
        self.settle_if_fenced();
        preempted
    }

    /// Advance the active turn by one step.
    pub fn poll(&mut self) {
        self.settle_if_fenced();
        let Some(generation) = self.machine.generation() else {
            return;
        };
        let now = (self.clock)();
        match self.machine.phase() {
            Some(Phase::Preparing) => self.step_open(generation, now),
            Some(Phase::Listening) => self.step_listen(generation, now),
            Some(Phase::Decoding) => self.step_decode(generation, now),
            Some(Phase::Answering) => self.step_answer(generation, now),
            Some(Phase::Speaking) => self.step_speak(generation, now),
            None => {}
        }
        self.settle_if_fenced();
    }

    /// The fence was cancelled (preemption) or moved on: end the turn and release everything.
    fn settle_if_fenced(&mut self) {
        let Some(generation) = self.machine.generation() else {
            return;
        };
        if self.fence.is_current(generation) {
            return;
        }
        let reason = match self.preempt_reason.load(Ordering::SeqCst) {
            REASON_CRITICAL => EndReason::CriticalPreempt,
            REASON_ANNOUNCER => EndReason::AnnouncerPreempt,
            _ => EndReason::UserCancel,
        };
        let at = (self.clock)();
        self.drop_work_late(at);
        self.machine.cancel(reason);
        self.account(generation, End::Cancelled(reason), at);
    }

    /// Drop whatever the turn holds. A pending STT result goes through the driver's fence so it is
    /// counted as cancelled; everything else is zeroed by its own drop.
    fn drop_work_late(&mut self, at: Millis) {
        match std::mem::replace(&mut self.work, Work::Idle) {
            Work::SttDone(call) => {
                // `SttOutcome` is not an error: with no current generation the driver drops the
                // late result and counts it as cancelled, so there is nothing to act on.
                let _ = self.stt.complete(call, at, None);
            }
            Work::Capture(mut capture) => capture.cancel(),
            _ => {}
        }
    }

    fn begin_decode(&mut self, generation: Generation) {
        if let Work::Capture(mut capture) = std::mem::replace(&mut self.work, Work::Idle) {
            capture.pump();
            self.work = Work::Stt(capture.finish());
        }
        self.observer
            .status(VoiceStatus::Transcribing { generation });
    }

    fn fail(
        &mut self,
        generation: Generation,
        stage: FailureStage,
        kind: FailureKind,
        r: EndReason,
    ) {
        let at = (self.clock)();
        self.machine.fail(generation, r);
        self.account(generation, End::Failed(stage, kind), at);
    }

    /// Final accounting for a turn the machine has already ended.
    fn account(&mut self, generation: Generation, end: End, at: Millis) {
        self.work = Work::Idle;
        let latency = at.saturating_sub(self.turn_started);
        self.stats.turns += 1;
        self.stats.latency_total_ms += latency;
        self.stats.latency_max_ms = self.stats.latency_max_ms.max(latency);
        let status = match end {
            End::Completed => {
                self.stats.completed += 1;
                VoiceStatus::Completed { generation }
            }
            End::Cancelled(reason) => {
                match reason {
                    EndReason::ShortInput => self.stats.short_input += 1,
                    EndReason::Superseded => self.stats.superseded += 1,
                    EndReason::CriticalPreempt | EndReason::AnnouncerPreempt => {
                        self.stats.preempted += 1
                    }
                    _ => self.stats.other_cancelled += 1,
                }
                VoiceStatus::Cancelled { generation, reason }
            }
            End::Failed(stage, kind) => {
                match kind {
                    FailureKind::Preparing => self.stats.preparing += 1,
                    FailureKind::MissingModel => self.stats.missing_model += 1,
                    FailureKind::DeviceMissing => self.stats.device_missing += 1,
                    FailureKind::PermissionDenied => self.stats.permission_denied += 1,
                    FailureKind::Timeout => self.stats.timeout += 1,
                    FailureKind::Unavailable => self.stats.unavailable += 1,
                }
                VoiceStatus::Failed {
                    generation,
                    stage,
                    kind,
                }
            }
        };
        self.observer.status(status);
    }

    fn step_open(&mut self, generation: Generation, now: Millis) {
        let Work::Capture(capture) = &mut self.work else {
            return;
        };
        match capture.poll_open(now) {
            Ok(CaptureState::Opening) => {}
            Ok(_) => {
                if let Outcome::Advanced { .. } = self.machine.ready(generation) {
                    self.observer.status(VoiceStatus::Listening { generation });
                }
            }
            Err(e) => {
                let (kind, reason) = match e {
                    CaptureError::OpenTimeout => (FailureKind::Timeout, EndReason::OpenTimeout),
                    CaptureError::DeviceMissing => {
                        (FailureKind::DeviceMissing, EndReason::DeviceMissing)
                    }
                    CaptureError::PermissionDenied => {
                        (FailureKind::PermissionDenied, EndReason::PermissionDenied)
                    }
                };
                self.fail(generation, FailureStage::Capture, kind, reason);
            }
        }
    }

    fn step_listen(&mut self, generation: Generation, now: Millis) {
        if let Work::Capture(capture) = &mut self.work {
            capture.pump();
        }
        if let Outcome::Advanced {
            phase: Phase::Decoding,
            ..
        } = self.machine.tick(now)
        {
            self.begin_decode(generation);
        }
    }

    fn step_decode(&mut self, generation: Generation, now: Millis) {
        match std::mem::replace(&mut self.work, Work::Idle) {
            Work::Stt(mut pcm) => {
                let call = self.stt.transcribe(generation, &mut pcm, now);
                if pcm.is_zeroed() {
                    self.stats.handoffs_zeroed += 1;
                }
                drop(pcm);
                self.work = Work::SttDone(call);
            }
            Work::SttDone(call) => {
                let current = self.current();
                match self.stt.complete(call, now, current) {
                    SttOutcome::Dropped => {}
                    SttOutcome::Transcript(t) => {
                        if let Outcome::Advanced { .. } =
                            self.machine.transcript_admitted(generation)
                        {
                            self.work = Work::Answer(t);
                            self.observer.status(VoiceStatus::Answering { generation });
                        }
                    }
                    SttOutcome::Failed(s) => self.fail(
                        generation,
                        FailureStage::Stt,
                        stt_kind(s),
                        machine_reason(s.end_reason()),
                    ),
                }
            }
            other => self.work = other,
        }
    }

    fn step_answer(&mut self, generation: Generation, now: Millis) {
        match std::mem::replace(&mut self.work, Work::Idle) {
            Work::Answer(question) => {
                let fence = self.fence.clone();
                let abort = move || !fence.is_current(generation);
                let reply = self.answer.answer(&question, &abort);
                drop(question);
                self.work = Work::AnswerDone {
                    reply,
                    started: now,
                };
            }
            Work::AnswerDone { reply, started } => {
                if self.current() != Some(generation) {
                    return;
                }
                let reply = if now.saturating_sub(started) >= self.answer_timeout_ms {
                    AnswerReply::State(AnswerState::Timeout)
                } else {
                    reply
                };
                match reply {
                    AnswerReply::State(s) => self.fail(
                        generation,
                        FailureStage::Answer,
                        answer_kind(s),
                        EndReason::RejectedInput,
                    ),
                    AnswerReply::Answer(text) => {
                        if let Outcome::Advanced { .. } = self.machine.answer_admitted(generation) {
                            self.work = Work::Speak(text);
                            self.observer.status(VoiceStatus::Speaking { generation });
                        }
                    }
                }
            }
            other => self.work = other,
        }
    }

    fn step_speak(&mut self, generation: Generation, _now: Millis) {
        let Work::Speak(mut text) = std::mem::replace(&mut self.work, Work::Idle) else {
            return;
        };
        let (language, clauses) = text.take_parts();
        drop(text);
        let request = TtsRequest::answer(generation, language, clauses);
        let outcome = self
            .tts
            .run(&request, &self.fence, &mut *self.clock, &mut *self.sink);
        let TtsRequest {
            language, clauses, ..
        } = request;
        zero_string(language);
        for c in clauses {
            zero_string(c);
        }
        match outcome {
            // A cancelled speak is settled by the fence check that follows the step.
            TtsOutcome::Cancelled => {}
            TtsOutcome::Completed { .. } => {
                let at = (self.clock)();
                if let Outcome::Ended { .. } = self.machine.completed(generation) {
                    self.account(generation, End::Completed, at);
                }
            }
            TtsOutcome::Failed(s) => self.fail(
                generation,
                FailureStage::Tts,
                tts_kind(s),
                machine_reason(s.end_reason()),
            ),
        }
    }
}

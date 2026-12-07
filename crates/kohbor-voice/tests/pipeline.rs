//! Orchestrator tests: fakes only, injected clock, no sleeps, no threads.

use kohbor_voice::answer::*;
use kohbor_voice::pcm::*;
use kohbor_voice::pipeline::*;
use kohbor_voice::stt::*;
use kohbor_voice::tts::*;
use kohbor_voice::turn::{EndReason, Generation, Phase, Rejection};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const OPT: ConsentState = ConsentState {
    mic_opt_in: true,
    account_signed_in: false,
    other_consent: false,
};
const SECRET_Q: &str = "ZZQUESTIONSECRETZZ";
const SECRET_A: &str = "ZZANSWERSECRETZZ";

struct Mic {
    poll: Rc<Cell<OpenPoll>>,
    closes: Rc<Cell<u32>>,
    remaining: usize,
}
impl CaptureDevice for Mic {
    fn poll_open(&mut self) -> OpenPoll {
        self.poll.get()
    }
    fn read(&mut self, out: &mut [i16]) -> usize {
        let n = self.remaining.min(out.len());
        out[..n].fill(31_337);
        self.remaining -= n;
        n
    }
    fn close(&mut self) {
        self.closes.set(self.closes.get() + 1);
    }
}

struct FakeStt(Box<dyn FnMut(&mut PcmHandoff) -> SttReply>);
// Only the warm-up test calls warm/cool, so these process-wide counters are exact.
static WARMS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static COOLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
impl SttProvider for FakeStt {
    fn transcribe(&mut self, audio: &mut PcmHandoff) -> SttReply {
        (self.0)(audio)
    }
    fn warm(&mut self) -> Option<Warmth> {
        WARMS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Some(Warmth::Ready)
    }
    fn cool(&mut self) {
        COOLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}
struct FakeAnswer(Box<dyn FnMut(&Transcript) -> AnswerReply>);
impl AnswerProvider for FakeAnswer {
    fn answer(&mut self, q: &Transcript, _: &dyn Fn() -> bool) -> AnswerReply {
        (self.0)(q)
    }
}
struct FakeTts(Box<dyn FnMut(&str) -> TtsReply>);
impl TtsProvider for FakeTts {
    fn readiness(&self) -> TtsReadiness {
        TtsReadiness::Ready
    }
    fn synthesize(&mut self, c: &str, _: &str, _: &dyn Fn() -> bool) -> TtsReply {
        (self.0)(c)
    }
    fn warm(&mut self) -> Option<Warmth> {
        TTS_WARMS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Some(Warmth::Ready)
    }
    fn cool(&mut self) {
        TTS_COOLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}
// Only the TTS warm-up test calls warm/cool on the TTS provider.
static TTS_WARMS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static TTS_COOLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

struct Obs(Rc<RefCell<Vec<VoiceStatus>>>);
impl VoiceObserver for Obs {
    fn status(&mut self, s: VoiceStatus) {
        self.0.borrow_mut().push(s);
    }
}
struct Sink(Rc<RefCell<Vec<(Generation, usize)>>>);
impl ClauseSink for Sink {
    fn push(&mut self, g: Generation, c: PcmClause) {
        self.0.borrow_mut().push((g, c.samples.len()));
    }
}

type Pipe = VoicePipeline<Mic, FakeStt, FakeAnswer, FakeTts>;
type Slot = Rc<RefCell<Option<PreemptHandle>>>;

struct Rig {
    pipe: Pipe,
    clock: Rc<Cell<u64>>,
    open_poll: Rc<Cell<OpenPoll>>,
    opens: Rc<Cell<u32>>,
    closes: Rc<Cell<u32>>,
    statuses: Rc<RefCell<Vec<VoiceStatus>>>,
    clauses: Rc<RefCell<Vec<(Generation, usize)>>>,
    stt_calls: Rc<Cell<u32>>,
    stt_saw_nonzero: Rc<Cell<bool>>,
    stt_saw_bytes: Rc<Cell<usize>>,
    ans_calls: Rc<Cell<u32>>,
    tts_calls: Rc<Cell<u32>>,
    handle: Slot,
}

type SttHook = Box<dyn FnMut(&mut PcmHandoff) -> Option<SttReply>>;
type AnsHook = Box<dyn FnMut(&Transcript) -> Option<AnswerReply>>;
type TtsHook = Box<dyn FnMut(&str) -> Option<TtsReply>>;

#[derive(Default)]
struct Script {
    stt: Option<SttHook>,
    ans: Option<AnsHook>,
    tts: Option<TtsHook>,
    mic_samples: Option<usize>,
}

fn transcript() -> SttReply {
    SttReply::Transcript(Transcript::new(SECRET_Q.to_string()))
}
fn answer_ok() -> AnswerReply {
    AnswerReply::Answer(AnswerText::new(
        "th".into(),
        vec![format!("{SECRET_A} one"), format!("{SECRET_A} two")],
    ))
}
fn clause() -> TtsReply {
    TtsReply::Clause(PcmClause {
        sample_rate: 24_000,
        samples: vec![1; 3],
    })
}

fn rig(mut script: Script) -> Rig {
    let clock = Rc::new(Cell::new(0u64));
    let open_poll = Rc::new(Cell::new(OpenPoll::Ready));
    let opens = Rc::new(Cell::new(0u32));
    let closes = Rc::new(Cell::new(0u32));
    let statuses = Rc::new(RefCell::new(Vec::new()));
    let clauses = Rc::new(RefCell::new(Vec::new()));
    let stt_calls = Rc::new(Cell::new(0u32));
    let stt_saw_nonzero = Rc::new(Cell::new(false));
    let stt_saw_bytes = Rc::new(Cell::new(0usize));
    let ans_calls = Rc::new(Cell::new(0u32));
    let tts_calls = Rc::new(Cell::new(0u32));
    let samples = script.mic_samples.unwrap_or(48_000);

    let (op, o, c) = (open_poll.clone(), opens.clone(), closes.clone());
    let open_device: Box<dyn FnMut() -> Mic> = Box::new(move || {
        o.set(o.get() + 1);
        Mic {
            poll: op.clone(),
            closes: c.clone(),
            remaining: samples,
        }
    });
    let mut stt_hook = script.stt.take();
    let (sc, sn, sb) = (
        stt_calls.clone(),
        stt_saw_nonzero.clone(),
        stt_saw_bytes.clone(),
    );
    let stt = FakeStt(Box::new(move |audio| {
        sc.set(sc.get() + 1);
        sn.set(!audio.is_zeroed());
        sb.set(audio.len_bytes());
        stt_hook
            .as_mut()
            .and_then(|h| h(audio))
            .unwrap_or_else(transcript)
    }));
    let mut ans_hook = script.ans.take();
    let ac = ans_calls.clone();
    let answer = FakeAnswer(Box::new(move |q| {
        ac.set(ac.get() + 1);
        ans_hook
            .as_mut()
            .and_then(|h| h(q))
            .unwrap_or_else(answer_ok)
    }));
    let mut tts_hook = script.tts.take();
    let tc = tts_calls.clone();
    let tts = FakeTts(Box::new(move |c| {
        tc.set(tc.get() + 1);
        tts_hook.as_mut().and_then(|h| h(c)).unwrap_or_else(clause)
    }));
    let ck = clock.clone();
    let pipe = VoicePipeline::new(PipelineParts {
        open_device,
        stt,
        answer,
        tts,
        sink: Box::new(Sink(clauses.clone())),
        observer: Box::new(Obs(statuses.clone())),
        clock: Box::new(move || ck.get()),
        config: PipelineConfig {
            stt: SttConfig { timeout_ms: 8_000 },
            tts: TtsConfig {
                clause_timeout_ms: 1_000,
            },
            answer_timeout_ms: 5_000,
        },
    });
    let handle: Slot = Rc::new(RefCell::new(Some(pipe.handle())));
    Rig {
        pipe,
        clock,
        open_poll,
        opens,
        closes,
        statuses,
        clauses,
        stt_calls,
        stt_saw_nonzero,
        stt_saw_bytes,
        ans_calls,
        tts_calls,
        handle,
    }
}

impl Rig {
    fn polls(&mut self, n: usize) {
        for _ in 0..n {
            self.pipe.poll();
        }
    }
    fn last(&self) -> VoiceStatus {
        *self.statuses.borrow().last().expect("a status")
    }
    fn all(&self) -> Vec<VoiceStatus> {
        self.statuses.borrow().clone()
    }
    /// Press at 0, open, listen, release at `hold`.
    fn hold(&mut self, hold: u64) {
        self.pipe.press(0, OPT);
        self.polls(2);
        self.clock.set(hold);
        self.pipe.poll();
        self.pipe.release(hold);
    }
    fn assert_clean(&self) {
        assert!(!self.pipe.mic_open());
        assert!(!self.pipe.holds_transient_data());
        assert!(self.closes.get() >= self.opens.get());
    }
}

fn gen(n: u64) -> Generation {
    Generation(n)
}

// ---- warm-up: provider only, never the microphone ----

#[test]
fn warming_the_stt_never_opens_the_microphone_and_skips_an_active_turn() {
    use std::sync::atomic::Ordering::SeqCst;
    let mut r = rig(Script::default());
    // Idle (and consent never given): the provider is warmed, the device never opened.
    assert_eq!(r.pipe.warm_stt(), Some(Warmth::Ready));
    assert_eq!(
        (WARMS.load(SeqCst), r.opens.get(), r.stt_calls.get()),
        (1, 0, 0)
    );
    assert!(!r.pipe.mic_open());
    r.pipe.cool_stt();
    assert_eq!(COOLS.load(SeqCst), 1);
    // A turn in progress is never disturbed.
    r.pipe.press(0, OPT);
    assert!(r.pipe.phase().is_some());
    assert_eq!(r.pipe.warm_stt(), None);
    r.pipe.cool_stt();
    assert_eq!((WARMS.load(SeqCst), COOLS.load(SeqCst)), (1, 1));
}

#[test]
fn warming_the_tts_never_opens_the_microphone_or_the_sink_and_skips_an_active_turn() {
    use std::sync::atomic::Ordering::SeqCst;
    let mut r = rig(Script::default());
    assert_eq!(r.pipe.warm_tts(), Some(Warmth::Ready));
    assert_eq!(
        (TTS_WARMS.load(SeqCst), r.opens.get(), r.tts_calls.get()),
        (1, 0, 0),
        "warm-up is not a speak: the clause path is untouched"
    );
    assert!(!r.pipe.mic_open());
    r.pipe.cool_tts();
    assert_eq!(TTS_COOLS.load(SeqCst), 1);
    // A turn in progress is never disturbed.
    r.pipe.press(0, OPT);
    assert!(r.pipe.phase().is_some());
    assert_eq!(r.pipe.warm_tts(), None);
    r.pipe.cool_tts();
    assert_eq!((TTS_WARMS.load(SeqCst), TTS_COOLS.load(SeqCst)), (1, 1));
}

// ---- (1) VOICE-001 ----

#[test]
fn microphone_is_closed_by_default_and_without_opt_in() {
    let mut r = rig(Script::default());
    assert!(!r.pipe.mic_open());
    assert_eq!(r.opens.get(), 0);
    r.pipe.press(0, ConsentState::default());
    r.pipe.poll();
    assert_eq!(r.opens.get(), 0);
    assert_eq!(
        r.last(),
        VoiceStatus::Rejected {
            reason: Rejection::MicDisabled
        }
    );
    assert_eq!(r.pipe.stats().rejected, 1);
    assert_eq!(r.pipe.phase(), None);
}

#[test]
fn sign_in_and_other_consent_never_enable_the_microphone() {
    let mut r = rig(Script::default());
    let other = ConsentState {
        mic_opt_in: false,
        account_signed_in: true,
        other_consent: true,
    };
    assert!(!other.mic_enabled());
    r.pipe.press(0, other);
    assert_eq!(r.opens.get(), 0);
    assert!(!r.pipe.mic_open());
    assert_eq!(r.pipe.stats().rejected, 1);
}

#[test]
fn opt_in_press_opens_the_microphone_only_for_the_held_turn() {
    let mut r = rig(Script::default());
    r.pipe.press(0, OPT);
    assert_eq!(r.opens.get(), 1);
    assert!(r.pipe.mic_open());
    assert_eq!(r.last(), VoiceStatus::Preparing { generation: gen(1) });
    // a repeat held press creates no work and opens nothing more
    r.pipe.press(10, OPT);
    assert_eq!(r.opens.get(), 1);
    r.polls(2);
    r.clock.set(300);
    r.pipe.release(300);
    assert!(!r.pipe.mic_open());
    assert!(r.closes.get() >= 1);
}

// ---- (2) minimum hold ----

#[test]
fn hold_shorter_than_250ms_cancels_without_stt() {
    let mut r = rig(Script::default());
    r.pipe.press(0, OPT);
    r.polls(2);
    r.clock.set(249);
    r.pipe.release(249);
    r.polls(5);
    assert_eq!(r.stt_calls.get(), 0);
    assert_eq!(
        r.last(),
        VoiceStatus::Cancelled {
            generation: gen(1),
            reason: EndReason::ShortInput
        }
    );
    assert_eq!(r.pipe.stats().short_input, 1);
    assert_eq!(r.pipe.stats().turns, 1);
    r.assert_clean();
}

#[test]
fn hold_of_exactly_250ms_is_accepted() {
    let mut r = rig(Script::default());
    r.hold(250);
    r.polls(1);
    assert_eq!(r.stt_calls.get(), 1);
}

// ---- (3) release and max hold ----

#[test]
fn release_ends_capture_and_the_turn_completes_end_to_end() {
    let mut r = rig(Script::default());
    r.hold(1_000);
    r.polls(10);
    assert_eq!(r.stt_calls.get(), 1);
    assert_eq!(r.ans_calls.get(), 1);
    assert_eq!(r.tts_calls.get(), 2);
    assert_eq!(r.clauses.borrow().len(), 2);
    assert!(r.clauses.borrow().iter().all(|(g, _)| *g == gen(1)));
    assert_eq!(
        r.all(),
        vec![
            VoiceStatus::Preparing { generation: gen(1) },
            VoiceStatus::Listening { generation: gen(1) },
            VoiceStatus::Transcribing { generation: gen(1) },
            VoiceStatus::Answering { generation: gen(1) },
            VoiceStatus::Speaking { generation: gen(1) },
            VoiceStatus::Completed { generation: gen(1) },
        ]
    );
    assert_eq!(r.pipe.stats().completed, 1);
    assert_eq!(r.pipe.stats().failed(), 0);
    assert_eq!(r.pipe.phase(), None);
    r.assert_clean();
}

#[test]
fn max_hold_ends_capture_without_a_release_and_late_release_is_ignored() {
    let mut r = rig(Script {
        mic_samples: Some(1_000_000),
        ..Script::default()
    });
    r.pipe.press(0, OPT);
    r.polls(2);
    r.clock.set(14_999);
    r.pipe.poll();
    assert_eq!(r.stt_calls.get(), 0);
    assert_eq!(r.pipe.phase(), Some(Phase::Listening));
    r.clock.set(15_000);
    r.polls(2);
    assert_eq!(r.stt_calls.get(), 1);
    // capture is bounded to 480000 bytes whatever the device offers
    assert!(r.stt_saw_bytes.get() <= MAX_PCM_BYTES);
    assert!(r.stt_saw_bytes.get() > 0);
    let before = r.all().len();
    r.pipe.release(15_100);
    assert_eq!(r.all().len(), before);
    r.polls(10);
    assert_eq!(r.pipe.stats().completed, 1);
    r.assert_clean();
}

// ---- (4) distinct outcomes, no raw data, counted ----

#[test]
fn device_states_are_reported_distinctly() {
    for (poll, kind) in [
        (OpenPoll::Missing, FailureKind::DeviceMissing),
        (OpenPoll::Denied, FailureKind::PermissionDenied),
    ] {
        let mut r = rig(Script::default());
        r.open_poll.set(poll);
        r.pipe.press(0, OPT);
        r.polls(2);
        assert_eq!(
            r.last(),
            VoiceStatus::Failed {
                generation: gen(1),
                stage: FailureStage::Capture,
                kind
            }
        );
        assert_eq!(r.stt_calls.get(), 0);
        assert_eq!(r.pipe.stats().failed(), 1);
        r.assert_clean();
    }
}

#[test]
fn open_timeout_is_reported_as_timeout_and_preparing_is_shown_while_pending() {
    let mut r = rig(Script::default());
    r.open_poll.set(OpenPoll::Pending);
    r.pipe.press(0, OPT);
    r.polls(2);
    assert_eq!(r.last(), VoiceStatus::Preparing { generation: gen(1) });
    r.clock.set(1_999);
    r.pipe.poll();
    assert_eq!(r.pipe.phase(), Some(Phase::Preparing));
    r.clock.set(2_000);
    r.pipe.poll();
    assert_eq!(
        r.last(),
        VoiceStatus::Failed {
            generation: gen(1),
            stage: FailureStage::Capture,
            kind: FailureKind::Timeout
        }
    );
    assert_eq!(r.pipe.stats().timeout, 1);
    r.assert_clean();
}

#[test]
fn release_while_preparing_after_250ms_is_cancelled_and_cleaned() {
    let mut r = rig(Script::default());
    r.open_poll.set(OpenPoll::Pending);
    r.pipe.press(0, OPT);
    r.clock.set(300);
    r.pipe.release(300);
    assert_eq!(
        r.last(),
        VoiceStatus::Cancelled {
            generation: gen(1),
            reason: EndReason::ReleasedWhilePreparing
        }
    );
    assert_eq!(r.pipe.stats().other_cancelled, 1);
    r.assert_clean();
}

fn stt_failure(state: SttState, kind: FailureKind) {
    let mut r = rig(Script {
        stt: Some(Box::new(move |_| Some(SttReply::State(state)))),
        ..Script::default()
    });
    r.hold(500);
    r.polls(5);
    assert_eq!(
        r.last(),
        VoiceStatus::Failed {
            generation: gen(1),
            stage: FailureStage::Stt,
            kind
        }
    );
    assert_eq!(r.ans_calls.get(), 0);
    assert_eq!(r.pipe.stats().failed(), 1);
    assert_eq!(r.pipe.stats().turns, 1);
    r.assert_clean();
}

#[test]
fn stt_states_are_reported_distinctly() {
    stt_failure(SttState::Preparing, FailureKind::Preparing);
    stt_failure(SttState::MissingModel, FailureKind::MissingModel);
    stt_failure(
        SttState::Device(DeviceError::Missing),
        FailureKind::DeviceMissing,
    );
    stt_failure(
        SttState::Device(DeviceError::PermissionDenied),
        FailureKind::PermissionDenied,
    );
    stt_failure(SttState::Timeout, FailureKind::Timeout);
    stt_failure(SttState::Unavailable, FailureKind::Unavailable);
}

#[test]
fn slow_stt_becomes_timeout_by_injected_time() {
    let clock_slot: Rc<Cell<Option<Rc<Cell<u64>>>>> = Rc::new(Cell::new(None));
    let slot = clock_slot.clone();
    let mut r = rig(Script {
        stt: Some(Box::new(move |_| {
            let c = slot.take().unwrap();
            c.set(c.get() + 9_000);
            slot.set(Some(c));
            None
        })),
        ..Script::default()
    });
    clock_slot.set(Some(r.clock.clone()));
    r.hold(500);
    r.polls(5);
    assert_eq!(
        r.last(),
        VoiceStatus::Failed {
            generation: gen(1),
            stage: FailureStage::Stt,
            kind: FailureKind::Timeout
        }
    );
    assert_eq!(r.ans_calls.get(), 0);
    r.assert_clean();
}

#[test]
fn default_stubs_report_unavailable_at_each_stage() {
    // default STT stub
    let clock = Rc::new(Cell::new(0u64));
    let ck = clock.clone();
    let statuses = Rc::new(RefCell::new(Vec::new()));
    let mut p = VoicePipeline::new(PipelineParts {
        open_device: Box::new(|| Mic {
            poll: Rc::new(Cell::new(OpenPoll::Ready)),
            closes: Rc::new(Cell::new(0)),
            remaining: 48_000,
        }),
        stt: UnavailableStt,
        answer: UnavailableAnswer,
        tts: UnavailableTts,
        sink: Box::new(Sink(Rc::new(RefCell::new(Vec::new())))),
        observer: Box::new(Obs(statuses.clone())),
        clock: Box::new(move || ck.get()),
        config: PipelineConfig {
            stt: SttConfig { timeout_ms: 8_000 },
            tts: TtsConfig {
                clause_timeout_ms: 1_000,
            },
            answer_timeout_ms: 5_000,
        },
    });
    p.press(0, OPT);
    p.poll();
    p.poll();
    clock.set(500);
    p.release(500);
    for _ in 0..4 {
        p.poll();
    }
    assert_eq!(
        *statuses.borrow().last().unwrap(),
        VoiceStatus::Failed {
            generation: gen(1),
            stage: FailureStage::Stt,
            kind: FailureKind::Unavailable
        }
    );
    assert_eq!(p.stats().unavailable, 1);

    // answer stub
    let mut r = rig(Script {
        ans: Some(Box::new(|_| {
            Some(AnswerReply::State(AnswerState::Unavailable))
        })),
        ..Script::default()
    });
    r.hold(500);
    r.polls(6);
    assert_eq!(
        r.last(),
        VoiceStatus::Failed {
            generation: gen(1),
            stage: FailureStage::Answer,
            kind: FailureKind::Unavailable
        }
    );
    assert_eq!(r.tts_calls.get(), 0);
    r.assert_clean();
}

#[test]
fn answer_and_tts_states_are_reported_distinctly() {
    for (state, kind) in [
        (AnswerState::Preparing, FailureKind::Preparing),
        (AnswerState::MissingModel, FailureKind::MissingModel),
        (AnswerState::Timeout, FailureKind::Timeout),
    ] {
        let mut r = rig(Script {
            ans: Some(Box::new(move |_| Some(AnswerReply::State(state)))),
            ..Script::default()
        });
        r.hold(500);
        r.polls(8);
        assert_eq!(
            r.last(),
            VoiceStatus::Failed {
                generation: gen(1),
                stage: FailureStage::Answer,
                kind
            }
        );
    }
    let mut r = rig(Script {
        tts: Some(Box::new(|_| Some(TtsReply::State(TtsState::MissingModel)))),
        ..Script::default()
    });
    r.hold(500);
    r.polls(10);
    assert_eq!(
        r.last(),
        VoiceStatus::Failed {
            generation: gen(1),
            stage: FailureStage::Tts,
            kind: FailureKind::MissingModel
        }
    );
    assert!(r.clauses.borrow().is_empty());
    r.assert_clean();
}

#[test]
fn slow_answer_becomes_timeout_by_injected_time() {
    let slot: Rc<Cell<Option<Rc<Cell<u64>>>>> = Rc::new(Cell::new(None));
    let s2 = slot.clone();
    let mut r = rig(Script {
        ans: Some(Box::new(move |_| {
            let c = s2.take().unwrap();
            c.set(c.get() + 5_000);
            s2.set(Some(c));
            None
        })),
        ..Script::default()
    });
    slot.set(Some(r.clock.clone()));
    r.hold(500);
    r.polls(8);
    assert_eq!(
        r.last(),
        VoiceStatus::Failed {
            generation: gen(1),
            stage: FailureStage::Answer,
            kind: FailureKind::Timeout
        }
    );
    assert_eq!(r.tts_calls.get(), 0);
}

#[test]
fn failed_rejected_and_cancelled_turns_are_all_counted() {
    let mut r = rig(Script::default());
    r.pipe.press(0, ConsentState::default()); // rejected
    r.open_poll.set(OpenPoll::Missing);
    r.pipe.press(10, OPT); // failed at open
    r.polls(2);
    r.open_poll.set(OpenPoll::Ready);
    r.pipe.press(20, OPT); // short input
    r.polls(2);
    r.clock.set(30);
    r.pipe.release(30);
    r.pipe.press(40, OPT); // completes
    r.polls(2);
    r.clock.set(1_000);
    r.pipe.poll();
    r.pipe.release(1_000);
    r.polls(10);
    let s = r.pipe.stats();
    assert_eq!(s.rejected, 1);
    assert_eq!(s.device_missing, 1);
    assert_eq!(s.short_input, 1);
    assert_eq!(s.completed, 1);
    assert_eq!(s.turns, 3);
    assert_eq!(s.failed(), 1);
    assert!(s.latency_max_ms >= 960);
    assert_eq!(s.latency_total_ms, 10 + 960);
}

// ---- (5) supersede and the fence ----

#[test]
fn new_press_supersedes_a_decoding_turn_and_the_late_stt_result_is_dropped() {
    let mut r = rig(Script::default());
    r.hold(1_000);
    r.pipe.poll(); // STT call made, result not yet applied
    assert_eq!(r.stt_calls.get(), 1);
    assert_eq!(r.pipe.phase(), Some(Phase::Decoding));
    r.clock.set(1_100);
    r.pipe.press(1_100, OPT);
    assert!(r.all().contains(&VoiceStatus::Cancelled {
        generation: gen(1),
        reason: EndReason::Superseded
    }));
    assert_eq!(r.pipe.generation(), Some(gen(2)));
    assert_eq!(r.pipe.stt_stats().cancelled, 1);
    assert_eq!(r.pipe.stt_stats().completed, 0);
    r.polls(3);
    assert_eq!(r.ans_calls.get(), 0);
    assert_eq!(r.tts_calls.get(), 0);
    assert!(r.clauses.borrow().is_empty());
    assert_eq!(r.pipe.stats().superseded, 1);
    assert_eq!(r.pipe.phase(), Some(Phase::Listening));
}

#[test]
fn new_press_supersedes_a_pending_answer_and_nothing_old_is_spoken() {
    let mut r = rig(Script::default());
    r.hold(1_000);
    r.polls(4); // answer admitted, speak pending
    assert_eq!(r.pipe.phase(), Some(Phase::Speaking));
    r.clock.set(1_200);
    r.pipe.press(1_200, OPT);
    r.polls(3);
    assert_eq!(r.tts_calls.get(), 0);
    assert!(r.clauses.borrow().is_empty());
    assert_eq!(r.pipe.stats().superseded, 1);
    assert!(!r
        .all()
        .iter()
        .any(|s| matches!(s, VoiceStatus::Completed { .. })));
}

#[test]
fn late_stt_result_after_preemption_is_dropped_before_the_answer_runs() {
    let h = Rc::new(RefCell::new(None::<PreemptHandle>));
    let hook = h.clone();
    let mut r = rig(Script {
        stt: Some(Box::new(move |_| {
            hook.borrow()
                .as_ref()
                .unwrap()
                .preempt(AudioPriority::Critical);
            None
        })),
        ..Script::default()
    });
    *h.borrow_mut() = r.handle.borrow().clone();
    r.hold(500);
    r.polls(6);
    assert_eq!(r.ans_calls.get(), 0);
    assert_eq!(r.tts_calls.get(), 0);
    assert_eq!(
        r.last(),
        VoiceStatus::Cancelled {
            generation: gen(1),
            reason: EndReason::CriticalPreempt
        }
    );
    r.assert_clean();
}

#[test]
fn late_answer_result_after_preemption_is_dropped_before_tts() {
    let h = Rc::new(RefCell::new(None::<PreemptHandle>));
    let hook = h.clone();
    let mut r = rig(Script {
        ans: Some(Box::new(move |_| {
            hook.borrow()
                .as_ref()
                .unwrap()
                .preempt(AudioPriority::Announcer);
            None
        })),
        ..Script::default()
    });
    *h.borrow_mut() = r.handle.borrow().clone();
    r.hold(500);
    r.polls(8);
    assert_eq!(r.tts_calls.get(), 0);
    assert!(r.clauses.borrow().is_empty());
    assert_eq!(
        r.last(),
        VoiceStatus::Cancelled {
            generation: gen(1),
            reason: EndReason::AnnouncerPreempt
        }
    );
    r.assert_clean();
}

// ---- (6) preemption ----

#[test]
fn critical_preempt_mid_clause_drops_the_clause_and_nothing_resumes() {
    let h = Rc::new(RefCell::new(None::<PreemptHandle>));
    let hook = h.clone();
    let mut r = rig(Script {
        tts: Some(Box::new(move |_| {
            hook.borrow()
                .as_ref()
                .unwrap()
                .preempt(AudioPriority::Critical);
            None
        })),
        ..Script::default()
    });
    *h.borrow_mut() = r.handle.borrow().clone();
    r.hold(500);
    r.polls(10);
    assert_eq!(r.tts_calls.get(), 1);
    assert!(r.clauses.borrow().is_empty());
    assert_eq!(r.pipe.tts_stats().clauses_dropped, 1);
    assert_eq!(r.pipe.tts_stats().cancelled, 1);
    assert_eq!(
        r.last(),
        VoiceStatus::Cancelled {
            generation: gen(1),
            reason: EndReason::CriticalPreempt
        }
    );
    let n = r.all().len();
    r.polls(10);
    assert_eq!(r.all().len(), n);
    assert_eq!(r.tts_calls.get(), 1);
    assert_eq!(r.pipe.stats().preempted, 1);
    r.assert_clean();
}

#[test]
fn critical_preempt_while_listening_closes_the_mic_and_skips_stt() {
    let mut r = rig(Script::default());
    r.pipe.press(0, OPT);
    r.polls(2);
    assert!(r.pipe.preempt(AudioPriority::Critical));
    assert!(!r.pipe.mic_open());
    assert_eq!(
        r.last(),
        VoiceStatus::Cancelled {
            generation: gen(1),
            reason: EndReason::CriticalPreempt
        }
    );
    r.clock.set(1_000);
    r.pipe.release(1_000);
    r.polls(5);
    assert_eq!(r.stt_calls.get(), 0);
    r.assert_clean();
}

#[test]
fn preempt_handle_is_lock_free_and_critical_outranks_announcer() {
    fn send_sync<T: Send + Sync + Clone>() {}
    send_sync::<PreemptHandle>();
    let mut r = rig(Script::default());
    r.hold(500);
    r.polls(2);
    let h = r.handle.borrow().clone().unwrap();
    assert!(!h.preempt(AudioPriority::Normal));
    r.polls(1);
    assert!(r.pipe.phase().is_some(), "Normal never preempts");
    assert!(h.preempt(AudioPriority::Announcer));
    assert!(h.preempt(AudioPriority::Critical));
    r.polls(1);
    assert_eq!(
        r.last(),
        VoiceStatus::Cancelled {
            generation: gen(1),
            reason: EndReason::CriticalPreempt
        }
    );
    assert_eq!(r.pipe.phase(), None);
    r.assert_clean();
}

#[test]
fn a_new_turn_after_preemption_is_not_poisoned_by_the_old_reason() {
    let mut r = rig(Script::default());
    r.pipe.press(0, OPT);
    r.polls(2);
    r.pipe.preempt(AudioPriority::Critical);
    r.pipe.press(100, OPT);
    r.polls(2);
    r.clock.set(1_000);
    r.pipe.poll();
    r.pipe.release(1_000);
    r.polls(10);
    assert_eq!(r.pipe.stats().completed, 1);
    assert_eq!(r.clauses.borrow().len(), 2);
    assert!(r.clauses.borrow().iter().all(|(g, _)| *g == gen(2)));
}

// ---- (7) zeroing ----

#[test]
fn audio_is_zeroed_after_stt_and_nothing_is_held_on_every_path() {
    let mut r = rig(Script::default());
    r.hold(500);
    r.polls(10);
    assert!(r.stt_saw_nonzero.get(), "the provider did see audio");
    assert_eq!(r.pipe.stats().handoffs_zeroed, 1);
    r.assert_clean();

    // failure in STT
    stt_failure(SttState::MissingModel, FailureKind::MissingModel);

    // superseded while holding transient data
    let mut r = rig(Script::default());
    r.hold(500);
    r.pipe.poll();
    r.pipe.press(600, OPT);
    r.pipe.release(700); // short input for the new turn
    r.assert_clean();

    // preempted while the transcript is held
    let mut r = rig(Script::default());
    r.hold(500);
    r.polls(3);
    assert!(r.pipe.holds_transient_data());
    r.pipe.preempt(AudioPriority::Announcer);
    r.assert_clean();
}

// ---- (8) no raw speech or text in Debug ----

#[test]
fn debug_output_never_contains_speech_or_text() {
    let mut r = rig(Script::default());
    let mut dump = String::new();
    r.pipe.press(0, OPT);
    for step in 0..14 {
        if step == 3 {
            r.clock.set(1_000);
            r.pipe.release(1_000);
        }
        r.pipe.poll();
        dump += &format!(
            "{:?}|{:?}|{:?}|{:?}",
            r.pipe,
            r.pipe.stats(),
            r.pipe.stt_stats(),
            r.pipe.tts_stats()
        );
        dump += &format!("{:?}", r.all());
    }
    dump += &format!("{:?}", AnswerText::new("th".into(), vec![SECRET_A.into()]));
    dump += &format!(
        "{:?}",
        AnswerReply::Answer(AnswerText::new("th".into(), vec![SECRET_A.into()]))
    );
    dump += &format!("{:?}", Transcript::new(SECRET_Q.into()));
    dump += &format!(
        "{:?}{:?}",
        OPT,
        PreemptHandle::clone(&r.handle.borrow().clone().unwrap())
    );
    assert!(!dump.contains("ZZ"));
    assert!(!dump.contains("31337"));
    assert!(dump.contains("redacted"));
    assert!(!dump.is_empty());
}

// ---- (9)(10) source rules ----

fn code_lines(src: &str) -> String {
    src.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn new_sources_have_no_time_thread_or_network_use() {
    for (name, src) in [
        ("pipeline.rs", include_str!("../src/pipeline.rs")),
        ("answer.rs", include_str!("../src/answer.rs")),
    ] {
        let code = code_lines(src);
        for bad in [
            "thread::",
            "sleep(",
            "Instant",
            "SystemTime",
            "std::net",
            "TcpStream",
            "UdpSocket",
            "reqwest",
            "http://",
            "https://",
            "cloud",
            "Mutex",
            "RwLock",
        ] {
            assert!(!code.contains(bad), "{name} contains {bad}");
        }
    }
}

#[test]
fn crate_has_no_dependencies() {
    let toml = include_str!("../Cargo.toml");
    let mut in_deps = false;
    for line in toml.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_deps = l == "[dependencies]";
            continue;
        }
        if in_deps {
            assert!(l.is_empty() || l.starts_with('#'), "dependency: {l}");
        }
    }
}

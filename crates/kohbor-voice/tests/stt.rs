use kohbor_voice::pcm::*;
use kohbor_voice::stt::*;
use kohbor_voice::turn::{EndReason, Generation, TurnMachine};
use std::cell::Cell;
use std::rc::Rc;

struct Mic(Vec<i16>);
impl CaptureDevice for Mic {
    fn poll_open(&mut self) -> OpenPoll {
        OpenPoll::Ready
    }
    fn read(&mut self, out: &mut [i16]) -> usize {
        let n = self.0.len().min(out.len());
        out[..n].copy_from_slice(&self.0[..n]);
        self.0.drain(..n);
        n
    }
    fn close(&mut self) {}
}

fn handoff(fill: i16, n: usize) -> PcmHandoff {
    let mut c = PcmCapture::new(Mic(vec![fill; n]), 0);
    c.poll_open(0).unwrap();
    c.pump();
    c.finish()
}

const TIMEOUT: u64 = 8_000;

/// Fake runner: replies with a scripted result and records what it saw.
struct Fake {
    reply: Option<SttReply>,
    saw_nonzero: Rc<Cell<bool>>,
    calls: Rc<Cell<u32>>,
    advance: Option<(Rc<Cell<u64>>, u64)>,
    on_call: Option<Box<dyn FnMut()>>,
}
impl Fake {
    fn new(reply: SttReply) -> Self {
        Fake {
            reply: Some(reply),
            saw_nonzero: Rc::default(),
            calls: Rc::default(),
            advance: None,
            on_call: None,
        }
    }
}
impl SttProvider for Fake {
    fn transcribe(&mut self, audio: &mut PcmHandoff) -> SttReply {
        self.calls.set(self.calls.get() + 1);
        self.saw_nonzero
            .set(audio.samples().iter().any(|&s| s != 0));
        if let Some((clock, by)) = &self.advance {
            clock.set(clock.get() + by);
        }
        if let Some(f) = self.on_call.as_mut() {
            f();
        }
        self.reply.take().unwrap()
    }
}

fn driver(f: Fake) -> SttDriver<Fake> {
    SttDriver::new(
        f,
        SttConfig {
            timeout_ms: TIMEOUT,
        },
    )
}

#[test]
fn unavailable_stub_reports_unavailable_and_zeroes() {
    let mut h = handoff(7, 1000);
    assert!(!h.is_zeroed());
    let reply = UnavailableStt.transcribe(&mut h);
    assert!(matches!(reply, SttReply::State(SttState::Unavailable)));
    assert!(h.is_zeroed());
}

#[test]
fn driver_zeroes_after_every_outcome() {
    let replies = || {
        vec![
            SttReply::Transcript(Transcript::new("hello".into())),
            SttReply::State(SttState::Preparing),
            SttReply::State(SttState::MissingModel),
            SttReply::State(SttState::Device(DeviceError::Missing)),
            SttReply::State(SttState::Device(DeviceError::PermissionDenied)),
            SttReply::State(SttState::Timeout),
            SttReply::State(SttState::Unavailable),
        ]
    };
    for r in replies() {
        let mut d = driver(Fake::new(r));
        let mut h = handoff(9, 4000);
        let call = d.transcribe(Generation(1), &mut h, 0);
        assert!(h.is_zeroed(), "zeroed right after the call");
        let _ = d.complete(call, 10, Some(Generation(1)));
        assert!(h.is_zeroed());
    }
}

#[test]
fn runner_sees_audio_and_driver_zeroes_even_if_runner_panics() {
    struct Boom;
    impl SttProvider for Boom {
        fn transcribe(&mut self, _a: &mut PcmHandoff) -> SttReply {
            panic!("runner crashed");
        }
    }
    let mut h = handoff(5, 100);
    let mut d = SttDriver::new(
        Boom,
        SttConfig {
            timeout_ms: TIMEOUT,
        },
    );
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        d.transcribe(Generation(1), &mut h, 0)
    }));
    assert!(r.is_err());
    assert!(h.is_zeroed());
}

#[test]
fn runner_receives_the_audio_before_zeroing() {
    let f = Fake::new(SttReply::State(SttState::Unavailable));
    let seen = f.saw_nonzero.clone();
    let mut d = driver(f);
    let mut h = handoff(3, 100);
    let _ = d.transcribe(Generation(1), &mut h, 0);
    assert!(seen.get());
}

#[test]
fn success_returns_transcript_and_counts() {
    let mut d = driver(Fake::new(SttReply::Transcript(Transcript::new(
        "hi".into(),
    ))));
    let mut h = handoff(1, 10);
    let call = d.transcribe(Generation(1), &mut h, 100);
    match d.complete(call, 350, Some(Generation(1))) {
        SttOutcome::Transcript(t) => assert_eq!(t.text(), "hi"),
        o => panic!("unexpected {o:?}"),
    }
    let s = d.stats();
    assert_eq!(s.turns, 1);
    assert_eq!(s.completed, 1);
    assert_eq!(s.latency_total_ms, 250);
    assert_eq!(s.latency_max_ms, 250);
    assert_eq!(s.failed(), 0);
}

#[test]
fn superseded_turn_late_result_is_dropped() {
    let mut m = TurnMachine::new();
    let g1 = match m.press(0, true) {
        kohbor_voice::turn::Outcome::Started { generation, .. } => generation,
        o => panic!("{o:?}"),
    };
    m.ready(g1);
    m.release(300);
    let mut d = driver(Fake::new(SttReply::Transcript(Transcript::new(
        "stale answer".into(),
    ))));
    let mut h = handoff(1, 10);
    let call = d.transcribe(g1, &mut h, 300);
    // a new valid press supersedes while the runner is "still decoding"
    let g2 = match m.press(400, true) {
        kohbor_voice::turn::Outcome::Started {
            generation,
            superseded,
        } => {
            assert_eq!(superseded, Some(g1));
            generation
        }
        o => panic!("{o:?}"),
    };
    assert_ne!(g1, g2);
    let out = d.complete(call, 500, m.generation());
    assert!(matches!(out, SttOutcome::Dropped));
    // the stale transcript did not advance the new turn
    assert_eq!(
        m.transcript_admitted(g1),
        kohbor_voice::turn::Outcome::Ignored
    );
    let s = d.stats();
    assert_eq!(s.turns, 1);
    assert_eq!(s.completed, 0);
    assert_eq!(s.cancelled, 1);
}

#[test]
fn cancelled_with_no_active_turn_is_dropped() {
    let mut d = driver(Fake::new(SttReply::Transcript(Transcript::new("x".into()))));
    let mut h = handoff(1, 10);
    let call = d.transcribe(Generation(4), &mut h, 0);
    assert!(matches!(d.complete(call, 5, None), SttOutcome::Dropped));
}

#[test]
fn timeout_by_injected_time_without_sleeping() {
    let clock = Rc::new(Cell::new(1_000u64));
    let mut f = Fake::new(SttReply::Transcript(Transcript::new("late".into())));
    f.advance = Some((clock.clone(), TIMEOUT));
    let mut d = driver(f);
    let mut h = handoff(1, 10);
    let started = clock.get();
    let call = d.transcribe(Generation(1), &mut h, started);
    match d.complete(call, clock.get(), Some(Generation(1))) {
        SttOutcome::Failed(SttState::Timeout) => {}
        o => panic!("{o:?}"),
    }
    let s = d.stats();
    assert_eq!(s.timeout, 1);
    assert_eq!(s.latency_total_ms, TIMEOUT);
}

#[test]
fn just_under_timeout_succeeds() {
    let mut d = driver(Fake::new(SttReply::Transcript(Transcript::new(
        "ok".into(),
    ))));
    let mut h = handoff(1, 10);
    let call = d.transcribe(Generation(1), &mut h, 0);
    assert!(matches!(
        d.complete(call, TIMEOUT - 1, Some(Generation(1))),
        SttOutcome::Transcript(_)
    ));
}

#[test]
fn failures_count_in_completion_and_latency_stats() {
    let cases = [
        SttState::Preparing,
        SttState::MissingModel,
        SttState::Device(DeviceError::Missing),
        SttState::Device(DeviceError::PermissionDenied),
        SttState::Timeout,
        SttState::Unavailable,
    ];
    let mut d = driver(Fake::new(SttReply::State(SttState::Unavailable)));
    for (i, st) in cases.into_iter().enumerate() {
        d = SttDriver::with_stats(Fake::new(SttReply::State(st)), d.config(), d.stats());
        let mut h = handoff(1, 10);
        let call = d.transcribe(Generation(i as u64 + 1), &mut h, 0);
        let out = d.complete(call, 40, Some(Generation(i as u64 + 1)));
        assert!(matches!(out, SttOutcome::Failed(s) if s == st), "{out:?}");
    }
    let s = d.stats();
    assert_eq!(s.turns, 6);
    assert_eq!(s.completed, 0);
    assert_eq!(s.failed(), 6);
    assert_eq!(s.preparing, 1);
    assert_eq!(s.missing_model, 1);
    assert_eq!(s.device_missing, 1);
    assert_eq!(s.permission_denied, 1);
    assert_eq!(s.timeout, 1);
    assert_eq!(s.unavailable, 1);
    assert_eq!(s.latency_total_ms, 240);
    assert_eq!(s.latency_max_ms, 40);
}

#[test]
fn end_reason_mapping_only_where_unambiguous() {
    assert_eq!(
        SttState::MissingModel.end_reason(),
        Some(EndReason::ModelMissing)
    );
    assert_eq!(
        SttState::Device(DeviceError::Missing).end_reason(),
        Some(EndReason::DeviceMissing)
    );
    assert_eq!(
        SttState::Device(DeviceError::PermissionDenied).end_reason(),
        Some(EndReason::PermissionDenied)
    );
    assert_eq!(SttState::Preparing.end_reason(), None);
    assert_eq!(SttState::Timeout.end_reason(), None);
    assert_eq!(SttState::Unavailable.end_reason(), None);
}

#[test]
fn no_debug_leak_of_audio_or_transcript() {
    let h = handoff(12345, 64);
    let dbg = format!("{h:?}");
    assert!(!dbg.contains("12345"), "{dbg}");
    assert!(dbg.contains("redacted"));
    assert!(dbg.contains("128"), "byte length is allowed: {dbg}");

    let secret = "open sesame zebra";
    let t = Transcript::new(secret.into());
    assert!(!format!("{t:?}").contains("zebra"));
    assert!(!format!(
        "{:#?}",
        SttReply::Transcript(Transcript::new(secret.into()))
    )
    .contains("zebra"));
    assert!(!format!(
        "{:?}",
        SttOutcome::Transcript(Transcript::new(secret.into()))
    )
    .contains("zebra"));

    let mut d = driver(Fake::new(SttReply::Transcript(Transcript::new(
        secret.into(),
    ))));
    let mut h2 = handoff(12345, 64);
    let call = d.transcribe(Generation(1), &mut h2, 0);
    assert!(!format!("{call:?}").contains("zebra"));
    let out = d.complete(call, 1, Some(Generation(1)));
    let all = format!("{d:?} {:?} {h2:?}", d.stats());
    assert!(!all.contains("zebra") && !all.contains("12345"), "{all}");
    drop(out);
    // after the outcome is dropped the driver holds nothing: stats are counters only
    assert_eq!(d.stats().completed, 1);
}

#[test]
fn dropped_transcript_is_not_retained() {
    let mut d = driver(Fake::new(SttReply::Transcript(Transcript::new(
        "zebra".into(),
    ))));
    let mut h = handoff(1, 10);
    let call = d.transcribe(Generation(1), &mut h, 0);
    let out = d.complete(call, 1, None);
    assert!(matches!(out, SttOutcome::Dropped));
    assert!(!format!("{out:?}{d:?}").contains("zebra"));
}

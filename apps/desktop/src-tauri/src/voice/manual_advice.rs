//! Manual advice request path (ADVICE-001). Host logic only: no thread, no network, no clock, no
//! log. A deliberate text request goes to the same local `AnswerProvider` the voice turn uses
//! (behind `GatedAnswer`, so nothing runs unless the probe said ready) and comes back as text or
//! as an honest state. It is noncritical: it owns no audio lane, so it can neither take the
//! critical lane nor delay or mask a critical alert. A critical event (`AdviceHandle::
//! preempt_critical`, two atomic stores, no lock) or a newer request cancels it, and a late result
//! is dropped unread. Question and answer text never reach a log or a Debug output.

#![allow(dead_code)] // wired to a command and the critical-event path in a later slice (UI-022)

use kohbor_voice::answer::{AnswerProvider, AnswerReply, AnswerState, AnswerText};
use kohbor_voice::stt::Transcript;
use kohbor_voice::tts::AudioPriority;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Manual advice is Normal: the lowest class, preempted by announcer and critical audio.
pub(crate) const ADVICE_PRIORITY: AudioPriority = AudioPriority::Normal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CancelReason {
    CriticalPreempt,
    Superseded,
}

#[derive(Debug)]
pub(crate) enum AdviceOutcome {
    /// Text only, redacted Debug, zeroed on drop.
    Advice(AnswerText),
    /// The local provider is not ready or reported a state: never a remote fallback.
    Unavailable(AnswerState),
    Cancelled(CancelReason),
    EmptyQuestion,
}

/// Cloneable, lock-free entry point for the audio path to preempt manual advice.
#[derive(Clone, Debug, Default)]
pub(crate) struct AdviceHandle {
    generation: Arc<AtomicU64>,
    critical: Arc<AtomicU64>,
}

impl AdviceHandle {
    /// Cancel any pending or running manual advice. Never takes a lock, never waits.
    pub(crate) fn preempt_critical(&self) {
        // Reason first, then the generation, so a reader that sees the cancel sees the reason.
        self.critical.fetch_add(1, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
}

pub(crate) struct ManualAdvice<P: AnswerProvider> {
    handle: AdviceHandle,
    provider: Mutex<P>,
}

impl<P: AnswerProvider> ManualAdvice<P> {
    pub(crate) fn new(provider: P) -> Self {
        Self {
            handle: AdviceHandle::default(),
            provider: Mutex::new(provider),
        }
    }

    pub(crate) fn handle(&self) -> AdviceHandle {
        self.handle.clone()
    }

    /// Run one request. The ticket is taken before the provider lock, so a newer request cancels
    /// an older one that is running or still waiting.
    pub(crate) fn request(&self, question: &str) -> AdviceOutcome {
        if question.trim().is_empty() {
            return AdviceOutcome::EmptyQuestion;
        }
        let critical_at_start = self.handle.critical.load(Ordering::SeqCst);
        let ticket = self.handle.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let current = || self.handle.generation.load(Ordering::SeqCst) == ticket;
        let cancelled = || {
            AdviceOutcome::Cancelled(
                if self.handle.critical.load(Ordering::SeqCst) != critical_at_start {
                    CancelReason::CriticalPreempt
                } else {
                    CancelReason::Superseded
                },
            )
        };
        let mut provider = self
            .provider
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !current() {
            return cancelled();
        }
        let reply = provider.answer(&Transcript::new(question.to_string()), &|| !current());
        drop(provider);
        if !current() {
            // Late result: dropped unread (AnswerText zeroes itself on drop).
            return cancelled();
        }
        match reply {
            AnswerReply::Answer(text) => AdviceOutcome::Advice(text),
            AnswerReply::State(state) => AdviceOutcome::Unavailable(state),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::answer::{AnswerGate, GatedAnswer, ModelProbe, ProbeOutcome};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::sync::atomic::{AtomicBool, AtomicU32};
    use std::time::{Duration, Instant};

    struct FixedProbe(ProbeOutcome);
    impl ModelProbe for FixedProbe {
        fn probe(&mut self, _: SocketAddr, _: &str, _: Duration) -> ProbeOutcome {
            self.0
        }
    }

    fn gate(outcome: ProbeOutcome) -> Arc<AnswerGate> {
        let g = AnswerGate::new(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 11434),
            "m",
            Arc::new(|| 0),
            Box::new(FixedProbe(outcome)),
        )
        .unwrap();
        g.probe_blocking();
        Arc::new(g)
    }

    const SECRET: &str = "SECRET-ANSWER-TEXT";

    /// Fake local model. `block`: wait until aborted (or 5 s), then still return an answer so a
    /// late result must be dropped by the request path.
    struct Fake {
        calls: Arc<AtomicU32>,
        started: Arc<AtomicBool>,
        block: bool,
        /// First call ignores abort and waits for this flag (a provider with no abort support).
        release: Option<Arc<AtomicBool>>,
        state: Option<AnswerState>,
    }
    impl Fake {
        fn new(block: bool) -> (Self, Arc<AtomicU32>, Arc<AtomicBool>) {
            let calls = Arc::new(AtomicU32::new(0));
            let started = Arc::new(AtomicBool::new(false));
            (
                Self {
                    calls: calls.clone(),
                    started: started.clone(),
                    block,
                    release: None,
                    state: None,
                },
                calls,
                started,
            )
        }
    }
    impl AnswerProvider for Fake {
        fn answer(&mut self, _: &Transcript, abort: &dyn Fn() -> bool) -> AnswerReply {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            self.started.store(true, Ordering::SeqCst);
            if let (Some(r), 0) = (&self.release, n) {
                let t = Instant::now();
                while !r.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(5) {
                    std::thread::sleep(Duration::from_millis(2));
                }
            } else if self.block && n == 0 {
                let t = Instant::now();
                while !abort() && t.elapsed() < Duration::from_secs(5) {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            match self.state {
                Some(s) => AnswerReply::State(s),
                None => AnswerReply::Answer(AnswerText::new("en".into(), vec![SECRET.into()])),
            }
        }
    }

    fn gated(g: Arc<AnswerGate>, f: Fake) -> GatedAnswer {
        GatedAnswer::new(g, Box::new(f))
    }

    fn wait(flag: &AtomicBool) {
        let t = Instant::now();
        while !flag.load(Ordering::SeqCst) {
            assert!(
                t.elapsed() < Duration::from_secs(5),
                "provider never started"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn manual_advice_is_noncritical_and_outranked_by_critical_and_announcer() {
        assert_eq!(ADVICE_PRIORITY, AudioPriority::Normal);
        assert!(AudioPriority::Critical.preempts(ADVICE_PRIORITY));
        assert!(AudioPriority::Announcer.preempts(ADVICE_PRIORITY));
        assert!(!ADVICE_PRIORITY.preempts(AudioPriority::Critical));
    }

    #[test]
    fn a_ready_backend_returns_text_advice() {
        let (f, calls, _) = Fake::new(false);
        let m = ManualAdvice::new(gated(gate(ProbeOutcome::Ready), f));
        match m.request("what next") {
            AdviceOutcome::Advice(a) => assert_eq!(a.clauses(), [SECRET.to_string()]),
            other => panic!("expected advice, got {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_not_ready_backend_is_unavailable_and_the_inner_provider_is_never_called() {
        for o in [
            ProbeOutcome::Unreachable,
            ProbeOutcome::ModelMissing,
            ProbeOutcome::NotLoopback,
        ] {
            let (f, calls, _) = Fake::new(false);
            let m = ManualAdvice::new(gated(gate(o), f));
            assert!(matches!(
                m.request("what next"),
                AdviceOutcome::Unavailable(AnswerState::Unavailable)
            ));
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
    }

    #[test]
    fn a_provider_state_is_reported_as_unavailable_with_that_state_never_as_advice() {
        let (mut f, _, _) = Fake::new(false);
        f.state = Some(AnswerState::Timeout);
        let m = ManualAdvice::new(gated(gate(ProbeOutcome::Ready), f));
        assert!(matches!(
            m.request("x"),
            AdviceOutcome::Unavailable(AnswerState::Timeout)
        ));
    }

    #[test]
    fn a_blank_question_is_rejected_without_calling_the_provider() {
        let (f, calls, _) = Fake::new(false);
        let m = ManualAdvice::new(f);
        assert!(matches!(m.request("  \n"), AdviceOutcome::EmptyQuestion));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_critical_event_cancels_a_running_request_without_waiting_and_drops_its_late_answer() {
        let (f, _, started) = Fake::new(true);
        let m = Arc::new(ManualAdvice::new(f));
        let h = m.handle();
        let m2 = Arc::clone(&m);
        let t = std::thread::spawn(move || m2.request("what next"));
        wait(&started);
        let at = Instant::now();
        h.preempt_critical();
        assert!(at.elapsed() < Duration::from_millis(50));
        let out = t.join().unwrap();
        assert!(
            matches!(out, AdviceOutcome::Cancelled(CancelReason::CriticalPreempt)),
            "{out:?}"
        );
    }

    #[test]
    fn a_critical_event_never_waits_on_a_busy_provider() {
        let (f, _, started) = Fake::new(true);
        let m = Arc::new(ManualAdvice::new(f));
        let h = m.handle();
        let m2 = Arc::clone(&m);
        let t = std::thread::spawn(move || m2.request("q"));
        wait(&started);
        let at = Instant::now();
        for _ in 0..1000 {
            h.preempt_critical();
        }
        assert!(at.elapsed() < Duration::from_millis(50));
        let _ = t.join().unwrap();
    }

    #[test]
    fn a_newer_request_supersedes_the_older_and_only_the_newer_gets_advice() {
        let (f, calls, started) = Fake::new(true);
        let m = Arc::new(ManualAdvice::new(f));
        let m1 = Arc::clone(&m);
        let older = std::thread::spawn(move || m1.request("first"));
        wait(&started);
        let newer = m.request("second");
        let older = older.join().unwrap();
        assert!(
            matches!(older, AdviceOutcome::Cancelled(CancelReason::Superseded)),
            "{older:?}"
        );
        assert!(matches!(newer, AdviceOutcome::Advice(_)), "{newer:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_critical_event_before_the_provider_starts_means_the_provider_is_not_called() {
        let (mut f, calls, started) = Fake::new(false);
        let release = Arc::new(AtomicBool::new(false));
        f.release = Some(release.clone());
        let m = Arc::new(ManualAdvice::new(f));
        let h = m.handle();
        let m1 = Arc::clone(&m);
        let running = std::thread::spawn(move || m1.request("first"));
        wait(&started);
        let m2 = Arc::clone(&m);
        let queued = std::thread::spawn(move || m2.request("second"));
        std::thread::sleep(Duration::from_millis(50));
        h.preempt_critical();
        release.store(true, Ordering::SeqCst);
        assert!(matches!(
            running.join().unwrap(),
            AdviceOutcome::Cancelled(_)
        ));
        let q = queued.join().unwrap();
        assert!(
            matches!(q, AdviceOutcome::Cancelled(CancelReason::CriticalPreempt)),
            "{q:?}"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn outcome_debug_never_shows_question_or_answer_text() {
        let (f, _, _) = Fake::new(false);
        let m = ManualAdvice::new(f);
        let out = m.request("QUESTION-TEXT-XYZ");
        let s = format!("{out:?}");
        assert!(
            !s.contains(SECRET) && !s.contains("QUESTION-TEXT-XYZ"),
            "{s}"
        );
    }

    #[test]
    fn production_source_has_no_logging_network_or_remote_names() {
        let src = include_str!("manual_advice.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap();
        for bad in [
            "println!",
            "eprintln!",
            "log::",
            "tracing::",
            "TcpStream",
            "reqwest",
            "http",
        ] {
            let hits = prod
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .filter(|l| l.contains(bad))
                .count();
            assert_eq!(hits, 0, "{bad}");
        }
    }
}

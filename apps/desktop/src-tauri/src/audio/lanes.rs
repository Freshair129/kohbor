#![allow(dead_code)]

use super::outcome::PlaybackEnd;
use kohbor_events::{Event, EventId};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::Thread;
use std::time::{Duration, Instant};

pub const CRITICAL_LANE: usize = 8;
pub const ORDINARY_LANE: usize = 64;
pub const CONTROL_LANE: usize = 32;
pub const OUT_LANE: usize = 256;
pub const AUDITION_ADMISSION_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectiveToneOutcome {
    Played,
    DeferredPlayed,
    Suppressed,
    Muted,
    Off,
}

impl ObjectiveToneOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Played => "played",
            Self::DeferredPlayed => "deferred_played",
            Self::Suppressed => "suppressed",
            Self::Muted => "muted",
            Self::Off => "off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditionRefusal {
    MatchActive,
    ActivePack,
    EventUnavailable,
    NoActivePack,
    Unmapped,
    VariantUnavailable,
    MediaStateUnknown,
    Busy,
    Muted,
    RateLimited,
}

impl AuditionRefusal {
    pub const fn code(self) -> &'static str {
        match self {
            Self::MatchActive => "AUDITION_MATCH_ACTIVE",
            Self::ActivePack => "AUDITION_ACTIVE_PACK",
            Self::EventUnavailable => "AUDITION_EVENT_UNAVAILABLE",
            Self::NoActivePack => "AUDITION_NO_ACTIVE_PACK",
            Self::Unmapped => "AUDITION_UNMAPPED",
            Self::VariantUnavailable => "AUDITION_VARIANT_UNAVAILABLE",
            Self::MediaStateUnknown => "AUDITION_MEDIA_STATE_UNKNOWN",
            Self::Busy => "AUDITION_BUSY",
            Self::Muted => "AUDITION_MUTED",
            Self::RateLimited => "AUDITION_RATE_LIMITED",
        }
    }
}

pub struct AuditionRequest {
    pub event: Event,
    pub variant_id: Option<String>,
    pub install_id: String,
    /// Present only when the media service verified and decoded a non-active pack.
    pub selected: Option<crate::audio::resolve::SelectedClip>,
    /// Active-pack overlay is opt-in. Installed-pack drawer previews are always false.
    pub overlay: bool,
    pub session_epoch: u64,
    pub sequence: u64,
    pub expires_at: Instant,
    pub reply: SyncSender<Result<(), AuditionRefusal>>,
}

#[derive(Debug)]
pub struct TickMsg {
    pub arrival: Instant,
    pub detected: Instant,
    pub at_ms: u64,
    pub session_epoch: u64,
    pub game_clock_seconds: Option<u64>,
    /// Verified own-hero identity from the admitted GSI payload, when available.
    pub own_hero: Option<String>,
    pub generation: u64,
    pub sequence: u64,
    pub events: Vec<Event>,
}

pub enum Control {
    Session {
        epoch: u64,
    },
    SetMuted {
        muted: bool,
        ack: SyncSender<bool>,
    },
    SwapTable {
        table: Arc<super::resolve::PrewarmTable>,
    },
    SinkReady(Box<dyn kohbor_audio::Sink + Send>),
    /// A generated objective cue is best-effort and may only use an idle sink.
    ObjectiveTone {
        pcm: kohbor_audio::pcm::Pcm,
        reply: SyncSender<ObjectiveToneOutcome>,
    },
    /// Blink booster cue: like an objective cue (idle sink only, never replaces game media),
    /// but dropped after `BOOSTER_CUE_WAIT_MS` because a late blink sound is misleading.
    BoosterCue {
        pcm: kohbor_audio::pcm::Pcm,
        reply: SyncSender<ObjectiveToneOutcome>,
    },
    /// Test-only missing-enemy siren (owner instruction 2026-11-30): like a booster cue (idle sink
    /// only, voice priority, an announcer clip preempts it, mute honoured) but with its own wait,
    /// because a late warning is misleading.
    RiskTestCue {
        pcm: kohbor_audio::pcm::Pcm,
        reply: SyncSender<ObjectiveToneOutcome>,
    },
    /// One synthesized clause of a spoken answer (48 kHz mono). Clauses of one `generation` play
    /// one after another on the Voice lane; a newer generation supersedes older speech, an older
    /// one is ignored. Best effort: dropped when muted, when the device is gone, or after
    /// `VOICE_WAIT_MS` behind a game clip.
    VoiceClause {
        generation: u64,
        pcm: kohbor_audio::pcm::Pcm,
    },
    /// One C6 interface sound (VOICE-006): an event-less, content-less cue for the voice turn. It
    /// is admitted at once or dropped, never queued, never waits, and never delays, preempts or
    /// fades another class. It plays under the process master gain and the global mute. The engine
    /// reports its reason as `EngineOut::InterfaceSound`, a log line only (no outcome record).
    InterfaceSound {
        cue: super::interface::InterfaceCue,
        pcm: kohbor_audio::pcm::Pcm,
    },
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    Sent,
    DroppedOrdinary,
    CriticalOverflow,
}

/// Lock-free callback used to cancel the active Voice turn on critical admission.
pub(crate) type TurnPreempt = std::sync::Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct EngineTx {
    critical: SyncSender<TickMsg>,
    ordinary: SyncSender<TickMsg>,
    audition: SyncSender<AuditionRequest>,
    control: SyncSender<Control>,
    thread: Thread,
    shared: Arc<EngineShared>,
}

pub struct EngineRx {
    pub(crate) critical: Receiver<TickMsg>,
    pub(crate) ordinary: Receiver<TickMsg>,
    pub(crate) audition: Receiver<AuditionRequest>,
    pub(crate) control: Receiver<Control>,
}

pub struct EngineShared {
    audition_match_active: AtomicBool,
    pub heartbeat_ms: AtomicU64,
    pub muted: AtomicBool,
    pub device_available: AtomicBool,
    pub lease_active: AtomicBool,
    pub fence: AtomicU64,
    pub dropped_ordinary: AtomicU64,
    pub critical_overflow: AtomicU64,
    pub out_dropped: AtomicU64,
    pub rebuilds: AtomicU32,
    pub degraded: AtomicBool,
    /// Bumped by `EngineTx::cancel_voice`; the engine cuts speech when it changes.
    pub voice_cancel: AtomicU64,
    /// Set by the engine when other audio preempted a Voice playback: 1 announcer level, 2 critical.
    pub voice_preempt: AtomicU8,
    /// Set once at startup. A critical offer calls it after the tick is queued (ADVICE-001).
    advice_preempt: std::sync::OnceLock<crate::voice::manual_advice::AdviceHandle>,
    turn_preempt: std::sync::OnceLock<TurnPreempt>,
    /// Required-sign-in output gate (S4). Unset in production: the process-wide gate is read instead.
    /// Tests set a private flag so they never share state.
    output_gate: std::sync::OnceLock<Arc<AtomicBool>>,
}

impl EngineShared {
    pub fn new() -> Self {
        Self {
            audition_match_active: AtomicBool::new(false),
            heartbeat_ms: AtomicU64::new(0),
            muted: AtomicBool::new(false),
            device_available: AtomicBool::new(false),
            lease_active: AtomicBool::new(false),
            fence: AtomicU64::new(0),
            dropped_ordinary: AtomicU64::new(0),
            critical_overflow: AtomicU64::new(0),
            out_dropped: AtomicU64::new(0),
            rebuilds: AtomicU32::new(0),
            degraded: AtomicBool::new(false),
            voice_cancel: AtomicU64::new(0),
            voice_preempt: AtomicU8::new(0),
            advice_preempt: std::sync::OnceLock::new(),
            turn_preempt: std::sync::OnceLock::new(),
            output_gate: std::sync::OnceLock::new(),
        }
    }

    /// Use `flag` as the output gate for this engine instead of the process-wide one. Set once.
    #[cfg(test)]
    pub(crate) fn set_output_gate(&self, flag: Arc<AtomicBool>) {
        let _ = self.output_gate.set(flag);
    }

    /// True when outputs may run. One atomic load; never waits on account code.
    pub(crate) fn output_open(&self) -> bool {
        match self.output_gate.get() {
            Some(flag) => flag.load(Ordering::Acquire),
            None => crate::output_gate::outputs_open(),
        }
    }

    pub fn audition_match_active(&self) -> bool {
        self.audition_match_active.load(Ordering::Acquire)
    }
}

pub enum EngineOut {
    Playback(serde_json::Value),
    PlaybackEnd {
        playback_id: kohbor_audio::PlaybackId,
        instance_id: String,
        end: PlaybackEnd,
    },
    ClipVariantInvalid {
        event_id: EventId,
        tier: Option<u8>,
        variant_id: String,
        clip_id: Option<String>,
        reason: &'static str,
    },
    ClipPlayed {
        event_id: String,
        variant: ClipVariantLog,
    },
    ClipQueued {
        event_id: String,
        tier: Option<u8>,
        variant: ClipVariantLog,
    },
    ClipDropped {
        event_id: String,
        tier: Option<u8>,
        outcome: kohbor_audio::Outcome,
        variant: Option<ClipVariantLog>,
    },
    ClipPreempted {
        from_event: String,
        to_event: String,
        fade_ms: u64,
    },
    ClipFinished {
        event_id: String,
        reason: String,
        expected_frames: Option<u64>,
        native_snapshot: Option<String>,
        render_thread_priority: Option<i32>,
    },
    Outcome(serde_json::Value),
    /// The reason of one C6 interface sound request, a closed outcome name. Written as a log line
    /// only: there is no audio outcome record for C6 (DEC-VOICE-ORB-O5-O8-20261220).
    InterfaceSound {
        cue: super::interface::InterfaceCue,
        reason: kohbor_audio::Outcome,
    },
    AuditionMatchChanged(bool),
    DeviceLost,
    /// The engine has no usable sink (startup, device loss, rebuild after a panic):
    /// the audio-device supervisor should open one and answer `Control::SinkReady`.
    NeedSink,
    /// A sink the engine no longer uses, handed over so it is dropped (and its render
    /// thread joined) off the engine thread.
    ReleaseSink(Box<dyn kohbor_audio::Sink + Send>),
    /// The previous prewarm table, handed over so the large free happens off the
    /// engine thread.
    ReleaseTable(Arc<super::resolve::PrewarmTable>),
    Latency {
        instance_id: String,
        event_type: Option<String>,
        t0_ms: u64,
        t1_us: u64,
        t2_us: u64,
        t3p_us: u64,
    },
}

#[derive(Clone, Debug)]
pub struct ClipVariantLog {
    pub variant_id: String,
    pub clip_id: Option<String>,
    pub selection: Option<String>,
    pub has_visual: bool,
}

impl EngineTx {
    pub fn offer_tick(&self, msg: TickMsg) -> Offer {
        let critical = msg.events.iter().any(|event| event.id.is_critical());
        let result = if critical {
            self.critical.try_send(msg)
        } else {
            self.ordinary.try_send(msg)
        };

        let offer = match result {
            Ok(()) => {
                self.thread.unpark();
                Offer::Sent
            }
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) if critical => {
                self.shared
                    .critical_overflow
                    .fetch_add(1, Ordering::Relaxed);
                Offer::CriticalOverflow
            }
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                self.shared.dropped_ordinary.fetch_add(1, Ordering::Relaxed);
                Offer::DroppedOrdinary
            }
        };
        if critical {
            // After the tick is queued and the engine unparked: two atomic adds, no lock, no wait.
            if let Some(advice) = self.shared.advice_preempt.get() {
                advice.preempt_critical();
            }
            if let Some(hook) = self.shared.turn_preempt.get() {
                hook();
            }
        }
        offer
    }

    /// Register the manual-advice handle that a critical offer preempts. Set once; later calls
    /// are ignored.
    pub(crate) fn set_advice_preempt(&self, handle: crate::voice::manual_advice::AdviceHandle) {
        let _ = self.shared.advice_preempt.set(handle);
    }

    /// Register the Voice cancellation callback. Set once; later calls are ignored.
    pub(crate) fn set_turn_preempt(&self, hook: TurnPreempt) {
        let _ = self.shared.turn_preempt.set(hook);
    }

    pub fn control(&self, message: Control) -> Result<(), Control> {
        match self.control.try_send(message) {
            Ok(()) => {
                self.thread.unpark();
                Ok(())
            }
            Err(TrySendError::Full(message)) | Err(TrySendError::Disconnected(message)) => {
                Err(message)
            }
        }
    }

    /// Cut current and queued speech (a new press). One atomic bump and an unpark: it never
    /// blocks and cannot be lost to a full lane.
    pub fn cancel_voice(&self) {
        self.shared.voice_cancel.fetch_add(1, Ordering::SeqCst);
        self.thread.unpark();
    }

    /// Take and clear the engine's "voice was preempted by other audio" code.
    pub fn take_voice_preempt(&self) -> u8 {
        self.shared.voice_preempt.swap(0, Ordering::SeqCst)
    }

    pub fn offer_audition(&self, request: AuditionRequest) -> Result<(), AuditionRefusal> {
        self.audition
            .try_send(request)
            .map_err(|_| AuditionRefusal::Busy)?;
        self.thread.unpark();
        Ok(())
    }

    pub fn set_audition_match_active(&self, active: bool) {
        if self
            .shared
            .audition_match_active
            .swap(active, Ordering::AcqRel)
            != active
        {
            self.thread.unpark();
        }
    }

    pub fn audition_match_active(&self) -> bool {
        self.shared.audition_match_active()
    }
}

pub fn lanes(thread: Thread, shared: Arc<EngineShared>) -> (EngineTx, EngineRx) {
    let (critical_tx, critical_rx) = mpsc::sync_channel(CRITICAL_LANE);
    let (ordinary_tx, ordinary_rx) = mpsc::sync_channel(ORDINARY_LANE);
    // A preview can neither occupy a real-event slot nor queue behind another preview.
    let (audition_tx, audition_rx) = mpsc::sync_channel(1);
    let (control_tx, control_rx) = mpsc::sync_channel(CONTROL_LANE);

    (
        EngineTx {
            critical: critical_tx,
            ordinary: ordinary_tx,
            audition: audition_tx,
            control: control_tx,
            thread,
            shared,
        },
        EngineRx {
            critical: critical_rx,
            ordinary: ordinary_rx,
            audition: audition_rx,
            control: control_rx,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{
        lanes, Control, EngineOut, EngineShared, Offer, TickMsg, CONTROL_LANE, CRITICAL_LANE,
        ORDINARY_LANE,
    };
    use kohbor_events::{Event, EventId};
    use std::sync::atomic::Ordering;
    use std::sync::{mpsc, Arc};
    use std::thread;
    use std::time::{Duration, Instant};

    fn event(id: EventId, at_ms: u64) -> Event {
        Event {
            id,
            tier: None,
            at_ms,
            payload: None,
        }
    }

    fn tick(sequence: u64, events: Vec<Event>) -> TickMsg {
        let now = Instant::now();
        TickMsg {
            arrival: now,
            detected: now,
            at_ms: sequence,
            session_epoch: 1,
            game_clock_seconds: None,
            own_hero: None,
            generation: 1,
            sequence,
            events,
        }
    }

    fn lanes_for_current_thread() -> (super::EngineTx, super::EngineRx, Arc<EngineShared>) {
        let shared = Arc::new(EngineShared::new());
        let (tx, rx) = lanes(thread::current(), shared.clone());
        (tx, rx, shared)
    }

    #[test]
    fn r1_critical_offer_calls_turn_hook_once_inside_offer_before_engine_steps() {
        use std::sync::atomic::AtomicU32;
        let (tx, rx, _) = lanes_for_current_thread();
        let calls = Arc::new(AtomicU32::new(0));
        let seen = calls.clone();
        let (hook_tx, hook_rx) = mpsc::channel();
        tx.set_turn_preempt(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
            let _ = hook_tx.send(thread::current().id());
        }));

        let offer_tx = tx.clone();
        let (offer_thread_tx, offer_thread_rx) = mpsc::channel();
        let offer_thread = thread::spawn(move || {
            let result = offer_tx.offer_tick(tick(1, vec![event(EventId::HealthDanger, 1)]));
            let _ = offer_thread_tx.send((thread::current().id(), result));
        });
        let (calling_thread, result) = offer_thread_rx
            .recv_timeout(Duration::from_millis(250))
            .unwrap();
        assert_eq!(result, Offer::Sent);
        assert_eq!(
            hook_rx.recv_timeout(Duration::from_millis(250)).unwrap(),
            calling_thread
        );
        offer_thread.join().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(rx.critical.try_recv().unwrap().sequence, 1);
    }

    #[test]
    fn r2_ordinary_and_empty_offers_never_call_turn_hook() {
        use std::sync::atomic::AtomicU32;
        let (tx, _rx, _) = lanes_for_current_thread();
        let calls = Arc::new(AtomicU32::new(0));
        let seen = calls.clone();
        tx.set_turn_preempt(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        assert_eq!(
            tx.offer_tick(tick(1, vec![event(EventId::HeroKill, 1)])),
            Offer::Sent
        );
        assert_eq!(tx.offer_tick(tick(2, vec![])), Offer::Sent);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn r3_unset_turn_hook_preserves_offer_results() {
        let (tx, rx, _) = lanes_for_current_thread();
        assert_eq!(tx.offer_tick(tick(1, vec![])), Offer::Sent);
        assert_eq!(
            tx.offer_tick(tick(2, vec![event(EventId::HealthDanger, 2)])),
            Offer::Sent
        );
        assert_eq!(rx.ordinary.try_recv().unwrap().sequence, 1);
        assert_eq!(rx.critical.try_recv().unwrap().sequence, 2);
        drop(rx.critical);
        assert_eq!(
            tx.offer_tick(tick(3, vec![event(EventId::HealthDanger, 3)])),
            Offer::CriticalOverflow
        );

        let (tx, _rx, _) = lanes_for_current_thread();
        for sequence in 0..ORDINARY_LANE as u64 {
            assert_eq!(tx.offer_tick(tick(sequence, vec![])), Offer::Sent);
        }
        assert_eq!(
            tx.offer_tick(tick(ORDINARY_LANE as u64, vec![])),
            Offer::DroppedOrdinary
        );
    }

    #[test]
    fn r4_critical_overflow_calls_turn_hook_even_when_disconnected() {
        use std::sync::atomic::AtomicU32;
        let (tx, rx, _) = lanes_for_current_thread();
        let calls = Arc::new(AtomicU32::new(0));
        let seen = calls.clone();
        tx.set_turn_preempt(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        drop(rx.critical);
        assert_eq!(
            tx.offer_tick(tick(1, vec![event(EventId::HealthDanger, 1)])),
            Offer::CriticalOverflow
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let (tx, _rx, _) = lanes_for_current_thread();
        let full_calls = Arc::new(AtomicU32::new(0));
        let seen = full_calls.clone();
        tx.set_turn_preempt(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        for sequence in 0..CRITICAL_LANE as u64 {
            assert_eq!(
                tx.offer_tick(tick(sequence, vec![event(EventId::HealthDanger, sequence)])),
                Offer::Sent
            );
        }
        assert_eq!(
            tx.offer_tick(tick(99, vec![event(EventId::HealthDanger, 99)])),
            Offer::CriticalOverflow
        );
        assert_eq!(full_calls.load(Ordering::SeqCst), CRITICAL_LANE as u32 + 1);
    }

    #[test]
    fn r5_second_turn_hook_registration_is_ignored() {
        use std::sync::atomic::AtomicU32;
        let (tx, _rx, _) = lanes_for_current_thread();
        let first_calls = Arc::new(AtomicU32::new(0));
        let second_calls = Arc::new(AtomicU32::new(0));
        let first = first_calls.clone();
        tx.set_turn_preempt(Arc::new(move || {
            first.fetch_add(1, Ordering::SeqCst);
        }));
        let second = second_calls.clone();
        tx.set_turn_preempt(Arc::new(move || {
            second.fetch_add(1, Ordering::SeqCst);
        }));
        tx.offer_tick(tick(1, vec![event(EventId::HealthDanger, 1)]));
        assert_eq!(first_calls.load(Ordering::SeqCst), 1);
        assert_eq!(second_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn r6_critical_offer_preempts_advice_and_voice_independently() {
        use crate::voice::manual_advice::AdviceHandle;
        use std::sync::atomic::AtomicU32;
        let (tx, _rx, _) = lanes_for_current_thread();
        let advice = AdviceHandle::default();
        tx.set_advice_preempt(advice.clone());
        let calls = Arc::new(AtomicU32::new(0));
        let seen = calls.clone();
        tx.set_turn_preempt(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        tx.offer_tick(tick(1, vec![event(EventId::HealthDanger, 1)]));
        assert_eq!(advice.critical_count(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    // ---- manual advice preempt hook (ADVICE-001) ----

    struct Slow {
        started: Arc<std::sync::atomic::AtomicBool>,
        release: Arc<std::sync::atomic::AtomicBool>,
    }
    impl kohbor_voice::answer::AnswerProvider for Slow {
        // Ignores abort on purpose: the worst case for the hook (provider busy, lock held).
        fn answer(
            &mut self,
            _: &kohbor_voice::stt::Transcript,
            _: &dyn Fn() -> bool,
        ) -> kohbor_voice::answer::AnswerReply {
            self.started.store(true, Ordering::SeqCst);
            let t = Instant::now();
            while !self.release.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(2));
            }
            kohbor_voice::answer::AnswerReply::State(kohbor_voice::answer::AnswerState::Timeout)
        }
    }

    #[test]
    fn a_critical_offer_preempts_running_advice_and_never_blocks_on_it() {
        use crate::voice::manual_advice::{AdviceOutcome, CancelReason, ManualAdvice};
        use std::sync::atomic::AtomicBool;
        let (tx, rx, _) = lanes_for_current_thread();
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let advice = Arc::new(ManualAdvice::new(Slow {
            started: started.clone(),
            release: release.clone(),
        }));
        tx.set_advice_preempt(advice.handle());
        let a2 = Arc::clone(&advice);
        let running = thread::spawn(move || a2.request("what next"));
        let wait = Instant::now();
        while !started.load(Ordering::SeqCst) {
            assert!(
                wait.elapsed() < Duration::from_secs(5),
                "advice never started"
            );
            thread::sleep(Duration::from_millis(2));
        }
        let at = Instant::now();
        assert_eq!(
            tx.offer_tick(tick(1, vec![event(EventId::HealthDanger, 1)])),
            Offer::Sent
        );
        assert!(
            at.elapsed() < Duration::from_millis(50),
            "critical offer waited on advice"
        );
        // The critical tick itself is in the critical lane, untouched by the hook.
        assert_eq!(rx.critical.try_recv().unwrap().sequence, 1);
        release.store(true, Ordering::SeqCst);
        let out = running.join().unwrap();
        assert!(
            matches!(out, AdviceOutcome::Cancelled(CancelReason::CriticalPreempt)),
            "{out:?}"
        );
    }

    #[test]
    fn an_ordinary_offer_leaves_advice_alone_and_an_unset_hook_changes_nothing() {
        use crate::voice::manual_advice::AdviceHandle;
        let (tx, _rx, _) = lanes_for_current_thread();
        // No hook set: offers behave as before.
        assert_eq!(tx.offer_tick(tick(0, vec![])), Offer::Sent);
        let handle = AdviceHandle::default();
        tx.set_advice_preempt(handle.clone());
        assert_eq!(
            tx.offer_tick(tick(1, vec![event(EventId::HeroKill, 1)])),
            Offer::Sent
        );
        assert_eq!(handle.critical_count(), 0);
        tx.offer_tick(tick(2, vec![event(EventId::HealthDanger, 2)]));
        assert_eq!(handle.critical_count(), 1);
    }

    #[test]
    fn a_critical_offer_that_overflows_still_preempts_advice() {
        use crate::voice::manual_advice::AdviceHandle;
        let (tx, rx, _) = lanes_for_current_thread();
        let handle = AdviceHandle::default();
        tx.set_advice_preempt(handle.clone());
        drop(rx.critical);
        assert_eq!(
            tx.offer_tick(tick(1, vec![event(EventId::HealthDanger, 1)])),
            Offer::CriticalOverflow
        );
        assert_eq!(handle.critical_count(), 1);
    }

    #[test]
    fn ordinary_overflow_drops_the_newest_tick_and_counts_it() {
        let (tx, rx, shared) = lanes_for_current_thread();
        for sequence in 0..ORDINARY_LANE as u64 {
            assert_eq!(tx.offer_tick(tick(sequence, vec![])), Offer::Sent);
        }

        assert_eq!(
            tx.offer_tick(tick(ORDINARY_LANE as u64, vec![])),
            Offer::DroppedOrdinary
        );
        assert_eq!(shared.dropped_ordinary.load(Ordering::Relaxed), 1);

        let queued: Vec<_> = rx.ordinary.try_iter().map(|msg| msg.sequence).collect();
        assert_eq!(queued, (0..ORDINARY_LANE as u64).collect::<Vec<_>>());
    }

    #[test]
    fn critical_tick_is_delivered_when_the_ordinary_lane_is_full() {
        let (tx, rx, _) = lanes_for_current_thread();
        for sequence in 0..ORDINARY_LANE as u64 {
            assert_eq!(tx.offer_tick(tick(sequence, vec![])), Offer::Sent);
        }

        assert_eq!(
            tx.offer_tick(tick(900, vec![event(EventId::HealthDanger, 900)],)),
            Offer::Sent
        );
        let critical = rx.critical.try_recv().unwrap();
        assert_eq!(critical.sequence, 900);
        assert_eq!(critical.events[0].id, EventId::HealthDanger);
        assert_eq!(rx.ordinary.try_iter().count(), ORDINARY_LANE);
    }

    #[test]
    fn mixed_critical_tick_travels_whole_and_keeps_event_order() {
        let (tx, rx, _) = lanes_for_current_thread();
        let ordered = vec![
            event(EventId::HeroKill, 11),
            event(EventId::HealthDanger, 11),
            event(EventId::MultiKill, 11),
        ];

        assert_eq!(tx.offer_tick(tick(11, ordered)), Offer::Sent);
        let delivered = rx.critical.try_recv().unwrap();
        assert_eq!(
            delivered
                .events
                .iter()
                .map(|item| item.id)
                .collect::<Vec<_>>(),
            [EventId::HeroKill, EventId::HealthDanger, EventId::MultiKill]
        );
        assert!(rx.ordinary.try_recv().is_err());
    }

    #[test]
    fn critical_overflow_is_counted_and_reported() {
        let (tx, rx, shared) = lanes_for_current_thread();
        for sequence in 0..CRITICAL_LANE as u64 {
            assert_eq!(
                tx.offer_tick(tick(sequence, vec![event(EventId::HealthDanger, sequence)],)),
                Offer::Sent
            );
        }

        assert_eq!(
            tx.offer_tick(tick(
                CRITICAL_LANE as u64,
                vec![event(EventId::HealthDanger, CRITICAL_LANE as u64)],
            )),
            Offer::CriticalOverflow
        );
        assert_eq!(shared.critical_overflow.load(Ordering::Relaxed), 1);
        assert_eq!(rx.critical.try_iter().count(), CRITICAL_LANE);
    }

    #[test]
    fn full_control_lane_returns_the_original_message() {
        let (tx, _rx, _) = lanes_for_current_thread();
        for _ in 0..CONTROL_LANE {
            let (ack, _ack_rx) = mpsc::sync_channel(1);
            assert!(tx.control(Control::SetMuted { muted: false, ack }).is_ok());
        }

        let (ack, ack_rx) = mpsc::sync_channel(1);
        let returned = match tx.control(Control::SetMuted { muted: true, ack }) {
            Err(message) => message,
            Ok(()) => panic!("full control lane accepted another message"),
        };
        match returned {
            Control::SetMuted { muted, ack } => {
                assert!(muted);
                ack.send(true).unwrap();
                assert_eq!(ack_rx.try_recv(), Ok(true));
            }
            _ => panic!("control lane returned a different message"),
        }
    }

    #[test]
    fn successful_tick_send_unparks_the_registered_thread() {
        let (tx, _rx, _) = lanes_for_current_thread();
        assert_eq!(tx.offer_tick(tick(1, vec![])), Offer::Sent);

        let started = Instant::now();
        thread::park_timeout(Duration::from_secs(5));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn successful_control_send_unparks_the_registered_thread() {
        let (tx, _rx, _) = lanes_for_current_thread();
        let (ack, _ack_rx) = mpsc::sync_channel(1);
        assert!(tx.control(Control::SetMuted { muted: false, ack }).is_ok());

        let started = Instant::now();
        thread::park_timeout(Duration::from_secs(5));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn offering_to_a_full_lane_returns_without_waiting() {
        let (tx, rx, _) = lanes_for_current_thread();
        for sequence in 0..ORDINARY_LANE as u64 {
            assert_eq!(tx.offer_tick(tick(sequence, vec![])), Offer::Sent);
        }

        let (done_tx, done_rx) = mpsc::channel();
        let sender = tx.clone();
        let worker = thread::spawn(move || {
            done_tx.send(sender.offer_tick(tick(1000, vec![]))).unwrap();
        });
        let result = done_rx.recv_timeout(Duration::from_secs(1));
        if result.is_err() {
            drop(rx);
            let _ = worker.join();
            panic!("offering to a full lane did not return promptly");
        }
        assert_eq!(result.unwrap(), Offer::DroppedOrdinary);
        drop(rx);
        worker.join().unwrap();
    }

    #[test]
    fn disconnected_tick_receivers_are_treated_as_full_lanes() {
        let (tx, rx, shared) = lanes_for_current_thread();
        drop(rx.ordinary);
        assert_eq!(tx.offer_tick(tick(1, vec![])), Offer::DroppedOrdinary);
        assert_eq!(shared.dropped_ordinary.load(Ordering::Relaxed), 1);

        let (tx, rx, shared) = lanes_for_current_thread();
        drop(rx.critical);
        assert_eq!(
            tx.offer_tick(tick(2, vec![event(EventId::HealthDanger, 2)])),
            Offer::CriticalOverflow
        );
        assert_eq!(shared.critical_overflow.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn engine_shared_starts_with_only_device_unavailable() {
        let shared = EngineShared::new();
        assert_eq!(shared.heartbeat_ms.load(Ordering::Relaxed), 0);
        assert!(!shared.muted.load(Ordering::Relaxed));
        assert!(!shared.device_available.load(Ordering::Relaxed));
        assert!(!shared.lease_active.load(Ordering::Relaxed));
        assert_eq!(shared.fence.load(Ordering::Relaxed), 0);
        assert_eq!(shared.dropped_ordinary.load(Ordering::Relaxed), 0);
        assert_eq!(shared.critical_overflow.load(Ordering::Relaxed), 0);
        assert_eq!(shared.out_dropped.load(Ordering::Relaxed), 0);
        assert_eq!(shared.rebuilds.load(Ordering::Relaxed), 0);
        assert!(!shared.degraded.load(Ordering::Relaxed));
    }

    #[test]
    fn tick_control_and_outbound_types_have_the_required_thread_contracts() {
        fn assert_send<T: Send>() {}

        assert_send::<TickMsg>();
        assert_send::<Control>();
        let _ = std::mem::size_of::<EngineOut>();
    }

    // This lexical scan strips `//` comments and test code; it does not parse Rust.
    fn production_region(source: &str) -> String {
        let mut result = String::new();
        for line in source.lines() {
            if line.trim_start().starts_with("#[cfg(test)]") {
                break;
            }
            let code = line.split_once("//").map_or(line, |(code, _)| code);
            result.push_str(code);
            result.push('\n');
        }
        result
    }

    #[test]
    fn critical_path_source_guard_is_lexical() {
        let sources = [
            ("clock.rs", include_str!("../clock.rs")),
            ("lanes.rs", include_str!("lanes.rs")),
        ];
        let forbidden = [
            "std::fs",
            "std::net",
            "Mutex",
            "RwLock",
            ".lock(",
            ".recv()",
            "thread::sleep",
            ".unwrap(",
            ".expect(",
            "panic!(",
        ];

        for (path, source) in sources {
            let production = production_region(source);
            for token in forbidden {
                assert!(
                    !production.contains(token),
                    "lexical source guard found {token} in {path}"
                );
            }
        }
    }
}

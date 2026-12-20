//! Live view of the push-to-talk voice agent for the always-on HUD (`voice_live`, control window
//! only). Everything here is a closed, bounded, in-memory projection of what the host already
//! knows: no speech, no text, no audio, no file, no log line.
//!
//! * `LiveTrace` is the event ring. It is fed by the host's existing `apply_event` (the state
//!   machine observer) and, for the first audible clause, by the existing `TapTts`.
//! * `MicLevel` is the level publisher: the capture wrapper hands it each block of samples, it
//!   keeps ONE integer (a held peak, 0..=100) and drops the samples at once.
//! * The ring holds at most `RING_CAPACITY` entries, is cleared on consent revoke and on exit, and
//!   its `Debug` prints only a count.

use super::host::StatusState;
use super::live_context::{facts_from_snapshot, LIVE_STATE_MAX_AGE_MS};
use super::ring::{RingSink, RingTracker};
use super::worker::{CancelKind, SttModel, VoiceEvent};
use kohbor_voice::Millis;
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Newest entries kept; the oldest is dropped first.
pub(crate) const RING_CAPACITY: usize = 32;
/// Stage budgets and the turn cap in milliseconds (DEC-MODELS). The answer provider returns one
/// whole reply, so `ANSWER_MS` is the 6 s total; the 3 s first-token limit is the sidecar's own.
pub(crate) const STT_BUDGET_MS: Millis = 5_000;
pub(crate) const ANSWER_BUDGET_MS: Millis = 6_000;
pub(crate) const TTS_FIRST_AUDIO_BUDGET_MS: Millis = 3_000;
pub(crate) const TURN_CAP_MS: Millis = 15_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Closed names of what happened. A new variant is a conscious change to this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LiveEvent {
    Press,
    MicOpen,
    Release,
    SttStart,
    SttDone,
    AnswerStart,
    AnswerDone,
    TtsFirstAudio,
    SpeakEnd,
    ShortInput,
    Preempt,
    Cancel,
    Failed,
    ConsentOff,
    SttLoading,
    SttReady,
    TtsLoading,
    TtsReady,
}

impl LiveEvent {
    /// Not part of a turn: consent refusals and model warm-up have no press to count from.
    fn ambient(self) -> bool {
        matches!(
            self,
            Self::ConsentOff
                | Self::SttLoading
                | Self::SttReady
                | Self::TtsLoading
                | Self::TtsReady
        )
    }

    fn ends_turn(self) -> bool {
        matches!(
            self,
            Self::SpeakEnd | Self::ShortInput | Self::Preempt | Self::Cancel | Self::Failed
        )
    }
}

/// One entry as the renderer sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LiveEntry {
    /// Turn counter of this process (1 = first press); 0 for events outside a turn.
    pub(crate) turn: u32,
    pub(crate) event: LiveEvent,
    /// Milliseconds since this turn's press; 0 outside a turn.
    pub(crate) t_ms: u64,
    /// Milliseconds before this reply was built.
    pub(crate) ago_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct BudgetFlags {
    pub(crate) stt_over: bool,
    pub(crate) answer_over: bool,
    pub(crate) tts_over: bool,
    pub(crate) turn_over: bool,
}

/// Whether the live game snapshot the answer reads is usable right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GameData {
    Fresh,
    Stale,
    Unknown,
}

/// Fresh: the snapshot is within the answer's age bound and has own-hero facts. Stale: it has an
/// age and that age is over the bound. Anything else is unknown (nothing readable, no age, no facts).
pub(crate) fn game_data_from_snapshot(snapshot: Option<&Value>) -> GameData {
    let Some(snapshot) = snapshot else {
        return GameData::Unknown;
    };
    let Some(age) = snapshot.pointer("/source/age_ms").and_then(Value::as_u64) else {
        return GameData::Unknown;
    };
    if age > LIVE_STATE_MAX_AGE_MS {
        return GameData::Stale;
    }
    if facts_from_snapshot(snapshot, LIVE_STATE_MAX_AGE_MS).is_some() {
        GameData::Fresh
    } else {
        GameData::Unknown
    }
}

/// Closed reply of `voice_live`. No speech, no text, no audio; counters and closed names only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct VoiceLiveReply {
    pub(crate) state: StatusState,
    pub(crate) elapsed_ms_in_state: u64,
    /// 0..=100, only meaningful while listening; 0 otherwise.
    pub(crate) live_mic_level: u8,
    pub(crate) turn: u32,
    /// Oldest first, at most `RING_CAPACITY`.
    pub(crate) events: Vec<LiveEntry>,
    pub(crate) budget: BudgetFlags,
    pub(crate) game_data: GameData,
    pub(crate) failure_stage: Option<&'static str>,
    pub(crate) failure_kind: Option<&'static str>,
}

/// What the trace itself can say; the host adds state, level, game data and failure names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TraceSnapshot {
    pub(crate) elapsed_ms_in_state: u64,
    pub(crate) turn: u32,
    pub(crate) events: Vec<LiveEntry>,
    pub(crate) budget: BudgetFlags,
}

struct Stamped {
    turn: u32,
    event: LiveEvent,
    at: Millis,
    t_ms: u64,
}

#[derive(Default)]
struct Inner {
    ring: VecDeque<Stamped>,
    turn: u32,
    turn_start: Millis,
    state_since: Millis,
    tts_marked_turn: u32,
}

/// The event ring plus the state clock. Cheap to clone (shared).
#[derive(Clone)]
pub(crate) struct LiveTrace {
    clock: Arc<dyn Fn() -> Millis + Send + Sync>,
    inner: Arc<Mutex<Inner>>,
    ring: Arc<RingTracker>,
}

impl fmt::Debug for LiveTrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveTrace")
            .field("events", &lock(&self.inner).ring.len())
            .finish()
    }
}

/// The closed events one worker event stands for, in order.
fn events_for(event: &VoiceEvent) -> &'static [LiveEvent] {
    match event {
        VoiceEvent::Preparing => &[LiveEvent::Press],
        VoiceEvent::Listening => &[LiveEvent::MicOpen],
        // The turn moves to transcription when the key is released.
        VoiceEvent::Transcribing => &[LiveEvent::Release, LiveEvent::SttStart],
        VoiceEvent::Answering => &[LiveEvent::SttDone, LiveEvent::AnswerStart],
        VoiceEvent::Speaking => &[LiveEvent::AnswerDone],
        VoiceEvent::Completed => &[LiveEvent::SpeakEnd],
        VoiceEvent::Cancelled(CancelKind::ShortInput) => &[LiveEvent::ShortInput],
        VoiceEvent::Cancelled(
            CancelKind::CriticalPreempt | CancelKind::AnnouncerPreempt | CancelKind::Superseded,
        ) => &[LiveEvent::Preempt],
        VoiceEvent::Cancelled(_) => &[LiveEvent::Cancel],
        VoiceEvent::Failed { .. } => &[LiveEvent::Failed],
        VoiceEvent::MicConsentOff => &[LiveEvent::ConsentOff],
        VoiceEvent::SttModel(SttModel::Loading) => &[LiveEvent::SttLoading],
        VoiceEvent::SttModel(SttModel::Ready) => &[LiveEvent::SttReady],
        VoiceEvent::TtsModel(SttModel::Loading) => &[LiveEvent::TtsLoading],
        VoiceEvent::TtsModel(SttModel::Ready) => &[LiveEvent::TtsReady],
        VoiceEvent::SttModel(SttModel::Cold)
        | VoiceEvent::TtsModel(SttModel::Cold)
        | VoiceEvent::Stopped => &[],
    }
}

/// Whether the worker event changes the host state (restarts "time in this state").
fn changes_state(event: &VoiceEvent) -> bool {
    !matches!(
        event,
        VoiceEvent::MicConsentOff | VoiceEvent::SttModel(_) | VoiceEvent::TtsModel(_)
    )
}

impl LiveTrace {
    pub(crate) fn new(clock: Arc<dyn Fn() -> Millis + Send + Sync>) -> Self {
        let now = clock();
        Self {
            clock,
            inner: Arc::new(Mutex::new(Inner {
                state_since: now,
                ..Inner::default()
            })),
            ring: Arc::new(RingTracker::new()),
        }
    }

    /// Record what a worker event means. Called from the host's `apply_event`.
    pub(crate) fn observe(&self, event: &VoiceEvent) {
        let now = (self.clock)();
        let mut inner = lock(&self.inner);
        if changes_state(event) {
            inner.state_since = now;
        }
        for live in events_for(event) {
            Self::push(&mut inner, *live, now);
        }
        drop(inner);
        self.ring.observe(event);
    }

    pub(crate) fn set_ring_sink(&self, sink: RingSink) {
        self.ring.set_sink(sink);
    }

    /// The first audible clause of the turn was synthesised (once per turn).
    pub(crate) fn record_tts_first_audio(&self) {
        let now = (self.clock)();
        let mut inner = lock(&self.inner);
        if inner.turn == 0 || inner.tts_marked_turn == inner.turn {
            return;
        }
        inner.tts_marked_turn = inner.turn;
        Self::push(&mut inner, LiveEvent::TtsFirstAudio, now);
    }

    fn push(inner: &mut Inner, event: LiveEvent, now: Millis) {
        if event == LiveEvent::Press {
            inner.turn = inner.turn.saturating_add(1);
            inner.turn_start = now;
        }
        let (turn, t_ms) = if event.ambient() || inner.turn == 0 {
            (0, 0)
        } else {
            (inner.turn, now.saturating_sub(inner.turn_start))
        };
        if inner.ring.len() == RING_CAPACITY {
            inner.ring.pop_front();
        }
        inner.ring.push_back(Stamped {
            turn,
            event,
            at: now,
            t_ms,
        });
    }

    /// Forget everything (consent revoked, app exit).
    pub(crate) fn clear(&self) {
        let now = (self.clock)();
        *lock(&self.inner) = Inner {
            state_since: now,
            ..Inner::default()
        };
    }

    /// `active`: a turn is running now (so open stages are judged against the clock).
    pub(crate) fn snapshot(&self, active: bool) -> TraceSnapshot {
        let now = (self.clock)();
        let inner = lock(&self.inner);
        let events = inner
            .ring
            .iter()
            .map(|e| LiveEntry {
                turn: e.turn,
                event: e.event,
                t_ms: e.t_ms,
                ago_ms: now.saturating_sub(e.at),
            })
            .collect();
        TraceSnapshot {
            elapsed_ms_in_state: now.saturating_sub(inner.state_since),
            turn: inner.turn,
            events,
            budget: budget_flags(&inner, now, active),
        }
    }
}

/// Judge the current turn's stages against their limits; an open stage runs against the clock
/// while the turn is active. Over means strictly more than the limit.
fn budget_flags(inner: &Inner, now: Millis, active: bool) -> BudgetFlags {
    if inner.turn == 0 {
        return BudgetFlags::default();
    }
    let of_turn = || inner.ring.iter().filter(|e| e.turn == inner.turn);
    let at = |event: LiveEvent| of_turn().find(|e| e.event == event).map(|e| e.at);
    let terminal = of_turn().find(|e| e.event.ends_turn()).map(|e| e.at);
    let span = |from: LiveEvent, to: LiveEvent| -> Option<u64> {
        let start = at(from)?;
        let end = at(to).or(terminal).or(active.then_some(now))?;
        Some(end.saturating_sub(start))
    };
    let over = |span: Option<u64>, limit: Millis| span.is_some_and(|ms| ms > limit);
    BudgetFlags {
        stt_over: over(span(LiveEvent::SttStart, LiveEvent::SttDone), STT_BUDGET_MS),
        answer_over: over(
            span(LiveEvent::AnswerStart, LiveEvent::AnswerDone),
            ANSWER_BUDGET_MS,
        ),
        tts_over: over(
            span(LiveEvent::AnswerDone, LiveEvent::TtsFirstAudio),
            TTS_FIRST_AUDIO_BUDGET_MS,
        ),
        turn_over: over(
            at(LiveEvent::Press).and_then(|start| {
                terminal
                    .or(active.then_some(now))
                    .map(|end| end.saturating_sub(start))
            }),
            TURN_CAP_MS,
        ),
    }
}

/// Peak sample magnitude to a 0..=100 meter value. A square-root curve, so ordinary speech (a few
/// percent of full scale) still moves the meter; silence is 0 and full scale is 100.
pub(crate) fn level_from_peak(peak: u32) -> u8 {
    let ratio = (f64::from(peak) / 32_768.0).clamp(0.0, 1.0);
    (ratio.sqrt() * 100.0).round() as u8
}

/// The level publisher. It stores one integer and never the samples.
#[derive(Clone, Default)]
pub(crate) struct MicLevel(Arc<AtomicU8>);

impl fmt::Debug for MicLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MicLevel")
    }
}

impl MicLevel {
    /// Called by the capture wrapper with each block it just read. Keeps the loudest value since
    /// the last `take`; the samples are not retained.
    pub(crate) fn publish(&self, samples: &[i16]) {
        let peak = samples
            .iter()
            .map(|s| i32::from(*s).unsigned_abs())
            .max()
            .unwrap_or(0);
        if peak > 0 {
            self.0.fetch_max(level_from_peak(peak), Ordering::Relaxed);
        }
    }

    /// The held peak, which then falls to 60 % so a meter polled a few times a second eases down.
    pub(crate) fn take(&self) -> u8 {
        self.0
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                Some((u16::from(v) * 6 / 10) as u8)
            })
            .unwrap_or(0)
    }

    /// The microphone closed.
    pub(crate) fn reset(&self) {
        self.0.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::worker::{CancelKind, SttModel, VoiceEvent};
    use kohbor_voice::pipeline::{FailureKind, FailureStage};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    fn rig() -> (LiveTrace, Arc<AtomicU64>) {
        let clock = Arc::new(AtomicU64::new(1_000));
        let read = Arc::clone(&clock);
        (
            LiveTrace::new(Arc::new(move || read.load(Ordering::SeqCst))),
            clock,
        )
    }

    fn at(clock: &AtomicU64, ms: u64) {
        clock.store(ms, Ordering::SeqCst);
    }

    fn names(trace: &LiveTrace, now_active: bool) -> Vec<LiveEvent> {
        trace
            .snapshot(now_active)
            .events
            .iter()
            .map(|e| e.event)
            .collect()
    }

    #[test]
    fn a_full_turn_maps_to_closed_events_with_time_since_the_press() {
        let (trace, clock) = rig();
        trace.observe(&VoiceEvent::Preparing);
        at(&clock, 1_120);
        trace.observe(&VoiceEvent::Listening);
        at(&clock, 3_120);
        trace.observe(&VoiceEvent::Transcribing);
        at(&clock, 3_900);
        trace.observe(&VoiceEvent::Answering);
        at(&clock, 5_000);
        trace.observe(&VoiceEvent::Speaking);
        trace.record_tts_first_audio();
        at(&clock, 5_400);
        trace.observe(&VoiceEvent::Completed);
        let snap = trace.snapshot(false);
        let got: Vec<(LiveEvent, u64)> = snap.events.iter().map(|e| (e.event, e.t_ms)).collect();
        assert_eq!(
            got,
            vec![
                (LiveEvent::Press, 0),
                (LiveEvent::MicOpen, 120),
                (LiveEvent::Release, 2_120),
                (LiveEvent::SttStart, 2_120),
                (LiveEvent::SttDone, 2_900),
                (LiveEvent::AnswerStart, 2_900),
                (LiveEvent::AnswerDone, 4_000),
                (LiveEvent::TtsFirstAudio, 4_000),
                (LiveEvent::SpeakEnd, 4_400),
            ]
        );
        assert!(snap.events.iter().all(|e| e.turn == 1));
        assert_eq!(snap.events[0].ago_ms, 4_400);
    }

    #[test]
    fn observe_forwards_a_full_turn_to_the_ring_sink_with_closed_fields_only() {
        let (trace, _clock) = rig();
        let emissions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink_emissions = Arc::clone(&emissions);
        trace.set_ring_sink(Box::new(move |emission| {
            sink_emissions.lock().unwrap().push(emission);
        }));

        for event in [
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Transcribing,
            VoiceEvent::Answering,
            VoiceEvent::Speaking,
            VoiceEvent::Completed,
        ] {
            trace.observe(&event);
        }

        let payload = serde_json::to_value(emissions.lock().unwrap().clone()).unwrap();
        assert_eq!(
            payload,
            serde_json::json!([
                {"state": "cold", "turn": 1, "player_started": true},
                {"state": "listening", "turn": 1, "player_started": true},
                {"state": "working", "turn": 1, "player_started": true},
                {"state": "speaking", "turn": 1, "player_started": true},
                null
            ])
        );
    }

    #[test]
    fn tts_first_audio_is_recorded_once_per_turn() {
        let (trace, _clock) = rig();
        trace.observe(&VoiceEvent::Preparing);
        trace.record_tts_first_audio();
        trace.record_tts_first_audio();
        trace.observe(&VoiceEvent::Preparing);
        trace.record_tts_first_audio();
        let count = names(&trace, true)
            .iter()
            .filter(|e| **e == LiveEvent::TtsFirstAudio)
            .count();
        assert_eq!(count, 2);
    }

    #[test]
    fn the_ring_is_bounded_and_drops_the_oldest() {
        let (trace, clock) = rig();
        for i in 0..(RING_CAPACITY as u64 * 3) {
            at(&clock, 1_000 + i);
            trace.observe(&VoiceEvent::Preparing);
        }
        let snap = trace.snapshot(true);
        assert_eq!(snap.events.len(), RING_CAPACITY);
        assert_eq!(snap.events.last().unwrap().turn, RING_CAPACITY as u32 * 3);
        assert_eq!(snap.events[0].turn, RING_CAPACITY as u32 * 2 + 1);
    }

    #[test]
    fn clear_empties_the_ring_the_turn_counter_and_the_budget() {
        let (trace, _clock) = rig();
        trace.observe(&VoiceEvent::Preparing);
        trace.observe(&VoiceEvent::Listening);
        trace.clear();
        let snap = trace.snapshot(false);
        assert!(snap.events.is_empty());
        assert_eq!(snap.turn, 0);
        assert_eq!(snap.budget, BudgetFlags::default());
    }

    #[test]
    fn cancel_kinds_fold_into_closed_events() {
        let cases = [
            (CancelKind::ShortInput, LiveEvent::ShortInput),
            (CancelKind::CriticalPreempt, LiveEvent::Preempt),
            (CancelKind::AnnouncerPreempt, LiveEvent::Preempt),
            (CancelKind::Superseded, LiveEvent::Preempt),
            (CancelKind::UserCancel, LiveEvent::Cancel),
            (CancelKind::ReleasedWhilePreparing, LiveEvent::Cancel),
            (CancelKind::Other, LiveEvent::Cancel),
        ];
        for (kind, want) in cases {
            let (trace, _clock) = rig();
            trace.observe(&VoiceEvent::Preparing);
            trace.observe(&VoiceEvent::Cancelled(kind));
            assert_eq!(
                names(&trace, false),
                vec![LiveEvent::Press, want],
                "{kind:?}"
            );
        }
    }

    #[test]
    fn failure_consent_and_model_events_have_no_turn_time() {
        let (trace, _clock) = rig();
        trace.observe(&VoiceEvent::MicConsentOff);
        trace.observe(&VoiceEvent::SttModel(SttModel::Loading));
        trace.observe(&VoiceEvent::TtsModel(SttModel::Ready));
        trace.observe(&VoiceEvent::SttModel(SttModel::Cold));
        let snap = trace.snapshot(false);
        let got: Vec<LiveEvent> = snap.events.iter().map(|e| e.event).collect();
        assert_eq!(
            got,
            vec![
                LiveEvent::ConsentOff,
                LiveEvent::SttLoading,
                LiveEvent::TtsReady
            ]
        );
        assert!(snap.events.iter().all(|e| e.turn == 0 && e.t_ms == 0));
        trace.observe(&VoiceEvent::Preparing);
        trace.observe(&VoiceEvent::Failed {
            stage: FailureStage::Stt,
            kind: FailureKind::Timeout,
        });
        assert_eq!(
            names(&trace, false).last().copied(),
            Some(LiveEvent::Failed)
        );
    }

    #[test]
    fn elapsed_in_state_restarts_on_each_state_change_but_not_on_model_events() {
        let (trace, clock) = rig();
        trace.observe(&VoiceEvent::Preparing);
        at(&clock, 1_500);
        trace.observe(&VoiceEvent::Listening);
        at(&clock, 2_000);
        trace.observe(&VoiceEvent::SttModel(SttModel::Loading));
        at(&clock, 2_250);
        assert_eq!(trace.snapshot(true).elapsed_ms_in_state, 750);
    }

    #[test]
    fn budget_flags_judge_each_stage_against_its_own_limit() {
        let (trace, clock) = rig();
        trace.observe(&VoiceEvent::Preparing);
        at(&clock, 2_000);
        trace.observe(&VoiceEvent::Listening);
        at(&clock, 3_000);
        trace.observe(&VoiceEvent::Transcribing);
        at(&clock, 8_000); // exactly 5 s: still within the limit
        trace.observe(&VoiceEvent::Answering);
        assert!(!trace.snapshot(true).budget.stt_over);
        at(&clock, 14_100); // 6.1 s answering so far
        let live = trace.snapshot(true).budget;
        assert!(live.answer_over && !live.stt_over && !live.turn_over);
        trace.observe(&VoiceEvent::Speaking);
        at(&clock, 17_100); // 3 s to the first audio: ok; the whole turn 16.1 s: over the cap
        trace.record_tts_first_audio();
        trace.observe(&VoiceEvent::Completed);
        let done = trace.snapshot(false).budget;
        assert!(done.answer_over && done.turn_over && !done.tts_over && !done.stt_over);
    }

    #[test]
    fn debug_shows_counts_only() {
        let (trace, _clock) = rig();
        trace.observe(&VoiceEvent::Preparing);
        let text = format!("{trace:?}");
        assert!(!text.contains("Press"));
        assert!(text.contains("events"));
    }

    #[test]
    fn events_serialise_as_closed_snake_case_names() {
        let (trace, _clock) = rig();
        trace.observe(&VoiceEvent::Preparing);
        trace.observe(&VoiceEvent::Transcribing);
        let json = serde_json::to_value(trace.snapshot(true).events).unwrap();
        assert_eq!(json[0]["event"], "press");
        assert_eq!(json[2]["event"], "stt_start");
        let keys: Vec<&str> = json[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys.len(), 4);
    }

    #[test]
    fn level_maps_peak_to_a_perceptual_percent_and_never_exceeds_100() {
        assert_eq!(level_from_peak(0), 0);
        assert_eq!(level_from_peak(32_768), 100);
        assert!(u32::from(level_from_peak(1_000)) > 1_000 * 100 / 32_768);
        assert_eq!(level_from_peak(u32::MAX), 100);
    }

    #[test]
    fn the_level_publisher_keeps_only_an_integer_and_decays_between_reads() {
        let level = MicLevel::default();
        assert_eq!(level.take(), 0);
        level.publish(&[0, -16_384, 100]);
        level.publish(&[200]); // a quieter chunk never lowers the held peak
        let first = level.take();
        assert!((70..=75).contains(&first), "{first}");
        let second = level.take();
        assert!(second < first && second > 0);
        level.reset();
        assert_eq!(level.take(), 0);
        level.publish(&[]);
        assert_eq!(level.take(), 0);
        assert_eq!(format!("{level:?}"), "MicLevel");
    }

    #[test]
    fn i16_min_does_not_overflow() {
        let level = MicLevel::default();
        level.publish(&[i16::MIN]);
        assert_eq!(level.take(), 100);
    }

    #[test]
    fn game_data_is_fresh_stale_or_unknown() {
        use serde_json::json;
        let fresh = json!({"source": {"age_ms": 1_200}, "own": {"fields": {}}});
        let stale = json!({"source": {"age_ms": 5_001}, "own": {"fields": {}}});
        let no_fields = json!({"source": {"age_ms": 100}});
        let no_age = json!({"own": {"fields": {}}});
        assert_eq!(game_data_from_snapshot(Some(&fresh)), GameData::Fresh);
        assert_eq!(game_data_from_snapshot(Some(&stale)), GameData::Stale);
        assert_eq!(game_data_from_snapshot(Some(&no_fields)), GameData::Unknown);
        assert_eq!(game_data_from_snapshot(Some(&no_age)), GameData::Unknown);
        assert_eq!(game_data_from_snapshot(None), GameData::Unknown);
    }
}

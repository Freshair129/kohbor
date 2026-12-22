use super::{RingSignal, RingSink, RingState, RingTracker};
use crate::voice::worker::{CancelKind, SttModel, VoiceEvent};
use kohbor_voice::pipeline::{FailureKind, FailureStage};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

type Emissions = Arc<Mutex<Vec<Option<RingSignal>>>>;

fn record_sink(emissions: &Emissions) -> RingSink {
    let emissions = Arc::clone(emissions);
    Box::new(move |signal| {
        emissions.lock().unwrap().push(signal);
    })
}

fn tracker_with_sink() -> (RingTracker, Emissions) {
    let tracker = RingTracker::new();
    let emissions = Arc::new(Mutex::new(Vec::new()));
    tracker.set_sink(record_sink(&emissions));
    (tracker, emissions)
}

fn signal(state: RingState, turn: u64) -> Option<RingSignal> {
    Some(RingSignal { state, turn })
}

fn recorded(emissions: &Emissions) -> Vec<Option<RingSignal>> {
    emissions.lock().unwrap().clone()
}

fn observe_all(tracker: &RingTracker, events: &[VoiceEvent]) {
    for event in events {
        tracker.observe(event);
    }
}

#[test]
fn t1_new_tracker_is_silent_and_late_sink_only_gets_later_emissions() {
    let tracker = RingTracker::new();
    let emissions = Arc::new(Mutex::new(Vec::new()));
    tracker.observe(&VoiceEvent::Preparing);
    tracker.set_sink(record_sink(&emissions));
    tracker.observe(&VoiceEvent::Listening);
    assert_eq!(recorded(&emissions), vec![signal(RingState::Listening, 1)]);
}

#[test]
fn t2_preparing_counts_turn_and_shows_cold_unless_both_models_are_ready() {
    for (stt, tts) in [
        (SttModel::Cold, SttModel::Ready),
        (SttModel::Loading, SttModel::Ready),
        (SttModel::Ready, SttModel::Cold),
        (SttModel::Ready, SttModel::Loading),
    ] {
        let (tracker, emissions) = tracker_with_sink();
        tracker.observe(&VoiceEvent::SttModel(stt));
        tracker.observe(&VoiceEvent::TtsModel(tts));
        assert!(recorded(&emissions).is_empty());
        tracker.observe(&VoiceEvent::Preparing);
        assert_eq!(recorded(&emissions), vec![signal(RingState::Cold, 1)]);
    }

    let (tracker, emissions) = tracker_with_sink();
    tracker.observe(&VoiceEvent::SttModel(SttModel::Ready));
    tracker.observe(&VoiceEvent::TtsModel(SttModel::Ready));
    tracker.observe(&VoiceEvent::Preparing);
    assert!(recorded(&emissions).is_empty());
    tracker.observe(&VoiceEvent::Preparing);
    // Lead alignment with CONTRACT-A2 T2: a second Preparing with both models Ready is silent, the turn number is 2.
    assert!(recorded(&emissions).is_empty());
    tracker.observe(&VoiceEvent::Listening);
    assert_eq!(recorded(&emissions), vec![signal(RingState::Listening, 2)]);

    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Completed,
            VoiceEvent::Preparing,
        ],
    );
    assert_eq!(recorded(&emissions), vec![signal(RingState::Cold, 1), None]);
}

#[test]
fn t3_active_worker_states_emit_and_transcribing_answering_are_one_working_emission() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Transcribing,
            VoiceEvent::Answering,
            VoiceEvent::Speaking,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            signal(RingState::Working, 1),
            signal(RingState::Speaking, 1),
        ]
    );
}

#[test]
fn t4_completed_emits_none_once_and_ends_the_turn() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Completed,
            VoiceEvent::Completed,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            None,
        ]
    );
}

#[test]
fn t5_every_cancel_kind_and_stopped_clear_once() {
    let cancel_kinds = [
        CancelKind::ShortInput,
        CancelKind::Superseded,
        CancelKind::CriticalPreempt,
        CancelKind::AnnouncerPreempt,
        CancelKind::UserCancel,
        CancelKind::ReleasedWhilePreparing,
        CancelKind::Other,
    ];
    for cancel in cancel_kinds {
        let (tracker, emissions) = tracker_with_sink();
        observe_all(
            &tracker,
            &[
                VoiceEvent::Preparing,
                VoiceEvent::Listening,
                VoiceEvent::Cancelled(cancel),
                VoiceEvent::Cancelled(cancel),
            ],
        );
        assert_eq!(
            recorded(&emissions),
            vec![
                signal(RingState::Cold, 1),
                signal(RingState::Listening, 1),
                None,
            ]
        );
    }

    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Stopped,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            None,
        ]
    );
}

#[test]
fn t6_failure_flashes_and_is_not_followed_by_none() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Failed {
                stage: FailureStage::Answer,
                kind: FailureKind::Unavailable,
            },
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            signal(RingState::Failed, 1),
        ]
    );
}

#[test]
fn t7_mic_consent_off_changes_neither_turn_nor_models() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[VoiceEvent::MicConsentOff, VoiceEvent::Preparing],
    );
    assert_eq!(recorded(&emissions), vec![signal(RingState::Cold, 1)]);
}

#[test]
fn t8_none_is_never_first_or_repeated() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Completed,
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Completed,
            VoiceEvent::Completed,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            None,
        ]
    );
}

#[test]
fn t9_cold_is_only_shown_for_a_press_never_by_model_changes_alone() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::SttModel(SttModel::Loading),
            VoiceEvent::TtsModel(SttModel::Cold),
        ],
    );
    assert!(recorded(&emissions).is_empty());
    tracker.observe(&VoiceEvent::Preparing);
    assert_eq!(recorded(&emissions), vec![signal(RingState::Cold, 1)]);
}

#[test]
fn t10_model_events_inside_turn_are_silent_and_keep_turn_number() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::SttModel(SttModel::Loading),
            VoiceEvent::TtsModel(SttModel::Ready),
            VoiceEvent::SttModel(SttModel::Cold),
            VoiceEvent::TtsModel(SttModel::Loading),
            VoiceEvent::Transcribing,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            signal(RingState::Working, 1),
        ]
    );
}

#[test]
fn t11_sink_can_reenter_observe_without_locking_or_reordering_emissions() {
    let tracker = Arc::new(RingTracker::new());
    let emissions = Arc::new(Mutex::new(Vec::new()));
    let reentered = Arc::new(AtomicBool::new(false));
    let sink_tracker = Arc::clone(&tracker);
    let sink_emissions = Arc::clone(&emissions);
    let sink_reentered = Arc::clone(&reentered);
    tracker.set_sink(Box::new(move |emission| {
        sink_emissions.lock().unwrap().push(emission);
        if emission.is_some_and(|value| value.state == RingState::Listening)
            && !sink_reentered.swap(true, Ordering::SeqCst)
        {
            sink_tracker.observe(&VoiceEvent::Transcribing);
        }
    }));

    observe_all(&tracker, &[VoiceEvent::Preparing, VoiceEvent::Listening]);
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            signal(RingState::Working, 1),
        ]
    );
}

#[test]
fn t12_serialization_has_exact_closed_shape_and_null_clear() {
    let value = serde_json::to_value(signal(RingState::Working, 7)).unwrap();
    assert_eq!(value, serde_json::json!({ "state": "working" }));
    assert_eq!(
        serde_json::to_value(Option::<RingSignal>::None).unwrap(),
        serde_json::Value::Null
    );
    assert_eq!(value.as_object().unwrap().len(), 1);
}

#[test]
fn t13_a_new_turn_after_a_failure_is_preceded_by_a_clear() {
    let failed = VoiceEvent::Failed {
        stage: FailureStage::Answer,
        kind: FailureKind::Unavailable,
    };
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::SttModel(SttModel::Ready),
            VoiceEvent::TtsModel(SttModel::Ready),
            VoiceEvent::Preparing,
            failed,
            VoiceEvent::Preparing,
            failed,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Failed, 1),
            None,
            signal(RingState::Failed, 2),
        ]
    );
}

#[test]
fn s1_ready_models_emit_listening_working_speaking_then_clear() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::SttModel(SttModel::Ready),
            VoiceEvent::TtsModel(SttModel::Ready),
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Transcribing,
            VoiceEvent::Answering,
            VoiceEvent::Speaking,
            VoiceEvent::Completed,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Listening, 1),
            signal(RingState::Working, 1),
            signal(RingState::Speaking, 1),
            None,
        ]
    );
}

#[test]
fn s2_cold_models_add_cold_state_to_normal_sequence() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Transcribing,
            VoiceEvent::Answering,
            VoiceEvent::Speaking,
            VoiceEvent::Completed,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            signal(RingState::Working, 1),
            signal(RingState::Speaking, 1),
            None,
        ]
    );
}

#[test]
fn s3_two_turns_keep_incremented_numbers_across_between_turn_model_events() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Completed,
            VoiceEvent::SttModel(SttModel::Ready),
            VoiceEvent::TtsModel(SttModel::Ready),
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            None,
            signal(RingState::Listening, 2),
        ]
    );
}

#[test]
fn s4_stt_failure_resets_stt_for_next_turn_cold_state() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::SttModel(SttModel::Ready),
            VoiceEvent::TtsModel(SttModel::Ready),
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Failed {
                stage: FailureStage::Stt,
                kind: FailureKind::Unavailable,
            },
            VoiceEvent::Preparing,
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Listening, 1),
            signal(RingState::Failed, 1),
            None,
            signal(RingState::Cold, 2),
        ]
    );
}

#[test]
fn s5_critical_preempt_while_speaking_clears_ring() {
    let (tracker, emissions) = tracker_with_sink();
    observe_all(
        &tracker,
        &[
            VoiceEvent::Preparing,
            VoiceEvent::Listening,
            VoiceEvent::Speaking,
            VoiceEvent::Cancelled(CancelKind::CriticalPreempt),
        ],
    );
    assert_eq!(
        recorded(&emissions),
        vec![
            signal(RingState::Cold, 1),
            signal(RingState::Listening, 1),
            signal(RingState::Speaking, 1),
            None,
        ]
    );
}

#[test]
fn s6_mic_consent_off_alone_is_silent_then_preparing_starts_turn_one() {
    let (tracker, emissions) = tracker_with_sink();
    tracker.observe(&VoiceEvent::MicConsentOff);
    assert!(recorded(&emissions).is_empty());
    tracker.observe(&VoiceEvent::Preparing);
    assert_eq!(recorded(&emissions), vec![signal(RingState::Cold, 1)]);
}

#[test]
fn a_panicking_sink_does_not_stall_later_emissions() {
    let tracker = RingTracker::new();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink_seen = Arc::clone(&seen);
    tracker.set_sink(Box::new(move |signal| {
        sink_seen.lock().unwrap().push(signal);
        if signal.map(|s| s.state) == Some(RingState::Cold) {
            panic!("sink failure");
        }
    }));
    tracker.observe(&VoiceEvent::Preparing);
    tracker.observe(&VoiceEvent::Listening);
    assert_eq!(seen.lock().unwrap().len(), 2);
}

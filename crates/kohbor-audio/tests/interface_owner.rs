//! C6 "interface sound": owner arbitration rules (slice B-1, tests written before the
//! implementation). EVENT-AUDIO-SPEC section 4 (class table, priority matrix row C6 and column C6,
//! the C6 paragraph) and section 5 (reasons).
//!
//! This whole binary is red by compile error until B-2 adds the sixth `AudioClass` variant; every
//! other test binary of the crate is untouched and keeps compiling. The variant name is written in
//! one place only (`common/interface.rs`, constant `C6`) and is the lead's decision.
mod common;
#[path = "common/interface.rs"]
mod interface;
use interface::{
    every_c6_decision, interface_request, long_request_of, notice_is_about, owner, play_long,
    request_of, SinkCall, C6, SPEC_REASONS,
};
use kohbor_audio::{
    AudioClass, CancelReason, Notice, Outcome, PlaybackId, VisualPhase, VisualState,
};

const C1_TO_C5: [AudioClass; 5] = [
    AudioClass::Critical,
    AudioClass::Correction,
    AudioClass::Notice,
    AudioClass::Ordinary,
    AudioClass::Voice,
];

// ---- (1) C6 on an idle owner plays -------------------------------------------------------

#[test]
fn c6_on_an_idle_owner_plays() {
    let mut o = owner();
    let log = o.sink().calls.clone();
    let decision = o
        .request(5, interface_request(100))
        .expect("decided at once");
    assert_eq!(decision.outcome, Outcome::Admitted);
    assert_eq!(decision.class, C6);
    assert_eq!(decision.playback_id, Some(PlaybackId(1)));
    assert_eq!(decision.decided_at_ms, 5);
    assert_eq!(*log.borrow(), vec![SinkCall::Submit(PlaybackId(1))]);
    assert_eq!(o.active(5), Some(PlaybackId(1)));
    assert_eq!(o.active_class(5), Some(C6));
    assert!(o.drain_notices().is_empty());
}

#[test]
fn c6_decision_carries_no_event_and_no_package_revision() {
    let mut o = owner();
    let decision = o.request(0, interface_request(100)).unwrap();
    assert_eq!(decision.outcome, Outcome::Admitted);
    assert_eq!(decision.event_type, None);
    assert_eq!(decision.package_revision, None);
}

#[test]
fn c6_ends_naturally_and_the_channel_is_idle_again() {
    let mut o = owner();
    o.request(0, interface_request(100)).unwrap();
    o.tick(100);
    // Only the channel state is asserted: the spec does not say which notice a natural end gives.
    assert_eq!(o.active(100), None);
    assert_eq!(o.active_class(100), None);
    let again = o.request(150, interface_request(100)).unwrap();
    assert_eq!(
        again.outcome,
        Outcome::Admitted,
        "a finished C6 is not 'active'"
    );
    assert_eq!(again.playback_id, Some(PlaybackId(2)));
}

#[test]
fn c6_plays_once_every_other_class_has_ended() {
    for earlier in C1_TO_C5 {
        let mut o = owner();
        let first = o.request(0, request_of(earlier)).unwrap();
        assert_eq!(first.outcome, Outcome::Admitted, "{earlier:?} start");
        let decision = o.request(150, interface_request(100)).unwrap();
        assert_eq!(
            decision.outcome,
            Outcome::Admitted,
            "C6 after a finished {earlier:?}"
        );
        assert_eq!(decision.playback_id, Some(PlaybackId(2)), "{earlier:?}");
    }
}

// ---- (2) C1 or C2 active: dropped as critical_active ------------------------------------

#[test]
fn c6_is_dropped_as_critical_active_when_c1_or_c2_is_active() {
    for active in [AudioClass::Critical, AudioClass::Correction] {
        let mut o = owner();
        let log = o.sink().calls.clone();
        play_long(&mut o, active);
        let decision = o
            .request(10_000, interface_request(100))
            .expect("a C6 request is decided at once, never queued");
        assert_eq!(decision.outcome, Outcome::CriticalActive, "over {active:?}");
        assert_eq!(decision.class, C6, "over {active:?}");
        assert_eq!(decision.playback_id, None, "over {active:?}");
        assert_eq!(decision.decided_at_ms, 10_000, "over {active:?}");
        assert_eq!(
            *log.borrow(),
            vec![SinkCall::Submit(PlaybackId(1))],
            "the drop touches neither the sink nor the critical playback ({active:?})"
        );
        assert_eq!(o.active(10_000), Some(PlaybackId(1)), "over {active:?}");
        assert_eq!(o.active_class(10_000), Some(active), "over {active:?}");
        assert!(o.drain_notices().is_empty(), "over {active:?}");
    }
}

// ---- (3) any of C3 to C6 active: dropped as channel_busy --------------------------------

#[test]
fn c6_is_dropped_as_channel_busy_when_any_of_c3_to_c6_is_active() {
    for active in [
        AudioClass::Notice,
        AudioClass::Ordinary,
        AudioClass::Voice,
        C6,
    ] {
        let mut o = owner();
        let log = o.sink().calls.clone();
        play_long(&mut o, active);
        let decision = o
            .request(10_000, interface_request(100))
            .expect("a C6 request is decided at once, never queued");
        assert_eq!(decision.outcome, Outcome::ChannelBusy, "over {active:?}");
        assert_eq!(decision.class, C6, "over {active:?}");
        assert_eq!(decision.playback_id, None, "over {active:?}");
        assert_eq!(
            *log.borrow(),
            vec![SinkCall::Submit(PlaybackId(1))],
            "a second C6 neither preempts nor replaces the playing one ({active:?})"
        );
        assert_eq!(o.active(10_000), Some(PlaybackId(1)), "over {active:?}");
        assert_eq!(o.active_class(10_000), Some(active), "over {active:?}");
        assert!(o.drain_notices().is_empty(), "over {active:?}");
    }
}

#[test]
fn c6_over_a_voice_answer_is_channel_busy_not_a_wait() {
    // Spec: "A C6 request made while the previous turn's spoken answer (C5) is still playing is
    // dropped as channel_busy."
    let mut o = owner();
    play_long(&mut o, AudioClass::Voice);
    let decision = o.request(1, interface_request(100)).unwrap();
    assert_eq!(decision.outcome, Outcome::ChannelBusy);
}

// ---- (4) C1 to C5 preempt a playing C6 without a fade, on time --------------------------

#[test]
fn every_other_class_preempts_a_playing_c6_with_a_hard_cut_and_no_fade() {
    for incoming in C1_TO_C5 {
        let mut o = owner();
        let log = o.sink().calls.clone();
        play_long(&mut o, C6);
        let decision = o
            .request(10_000, request_of(incoming))
            .unwrap_or_else(|| panic!("{incoming:?} over C6 is decided at once"));
        assert_eq!(decision.outcome, Outcome::Admitted, "{incoming:?} over C6");
        assert_eq!(decision.playback_id, Some(PlaybackId(2)), "{incoming:?}");
        assert_eq!(
            decision.decided_at_ms, 10_000,
            "{incoming:?} is not delayed"
        );
        // The cut is a plain `cancel` (no fade tail), and it comes before the new clip's own
        // submit, so it neither delays nor follows the incoming cue.
        assert_eq!(
            *log.borrow(),
            vec![
                SinkCall::Submit(PlaybackId(1)),
                SinkCall::Cancel(PlaybackId(1)),
                SinkCall::Submit(PlaybackId(2)),
            ],
            "{incoming:?} over C6: hard cut, no fade"
        );
        assert_eq!(
            o.drain_notices(),
            vec![Notice::Cancelled {
                id: PlaybackId(1),
                reason: CancelReason::Preempted,
                at_ms: 10_000,
            }],
            "{incoming:?} over C6: the C6 sound ends preempted at the request instant"
        );
        assert_eq!(o.active(10_000), Some(PlaybackId(2)), "{incoming:?}");
        assert_eq!(o.active_class(10_000), Some(incoming), "{incoming:?}");
    }
}

#[test]
fn a_cut_c6_never_reports_finished_afterwards() {
    for incoming in C1_TO_C5 {
        let mut o = owner();
        play_long(&mut o, C6);
        o.request(10_000, request_of(incoming)).unwrap();
        o.drain_notices();
        // Past the end the C6 clip would have had (20 s) and past the new clip's end.
        o.tick(40_000);
        let later = o.drain_notices();
        assert!(
            !later.iter().any(|n| notice_is_about(n, PlaybackId(1))),
            "{incoming:?}: the cut C6 is `preempted`, never `finished`: {later:?}"
        );
    }
}

#[test]
fn critical_cue_over_c6_is_decided_exactly_as_on_an_idle_owner() {
    // A C1 over a playing C6 is admitted at the request instant and takes no fade, so it is
    // decided the same as on an idle owner (MP-02, ALERT-001).
    let mut idle = owner();
    let on_idle = idle
        .request(10_000, request_of(AudioClass::Critical))
        .unwrap();
    let mut busy = owner();
    play_long(&mut busy, C6);
    let over_c6 = busy
        .request(10_000, request_of(AudioClass::Critical))
        .unwrap();
    assert_eq!(over_c6.outcome, on_idle.outcome);
    assert_eq!(over_c6.decided_at_ms, on_idle.decided_at_ms);
}

#[test]
fn c4_over_a_playing_c6_preempts_whatever_its_rank() {
    // Unlike C4 over C4 (strictly higher rank only), every C4 preempts C6.
    for rank in [0, 1, 90] {
        let mut o = owner();
        play_long(&mut o, C6);
        let mut ordinary = request_of(AudioClass::Ordinary);
        ordinary.ordinary_rank = rank;
        let decision = o.request(10_000, ordinary).unwrap();
        assert_eq!(decision.outcome, Outcome::Admitted, "rank {rank}");
    }
}

// ---- (5) C6 is never queued -------------------------------------------------------------

#[test]
fn a_dropped_c6_never_appears_later() {
    for active in [
        AudioClass::Critical,
        AudioClass::Correction,
        AudioClass::Notice,
        AudioClass::Ordinary,
        AudioClass::Voice,
        C6,
    ] {
        let mut o = owner();
        let log = o.sink().calls.clone();
        // 2.5 s clip, C6 request at 1 s, dropped. The clip ends INSIDE the 3,000 ms time to live a
        // queued request would have, so a C6 that was queued and not dropped would start at 2.5 s.
        let mut first = long_request_of(active);
        first.pcm = common::ms(2_500);
        o.request(0, first).unwrap();
        let dropped = o
            .request(1_000, interface_request(100))
            .expect("decided at once, so it is not queued");
        let expected = if matches!(active, AudioClass::Critical | AudioClass::Correction) {
            Outcome::CriticalActive
        } else {
            Outcome::ChannelBusy
        };
        assert_eq!(dropped.outcome, expected, "over {active:?}");
        // Past the end of the first clip, past the queue time to live and far later.
        for at in [2_500, 2_501, 4_001, 60_000] {
            o.tick(at);
            assert_eq!(
                o.drain_notices()
                    .into_iter()
                    .filter(|n| !notice_is_about(n, PlaybackId(1)))
                    .count(),
                0,
                "over {active:?}: nothing else may be decided at {at} ms"
            );
        }
        assert_eq!(
            *log.borrow(),
            vec![SinkCall::Submit(PlaybackId(1))],
            "over {active:?}: the dropped C6 is never submitted later"
        );
        assert_eq!(o.active(60_000), None, "over {active:?}");
    }
}

#[test]
fn a_dropped_c6_has_no_time_to_live_and_expires_nothing() {
    let mut o = owner();
    play_long(&mut o, AudioClass::Critical);
    o.request(10_000, interface_request(100)).unwrap();
    // A queued C2 or C4 would report `QueueExpired` here; a C6 has no queue entry to expire.
    o.tick(10_000 + 3_001);
    assert!(o.drain_notices().is_empty());
}

#[test]
fn c6_does_not_take_or_clear_the_waiting_c4_slot() {
    let mut o = owner();
    let log = o.sink().calls.clone();
    // C1 plays 2,500 ms; a C4 waits for it from 1,000 ms (TTL 3,000 ms).
    let mut critical = request_of(AudioClass::Critical);
    critical.pcm = common::ms(2_500);
    o.request(0, critical).unwrap();
    assert!(o.request(1_000, request_of(AudioClass::Ordinary)).is_none());
    let dropped = o.request(2_000, interface_request(100)).unwrap();
    assert_eq!(dropped.outcome, Outcome::CriticalActive);
    o.tick(2_500);
    let decided: Vec<_> = o
        .drain_notices()
        .into_iter()
        .filter_map(|n| match n {
            Notice::Decided(d) => Some(d),
            _ => None,
        })
        .collect();
    assert_eq!(decided.len(), 1, "exactly the waiting C4 is decided");
    assert_eq!(decided[0].class, AudioClass::Ordinary);
    assert_eq!(decided[0].outcome, Outcome::Admitted);
    assert_eq!(
        *log.borrow(),
        vec![
            SinkCall::Submit(PlaybackId(1)),
            SinkCall::Submit(PlaybackId(2))
        ],
        "the C6 request is never submitted, the waiting C4 is"
    );
}

#[test]
fn c6_does_not_replace_the_waiting_c2() {
    let mut o = owner();
    let mut critical = request_of(AudioClass::Critical);
    critical.pcm = common::ms(2_500);
    o.request(0, critical).unwrap();
    assert!(o
        .request(1_000, request_of(AudioClass::Correction))
        .is_none());
    o.request(2_000, interface_request(100)).unwrap();
    o.tick(2_500);
    let decided: Vec<_> = o
        .drain_notices()
        .into_iter()
        .filter_map(|n| match n {
            Notice::Decided(d) => Some(d),
            _ => None,
        })
        .collect();
    assert_eq!(decided.len(), 1);
    assert_eq!(decided[0].class, AudioClass::Correction);
    assert_eq!(decided[0].outcome, Outcome::Admitted);
}

// ---- (7) C6 reports only reasons of the closed set --------------------------------------

#[test]
fn c6_decisions_use_only_the_closed_reason_names_of_the_spec() {
    // Spec section 4 C6 paragraph names `admitted`, `preempted`, `channel_busy`,
    // `critical_active` and `muted`. `preempted` is the end of an earlier C6 playback (a
    // `Notice::Cancelled`), never the outcome of a request. Every decision, including a stale-session
    // C6 request (the spec names no C6 reason for it), must use a name of the closed set of 14.
    let mut seen = std::collections::BTreeSet::new();
    for (label, decision) in every_c6_decision() {
        assert_eq!(decision.class, C6, "{label}");
        let reason = decision.outcome.as_str();
        assert!(
            SPEC_REASONS.contains(&reason),
            "{label}: invented reason {reason}"
        );
        seen.insert(reason);
    }
    for named in ["admitted", "channel_busy", "critical_active", "muted"] {
        assert!(seen.contains(named), "{named} is reachable for C6");
    }
}

#[test]
fn c6_with_a_stale_session_is_not_played_and_uses_a_closed_reason() {
    let mut o = owner();
    let log = o.sink().calls.clone();
    let mut request = interface_request(100);
    request.session_epoch = 2; // the owner is in session 1
    let decision = o.request(0, request).expect("decided at once");
    assert_eq!(decision.class, C6);
    assert_eq!(decision.playback_id, None);
    assert_ne!(decision.outcome, Outcome::Admitted);
    assert!(SPEC_REASONS.contains(&decision.outcome.as_str()));
    assert!(log.borrow().is_empty());
    assert_eq!(o.active(0), None);
}

// ---- another class's visual tail (spec: a C6 sound "never delays, preempts or fades another
// class"; reviewer finding 2). Expected red against today's `owner.rs` once the variant exists:
// `start_internal` calls `cancel_tail(Preempted)` for any admitted request. Real finding for B-2.

/// A C4 clip of 100 ms with a 3,000 ms visual tail has ended; the tail is still showing at 200 ms.
fn owner_with_ended_clip_and_running_tail() -> kohbor_audio::AudioOwner<interface::RecordingSink> {
    let mut o = owner();
    let mut clip = request_of(AudioClass::Ordinary);
    clip.visual_tail_ms = 3_000;
    assert_eq!(o.request(0, clip).unwrap().outcome, Outcome::Admitted);
    o.tick(100);
    o.drain_notices();
    assert_eq!(
        o.visual(200),
        Some(VisualState {
            id: PlaybackId(1),
            phase: VisualPhase::Tail
        }),
        "precondition: the old clip's tail is on screen"
    );
    o
}

#[test]
fn c6_during_another_clips_tail_does_not_cancel_that_clip() {
    let mut o = owner_with_ended_clip_and_running_tail();
    let decision = o.request(200, interface_request(100)).unwrap();
    assert_eq!(decision.outcome, Outcome::Admitted, "the channel is idle");
    let notices = o.drain_notices();
    assert!(
        !notices.iter().any(|n| notice_is_about(n, PlaybackId(1))),
        "a finished clip must not get a `preempted` end from a C6 sound: {notices:?}"
    );
}

#[test]
fn c6_during_another_clips_tail_leaves_that_tail_on_screen() {
    // Reading (the lead may reject it): a C6 sound has no visual state of its own, so `visual()`
    // keeps reporting the older clip's tail. Spec section 4 is silent on `visual()` for C6.
    let mut o = owner_with_ended_clip_and_running_tail();
    o.request(200, interface_request(100)).unwrap();
    assert_eq!(
        o.visual(250),
        Some(VisualState {
            id: PlaybackId(1),
            phase: VisualPhase::Tail
        })
    );
}

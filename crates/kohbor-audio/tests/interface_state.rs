//! C6 "interface sound": global mute and fences (slice B-1, tests written before the
//! implementation). EVENT-AUDIO-SPEC section 4 "Mute": the global mute silences C1 through C6.
//!
//! Red by compile error until B-2 adds the sixth `AudioClass` variant; see `interface_owner.rs`.
mod common;
#[path = "common/interface.rs"]
mod interface;
use interface::{interface_request, owner, play_long, request_of, SinkCall, C6};
use kohbor_audio::{AudioClass, CancelReason, Notice, Outcome, PlaybackId};

#[test]
fn c6_is_dropped_as_muted_while_global_mute_is_on() {
    let mut o = owner();
    let log = o.sink().calls.clone();
    o.set_muted(0, true);
    let decision = o
        .request(1, interface_request(100))
        .expect("a muted request is decided at once");
    assert_eq!(decision.outcome, Outcome::Muted);
    assert_eq!(decision.class, C6);
    assert_eq!(decision.playback_id, None);
    assert!(log.borrow().is_empty(), "a muted C6 never reaches the sink");
    assert!(o.drain_notices().is_empty());
    assert_eq!(o.active(1), None);
}

#[test]
fn global_mute_silences_every_class_from_c1_to_c6() {
    for class in [
        AudioClass::Critical,
        AudioClass::Correction,
        AudioClass::Notice,
        AudioClass::Ordinary,
        AudioClass::Voice,
        C6,
    ] {
        let mut o = owner();
        let log = o.sink().calls.clone();
        o.set_muted(0, true);
        let decision = o.request(1, request_of(class)).expect("decided at once");
        assert_eq!(decision.outcome, Outcome::Muted, "{class:?}");
        assert_eq!(decision.class, class, "{class:?}");
        assert!(log.borrow().is_empty(), "{class:?}");
    }
}

// The next two tests are a GUARD for existing `set_muted` behaviour (a cut with `CancelReason::Muted`,
// "off restores nothing"), applied to C6; the spec's C6 rule is only that a muted request is `muted`.
#[test]
fn mute_cuts_a_playing_c6_with_the_muted_reason() {
    let mut o = owner();
    let log = o.sink().calls.clone();
    play_long(&mut o, C6);
    o.set_muted(1_000, true);
    assert_eq!(
        o.drain_notices(),
        vec![Notice::Cancelled {
            id: PlaybackId(1),
            reason: CancelReason::Muted,
            at_ms: 1_000,
        }]
    );
    assert_eq!(
        *log.borrow(),
        vec![
            SinkCall::Submit(PlaybackId(1)),
            SinkCall::Cancel(PlaybackId(1))
        ]
    );
    assert_eq!(o.active(1_000), None);
}

#[test]
fn unmute_restores_nothing_and_a_new_c6_plays_again() {
    let mut o = owner();
    play_long(&mut o, C6);
    o.set_muted(1_000, true);
    o.drain_notices();
    assert_eq!(
        o.request(1_500, interface_request(100)).unwrap().outcome,
        Outcome::Muted
    );
    o.set_muted(2_000, false);
    assert_eq!(o.active(2_000), None, "unmute restores no cut C6 sound");
    assert!(o.drain_notices().is_empty());
    let decision = o.request(2_500, interface_request(100)).unwrap();
    assert_eq!(decision.outcome, Outcome::Admitted);
    assert_eq!(decision.playback_id, Some(PlaybackId(2)));
}

// ---- fences. Spec section 4: a C6 sound "carries no ... media package", so a package revision
// change must not cut it. The session-change case is NOT asserted: the spec is silent (open
// question for the owner).

#[test]
fn a_package_revision_change_does_not_cut_a_playing_c6() {
    let mut o = owner();
    let log = o.sink().calls.clone();
    play_long(&mut o, C6);
    o.set_revision(1_000, 2);
    assert!(
        o.drain_notices().is_empty(),
        "no cancel notice for the C6 sound"
    );
    assert_eq!(o.active(1_000), Some(PlaybackId(1)));
    assert_eq!(o.active_class(1_000), Some(C6));
    assert_eq!(*log.borrow(), vec![SinkCall::Submit(PlaybackId(1))]);
}

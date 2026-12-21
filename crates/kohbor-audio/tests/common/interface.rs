//! Helpers for the C6 "interface sound" tests (slice B-1, EVENT-AUDIO-SPEC section 4, VOICE-006).
//!
//! Included by the new `interface_*.rs` test binaries with
//! `#[path = "common/interface.rs"] mod interface;` and NOT from `common/mod.rs`, so every
//! existing test binary keeps compiling while the sixth class does not exist yet.
//!
//! Naming assumption (the lead's decision, not the spec's): the sixth class is
//! `AudioClass::Interface`, log string `"interface"`. This is the ONLY file that spells the variant
//! name; tests use [`C6`]. A rename is one line here (plus `C6_LOG_STRING`).
//!
//! API assumption: `AudioOwner::request` keeps its signature and returns `Some(Decision)` for a
//! C6 request, with `Decision::class == AudioClass::Interface` and `Decision::outcome` one of the
//! closed reasons. A C6 request carries no event and no package revision.
#![allow(dead_code)]
use crate::common;
use kohbor_audio::{
    AudioClass, AudioOwner, Config, Decision, Notice, PlaybackId, Request, Sink, SinkError,
};
use std::{cell::RefCell, rc::Rc};

/// The sixth audio class (C6 interface sound). The one place the variant name is written.
pub const C6: AudioClass = AudioClass::Interface;
/// Its log string, as assumed by the lead's naming reading.
pub const C6_LOG_STRING: &str = "interface";

/// The closed set of outcome reason names (EVENT-AUDIO-SPEC section 5).
pub const SPEC_REASONS: [&str; 14] = [
    "admitted",
    "preempted",
    "unmapped",
    "invalid_media",
    "inert",
    "not_voiced",
    "detector_unavailable",
    "stale_session",
    "superseded_revision",
    "critical_active",
    "channel_busy",
    "lower_rank_same_tick",
    "cooldown",
    "muted",
];

/// Everything the sink was asked to do, including the fade variant of cancel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SinkCall {
    Submit(PlaybackId),
    Cancel(PlaybackId),
    CancelWithFade(PlaybackId, usize),
}

/// Fake sink that records fades. `common::FakeSink` cannot: it does not override `cancel_with_fade`.
#[derive(Default)]
pub struct RecordingSink {
    pub calls: Rc<RefCell<Vec<SinkCall>>>,
}

impl Sink for RecordingSink {
    fn submit(&mut self, id: PlaybackId, _: kohbor_audio::pcm::Pcm) -> Result<(), SinkError> {
        self.calls.borrow_mut().push(SinkCall::Submit(id));
        Ok(())
    }
    fn cancel(&mut self, id: PlaybackId) {
        self.calls.borrow_mut().push(SinkCall::Cancel(id));
    }
    fn cancel_with_fade(&mut self, id: PlaybackId, fade_samples: usize) {
        self.calls
            .borrow_mut()
            .push(SinkCall::CancelWithFade(id, fade_samples));
    }
}

/// Owner in session 1, revision 1, like `common::owner()`, but on a fade-recording sink.
pub fn owner() -> AudioOwner<RecordingSink> {
    let mut owner = AudioOwner::new(RecordingSink::default(), Config::default());
    owner.set_session(0, 1);
    owner.set_revision(0, 1);
    owner
}

/// A C6 request of `duration_ms` of sound: no event, no package revision, no episode, no visual.
pub fn interface_request(duration_ms: usize) -> Request {
    Request {
        instance_id: "interface_1".into(),
        event_type: None,
        session_epoch: 1,
        class: C6,
        ordinary_rank: 0,
        episode: None,
        package_revision: None,
        pcm: common::ms(duration_ms),
        visual_tail_ms: 0,
    }
}

/// A request of any class, 100 ms long. C1 to C5 use `common::request`; C6 uses `interface_request`.
pub fn request_of(class: AudioClass) -> Request {
    if class == C6 {
        interface_request(100)
    } else {
        let mut request = common::request(class);
        request.episode = Some("new".into());
        request
    }
}

/// A request of any class long enough (20 s) to still be playing when the test acts at 10 s.
pub fn long_request_of(class: AudioClass) -> Request {
    let mut request = if class == C6 {
        interface_request(20_000)
    } else {
        common::request(class)
    };
    request.pcm = common::ms(20_000);
    request.episode = Some("old".into());
    request
}

/// Start `class` on an idle owner at t = 0 and check that it was admitted as playback 1.
pub fn play_long(owner: &mut AudioOwner<RecordingSink>, class: AudioClass) {
    let decision = owner
        .request(0, long_request_of(class))
        .expect("an idle owner decides at once");
    assert_eq!(
        decision.outcome,
        kohbor_audio::Outcome::Admitted,
        "{class:?} start"
    );
    assert_eq!(
        decision.playback_id,
        Some(PlaybackId(1)),
        "{class:?} start id"
    );
    assert!(
        owner.drain_notices().is_empty(),
        "{class:?} start leaves no notice"
    );
}

/// True when a notice is about playback `id`, in any of its three forms.
pub fn notice_is_about(notice: &Notice, id: PlaybackId) -> bool {
    match notice {
        Notice::Cancelled { id: other, .. } | Notice::Finished { id: other, .. } => *other == id,
        Notice::Decided(decision) => decision.playback_id == Some(id),
    }
}

/// Every C6 decision the owner can reach through `request`, with a label for failure messages.
/// Used to check that C6 only ever reports reasons of the closed set (spec sections 4 and 5).
pub fn every_c6_decision() -> Vec<(String, Decision)> {
    let mut seen = Vec::new();
    // Idle.
    let mut o = owner();
    seen.push((
        "idle".to_owned(),
        o.request(0, interface_request(100)).expect("idle decides"),
    ));
    // Against each class playing.
    for active in [
        AudioClass::Critical,
        AudioClass::Correction,
        AudioClass::Notice,
        AudioClass::Ordinary,
        AudioClass::Voice,
        C6,
    ] {
        let mut o = owner();
        play_long(&mut o, active);
        seen.push((
            format!("over {active:?}"),
            o.request(10_000, interface_request(100))
                .expect("a C6 request is never queued, so it is decided at once"),
        ));
    }
    // A request of a stale session (the spec does not name a C6 reason for it: the name must still
    // come from the closed set).
    let mut o = owner();
    let mut stale = interface_request(100);
    stale.session_epoch = 2;
    seen.push((
        "stale session".to_owned(),
        o.request(0, stale).expect("stale decides"),
    ));
    // Global mute.
    let mut o = owner();
    o.set_muted(0, true);
    seen.push((
        "muted".to_owned(),
        o.request(1, interface_request(100)).expect("muted decides"),
    ));
    seen
}

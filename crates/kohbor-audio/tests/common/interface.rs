//! Helpers for the C6 "interface sound" tests (slice B-1, EVENT-AUDIO-SPEC section 4, VOICE-006).
//!
//! Included by `owner_matrix.rs`, `owner_state.rs` and `contract.rs` with
//! `#[path = "common/interface.rs"] mod interface;` and NOT from `common/mod.rs`, so the many
//! existing tests that use `common` keep compiling while the sixth class does not exist yet.
//!
//! Naming assumption (for the lead): the sixth class is `AudioClass::Interface`, log string
//! `"interface"`. The spec names it "interface sound" / "C6" and DEC-VOICE-ORB-O5-O8-20261220 uses
//! the word `interface` for the schema value it refuses to add.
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
        class: AudioClass::Interface,
        ordinary_rank: 0,
        episode: None,
        package_revision: None,
        pcm: common::ms(duration_ms),
        visual_tail_ms: 0,
    }
}

/// A request of any class, 100 ms long. C1 to C5 use `common::request`; C6 uses `interface_request`.
pub fn request_of(class: AudioClass) -> Request {
    if class == AudioClass::Interface {
        interface_request(100)
    } else {
        let mut request = common::request(class);
        request.episode = Some("new".into());
        request
    }
}

/// A request of any class long enough (20 s) to still be playing when the test acts at 10 s.
pub fn long_request_of(class: AudioClass) -> Request {
    let mut request = if class == AudioClass::Interface {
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
        AudioClass::Interface,
    ] {
        let mut o = owner();
        play_long(&mut o, active);
        seen.push((
            format!("over {active:?}"),
            o.request(10_000, interface_request(100))
                .expect("a C6 request is never queued, so it is decided at once"),
        ));
    }
    // Global mute.
    let mut o = owner();
    o.set_muted(0, true);
    seen.push((
        "muted".to_owned(),
        o.request(1, interface_request(100)).expect("muted decides"),
    ));
    seen
}

/// SHA-256 as lowercase hex, over `bytes` with every CR removed (the repository stores LF; a
/// Windows checkout with autocrlf would otherwise change the digest of an unchanged file).
pub fn sha256_hex_lf(bytes: &[u8]) -> String {
    let data: Vec<u8> = bytes.iter().copied().filter(|b| *b != b'\r').collect();
    sha256_hex(&data)
}

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (state, add) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *state = state.wrapping_add(add);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

/// Names of the variants of `pub enum <name> { ... }` in a Rust source text (doc comments and
/// attributes skipped; payload variants are not expected and not handled).
pub fn enum_variants(source: &str, name: &str) -> Vec<String> {
    let header = format!("pub enum {name} {{");
    let start = source
        .find(&header)
        .unwrap_or_else(|| panic!("`{header}` not found"))
        + header.len();
    let body = &source[start..];
    let body = &body[..body.find('}').expect("enum end")];
    body.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with('#'))
        .map(|l| l.trim_end_matches(',').to_owned())
        .collect()
}

use super::fake_sink::{table, tick, Call, FakeSink, Harness};
use super::lanes::{
    AuditionRefusal, AuditionRequest, Control, EngineOut, ObjectiveToneOutcome, Offer,
};
use super::outcome::PlaybackEnd;
use super::resolve::{
    Clip, Entry, PrewarmTable, SelectedClip, VariantMedia, VariantSelection, VariantSet,
};
use super::slot_sink::SlotSink;
use kohbor_audio::{PlaybackId, Sink, SinkEvent};
use kohbor_events::{Event, EventId};
use serde_json::Value;
use std::sync::{atomic::Ordering, mpsc, Arc};
use std::time::{Duration, Instant};

const SAFE: u64 = 9_007_199_254_740_991;
fn valid_id(s: &str, max: usize) -> bool {
    (8..=max).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn valid_event(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .skip(1)
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
fn check_record(v: &Value) {
    assert!(
        super::outcome::is_valid_record(v),
        "audio-outcome 1.1.0 shape"
    );
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../../contracts/audio-outcome.schema.json"
    ))
    .unwrap();
    assert_eq!(
        schema["additionalProperties"], false,
        "schema remains closed"
    );
    let obj = v.as_object().expect("outcome object");
    let required = schema["required"].as_array().unwrap();
    assert_eq!(obj.len(), required.len(), "outcome closed schema");
    for key in required {
        assert!(
            obj.contains_key(key.as_str().unwrap()),
            "outcome required {key}"
        );
    }
    assert_eq!(
        v["schema_version"], schema["properties"]["schema_version"]["const"],
        "schema version"
    );
    assert!(
        v["instance_id"].as_str().is_some_and(|s| valid_id(s, 96)),
        "outcome instance id"
    );
    for field in ["audio_class", "outcome"] {
        assert!(
            schema["properties"][field]["enum"]
                .as_array()
                .unwrap()
                .contains(&v[field]),
            "outcome enum {field}"
        );
    }
    assert!(
        v["session_epoch"]
            .as_u64()
            .is_some_and(|n| (1..=SAFE).contains(&n)),
        "outcome session"
    );
    assert!(
        v["decided_monotonic_ms"]
            .as_u64()
            .is_some_and(|n| n <= SAFE),
        "outcome time"
    );
    assert!(
        v["package_revision"].is_null()
            || v["package_revision"]
                .as_u64()
                .is_some_and(|n| (1..=SAFE).contains(&n)),
        "outcome revision"
    );
    if matches!(v["outcome"].as_str(), Some("admitted" | "preempted")) {
        assert!(
            v["playback_id"].as_str().is_some_and(|s| valid_id(s, 64)),
            "outcome playback id"
        );
    } else {
        assert!(v["playback_id"].is_null(), "non-admitted playback id null");
    }
    if v["audio_class"] == "voice" {
        assert!(
            v["event_type"].is_null() && v["package_revision"].is_null(),
            "voice fields null"
        );
    } else {
        assert!(
            v["event_type"].as_str().is_some_and(valid_event),
            "outcome event type"
        );
        if v["outcome"] == "admitted" {
            assert!(v["package_revision"].is_u64(), "admitted revision");
        }
    }
    assert_ne!(
        v["outcome"], "superseded_revision",
        "host request always uses held fence"
    );
}
fn check_playback(v: &Value) {
    let obj = v.as_object().expect("playback object");
    assert!(
        v["playback_id"].as_str().is_some_and(|s| valid_id(s, 64)),
        "I1 id"
    );
    assert!(v["at_ms"].as_u64().is_some(), "I1 time");
    let fields: &[&str] = if v["kind"] == "ended" {
        assert!(
            [
                "finished",
                "cancelled_preempted",
                "cancelled_session",
                "cancelled_revision",
                "cancelled_muted",
                "cancelled_device_lost"
            ]
            .contains(&v["reason"].as_str().unwrap_or("")),
            "I1 reason"
        );
        &["kind", "playback_id", "reason", "at_ms"]
    } else {
        assert_eq!(v["kind"], "started", "I1 kind");
        assert!(
            ["critical", "correction", "notice", "ordinary", "voice"]
                .contains(&v["class"].as_str().unwrap_or("")),
            "I1 class"
        );
        assert!(
            v["event_type"].is_null() || v["event_type"].as_str().is_some_and(valid_event),
            "I1 event"
        );
        assert!(
            v["tier"].is_null() || v["tier"].as_u64().is_some(),
            "I1 tier"
        );
        assert!(
            v["visual_url"].is_null()
                || v["visual_url"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("kohbor-media://")),
            "I1 URL"
        );
        assert!(
            v["audio_duration_ms"].as_u64().is_some() && v["visual_tail_ms"].as_u64().is_some(),
            "I1 durations"
        );
        &[
            "kind",
            "playback_id",
            "class",
            "event_type",
            "tier",
            "visual_url",
            "audio_duration_ms",
            "visual_tail_ms",
            "at_ms",
        ]
    };
    assert_eq!(obj.len(), fields.len(), "I1 closed shape");
    for f in fields {
        assert!(obj.contains_key(*f), "I1 field {f}");
    }
}
pub(super) fn check_outputs(out: &[EngineOut]) {
    for item in out {
        match item {
            EngineOut::Outcome(v) => check_record(v),
            EngineOut::Playback(v) => check_playback(v),
            _ => {}
        }
    }
}

fn setup() -> (Harness, super::fake_sink::Log) {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(h.tx.control(Control::SwapTable { table: table(7, &[(EventId::HealthDanger,None,4801,0,Some("kohbor-media://localhost/v1/ins_0000000007/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")), (EventId::HeroKill,None,4800,0,None)]) }).is_ok());
    h.engine.step(0);
    h.drain();
    (h, log)
}
fn offer(h: &Harness, seq: u64, events: &[(EventId, Option<u8>)]) {
    assert_eq!(
        h.tx.offer_tick(tick(h.origin, 1, 3, seq, events)),
        Offer::Sent
    );
}
fn outcomes(out: &[EngineOut]) -> Vec<&Value> {
    out.iter()
        .filter_map(|x| {
            if let EngineOut::Outcome(v) = x {
                Some(v)
            } else {
                None
            }
        })
        .collect()
}
fn playbacks(out: &[EngineOut]) -> Vec<&Value> {
    out.iter()
        .filter_map(|x| {
            if let EngineOut::Playback(v) = x {
                Some(v)
            } else {
                None
            }
        })
        .collect()
}
fn has_outcome(out: &[EngineOut], value: &str) -> bool {
    outcomes(out).iter().any(|v| v["outcome"] == value)
}
fn has_end(out: &[EngineOut], reason: &str) -> bool {
    playbacks(out)
        .iter()
        .any(|v| v["kind"] == "ended" && v["reason"] == reason)
}

#[test]
fn objective_tone_uses_the_engine_sink_when_idle() {
    let (mut h, log) = setup();
    let pcm = Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    let (reply, result) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::ObjectiveTone { pcm, reply }).is_ok());
    h.engine.step(1);
    h.drain();
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Played));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 12_000)]
    );
}

#[test]
fn risk_test_cue_plays_when_idle_and_is_dropped_after_its_short_wait_when_busy() {
    let (mut h, log) = setup();
    let pcm = || Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    let (reply, result) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::RiskTestCue { pcm: pcm(), reply })
        .is_ok());
    h.engine.step(1);
    h.drain();
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Played));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 12_000)]
    );

    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(8, &[(EventId::HeroKill, None, 480_000, 0, None)]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);
    let (reply, result) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::RiskTestCue { pcm: pcm(), reply })
        .is_ok());
    h.engine.step(2);
    assert_eq!(result.try_recv(), Err(mpsc::TryRecvError::Empty));
    h.engine.step(1_003);
    h.drain();
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Suppressed));
    assert_eq!(
        log.lock().unwrap().calls.len(),
        1,
        "the siren never replaces a playing clip"
    );
}

#[test]
fn risk_test_cue_honours_mute_and_a_game_clip_preempts_it() {
    let (mut h, log) = setup();
    let (ack, acked) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::SetMuted { muted: true, ack }).is_ok());
    h.engine.step(0);
    assert_eq!(acked.try_recv(), Ok(true));
    let (reply, result) = mpsc::sync_channel(1);
    let pcm = Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    assert!(h.tx.control(Control::RiskTestCue { pcm, reply }).is_ok());
    h.engine.step(1);
    h.drain();
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Muted));
    assert!(log.lock().unwrap().calls.is_empty());

    let (mut h, log) = setup();
    let (reply, result) = mpsc::sync_channel(1);
    let pcm = Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    assert!(h.tx.control(Control::RiskTestCue { pcm, reply }).is_ok());
    h.engine.step(1);
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Played));
    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(2);
    h.drain();
    assert_eq!(
        log.lock().unwrap().calls[0],
        Call::Submit(PlaybackId(1), 12_000)
    );
    assert_eq!(log.lock().unwrap().calls[1], Call::Cancel(PlaybackId(1)));
}

#[test]
fn higher_rank_multi_kill_preempts_hero_kill_with_a_fade_and_no_drop() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(
                7,
                &[
                    (EventId::HeroKill, None, 216_000, 0, None),
                    (EventId::MultiKill, Some(2), 48_000, 0, None),
                ],
            ),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();

    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);
    h.drain();
    offer(&h, 2, &[(EventId::MultiKill, Some(2))]);
    h.engine.step(401);
    let outputs = h.drain();

    let preemptions: Vec<_> = outputs
        .iter()
        .filter_map(|output| match output {
            EngineOut::ClipPreempted {
                from_event,
                to_event,
                fade_ms,
            } => Some((from_event.as_str(), to_event.as_str(), *fade_ms)),
            _ => None,
        })
        .collect();
    assert_eq!(preemptions, [("hero_kill", "multi_kill", 100)]);
    assert!(
        !outputs
            .iter()
            .any(|output| matches!(output, EngineOut::ClipDropped { .. })),
        "an admitted higher-rank request is not logged as dropped"
    );
    let lifecycle = playbacks(&outputs);
    assert_eq!(
        lifecycle.len(),
        2,
        "old end and new start are both published"
    );
    assert_eq!(lifecycle[0]["kind"], "ended");
    assert_eq!(lifecycle[0]["reason"], "cancelled_preempted");
    assert_eq!(lifecycle[1]["kind"], "started");
    assert_eq!(lifecycle[1]["event_type"], "multi_kill");
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 216_000),
            Call::CancelWithFade(PlaybackId(1), 4_800),
            Call::Submit(PlaybackId(2), 48_000),
        ]
    );
}

#[test]
fn admitted_health_danger_reports_clip_played_with_its_event_id() {
    // The publisher turns ClipPlayed into the `audio/clip_played` log line with `event_id`,
    // so the critical cue is reconcilable from the app log like any announcer clip.
    let (mut h, _log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HealthDanger, None, 48_000, 0, None)]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HealthDanger, None)]);
    h.engine.step(1);
    let played: Vec<_> = h
        .drain()
        .into_iter()
        .filter_map(|output| match output {
            EngineOut::ClipPlayed { event_id, .. } => Some(event_id),
            _ => None,
        })
        .collect();
    assert_eq!(played, ["health_danger"]);
}

#[test]
fn health_danger_preempts_hero_kill_with_a_fade_and_starts_immediately() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(
                7,
                &[
                    (EventId::HeroKill, None, 216_000, 0, None),
                    (EventId::HealthDanger, None, 48_000, 0, None),
                ],
            ),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();

    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);
    h.drain();
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(2);
    let outputs = h.drain();

    let preemptions: Vec<_> = outputs
        .iter()
        .filter_map(|output| match output {
            EngineOut::ClipPreempted {
                from_event,
                to_event,
                fade_ms,
            } => Some((from_event.as_str(), to_event.as_str(), *fade_ms)),
            _ => None,
        })
        .collect();
    assert_eq!(preemptions, [("hero_kill", "health_danger", 100)]);
    assert!(!outputs
        .iter()
        .any(|output| matches!(output, EngineOut::ClipDropped { .. })));
    let lifecycle = playbacks(&outputs);
    assert_eq!(lifecycle.len(), 2);
    assert_eq!(lifecycle[0]["kind"], "ended");
    assert_eq!(lifecycle[0]["reason"], "cancelled_preempted");
    assert_eq!(lifecycle[1]["kind"], "started");
    assert_eq!(lifecycle[1]["event_type"], "health_danger");
    assert_eq!(
        lifecycle[1]["at_ms"], 2,
        "critical start is not fade-delayed"
    );
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 216_000),
            Call::CancelWithFade(PlaybackId(1), 4_800),
            Call::Submit(PlaybackId(2), 48_000),
        ],
        "critical playback is submitted in the same engine step"
    );
}

#[test]
fn equal_rank_hero_kill_still_emits_channel_busy_drop() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);
    h.drain();

    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(2);
    let outputs = h.drain();

    assert!(outputs.iter().any(|output| matches!(
        output,
        EngineOut::ClipDropped {
            event_id,
            outcome: kohbor_audio::Outcome::ChannelBusy,
            ..
        } if event_id == "hero_kill"
    )));
    assert!(!outputs
        .iter()
        .any(|output| matches!(output, EngineOut::ClipPreempted { .. })));
    assert_eq!(
        log.lock().unwrap().calls,
        [Call::Submit(PlaybackId(1), 4_800)]
    );
}

#[test]
fn objective_tone_defers_until_the_announcer_releases_the_single_slot() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);
    assert_eq!(log.lock().unwrap().calls.len(), 1);

    let pcm = Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    let (reply, result) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::ObjectiveTone { pcm, reply }).is_ok());
    h.engine.step(2);
    assert_eq!(result.try_recv(), Err(mpsc::TryRecvError::Empty));
    h.engine.step(1_002);
    h.drain();
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::DeferredPlayed));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 4_800),
            Call::Submit(PlaybackId(2), 12_000)
        ]
    );
}

#[test]
fn objective_tone_expires_after_five_seconds_if_the_sink_stays_busy() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(8, &[(EventId::HeroKill, None, 480_000, 0, None)]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);

    let pcm = Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    let (reply, result) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::ObjectiveTone { pcm, reply }).is_ok());
    h.engine.step(2);
    h.engine.step(5_003);
    h.drain();
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Suppressed));
    assert_eq!(log.lock().unwrap().calls.len(), 1);
}

#[test]
fn incoming_game_clip_preempts_an_objective_tone_using_voice_priority() {
    let (mut h, log) = setup();
    let pcm = Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    let (reply, result) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::ObjectiveTone { pcm, reply }).is_ok());
    h.engine.step(1);
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Played));

    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(2);
    h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 12_000),
            Call::Cancel(PlaybackId(1)),
            Call::Submit(PlaybackId(2), 4_800),
        ]
    );
}

fn offer_audition(h: &Harness, id: EventId) -> mpsc::Receiver<Result<(), AuditionRefusal>> {
    offer_audition_variant(h, id, None)
}

fn offer_audition_variant(
    h: &Harness,
    id: EventId,
    variant_id: Option<&str>,
) -> mpsc::Receiver<Result<(), AuditionRefusal>> {
    let (reply, result) = mpsc::sync_channel(1);
    h.tx.offer_audition(AuditionRequest {
        event: Event {
            id,
            tier: None,
            at_ms: 0,
            payload: None,
        },
        variant_id: variant_id.map(str::to_owned),
        install_id: "ins_0000000007".to_owned(),
        selected: None,
        overlay: true,
        session_epoch: 1,
        sequence: 1,
        expires_at: Instant::now() + Duration::from_secs(30),
        reply,
    })
    .unwrap();
    result
}

fn offer_drawer_preview(
    h: &Harness,
    install_id: &str,
) -> mpsc::Receiver<Result<(), AuditionRefusal>> {
    let (reply, result) = mpsc::sync_channel(1);
    let selected = SelectedClip {
        event_id: EventId::HeroKill,
        bound_tier: None,
        variant_index: 0,
        variant_id: "v1".to_owned(),
        clip_id: None,
        selection: None,
        source: None,
        match_consistency: false,
        media: Clip {
            pcm: Arc::from(vec![0_i16; 480]),
            bound_tier: None,
            audio_sha256: None,
            audio_ms: 10,
            visual_tail_ms: 900,
            visual_url: Some(Arc::from(
                "kohbor-media://localhost/v1/ins_0000000008/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )),
        },
    };
    h.tx.offer_audition(AuditionRequest {
        event: Event {
            id: EventId::HeroKill,
            tier: None,
            at_ms: 0,
            payload: None,
        },
        variant_id: Some("v1".to_owned()),
        install_id: install_id.to_owned(),
        selected: Some(selected),
        overlay: false,
        session_epoch: 1,
        sequence: 2,
        expires_at: Instant::now() + Duration::from_secs(30),
        reply,
    })
    .unwrap();
    result
}

#[test]
fn engine_refuses_a_queued_audition_when_a_match_begins_before_admission() {
    let (mut h, log) = setup();
    let queued = offer_audition(&h, EventId::HeroKill);
    h.tx.set_audition_match_active(true);

    h.engine.step(10);
    assert_eq!(
        queued.try_recv().unwrap(),
        Err(AuditionRefusal::MatchActive)
    );
    assert!(log.lock().unwrap().calls.is_empty());
    let outputs = h.drain();
    assert!(outputs
        .iter()
        .any(|output| matches!(output, EngineOut::AuditionMatchChanged(true))));
    assert!(playbacks(&outputs).is_empty());
}

#[test]
fn engine_ends_a_playing_audition_when_the_game_phase_changes() {
    let (mut h, log) = setup();
    let audition = offer_audition(&h, EventId::HeroKill);
    h.engine.step(10);
    assert_eq!(audition.try_recv().unwrap(), Ok(()));
    h.drain();

    h.tx.set_audition_match_active(true);
    h.engine.step(11);
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 4800),
            Call::Cancel(PlaybackId(1)),
        ]
    );
    assert!(has_end(&h.drain(), "cancelled_session"));

    h.tx.set_audition_match_active(false);
    h.engine.step(12);
    assert!(h
        .drain()
        .iter()
        .any(|output| matches!(output, EngineOut::AuditionMatchChanged(false))));
}

#[test]
fn audition_yields_to_a_real_request_already_in_the_queue() {
    let (mut h, log) = setup();
    let queued = offer_audition(&h, EventId::HealthDanger);
    offer(&h, 1, &[(EventId::HeroKill, None)]);

    h.engine.step(10);
    assert_eq!(queued.try_recv().unwrap(), Err(AuditionRefusal::Busy));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4800)]
    );
    assert!(
        outcomes(&h.drain())
            .iter()
            .any(|decision| decision["event_type"] == "hero_kill"
                && decision["outcome"] == "admitted")
    );
}

#[test]
fn audition_yields_to_events_arriving_after_the_lane_drains() {
    for (id, frames) in [(EventId::HealthDanger, 4801), (EventId::HeroKill, 4800)] {
        let (mut h, log) = setup();
        let audition = offer_audition(&h, EventId::HeroKill);
        let tx = h.tx.clone();
        let message = tick(h.origin, 1, 3, 1, &[(id, None)]);
        // The engine polls the sink after draining both real-event lanes.
        log.lock().unwrap().on_next_poll = Some(Box::new(move || {
            assert_eq!(tx.offer_tick(message), Offer::Sent);
        }));

        h.engine.step(10);

        assert_eq!(
            audition.try_recv().unwrap(),
            Err(AuditionRefusal::Busy),
            "{id:?}"
        );
        assert_eq!(
            log.lock().unwrap().calls,
            vec![Call::Submit(PlaybackId(1), frames)]
        );
        let outputs = h.drain();
        let started = playbacks(&outputs);
        assert_eq!(started.len(), 1);
        assert_eq!(started[0]["kind"], "started");
        assert_eq!(started[0]["event_type"], id.as_str());
    }
}

#[test]
fn ordinary_game_event_interrupts_a_playing_audition() {
    let (mut h, log) = setup();
    let audition = offer_audition(&h, EventId::HealthDanger);
    h.engine.step(10);
    assert_eq!(audition.try_recv().unwrap(), Ok(()));
    h.drain();

    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(11);
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 4801),
            Call::Cancel(PlaybackId(1)),
            Call::Submit(PlaybackId(2), 4800),
        ]
    );
    assert!(has_end(&h.drain(), "cancelled_preempted"));
}

#[test]
fn audition_cannot_interrupt_real_audio_or_its_visual_tail() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(
                7,
                &[
                    (EventId::HeroKill, None, 4800, 70, None),
                    (EventId::HealthDanger, None, 4801, 0, None),
                ]
            ),
        })
        .is_ok());
    h.engine.step(0);
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();

    for at_ms in [11, 111] {
        let audition = offer_audition(&h, EventId::HealthDanger);
        h.engine.step(at_ms);
        assert_eq!(audition.try_recv().unwrap(), Err(AuditionRefusal::Busy));
        assert!(playbacks(&h.drain()).is_empty());
    }
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4800)]
    );
}

#[test]
fn even_an_unmapped_game_event_ends_an_audition_tail_and_drops_the_queued_request() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 100, None)]),
        })
        .is_ok());
    h.engine.step(0);
    let audition = offer_audition(&h, EventId::HeroKill);
    h.engine.step(10);
    assert_eq!(audition.try_recv().unwrap(), Ok(()));
    h.drain();

    let queued = offer_audition(&h, EventId::HeroKill);
    offer(&h, 1, &[(EventId::HeroDeath, None)]);
    h.engine.step(111);
    assert_eq!(queued.try_recv().unwrap(), Err(AuditionRefusal::Busy));
    let outputs = h.drain();
    assert!(has_outcome(&outputs, "unmapped"));
    assert!(has_end(&outputs, "cancelled_preempted"));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4800)]
    );
}

#[test]
fn first_blood_audition_plays_even_when_first_blood_detection_is_unavailable() {
    let (mut h, log) = setup();
    let visual = "kohbor-media://localhost/v1/ins_0000000007/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::FirstBlood, None, 4800, 0, Some(visual))]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();

    offer(&h, 1, &[(EventId::FirstBlood, None)]);
    h.engine.step(10);
    assert!(has_outcome(&h.drain(), "detector_unavailable"));
    assert!(log.lock().unwrap().calls.is_empty());

    let audition = offer_audition(&h, EventId::FirstBlood);
    h.engine.step(11);
    assert_eq!(audition.try_recv().unwrap(), Ok(()));
    let outputs = h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4800)]
    );
    assert!(playbacks(&outputs)
        .iter()
        .any(|item| item["kind"] == "started"
            && item["event_type"] == "audition"
            && item["visual_url"] == visual));
}

#[test]
fn critical_whole_path() {
    let (mut h, log) = setup();
    offer(&h, 120, &[(EventId::HealthDanger, None)]);
    h.engine.step(10);
    let out = h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4801)],
        "critical clip samples submitted once"
    );
    let p = playbacks(&out);
    assert_eq!(p.len(), 1, "one I1 start");
    assert_eq!(p[0]["kind"], "started");
    assert_eq!(p[0]["class"], "critical");
    assert_eq!(p[0]["event_type"], "health_danger");
    assert_eq!(p[0]["audio_duration_ms"], 101);
    assert!(p[0]["visual_url"]
        .as_str()
        .unwrap()
        .contains("ins_0000000007"));
    assert!(has_outcome(&out, "admitted"), "admitted outcome");
    h.engine.step(112);
    let out = h.drain();
    assert!(has_end(&out, "finished"), "natural end");
    assert!(outcomes(&out).is_empty(), "natural end creates no outcome");
}
#[test]
fn ordinary_hero_kill_plays() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4800)],
        "ordinary clip"
    );
    assert_eq!(playbacks(&h.drain())[0]["class"], "ordinary");
}

#[test]
fn audition_uses_engine_admission_and_keeps_the_verified_visual_banner() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    let visual = "kohbor-media://localhost/v1/ins_0000000007/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 0, Some(visual))]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    let audition = offer_audition(&h, EventId::HeroKill);

    h.engine.step(10);
    assert_eq!(audition.try_recv().unwrap(), Ok(()));
    let outputs = h.drain();

    let outcome = outcomes(&outputs)
        .into_iter()
        .find(|item| item["outcome"] == "admitted")
        .expect("audition admitted through the audio owner");
    assert_eq!(outcome["event_type"], "audition");
    let playback = playbacks(&outputs)
        .into_iter()
        .find(|item| item["kind"] == "started")
        .expect("playback lifecycle start");
    assert_eq!(playback["event_type"], "audition");
    assert_eq!(playback["visual_url"], visual);
    assert_eq!(log.lock().unwrap().calls.len(), 1, "clip submitted once");
}

#[test]
fn audition_without_overlay_flag_is_audio_only() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    let visual = "kohbor-media://localhost/v1/ins_0000000007/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 900, Some(visual))]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    let (reply, result) = mpsc::sync_channel(1);
    h.tx.offer_audition(AuditionRequest {
        event: Event {
            id: EventId::HeroKill,
            tier: None,
            at_ms: 0,
            payload: None,
        },
        variant_id: None,
        install_id: "ins_0000000007".to_owned(),
        selected: None,
        overlay: false,
        session_epoch: 1,
        sequence: 3,
        expires_at: Instant::now() + Duration::from_secs(30),
        reply,
    })
    .unwrap();
    h.engine.step(10);
    assert_eq!(result.try_recv().unwrap(), Ok(()));
    let drained = h.drain();
    let playback = playbacks(&drained)
        .into_iter()
        .find(|item| item["kind"] == "started")
        .unwrap();
    assert!(playback["visual_url"].is_null());
    assert_eq!(playback["visual_tail_ms"], 0);
    assert_eq!(log.lock().unwrap().calls.len(), 1);
}

#[test]
fn drawer_preview_uses_the_nonactive_clip_without_overlay_visuals() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 0, None)])
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    let preview = offer_drawer_preview(&h, "ins_0000000008");
    h.engine.step(10);
    assert_eq!(preview.try_recv().unwrap(), Ok(()));
    let outputs = h.drain();
    let outcome = outcomes(&outputs)
        .into_iter()
        .find(|item| item["outcome"] == "admitted")
        .unwrap();
    assert_eq!(outcome["package_revision"], 8);
    let playback = playbacks(&outputs)
        .into_iter()
        .find(|item| item["kind"] == "started")
        .unwrap();
    assert_eq!(playback["event_type"], "audition");
    assert!(
        playback["visual_url"].is_null(),
        "drawer clip visuals never reach the overlay"
    );
    assert_eq!(playback["visual_tail_ms"], 0);
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 480)]
    );

    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(11);
    assert!(has_end(&h.drain(), "cancelled_preempted"));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 480),
            Call::Cancel(PlaybackId(1)),
            Call::Submit(PlaybackId(2), 4800),
        ]
    );
}

#[test]
fn drawer_preview_is_refused_when_a_match_is_active() {
    let (sink, _) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 0, None)])
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    let preview = offer_drawer_preview(&h, "ins_0000000008");
    h.tx.set_audition_match_active(true);
    h.engine.step(10);
    assert_eq!(
        preview.try_recv().unwrap(),
        Err(AuditionRefusal::MatchActive)
    );
}

#[test]
fn initial_missing_sink_requests_once() {
    let mut h = Harness::new(None, false, 256);
    h.engine.step(0);
    assert_eq!(
        h.drain()
            .iter()
            .filter(|x| matches!(x, EngineOut::NeedSink))
            .count(),
        1,
        "first step requests sink"
    );
    h.engine.step(1);
    assert!(
        !h.drain().iter().any(|x| matches!(x, EngineOut::NeedSink)),
        "no repeated request"
    );
}
#[test]
fn unavailable_removed_before_arbitration() {
    let (mut h, log) = setup();
    offer(
        &h,
        1,
        &[(EventId::FirstBlood, None), (EventId::HeroKill, None)],
    );
    h.engine.step(10);
    let o = h.drain();
    assert!(
        has_outcome(&o, "detector_unavailable"),
        "unavailable first blood"
    );
    assert!(
        has_outcome(&o, "admitted"),
        "lower ranked available event plays"
    );
    assert_eq!(log.lock().unwrap().calls.len(), 1);
}
#[test]
fn unvoiced_respawn_is_recorded() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroRespawn, None)]);
    h.engine.step(10);
    assert!(
        has_outcome(&h.drain(), "not_voiced"),
        "respawn is not voiced"
    );
}
#[test]
fn critical_blocks_same_tick_ordinary() {
    let (mut h, log) = setup();
    offer(
        &h,
        1,
        &[(EventId::HeroKill, None), (EventId::HealthDanger, None)],
    );
    h.engine.step(10);
    let o = h.drain();
    assert!(o.iter().any(|output| matches!(
        output,
        EngineOut::ClipQueued { event_id, tier, .. }
            if event_id == "hero_kill" && tier.is_none()
    )));
    assert!(!has_outcome(&o, "critical_active"));
    assert_eq!(
        log.lock().unwrap().calls.len(),
        1,
        "only critical submitted"
    );
}

#[test]
fn ordinary_offered_during_critical_is_started_after_critical_finishes() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    let visual = "kohbor-media://localhost/v1/ins_0000000007/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(
                7,
                &[
                    (EventId::HealthDanger, None, 4801, 0, None),
                    (EventId::MultiKill, Some(2), 4800, 0, Some(visual)),
                ],
            ),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HealthDanger, None)]);
    h.engine.step(10);
    let critical = h.drain();
    assert!(critical.iter().any(|output| matches!(
        output,
        EngineOut::Outcome(record)
            if record["event_type"] == "health_danger" && record["outcome"] == "admitted"
    )));

    offer(&h, 2, &[(EventId::MultiKill, Some(2))]);
    h.engine.step(20);
    let queued = h.drain();
    assert!(queued.iter().any(|output| matches!(
        output,
        EngineOut::ClipQueued { event_id, tier, .. }
            if event_id == "multi_kill" && *tier == Some(2)
    )));
    assert!(!outcomes(&queued)
        .iter()
        .any(|record| record["event_type"] == "multi_kill"));
    assert_eq!(log.lock().unwrap().calls.len(), 1);

    log.lock()
        .unwrap()
        .events
        .push_back(SinkEvent::Finished { id: PlaybackId(1) });
    h.engine.step(30);
    let resumed = h.drain();
    assert!(resumed.iter().any(|output| matches!(
        output,
        EngineOut::Outcome(record)
            if record["event_type"] == "multi_kill" && record["outcome"] == "admitted"
    )));
    assert!(playbacks(&resumed).iter().any(|playback| {
        playback["kind"] == "started"
            && playback["event_type"] == "multi_kill"
            && playback["tier"] == 2
            && playback["visual_url"] == visual
            && playback["playback_id"] == "pb_0000000002"
    }));
    assert_eq!(log.lock().unwrap().calls.len(), 2);
}
#[test]
fn unmapped_critical_does_not_block_ordinary() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 0, None)])
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(
        &h,
        1,
        &[(EventId::HealthDanger, None), (EventId::HeroKill, None)],
    );
    h.engine.step(10);
    let o = h.drain();
    assert!(has_outcome(&o, "unmapped"), "critical unmapped");
    assert!(has_outcome(&o, "admitted"), "ordinary admitted under P4");
    assert_eq!(log.lock().unwrap().calls.len(), 1);
}
#[test]
fn invalid_mapping_records_invalid_media() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    let t = Arc::new(PrewarmTable::new(
        7,
        Some(Arc::from("ins_0000000007")),
        vec![(EventId::HeroKill, None, Entry::Invalid)],
    ));
    assert!(h.tx.control(Control::SwapTable { table: t }).is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    assert!(
        has_outcome(&h.drain(), "invalid_media"),
        "invalid clip recorded"
    );
    assert!(log.lock().unwrap().calls.is_empty());
}
#[test]
fn shuffle_plays_both_verified_siblings_and_reports_the_bad_variant_once_per_session() {
    let (mut h, log) = setup();
    let table = variant_table(&[
        ("a", Ok(480)),
        ("broken", Err("digest_mismatch")),
        ("c", Ok(960)),
    ]);
    assert!(h.tx.control(Control::SwapTable { table }).is_ok());
    h.engine.step(0);
    h.drain();

    let mut played = Vec::new();
    for sequence in 1..=5 {
        let epoch = if sequence <= 4 { 1 } else { 2 };
        assert_eq!(
            h.tx.offer_tick(tick(
                h.origin,
                epoch,
                3,
                sequence,
                &[(EventId::Streak, Some(3))]
            )),
            Offer::Sent
        );
        h.engine.step(sequence * 1_000);
        let outputs = h.drain();
        assert!(has_outcome(&outputs, "admitted"));
        let invalid: Vec<_> = outputs
            .iter()
            .filter_map(|output| match output {
                EngineOut::ClipVariantInvalid {
                    event_id,
                    tier,
                    variant_id,
                    clip_id,
                    reason,
                } => Some((
                    *event_id,
                    *tier,
                    variant_id.as_str(),
                    clip_id.as_deref(),
                    *reason,
                )),
                _ => None,
            })
            .collect();
        if sequence == 1 || sequence == 5 {
            assert_eq!(
                invalid,
                [(
                    EventId::Streak,
                    None,
                    "broken",
                    Some("vrzo-th-0019"),
                    "digest_mismatch"
                )]
            );
        } else {
            assert!(invalid.is_empty());
        }
        played.extend(outputs.into_iter().filter_map(|output| match output {
            EngineOut::ClipPlayed { variant, .. } => Some(variant.variant_id),
            _ => None,
        }));
    }
    assert_eq!(played.len(), 5);
    assert!(played.iter().all(|id| matches!(id.as_str(), "a" | "c")));
    assert!(played[..4].windows(2).all(|pair| pair[0] != pair[1]));
    let calls = &log.lock().unwrap().calls;
    assert!(calls
        .iter()
        .any(|call| matches!(call, Call::Submit(_, 480))));
    assert!(calls
        .iter()
        .any(|call| matches!(call, Call::Submit(_, 960))));
}

#[test]
fn all_rejected_variants_record_invalid_media_and_never_submit() {
    let (mut h, log) = setup();
    let table = variant_table(&[
        ("a", Err("digest_mismatch")),
        ("broken", Err("size_mismatch")),
        ("c", Err("source_unavailable")),
    ]);
    assert!(h.tx.control(Control::SwapTable { table }).is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::Streak, Some(10))]);
    h.engine.step(10);
    let outputs = h.drain();
    assert!(has_outcome(&outputs, "invalid_media"));
    assert_eq!(
        outputs
            .iter()
            .filter(|output| matches!(output, EngineOut::ClipVariantInvalid { .. }))
            .count(),
        3
    );
    assert!(log.lock().unwrap().calls.is_empty());
}

fn variant_table(variants: &[(&str, Result<usize, &'static str>)]) -> Arc<PrewarmTable> {
    Arc::new(PrewarmTable::new(
        7,
        Some(Arc::from("ins_0000000007")),
        vec![(
            EventId::Streak,
            None,
            Entry::Variants(VariantSet {
                selection: Some(VariantSelection::Shuffle),
                variants: variants
                    .iter()
                    .map(|(id, media)| VariantMedia {
                        variant_id: (*id).to_owned(),
                        clip_id: (*id == "broken").then(|| "vrzo-th-0019".to_owned()),
                        caption: None,
                        hero: None,
                        weight: 1,
                        source: None,
                        authored_selection: None,
                        media: media.map(|samples| Clip {
                            pcm: Arc::from(vec![0_i16; samples]),
                            bound_tier: None,
                            audio_sha256: None,
                            audio_ms: 20,
                            visual_tail_ms: 0,
                            visual_url: None,
                        }),
                    })
                    .collect(),
            }),
        )],
    ))
}

#[test]
fn audition_submits_the_exact_requested_variant() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: variant_table(&[("first", Ok(4_800)), ("chosen", Ok(9_600))]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();

    let audition = offer_audition_variant(&h, EventId::Streak, Some("chosen"));
    h.engine.step(10);

    assert_eq!(audition.try_recv().unwrap(), Ok(()));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 9_600)],
        "audition submits the samples from the named variant"
    );
}

#[test]
fn instance_ids_use_original_position() {
    let (mut h, _) = setup();
    offer(
        &h,
        120,
        &[(EventId::FirstBlood, None), (EventId::HeroKill, None)],
    );
    h.engine.step(10);
    let o = h.drain();
    let records = outcomes(&o);
    assert!(records
        .iter()
        .any(|v| v["instance_id"] == "ev_g3_s120_0" && v["outcome"] == "detector_unavailable"));
    assert!(records
        .iter()
        .any(|v| v["instance_id"] == "ev_g3_s120_1" && v["outcome"] == "admitted"));
}
#[test]
fn mute_still_wins_when_master_volume_is_one_hundred() {
    kohbor_audio_native::set_master_volume_percent(100);
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    let (tx, rx) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::SetMuted {
            muted: true,
            ack: tx
        })
        .is_ok());
    h.engine.step(20);
    assert_eq!(rx.try_recv(), Ok(true), "mute ack within step");
    assert!(h.shared.muted.load(Ordering::Relaxed));
    assert!(has_end(&h.drain(), "cancelled_muted"));
    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(30);
    assert!(has_outcome(&h.drain(), "muted"));
    assert_eq!(
        log.lock()
            .unwrap()
            .calls
            .iter()
            .filter(|x| matches!(x, Call::Submit(..)))
            .count(),
        1,
        "full master volume does not bypass mute"
    );
}
#[test]
fn session_control_cancels_active() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    assert!(h.tx.control(Control::Session { epoch: 2 }).is_ok());
    h.engine.step(20);
    assert!(
        has_end(&h.drain(), "cancelled_session"),
        "session fence ends playback"
    );
}
#[test]
fn swap_cancels_and_releases_table() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(8, &[(EventId::HeroKill, None, 9600, 0, None)])
        })
        .is_ok());
    h.engine.step(20);
    let o = h.drain();
    assert!(has_end(&o, "cancelled_revision"));
    assert!(o
        .iter()
        .any(|x| matches!(x,EngineOut::ReleaseTable(t) if t.fence==7)));
    assert_eq!(h.shared.fence.load(Ordering::Relaxed), 8);
}
#[test]
fn heartbeat_and_idle_wait() {
    let (mut h, _) = setup();
    assert_eq!(h.engine.step(123), Duration::from_millis(250), "idle wait");
    assert_eq!(
        h.shared.heartbeat_ms.load(Ordering::Relaxed),
        123,
        "heartbeat"
    );
}
#[test]
fn active_wait_and_lease() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    assert_eq!(h.engine.step(10), Duration::from_millis(10), "active wait");
    assert!(
        h.shared.lease_active.load(Ordering::Relaxed),
        "active lease"
    );
}
#[test]
fn device_loss_reports_and_fences() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    log.lock().unwrap().events.push_back(SinkEvent::DeviceLost);
    h.engine.step(20);
    let o = h.drain();
    assert!(has_end(&o, "cancelled_device_lost"));
    assert!(o.iter().any(|x| matches!(
        x,
        EngineOut::PlaybackEnd {
            end: PlaybackEnd::Failed,
            ..
        }
    )));
    assert!(o.iter().any(|x| matches!(x, EngineOut::DeviceLost)));
    let lost = o
        .iter()
        .position(|x| matches!(x, EngineOut::DeviceLost))
        .expect("device lost emitted");
    let need = o
        .iter()
        .position(|x| matches!(x, EngineOut::NeedSink))
        .expect("replacement requested");
    assert!(lost < need, "device loss precedes replacement request");
    assert!(!h.shared.device_available.load(Ordering::Relaxed));
}
#[test]
fn panic_is_contained_and_sink_released() {
    let (mut h, log) = setup();
    log.lock().unwrap().panic_next = true;
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    let o = h.drain();
    assert_eq!(
        h.shared.rebuilds.load(Ordering::Relaxed),
        1,
        "panic triggers rebuild"
    );
    assert!(o.iter().any(|x| matches!(x, EngineOut::ReleaseSink(_))));
    assert!(o.iter().any(|x| matches!(x, EngineOut::NeedSink)));
}
#[test]
fn slot_empty_contract() {
    let mut s = SlotSink::empty();
    assert!(s.is_empty());
    assert!(s.submit(PlaybackId(1), Arc::from([0_i16])).is_err());
    s.cancel(PlaybackId(1));
    assert_eq!(s.poll_event(), None);
}
#[test]
fn slot_install_replace_take() {
    let mut s = SlotSink::empty();
    let (a, _) = FakeSink::new();
    let (b, _) = FakeSink::new();
    assert!(s.install(Box::new(a)).is_none());
    assert!(!s.is_empty());
    assert!(s.install(Box::new(b)).is_some());
    assert!(s.take().is_some());
    assert!(s.is_empty());
    assert!(s.take().is_none());
}
#[test]
fn slot_change_event_is_forwarded_and_consumed_once() {
    let mut s = SlotSink::empty();
    let (sink, log) = FakeSink::new();
    s.install(Box::new(sink));
    log.lock()
        .unwrap()
        .events
        .push_back(SinkEvent::DeviceChanged);
    assert_eq!(s.poll_event(), Some(SinkEvent::DeviceChanged));
    assert!(s.take_changed());
    assert!(!s.take_changed());
}
// Lexical scan only: keep string contents, strip nested Rust comments and the test suffix.
fn production_region(source: &str) -> String {
    let source = source.split("#[cfg(test)]").next().unwrap_or("");
    let mut out = String::new();
    let mut chars = source.chars().peekable();
    let mut block = 0_u32;
    let mut quoted = false;
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if block > 0 {
            if c == '/' && chars.peek() == Some(&'*') {
                chars.next();
                block += 1;
            } else if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block -= 1;
            } else if c == '\n' {
                out.push('\n');
            }
            continue;
        }
        if quoted {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        if c == '"' {
            quoted = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            chars.next();
            for x in chars.by_ref() {
                if x == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            block = 1;
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}
#[test]
fn source_guard() {
    for (name, source) in [
        ("engine", include_str!("engine.rs")),
        ("slot_sink", include_str!("slot_sink.rs")),
    ] {
        let code = production_region(source);
        // catch_unwind, AssertUnwindSafe, JoinHandle and thread::Builder are allowed.
        for token in [
            "std::fs",
            "std::net",
            "Mutex",
            "RwLock",
            ".lock(",
            ".recv()",
            "thread::sleep",
            ".unwrap(",
            ".expect(",
            "panic!",
            "kohbor_pack",
            "tauri",
        ] {
            assert!(!code.contains(token), "{name} contains {token}");
        }
    }
}
#[test]
fn lexical_guard_strips_nested_comments_and_test_suffix() {
    let code = production_region(
        "let x = 1; /* Mutex /* std::fs */ panic! */ // RwLock\nlet y = 2;\n#[cfg(test)]\nstd::net",
    );
    assert!(
        code.contains("let x = 1") && code.contains("let y = 2"),
        "code is retained"
    );
    for token in ["Mutex", "std::fs", "panic!", "RwLock", "std::net"] {
        assert!(
            !code.contains(token),
            "comment or test code stripped: {token}"
        );
    }
}

#[test]
fn stale_session_is_not_applied() {
    let (mut h, _) = setup();
    assert!(h.tx.control(Control::Session { epoch: 2 }).is_ok());
    h.engine.step(1);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    assert!(
        has_outcome(&h.drain(), "stale_session"),
        "lower epoch remains stale"
    );
}
#[test]
fn newer_tick_session_fences_old_playback() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    assert_eq!(
        h.tx.offer_tick(tick(h.origin, 2, 3, 2, &[(EventId::HeroKill, None)])),
        Offer::Sent
    );
    h.engine.step(20);
    let o = h.drain();
    assert!(
        has_end(&o, "cancelled_session"),
        "newer tick fences old session"
    );
    assert!(has_outcome(&o, "admitted"), "new session request admitted");
}
#[test]
fn tier_fallback_selects_highest_bound_tier() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(
                7,
                &[
                    (EventId::MultiKill, Some(2), 4800, 0, None),
                    (EventId::MultiKill, Some(3), 9600, 0, None)
                ]
            )
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::MultiKill, Some(4))]);
    h.engine.step(10);
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 9600)],
        "tier 4 selects bound tier 3"
    );
    assert_eq!(playbacks(&h.drain())[0]["tier"], 3, "I1 exposes bound tier");
}
#[test]
fn missing_tier_never_selects_tiered_binding() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::MultiKill, Some(2), 4800, 0, None)])
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::MultiKill, None)]);
    h.engine.step(10);
    assert!(
        has_outcome(&h.drain(), "unmapped"),
        "tierless occurrence requires tierless binding"
    );
    assert!(log.lock().unwrap().calls.is_empty());
}
#[test]
fn latency_off_emits_no_timing() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    assert!(
        !h.drain()
            .iter()
            .any(|o| matches!(o, EngineOut::Latency { .. })),
        "latency disabled"
    );
}
#[test]
fn latency_on_reports_arrival_relative_offsets() {
    let (sink, _) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), true, 256);
    assert_eq!(h.clock.ms_at(h.origin), 0, "fixed origin");
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 0, None)])
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    let o = h.drain();
    let timing = o
        .iter()
        .find_map(|x| {
            if let EngineOut::Latency {
                instance_id,
                event_type,
                t0_ms,
                t1_us,
                t2_us,
                t3p_us,
            } = x
            {
                Some((instance_id, event_type, *t0_ms, *t1_us, *t2_us, *t3p_us))
            } else {
                None
            }
        })
        .expect("admitted timing");
    assert_eq!(timing.0, "ev_g3_s1_0");
    assert_eq!(timing.1.as_deref(), Some("hero_kill"));
    assert_eq!(timing.2, 0);
    assert_eq!(timing.3, 50);
    assert!(
        timing.4 >= timing.3 && timing.5 >= timing.4,
        "ordered offsets"
    );
}
#[test]
fn ordinary_lane_drains_at_most_sixteen() {
    let (mut h, _) = setup();
    for i in 0..40 {
        offer(&h, i, &[(EventId::HeroRespawn, None)]);
    }
    h.engine.step(10);
    assert_eq!(outcomes(&h.drain()).len(), 16, "first step drains 16");
    h.engine.step(20);
    assert_eq!(outcomes(&h.drain()).len(), 16, "second step drains 16");
    h.engine.step(30);
    assert_eq!(outcomes(&h.drain()).len(), 8, "third step drains remainder");
}

#[test]
fn preemption_ends_old_before_new_start() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(20);
    let o = h.drain();
    let p = playbacks(&o);
    assert_eq!(p.len(), 2, "preemption produces two playback messages");
    assert_eq!(p[0]["reason"], "cancelled_preempted", "old ends first");
    assert_eq!(p[1]["kind"], "started", "new starts second");
    assert!(has_outcome(&o, "preempted"), "audio preemption recorded");
    assert!(has_outcome(&o, "admitted"), "new request admitted");
}

#[test]
fn interrupted_clip_emits_one_finished_record_with_exact_expected_frames() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(20);

    let out = h.drain();
    assert!(out.iter().any(|item| matches!(
        item,
        EngineOut::PlaybackEnd {
            end: PlaybackEnd::Cut,
            ..
        }
    )));
    let finished: Vec<_> = out
        .iter()
        .filter_map(|item| match item {
            EngineOut::ClipFinished {
                event_id,
                reason,
                expected_frames,
                ..
            } => Some((event_id.as_str(), reason.as_str(), expected_frames)),
            _ => None,
        })
        .collect();
    assert_eq!(finished, [("hero_kill", "interrupted", &Some(4_800))]);

    h.engine.step(30);
    assert!(h
        .drain()
        .iter()
        .all(|item| !matches!(item, EngineOut::ClipFinished { .. })));
}

#[test]
fn natural_clip_end_emits_one_finished_record() {
    let (mut h, _) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    h.engine.step(5_000);

    let out = h.drain();
    assert!(out.iter().any(|item| matches!(
        item,
        EngineOut::PlaybackEnd {
            end: PlaybackEnd::Finished,
            ..
        }
    )));
    let finished: Vec<_> = out
        .iter()
        .filter_map(|item| match item {
            EngineOut::ClipFinished {
                event_id, reason, ..
            } => Some((event_id.as_str(), reason.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(finished, [("hero_kill", "finished")]);

    h.engine.step(5_010);
    assert!(h
        .drain()
        .iter()
        .all(|item| !matches!(item, EngineOut::ClipFinished { .. })));
}

#[test]
fn unmute_does_not_restore_cancelled_playback() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    for muted in [true, false] {
        let (tx, rx) = mpsc::sync_channel(1);
        assert!(h.tx.control(Control::SetMuted { muted, ack: tx }).is_ok());
        h.engine.step(20);
        assert_eq!(rx.try_recv(), Ok(muted), "mute acknowledgement");
        h.drain();
    }
    assert!(
        !h.shared.muted.load(Ordering::Relaxed),
        "unmute reflected in shared state"
    );
    assert_eq!(
        log.lock()
            .unwrap()
            .calls
            .iter()
            .filter(|x| matches!(x, Call::Submit(..)))
            .count(),
        1,
        "unmute does not replay"
    );
}
#[test]
fn sink_ready_restores_service_after_loss() {
    let (mut h, old) = setup();
    old.lock().unwrap().events.push_back(SinkEvent::DeviceLost);
    h.engine.step(10);
    h.drain();
    let (new, new_log) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(new))).is_ok());
    h.engine.step(20);
    let o = h.drain();
    assert!(
        o.iter().any(|x| matches!(x, EngineOut::ReleaseSink(_))),
        "old sink released"
    );
    assert!(
        h.shared.device_available.load(Ordering::Relaxed),
        "device recovered"
    );
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(30);
    assert_eq!(
        new_log.lock().unwrap().calls.len(),
        1,
        "new sink receives playback"
    );
}
#[test]
fn critical_lane_runs_before_control_lane() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HealthDanger, None)]);
    let (tx, rx) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::SetMuted {
            muted: true,
            ack: tx
        })
        .is_ok());
    h.engine.step(10);
    assert_eq!(rx.try_recv(), Ok(true));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 4801),
            Call::Cancel(PlaybackId(1))
        ],
        "critical submit precedes mute cancel"
    );
}
#[test]
fn current_revision_table_is_used_after_swap() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(8, &[(EventId::HeroKill, None, 9600, 0, None)])
        })
        .is_ok());
    h.engine.step(10);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(20);
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 9600)],
        "new table samples used"
    );
    assert!(
        outcomes(&h.drain())
            .iter()
            .any(|v| v["package_revision"] == 8),
        "new revision reported"
    );
}

fn start_with_tail() -> (Harness, super::fake_sink::Log) {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    assert!(
        h.tx.control(Control::SwapTable {
            table: table(
                7,
                &[
                    (EventId::HeroKill, None, 4800, 200, None),
                    (EventId::HealthDanger, None, 4800, 0, None)
                ]
            )
        })
        .is_ok(),
        "tail table queued"
    );
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    (h, log)
}
#[test]
fn preemption_during_audio_records_cancel_time() {
    let (mut h, _) = start_with_tail();
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(50);
    let o = h.drain();
    let old = outcomes(&o)
        .into_iter()
        .find(|v| v["outcome"] == "preempted")
        .expect("preempted record before audio end");
    assert_eq!(
        old["decided_monotonic_ms"], 50,
        "preemption records cancellation time"
    );
    assert_eq!(
        old["instance_id"], "ev_g3_s1_0",
        "preemption records old occurrence"
    );
}
#[test]
fn preemption_during_tail_has_no_preempted_record() {
    let (mut h, _) = start_with_tail();
    h.engine.step(120);
    h.drain();
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(150);
    let o = h.drain();
    assert!(
        has_end(&o, "cancelled_preempted"),
        "tail end marked preempted"
    );
    assert!(
        !has_outcome(&o, "preempted"),
        "tail-only cut has no preempted outcome"
    );
}
#[test]
fn lease_stays_active_during_tail() {
    let (mut h, _) = start_with_tail();
    h.engine.step(120);
    assert!(
        h.shared.lease_active.load(Ordering::Relaxed),
        "visual tail retains lease"
    );
    assert_eq!(
        h.engine.step(130),
        Duration::from_millis(10),
        "tail retains short wait"
    );
}
#[test]
fn lease_ends_after_tail() {
    let (mut h, _) = start_with_tail();
    h.engine.step(311);
    assert!(
        !h.shared.lease_active.load(Ordering::Relaxed),
        "lease released after tail"
    );
    assert_eq!(
        h.engine.step(312),
        Duration::from_millis(250),
        "idle after tail"
    );
}
#[test]
fn lease_clears_after_mute() {
    let (mut h, _) = start_with_tail();
    let (tx, _) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::SetMuted {
            muted: true,
            ack: tx
        })
        .is_ok());
    h.engine.step(20);
    assert!(
        !h.shared.lease_active.load(Ordering::Relaxed),
        "cancel releases lease"
    );
}
#[test]
fn heartbeat_tracks_multiple_steps() {
    let (mut h, _) = setup();
    for time in [1, 12, 99, 1000] {
        h.engine.step(time);
        assert_eq!(
            h.shared.heartbeat_ms.load(Ordering::Relaxed),
            time,
            "heartbeat follows each monotonic step"
        );
    }
}
#[test]
fn control_capacity_and_single_step_drain() {
    let (mut h, _) = setup();
    let mut acks = Vec::new();
    for i in 0..32 {
        let (tx, rx) = mpsc::sync_channel(1);
        assert!(
            h.tx.control(Control::SetMuted {
                muted: i % 2 == 0,
                ack: tx
            })
            .is_ok(),
            "first 32 controls fit"
        );
        acks.push((rx, i % 2 == 0));
    }
    let (tx, _) = mpsc::sync_channel(1);
    assert!(
        h.tx.control(Control::SetMuted {
            muted: true,
            ack: tx
        })
        .is_err(),
        "33rd control rejected"
    );
    h.engine.step(10);
    for (rx, expected) in acks {
        assert_eq!(
            rx.try_recv(),
            Ok(expected),
            "each control acknowledged in same step"
        );
    }
    assert!(
        !h.shared.muted.load(Ordering::Relaxed),
        "last control atomics reflected"
    );
}
#[test]
fn respawn_never_calls_sink() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroRespawn, None)]);
    h.engine.step(10);
    assert!(has_outcome(&h.drain(), "not_voiced"), "respawn outcome");
    assert!(
        log.lock().unwrap().calls.is_empty(),
        "respawn makes no sink call"
    );
}
#[test]
fn arbitration_records_each_loser() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(
                7,
                &[
                    (EventId::HeroDeath, None, 4_800, 0, None),
                    (EventId::HeroKill, None, 4_800, 0, None),
                    (EventId::HealthLow, None, 4_800, 0, None),
                ]
            ),
        })
        .is_ok());
    h.engine.step(1);
    h.drain();
    offer(
        &h,
        1,
        &[
            (EventId::HeroDeath, None),
            (EventId::HeroKill, None),
            (EventId::HealthLow, None),
        ],
    );
    h.engine.step(10);
    let o = h.drain();
    let losers: Vec<_> = outcomes(&o)
        .into_iter()
        .filter(|v| v["outcome"] == "lower_rank_same_tick")
        .collect();
    assert_eq!(losers.len(), 2, "one record per arbitration loser");
    assert!(losers.iter().any(|v| v["instance_id"] == "ev_g3_s1_0"));
    assert!(losers.iter().any(|v| v["instance_id"] == "ev_g3_s1_2"));
    assert_eq!(
        log.lock().unwrap().calls.len(),
        1,
        "winner alone reaches sink"
    );
}
#[test]
fn unmapped_higher_rank_is_skipped_before_arbitration() {
    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4_800, 0, None)]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(
        &h,
        1,
        &[(EventId::MultiKill, Some(4)), (EventId::HeroKill, None)],
    );
    h.engine.step(10);
    let o = h.drain();
    assert!(has_outcome(&o, "unmapped"), "unmapped event is recorded");
    assert!(
        has_outcome(&o, "admitted"),
        "next-ranked mapped event plays"
    );
    assert!(
        !has_outcome(&o, "lower_rank_same_tick"),
        "the skipped event does not occupy arbitration"
    );
    assert!(
        log.lock().unwrap().calls.len() == 1,
        "the mapped lower-ranked cue reaches the audio owner"
    );
}

#[test]
fn special_event_without_live_capture_does_not_suppress_mapped_hero_kill() {
    let (mut h, log) = setup();
    offer(
        &h,
        1,
        &[(EventId::ClutchKill, None), (EventId::HeroKill, None)],
    );
    h.engine.step(10);
    let output = h.drain();
    assert!(
        has_outcome(&output, "detector_unavailable"),
        "special event remains gated pending a live capture"
    );
    assert!(has_outcome(&output, "admitted"), "mapped hero kill plays");
    assert!(
        !has_outcome(&output, "lower_rank_same_tick"),
        "unavailable special event never enters arbitration"
    );
    assert_eq!(log.lock().unwrap().calls.len(), 1);
}
#[test]
fn invalid_critical_allows_ordinary() {
    let (sink, log) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 256);
    let base = table(7, &[(EventId::HeroKill, None, 4800, 0, None)]);
    let clip = match base.lookup(EventId::HeroKill, None) {
        super::resolve::Lookup::Ready(c) => c.clone(),
        _ => panic!("fixture"),
    };
    let t = Arc::new(PrewarmTable::new(
        7,
        Some(Arc::from("ins_0000000007")),
        vec![
            (EventId::HealthDanger, None, Entry::Invalid),
            (EventId::HeroKill, None, Entry::Ready(clip)),
        ],
    ));
    assert!(h.tx.control(Control::SwapTable { table: t }).is_ok());
    h.engine.step(0);
    h.drain();
    offer(
        &h,
        1,
        &[(EventId::HealthDanger, None), (EventId::HeroKill, None)],
    );
    h.engine.step(10);
    let o = h.drain();
    assert!(
        has_outcome(&o, "invalid_media"),
        "invalid critical recorded"
    );
    assert!(has_outcome(&o, "admitted"), "independent ordinary admitted");
    assert_eq!(
        log.lock().unwrap().calls.len(),
        1,
        "only ordinary submitted"
    );
}
#[test]
fn device_lost_requests_are_channel_busy() {
    let (mut h, log) = setup();
    log.lock().unwrap().events.push_back(SinkEvent::DeviceLost);
    h.engine.step(10);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(20);
    assert!(
        has_outcome(&h.drain(), "channel_busy"),
        "outage reports busy"
    );
    assert!(log.lock().unwrap().calls.is_empty(), "outage cannot submit");
}
#[test]
fn sink_finished_event_emits_finished() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    log.lock()
        .unwrap()
        .events
        .push_back(SinkEvent::Finished { id: PlaybackId(1) });
    h.engine.step(20);
    let o = h.drain();
    assert!(has_end(&o, "finished"), "sink completion maps to finished");
    assert!(outcomes(&o).is_empty(), "finish does not create outcome");
}
#[test]
fn failed_submit_records_channel_busy() {
    let (mut h, log) = setup();
    log.lock().unwrap().fail_next = true;
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    let o = h.drain();
    assert!(
        has_outcome(&o, "channel_busy"),
        "failed submit reports busy"
    );
    assert!(playbacks(&o).is_empty(), "failed submit does not start");
}
#[test]
fn replacement_waits_for_current_audio() {
    let (mut h, old) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    old.lock()
        .unwrap()
        .events
        .push_back(SinkEvent::DeviceChanged);
    h.engine.step(20);
    h.drain();
    let (new, newlog) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(new))).is_ok());
    h.engine.step(30);
    assert!(
        !h.drain()
            .iter()
            .any(|o| matches!(o, EngineOut::ReleaseSink(_))),
        "active sink retained during replacement"
    );
    assert!(
        newlog.lock().unwrap().calls.is_empty(),
        "new sink unused during old audio"
    );
    h.engine.step(111);
    let mut o = h.drain();
    h.engine.step(112);
    o.extend(h.drain());
    assert!(
        o.iter().any(|o| matches!(o, EngineOut::ReleaseSink(_))),
        "old sink released after audio ends"
    );
    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(120);
    assert_eq!(
        newlog.lock().unwrap().calls.len(),
        1,
        "new sink serves subsequent request"
    );
}

fn panic_at(
    h: &mut Harness,
    time: u64,
    sequence: u64,
    initial: Option<super::fake_sink::Log>,
) -> super::fake_sink::Log {
    let log = if let Some(log) = initial {
        log
    } else {
        let (sink, log) = FakeSink::new();
        assert!(
            h.tx.control(Control::SinkReady(Box::new(sink))).is_ok(),
            "replacement enqueued"
        );
        h.engine.step(time.saturating_sub(1));
        h.drain();
        log
    };
    log.lock().unwrap().panic_next = true;
    offer(h, sequence, &[(EventId::HeroKill, None)]);
    h.engine.step(time);
    let o = h.drain();
    assert!(
        o.iter().any(|v| matches!(v, EngineOut::NeedSink)),
        "panic requests replacement"
    );
    log
}
fn panic_window(times: [u64; 4]) -> Harness {
    let (mut h, log) = setup();
    for (i, t) in times.into_iter().enumerate() {
        panic_at(
            &mut h,
            t,
            i as u64 + 1,
            if i == 0 { Some(log.clone()) } else { None },
        );
    }
    h
}
#[test]
fn fourth_panic_at_60000_is_degraded() {
    let h = panic_window([10, 20, 30, 60010]);
    assert_eq!(
        h.shared.rebuilds.load(Ordering::Relaxed),
        4,
        "four rebuilds counted"
    );
    assert!(
        h.shared.degraded.load(Ordering::Relaxed),
        "inclusive 60000ms window degrades"
    );
}
#[test]
fn fourth_panic_at_60001_is_not_degraded() {
    let h = panic_window([10, 20, 30, 60011]);
    assert_eq!(
        h.shared.rebuilds.load(Ordering::Relaxed),
        4,
        "four rebuilds counted"
    );
    assert!(
        !h.shared.degraded.load(Ordering::Relaxed),
        "60001ms window does not degrade"
    );
}
#[test]
fn degraded_never_calls_replacement_sink() {
    let mut h = panic_window([10, 20, 30, 40]);
    let (sink, log) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(sink))).is_ok());
    h.engine.step(41);
    h.drain();
    offer(&h, 10, &[(EventId::HeroKill, None)]);
    h.engine.step(42);
    assert!(
        has_outcome(&h.drain(), "channel_busy"),
        "degraded request recorded busy"
    );
    assert!(
        log.lock().unwrap().calls.is_empty(),
        "degraded does not submit"
    );
    assert!(
        h.shared.degraded.load(Ordering::Relaxed),
        "degraded remains published"
    );
}
#[test]
fn panic_cancels_live_and_preserves_id_sequence() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    let first = h.drain();
    let old = playbacks(&first)[0]["playback_id"]
        .as_str()
        .unwrap()
        .to_owned();
    log.lock().unwrap().panic_next = true;
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(20);
    let o = h.drain();
    assert!(
        has_end(&o, "cancelled_device_lost"),
        "panic ends live playback"
    );
    let (sink, _) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(sink))).is_ok());
    h.engine.step(21);
    h.drain();
    offer(&h, 3, &[(EventId::HeroKill, None)]);
    h.engine.step(22);
    let o = h.drain();
    let id = playbacks(&o)[0]["playback_id"].as_str().unwrap();
    let number = |s: &str| s.strip_prefix("pb_").unwrap().parse::<u64>().unwrap();
    assert!(
        number(id) > number(&old),
        "rebuilt owner never reuses issued id"
    );
}
#[test]
fn repeated_rebuilds_preserve_playback_id_continuity() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    let o = h.drain();
    let first = playbacks(&o)[0]["playback_id"].as_str().unwrap().to_owned();
    log.lock().unwrap().panic_next = true;
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(20);
    h.drain();
    let second = panic_at(&mut h, 30, 3, None);
    let third = panic_at(&mut h, 40, 4, None);
    let max_issued = [&log, &second, &third]
        .iter()
        .flat_map(|entry| entry.lock().unwrap().calls.clone())
        .filter_map(|call| match call {
            Call::Submit(id, _) => Some(id.0),
            Call::Cancel(_) | Call::CancelWithFade(_, _) => None,
        })
        .max()
        .expect("submitted ids observed");
    let (sink, _) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(sink))).is_ok());
    h.engine.step(41);
    h.drain();
    offer(&h, 5, &[(EventId::HeroKill, None)]);
    h.engine.step(42);
    let o = h.drain();
    let id = playbacks(&o)[0]["playback_id"].as_str().unwrap();
    let n = |s: &str| s.strip_prefix("pb_").unwrap().parse::<u64>().unwrap();
    assert!(
        n(id) > n(&first) && n(id) > max_issued,
        "multiple rebuilds retain every submitted id high-water mark"
    );
}
#[test]
fn rebuild_preserves_session_and_table() {
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 2 }).is_ok());
    h.engine.step(1);
    h.drain();
    log.lock().unwrap().panic_next = true;
    assert_eq!(
        h.tx.offer_tick(tick(h.origin, 2, 3, 1, &[(EventId::HeroKill, None)])),
        Offer::Sent
    );
    h.engine.step(10);
    h.drain();
    let (sink, _) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(sink))).is_ok());
    h.engine.step(11);
    h.drain();
    assert_eq!(
        h.tx.offer_tick(tick(h.origin, 2, 3, 2, &[(EventId::HeroKill, None)])),
        Offer::Sent
    );
    h.engine.step(12);
    let o = h.drain();
    assert!(
        has_outcome(&o, "admitted"),
        "rebuilt session and mapping preserved"
    );
    assert_eq!(
        h.shared.fence.load(Ordering::Relaxed),
        7,
        "rebuilt table fence preserved"
    );
}
#[test]
fn full_out_lane_does_not_block_step() {
    let (sink, _) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), false, 1);
    let shared = h.shared.clone();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 0, None)])
        })
        .is_ok());
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        h.engine.step(10);
        done_tx.send(()).unwrap();
    });
    assert!(
        done_rx.recv_timeout(Duration::from_secs(2)).is_ok(),
        "full out lane never blocks engine step"
    );
    worker.join().unwrap();
    assert!(
        shared.out_dropped.load(Ordering::Relaxed) > 0,
        "full out lane counts drops"
    );
}
#[test]
fn spawn_smoke_shutdown_releases_sink() {
    let origin = std::time::Instant::now();
    let clock = crate::clock::MonoClock::from_origin(origin);
    let shared = Arc::new(super::lanes::EngineShared::new());
    let (out_tx, out_rx) = mpsc::sync_channel(256);
    let (tx, worker) =
        super::engine::Engine::spawn(clock, shared, out_tx, false).expect("engine thread starts");
    assert!(
        matches!(
            out_rx.recv_timeout(Duration::from_millis(500)),
            Ok(EngineOut::NeedSink)
        ),
        "spawn asks for sink"
    );
    let (sink, log) = FakeSink::new();
    assert!(tx.control(Control::SinkReady(Box::new(sink))).is_ok());
    assert!(tx
        .control(Control::SwapTable {
            table: table(7, &[(EventId::HeroKill, None, 4800, 0, None)])
        })
        .is_ok());
    assert_eq!(
        tx.offer_tick(tick(origin, 1, 3, 1, &[(EventId::HeroKill, None)])),
        Offer::Sent,
        "spawn returns usable sender"
    );
    let deadline = std::time::Instant::now() + Duration::from_millis(500);
    let mut admitted = false;
    while std::time::Instant::now() < deadline {
        match out_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(EngineOut::Outcome(v)) => {
                check_record(&v);
                if v["outcome"] == "admitted" {
                    admitted = true;
                    break;
                }
            }
            Ok(EngineOut::Playback(v)) => check_playback(&v),
            _ => {}
        }
    }
    assert!(admitted, "spawn processes tick");
    assert_eq!(log.lock().unwrap().calls.len(), 1, "spawn submits clip");
    assert!(tx.control(Control::Shutdown).is_ok());
    let deadline = std::time::Instant::now() + Duration::from_millis(500);
    let mut released = false;
    while std::time::Instant::now() < deadline {
        match out_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(EngineOut::ReleaseSink(_)) => {
                released = true;
                break;
            }
            Ok(EngineOut::Playback(v)) => check_playback(&v),
            Ok(EngineOut::Outcome(v)) => check_record(&v),
            _ => {}
        }
    }
    assert!(released, "shutdown releases sink");
    worker.join().expect("shutdown joins engine");
}

macro_rules! voiced_mapping {
    ($name:ident,$id:expr) => {
        #[test]
        fn $name() {
            let (sink, log) = FakeSink::new();
            let mut h = Harness::new(Some(Box::new(sink)), false, 256);
            assert!(
                h.tx.control(Control::SwapTable {
                    table: table(7, &[($id, None, 4800, 0, None)])
                })
                .is_ok(),
                "mapping table queued"
            );
            h.engine.step(0);
            h.drain();
            offer(&h, 1, &[($id, None)]);
            h.engine.step(10);
            let o = h.drain();
            assert!(has_outcome(&o, "admitted"), "mapped voiced event admitted");
            assert_eq!(
                playbacks(&o)[0]["event_type"],
                $id.as_str(),
                "I1 event matches mapped occurrence"
            );
            assert_eq!(
                log.lock().unwrap().calls.len(),
                1,
                "one sink submit for mapped event"
            );
        }
    };
}
voiced_mapping!(mapping_multi_kill, EventId::MultiKill);
voiced_mapping!(mapping_streak, EventId::Streak);
voiced_mapping!(mapping_hero_death, EventId::HeroDeath);
voiced_mapping!(mapping_level_milestone, EventId::LevelMilestone);
voiced_mapping!(mapping_health_low, EventId::HealthLow);
voiced_mapping!(mapping_mana_low, EventId::ManaLow);
voiced_mapping!(mapping_match_ended, EventId::MatchEnded);
voiced_mapping!(mapping_match_started, EventId::MatchStarted);
macro_rules! tier_case {
    ($name:ident,$request:expr,$expected:expr,$count:expr) => {
        #[test]
        fn $name() {
            let (sink, log) = FakeSink::new();
            let mut h = Harness::new(Some(Box::new(sink)), false, 256);
            assert!(h
                .tx
                .control(Control::SwapTable {
                    table: table(
                        7,
                        &[
                            (EventId::MultiKill, None, 1000, 0, None),
                            (EventId::MultiKill, Some(2), 2000, 0, None),
                            (EventId::MultiKill, Some(3), 3000, 0, None)
                        ]
                    )
                })
                .is_ok());
            h.engine.step(0);
            h.drain();
            offer(&h, 1, &[(EventId::MultiKill, $request)]);
            h.engine.step(10);
            let o = h.drain();
            assert_eq!(
                log.lock().unwrap().calls,
                vec![Call::Submit(PlaybackId(1), $count)],
                "tier rule selects expected samples"
            );
            assert_eq!(
                playbacks(&o)[0]["tier"],
                serde_json::json!($expected),
                "I1 contains selected bound tier"
            );
        }
    };
}
tier_case!(tier_none_selects_tierless, None, None::<u8>, 1000);
tier_case!(tier_below_bound_selects_tierless, Some(1), None::<u8>, 1000);
tier_case!(tier_exact_two, Some(2), Some(2), 2000);
tier_case!(tier_exact_three, Some(3), Some(3), 3000);
tier_case!(tier_above_range, Some(255), Some(3), 3000);
#[test]
fn swap_updates_fence_and_preserves_device_mute() {
    let (mut h, _) = setup();
    let (tx, _) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::SetMuted {
            muted: true,
            ack: tx
        })
        .is_ok());
    h.engine.step(1);
    h.drain();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(8, &[])
        })
        .is_ok());
    h.engine.step(2);
    assert_eq!(
        h.shared.fence.load(Ordering::Relaxed),
        8,
        "swap fence atomic"
    );
    assert!(
        h.shared.muted.load(Ordering::Relaxed),
        "swap retains mute atomic"
    );
    assert!(
        h.shared.device_available.load(Ordering::Relaxed),
        "swap retains device atomic"
    );
}
#[test]
fn session_preserves_other_atomics() {
    let (mut h, _) = setup();
    assert!(h.tx.control(Control::Session { epoch: 3 }).is_ok());
    h.engine.step(8);
    assert_eq!(
        h.shared.heartbeat_ms.load(Ordering::Relaxed),
        8,
        "session heartbeat"
    );
    assert_eq!(
        h.shared.fence.load(Ordering::Relaxed),
        7,
        "session retains fence"
    );
    assert!(
        h.shared.device_available.load(Ordering::Relaxed),
        "session retains device"
    );
    assert!(
        !h.shared.muted.load(Ordering::Relaxed),
        "session retains mute"
    );
}
#[test]
fn sink_ready_updates_device_atomic() {
    let mut h = Harness::new(None, false, 256);
    h.engine.step(0);
    h.drain();
    let (sink, _) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(sink))).is_ok());
    h.engine.step(1);
    assert!(
        h.shared.device_available.load(Ordering::Relaxed),
        "sink ready publishes device available"
    );
    assert!(
        !h.shared.muted.load(Ordering::Relaxed),
        "sink ready retains unmuted"
    );
    assert_eq!(
        h.shared.fence.load(Ordering::Relaxed),
        0,
        "sink ready retains initial fence"
    );
}
#[test]
fn mute_updates_atomic_in_same_step() {
    let (mut h, _) = setup();
    let (tx, rx) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::SetMuted {
            muted: true,
            ack: tx
        })
        .is_ok());
    h.engine.step(5);
    assert_eq!(rx.try_recv(), Ok(true), "mute ack");
    assert!(h.shared.muted.load(Ordering::Relaxed), "mute atomic");
    assert!(
        h.shared.device_available.load(Ordering::Relaxed),
        "mute retains device"
    );
    assert_eq!(
        h.shared.fence.load(Ordering::Relaxed),
        7,
        "mute retains fence"
    );
}
#[test]
fn critical_lane_is_fully_drained() {
    let (mut h, _) = setup();
    for i in 0..8 {
        offer(&h, i, &[(EventId::HealthDanger, None)]);
    }
    h.engine.step(10);
    let outputs = h.drain();
    assert_eq!(
        outcomes(&outputs)
            .iter()
            .filter(|v| v["outcome"] == "admitted")
            .count(),
        8,
        "all eight critical ticks admitted in one step"
    );
}
#[test]
fn critical_lane_precedes_ordinary_lane() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(10);
    let o = h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4801)],
        "critical submitted before earlier ordinary"
    );
    assert!(
        o.iter().any(|output| matches!(
            output,
            EngineOut::ClipQueued { event_id, .. } if event_id == "hero_kill"
        )),
        "ordinary waits in the C4 slot while critical plays"
    );
    assert!(!has_outcome(&o, "critical_active"));
}
#[test]
fn slot_empty_changed_flag_is_false() {
    let mut s = SlotSink::empty();
    assert!(!s.take_changed(), "empty slot has no device change");
    assert!(!s.take_changed(), "flag stays clear");
}
#[test]
fn slot_forwards_submit_and_cancel() {
    let mut s = SlotSink::empty();
    let (sink, log) = FakeSink::new();
    s.install(Box::new(sink));
    assert!(
        s.submit(PlaybackId(7), Arc::from([0_i16; 4])).is_ok(),
        "slot forwards submit"
    );
    s.cancel(PlaybackId(7));
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(7), 4), Call::Cancel(PlaybackId(7))],
        "slot preserves call order"
    );
}
#[test]
fn slot_forwards_device_lost_without_changed_flag() {
    let mut s = SlotSink::empty();
    let (sink, log) = FakeSink::new();
    s.install(Box::new(sink));
    log.lock().unwrap().events.push_back(SinkEvent::DeviceLost);
    assert_eq!(
        s.poll_event(),
        Some(SinkEvent::DeviceLost),
        "device loss forwarded"
    );
    assert!(!s.take_changed(), "loss is not default change");
}
#[test]
fn slot_forwards_finished_without_changed_flag() {
    let mut s = SlotSink::empty();
    let (sink, log) = FakeSink::new();
    s.install(Box::new(sink));
    log.lock()
        .unwrap()
        .events
        .push_back(SinkEvent::Finished { id: PlaybackId(9) });
    assert_eq!(
        s.poll_event(),
        Some(SinkEvent::Finished { id: PlaybackId(9) }),
        "finish forwarded"
    );
    assert!(!s.take_changed(), "finish is not default change");
}

#[test]
fn distinct_critical_occurrences_are_distinct_episodes() {
    let (mut h, log) = setup();
    offer(
        &h,
        1,
        &[(EventId::HealthDanger, None), (EventId::HealthDanger, None)],
    );
    h.engine.step(10);
    let o = h.drain();
    let p = playbacks(&o);
    assert_eq!(
        log.lock()
            .unwrap()
            .calls
            .iter()
            .filter(|x| matches!(x, Call::Submit(..)))
            .count(),
        2,
        "different occurrence positions are different episodes"
    );
    assert_eq!(
        p.iter().filter(|v| v["kind"] == "started").count(),
        2,
        "both critical occurrences admitted in order"
    );
    assert!(
        outcomes(&o)
            .iter()
            .any(|v| v["instance_id"] == "ev_g3_s1_1" && v["outcome"] == "admitted"),
        "second critical identity preserved"
    );
}
#[test]
fn latency_is_not_emitted_for_unmapped() {
    let (sink, _) = FakeSink::new();
    let mut h = Harness::new(Some(Box::new(sink)), true, 256);
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    let o = h.drain();
    assert!(has_outcome(&o, "unmapped"), "unmapped request outcome");
    assert!(
        !o.iter().any(|v| matches!(v, EngineOut::Latency { .. })),
        "only admitted requests emit latency"
    );
}
#[test]
fn record_checker_accepts_valid_outcomes() {
    for outcome in ["admitted", "preempted", "unmapped", "channel_busy"] {
        let id = if matches!(outcome, "admitted" | "preempted") {
            serde_json::json!("pb_0000000001")
        } else {
            Value::Null
        };
        let playback_end = if outcome == "preempted" {
            serde_json::json!("cut")
        } else {
            Value::Null
        };
        let v = serde_json::json!({"schema_version":"1.1.0","instance_id":"ev_g3_s1_0","event_type":"hero_kill","session_epoch":1,"audio_class":"ordinary","outcome":outcome,"playback_id":id,"package_revision":7,"decided_monotonic_ms":10,"tier":null,"variant_id":null,"clip_id":null,"selection":null,"game_clock_seconds":null,"match_id":"local_match_1","playback_end":playback_end});
        check_record(&v);
    }
}
#[test]
fn record_checker_rejects_malformed_outcomes() {
    let base = serde_json::json!({"schema_version":"1.1.0","instance_id":"ev_g3_s1_0","event_type":"hero_kill","session_epoch":1,"audio_class":"ordinary","outcome":"admitted","playback_id":"pb_0000000001","package_revision":7,"decided_monotonic_ms":10,"tier":null,"variant_id":null,"clip_id":null,"selection":null,"game_clock_seconds":null,"match_id":"local_match_1","playback_end":null});
    for (field, bad) in [
        ("instance_id", serde_json::json!("bad")),
        ("session_epoch", serde_json::json!(0)),
        ("audio_class", serde_json::json!("bad")),
        ("playback_id", Value::Null),
        ("event_type", serde_json::json!("Bad")),
        ("package_revision", Value::Null),
    ] {
        let mut v = base.clone();
        v[field] = bad;
        assert!(
            std::panic::catch_unwind(|| check_record(&v)).is_err(),
            "checker rejects malformed {field}"
        );
    }
}
#[test]
fn playback_checker_accepts_renderer_shapes() {
    let start = serde_json::json!({"kind":"started","playback_id":"pb_0000000001","class":"critical","event_type":"health_danger","tier":null,"visual_url":null,"audio_duration_ms":101,"visual_tail_ms":0,"at_ms":10});
    check_playback(&start);
    for reason in [
        "finished",
        "cancelled_preempted",
        "cancelled_session",
        "cancelled_revision",
        "cancelled_muted",
        "cancelled_device_lost",
    ] {
        check_playback(
            &serde_json::json!({"kind":"ended","playback_id":"pb_0000000001","reason":reason,"at_ms":20}),
        );
    }
}
#[test]
fn playback_checker_rejects_bad_shapes() {
    let base = serde_json::json!({"kind":"ended","playback_id":"pb_0000000001","reason":"finished","at_ms":20});
    for (field, bad) in [
        ("playback_id", serde_json::json!("bad")),
        ("reason", serde_json::json!("bogus")),
        ("at_ms", serde_json::json!(-1)),
        ("extra", serde_json::json!(true)),
    ] {
        let mut v = base.clone();
        v[field] = bad;
        assert!(
            std::panic::catch_unwind(|| check_playback(&v)).is_err(),
            "checker rejects bad {field}"
        );
    }
}

#[test]
fn rebuild_preserves_muted_state() {
    let (mut h, log) = setup();
    let (ack, rx) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::SetMuted { muted: true, ack }).is_ok());
    h.engine.step(1);
    assert_eq!(rx.try_recv(), Ok(true), "pre-panic mute acknowledged");
    h.drain();
    // A muted owner cannot reach submit, so inject a poll panic to observe restoration.
    log.lock().unwrap().panic_next_poll = true;
    h.engine.step(10);
    assert_eq!(
        h.shared.rebuilds.load(Ordering::Relaxed),
        1,
        "poll panic rebuilds owner"
    );
    h.drain();
    let (sink, new_log) = FakeSink::new();
    assert!(h.tx.control(Control::SinkReady(Box::new(sink))).is_ok());
    h.engine.step(11);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(12);
    assert!(
        h.shared.muted.load(Ordering::Relaxed),
        "mute retained across rebuild"
    );
    assert!(
        has_outcome(&h.drain(), "muted"),
        "rebuilt owner rejects while muted"
    );
    assert!(
        new_log.lock().unwrap().calls.is_empty(),
        "muted rebuilt owner never submits"
    );
}

// ---- S6: voice speech on the Voice lane ----

fn voice_pcm(n: usize) -> kohbor_audio::pcm::Pcm {
    Arc::from(vec![1_i16; n].into_boxed_slice())
}

fn submits(log: &super::fake_sink::Log) -> usize {
    log.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| matches!(c, Call::Submit(..)))
        .count()
}

#[test]
fn voice_clauses_play_one_after_another_on_the_voice_lane() {
    let (mut h, log) = setup();
    for _ in 0..2 {
        assert!(h
            .tx
            .control(Control::VoiceClause {
                generation: 1,
                pcm: voice_pcm(12_000)
            })
            .is_ok());
    }
    h.engine.step(1);
    h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 12_000)]
    );
    h.engine.step(100);
    assert_eq!(submits(&log), 1, "the second clause waits for the first");
    h.engine.step(300);
    h.drain();
    assert_eq!(
        log.lock().unwrap().calls[1],
        Call::Submit(PlaybackId(2), 12_000)
    );
}

#[test]
fn cancel_voice_cuts_the_playing_clause_drops_the_queue_and_is_not_a_preemption() {
    let (mut h, log) = setup();
    for _ in 0..3 {
        assert!(h
            .tx
            .control(Control::VoiceClause {
                generation: 1,
                pcm: voice_pcm(12_000)
            })
            .is_ok());
    }
    h.engine.step(1);
    h.tx.cancel_voice();
    h.engine.step(2);
    h.drain();
    assert_eq!(log.lock().unwrap().calls[1], Call::Cancel(PlaybackId(1)));
    h.engine.step(1_000);
    assert_eq!(
        submits(&log),
        1,
        "queued clauses of the cut answer never play"
    );
    assert_eq!(
        h.shared.voice_preempt.load(Ordering::SeqCst),
        0,
        "a press is not a preemption by other audio"
    );
}

#[test]
fn an_announcer_clip_cuts_voice_drops_the_rest_and_flags_the_preemption() {
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    for _ in 0..2 {
        assert!(h
            .tx
            .control(Control::VoiceClause {
                generation: 1,
                pcm: voice_pcm(12_000)
            })
            .is_ok());
    }
    h.engine.step(1);
    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(2);
    h.drain();
    assert_eq!(log.lock().unwrap().calls[1], Call::Cancel(PlaybackId(1)));
    assert_eq!(h.shared.voice_preempt.load(Ordering::SeqCst), 1);
    h.engine.step(2_000);
    assert_eq!(submits(&log), 2, "only the voice clip and the hero clip");
}

#[test]
fn a_critical_clip_flags_a_critical_preemption() {
    let (mut h, _log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    assert!(h
        .tx
        .control(Control::VoiceClause {
            generation: 1,
            pcm: voice_pcm(12_000)
        })
        .is_ok());
    h.engine.step(1);
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(2);
    h.drain();
    assert_eq!(h.shared.voice_preempt.load(Ordering::SeqCst), 2);
}

#[test]
fn voice_waits_for_a_short_game_clip_but_is_dropped_after_the_bounded_wait() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);
    assert!(h
        .tx
        .control(Control::VoiceClause {
            generation: 1,
            pcm: voice_pcm(12_000)
        })
        .is_ok());
    h.engine.step(2);
    assert_eq!(submits(&log), 1, "never replaces the game clip");
    h.engine.step(200);
    h.drain();
    assert_eq!(submits(&log), 2, "plays once the clip ended");

    let (mut h, log) = setup();
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(8, &[(EventId::HeroKill, None, 480_000, 0, None)]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(1);
    assert!(h
        .tx
        .control(Control::VoiceClause {
            generation: 1,
            pcm: voice_pcm(12_000)
        })
        .is_ok());
    h.engine.step(2);
    h.engine.step(2 + super::engine::VOICE_WAIT_MS + 10);
    h.engine.step(20_000);
    h.drain();
    assert_eq!(
        submits(&log),
        1,
        "a stale answer is dropped, not played late"
    );
}

#[test]
fn muted_voice_is_silent() {
    let (mut h, log) = setup();
    let (ack, acked) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::SetMuted { muted: true, ack }).is_ok());
    h.engine.step(0);
    assert_eq!(acked.try_recv(), Ok(true));
    assert!(h
        .tx
        .control(Control::VoiceClause {
            generation: 1,
            pcm: voice_pcm(12_000)
        })
        .is_ok());
    h.engine.step(1);
    h.engine.step(2_000);
    assert!(log.lock().unwrap().calls.is_empty());
}

#[test]
fn an_older_generation_is_ignored_and_a_newer_one_supersedes_playing_speech() {
    let (mut h, log) = setup();
    let send = |h: &Harness, generation| {
        assert!(h
            .tx
            .control(Control::VoiceClause {
                generation,
                pcm: voice_pcm(12_000)
            })
            .is_ok());
    };
    send(&h, 2);
    h.engine.step(1);
    send(&h, 1);
    h.engine.step(2);
    assert_eq!(submits(&log), 1, "an older answer's clause is dropped");
    send(&h, 3);
    h.engine.step(3);
    h.drain();
    let calls = log.lock().unwrap().calls.clone();
    assert_eq!(calls[1], Call::Cancel(PlaybackId(1)));
    assert_eq!(calls[2], Call::Submit(PlaybackId(2), 12_000));
}

#[test]
fn the_voice_queue_is_bounded() {
    let (mut h, log) = setup();
    for _ in 0..(super::engine::MAX_VOICE_QUEUE + 4) {
        assert!(h
            .tx
            .control(Control::VoiceClause {
                generation: 1,
                pcm: voice_pcm(480)
            })
            .is_ok());
    }
    for t in 1..400 {
        h.engine.step(t * 20);
    }
    assert_eq!(submits(&log), super::engine::MAX_VOICE_QUEUE);
}

// ---- Required sign-in, slice S4: a closed output gate silences every audio path. ----

fn gate_flag(h: &Harness, open: bool) -> Arc<std::sync::atomic::AtomicBool> {
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(open));
    h.shared.set_output_gate(flag.clone());
    flag
}

#[test]
fn a_closed_output_gate_silences_announcer_clips_and_reopening_resumes_without_a_restart() {
    let (mut h, log) = setup();
    let flag = gate_flag(&h, false);
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    assert!(
        has_outcome(&h.drain(), "muted"),
        "gated clip is recorded as not played"
    );
    assert_eq!(submits(&log), 0, "nothing reaches the sink while gated");
    flag.store(true, Ordering::Release);
    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(20);
    h.drain();
    assert_eq!(submits(&log), 1, "audio resumes the moment the gate opens");
}

#[test]
fn a_closed_output_gate_silences_objective_booster_and_risk_cues_and_voice() {
    let (mut h, log) = setup();
    let _flag = gate_flag(&h, false);
    let pcm = || Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    let (reply, objective) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::ObjectiveTone { pcm: pcm(), reply })
        .is_ok());
    let (reply, booster) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::BoosterCue { pcm: pcm(), reply })
        .is_ok());
    let (reply, risk) = mpsc::sync_channel(1);
    assert!(h
        .tx
        .control(Control::RiskTestCue { pcm: pcm(), reply })
        .is_ok());
    assert!(h
        .tx
        .control(Control::VoiceClause {
            generation: 1,
            pcm: voice_pcm(12_000)
        })
        .is_ok());
    h.engine.step(1);
    h.engine.step(5);
    h.drain();
    assert_eq!(objective.try_recv(), Ok(ObjectiveToneOutcome::Muted));
    assert_eq!(booster.try_recv(), Ok(ObjectiveToneOutcome::Muted));
    assert_eq!(risk.try_recv(), Ok(ObjectiveToneOutcome::Muted));
    assert_eq!(submits(&log), 0, "no cue and no speech while gated");
}

#[test]
fn closing_the_gate_cuts_a_playing_clip_and_never_touches_the_users_mute() {
    let (mut h, _log) = setup();
    let flag = gate_flag(&h, true);
    assert!(h
        .tx
        .control(Control::SwapTable {
            table: table(8, &[(EventId::HeroKill, None, 480_000, 0, None)]),
        })
        .is_ok());
    h.engine.step(0);
    h.drain();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    flag.store(false, Ordering::Release);
    h.engine.step(20);
    assert!(
        has_end(&h.drain(), "cancelled_muted"),
        "the live clip is cut when the gate closes"
    );
    assert!(
        !h.shared.muted.load(Ordering::Relaxed),
        "the gate is not the user's mute and must not show as muted"
    );
}

#[test]
fn the_users_mute_survives_a_gate_that_closes_and_reopens() {
    let (mut h, log) = setup();
    let (ack, acked) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::SetMuted { muted: true, ack }).is_ok());
    h.engine.step(0);
    assert_eq!(acked.try_recv(), Ok(true));
    let flag = gate_flag(&h, false);
    h.engine.step(5);
    flag.store(true, Ordering::Release);
    h.engine.step(10);
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(20);
    assert!(
        has_outcome(&h.drain(), "muted"),
        "still muted by the user after the gate reopened"
    );
    assert_eq!(submits(&log), 0);
}

#[test]
fn without_an_installed_gate_audio_is_open() {
    let (mut h, log) = setup();
    offer(&h, 1, &[(EventId::HeroKill, None)]);
    h.engine.step(10);
    h.drain();
    assert_eq!(submits(&log), 1);
}

// ---- C6 interface sound on the engine (VOICE-006, EVENT-AUDIO-SPEC section 4) ----

fn c6_send(h: &Harness, samples: usize) {
    assert!(h
        .tx
        .control(Control::InterfaceSound {
            cue: super::interface::InterfaceCue::Open,
            pcm: voice_pcm(samples)
        })
        .is_ok());
}

fn c6_reasons(out: &[EngineOut]) -> Vec<kohbor_audio::Outcome> {
    out.iter()
        .filter_map(|item| match item {
            EngineOut::InterfaceSound { reason, .. } => Some(*reason),
            _ => None,
        })
        .collect()
}

/// A C6 sound leaves no outcome record and no playback event, at any point.
fn assert_no_c6_trace(out: &[EngineOut]) {
    for item in out {
        match item {
            EngineOut::Outcome(value) | EngineOut::Playback(value) => {
                let text = value.to_string();
                assert!(
                    !text.contains("interface"),
                    "an outcome or playback record names C6: {text}"
                );
            }
            _ => {}
        }
    }
}

#[test]
fn c6_plays_on_an_idle_engine_ends_without_a_record_and_the_channel_is_free_again() {
    let (mut h, log) = setup();
    c6_send(&h, 4_800);
    h.engine.step(1);
    let out = h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![Call::Submit(PlaybackId(1), 4_800)]
    );
    assert_eq!(c6_reasons(&out), vec![kohbor_audio::Outcome::Admitted]);
    assert!(outcomes(&out).is_empty(), "no audio outcome record for C6");
    assert!(playbacks(&out).is_empty(), "no playback event for C6");
    h.engine.step(200);
    let out = h.drain();
    assert!(outcomes(&out).is_empty());
    assert!(
        playbacks(&out).is_empty(),
        "a natural end publishes nothing"
    );
    assert!(
        !out.iter()
            .any(|item| matches!(item, EngineOut::PlaybackEnd { .. })),
        "no recap end for C6"
    );
    c6_send(&h, 4_800);
    h.engine.step(300);
    assert_eq!(submits(&log), 2, "the channel is free again");
}

#[test]
fn c6_is_dropped_never_queued_over_speech_game_audio_critical_and_mute() {
    // Over a spoken answer: channel_busy.
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    assert!(h
        .tx
        .control(Control::VoiceClause {
            generation: 1,
            pcm: voice_pcm(12_000)
        })
        .is_ok());
    h.engine.step(1);
    c6_send(&h, 4_800);
    h.engine.step(2);
    let out = h.drain();
    assert_eq!(c6_reasons(&out), vec![kohbor_audio::Outcome::ChannelBusy]);
    assert_eq!(submits(&log), 1);
    h.engine.step(1_000);
    assert_eq!(submits(&log), 1, "a dropped C6 never plays later");
    assert_no_c6_trace(&h.drain());

    // Over a game clip: channel_busy; over a critical clip: critical_active.
    for (event, want) in [
        (EventId::HeroKill, kohbor_audio::Outcome::ChannelBusy),
        (EventId::HealthDanger, kohbor_audio::Outcome::CriticalActive),
    ] {
        let (mut h, log) = setup();
        assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
        h.engine.step(0);
        offer(&h, 1, &[(event, None)]);
        h.engine.step(1);
        h.drain();
        c6_send(&h, 4_800);
        h.engine.step(2);
        let out = h.drain();
        assert_eq!(c6_reasons(&out), vec![want], "{event:?}");
        assert_eq!(submits(&log), 1, "{event:?}: C6 is never submitted");
        assert_no_c6_trace(&out);
    }

    // Muted: muted, nothing submitted.
    let (mut h, log) = setup();
    let (ack, acked) = mpsc::sync_channel(1);
    assert!(h.tx.control(Control::SetMuted { muted: true, ack }).is_ok());
    h.engine.step(0);
    assert_eq!(acked.try_recv(), Ok(true));
    h.drain();
    c6_send(&h, 4_800);
    h.engine.step(1);
    let out = h.drain();
    assert_eq!(c6_reasons(&out), vec![kohbor_audio::Outcome::Muted]);
    assert!(log.lock().unwrap().calls.is_empty());
    assert_no_c6_trace(&out);
}

#[test]
fn a_game_clip_cuts_a_playing_c6_at_once_with_a_hard_cut_and_only_the_clip_has_a_record() {
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    h.drain();
    c6_send(&h, 20_000);
    h.engine.step(1);
    h.drain();
    offer(&h, 2, &[(EventId::HeroKill, None)]);
    h.engine.step(2);
    let out = h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 20_000),
            Call::Cancel(PlaybackId(1)),
            Call::Submit(PlaybackId(2), 4_800),
        ],
        "a hard cut (no fade) at the same step, then the clip"
    );
    assert_eq!(c6_reasons(&out), vec![kohbor_audio::Outcome::Preempted]);
    let records = outcomes(&out);
    assert_eq!(records.len(), 1, "only the clip has an outcome record");
    assert_eq!(records[0]["event_type"], "hero_kill");
    assert_eq!(records[0]["outcome"], "admitted");
    assert!(
        playbacks(&out)
            .iter()
            .all(|value| value["playback_id"] != PlaybackId(1).to_contract_id()),
        "no playback event for the C6 sound"
    );
    assert_no_c6_trace(&out);
}

#[test]
fn a_critical_clip_cuts_a_playing_c6_at_once_and_is_decided_as_on_an_idle_engine() {
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    h.drain();
    c6_send(&h, 20_000);
    h.engine.step(1);
    h.drain();
    offer(&h, 2, &[(EventId::HealthDanger, None)]);
    h.engine.step(2);
    let out = h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 20_000),
            Call::Cancel(PlaybackId(1)),
            Call::Submit(PlaybackId(2), 4_801),
        ]
    );
    let records = outcomes(&out);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["audio_class"], "critical");
    assert_eq!(records[0]["outcome"], "admitted");
    assert_eq!(
        h.shared.voice_preempt.load(Ordering::SeqCst),
        0,
        "a cut C6 is not a cut spoken answer"
    );
    assert_no_c6_trace(&out);
}

#[test]
fn speech_cuts_a_playing_c6_instead_of_waiting_for_it() {
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    c6_send(&h, 20_000);
    h.engine.step(1);
    assert!(h
        .tx
        .control(Control::VoiceClause {
            generation: 1,
            pcm: voice_pcm(12_000)
        })
        .is_ok());
    h.engine.step(2);
    h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 20_000),
            Call::Cancel(PlaybackId(1)),
            Call::Submit(PlaybackId(2), 12_000),
        ],
        "the answer starts in the same step, no wait for the C6 sound"
    );
}

#[test]
fn an_objective_cue_is_not_deferred_by_a_playing_c6() {
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    c6_send(&h, 20_000);
    h.engine.step(1);
    let (reply, result) = mpsc::sync_channel(1);
    let pcm = Arc::from(vec![0_i16; 12_000].into_boxed_slice());
    assert!(h.tx.control(Control::ObjectiveTone { pcm, reply }).is_ok());
    h.engine.step(2);
    assert_eq!(result.try_recv(), Ok(ObjectiveToneOutcome::Played));
    assert_eq!(submits(&log), 2);
}

#[test]
fn a_session_change_cuts_c6_like_voice_and_publishes_nothing() {
    let (mut h, log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    c6_send(&h, 20_000);
    h.engine.step(1);
    h.drain();
    assert!(h.tx.control(Control::Session { epoch: 2 }).is_ok());
    h.engine.step(2);
    let out = h.drain();
    assert_eq!(
        log.lock().unwrap().calls,
        vec![
            Call::Submit(PlaybackId(1), 20_000),
            Call::Cancel(PlaybackId(1))
        ]
    );
    assert!(outcomes(&out).is_empty());
    assert!(playbacks(&out).is_empty());
}

#[test]
fn c6_after_an_announcer_preview_is_admitted_not_dropped_as_a_stale_session() {
    // An audition leaves the owner on its own session epoch until the next real session event;
    // a C6 sound follows the owner's session (B-3 finding F1).
    let (mut h, log) = setup();
    let audition = offer_audition(&h, EventId::HeroKill);
    h.engine.step(10);
    assert_eq!(audition.try_recv().unwrap(), Ok(()));
    h.drain();
    // While the preview clip plays, C6 is dropped as channel_busy (never stale_session).
    c6_send(&h, 4_800);
    h.engine.step(20);
    assert_eq!(
        c6_reasons(&h.drain()),
        vec![kohbor_audio::Outcome::ChannelBusy]
    );
    // After the preview ended, C6 plays.
    h.engine.step(400);
    h.drain();
    c6_send(&h, 4_800);
    h.engine.step(500);
    assert_eq!(
        c6_reasons(&h.drain()),
        vec![kohbor_audio::Outcome::Admitted]
    );
    assert_eq!(submits(&log), 2);
}

#[test]
fn a_critical_cue_publishes_its_own_outputs_before_the_c6_cut_line() {
    // B-3 finding F2: the C6 cut line is held to the end of the step, so it never takes an
    // output slot ahead of the records of the critical clip that cut it.
    let (mut h, _log) = setup();
    assert!(h.tx.control(Control::Session { epoch: 1 }).is_ok());
    h.engine.step(0);
    c6_send(&h, 24_000);
    h.engine.step(1);
    h.drain();
    offer(&h, 1, &[(EventId::HealthDanger, None)]);
    h.engine.step(2);
    let out = h.drain();
    let c6_cut = out
        .iter()
        .position(|item| matches!(item, EngineOut::InterfaceSound { .. }))
        .expect("the cut is logged");
    let last_clip_output = out
        .iter()
        .rposition(|item| matches!(item, EngineOut::Outcome(_) | EngineOut::Playback(_)))
        .expect("the critical clip publishes records");
    assert!(
        last_clip_output < c6_cut,
        "critical outputs first, C6 line last: {c6_cut} vs {last_clip_output}"
    );
    assert_eq!(c6_reasons(&out), vec![kohbor_audio::Outcome::Preempted]);
}
